use super::{super::EnvironmentGpuRange, FactorySceneExtension};
use std::{mem, ops::Range};

/// Bases for a prepared scene's local geometry and bindings in the live buffers.
#[derive(Clone, Copy)]
pub(crate) struct SceneOffsets {
    pub(super) vertices: usize,
    pub(super) indices: usize,
    pub(super) ranges: usize,
    pub(super) materials: usize,
    pub(crate) animations: usize,
}

impl SceneOffsets {
    pub(crate) fn vertices(self, range: &mut Range<usize>) {
        range.start += self.vertices;
        range.end += self.vertices;
    }

    pub(crate) fn ranges(self, range: &mut Range<usize>) {
        range.start += self.ranges;
        range.end += self.ranges;
    }

    pub(crate) fn effect(self, range: &mut EnvironmentGpuRange) {
        range.range_index += self.ranges;
        range.vertex_start += self.vertices;
        range.material_index += self.materials;
    }
}

impl FactorySceneExtension {
    pub(super) fn offset_geometry(&mut self, offsets: SceneOffsets) -> Result<(), String> {
        let vertex_base = u32::try_from(offsets.vertices).map_err(|error| error.to_string())?;
        let index_base = u32::try_from(offsets.indices).map_err(|error| error.to_string())?;
        let material_base = u16::try_from(offsets.materials).map_err(|error| error.to_string())?;
        for index in &mut self.mesh.indices {
            *index = index
                .checked_add(vertex_base)
                .ok_or("scene vertex index overflow")?;
        }
        for draw in &mut self.mesh.draw_ranges {
            draw.first_index = draw
                .first_index
                .checked_add(index_base)
                .ok_or("scene buffer index overflow")?;
            draw.material_index = draw
                .material_index
                .checked_add(material_base)
                .ok_or("scene material selector overflow")?;
        }
        for material in &mut self.materials {
            material.material_index = material
                .material_index
                .checked_add(material_base)
                .ok_or("scene material selector overflow")?;
        }
        for binding in &mut self.animations {
            for variant in &mut binding.variants {
                for material in &mut variant.phase_material_indices {
                    *material += offsets.materials;
                }
                for range in &mut variant.range_indices {
                    *range += offsets.ranges;
                }
            }
        }
        let parts = &mut self.parts;
        for request in &mut parts.wear_requests {
            for (material, _) in &mut request.lightmap_bindings {
                *material += offsets.materials;
            }
        }
        for slot in &mut parts.effect_slots {
            for material in &mut slot.phase_material_indices {
                *material += offsets.materials;
            }
        }
        parts.native_handedness_by_range = mem::take(&mut parts.native_handedness_by_range)
            .into_iter()
            .map(|(range, handedness)| (range + offsets.ranges, handedness))
            .collect();
        parts.type16_present_ranges = mem::take(&mut parts.type16_present_ranges)
            .into_iter()
            .map(|range| range + offsets.ranges)
            .collect();
        parts.model_lod_masks = mem::take(&mut parts.model_lod_masks)
            .into_iter()
            .map(|(range, mask)| (range + offsets.ranges, mask))
            .collect();
        for range in self
            .world_ranges
            .iter_mut()
            .chain(&mut parts.sun_occlusion_range_indices)
        {
            *range += offsets.ranges;
        }
        for slot in &mut parts.ambient_effect_slots {
            offsets.effect(&mut slot.range);
            for range in &mut slot.additional_particle_ranges {
                offsets.effect(range);
            }
            slot.material_animation_index += offsets.animations;
            for index in &mut slot.additional_particle_material_animation_indices {
                *index += offsets.animations;
            }
        }
        for geometry in parts
            .dynamic_component_geometry_by_object
            .iter_mut()
            .flatten()
            .flatten()
        {
            geometry.vertex_start += offsets.vertices;
            #[cfg(windows)]
            offsets.ranges(&mut geometry.base_draws);
            for stage in &mut geometry.damage_stages {
                offsets.ranges(&mut stage.ranges);
            }
            for stage in geometry
                .world_lods
                .iter_mut()
                .flat_map(|lods| &mut lods.stages)
            {
                offsets.ranges(&mut stage.ranges);
            }
        }
        for caster in &mut parts.dynamic_shadow_casters {
            for range in &mut caster.component_draw_range_indices {
                *range += offsets.ranges;
            }
        }
        for draw in self
            .projectile_draws
            .iter_mut()
            .chain(&mut self.autonomous_draws)
            .flatten()
        {
            for slot in &mut draw.instances {
                slot.vertex_start += offsets.vertices;
                offsets.ranges(&mut slot.draw_ranges);
                for trail in &mut slot.trails {
                    offsets.effect(&mut trail.range);
                }
            }
        }
        self.cockpits.offset_geometry(offsets);
        #[cfg(windows)]
        for instrument in &mut self.instruments {
            instrument.offset_geometry(offsets);
        }
        self.shields.offset_geometry(offsets);
        Ok(())
    }
}
