use super::evaluate::node_local_matrix_12560;
use super::sample::{interpolate_rotation_15d80, NodeSampleInput};
use super::{NodePosePhase, PoseInterpolation, PoseNodeCache};
use crate::animesh::runtime_node::RuntimeNodeProperties;
use crate::animesh::VisibleNodeTable;
use crate::MshError;
use fparkan_x87::{
    ngi32::fast::{matrix_product_1c620, quaternion_matrix_17d70},
    X87Stack,
};

const NONE: u32 = u32::MAX;
const C3: u16 = 0x4000;
const ONE: u32 = 0x3f80_0000;

/// Matrix and node fields read by the AniMesh pose traversal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoseMatrixNode {
    pub component: u32,
    pub authored_node: u32,
    pub sampled_phases: [u32; 2],
    pub local: [u32; 16],
    pub model: [u32; 16],
    pub world: [u32; 16],
    pub world_quaternions: [[u32; 4]; 2],
}

/// Live mesh fields and ordered positions. The property, phase and cache
/// slices use the same global node indices as `matrices`.
pub struct PoseMatrixMesh<'a> {
    pub matrices: &'a mut [PoseMatrixNode],
    pub properties: &'a mut [RuntimeNodeProperties],
    pub phases: &'a mut [NodePosePhase],
    pub caches: &'a mut [PoseNodeCache],
    pub visible: &'a mut VisibleNodeTable,
    pub interpolation: &'a mut PoseInterpolation,
    pub world_dirty: &'a mut u8,
    pub root_world: &'a mut [u32; 16],
    pub scale: Option<[u32; 3]>,
}

fn missing(rva: u32, field: &'static str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {rva:#x}: {field}"))
}

fn ordered(mesh: &PoseMatrixMesh<'_>, index: usize, rva: u32) -> Result<usize, MshError> {
    let node = mesh
        .visible
        .stored_ordinal(index)
        .ok_or_else(|| missing(rva, "ordered node"))?;
    if node >= mesh.matrices.len()
        || node >= mesh.properties.len()
        || node >= mesh.caches.len()
        || node >= mesh.phases.len()
    {
        return Err(missing(rva, "node fields"));
    }
    Ok(node)
}

fn mark_change(changed: &mut [u32], count: &mut usize, index: usize) -> Result<(), MshError> {
    let slot = changed
        .get_mut(*count)
        .ok_or_else(|| missing(0xc050, "changed node storage"))?;
    *slot = index as u32;
    *count += 1;
    Ok(())
}

fn sampled_phases(pairs: [[u32; 2]; 2], alpha: u32, stack: &mut X87Stack) -> [u32; 2] {
    pairs.map(|[old, new]| {
        stack.fld_m32(alpha);
        stack.fld_m32(ONE);
        stack.fsub_st0_st(1);
        stack.fmul_m32(old);
        stack.fxch(1);
        stack.fmul_m32(new);
        stack.faddp_st1();
        stack.fstp_m32()
    })
}

#[allow(clippy::too_many_arguments)]
fn refresh_local_sample<'m>(
    mesh: &mut PoseMatrixMesh<'_>,
    source: &impl Fn(u32) -> Option<NodeSampleInput<'m>>,
    index: usize,
    shared_phases: [u32; 2],
    sample_scale: u32,
    stack: &mut X87Stack,
    cell: &mut u32,
    mxcsr: &mut u32,
) -> Result<(), MshError> {
    let node = &mut mesh.matrices[index];
    let (requested, weight) = if mesh.properties[index].own_phases != 0 {
        let p = mesh.phases[index];
        (sampled_phases(p.phase_words, p.alpha, stack), p.weight)
    } else {
        (shared_phases, mesh.interpolation.weight)
    };
    stack.fld_m32(node.sampled_phases[0]);
    let matches = stack.fcomp_m32(requested[0]) & C3 != 0 && {
        stack.fld_m32(node.sampled_phases[1]);
        stack.fcomp_m32(requested[1]) & C3 != 0
    };
    if matches {
        return Ok(());
    }

    let source = source(node.component).ok_or_else(|| missing(0x12560, "node source"))?;
    node.local = node_local_matrix_12560(
        source,
        node.authored_node,
        requested,
        weight,
        sample_scale,
        stack,
        cell,
        mxcsr,
    )?
    .words;
    node.sampled_phases = requested;
    if let Some(scale) = mesh.scale {
        // AniMesh.dll RVA 0xb600 shares its column transfer with Control.
        let translation =
            fparkan_x87::control::detachment::matrix_column_d500(stack, &node.local, 3);
        for ((column, value), scale) in [3, 7, 11].into_iter().zip(translation).zip(scale) {
            stack.fld_m32(value);
            stack.fmul_m32(scale);
            node.local[column] = stack.fstp_m32();
        }
    }
    Ok(())
}

