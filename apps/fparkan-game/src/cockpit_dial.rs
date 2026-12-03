use super::{
    append_environment_gradient_material, append_environment_range,
    cockpit_vertical_gauge::{GaugeLayout, VerticalGaugeHud},
    environment_vertex, quad_indices, screen_tl_quad_vertices_pixels, world_pipeline_state,
    DirectoryVfs, EnvironmentGpuRange, LegacyBlendMode, LegacyDepthMode, StaticPreviewScene,
    VulkanSmokeRenderer, VulkanStaticMesh, VulkanStaticTexture, VulkanStaticVertex,
};
use fparkan_assets::{game_font::load_layout_font, ui_sprite::load_ui_page, RgbaImage};
use fparkan_render::cockpit_course::{bearing_markers, view_sector};
use fparkan_runtime::cockpit_altimeter::Altimeter;
use fparkan_runtime::cockpit_speedometer::Speedometer;
use std::{path::Path, sync::Arc};

const MARKER_UVS: [[f32; 2]; 4] = [
    [192.5 / 256.0, 154.5 / 256.0],
    [192.5 / 256.0, 165.0 / 256.0],
    [201.0 / 256.0, 154.5 / 256.0],
    [201.0 / 256.0, 165.0 / 256.0],
];
const FRONT: [f32; 3] = [10.0 / 255.0, 10.0 / 255.0, 225.0 / 255.0];
const REAR: [f32; 3] = [225.0 / 255.0, 10.0 / 255.0, 10.0 / 255.0];

pub(super) struct CockpitDial {
    bezel: EnvironmentGpuRange,
    altimeter: VerticalGaugeHud,
    speedometer: VerticalGaugeHud,
    sector: EnvironmentGpuRange,
    markers: EnvironmentGpuRange,
}

impl CockpitDial {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let vfs = DirectoryVfs::new(root);
        let sector_page = load_ui_page(&vfs, "page7")?;
        let marker_page = load_ui_page(&vfs, "page6")?;
        let icons = load_ui_page(&vfs, "ui_menu3")?;
        let font = load_layout_font(&vfs)?;
        if [
            sector_page.width,
            sector_page.height,
            marker_page.width,
            marker_page.height,
            icons.width,
            icons.height,
        ] != [256; 6]
        {
            return Err("unexpected native cockpit dial atlas dimensions".into());
        }
        let bezels_and_markers = atlas_material(preview, marker_page.clone())?;
        let bezel = append_environment_range(
            &mut preview.mesh,
            bezels_and_markers,
            bezel_vertices(),
            quad_indices(2)?,
            world_pipeline_state(LegacyBlendMode::SourceAlpha, LegacyDepthMode::Disabled),
        )?;
        let marker_page = Arc::new(marker_page);
        let font = Arc::new(font);
        let altimeter = VerticalGaugeHud::load(
            GaugeLayout::ALTITUDE,
            marker_page.clone(),
            &icons,
            font.clone(),
            preview,
        )?;
        let speedometer =
            VerticalGaugeHud::load(GaugeLayout::SPEED, marker_page, &icons, font, preview)?;
        let sector_material = atlas_material(preview, sector_page)?;
        let sector = append_range(preview, sector_material, 3, vec![0, 1, 2])?;
        let markers = append_range(
            preview,
            bezels_and_markers,
            8,
            vec![0, 1, 2, 2, 1, 3, 4, 5, 6, 6, 5, 7],
        )?;
        Ok(Self {
            bezel,
            altimeter,
            speedometer,
            sector,
            markers,
        })
    }

    pub(super) fn ranges(&self) -> [usize; 5] {
        [
            self.bezel.range_index,
            self.altimeter.range_index(),
            self.speedometer.range_index(),
            self.sector.range_index,
            self.markers.range_index,
        ]
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        mesh: &mut VulkanStaticMesh,
        viewport: [f32; 2],
        view: Option<([f32; 2], f32)>,
        altitude: Option<Altimeter>,
        speed: Option<Speedometer>,
    ) -> Result<(), String> {
        self.altimeter.draw(
            renderer,
            mesh,
            viewport,
            altitude.map(|state| (state.altitude, state.scale_top)),
        )?;
        self.speedometer.draw(
            renderer,
            mesh,
            viewport,
            speed.map(|state| (state.speed, state.scale_top)),
        )?;
        for (range, count) in [(self.bezel, 12), (self.sector, 3), (self.markers, 12)] {
            renderer
                .set_draw_range_index_count(
                    range.range_index,
                    if view.is_some() { count } else { 0 },
                )
                .map_err(|error| error.to_string())?;
        }
        let Some((forward, fov)) = view else {
            return Ok(());
        };

        let start = self.sector.vertex_start;
        mesh.vertices[start..start + 3]
            .copy_from_slice(&view_sector(fov).map(|(point, uv)| vertex(point, uv, [1.0; 3])));
        let start = self.markers.vertex_start;
        for ((corners, color), vertices) in bearing_markers(forward)
            .into_iter()
            .zip([FRONT, REAR])
            .zip(mesh.vertices[start..start + 8].chunks_exact_mut(4))
        {
            for ((point, uv), output) in corners.into_iter().zip(MARKER_UVS).zip(vertices) {
                *output = vertex(point, uv, color);
            }
        }
        Ok(())
    }
}

