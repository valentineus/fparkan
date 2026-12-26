//! AniMesh scene matrix setter and its synchronous virtual calls.

use super::{missing, SceneMatrixRequest, SceneMatrixSlot, SceneMatrixSource, SceneTransform};
use crate::MshError;
use fparkan_x87::{
    animesh::matrix_inverse::{factor_17ee0, solve_26a0},
    ngi32::compose::compose,
    X87Stack,
};

/// Address of the setter's input matrix. Scene slots are resolved at each read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneSetInput {
    /// A complete matrix in the receiving scene.
    SceneSlot(SceneMatrixSlot),
    /// A matrix owned by the host. Its contents may change during a callback.
    External(u32),
}

/// Arithmetic state shared with every virtual call made by the setter.
pub struct SceneArithmetic<'a> {
    /// Current x87 registers and status.
    pub stack: &'a mut X87Stack,
    /// Current SSE control and status.
    pub mxcsr: &'a mut u32,
    /// Ngi32's shared arithmetic cell.
    pub cell: &'a mut u32,
}

/// Live object fields and virtual calls used by the setter.
pub trait SceneSetHost {
    /// Resolve the external input matrix at the time it is read.
    fn input_matrix(&self, id: u32) -> Option<&[u32; 16]>;
    /// Current value of the scene's +0x138 field.
    fn source_138(&self) -> Option<u32>;
    /// Current signed child count at +0x14.
    fn child_count_14(&self) -> i32;
    /// Current child at index in the +0x10 array.
    fn child_at_10(&self, index: usize) -> Option<u32>;
    /// Call the receiver's +0x50 slot with the supplied source and kind.
    fn notify(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    /// Call the child's +0x30 slot.
    fn invalidate_child(
        &mut self,
        child: u32,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    /// Call the parent or joint matrix getter.
    fn query(
        &mut self,
        request: SceneMatrixRequest,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<SceneMatrixSource, MshError>;
}

fn input_words(
    scene: &SceneTransform,
    host: &impl SceneSetHost,
    input: SceneSetInput,
    rva: u32,
) -> Result<[u32; 16], MshError> {
    match input {
        SceneSetInput::SceneSlot(slot) => Ok(*scene.matrix(slot)),
        SceneSetInput::External(0) => Err(missing(rva, "null input matrix")),
        SceneSetInput::External(id) => host
            .input_matrix(id)
            .copied()
            .ok_or_else(|| missing(rva, "missing input matrix")),
    }
}

fn copy_input(
    scene: &mut SceneTransform,
    host: &impl SceneSetHost,
    input: SceneSetInput,
    dst: SceneMatrixSlot,
    rva: u32,
) -> Result<(), MshError> {
    *scene.matrix_mut(dst) = input_words(scene, host, input, rva)?;
    Ok(())
}

fn source_id(host: &impl SceneSetHost) -> u32 {
    host.source_138().unwrap_or(0)
}

fn notify_self(
    scene: &mut SceneTransform,
    host: &mut impl SceneSetHost,
    arithmetic: &mut SceneArithmetic<'_>,
    kind: u32,
    rva: u32,
) -> Result<(), MshError> {
    let source = source_id(host);
    if source == 0 {
        return Err(missing(rva, "null scene notification receiver"));
    }
    host.notify(source, source, kind, scene, arithmetic)
}

fn notify_parent(
    scene: &mut SceneTransform,
    host: &mut impl SceneSetHost,
    arithmetic: &mut SceneArithmetic<'_>,
    kind: u32,
) -> Result<(), MshError> {
    if let Some(parent) = scene.parent.filter(|id| *id != 0) {
        let source = source_id(host);
        host.notify(parent, source, kind, scene, arithmetic)?;
    }
    Ok(())
}

fn child_id(
    host: &impl SceneSetHost,
    index: i32,
    array_rva: u32,
    call_rva: u32,
) -> Result<u32, MshError> {
    let child = host
        .child_at_10(index as usize)
        .ok_or_else(|| missing(array_rva, "missing child entry"))?;
    if child == 0 {
        return Err(missing(call_rva, "null child receiver"));
    }
    Ok(child)
}

fn notify_children(
    scene: &mut SceneTransform,
    host: &mut impl SceneSetHost,
    arithmetic: &mut SceneArithmetic<'_>,
    kind: u32,
) -> Result<(), MshError> {
    let (array_rva, call_rva) = if kind == 4 {
        (0x20b3, 0x20be)
    } else {
        (0x243c, 0x2447)
    };
    let mut index = 0_i32;
    while index < host.child_count_14() {
        let child = child_id(host, index, array_rva, call_rva)?;
        let source = source_id(host);
        host.notify(child, source, kind, scene, arithmetic)?;
        index = index.wrapping_add(1);
    }
    Ok(())
}

fn inverse(source: [u32; 16], stack: &mut X87Stack) -> Result<[u32; 16], MshError> {
    let mut factors = source;
    let mut pivots = [0; 4];
    let mut sign = 0;
    factor_17ee0(&mut factors, &mut pivots, &mut sign, stack)
        .map_err(|error| MshError::InvalidGeometry(error.to_string()))?;
    let mut result = [0; 16];
    for column in 0..4 {
        let mut rhs = [0; 4];
        rhs[column] = 0x3f80_0000;
        solve_26a0(&factors, &pivots, &mut rhs, stack)
            .map_err(|error| MshError::InvalidGeometry(error.to_string()))?;
        for row in 0..4 {
            result[row * 4 + column] = rhs[row];
        }
    }
    Ok(result)
}

fn compose_local(
    scene: &mut SceneTransform,
    inverse: &[u32; 16],
    right: SceneMatrixSlot,
    mxcsr: &mut u32,
) {
    // Distinct offsets select the unaligned Ngi32 path. Both native paths
    // perform the same row operations.
    let mut memory = [0; 200];
    for (word, bytes) in inverse.iter().zip(memory[72..136].chunks_exact_mut(4)) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    for (word, bytes) in scene
        .matrix(right)
        .iter()
        .zip(memory[136..200].chunks_exact_mut(4))
    {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    compose(&mut memory, 8, 72, 136, mxcsr);
    scene.local = std::array::from_fn(|index| {
        let at = 8 + index * 4;
        u32::from_le_bytes(memory[at..at + 4].try_into().unwrap())
    });
}

fn apply_inverse(
    scene: &mut SceneTransform,
    host: &mut impl SceneSetHost,
    arithmetic: &mut SceneArithmetic<'_>,
    request: SceneMatrixRequest,
    right: SceneMatrixSlot,
) -> Result<(), MshError> {
    let source = host.query(request, scene, arithmetic)?;
    let words = match source {
        SceneMatrixSource::SceneSlot(slot) => *scene.matrix(slot),
        SceneMatrixSource::Words(words) => words,
    };
    let inverse = inverse(words, arithmetic.stack)?;
    compose_local(scene, &inverse, right, arithmetic.mxcsr);
    Ok(())
}

/// AniMesh.dll RVA 0x1fb0. Sets selector 0, 1 or 2 and dispatches the native
/// notifications. The initial ready byte controls the pre/post notifications.
///
/// # Errors
/// Returns an error at a missing input, provider or receiver, or propagates a
/// virtual-call or matrix error. Writes made before the error remain visible.
pub fn set_scene_matrix_1fb0(
    scene: &mut SceneTransform,
    selector: u32,
    input: SceneSetInput,
    arithmetic: &mut SceneArithmetic<'_>,
    host: &mut impl SceneSetHost,
) -> Result<(), MshError> {
    let (latch, slot, compare_rva) = match selector {
        0 => (
            scene.relative_ready,
            Some(SceneMatrixSlot::Relative),
            0x2053,
        ),
        1 => (scene.local_ready, Some(SceneMatrixSlot::Local), 0x2024),
        2 => (scene.world_ready, Some(SceneMatrixSlot::World), 0x1ff5),
        _ => (1, None, 0),
    };
    if latch != 0 {
        if let Some(slot) = slot {
            if input_words(scene, host, input, compare_rva)? == *scene.matrix(slot) {
                return Ok(());
            }
        }
        notify_self(scene, host, arithmetic, 8, 0x208a)?;
        notify_parent(scene, host, arithmetic, 0)?;
        notify_children(scene, host, arithmetic, 4)?;
    }

    let parent = scene.parent.filter(|id| *id != 0);
    if parent.is_none() {
        copy_input(scene, host, input, SceneMatrixSlot::Local, 0x20df)?;
        copy_input(scene, host, input, SceneMatrixSlot::Relative, 0x20ee)?;
        copy_input(scene, host, input, SceneMatrixSlot::World, 0x20fd)?;
        scene.local_ready = 1;
        scene.relative_ready = 1;
    } else if let Some(parent) = parent {
        match selector {
            0 => {
                copy_input(scene, host, input, SceneMatrixSlot::Relative, 0x230b)?;
                let joint = scene.joint;
                scene.relative_ready = 1;
                if joint == -1 {
                    copy_input(scene, host, input, SceneMatrixSlot::Local, 0x2329)?;
                } else {
                    let provider = scene
                        .provider
                        .filter(|id| *id != 0)
                        .ok_or_else(|| missing(0x2341, "null joint provider"))?;
                    apply_inverse(
                        scene,
                        host,
                        arithmetic,
                        SceneMatrixRequest::Joint {
                            provider,
                            joint,
                            selector: 0,
                        },
                        SceneMatrixSlot::Relative,
                    )?;
                }
            }
            1 => {
                let joint = scene.joint;
                copy_input(scene, host, input, SceneMatrixSlot::Local, 0x22c9)?;
                scene.local_ready = 1;
                if joint == -1 {
                    copy_input(scene, host, input, SceneMatrixSlot::Relative, 0x22e4)?;
                    scene.relative_ready = 1;
                } else {
                    scene.relative_ready = 0;
                }
            }
            2 => {
                copy_input(scene, host, input, SceneMatrixSlot::World, 0x2138)?;
                let joint = scene.joint;
                let request = if joint == -1 {
                    SceneMatrixRequest::Parent {
                        parent,
                        selector: 2,
                    }
                } else {
                    let provider = scene
                        .provider
                        .filter(|id| *id != 0)
                        .ok_or_else(|| missing(0x221f, "null joint provider"))?;
                    SceneMatrixRequest::Joint {
                        provider,
                        joint,
                        selector: 2,
                    }
                };
                apply_inverse(scene, host, arithmetic, request, SceneMatrixSlot::World)?;
                if joint == -1 {
                    scene.relative = scene.local;
                    scene.relative_ready = 1;
                }
            }
            _ => return Ok(()),
        }
    }

    let mut index = 0_i32;
    while index < host.child_count_14() {
        let child = child_id(host, index, 0x23f0, 0x23f4)?;
        host.invalidate_child(child, scene, arithmetic)?;
        index = index.wrapping_add(1);
    }
    if latch != 0 {
        notify_self(scene, host, arithmetic, 9, 0x2413)?;
        notify_parent(scene, host, arithmetic, 1)?;
        notify_children(scene, host, arithmetic, 5)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