fn product(a: &[u32; 16], b: &[u32; 16], mxcsr: &mut u32, stack: &mut X87Stack) -> [u32; 16] {
    let mut memory = [0; 192];
    for (word, output) in a.iter().chain(b).zip(memory[..128].chunks_exact_mut(4)) {
        output.copy_from_slice(&word.to_le_bytes());
    }
    matrix_product_1c620(&mut memory, 128, 0, 64, mxcsr, stack);
    std::array::from_fn(|index| {
        let at = 128 + index * 4;
        u32::from_le_bytes(memory[at..at + 4].try_into().unwrap())
    })
}

fn correct_world_rotation(
    node: &mut PoseMatrixNode,
    child: bool,
    alpha: u32,
    stack: &mut X87Stack,
    cell: &mut u32,
    mxcsr: &mut u32,
) {
    stack.fld_m32(alpha);
    let ratio = stack.fstp_m32();
    let [a, b] = node.world_quaternions;
    let rotation = interpolate_rotation_15d80(a, b, ratio, cell, mxcsr, stack);
    let saved = [3, 7, 11].map(|column| {
        let value = node.world[column];
        if child {
            stack.fld_m32(value);
            stack.fstp_m32()
        } else {
            value
        }
    });
    let mut memory = [0; 80];
    for (word, output) in rotation.into_iter().zip(memory[..16].chunks_exact_mut(4)) {
        output.copy_from_slice(&word.to_le_bytes());
    }
    quaternion_matrix_17d70(&mut memory, 0, 16, stack);
    let rotation = std::array::from_fn(|index| {
        let at = 16 + index * 4;
        u32::from_le_bytes(memory[at..at + 4].try_into().unwrap())
    });
    node.world = product(&rotation, &node.world, mxcsr, stack);
    [node.world[3], node.world[7], node.world[11]] = saved;
}

/// AniMesh.dll RVA 0x8b30. The callback is the `0xae10` boundary. The changed
/// indices passed to it are positions in the ordered table, including when
/// that table differs from the global node indices. Both callbacks share the
/// arithmetic state with the operations before and after them.
///
/// # Errors
/// A missing native node/source or insufficient changed-node storage stops at
/// the corresponding operation. The caller's world notification may fail.
#[allow(clippy::too_many_arguments)]
pub fn refresh_node_matrices_8b30<'a>(
    mesh: &mut PoseMatrixMesh<'a>,
    sources: &[Option<NodeSampleInput<'_>>],
    sample_scale: u32,
    changed: &mut [u32],
    stack: &mut X87Stack,
    cell: &mut u32,
    mxcsr: &mut u32,
    notify: impl FnMut(
        &mut PoseMatrixMesh<'a>,
        u32,
        &[u32],
        &mut X87Stack,
        &mut u32,
        &mut u32,
    ) -> Result<(), MshError>,
) -> Result<(), MshError> {
    refresh_with_models_8b30(
        mesh,
        |id| sources.get(id as usize).copied().flatten(),
        sample_scale,
        changed,
        stack,
        cell,
        mxcsr,
        notify,
    )
}

