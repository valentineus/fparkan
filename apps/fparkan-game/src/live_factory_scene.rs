//! Adds factory project models to the running mission's shared scene.

use super::{
    cockpit_geometry::CockpitGeometry,
    configure_world_material_categories,
    object_render::{ObjectRenderBuilder, ObjectRenderParts},
    projectile_render::{prepare_projectile_draw_into, ProjectileDraw},
    shield_effects::ShieldEffects,
    shot_sound, EffectMaterials, Op2SoundCommand, PlayerWeaponLayout, StaticVulkanApp,
};
use fparkan_runtime::{
    autodemo_projectile_types, autonomous_weapon_effects, loaded_mission_assets,
    loaded_mission_object_drafts, prepared_warbot_weapons,
};
use std::{collections::HashMap, path::Path};

struct FactorySceneExtension {
    parts: ObjectRenderParts,
    world_ranges: Vec<usize>,
    layouts: HashMap<usize, PlayerWeaponLayout>,
    projectile_draws: Vec<Option<ProjectileDraw>>,
    autonomous_draws: Vec<Option<ProjectileDraw>>,
    autonomous_sounds: Vec<Option<Op2SoundCommand>>,
    cockpits: CockpitGeometry,
    shields: ShieldEffects,
}

impl StaticVulkanApp {
    pub(super) fn append_factory_scene(&mut self, root: &Path) -> Result<(), String> {
        let engine = self
            .mission_engine
            .as_ref()
            .ok_or("mission is unavailable")?;
        let drafts = loaded_mission_object_drafts(engine).ok_or("missing mission drafts")?;
        let first = self.mission_render_roots.len();
        if first == drafts.len() {
            return Ok(());
        }
        let assets = loaded_mission_assets(engine).ok_or("missing mission assets")?;
        let renderer = self.renderer.as_mut().ok_or("renderer is unavailable")?;
        let first_range = self.mesh.draw_ranges.len();
        let first_material = self.materials.len();
        let first_animation = self.material_animations.len();
        let scratch_vertices = self.mesh.vertices.split_off(self.shadow_base_vertex);
        let scratch_indices = self.mesh.indices.split_off(self.shadow_base_index);

        let result = (|| {
            let mut builder = ObjectRenderBuilder::new(
                root,
                &mut self.mesh,
                &mut self.materials,
                &mut self.material_animations,
                self.shadow_casters.len(),
            );
            for (index, draft) in drafts.iter().enumerate().skip(first) {
                builder.append(root, assets, index, draft, None, None, true, None, true)?;
            }
            let mut parts = builder.parts;
            super::chassis_animation::connect_walking_objects(
                engine,
                first,
                &mut parts.control_animation_instances_by_object,
                &mut parts.dynamic_component_geometry_by_object,
                &mut parts.dynamic_shadow_casters,
            );
            let cockpits = CockpitGeometry::prepare_objects(
                assets,
                first,
                &parts.dynamic_component_geometry_by_object,
                &parts.component_pose_buffers_by_object,
                &parts.component_mount_poses_by_object,
                &mut self.mesh,
                &mut self.materials,
                &mut self.material_animations,
                &mut parts.native_handedness_by_range,
                &mut parts.type16_present_ranges,
            )?;
            let mut projectile_materials = EffectMaterials::new(root);
            let (layouts, projectile_draws) = super::projectile_render::prepare_player_draws(
                root,
                engine,
                prepared_warbot_weapons(engine).filter(|(index, _)| *index >= first),
                self.projectile_draws.len(),
                &mut self.mesh,
                &mut self.materials,
                &mut self.material_animations,
                &mut projectile_materials,
            );
            let mut prepare = |archive: &str, name: &str, capacity: &dyn Fn(u32) -> u32| {
                let result = prepare_projectile_draw_into(
                    root,
                    engine,
                    archive,
                    name,
                    capacity,
                    &mut self.mesh,
                    &mut self.materials,
                    &mut self.material_animations,
                    &mut projectile_materials,
                );
                match result {
                    Ok(draw) => draw,
                    Err(error) => {
                        eprintln!("factory_projectile_layout_unavailable projectile={name} reason={error}");
                        None
                    }
                }
            };
            let autonomous_draws = autodemo_projectile_types(engine)
                .iter()
                .skip(self.autodemo_draws.len())
                .map(|kind| prepare(&kind.archive, &kind.name, &|_| kind.capacity))
                .collect::<Vec<_>>();
            let autonomous_sounds = autonomous_weapon_effects(engine)
                .iter()
                .skip(self.autonomous_shot_sounds.len())
                .map(|(archive, name)| shot_sound::load(root, archive, name))
                .collect::<Vec<_>>();
            let shields = ShieldEffects::prepare_sources(
                root,
                fparkan_runtime::shield_effect_sources(engine).filter(|(index, _)| *index >= first),
                &mut self.mesh,
                &mut self.materials,
                &mut self.material_animations,
            )?;
            let fx_ranges = parts
                .ambient_effect_slots
                .iter()
                .flat_map(|slot| {
                    std::iter::once(slot.range.range_index).chain(
                        slot.additional_particle_ranges
                            .iter()
                            .map(|range| range.range_index),
                    )
                })
                .chain(shields.ranges())
                .collect::<std::collections::HashSet<_>>();
            let world_ranges = (first_range..self.mesh.draw_ranges.len())
                .filter(|range| !fx_ranges.contains(range))
                .collect::<Vec<_>>();
            configure_world_material_categories(&mut self.mesh, &self.materials, &world_ranges)?;
            renderer
                .append_scene_mesh(
                    &self.mesh,
                    &self.materials[first_material..],
                    self.shadow_base_index,
                    self.shadow_range.range_index,
                )
                .map_err(|error| error.to_string())?;
            Ok::<_, String>(FactorySceneExtension {
                parts,
                world_ranges,
                layouts,
                projectile_draws,
                autonomous_draws,
                autonomous_sounds,
                cockpits,
                shields,
            })
        })();
        let FactorySceneExtension {
            parts,
            world_ranges,
            layouts,
            projectile_draws,
            autonomous_draws,
            autonomous_sounds,
            cockpits,
            shields,
        } = match result {
            Ok(result) => result,
            Err(error) => {
                self.mesh.vertices.truncate(self.shadow_base_vertex);
                self.mesh.vertices.extend(scratch_vertices);
                self.mesh.indices.truncate(self.shadow_base_index);
                self.mesh.indices.extend(scratch_indices);
                self.mesh.draw_ranges.truncate(first_range);
                self.materials.truncate(first_material);
                self.material_animations.truncate(first_animation);
                return Err(error);
            }
        };

        self.shadow_base_vertex = self.mesh.vertices.len();
        self.shadow_base_index = self.mesh.indices.len();
        self.world_range_index_counts.extend(
            world_ranges
                .iter()
                .map(|&range| (range, self.mesh.draw_ranges[range].index_count)),
        );
        self.world_range_indices.extend(world_ranges);
        self.native_handedness_by_range
            .extend(parts.native_handedness_by_range);
        self.type16_present_ranges
            .extend(parts.type16_present_ranges);
        self.ambient_effect_slots.extend(parts.ambient_effect_slots);
        self.control_point_light_slots
            .extend(parts.control_point_light_slots);
        self.control_sound_slots.extend(parts.control_sound_slots);
        self.unsupported_control_sounds += parts.unsupported_control_sounds;
        self.component_pose_buffers
            .extend(parts.component_pose_buffers_by_object);
        self.component_mount_poses
            .extend(parts.component_mount_poses_by_object);
        self.dynamic_component_geometry
            .extend(parts.dynamic_component_geometry_by_object);
        self.building_collision_bindings
            .extend(parts.building_collision_bindings);
        self.control_animation_instances
            .extend(parts.control_animation_instances_by_object);
        self.dynamic_shadow_casters
            .extend(parts.dynamic_shadow_casters);
        self.sun_occlusion_range_indices
            .extend(parts.sun_occlusion_range_indices);
        self.shadow_casters.extend(parts.shadow_casters);
        self.mesh_components += parts.mesh_components;
        self.cockpit_geometry.extend(cockpits);
        self.shield_effects
            .get_or_insert_with(ShieldEffects::default)
            .extend(shields);
        self.player_weapon_layouts.extend(layouts);
        self.projectile_draws.extend(projectile_draws);
        self.autodemo_draws.extend(autonomous_draws);
        self.autonomous_shot_sounds.extend(autonomous_sounds);
        self.mission_render_roots.resize_with(drafts.len(), || None);
        self.removed_mission_roots.extend(first..drafts.len());
        // A waiting resize can redraw the latest scene. Sample it again so the
        // new ranges and their material state arrive in the same scene update.
        self.pending_scene_update = None;
        self.last_presented_mission_scene = None;
        Ok(())
    }
}
