use std::sync::Arc;

use fparkan_fx::shadow::{ShadowBatch, ShadowNode};
use fparkan_msh::{draw_batches, selected_slot, Group, Lod, NodeId};
use fparkan_x87::ngi32::compose::product;

use super::{
    component_mount_matrix, matrix_to_row_major, node38_pose_from_hierarchy,
    node38_pose_relative_to_root_from_hierarchy, node_pose_row_major, LegacyIron3dEulerTransform,
    ModelAsset, NodePoseBuffer, VulkanNodePose,
};

// Terrain.dll RVA 0x30d81..0x30f60, AniMesh.dll RVA 0x124d0.
pub(super) fn append_component_nodes(
    nodes: &mut Vec<ShadowNode>,
    model: &ModelAsset,
    component_index: usize,
    root_transform: LegacyIron3dEulerTransform,
    scale: [f32; 3],
    hierarchy: Option<&NodePoseBuffer>,
    mount: Option<VulkanNodePose>,
) -> Result<(), String> {
    if model.node_stride != 38 {
        return Err(format!(
            "AniMesh.dll RVA 0x124d0: unsupported node stride {}",
            model.node_stride
        ));
    }
    for node_index in usize::from(mount.is_some())..model.node_count {
        let node = NodeId(
            u32::try_from(node_index)
                .map_err(|_| format!("AniMesh.dll RVA 0x124d0: node {node_index} exceeds u32"))?,
        );
        let world_from_local =
            world_from_local(root_transform, scale, hierarchy, mount, node_index)?;
        let mut batches = Vec::new();
        for lod in 0..=4 {
            let Some(slot) = selected_slot(model, node, Lod(0), Group(lod)) else {
                continue;
            };
            let draw_batches = draw_batches(model, slot).map_err(|error| {
                format!(
                    "Terrain.dll RVA 0x30f60: node {node_index}, slot {}: {error}",
                    slot.0
                )
            })?;
            for batch in draw_batches {
                let positions = model
                    .positions
                    .get(batch.base_vertex as usize..)
                    .and_then(|tail| tail.get(..usize::from(batch.vertex_count)))
                    .ok_or_else(|| {
                        format!("Terrain.dll RVA 0x30f60: node {node_index}, slot {}: {} positions from {} exceed Res3", slot.0, batch.vertex_count, batch.base_vertex)
                    })?;
                let indices = model
                    .indices
                    .get(batch.index_start as usize..)
                    .and_then(|tail| tail.get(..usize::from(batch.index_count)))
                    .ok_or_else(|| {
                        format!("Terrain.dll RVA 0x30f60: node {node_index}, slot {}: {} indices from {} exceed Res6", slot.0, batch.index_count, batch.index_start)
                    })?;
                batches.push(ShadowBatch {
                    lod,
                    positions: positions.to_vec(),
                    indices: indices.to_vec(),
                });
            }
        }
        nodes.push(ShadowNode {
            component_index,
            node_index,
            world_from_local,
            batches: Arc::from(batches),
        });
    }
    Ok(())
}

// Terrain.dll RVA 0x30f29 supplies the matrix for Ngi32.dll RVA 0x10820.
pub(super) fn world_from_local(
    root_transform: LegacyIron3dEulerTransform,
    scale: [f32; 3],
    hierarchy: Option<&NodePoseBuffer>,
    mount: Option<VulkanNodePose>,
    node_index: usize,
) -> Result<[f32; 16], String> {
    let pose = hierarchy
        .and_then(|hierarchy| {
            if mount.is_some() {
                node38_pose_relative_to_root_from_hierarchy(hierarchy, node_index)
            } else {
                node38_pose_from_hierarchy(hierarchy, node_index)
            }
        })
        .ok_or_else(|| {
            format!("Terrain.dll RVA 0x30f29: missing Node38 pose for node {node_index}")
        })?;
    let mut world = root_transform
        .try_row_major()
        .ok_or_else(|| "Terrain.dll RVA 0x30f29: invalid shadow root transform".to_string())?;
    let mut mxcsr = 0x1f80;
    if let Some(mount) = mount {
        world = product(
            &world,
            &matrix_to_row_major(component_mount_matrix(mount)),
            &mut mxcsr,
        );
    }
    world = product(
        &world,
        &matrix_to_row_major(node_pose_row_major(pose)),
        &mut mxcsr,
    );
    for (column, factor) in scale.into_iter().enumerate() {
        for row in world.chunks_exact_mut(4).take(3) {
            row[column] *= factor;
        }
    }
    Ok(world)
}
