use super::*;
use fparkan_render_vulkan::project_cockpit_msh;
use std::ops::Range;

#[derive(Default)]
pub(super) struct CockpitGeometry {
    bindings: HashMap<(usize, usize), Binding>,
    active: Option<((usize, usize), RawCameraTransform)>,
}

struct Binding {
    vertices: Range<usize>,
    draws: Range<usize>,
    projection: [f32; 3],
}

pub(super) fn cockpit_sights(
    hull: LegacyIron3dEulerTransform,
    scale: [f32; 3],
    point: [f32; 3],
    node_rotation: [f32; 4],
    manual_pitch: Option<f32>,
) -> Option<RawCameraTransform> {
    if let Some(pitch) = manual_pitch {
        return fparkan_render::forward_cockpit_camera(hull, scale, point)?
            .with_cockpit_pitch(pitch);
    }
    let [x, y, z] = hull.try_transform_scaled_point(point, scale)?;
    let hull_orientation = LegacyIron3dEulerTransform {
        translation: [0.0; 3],
        ..hull
    };
    let transform_axis = |axis| {
        hull_orientation
            .try_transform_scaled_point(rotate_unit_vector(axis, node_rotation), [1.0; 3])
    };
    let [fx, fy, fz] = transform_axis([0.0, 1.0, 0.0])?;
    let [lx, ly, lz] = transform_axis([-1.0, 0.0, 0.0])?;
    let [ux, uy, uz] = transform_axis([0.0, 0.0, 1.0])?;
    Some(RawCameraTransform {
        words: [
            fx, lx, ux, x, fy, ly, uy, y, fz, lz, uz, z, 0.0, 0.0, 0.0, 1.0,
        ]
        .map(f32::to_bits),
    })
}

#[cfg(test)]
#[test]
fn gunner_view_turns_with_the_camera_node() {
    let hull = LegacyIron3dEulerTransform {
        translation: [10.0, 0.0, 0.0],
        orientation_radians: [0.0; 3],
    };
    let half = std::f32::consts::FRAC_PI_4;
    let sights = cockpit_sights(
        hull,
        [1.0; 3],
        [0.0, 2.0, 3.0],
        [0.0, 0.0, half.sin(), half.cos()],
        None,
    )
    .unwrap();
    assert_eq!(sights.translation(), [10.0, 2.0, 3.0]);
    let forward = [0, 4, 8].map(|index| f32::from_bits(sights.words[index]));
    for (actual, expected) in forward.into_iter().zip([-1.0, 0.0, 0.0]) {
        assert!((actual - expected).abs() < 1e-6);
    }
}

