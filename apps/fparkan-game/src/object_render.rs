//! Build mission object batches from the same AniMesh and Control inputs at startup and during play.

use super::*;

#[derive(Default)]
pub(super) struct ObjectRenderParts {
    pub(super) native_handedness_by_range: HashMap<usize, i8>,
    pub(super) type16_present_ranges: HashSet<usize>,
    pub(super) ambient_effect_slots: Vec<AmbientEffectGpuSlot>,
    pub(super) pending_control_bases: Vec<PendingControlEffectBasis>,
    pub(super) control_point_light_slots: Vec<ControlEffectSlot>,
    pub(super) control_sound_slots: Vec<ControlSoundSlot>,
    pub(super) unsupported_control_sounds: usize,
    pub(super) component_pose_buffers_by_object: Vec<Vec<Option<NodePoseBuffer>>>,
    pub(super) component_mount_poses_by_object: Vec<Vec<Option<VulkanNodePose>>>,
    pub(super) dynamic_component_geometry_by_object: Vec<Vec<Option<DynamicComponentGeometry>>>,
    pub(super) building_collision_bindings: Vec<BuildingCollisionBinding>,
    pub(super) control_animation_instances_by_object: Vec<Vec<Option<ControlAnimationInstance>>>,
    pub(super) dynamic_shadow_casters: Vec<DynamicShadowCaster>,
    pub(super) sun_occlusion_range_indices: Vec<usize>,
    pub(super) shadow_casters: Vec<ShadowCaster>,
    pub(super) model_lod_bounds: HashMap<usize, object_lod::ObjectLodBounds>,
    pub(super) model_lod_masks: HashMap<usize, u8>,
    pub(super) mesh_components: usize,
    /// The wear set of each rendered object component (its material rows
    /// and LIGHTMAPS rows), in build order; the sets of one object belong
    /// to one material manager.
    pub(super) wear_requests: Vec<world3d_system::WearRequest>,
    pub(super) effect_slots: Vec<world3d_system::EffectSlotBinding>,
}

pub(super) struct ObjectRenderBuilder<'a> {
    pub(super) parts: ObjectRenderParts,
    mesh: &'a mut VulkanStaticMesh,
    materials: &'a mut Vec<VulkanStaticMaterial>,
    material_animations: &'a mut Vec<MaterialAnimationBinding>,
    effect_documents: HashMap<String, FxDocument>,
    effect_materials: EffectMaterials,
    effect_wears: super::effect_wears::EffectWearBuilder,
    shared_models: HashMap<fparkan_assets::AssetId<PreparedModel>, Arc<ModelAsset>>,
    caster_start: usize,
    robot_shadows: bool,
}

impl<'a> ObjectRenderBuilder<'a> {
    pub(super) fn new(
        root: &Path,
        mesh: &'a mut VulkanStaticMesh,
        materials: &'a mut Vec<VulkanStaticMaterial>,
        material_animations: &'a mut Vec<MaterialAnimationBinding>,
        caster_start: usize,
        robot_shadows: bool,
    ) -> Self {
        Self {
            parts: ObjectRenderParts::default(),
            mesh,
            materials,
            material_animations,
            effect_documents: HashMap::new(),
            effect_materials: EffectMaterials::new(root),
            effect_wears: super::effect_wears::EffectWearBuilder::new(root),
            shared_models: HashMap::new(),
            caster_start,
            robot_shadows,
        }
    }