fn bezel_vertices() -> Vec<VulkanStaticVertex> {
    // iron3d+0x3ffde and +0x40008 meet at X=320. The left interval is mirrored.
    [(221.0, 320.0, 255.0, 156.5), (320.0, 421.0, 155.5, 255.0)]
        .into_iter()
        .flat_map(|(left, right, u_left, u_right)| {
            let [u_left, u_right] = [u_left / 256.0, u_right / 256.0];
            let [v_top, v_bottom] = [0.5 / 256.0, 153.0 / 256.0];
            screen_tl_quad_vertices_pixels(
                [(left + right) * 0.5, (327.0 + 480.0) * 0.5],
                (right - left) * 0.5,
                (480.0 - 327.0) * 0.5,
                [640.0, 480.0],
                [1.0; 3],
                1.0,
                [
                    [u_left, v_top],
                    [u_left, v_bottom],
                    [u_right, v_bottom],
                    [u_right, v_top],
                ],
            )
        })
        .collect()
}

fn vertex([x, y]: [f32; 2], uv: [f32; 2], color: [f32; 3]) -> VulkanStaticVertex {
    // Scaling the design coordinates and the viewport by the same factors
    // cancels out when converting the original TL positions to NDC.
    environment_vertex(
        [x * (2.0 / 640.0) - 1.0, y * (2.0 / 480.0) - 1.0, 0.999],
        color,
        uv,
    )
}

pub(super) fn atlas_material(
    preview: &mut StaticPreviewScene,
    page: RgbaImage,
) -> Result<usize, String> {
    let material = append_environment_gradient_material(&mut preview.materials)?;
    preview.materials[material].screen_tl = true;
    preview.materials[material].sky_far_depth = false;
    preview.materials[material].texture = VulkanStaticTexture {
        width: page.width,
        height: page.height,
        rgba8: page.rgba8,
        mip_levels: Vec::new(),
    };
    Ok(material)
}

pub(super) fn append_range(
    preview: &mut StaticPreviewScene,
    material: usize,
    vertex_count: usize,
    indices: Vec<u32>,
) -> Result<EnvironmentGpuRange, String> {
    append_environment_range(
        &mut preview.mesh,
        material,
        vec![environment_vertex([0.0; 3], [1.0; 3], [0.0; 2]); vertex_count],
        indices,
        world_pipeline_state(LegacyBlendMode::SourceAlpha, LegacyDepthMode::Disabled),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezel_halves_meet_at_the_native_atlas_seam() {
        let vertices = bezel_vertices();
        // Top corners in the 800×600 TL quads of the running original.
        for (index, x, texel_x) in [
            (2, 276.25, 255.0),
            (3, 400.0, 156.5),
            (6, 400.0, 155.5),
            (7, 526.25, 255.0),
        ] {
            let vertex = vertices[index];
            assert!(((vertex.position[0] + 1.0) * 400.0 - x).abs() < 0.001);
            assert!(((vertex.position[1] + 1.0) * 300.0 - 408.75).abs() < 0.001);
            assert_eq!(vertex.uv, [texel_x / 256.0, 0.5 / 256.0]);
        }
    }
}
