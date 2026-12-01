//! Resolve projectile contacts against the damageable nodes of a root model.

use crate::{
    projectile::{segment_sphere_fraction, ProjectileNode},
    turret_aim::hull_local_point,
    weapon_pose::WeaponPoses,
    Engine, LoadedMissionState, MissionAssets, MissionControlNodeProviderTableStatus, ObjectHandle,
    TransformState,
};
use fparkan_animation::NodePoseBuffer;
use fparkan_assets::PreparedModel;
use fparkan_msh::{
    node38_fallback_hierarchy, query_slot_segment, selected_slot, Group, Lod, ModelAsset, NodeId,
    SegmentQueryMasks,
};
use fparkan_render::LegacyIron3dEulerTransform;

/// Visible chassis nodes exhausted in live warbots, in mission-object and local MSH order.
pub fn depleted_chassis_nodes(engine: &Engine) -> impl Iterator<Item = (usize, usize)> + '_ {
    depleted_warbot_nodes(engine)
        .filter_map(|(object, component, node)| (component == 0).then_some((object, node)))
}

/// Exhausted nodes of live warbots, with their component and local MSH node indices.
pub fn depleted_warbot_nodes(engine: &Engine) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    engine.loaded.iter().flat_map(|mission| {
        mission
            .control_device_tables
            .iter()
            .filter_map(|table| {
                let index = usize::try_from(table.original_id?.0).ok()?;
                if mission.object_drafts.get(index)?.unit_dat_header_flags
                    != Some(super::boarding::WARBOT_CLASS)
                    || fparkan_world::transform_state(&engine.world, table.handle).is_err()
                {
                    return None;
                }
                let MissionControlNodeProviderTableStatus::Available(rows) =
                    &table.node_provider_status
                else {
                    return None;
                };
                Some((index, rows))
            })
            .flat_map(|(index, rows)| {
                rows.iter()
                    .skip(1)
                    .filter(|row| row.current_flags.is_some_and(|flags| flags & 0x12 == 0x10))
                    .map(move |row| (index, row.unit_component_index, row.source_row_index))
            })
    })
}

pub(super) fn chassis_part_contact(
    mission: &LoadedMissionState,
    index: usize,
    handle: ObjectHandle,
    state: TransformState,
    segment: [[f32; 3]; 2],
    (center, radius): ([f32; 3], f32),
    sphere_fraction: Option<f32>,
    poses: Option<&WeaponPoses>,
) -> Option<(f32, Option<ProjectileNode>)> {
    let rows = mission
        .control_device_tables
        .iter()
        .find(|table| table.handle == handle)
        .and_then(|table| match &table.node_provider_status {
            MissionControlNodeProviderTableStatus::Available(rows) => Some(rows),
            MissionControlNodeProviderTableStatus::Unavailable(_) => None,
        });
    let Some(rows) = rows.filter(|rows| {
        rows.first()
            .is_some_and(|root| root.initial_mesh_state.is_some())
    }) else {
        return Some((sphere_fraction?, None));
    };
    let viable = |row: &crate::MissionControlNodeProviderRow| {
        f32::from_bits(row.current_amount_bits) > 0.0
            && row.current_flags.is_some_and(|flags| flags & 0x10 == 0)
    };
    let chassis = sphere_fraction.and_then(|_| {
        root_triangle_hit(&mission.mission_assets, index, state, segment, |node| {
            rows.get(node as usize)
                .filter(|row| {
                    row.unit_component_index == 0
                        && row.source_row_index == node as usize
                        && viable(row)
                })
                .map(|_| Lod(0))
        })
        .map(|(fraction, node)| (fraction, ProjectileNode::Chassis(node)))
    });
    let mounted = poses.and_then(|poses| {
        mounted_triangle_hit(
            &mission.mission_assets,
            index,
            state,
            segment,
            poses,
            rows,
            viable,
        )
    });
    if let Some((fraction, node)) = chassis
        .into_iter()
        .chain(mounted)
        .min_by(|a, b| a.0.total_cmp(&b.0))
    {
        return Some((fraction, Some(node)));
    }
    // shortcut: keep the hull sphere for unresolved mounted geometry, but
    // give the chassis mesh priority until the projectile exits the sphere.
    sphere_fraction?;
    let [start, end] = segment;
    if (0..3)
        .map(|axis| (end[axis] - center[axis]).powi(2))
        .sum::<f32>()
        <= radius * radius
    {
        return None;
    }
    let reverse = segment_sphere_fraction([end, start], center, radius)?;
    Some((1.0 - reverse, None))
}

