use super::{
    append_environment_gradient_material, append_environment_range, environment_vertex,
    quad_indices, screen_tl_quad_vertices_pixels, world_pipeline_state, DirectoryVfs,
    EnvironmentGpuRange, LegacyBlendMode, LegacyDepthMode, StaticPreviewScene,
    VulkanDynamicDrawRange, VulkanSmokeRenderer, VulkanStaticMesh, VulkanStaticTexture,
};
use fparkan_assets::game_font::{load_layout_font, BitmapFont};
use fparkan_render::cockpit_radar::{contact_pixel, mark_rectangles};
use fparkan_runtime::{radar::cockpit_contacts, Engine, StartingCockpit};
use fparkan_world::ObjectHandle;
use std::path::Path;

const LABEL_SIZE: [u32; 2] = [37, 11];

pub(super) struct CockpitRadarHud {
    contacts: usize,
    label: EnvironmentGpuRange,
    font: BitmapFont,
    previous_reading: Option<i32>,
}

impl CockpitRadarHud {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let font = load_layout_font(&DirectoryVfs::new(root))?;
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
        let label_material = append_environment_gradient_material(&mut preview.materials)?;
        let label = &mut preview.materials[label_material];
        label.screen_tl = true;
        label.sky_far_depth = false;
        let [width, height] = LABEL_SIZE;
        label.texture = VulkanStaticTexture {
            width,
            height,
            rgba8: vec![0; (width * height * 4) as usize],
            mip_levels: Vec::new(),
        };
        // iron3d+0x40a24 centers the range in [303, 340), starting at y=467.
        let vertices = screen_tl_quad_vertices_pixels(
            [303.0 + width as f32 / 2.0, 467.0 + height as f32 / 2.0],
            width as f32 / 2.0,
            height as f32 / 2.0,
            [640.0, 480.0],
            [0.0, 1.0, 0.0],
            1.0,
            [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        );
        let label = append_environment_range(
            &mut preview.mesh,
            label_material,
            vertices.to_vec(),
            quad_indices(1)?,
            world_pipeline_state(LegacyBlendMode::SourceAlpha, LegacyDepthMode::Disabled),
        )?;
        Ok(Self {
            contacts: range.range_index,
            label,
            font,
            previous_reading: None,
        })
    }

    pub(super) fn ranges(&self) -> [usize; 2] {
        [self.contacts, self.label.range_index]
    }

    pub(super) fn draw_readout(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        reading: Option<i32>,
    ) -> Result<(), String> {
        renderer
            .set_draw_range_index_count(
                self.label.range_index,
                if reading.is_some() { 6 } else { 0 },
            )
            .map_err(|error| error.to_string())?;
        if let Some(reading) = reading.filter(|&value| self.previous_reading != Some(value)) {
            let [width, height] = LABEL_SIZE.map(|dimension| dimension as u16);
            let image = self
                .font
                .centered_line(&reading.to_string(), width, height)?;
            renderer
                .update_material_texture(
                    self.label.material_index,
                    0,
                    &VulkanStaticTexture {
                        width: image.width,
                        height: image.height,
                        rgba8: image.rgba8,
                        mip_levels: Vec::new(),
                    },
                )
                .map_err(|error| error.to_string())?;
            self.previous_reading = Some(reading);
        }
        Ok(())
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
        let range = &mut mesh.draw_ranges[self.contacts];
        range.first_index = first_index;
        range.index_count = index_count;
        Ok(VulkanDynamicDrawRange {
            range_index: self.contacts,
            first_index,
            index_count,
        })
    }
}
