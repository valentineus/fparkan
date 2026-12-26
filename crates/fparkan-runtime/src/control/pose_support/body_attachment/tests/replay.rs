//! Boundary providers for a captured first attachment.
//!
//! The owner and mesh still execute their Rust paths. Only external effect
//! calls and the captured allocator padding are supplied by this fixture.

use super::super::{AttachmentSupportIo, BodyAttachmentHost};
use super::FirstAttachment;
use crate::{
    control::{
        pose_support::{activation_devices::AttachmentDevicesHost, AllocateReferences},
        timeline::owner_mesh::{matrix::PoseEvents, OwnerMesh},
    },
    EffectiveControlDevice,
};
use fparkan_msh::{animesh_scene::setter::SceneArithmetic, MshError};
use fparkan_x87::{
    control::pose::{
        activation::ActivationAllocator,
        activation_devices::tag9::{Tag9EffectContext, Tag9EffectsHost},
        body_step::BodyStepState,
        supports::SupportReference,
    },
    X87Stack,
};

pub(crate) type InitialEffects<'a> = dyn FnMut(
        &mut OwnerMesh,
        &mut [EffectiveControlDevice],
        &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>
    + 'a;
pub(crate) type PublishFlags<'a> =
    dyn FnMut(u32, &mut SceneArithmetic<'_>) -> Result<(), MshError> + 'a;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EffectPhase {
    Lookup,
    Scene,
    Create,
}

pub(crate) struct ReplayHost<'a> {
    first: &'a FirstAttachment,
    stack: &'a mut X87Stack,
    mxcsr: &'a mut u32,
    cell: &'a mut u32,
    scene_world: &'a [u32; 16],
    sample_scale: u32,
    events: &'a mut dyn PoseEvents,
    allocate_references: Box<AllocateReferences<'static>>,
    history_allocated: bool,
    effect_index: usize,
    effect_phase: EffectPhase,
    last_create_return: Option<u32>,
    initial_effects: Option<&'a mut InitialEffects<'a>>,
    publish_flags: Option<&'a mut PublishFlags<'a>>,
}

fn error(rva: u32, detail: impl std::fmt::Display) -> MshError {
    let module = match rva {
        0x4320 | 0x4590 | 0x4780 => "Effect.dll",
        0x2470 | 0x17d60 => "AniMesh.dll",
        _ => "Control.dll",
    };
    MshError::InvalidGeometry(format!("{module} RVA {rva:#x}: {detail}"))
}

// The capture contains CW, SW, TW and MXCSR. It has no 80-bit register
// payload. Only an empty x87 stack can therefore be replayed here. The raw
// bytes of the empty registers remain untouched.
fn check_fp(stack: &X87Stack, mxcsr: u32, expected: [u32; 4], rva: u32) -> Result<(), MshError> {
    if expected[0] != 0x007f || expected[1] > 0xffff || expected[2] != 0xffff {
        return Err(error(
            rva,
            "capture needs a supported control word and empty x87 stack",
        ));
    }
    if [u32::from(stack.status), u32::from(stack.tags), mxcsr] != expected[1..] {
        return Err(error(
            rva,
            "x87/SSE state differs from the recorded boundary",
        ));
    }
    Ok(())
}

// These changes are outputs of an external recorded call, never substitutes
// for arithmetic inside the game. The capture has no live x87 registers.
fn apply_fp(
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    recorded: [u32; 4],
    rva: u32,
) -> Result<(), MshError> {
    if recorded[0] != 0x007f || recorded[1] > 0xffff || recorded[2] != 0xffff {
        return Err(error(rva, "cannot replay a live x87 register payload"));
    }
    stack.status = recorded[1] as u16;
    stack.tags = 0xffff;
    *mxcsr = recorded[3];
    Ok(())
}

fn reference_allocator(padding: [u8; 2]) -> Box<AllocateReferences<'static>> {
    let mut allocations = 0;
    Box::new(move |capacity| {
        if [2, 4].get(allocations).copied() != Some(capacity) {
            return Err(error(0x1b730, "unexpected reference allocation"));
        }
        let mut slots = vec![
            SupportReference {
                words: [0xa5a5_a5a5; 23],
            };
            capacity as usize
        ];
        // Request 1 allocates two slots and writes slot 0. Request 2 allocates
        // four, copies the one live record, and writes slot 1. Other slots are
        // unobserved in this capture.
        let slot = &mut slots[allocations];
        slot.words[22] = (slot.words[22] & 0x00ff_ffff) | (u32::from(padding[allocations]) << 24);
        allocations += 1;
        Ok(Some(slots))
    })
}

impl<'a> ReplayHost<'a> {
    pub(crate) fn new(
        first: &'a FirstAttachment,
        stack: &'a mut X87Stack,
        mxcsr: &'a mut u32,
        cell: &'a mut u32,
        scene_world: &'a [u32; 16],
        sample_scale: u32,
        events: &'a mut dyn PoseEvents,
    ) -> Self {
        Self {
            first,
            stack,
            mxcsr,
            cell,
            scene_world,
            sample_scale,
            events,
            allocate_references: reference_allocator(first.reference_padding),
            history_allocated: false,
            effect_index: 0,
            effect_phase: EffectPhase::Lookup,
            last_create_return: None,
            initial_effects: None,
            publish_flags: None,
        }
    }

