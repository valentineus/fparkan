use super::*;
use fparkan_assets::PreparedControlTypedRecord;
use fparkan_msh::ModelCameras;
use fparkan_render_vulkan::{project_cockpit_msh, project_cockpit_msh_with_nodes};
use fparkan_terrain::packet_queue::EffectLayer;
use std::collections::BTreeMap;
use std::ops::Range;

#[derive(Default)]
pub(super) struct CockpitGeometry {
    bindings: BTreeMap<(usize, usize), Binding>,
    active: Option<(usize, usize)>,
    pub(super) near_draw_before: usize,
}

struct Binding {
    camera: u32,
    cameras: ModelCameras,
    registered: bool,
    building_root: bool,
    vertices: Range<usize>,
    draws: Range<usize>,
    layers: Vec<u8>,
}

impl Drop for Binding {
    fn drop(&mut self) {
        // Control.dll RVA 0x2349a: detach the camera from its model.
        if self.registered {
            let eax = self
                .cameras
                .remove_camera_5fa0(self.camera)
                .expect("Control.dll RVA 0x2349a / AniMesh.dll RVA 0x5fa0: remove model camera");
            eprintln!("ngi32_coverage animesh_camera action=remove camera={:08x} eax={eax:08x} n={} cap={}", self.camera, self.cameras.count(), self.cameras.capacity());
        }
    }
}

// AniMesh.dll RVA 0x3158..0x31cf. Only the Unit DAT high-bit
// building class satisfies the agent-kind comparison in 0x101d0.
fn cockpit_class_is_three(draft: &MissionObjectDraft) -> bool {
    draft
        .unit_dat_header_flags
        .is_some_and(|flags| flags & 0x80000000 != 0)
}

fn cockpit_draft(
    drafts: &[MissionObjectDraft],
    local: usize,
    first: usize,
    component: usize,
) -> Result<&MissionObjectDraft, String> {
    drafts.get(local).ok_or_else(|| {
        format!(
            "AniMesh.dll RVA 0x101d0: missing cockpit draft {}:{component}",
            first + local
        )
    })
}

