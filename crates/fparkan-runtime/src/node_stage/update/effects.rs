//! Effect creation in the changed-stage path of Control.dll 0x11220.

use super::{NodeStageHost, StageProviderField, StageUpdateError};
use crate::control::node_visibility::NodeVisibilityContext;
use fparkan_msh::animesh_scene::setter::SceneArithmetic;
use fparkan_x87::{
    control::{
        detached::{
            damage::{
                copy_scene_node_12610, copy_vector_12630, initialize_damage_record_129f0,
                lookup_effect_a200, set_scene_node_125f0,
            },
            queue::{append_11c60, DetachedQueue},
        },
        detachment::matrix_column_d500,
        effect_basis::effect_basis_3ef0,
    },
    X87Stack,
};

const RECORD_LEN: usize = 0x48;
const INVALID: u32 = u32::MAX;
type HostError<H> = <H as NodeVisibilityContext>::Error;
type EffectError<H> = StageUpdateError<HostError<H>>;

/// Owner fields read by the effect creation path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectOwnerField {
    Class,
    TargetOverride,
    Counter,
    DamageMultiplier,
}

/// External interface calls made by Control.dll 0x11220.
pub trait StageEffectServices {
    type Error;
    type Anchor: Copy;
    type Source: Copy;
    type Object: Copy;
    type VariantSource: Copy;
    type OriginCalls: Copy;
    type EffectCalls: Copy;

    fn effect_catalog(&mut self) -> Result<(&[u32], u32), Self::Error>;
    fn descriptor_word(&mut self, descriptor: u32, offset: u32) -> Result<u32, Self::Error>;
    fn effect_anchor(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<Self::Anchor>, Self::Error>;
    fn anchor_words(&mut self, anchor: Self::Anchor) -> Result<[u32; 5], Self::Error>;
    fn anchor_object(&mut self, anchor: Self::Anchor) -> Result<u32, Self::Error>;
    fn anchor_direction(&mut self, anchor: Self::Anchor) -> Result<[u32; 3], Self::Error>;
    fn resolve_effect_source(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        anchor: Self::Anchor,
        selector: u32,
    ) -> Result<Self::Source, Self::Error>;
    fn source_direction(&mut self, source: Self::Source) -> Result<[u32; 3], Self::Error>;
    fn source_variant_selector(&mut self, source: Self::Source) -> Result<u32, Self::Error>;
    fn lookup_effect_object(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        id: u32,
    ) -> Result<Option<Self::Object>, Self::Error>;
    fn query_variant_source(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        object: Self::Object,
        iid: u32,
    ) -> Result<Option<Self::VariantSource>, Self::Error>;
    fn effect_variant(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        source: Self::VariantSource,
        selector: u32,
    ) -> Result<u32, Self::Error>;
    fn effect_origin_calls(&mut self) -> Result<Self::OriginCalls, Self::Error>;
    /// Dispatch uses the earlier vtable, the current owner service, and its
    /// initialized Control+0x436e0 options.
    fn effect_origin(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        calls: Self::OriginCalls,
        pair: &[u8; 8],
        selector: u32,
    ) -> Result<[u32; 4], Self::Error>;
    fn effect_object_flags(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        object: Self::Object,
    ) -> Result<u32, Self::Error>;
    fn open_effect_resource(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        descriptor: u32,
        archive_offset: u32,
        name_offset: u32,
    ) -> Result<u32, Self::Error>;
    fn effect_manager_calls(&mut self) -> Result<Self::EffectCalls, Self::Error>;
    /// Use the saved vtable and the manager currently attached to the owner.
    fn create_scene_effect(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        calls: Self::EffectCalls,
        resource: u32,
        pair: &[u8; 8],
        serial: u32,
    ) -> Result<(), Self::Error>;
    fn publish_effect_matrix(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        serial: u32,
        selector: u32,
        matrix: &[u32; 16],
    ) -> Result<(), Self::Error>;
    fn publish_effect_scale(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
        serial: u32,
        scale: &[u32; 3],
    ) -> Result<(), Self::Error>;
}

/// Reborrow the external services and their shared arithmetic fields.
pub struct StageEffectAccess<'a, S> {
    pub calls: &'a mut S,
    pub mxcsr: &'a mut u32,
    pub cell: &'a mut u32,
}

/// Borrowed owner fields and the external interface session for Control.dll 0x11220.
pub trait StageEffectHost: NodeStageHost {
    type Services: StageEffectServices<Error = HostError<Self>>;
    type Matrix: Copy;

    fn stage_effect_access(&mut self) -> StageEffectAccess<'_, Self::Services>;
    fn effect_owner_word(&mut self, field: EffectOwnerField) -> Result<u32, HostError<Self>>;
    fn set_effect_counter(&mut self, counter: u32) -> Result<(), HostError<Self>>;
    fn effect_scene_id(&mut self, stack: &mut X87Stack) -> Result<u32, HostError<Self>>;
    fn effect_node_matrix(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        selector: u32,
    ) -> Result<Self::Matrix, HostError<Self>>;
    fn effect_scene_matrix(
        &mut self,
        stack: &mut X87Stack,
        selector: u32,
    ) -> Result<Self::Matrix, HostError<Self>>;
    fn effect_matrix(&mut self, address: Self::Matrix) -> Result<&[u32; 16], HostError<Self>>;
    fn damage_queue(&mut self) -> Result<&mut DetachedQueue<RECORD_LEN>, HostError<Self>>;
}