fn mounted_triangle_hit(
    assets: &MissionAssets,
    object: usize,
    state: TransformState,
    segment: [[f32; 3]; 2],
    poses: &WeaponPoses,
    rows: &[crate::MissionControlNodeProviderRow],
    viable: impl Fn(&crate::MissionControlNodeProviderRow) -> bool,
) -> Option<(f32, ProjectileNode)> {
    let max_scale = state
        .scale
        .map(f32::from_bits)
        .into_iter()
        .map(f32::abs)
        .fold(0.0, f32::max);
    segment_sphere_fraction(
        segment,
        state.position.map(f32::from_bits),
        poses.mounted_radius * max_scale,
    )?;
    let to_local = |point| hull_local_point(state, point);
    let hull_segment = [to_local(segment[0])?, to_local(segment[1])?];
    assets
        .visuals_for_object(object)
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(component, &visual)| {
            let model = &assets
                .model_by_id(assets.visual_by_id(visual)?.model_id?)?
                .validated;
            let hierarchy = poses.model_hierarchy(component)?;
            let map = |p| poses.model_point_on_hull(component, p);
            segment_sphere_fraction(
                hull_segment,
                map(model.bounding_sphere_center)?,
                model.bounding_sphere_radius,
            )?;
            let origin = map([0.0; 3])?;
            let basis = [
                map([1.0, 0.0, 0.0])?,
                map([0.0, 1.0, 0.0])?,
                map([0.0, 0.0, 1.0])?,
            ];
            let model_segment = hull_segment.map(|point| {
                basis.map(|axis| {
                    (0..3)
                        .map(|i| (axis[i] - origin[i]) * (point[i] - origin[i]))
                        .sum()
                })
            });
            let start = rows.partition_point(|row| row.unit_component_index < component);
            let end = rows.partition_point(|row| row.unit_component_index <= component);
            let local = rows.get(start..end)?;
            let key = |node| {
                local
                    .iter()
                    .position(|row| row.source_row_index == node as usize && viable(row))
            };
            let (fraction, node) = triangle_hit(
                model,
                hierarchy,
                model_segment,
                [1.0; 3],
                squared_length(model_segment),
                |node| key(node).map(|_| Lod(0)),
            )?;
            Some((
                fraction,
                ProjectileNode::Mounted(u32::try_from(start + key(node)?).ok()?),
            ))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

pub(super) fn root_model(assets: &MissionAssets, index: usize) -> Option<&PreparedModel> {
    let visual = assets.visual_by_id(*assets.visuals_for_object(index).first()?)?;
    assets.model_by_id(visual.model_id?)
}

pub(super) fn root_triangle_hit(
    assets: &MissionAssets,
    index: usize,
    state: TransformState,
    segment: [[f32; 3]; 2],
    node_stage: impl Fn(u32) -> Option<Lod>,
) -> Option<(f32, u32)> {
    let model = &root_model(assets, index)?.validated;
    // shortcut: use root MSH fallback poses until combat shares live component transforms.
    let poses = node38_fallback_hierarchy(model)?;
    model_triangle_hit(model, poses, state, segment, node_stage)
}

pub(super) fn model_triangle_hit(
    model: &ModelAsset,
    poses: NodePoseBuffer,
    state: TransformState,
    segment: [[f32; 3]; 2],
    node_stage: impl Fn(u32) -> Option<Lod>,
) -> Option<(f32, u32)> {
    let root = LegacyIron3dEulerTransform {
        translation: state.position.map(f32::from_bits),
        orientation_radians: state.orientation.map(f32::from_bits),
    }
    .try_row_major()?;
    let scale = state.scale.map(f32::from_bits);
    let mut body_segment = segment;
    for (local, point) in body_segment.iter_mut().zip(segment) {
        let [x, y, z] = [point[0] - root[3], point[1] - root[7], point[2] - root[11]];
        for i in 0..3 {
            local[i] = (root[i] * x + root[i + 4] * y + root[i + 8] * z) / scale[i];
        }
    }
    triangle_hit(
        model,
        &poses,
        body_segment,
        scale,
        squared_length(segment),
        node_stage,
    )
}

fn squared_length(segment: [[f32; 3]; 2]) -> f32 {
    (0..3)
        .map(|i| (segment[1][i] - segment[0][i]).powi(2))
        .sum()
}

fn triangle_hit(
    model: &ModelAsset,
    poses: &NodePoseBuffer,
    body_segment: [[f32; 3]; 2],
    scale: [f32; 3],
    squared_length: f32,
    node_stage: impl Fn(u32) -> Option<Lod>,
) -> Option<(f32, u32)> {
    if squared_length == 0.0 {
        return None;
    }
    poses
        .poses
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(i, pose)| {
            let node = NodeId(u32::try_from(i).ok()?);
            let slot = selected_slot(model, node, node_stage(node.0)?, Group(0))?;
            let mut inverse = pose;
            inverse.translation = [0.0; 3];
            for component in &mut inverse.rotation[..3] {
                *component = -*component;
            }
            let endpoints = body_segment.map(|point| {
                inverse.transform_point(std::array::from_fn(|axis| {
                    point[axis] - pose.translation[axis]
                }))
            });
            let hit =
                query_slot_segment(model, node, slot, endpoints, SegmentQueryMasks::default())
                    .ok()??;
            let body_hit = pose.transform_point(hit.position);
            let distance: f32 = (0..3)
                .map(|axis| ((body_hit[axis] - body_segment[0][axis]) * scale[axis]).powi(2))
                .sum();
            Some(((distance / squared_length).sqrt(), node.0))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}
