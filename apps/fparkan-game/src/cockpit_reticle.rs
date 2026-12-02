use super::{
    dot3, mission_overlay::add_overlay_sprite, screen_tl_quad_vertices_pixels, DirectoryVfs,
    EnvironmentGpuRange, StaticPreviewScene, VulkanSmokeRenderer, VulkanStaticMesh,
};
use fparkan_assets::{cockpit_reticle, RgbaImage};
use fparkan_render::LegacyIron3dEulerTransform;
use std::path::Path;

const MARKER_COLOR: [f32; 3] = [0.0, 1.0, 0.0];
const MARKER_UV: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];

pub(super) struct CockpitReticle {
    scales: EnvironmentGpuRange,
    marker: EnvironmentGpuRange,
}

impl CockpitReticle {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let image = cockpit_reticle::load(&DirectoryVfs::new(root))?;
        let scales = add_overlay_sprite(
            preview,
            image,
            cockpit_reticle::BOUNDS.map(|bound| bound as f32),
            [1.0; 3],
            1.0,
        )?;
        let marker = add_overlay_sprite(
            preview,
            RgbaImage {
                width: 1,
                height: 1,
                rgba8: vec![255; 4],
            },
            [0.0; 4],
            MARKER_COLOR,
            1.0,
        )?;
        Ok(Self { scales, marker })
    }

    pub(super) fn ranges(&self) -> [usize; 2] {
        [self.scales.range_index, self.marker.range_index]
    }

    pub(super) fn draw(
        &self,
        renderer: &mut VulkanSmokeRenderer,
        mesh: &mut VulkanStaticMesh,
        orientation: Option<[u32; 3]>,
        camera_forward: [f32; 3],
    ) -> Result<(), String> {
        let hull = orientation.and_then(|orientation| {
            LegacyIron3dEulerTransform {
                translation: [0.0; 3],
                orientation_radians: orientation.map(f32::from_bits),
            }
            .try_row_major()
        });
        for range in self.ranges() {
            renderer
                .set_draw_range_index_count(range, if hull.is_some() { 6 } else { 0 })
                .map_err(|error| error.to_string())?;
        }
        let Some(hull) = hull else {
            return Ok(());
        };
        let local = [0, 1].map(|column| {
            dot3(
                camera_forward,
                [hull[column], hull[column + 4], hull[column + 8]],
            )
        });
        let [left, top, right, bottom] = cockpit_reticle::heading_marker(local);
        let vertices = screen_tl_quad_vertices_pixels(
            [(left + right) * 0.5, (top + bottom) * 0.5],
            (right - left) * 0.5,
            (bottom - top) * 0.5,
            [640.0, 480.0],
            MARKER_COLOR,
            1.0,
            MARKER_UV,
        );
        let first = self.marker.vertex_start;
        mesh.vertices[first..first + vertices.len()].copy_from_slice(&vertices);
        Ok(())
    }
}