    pub(super) fn into_parts(mut self) -> ObjectRenderParts {
        self.parts
            .effect_slots
            .extend(self.effect_materials.take_slots());
        self.parts
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn append(
        &mut self,
        root: &Path,
        assets: &MissionAssets,
        object_index: usize,
        asset_row: usize,
        mission_root: &MissionObjectDraft,
        static_animation_frame: Option<u16>,
        static_material_phase: Option<u16>,
        live_roots: bool,
        cockpit: Option<StartingCockpit>,
        build_collision: bool,
    ) -> Result<(), String> {
        let visual_ids = assets.visuals_for_object(asset_row);
        let records = &mission_root.unit_components;
        let tree = if records.is_empty() {
            None
        } else {
            Some(unit_component_tree(records).map_err(|error| {
                format!("decode unit component tree for mission object {object_index}: {error}")
            })?)
        };
        if let Some(tree) = tree.as_ref() {
            if tree.len() != visual_ids.len() {
                return Err(format!(
                    "mission object {object_index} unit tree has {} records but {} visuals",
                    tree.len(),
                    visual_ids.len()
                ));
            }
        }
        let component_refs = visual_ids
            .iter()
            .map(|visual_id| {
                let visual = assets.visual_by_id(*visual_id).ok_or_else(|| {
                    format!(
                        "static preview root {object_index} references unknown visual {visual_id:?}"
                    )
                })?;
                let model = visual
                    .model_id
                    .map(|model_id| {
                        assets.model_by_id(model_id).ok_or_else(|| {
                            format!(
                                "static preview visual {visual_id:?} references unknown model {model_id:?}"
                            )
                        })
                    })
                    .transpose()?;
                Ok((visual, model))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let component_controls = assets.object_component_controls.get(asset_row);
        if component_controls.is_some_and(|controls| controls.len() != component_refs.len()) {
            return Err(format!(
                "mission object {object_index} has {} visuals but {} component controls",
                component_refs.len(),
                component_controls.map_or(0, Vec::len)
            ));
        }
        let root_native_kind = component_refs
            .first()
            .and_then(|(visual, _)| native_shadow_kind(visual.source_type));
        // GOG's building shadow flag defaults to off. Sun occlusion uses its own list.
        let root_projected_shadow_kind =
            root_native_kind.filter(|&kind| self.robot_shadows && kind == 4);
        let root_sun_eligible = native_sun_object_kind_eligible(
            component_refs
                .first()
                .and_then(|(visual, _)| visual.source_type),
        );
        let mut root_shadow_triangles = Vec::new();
        let mut root_shadow_nodes = Vec::new();
        let mut root_shadow_spheres = Vec::new();
        let mut root_shadow_sphere_sources = Vec::new();
        let mut root_shadow_draw_range_indices = Vec::new();
        let mut component_mount_poses = vec![None; component_refs.len()];
        let mut component_pose_buffers = vec![None; component_refs.len()];
        let mut dynamic_component_geometry = vec![None; component_refs.len()];
        let mut control_animation_instances = vec![None; component_refs.len()];
        let mut fx_list = super::effect_wears::FxMaterialList::default();
        for (component_index, (visual, model)) in component_refs.iter().enumerate() {
            let should_render = tree.as_ref().map_or(true, |_| {
                unit_component_is_visible(component_index, visual.source_type)
            });
            let control = component_controls
                .and_then(|controls| controls.get(component_index))
                .and_then(Option::as_ref);
            let Some(model) = *model else {
                if build_collision && root_native_kind == Some(3) && should_render {
                    return Err(format!(
                        "building collision object {object_index} component {component_index} has no model"
                    ));
                }
                if component_index == 0 {
                    if let Some(control) = control {
                        append_initial_control_effect_slots(
                            root,
                            mission_root,
                            object_index,
                            component_index,
                            control,
                            None,
                            None,
                            self.mesh,
                            self.materials,
                            self.material_animations,
                            &mut self.effect_documents,
                            &mut self.effect_materials,
                            &mut self.parts.pending_control_bases,
                            &mut self.parts.ambient_effect_slots,
                            &mut self.parts.control_point_light_slots,
                            &mut self.parts.control_sound_slots,
                            &mut self.parts.unsupported_control_sounds,
                        )?;
                    }
                }
                if let Some(control) = control {
                    self.effect_wears.component(
                        control,
                        world3d_system::WearManager::Object(object_index),
                        &mut fx_list,
                        &mut self.parts.wear_requests,
                    )?;
                }
                continue;
            };
            let component_bindings = component_controls
                .and_then(|controls| controls.get(component_index))
                .and_then(Option::as_ref)
                .map_or(&[][..], |control| control.bindings.as_slice());
            if static_animation_frame.is_none() {
                if let Some(control) = control {
                    control_animation_instances[component_index] = Some(ControlAnimationInstance {
                        control: control.clone(),
                        model: model.validated.clone(),
                        gate_values: initial_control_gate_values(control),
                        state: ControlInstanceState::default(),
                        last_sampled_node_times: Vec::new(),
                        reported_unsupported_fallback: false,
                        door_blends: Vec::new(),
                        walk: None,
                        wheels: if component_index == 0
                            && mission_root
                                .unit_dat_header_flags
                                .is_some_and(|class| class & 0x0100_0000 != 0)
                        {
                            fparkan_runtime::WheelAnimation::prepare(control, &model.validated)
                        } else {
                            None
                        },
                    });
                }
            }
            component_pose_buffers[component_index] = static_preview_component_pose_buffer(
                &model.validated,
                component_bindings,
                static_animation_frame,
            )?;
            let wheel_root = control_animation_instances[0]
                .as_ref()
                .is_some_and(|instance| instance.wheels.is_some());
            let timeline_moves_component = static_animation_frame.is_none()
                && (wheel_root
                    || control_tree_chain_animates(
                        component_index,
                        tree.as_deref(),
                        component_controls.map_or(&[][..], |controls| controls.as_slice()),
                        cockpit
                            .filter(|cockpit| cockpit.object_index == object_index)
                            .map(|cockpit| cockpit.component_index),
                        live_roots
                            && mission_root
                                .unit_dat_header_flags
                                .is_some_and(|class| class & 0x0100_0000 != 0),
                    ));
            // Native AniMesh only resolves global MSH node sockets for EXTO
            // geometry. Internal INTO components use controller/equipment
            // slots, whose `parent_or_link` values are not MSH node indices.
            // Do not ask the MSH hierarchy to resolve hidden internal parts.
            let mount_pose = match tree.as_deref().filter(|_| should_render) {
                Some(tree) => model_mounts::initial_mount(
                    component_index,
                    records,
                    tree,
                    &component_refs,
                    &component_pose_buffers,
                    &component_mount_poses,
                    static_animation_frame,
                )?,
                None => None,
            };
            if let Some(mount_pose) = mount_pose {
                component_mount_poses[component_index] = Some(mount_pose);
            }
            // External tree components have a recovered mount pose; flat
            // mission components and the root use the mission pose. Hidden
            // INTO slots use controller links rather than MSH sockets, so
            // their Control owner transform remains unresolved here.
            let owner_pose_available =
                component_index == 0 || tree.is_none() || mount_pose.is_some();
            if owner_pose_available {
                if let Some(control) = control {
                    append_initial_control_effect_slots(
                        root,
                        mission_root,
                        object_index,
                        component_index,
                        control,
                        component_pose_buffers[component_index].as_ref(),
                        mount_pose,
                        self.mesh,
                        self.materials,
                        self.material_animations,
                        &mut self.effect_documents,
                        &mut self.effect_materials,
                        &mut self.parts.pending_control_bases,
                        &mut self.parts.ambient_effect_slots,
                        &mut self.parts.control_point_light_slots,
                        &mut self.parts.control_sound_slots,
                        &mut self.parts.unsupported_control_sounds,
                    )?;
                }
            }

            let transform = LegacyIron3dEulerTransform {
                translation: mission_root.position,
                orientation_radians: mission_root.orientation_raw,
            };
            if build_collision && root_native_kind == Some(3) && should_render {
                let shared_model = self
                    .shared_models
                    .entry(model.id)
                    .or_insert_with(|| Arc::new(model.validated.clone()))
                    .clone();
                self.parts
                    .building_collision_bindings
                    .push(building_collision_binding(
                        object_index,
                        component_index,
                        format!("{:?}", model.source),
                        shared_model,
                        transform,
                        mission_root.scale,
                        mount_pose.is_some(),
                    )?);
            }
            if should_render {
                let pose_buffer = component_pose_buffers[component_index].as_ref();
                let mut component = match (pose_buffer, mount_pose, static_animation_frame) {
                    (Some(poses), Some(mount), _) => {
                        project_msh_to_static_mesh_in_world_space_with_node_pose_buffer_and_mount(
                            &model.validated,
                            transform,
                            mission_root.scale,
                            poses,
                            mount,
                        )
                    }
                    (Some(poses), None, _) => {
                        project_msh_to_static_mesh_in_world_space_with_node_pose_buffer(
                            &model.validated,
                            transform,
                            mission_root.scale,
                            poses,
                        )
                    }
                    (None, Some(mount), Some(frame)) => {
                        project_msh_to_static_mesh_in_world_space_with_node_sampled_poses_and_mount(
                            &model.validated,
                            transform,
                            mission_root.scale,
                            frame,
                            mount,
                        )
                    }
                    (None, Some(mount), None) => {
                        project_msh_to_static_mesh_in_world_space_with_node_fallback_poses_and_mount(
                            &model.validated,
                            transform,
                            mission_root.scale,
                            mount,
                        )
                    }
                    (None, None, Some(frame)) => {
                        project_msh_to_static_mesh_in_world_space_with_node_sampled_poses(
                            &model.validated,
                            transform,
                            mission_root.scale,
                            frame,
                        )
                    }
                    (None, None, None) => {
                        project_msh_to_static_mesh_in_world_space_with_node_fallback_poses(
                            &model.validated,
                            transform,
                            mission_root.scale,
                        )
                    }
                }
                .map_err(|err| format!("project mission MSH for Vulkan: {err}"))?;
                let base_range_count = component.draw_ranges.len();
                if root_projected_shadow_kind.is_some() {
                    root_shadow_triangles.extend(static_mesh_shadow_triangles(&component));
                    shadow_mesh::append_component_nodes(
                        &mut root_shadow_nodes,
                        &model.validated,
                        component_index,
                        transform,
                        mission_root.scale,
                        pose_buffer,
                        mount_pose,
                    )
                    .map_err(|error| {
                        format!(
                            "shadow object {object_index} component {component_index} ({:?}): {error}",
                            model.source
                        )
                    })?;
                }
                let damageable = live_roots && root_native_kind == Some(3);
                let mut damage_stages = if damageable {
                    fparkan_render_vulkan::append_msh_damage_stages(
                        &mut component, &model.validated, transform, mission_root.scale, pose_buffer, mount_pose,
                    )
                    .map_err(|error| format!("project building damage stages {object_index}:{component_index}: {error}"))?
                } else {
                    Vec::new()
                };
                let vertex_count = component.vertices.len();
                let original_ranges = component.draw_ranges.len();
                let range_start = self.mesh.draw_ranges.len();
                let world_lods = if root_native_kind.is_some() {
                    let variants = fparkan_render_vulkan::append_world_msh_lods(
                        &mut component,
                        &model.validated,
                        fparkan_render_vulkan::WorldLodPose {
                            transform,
                            scale: mission_root.scale,
                            hierarchy: pose_buffer,
                            frame: static_animation_frame,
                            mount: mount_pose,
                        },
                        damageable,
                        &damage_stages,
                    )
                    .map_err(|error| {
                        format!("project world LODs {object_index}:{component_index}: {error}")
                    })?;
                    let extra_vertices = component.vertices.len() - vertex_count;
                    let mut stages = Vec::new();
                    for mut draw in variants {
                        let extra = draw.state.ranges.start >= original_ranges;
                        draw.state.ranges.start += range_start;
                        draw.state.ranges.end += range_start;
                        if draw.groups != 0b1111 {
                            self.parts.model_lod_masks.extend(
                                draw.state.ranges.clone().map(|range| (range, draw.groups)),
                            );
                        }
                        if damageable || extra {
                            stages.push(draw.state);
                        }
                    }
                    (!stages.is_empty()).then_some(object_lod::WorldLodGeometry {
                        extra_vertices,
                        include_damage: damageable,
                        stages,
                    })
                } else {
                    None
                };
                let component_handedness = native_msh_handedness(transform, mission_root.scale);
                for range in &mut component.draw_ranges {
                    range.owner_scope = u32::try_from(object_index)
                        .ok()
                        .and_then(|index| index.checked_add(1))
                        .ok_or_else(|| "MSH light owner exceeds GPU scope range".to_string())?;
                    range.pipeline_state.cull =
                        native_msh_cull_mode(range.batch_flags, component_handedness);
                }
                if root_native_kind.is_some() {
                    let node1_pose = mount_pose.and_then(|_| match pose_buffer {
                        Some(poses) => node38_pose_relative_to_root_from_hierarchy(poses, 1),
                        None => node38_pose_relative_to_root(
                            &model.validated,
                            static_animation_frame,
                            1,
                        ),
                    });
                    if let Some(sphere) = mounted_shadow_sphere(
                        model.validated.bounding_sphere_center,
                        model.validated.bounding_sphere_radius,
                        mount_pose,
                        node1_pose,
                    ) {
                        root_shadow_spheres.push(sphere);
                        root_shadow_sphere_sources.push(DynamicShadowSphereSource {
                            component_index,
                            center: model.validated.bounding_sphere_center,
                            radius: model.validated.bounding_sphere_radius,
                            mounted: mount_pose.is_some(),
                        });
                    }
                }
                let selector_remap = static_preview_component_materials(
                    assets,
                    visual,
                    &component,
                    static_material_phase,
                    self.materials,
                    self.material_animations,
                    ModelMaterialStyle::Scene,
                )?;
                let lightmap_names = static_preview_lightmap_names(assets, visual)?;
                let mut lightmap_bindings = Vec::new();
                for stage in &mut damage_stages {
                    stage.ranges.start += range_start;
                    stage.ranges.end += range_start;
                }
                let vertex_start = self.mesh.vertices.len();
                append_static_preview_component_with_lightmaps(
                    self.mesh,
                    component,
                    &selector_remap,
                    Some(self.materials),
                    lightmap_names.len(),
                    &mut lightmap_bindings,
                    Some(self.material_animations),
                )?;
                // World3D 0x3f80 loads every material row and every
                // LIGHTMAPS row of the wear, whatever the draw ranges use.
                // The object is the material manager (AniMesh loads one
                // per object and adds each further wear set to it).
                let wear_rows = static_preview_wear_rows(assets, visual)?;
                if !wear_rows.is_empty() {
                    self.parts
                        .wear_requests
                        .push(world3d_system::WearRequest::new(
                            world3d_system::WearManager::Object(object_index),
                            wear_rows,
                            lightmap_names,
                            lightmap_bindings,
                        ));
                }
                for range_index in range_start..self.mesh.draw_ranges.len() {
                    self.parts
                        .native_handedness_by_range
                        .insert(range_index, component_handedness);
                    if model.validated.type16_present {
                        self.parts.type16_present_ranges.insert(range_index);
                    }
                }
                if root_projected_shadow_kind.is_some() {
                    root_shadow_draw_range_indices
                        .extend(range_start..range_start + base_range_count);
                }
                if live_roots || timeline_moves_component {
                    let parent_mount = tree
                        .as_ref()
                        .filter(|_| mount_pose.is_some())
                        .and_then(|nodes| nodes.get(component_index))
                        .and_then(|node| node.parent_index)
                        .filter(|parent_index| {
                            component_mount_poses[*parent_index].is_some()
                                || component_refs.get(*parent_index).is_some_and(
                                    |(parent_visual, _)| {
                                        unit_component_is_visible(
                                            *parent_index,
                                            parent_visual.source_type,
                                        )
                                    },
                                )
                        })
                        .map(|parent_index| {
                            let socket = usize::try_from(records[component_index].parent_or_link)
                                .expect("mount socket was validated above");
                            (parent_index, socket)
                        });
                    dynamic_component_geometry[component_index] = Some(DynamicComponentGeometry {
                        model: self
                            .shared_models
                            .entry(model.id)
                            .or_insert_with(|| Arc::new(model.validated.clone()))
                            .clone(),
                        animated: timeline_moves_component,
                        root_transform: transform,
                        owner_scale: mission_root.scale,
                        parent_mount,
                        vertex_start,
                        vertex_count,
                        #[cfg(windows)]
                        base_draws: range_start..range_start + base_range_count,
                        damage_stages,
                        world_lods,
                    });
                }
                if root_sun_eligible {
                    self.parts
                        .sun_occlusion_range_indices
                        .extend(range_start..self.mesh.draw_ranges.len());
                }
                self.parts.mesh_components += 1;
            }
            if let Some(control) = control {
                self.effect_wears.component(
                    control,
                    world3d_system::WearManager::Object(object_index),
                    &mut fx_list,
                    &mut self.parts.wear_requests,
                )?;
            }
        }
        let initial = LivePlacement {
            transform: LegacyIron3dEulerTransform {
                translation: mission_root.position,
                orientation_radians: mission_root.orientation_raw,
            },
            scale: mission_root.scale,
        };
        let animated = dynamic_component_geometry
            .iter()
            .flatten()
            .any(|c| c.animated);
        if let Some(bounds) = root_native_kind.and_then(|kind| {
            object_lod::ObjectLodBounds::new(
                kind,
                initial,
                animated,
                &root_shadow_spheres,
                root_shadow_sphere_sources.clone(),
            )
        }) {
            self.parts.model_lod_bounds.insert(object_index, bounds);
        }
        if let Some(native_kind) = root_projected_shadow_kind {
            let caster_id = u32::try_from(self.caster_start + self.parts.shadow_casters.len())
                .map_err(|_| "shadow caster id exceeds u32".to_string())?;
            let root_transform = initial.transform;
            if let Some(mut caster) = aggregate_shadow_caster(
                caster_id,
                native_kind,
                root_transform,
                mission_root.scale,
                root_shadow_triangles,
                &root_shadow_spheres,
            ) {
                caster.nodes = Some(root_shadow_nodes);
                if live_roots || animated {
                    let component_draw_range_indices = root_shadow_draw_range_indices
                        .into_iter()
                        .filter(|range_index| {
                            self.mesh
                                .draw_ranges
                                .get(*range_index)
                                .is_some_and(|range| range.index_count != 0)
                        })
                        .collect::<Vec<_>>();
                    if !component_draw_range_indices.is_empty() {
                        self.parts.dynamic_shadow_casters.push(DynamicShadowCaster {
                            caster_index: self.caster_start + self.parts.shadow_casters.len(),
                            object_index,
                            animated,
                            root_transform,
                            owner_scale: mission_root.scale,
                            initial_sphere: caster.sphere,
                            component_draw_range_indices,
                            component_spheres: root_shadow_sphere_sources.clone(),
                        });
                    }
                }
                self.parts.shadow_casters.push(caster);
            }
        }
        self.parts
            .component_pose_buffers_by_object
            .push(component_pose_buffers);
        self.parts
            .component_mount_poses_by_object
            .push(component_mount_poses);
        self.parts
            .dynamic_component_geometry_by_object
            .push(dynamic_component_geometry);
        self.parts
            .control_animation_instances_by_object
            .push(control_animation_instances);
        Ok(())
    }
}