/// AniMesh.dll RVA 0x8b30. Resolve the authored source only when a node
/// actually needs to sample new keys. A clean pose needs no model lookups.
///
/// # Errors
/// As for [`refresh_node_matrices_8b30`], partial writes survive an error.
#[allow(clippy::too_many_arguments)]
pub fn refresh_with_models_8b30<'a, 'm>(
    mesh: &mut PoseMatrixMesh<'a>,
    source: impl Fn(u32) -> Option<NodeSampleInput<'m>>,
    sample_scale: u32,
    changed: &mut [u32],
    stack: &mut X87Stack,
    cell: &mut u32,
    mxcsr: &mut u32,
    mut notify: impl FnMut(
        &mut PoseMatrixMesh<'a>,
        u32,
        &[u32],
        &mut X87Stack,
        &mut u32,
        &mut u32,
    ) -> Result<(), MshError>,
) -> Result<(), MshError> {
    let count = mesh.visible.active().len();
    if count == 0 {
        return Ok(());
    }
    let mut change_count = 0;

    if mesh.interpolation.dirty != 0 {
        let phases = sampled_phases(
            mesh.interpolation.phase_words,
            mesh.interpolation.alpha,
            stack,
        );
        let first = ordered(mesh, 0, 0x8ba2)?;
        let start = if mesh.properties[first].parent == NONE {
            if mesh.caches[first].valid == 0 {
                refresh_local_sample(
                    mesh,
                    &source,
                    first,
                    phases,
                    sample_scale,
                    stack,
                    cell,
                    mxcsr,
                )?;
                let node = &mut mesh.matrices[first];
                [node.local[3], node.local[7], node.local[11]] = [0; 3];
                node.model = node.local;
                mark_change(changed, &mut change_count, 0)?;
            }
            1
        } else {
            0
        };

        for index in start..count {
            let node = ordered(mesh, index, 0x8de5)?;
            let sample = mesh.caches[node].valid == 0;
            let parent = mesh.properties[node].parent as usize;
            let parent_valid = mesh
                .caches
                .get(parent)
                .ok_or_else(|| missing(0x8e07, "parent cache"))?
                .valid;
            if parent_valid == 0 {
                mesh.caches[node].valid = 0;
            }
            if mesh.caches[node].valid != 0 {
                continue;
            }
            if sample {
                refresh_local_sample(
                    mesh,
                    &source,
                    node,
                    phases,
                    sample_scale,
                    stack,
                    cell,
                    mxcsr,
                )?;
                mark_change(changed, &mut change_count, index)?;
            }
            let parent = &mesh
                .matrices
                .get(parent)
                .ok_or_else(|| missing(0x9002, "parent matrix"))?
                .model;
            mesh.matrices[node].model = product(parent, &mesh.matrices[node].local, mxcsr, stack);
        }
    }

    if mesh.interpolation.dirty != 0 || *mesh.world_dirty != 0 {
        notify(mesh, 4, &changed[..change_count], stack, cell, mxcsr)?;
        let first = ordered(mesh, 0, 0x9064)?;
        let start = if mesh.properties[first].parent == NONE {
            if *mesh.world_dirty != 0 || mesh.caches[first].valid == 0 {
                let node = &mut mesh.matrices[first];
                node.world = product(mesh.root_world, &node.model, mxcsr, stack);
                if mesh.properties[first].world_rotation != 0 {
                    correct_world_rotation(
                        node,
                        false,
                        mesh.interpolation.alpha,
                        stack,
                        cell,
                        mxcsr,
                    );
                }
                mesh.caches[first].valid = 1;
            }
            1
        } else {
            0
        };
        let all_nodes = *mesh.world_dirty != 0;
        for index in start..count {
            let id = ordered(mesh, index, 0x9175)?;
            if !all_nodes && mesh.caches[id].valid != 0 {
                continue;
            }
            let parent = mesh.properties[id].parent as usize;
            let parent = &mesh
                .matrices
                .get(parent)
                .ok_or_else(|| missing(0x91a3, "parent world matrix"))?
                .world;
            let world = product(parent, &mesh.matrices[id].local, mxcsr, stack);
            let node = &mut mesh.matrices[id];
            node.world = world;
            if mesh.properties[id].world_rotation != 0 {
                correct_world_rotation(node, true, mesh.interpolation.alpha, stack, cell, mxcsr);
            }
            mesh.caches[id].valid = 1;
        }
        notify(mesh, 5, &changed[..change_count], stack, cell, mxcsr)?;
    }
    mesh.interpolation.dirty = 0;
    *mesh.world_dirty = 0;
    Ok(())
}

#[cfg(test)]
mod tests;