impl CockpitGeometry {
    pub(super) fn prepare(
        engine: &Engine,
        preview: &mut StaticPreviewScene,
    ) -> Result<Self, String> {
        let Some(assets) = fparkan_runtime::loaded_mission_assets(engine) else {
            return Ok(Self::default());
        };
        Self::prepare_objects(
            assets,
            0,
            |object| object,
            &preview.dynamic_component_geometry,
            &preview.component_pose_buffers,
            &preview.component_mount_poses,
            &mut preview.mesh,
            &mut preview.materials,
            &mut preview.material_animations,
            &mut preview.native_handedness_by_range,
            &mut preview.type16_present_ranges,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_objects(
        assets: &MissionAssets,
        first: usize,
        asset_row: impl Fn(usize) -> usize,
        models: &[Vec<Option<DynamicComponentGeometry>>],
        pose_buffers: &[Vec<Option<NodePoseBuffer>>],
        mount_poses: &[Vec<Option<VulkanNodePose>>],
        mesh: &mut VulkanStaticMesh,
        materials: &mut Vec<VulkanStaticMaterial>,
        material_animations: &mut Vec<MaterialAnimationBinding>,
        handedness_by_range: &mut HashMap<usize, i8>,
        type16_ranges: &mut HashSet<usize>,
    ) -> Result<Self, String> {
        let mut geometry = Self::default();
        for (local, models) in models.iter().enumerate() {
            let object = first + local;
            let row = asset_row(object);
            let Some(controls) = assets.object_component_controls.get(row) else {
                continue;
            };
            for (component, control) in controls.iter().enumerate() {
                let Some(control) = control else { continue };
                let Some(node) = control
                    .point_list
                    .iter()
                    .flat_map(|list| &list.points)
                    .find(|point| {
                        point.name.split(|&byte| byte == 0).next() == Some(b"CameraCenter")
                    })
                else {
                    continue;
                };
                let Some(record) = control.typed_records.iter().find(|record| {
                    record.tag == 4
                        && Ok(record.fixed_words[1]) == u32::try_from(node.raw_signed_field_04)
                }) else {
                    continue;
                };
                let Some(model) = models[component].as_ref() else {
                    continue;
                };
                let Some(poses) = pose_buffers[local][component].as_ref() else {
                    continue;
                };
                let mount = mount_poses[local][component];
                let mut projected = project_cockpit_msh(
                    &model.model,
                    model.root_transform,
                    model.owner_scale,
                    poses,
                    mount,
                )
                .map_err(|error| format!("project cockpit model {object}:{component}: {error}"))?;
                if projected.draw_ranges.is_empty() {
                    continue;
                }
                let handedness = native_msh_handedness(model.root_transform, model.owner_scale);
                let owner_scope = u32::try_from(object + 1)
                    .map_err(|_| "cockpit light owner exceeds GPU scope range".to_string())?;
                for range in &mut projected.draw_ranges {
                    range.owner_scope = owner_scope;
                    range.pipeline_state.cull = native_msh_cull_mode(range.batch_flags, handedness);
                }
                let visual = assets
                    .visual_by_id(assets.visuals_for_object(row)[component])
                    .ok_or_else(|| format!("missing cockpit visual {object}:{component}"))?;
                let selectors = static_preview_component_materials(
                    assets,
                    visual,
                    &projected,
                    None,
                    materials,
                    material_animations,
                )?;
                let lightmaps = static_preview_lightmap_textures(assets, visual)?;
                let vertex_start = mesh.vertices.len();
                let draw_start = mesh.draw_ranges.len();
                append_static_preview_component_with_lightmaps(
                    mesh,
                    projected,
                    &selectors,
                    Some(materials),
                    &lightmaps,
                    Some(material_animations),
                )?;
                let draws = draw_start..mesh.draw_ranges.len();
                for range in draws.clone() {
                    handedness_by_range.insert(range, handedness);
                    if model.model.type16_present {
                        type16_ranges.insert(range);
                    }
                }
                geometry.bindings.insert(
                    (object, component),
                    Binding {
                        vertices: vertex_start..mesh.vertices.len(),
                        draws,
                        projection: std::array::from_fn(|axis| {
                            f32::from_bits(record.fixed_words[11 + axis])
                        }),
                    },
                );
            }
        }
        Ok(geometry)
    }

    pub(super) fn extend(&mut self, other: Self) {
        self.bindings.extend(other.bindings);
    }

    pub(super) fn offset_geometry(&mut self, offsets: super::live_factory_scene::SceneOffsets) {
        for binding in self.bindings.values_mut() {
            offsets.vertices(&mut binding.vertices);
            offsets.ranges(&mut binding.draws);
        }
    }

    pub(super) fn select(&mut self, cockpit: StartingCockpit, camera: RawCameraTransform) {
        let key = (cockpit.object_index, cockpit.component_index);
        self.active = self.bindings.contains_key(&key).then_some((key, camera));
    }

    pub(super) fn clear(&mut self) {
        self.active = None;
    }

    pub(super) fn update(
        &self,
        geometry: &[Vec<Option<DynamicComponentGeometry>>],
        pose_buffers: &[Vec<Option<NodePoseBuffer>>],
        mount_poses: &[Vec<Option<VulkanNodePose>>],
        vertices: &mut [VulkanStaticVertex],
        placements: &HashMap<usize, SampledPlacement>,
    ) -> Result<(), String> {
        let Some(((object, component), _)) = self.active else {
            return Ok(());
        };
        let binding = &self.bindings[&(object, component)];
        let model = geometry[object][component].as_ref().expect("cockpit model");
        let poses = pose_buffers[object][component]
            .as_ref()
            .expect("cockpit poses");
        let mount = mount_poses[object][component];
        let (transform, scale) = placements
            .get(&object)
            .map_or((model.root_transform, model.owner_scale), |sample| {
                (sample.pose.transform, sample.pose.scale)
            });
        let projected = project_cockpit_msh(&model.model, transform, scale, poses, mount)
            .map_err(|error| format!("update cockpit model {object}:{component}: {error}"))?;
        let destination = &mut vertices[binding.vertices.clone()];
        if destination.len() != projected.vertices.len() {
            return Err(format!(
                "cockpit model layout changed at {object}:{component}"
            ));
        }
        destination.copy_from_slice(&projected.vertices);
        Ok(())
    }

    pub(super) fn apply(
        &self,
        renderer: &mut VulkanSmokeRenderer,
        viewport: [f32; 2],
    ) -> Result<(), String> {
        let active = self.active.and_then(|(key, camera)| {
            let binding = &self.bindings[&key];
            let [near_plane, far_plane, field_of_view_radians] = binding.projection;
            let projection = LegacyD3d7Projection {
                viewport: [0, 0, viewport[0] as i32, viewport[1] as i32],
                near_plane,
                far_plane,
                field_of_view_radians,
            };
            VulkanStaticCamera::from_legacy_d3d7(camera, projection)
                .map(|camera| (binding.draws.clone(), camera))
        });
        let active_key = active.as_ref().and(self.active).map(|(key, _)| key);
        renderer
            .set_cockpit_camera(active)
            .map_err(|error| format!("set cockpit projection: {error}"))?;
        for (key, binding) in &self.bindings {
            if active_key == Some(*key) {
                continue;
            }
            for draw in binding.draws.clone() {
                renderer
                    .set_draw_range_index_count(draw, 0)
                    .map_err(|error| format!("hide inactive cockpit mesh: {error}"))?;
            }
        }
        Ok(())
    }
}
