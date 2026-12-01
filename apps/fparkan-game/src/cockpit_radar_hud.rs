use super::{
    append_environment_gradient_material, append_environment_range, environment_vertex,
    quad_indices, screen_tl_quad_vertices_pixels, world_pipeline_state, LegacyBlendMode,
    LegacyDepthMode, StaticPreviewScene, VulkanDynamicDrawRange, VulkanStaticMesh,
};
use fparkan_render::cockpit_radar::{contact_pixel, mark_rectangles};
use fparkan_runtime::{radar::cockpit_contacts, Engine, StartingCockpit};
use fparkan_world::ObjectHandle;

pub(super) struct CockpitRadarHud {
    pub(super) range_index: usize,
}

impl CockpitRadarHud {
    pub(super) fn load(preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let material = append_environment_gradient_material(&mut preview.materials)?;
        preview.materials[material].screen_tl = true;
        preview.materials[material].sky_far_depth = false;
        let range = append_environment_range(
            &mut preview.mesh,
            material,
            vec![environment_vertex([0.0; 3], [1.0; 3], [0.0; 2]); 3],
            vec![0, 1, 2],
            world_pipeline_state(LegacyBlendMode::SourceAlpha, LegacyDepthMode::Disabled),
        )?;
        Ok(Self {
            range_index: range.range_index,
        })
    }

    pub(super) fn append_frame(
        &self,
        mesh: &mut VulkanStaticMesh,
        player: Option<(&Engine, StartingCockpit)>,
        selected: Option<ObjectHandle>,
        forward: [f32; 2],
        viewport: [f32; 2],
    ) -> Result<VulkanDynamicDrawRange, String> {
        let start_vertex = mesh.vertices.len();
        let base = u32::try_from(start_vertex).map_err(|_| "radar vertex base exceeds u32")?;
        let first_index =
            u32::try_from(mesh.indices.len()).map_err(|_| "radar index base exceeds u32")?;
        if let Some((range, contacts)) =
            player.and_then(|(engine, cockpit)| cockpit_contacts(engine, cockpit, selected))
        {
            for contact in contacts {
                let pixel = contact_pixel(contact.offset, forward, range, viewport);
                let rgb = contact.tint.map(|channel| f32::from(channel) / 255.0);
                mark_rectangles(contact.mark, pixel, viewport, contact.selected, |rect| {
                    let [l, t, r, b] = rect.map(|edge| edge as f32);
                    let [w, h] = [r - l, b - t];
                    if w > 0.0 && h > 0.0 {
                        mesh.vertices.extend(screen_tl_quad_vertices_pixels(
                            [l + w * 0.5, t + h * 0.5],
                            w * 0.5,
                            h * 0.5,
                            viewport,
                            rgb,
                            1.0,
                            [[0.0; 2]; 4],
                        ));
                    }
                });
            }
        }
        let indices = quad_indices((mesh.vertices.len() - start_vertex) / 4)?;
        for index in indices {
            mesh.indices.push(
                base.checked_add(index)
                    .ok_or("radar vertex index exceeds u32")?,
            );
        }
        let index_count = u32::try_from(mesh.indices.len() - first_index as usize)
            .map_err(|_| "radar index count exceeds u32")?;
        let range = &mut mesh.draw_ranges[self.range_index];
        range.first_index = first_index;
        range.index_count = index_count;
        Ok(VulkanDynamicDrawRange {
            range_index: self.range_index,
            first_index,
            index_count,
        })
    }
}
