use super::*;
use fparkan_assets::PreparedControlTypedRecord;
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

fn cockpit_projection_record(
    control: &PreparedComponentControl,
) -> Option<&PreparedControlTypedRecord> {
    if let Some((record, _)) = fparkan_runtime::bunker_control::camera_binding(control) {
        return Some(record);
    }
    let point = control
        .point_list
        .as_ref()?
        .points
        .iter()
        .find(|point| point.name.split(|&byte| byte == 0).next() == Some(b"CameraCenter"))?;
    control.typed_records.iter().find(|record| {
        record.tag == 4 && Ok(record.fixed_words[1]) == u32::try_from(point.raw_signed_field_04)
    })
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

pub(super) fn fixed_turret_sights(
    hull: LegacyIron3dEulerTransform,
    scale: [f32; 3],
    hierarchy: &NodePoseBuffer,
    mount: Option<VulkanNodePose>,
    control: &PreparedComponentControl,
) -> Option<RawCameraTransform> {
    let (_, [origin, axis]) = fparkan_runtime::bunker_control::camera_binding(control)?;
    let point_pose = |point: &PreparedControlPoint| {
        let pose = control_effect_owner_node_pose(
            Some(hierarchy),
            mount.is_some(),
            usize::try_from(point.raw_signed_field_04).ok()?,
        )?;
        Some(mount.map_or(pose, |mount| compose_unit_pose(mount, pose)))
    };
    let axis_pose = point_pose(axis)?;
    let direction = rotate_unit_vector(axis.direction, axis_pose.rotation);
    let orientation = LegacyIron3dEulerTransform {
        translation: [0.0; 3],
        ..hull
    };
    let [fx, fy, fz] = normalize3(orientation.try_transform_scaled_point(direction, scale)?)?;
    let [lx, ly, lz] = normalize3([-fy, fx, 0.0])?;
    let [ux, uy, uz] = cross3([fx, fy, fz], [lx, ly, lz]);
    let origin_pose = point_pose(origin)?;
    let point = add3(
        origin_pose.translation,
        rotate_unit_vector(origin.position, origin_pose.rotation),
    );
    let [x, y, z] = hull.try_transform_scaled_point(point, scale)?;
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

#[cfg(test)]
#[test]
#[ignore = "requires licensed corpus"]
fn licensed_bunker_camera_pose() {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_mission_with_init_stubs(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Single.01/data.tma".into(),
            mode: MissionMode::SingleMission,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
    )
    .unwrap();
    let hero = starting_cockpit(&engine).unwrap();
    let target = mission_object_handle(&engine, fparkan_world::OriginalObjectId(0)).unwrap();
    let camera = fparkan_runtime::bunker_control::enter(&mut engine, hero, target).unwrap();
    let frame = fparkan_runtime::frame(&mut engine, 1).unwrap();
    let (_, root_pose) = frame
        .snapshot
        .transforms
        .iter()
        .find(|(handle, _)| *handle == target)
        .unwrap();
    let assets = fparkan_runtime::loaded_mission_assets(&engine).unwrap();
    let controls = &assets.object_component_controls[camera.object_index];
    let drafts = fparkan_runtime::loaded_mission_object_drafts(&engine).unwrap();
    let models = assets.visuals_for_object(camera.object_index);
    let poses = |component: usize| {
        let id = *models.get(component)?;
        let model = assets.model_by_id(assets.visual_by_id(id)?.model_id?)?;
        let control = controls.get(component)?.as_ref()?;
        static_preview_component_pose_buffer(&model.validated, &control.bindings, None)
            .ok()
            .flatten()
    };
    let control = controls[camera.component_index].as_ref().unwrap();
    assert_eq!(
        cockpit_projection_record(control).unwrap().fixed_words[1],
        1
    );
    let mount = node38_pose_from_hierarchy(
        &poses(0).unwrap(),
        drafts[camera.object_index].unit_components[camera.component_index].parent_or_link as usize,
    )
    .unwrap();
    let mut times: Vec<_> =
        fparkan_runtime::initial_component_node_times(control.model_node_count, &control.bindings)
            .unwrap()
            .into_iter()
            .map(|time| time.map(|time| time.0))
            .collect();
    fparkan_runtime::apply_autonomous_turret_pose(
        control,
        fparkan_runtime::bunker_control::aim(&engine, camera).unwrap(),
        &mut times,
    );
    let model_id = assets
        .visual_by_id(models[camera.component_index])
        .unwrap()
        .model_id
        .unwrap();
    let model = &assets.model_by_id(model_id).unwrap().validated;
    let times: Vec<_> = times
        .into_iter()
        .map(|time| time.map(AnimationTime))
        .collect();
    let turret = node38_sampled_hierarchy_at_times(model, &times).unwrap();
    let hull = LegacyIron3dEulerTransform {
        translation: root_pose.position.map(f32::from_bits),
        orientation_radians: root_pose.orientation.map(f32::from_bits),
    };
    let scale = root_pose.scale.map(f32::from_bits);
    let camera = fixed_turret_sights(hull, scale, &turret, Some(mount), control).unwrap();
    // GOG single mission, fresh manual entry, Terrain selector 0 in world space.
    let expected_position = [656.79193, 1013.66034, 109.24036];
    let expected_forward = [0.8613678, -0.088612325, 0.4998814];
    let forward = [0, 4, 8].map(|index| f32::from_bits(camera.words[index]));
    let mesh = project_cockpit_msh(model, hull, scale, &turret, Some(mount)).unwrap();
    assert!(!mesh.draw_ranges.is_empty());
    assert!(
        length3(sub3(camera.translation(), expected_position)).unwrap() < 0.01,
        "{camera:?}"
    );
    assert!(
        length3(sub3(forward, expected_forward)).unwrap() < 0.005,
        "{forward:?}"
    );
}

impl StaticVulkanApp {
    pub(super) fn select_cockpit_frame(
        &mut self,
        cockpit: StartingCockpit,
        viewport: [f32; 2],
    ) -> Option<PreviewCameraFrame> {
        let frame = self.mission_frame.as_ref()?;
        let (_, state) = frame
            .snapshot
            .transforms
            .iter()
            .find(|(handle, _)| *handle == cockpit.handle)?;
        let hierarchy = self
            .component_pose_buffers
            .get(cockpit.object_index)?
            .get(cockpit.component_index)?
            .as_ref()?;
        let mount = self
            .component_mount_poses
            .get(cockpit.object_index)?
            .get(cockpit.component_index)?
            .as_ref()
            .copied();
        if cockpit.component_index != 0 && mount.is_none() {
            return None;
        }
        let mut translation = state.position.map(f32::from_bits);
        if let Some(engine) = &self.mission_engine {
            translation[2] += fparkan_runtime::player_walk_camera_lift(engine, cockpit);
        }
        let [view_yaw, view_pitch] = frame.player_view_offset_bits.map(f32::from_bits);
        let fixed_turret = self
            .mission_engine
            .as_ref()
            .is_some_and(|engine| fparkan_runtime::bunker_control::aim(engine, cockpit).is_some());
        let hull = LegacyIron3dEulerTransform {
            translation,
            orientation_radians: state.orientation.map(f32::from_bits),
        };
        let scale = state.scale.map(f32::from_bits);
        let sights = if fixed_turret {
            let engine = self.mission_engine.as_ref()?;
            let assets = fparkan_runtime::loaded_mission_assets(engine)?;
            let control = assets
                .object_component_controls
                .get(cockpit.object_index)?
                .get(cockpit.component_index)?
                .as_ref()?;
            fixed_turret_sights(hull, scale, hierarchy, mount, control)?
        } else {
            let pose = control_effect_owner_node_pose(
                Some(hierarchy),
                mount.is_some(),
                cockpit.node_index,
            )?;
            let pose = mount.map_or(pose, |mount| compose_unit_pose(mount, pose));
            let point = add3(
                pose.translation,
                rotate_unit_vector(cockpit.node_point, pose.rotation),
            );
            cockpit_sights(
                hull,
                scale,
                point,
                pose.rotation,
                (!self.uses_automatic_weapons()).then(|| f32::from_bits(frame.player_pitch_bits)),
            )?
        };
        let sights_view = sights.try_direct3d7_view_row_major()?;
        let camera = sights
            .with_cockpit_yaw(view_yaw)?
            .with_cockpit_pitch(view_pitch)?;
        let viewport = [0, 0, viewport[0] as i32, viewport[1] as i32];
        let frame = PreviewCameraFrame::from_legacy_d3d7(
            camera,
            LegacyD3d7Projection {
                viewport,
                near_plane: 0.5,
                far_plane: 700.0,
                field_of_view_radians: 1.3,
            },
        )?;
        self.cockpit_geometry.select(cockpit, camera);
        self.player_aim_direction = Some([sights_view[2], sights_view[6], sights_view[10]]);
        Some(frame)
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
                let Some(record) = cockpit_projection_record(control) else {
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
                    ModelMaterialStyle::Scene,
                )?;
                if !static_preview_lightmap_names(assets, visual)?.is_empty() {
                    return Err(
                        "lightmapped cockpit model: World3D 0x4cb0 runs only for mission \
                                objects in the port"
                            .to_string(),
                    );
                }
                let vertex_start = mesh.vertices.len();
                let draw_start = mesh.draw_ranges.len();
                append_static_preview_component_with_lightmaps(
                    mesh,
                    projected,
                    &selectors,
                    Some(materials),
                    0,
                    &mut Vec::new(),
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