    pub(crate) fn with_initial_effects(mut self, callback: &'a mut InitialEffects<'a>) -> Self {
        self.initial_effects = Some(callback);
        self
    }

    pub(crate) fn with_flag_publication(mut self, callback: &'a mut PublishFlags<'a>) -> Self {
        self.publish_flags = Some(callback);
        self
    }

    pub(crate) fn with_startup_callbacks(
        self,
        effects: &'a mut InitialEffects<'a>,
        flags: &'a mut PublishFlags<'a>,
    ) -> Self {
        self.with_initial_effects(effects)
            .with_flag_publication(flags)
    }

    pub(crate) fn check_effects_completed(&self) -> Result<(), MshError> {
        let expected = if self.first.manager_present
            && self.first.effect_names.iter().all(|name| name[0] != 0)
        {
            3
        } else {
            0
        };
        if self.first.effects.len() != expected {
            return Err(error(0x4320, "missing or surplus effect capture rows"));
        }
        if self.effect_phase != EffectPhase::Lookup
            || self.effect_index != expected
            || self.last_create_return != self.first.effects.last().map(|step| step.create_return)
        {
            return Err(error(0x254e0, "unconsumed effect calls"));
        }
        Ok(())
    }
}

impl Tag9EffectsHost for ReplayHost<'_> {
    // A single captured manager is mapped to 1. Only identity and nullness
    // matter to these calls, and the original process address is unavailable.
    type Manager = u32;
    type Resource = u32;
    type SceneHandler = u32;
    type Error = MshError;

    fn delete_effect(&mut self, _: u32, _: u32) -> Result<(), MshError> {
        Err(error(0x4780, "no recorded effect deletion"))
    }

    fn find_effect(
        &mut self,
        manager: u32,
        archive: &[u8; 32],
        name: &[u8; 32],
    ) -> Result<u32, MshError> {
        if manager != 1
            || !self.first.manager_present
            || self.effect_phase != EffectPhase::Lookup
            || [*archive, *name] != self.first.effect_names
        {
            return Err(error(0x4320, "unexpected effect lookup"));
        }
        let step = self
            .first
            .effects
            .get(self.effect_index)
            .ok_or_else(|| error(0x4320, "missing effect lookup capture"))?;
        check_fp(self.stack, *self.mxcsr, step.lookup_before, 0x4320)?;
        apply_fp(self.stack, self.mxcsr, step.lookup_after, 0x4320)?;
        self.effect_phase = EffectPhase::Scene;
        Ok(step.resource)
    }

    fn scene_handler(&mut self) -> Result<u32, MshError> {
        if self.effect_phase != EffectPhase::Scene {
            return Err(error(0x17d60, "unexpected scene handler query"));
        }
        let step = self
            .first
            .effects
            .get(self.effect_index)
            .ok_or_else(|| error(0x17d60, "missing scene handler capture"))?;
        check_fp(self.stack, *self.mxcsr, step.scene_fp, 0x17d60)?;
        self.effect_phase = EffectPhase::Create;
        Ok(step.scene_handler)
    }

    fn create_effect(
        &mut self,
        manager: u32,
        resource: u32,
        context: Tag9EffectContext<u32>,
        serial: u32,
    ) -> Result<(), MshError> {
        let step = self
            .first
            .effects
            .get(self.effect_index)
            .ok_or_else(|| error(0x4590, "missing effect creation capture"))?;
        if self.effect_phase != EffectPhase::Create
            || manager != 1
            || !self.first.manager_present
            || resource != step.resource
            || context.scene_handler != step.scene_handler
            || context.reserved != 0
            || serial != step.serial
        {
            return Err(error(0x4590, "unexpected effect creation"));
        }
        check_fp(self.stack, *self.mxcsr, step.create_before, 0x4590)?;
        apply_fp(self.stack, self.mxcsr, step.create_after, 0x4590)?;
        // The native caller discards EAX after this virtual call.
        self.last_create_return = Some(step.create_return);
        self.effect_index += 1;
        self.effect_phase = EffectPhase::Lookup;
        Ok(())
    }
}

impl ActivationAllocator for ReplayHost<'_> {
    type Error = MshError;

    fn allocate_entries(&mut self, capacity: u32) -> Result<Option<Vec<u32>>, MshError> {
        if capacity != 8 || self.history_allocated {
            return Err(error(0x5b40, "unexpected history allocation"));
        }
        self.history_allocated = true;
        // Only the first appended slot is read in this capture.
        Ok(Some(vec![0xa5a5_a5a5; capacity as usize]))
    }

    fn release_entries(&mut self, _: Vec<u32>) {
        panic!("Control.dll RVA 0x5b40: unexpected history release in first attachment");
    }
}