fn call_service<H: StageEffectHost, T>(
    host: &mut H,
    stack: &mut X87Stack,
    call: impl FnOnce(&mut H::Services, &mut SceneArithmetic<'_>) -> Result<T, HostError<H>>,
) -> Result<T, EffectError<H>> {
    let access = host.stage_effect_access();
    call(
        access.calls,
        &mut SceneArithmetic {
            stack,
            cell: access.cell,
            mxcsr: access.mxcsr,
        },
    )
    .map_err(StageUpdateError::Host)
}

fn put_words<const N: usize>(bytes: &mut [u8], offset: usize, words: [u32; N]) {
    for (destination, word) in bytes[offset..].chunks_exact_mut(4).zip(words) {
        destination.copy_from_slice(&word.to_le_bytes());
    }
}

fn effect_source<H: StageEffectHost>(
    host: &mut H,
    stack: &mut X87Stack,
    memory: &mut [u8],
) -> Result<(u32, [u32; 3]), EffectError<H>> {
    let host_error = StageUpdateError::Host;
    let Some(anchor) = call_service(host, stack, |calls, arithmetic| {
        calls.effect_anchor(arithmetic)
    })?
    else {
        return Ok((0xff, [0; 3]));
    };
    let [object, tag, a, b, c] = host
        .stage_effect_access()
        .calls
        .anchor_words(anchor)
        .map_err(host_error)?;
    put_words(memory, RECORD_LEN, [object, tag, a]);
    copy_vector_12630(memory, 0x0c, RECORD_LEN as u32).map_err(StageUpdateError::EffectInput)?;
    if object == 0 || tag == INVALID - 1 || [a, b, c].contains(&INVALID) {
        return Ok((
            10,
            host.stage_effect_access()
                .calls
                .anchor_direction(anchor)
                .map_err(host_error)?,
        ));
    }

    let source = call_service(host, stack, |calls, arithmetic| {
        calls.resolve_effect_source(arithmetic, anchor, 10)
    })?;
    let object = host
        .stage_effect_access()
        .calls
        .anchor_object(anchor)
        .map_err(host_error)?;
    let direction = host
        .stage_effect_access()
        .calls
        .source_direction(source)
        .map_err(host_error)?;
    let variant = match call_service(host, stack, |calls, arithmetic| {
        calls.lookup_effect_object(arithmetic, object)
    })? {
        Some(object) => match call_service(host, stack, |calls, arithmetic| {
            calls.query_variant_source(arithmetic, object, 0x0d)
        })? {
            Some(variant) => {
                let selector = host
                    .stage_effect_access()
                    .calls
                    .source_variant_selector(source)
                    .map_err(host_error)?;
                call_service(host, stack, |calls, arithmetic| {
                    calls.effect_variant(arithmetic, variant, selector)
                })?
            }
            None => 0xff,
        },
        None => 0xff,
    };
    Ok((variant, direction))
}

/// Control.dll 0x11220, effect branch at 0x113c4..0x118a8.
pub(super) fn run_stage_effects<H: StageEffectHost>(
    host: &mut H,
    stack: &mut X87Stack,
    ordinal: u32,
) -> Result<(), EffectError<H>> {
    use EffectOwnerField::{Class, Counter, DamageMultiplier, TargetOverride};
    use StageProviderField::{Amount, EffectIndex, ProcessedAmount};

    let host_error = StageUpdateError::Host;
    let row = host.resolve_stage_provider(ordinal).map_err(host_error)?;
    let index = host
        .read_stage_provider(row, EffectIndex)
        .map_err(host_error)?;
    let (entries, count) = host
        .stage_effect_access()
        .calls
        .effect_catalog()
        .map_err(host_error)?;
    let descriptor =
        lookup_effect_a200(entries, count, index).map_err(StageUpdateError::EffectInput)?;
    let mut memory = [0; RECORD_LEN + 12];
    initialize_damage_record_129f0((&mut memory[..RECORD_LEN]).try_into().unwrap(), descriptor);

    let scene = host.effect_scene_id(stack).map_err(host_error)?;
    set_scene_node_125f0(
        (&mut memory[RECORD_LEN..RECORD_LEN + 8])
            .try_into()
            .unwrap(),
        scene,
        ordinal,
    );
    copy_scene_node_12610(&mut memory, 4, RECORD_LEN as u32)
        .map_err(StageUpdateError::EffectInput)?;
    let counter = host
        .effect_owner_word(Counter)
        .map_err(host_error)?
        .wrapping_add(1);
    host.set_effect_counter(counter).map_err(host_error)?;
    let serial = 0x1000_0000 | (counter & 0xffff);
    put_words(&mut memory, 0x44, [serial]);
    let (variant, alternate) = effect_source(host, stack, &mut memory)?;

    let origin_calls = host
        .stage_effect_access()
        .calls
        .effect_origin_calls()
        .map_err(host_error)?;
    let scene = host.effect_scene_id(stack).map_err(host_error)?;
    let pair = set_scene_node_125f0(
        (&mut memory[RECORD_LEN..RECORD_LEN + 8])
            .try_into()
            .unwrap(),
        scene,
        ordinal,
    );
    let [x, y, z, attenuation] = call_service(host, stack, |calls, arithmetic| {
        calls.effect_origin(arithmetic, origin_calls, pair, 2)
    })?;
    let position = [x, y, z];
    put_words(&mut memory, 0x1c, position);
    let node_matrix = host
        .effect_node_matrix(stack, ordinal, 2)
        .map_err(host_error)?;
    let scene_matrix = host.effect_scene_matrix(stack, 2).map_err(host_error)?;
    let axis_mode = host
        .stage_effect_access()
        .calls
        .descriptor_word(descriptor, 0x14)
        .map_err(host_error)?;
    let axis = if axis_mode == 7 {
        alternate
    } else {
        let (matrix, column) = match axis_mode {
            1 | 2 => (node_matrix, 0),
            3 => (node_matrix, 2),
            4..=6 => (scene_matrix, axis_mode as usize - 4),
            _ => (node_matrix, 1),
        };
        matrix_column_d500(
            stack,
            host.effect_matrix(matrix).map_err(host_error)?,
            column,
        )
    };
    put_words(&mut memory, 0x28, axis);
    let class = host.effect_owner_word(Class).map_err(host_error)?;
    let scale = if class == 9 {
        host.stage_effect_access()
            .calls
            .descriptor_word(descriptor, 8)
            .map_err(host_error)?
    } else {
        stack.fld_m32(attenuation);
        stack.fmul_m32(
            host.stage_effect_access()
                .calls
                .descriptor_word(descriptor, 8)
                .map_err(host_error)?,
        );
        stack.fstp_m32()
    };
    put_words(&mut memory, 0x38, [scale]);

    let mut target = host.effect_owner_word(TargetOverride).map_err(host_error)?;
    if target == 0 {
        target = host.effect_scene_id(stack).map_err(host_error)?;
    }
    put_words(&mut memory, 0x18, [target]);
    let mut amount = 0;
    if let Some(object) = call_service(host, stack, |calls, arithmetic| {
        calls.lookup_effect_object(arithmetic, target)
    })? {
        if call_service(host, stack, |calls, arithmetic| {
            calls.effect_object_flags(arithmetic, object)
        })? as u8
            == 0
        {
            stack.fld_m32(
                host.effect_owner_word(DamageMultiplier)
                    .map_err(host_error)?,
            );
            let row = host.resolve_stage_provider(ordinal).map_err(host_error)?;
            stack.fmul_m32(
                host.stage_effect_access()
                    .calls
                    .descriptor_word(descriptor, 4)
                    .map_err(host_error)?,
            );
            stack.fadd_m32(
                host.read_stage_provider(row, ProcessedAmount)
                    .map_err(host_error)?,
            );
            stack.fsub_m32(host.read_stage_provider(row, Amount).map_err(host_error)?);
            amount = stack.fstp_m32();
        }
    }
    put_words(&mut memory, 0x34, [amount]);
    let queue = host.damage_queue().map_err(host_error)?;
    append_11c60(queue, memory[..RECORD_LEN].try_into().unwrap())
        .map_err(StageUpdateError::Queue)?;

    let mut resource = INVALID;
    if variant <= 10 {
        let offset = 0x58 + 0x40 * variant;
        resource = call_service(host, stack, |calls, arithmetic| {
            calls.open_effect_resource(arithmetic, descriptor, offset, offset + 0x20)
        })?;
    }
    if resource == INVALID {
        resource = call_service(host, stack, |calls, arithmetic| {
            calls.open_effect_resource(arithmetic, descriptor, 0x18, 0x38)
        })?;
    }
    let matrix = effect_basis_3ef0(stack, axis, position, host.stage_effect_access().mxcsr);
    let manager_calls = host
        .stage_effect_access()
        .calls
        .effect_manager_calls()
        .map_err(host_error)?;
    let scene = host.effect_scene_id(stack).map_err(host_error)?;
    let pair = set_scene_node_125f0(
        (&mut memory[RECORD_LEN..RECORD_LEN + 8])
            .try_into()
            .unwrap(),
        scene,
        ordinal,
    );
    call_service(host, stack, |calls, arithmetic| {
        calls.create_scene_effect(arithmetic, manager_calls, resource, pair, serial)
    })?;
    call_service(host, stack, |calls, arithmetic| {
        calls.publish_effect_matrix(arithmetic, serial, 2, &matrix)
    })?;
    call_service(host, stack, |calls, arithmetic| {
        calls.publish_effect_scale(arithmetic, serial, &[scale; 3])
    })
}

#[cfg(test)]
pub(super) mod tests;