// AniMesh.dll RVA 0x101d0: group 4, LOD 0. Each emitted node slot
// contributes a consecutive sequence of draw ranges with a single mode.
fn cockpit_packet_modes(
    model: &fparkan_msh::ModelAsset,
    nodes: &[fparkan_msh::NodeId],
    mut class_is_three: impl FnMut() -> bool,
) -> Result<Vec<u32>, String> {
    let mut modes = Vec::with_capacity(nodes.len());
    for slot_nodes in nodes.chunk_by(|left, right| left == right) {
        let node = slot_nodes[0];
        let flags = fparkan_msh::node38_metadata(model, node)
            .ok_or_else(|| format!("AniMesh.dll RVA 0x101d0: missing Node38 {node:?}"))?
            .header_flags;
        let mode = fparkan_msh::packet_mode(4, flags, &mut class_is_three);
        modes.extend(std::iter::repeat_n(mode, slot_nodes.len()));
    }
    Ok(modes)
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
    let device = camera.camera_device(&engine).unwrap();
    assert_eq!(
        device.factory_provenance.unit_component_index,
        camera.component_index
    );
    assert_eq!(
        &device.coefficient_bits.unwrap()[..3],
        &[0x3dcc_cccd, 0x447a_0000, 0x3fa6_6666]
    );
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
    fn sample_cockpit_sights(
        &self,
        engine: &Engine,
        frame: &FrameResult,
        cockpit: StartingCockpit,
    ) -> Option<RawCameraTransform> {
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
        translation[2] += fparkan_runtime::player_walk_camera_lift(engine, cockpit);
        let fixed_turret = fparkan_runtime::bunker_control::aim(engine, cockpit).is_some();
        let hull = LegacyIron3dEulerTransform {
            translation,
            orientation_radians: state.orientation.map(f32::from_bits),
        };
        let scale = state.scale.map(f32::from_bits);
        if fixed_turret {
            let assets = fparkan_runtime::loaded_mission_assets(engine)?;
            let control = assets
                .object_component_controls
                .get(cockpit.object_index)?
                .get(cockpit.component_index)?
                .as_ref()?;
            fixed_turret_sights(hull, scale, hierarchy, mount, control)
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
            )
        }
    }

    pub(super) fn select_cockpit_frame(
        &mut self,
        cockpit: StartingCockpit,
        viewport: [f32; 2],
    ) -> Result<Option<PreviewCameraFrame>, String> {
        let Some(frame) = self.mission_frame.as_ref() else {
            return Ok(None);
        };
        let engine = self
            .mission_engine
            .as_ref()
            .ok_or("Control.dll RVA 0x238b0: no mission")?;
        let Some(sights) = self.sample_cockpit_sights(engine, frame, cockpit) else {
            return Ok(None);
        };
        let device = cockpit.camera_device(engine).ok_or_else(|| {
            format!(
                "iron3d.dll RVA 0x7eac0: no camera device for {:?} component {}",
                cockpit.handle, cockpit.component_index
            )
        })?;
        // Control.dll RVA 0x238b0 reads the effective coefficients at +0x54.
        let &[near, far, fov, ..] = device
            .coefficient_bits
            .as_ref()
            .ok_or("Control.dll RVA 0x21d00: no camera coefficients")?;
        let sights_q = sights
            .try_view_input()
            .ok_or("Control.dll RVA 0x234c0: invalid sights matrix")?;
        let [view_yaw, view_pitch] = frame.player_view_offset_bits.map(f32::from_bits);
        let camera = sights
            .with_cockpit_yaw(view_yaw)
            .and_then(|camera| camera.with_cockpit_pitch(view_pitch))
            .ok_or("Control.dll RVA 0x23788: invalid camera rotation")?;
        let viewport = [0, 0, viewport[0] as i32, viewport[1] as i32];
        let mut frame = PreviewCameraFrame::from_terrain_sample(
            camera,
            LegacyD3d7Projection {
                viewport,
                near_plane: 0.5,
                far_plane: 700.0,
                field_of_view_radians: f32::from_bits(fov),
            },
        )
        .ok_or_else(|| {
            format!(
                "Control.dll RVA 0x238b0: invalid projection, FOV {fov:08x}, viewport {viewport:?}"
            )
        })?;
        frame.cockpit_projection = Some(CockpitTerrainProjection {
            object: cockpit.handle,
            component_index: cockpit.component_index,
            words: [near, far, fov],
        });
        self.player_aim_direction = Some([sights_q[0], sights_q[4], sights_q[8]]);
        Ok(Some(frame))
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
        let drafts = loaded_mission_object_drafts(engine)
            .ok_or("AniMesh.dll RVA 0x101d0: missing mission object drafts")?;
        let mut geometry = Self::prepare_objects(
            assets,
            drafts,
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
        )?;
        geometry.near_draw_before = preview.mesh.draw_ranges.len();
        Ok(geometry)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_objects(
        assets: &MissionAssets,
        drafts: &[MissionObjectDraft],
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
                let Some(_) = cockpit_projection_record(control) else {
                    continue;
                };
                let Some(model) = models[component].as_ref() else {
                    continue;
                };
                let Some(poses) = pose_buffers[local][component].as_ref() else {
                    continue;
                };
                let mount = mount_poses[local][component];
                let (mut projected, nodes) = project_cockpit_msh_with_nodes(
                    &model.model,
                    model.root_transform,
                    model.owner_scale,
                    poses,
                    mount,
                )
                .map_err(|error| format!("project cockpit model {object}:{component}: {error}"))?;
                let camera = u32::try_from(geometry.bindings.len())
                    .ok()
                    .and_then(|count| count.checked_add(1))
                    .ok_or("Control.dll RVA 0x2399a: prepared model camera ID overflow")?;
                let vertex_start = mesh.vertices.len();
                let draw_start = mesh.draw_ranges.len();
                let draft = cockpit_draft(drafts, local, first, component)?;
                let mut binding = Binding {
                    camera,
                    cameras: ModelCameras::default(),
                    registered: false,
                    building_root: component == 0 && cockpit_class_is_three(draft),
                    vertices: vertex_start..vertex_start,
                    draws: draw_start..draw_start,
                    layers: Vec::new(),
                };
                if projected.draw_ranges.is_empty() {
                    geometry.bindings.insert((object, component), binding);
                    continue;
                }
                let handedness = native_msh_handedness(model.root_transform, model.owner_scale);
                let owner_scope = u32::try_from(object + 1)
                    .map_err(|_| "cockpit light owner exceeds GPU scope range".to_string())?;
                if nodes.len() != projected.draw_ranges.len() {
                    return Err("AniMesh.dll RVA 0x101d0: missing cockpit draw nodes".into());
                }
                let modes =
                    cockpit_packet_modes(&model.model, &nodes, || cockpit_class_is_three(draft))?;
                let mut layers = Vec::with_capacity(modes.len());
                for (range, mode) in projected.draw_ranges.iter_mut().zip(modes) {
                    if mode == 0 {
                        // Class 3 follows the ordinary world queue, where
                        // the effective material and alpha select row 0 or 5.
                        layers.push(0);
                    } else {
                        let route = fparkan_terrain::camera_layer::packet_route(mode, || {
                            unreachable!(
                                "Terrain.dll RVA 0x296f0: near mode cannot query materials"
                            )
                        });
                        layers.push(route.row);
                        range.pipeline_state.depth = match (route.depth_test, route.depth_write) {
                            (1, 1) => LegacyDepthMode::TestWrite,
                            (0, 0) => LegacyDepthMode::Disabled,
                            _ => return Err("Terrain.dll RVA 0x296f0: invalid near depth".into()),
                        };
                    }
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
                if draws.len() != layers.len() {
                    return Err(
                        "AniMesh.dll RVA 0x101d0: cockpit range mapping changed on append".into(),
                    );
                }
                for range in draws.clone() {
                    handedness_by_range.insert(range, handedness);
                    if model.model.type16_present {
                        type16_ranges.insert(range);
                    }
                }
                binding.vertices.end = mesh.vertices.len();
                binding.draws = draws;
                binding.layers = layers;
                geometry.bindings.insert((object, component), binding);
            }
        }
        Ok(geometry)
    }

    pub(super) fn extend(&mut self, mut other: Self) -> Result<(), String> {
        let offset = u32::try_from(self.bindings.len())
            .map_err(|_| "Control.dll RVA 0x2399a: prepared model camera ID overflow")?;
        for (key, binding) in &mut other.bindings {
            if self.bindings.contains_key(key) || binding.registered || binding.cameras.count() != 0
            {
                return Err(format!(
                    "Control.dll RVA 0x2399a: duplicate or already registered binding {key:?}"
                ));
            }
            binding.camera = binding
                .camera
                .checked_add(offset)
                .ok_or("Control.dll RVA 0x2399a: prepared model camera ID overflow")?;
        }
        self.bindings.extend(other.bindings);
        Ok(())
    }

    pub(super) fn offset_geometry(&mut self, offsets: super::live_factory_scene::SceneOffsets) {
        for binding in self.bindings.values_mut() {
            offsets.vertices(&mut binding.vertices);
            offsets.ranges(&mut binding.draws);
        }
    }

    pub(super) fn sync_cameras(&mut self, removed: &HashSet<usize>) -> Result<(), String> {
        for (&(object, component), binding) in &mut self.bindings {
            let available = !removed.contains(&object);
            if available && !binding.registered {
                // Control.dll RVA 0x2399a / AniMesh.dll RVA 0x5ec0.
                let eax = binding
                    .cameras
                    .add_camera_5ec0(binding.camera)
                    .map_err(|error| {
                        format!("Control.dll RVA 0x2399a / AniMesh.dll RVA 0x5ec0: {error}")
                    })?;
                binding.registered = true;
                eprintln!("ngi32_coverage animesh_camera action=add model={object} component={component} camera={:08x} eax={eax:08x} n={} cap={}", binding.camera, binding.cameras.count(), binding.cameras.capacity());
            } else if !available && binding.registered {
                // Control.dll RVA 0x2349a / AniMesh.dll RVA 0x5fa0.
                let eax = binding
                    .cameras
                    .remove_camera_5fa0(binding.camera)
                    .map_err(|error| {
                        format!("Control.dll RVA 0x2349a / AniMesh.dll RVA 0x5fa0: {error}")
                    })?;
                binding.registered = false;
                eprintln!("ngi32_coverage animesh_camera action=remove model={object} component={component} camera={:08x} eax={eax:08x} n={} cap={}", binding.camera, binding.cameras.count(), binding.cameras.capacity());
                if self.active == Some((object, component)) {
                    self.active = None;
                }
            }
        }
        Ok(())
    }

    pub(super) fn select(&mut self, cockpit: StartingCockpit) -> Result<(), String> {
        let key = (cockpit.object_index, cockpit.component_index);
        let Some(camera) = self
            .bindings
            .get(&key)
            .filter(|binding| binding.registered)
            .map(|binding| binding.camera)
        else {
            self.clear();
            return Ok(());
        };
        // AniMesh.dll RVA 0x14bdb: call slot +0x88 and TEST AL, AL.
        // A registration belongs to only one prepared model instance.
        let mut selected = None;
        for (&key, binding) in &self.bindings {
            let eax = binding.cameras.has_camera_5f60(camera);
            if eax as u8 != 0 {
                if selected.is_some() {
                    return Err(format!(
                        "AniMesh.dll RVA 0x5f60: camera {camera:08x} registered to multiple models"
                    ));
                }
                selected = Some((key, eax));
            }
        }
        let active = selected.map(|(key, _)| key);
        if active != self.active {
            if let Some(((object, component), eax)) = selected {
                eprintln!("ngi32_coverage animesh_camera action=select model={object} component={component} camera={camera:08x} eax={eax:08x} group=4");
            }
        }
        self.active = active;
        Ok(())
    }

    pub(super) fn clear(&mut self) {
        self.active = None;
    }

    // AniMesh.dll RVA 0x151c3 passes group == 4. The root CBuilding
    // uses Terrain.dll RVA 0x349bd..0x349c1, which passes zero instead.
    pub(super) fn effect_layer(&self, object: usize, component: usize) -> EffectLayer {
        let key = (object, component);
        let close_view = self.active == Some(key)
            && self
                .bindings
                .get(&key)
                .is_some_and(|binding| !binding.building_root);
        // Terrain.dll RVA 0x27ec1..0x27ed5, initial model CShade layer.
        let mut layer = EffectLayer {
            table: 1,
            row: 6,
            test_off: 0,
        };
        layer.select_28280(u32::from(close_view));
        layer
    }

    pub(super) fn update(
        &self,
        geometry: &[Vec<Option<DynamicComponentGeometry>>],
        pose_buffers: &[Vec<Option<NodePoseBuffer>>],
        mount_poses: &[Vec<Option<VulkanNodePose>>],
        vertices: &mut [VulkanStaticVertex],
        placements: &HashMap<usize, SampledPlacement>,
    ) -> Result<(), String> {
        let Some((object, component)) = self.active else {
            return Ok(());
        };
        let binding = &self.bindings[&(object, component)];
        if binding.draws.is_empty() {
            return Ok(());
        }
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

    fn active_layers(&self) -> Option<(Range<usize>, &[u8], usize)> {
        self.active.and_then(|key| {
            let binding = &self.bindings[&key];
            (!binding.draws.is_empty()).then(|| {
                (
                    binding.draws.clone(),
                    binding.layers.as_slice(),
                    self.near_draw_before,
                )
            })
        })
    }

    pub(super) fn apply(&self, renderer: &mut VulkanSmokeRenderer) -> Result<(), String> {
        renderer
            .set_cockpit_layers(self.active_layers())
            .map_err(|error| format!("set cockpit layers: {error}"))?;
        for (key, binding) in &self.bindings {
            if self.active == Some(*key) {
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

#[cfg(test)]
mod camera_tests;

#[test]
fn cockpit_class_gate_uses_local_draft_even_for_shared_asset_row() {
    let make_draft = |flags| MissionObjectDraft {
        original_id: None,
        resource_name_raw: Vec::new(),
        raw_after_resource: 0,
        identity_or_clan_raw: 0,
        raw_after_name: 0,
        unit_dat_header_flags: flags,
        position: [0.0; 3],
        orientation_raw: [0.0; 3],
        scale: [1.0; 3],
        visual_ids: Vec::new(),
        properties: Vec::new(),
        unit_components: Vec::new(),
    };
    let drafts = [make_draft(Some(0)), make_draft(Some(0x80000000))];
    // The local draft lookup is independent of the shared prepared asset row.
    for (local, expected) in [false, true].into_iter().enumerate() {
        assert_eq!(
            cockpit_class_is_three(cockpit_draft(&drafts, local, 100, 0).unwrap()),
            expected
        );
    }
    assert!(cockpit_draft(&drafts, 2, 100, 0).is_err());
    assert!(!cockpit_class_is_three(&make_draft(None)));
    assert!(!cockpit_class_is_three(&make_draft(Some(0x7fffffff))));
    assert!(cockpit_class_is_three(&make_draft(Some(u32::MAX))));
}

#[test]
fn cockpit_mode_queries_class_once_per_emitted_slot() {
    let mut model = fparkan_msh::ModelAsset {
        node_stride: 38,
        node_count: 2,
        nodes_raw: vec![0; 76],
        bounding_sphere_center: [0.0; 3],
        bounding_sphere_radius: 0.0,
        slots: Vec::new(),
        positions: Vec::new(),
        normals: None,
        uv0: None,
        uv1: None,
        type16_present: false,
        indices: Vec::new(),
        batches: Vec::new(),
        triangle_descriptors: None,
        node_names: None,
        hero_exit_points: Vec::new(),
        hallway: Default::default(),
        animation: None,
    };
    model.nodes_raw[38] = 0x20;
    let nodes = [
        fparkan_msh::NodeId(0),
        fparkan_msh::NodeId(0),
        fparkan_msh::NodeId(1),
    ];
    let mut queries = 0;
    let modes = cockpit_packet_modes(&model, &nodes, || {
        queries += 1;
        false
    })
    .unwrap();
    assert_eq!(modes, [1, 1, 2]);
    assert_eq!(queries, 1);
}