impl AttachmentDevicesHost for ReplayHost<'_> {
    fn current_scene_kind(&mut self) -> Result<u32, MshError> {
        Ok(self.first.scene_kind)
    }

    fn owner_effect_manager(&mut self) -> Result<Option<u32>, MshError> {
        if self.first.manager_present
            && self.first.effect_names.iter().all(|name| name[0] != 0)
            && self.first.effects.len() != 3
        {
            return Err(error(0x4320, "missing effect capture rows"));
        }
        Ok(self.first.manager_present.then_some(1))
    }
}

impl BodyAttachmentHost for ReplayHost<'_> {
    fn stack(&mut self) -> &mut X87Stack {
        self.stack
    }

    fn scene_world_2470(&mut self) -> Result<&[u32; 16], MshError> {
        check_fp(self.stack, *self.mxcsr, self.first.matrix_fp, 0x2470)?;
        if self.scene_world != &self.first.scene_world {
            return Err(error(0x2470, "scene matrix differs from the recorded slot"));
        }
        Ok(self.scene_world)
    }

    fn support_io_19df0(&mut self) -> Result<AttachmentSupportIo<'_>, MshError> {
        self.check_effects_completed()?;
        check_fp(
            self.stack,
            *self.mxcsr,
            self.first.support_input_fp,
            0x19df0,
        )?;
        Ok(AttachmentSupportIo {
            sample_scale: self.sample_scale,
            scratch: self.first.scratch,
            arithmetic: SceneArithmetic {
                stack: &mut *self.stack,
                mxcsr: &mut *self.mxcsr,
                cell: &mut *self.cell,
            },
            events: &mut *self.events,
            allocate_references: &mut *self.allocate_references,
        })
    }

    fn play_initial_effects_2800(
        &mut self,
        mesh: &mut OwnerMesh,
        devices: &mut [EffectiveControlDevice],
    ) -> Result<(), MshError> {
        let group = self
            .first
            .initial_effect_group
            .as_ref()
            .ok_or_else(|| error(0x2800, "initial effect group capture unavailable"))?;
        check_fp(self.stack, *self.mxcsr, group.before, 0x2800)?;
        let callback = self
            .initial_effects
            .as_deref_mut()
            .ok_or_else(|| error(0x2800, "initial effect group replay unavailable"))?;
        callback(
            mesh,
            devices,
            &mut SceneArithmetic {
                stack: &mut *self.stack,
                mxcsr: &mut *self.mxcsr,
                cell: &mut *self.cell,
            },
        )?;
        check_fp(self.stack, *self.mxcsr, self.first.final_fp, 0x2800)
    }

    fn align_body_18800(
        &mut self,
        _mesh: &mut OwnerMesh,
        _body: &mut BodyStepState,
    ) -> Result<(), MshError> {
        Err(error(0x18800, "body alignment replay unavailable"))
    }

    fn publish_flags_319b2(&mut self, flags: u32) -> Result<(), MshError> {
        let callback = self
            .publish_flags
            .as_deref_mut()
            .ok_or_else(|| error(0x319b2, "flag publication replay unavailable"))?;
        callback(
            flags,
            &mut SceneArithmetic {
                stack: &mut *self.stack,
                mxcsr: &mut *self.mxcsr,
                cell: &mut *self.cell,
            },
        )
    }
}

#[test]
fn reference_allocations_preserve_only_captured_padding() {
    let mut allocate = reference_allocator([0x12, 0x34]);
    assert!(allocate(4).is_err());
    let first = allocate(2).unwrap().unwrap();
    assert_eq!(first[0].words[22] >> 24, 0x12);
    assert_eq!(first[1].words[22] >> 24, 0xa5);
    let second = allocate(4).unwrap().unwrap();
    assert_eq!(second.len(), 4);
    assert_eq!(second[0].words, [0xa5a5_a5a5; 23]);
    assert_eq!(second[1].words[22] >> 24, 0x34);
    assert!(second[2..]
        .iter()
        .all(|slot| slot.words == [0xa5a5_a5a5; 23]));
    assert!(allocate(4).is_err());
}

#[test]
fn recorded_fp_rejects_live_registers_and_preserves_empty_payloads() {
    let mut stack = X87Stack::EMPTY;
    stack.st[7] = [0x5a; 10];
    let mut mxcsr = 0x1f80;
    check_fp(&stack, mxcsr, [0x007f, 0, 0xffff, mxcsr], 0x4320).unwrap();
    assert!(check_fp(&stack, mxcsr, [0x007f, 0, 0xfffc, mxcsr], 0x4320).is_err());
    let old = stack;
    assert!(apply_fp(&mut stack, &mut mxcsr, [0x007f, 0, 0xfffc, 0x1fa0], 0x4320).is_err());
    assert_eq!(stack, old);
    assert_eq!(mxcsr, 0x1f80);
    apply_fp(
        &mut stack,
        &mut mxcsr,
        [0x007f, 0x4500, 0xffff, 0x1fa0],
        0x4320,
    )
    .unwrap();
    assert_eq!(stack.st, old.st);
    check_fp(&stack, mxcsr, [0x007f, 0x4500, 0xffff, 0x1fa0], 0x4320).unwrap();
}
