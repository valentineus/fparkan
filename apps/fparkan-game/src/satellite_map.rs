use super::{
    append_environment_gradient_material, append_environment_range, environment_vertex,
    quad_indices, screen_tl_quad_vertices_pixels, world_pipeline_state, EnvironmentGpuRange,
    LegacyBlendMode, LegacyDepthMode, StaticPreviewScene, VulkanSmokeRenderer, VulkanStaticMesh,
    VulkanStaticTexture,
};
use fparkan_assets::{satellite_map::load_satellite_map, RgbaImage};
use fparkan_vfs::DirectoryVfs;
use std::{path::Path, sync::Arc};

const UV: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
// Native initial background colour, iron3d+0x74cf0.
const MAP_TINT: [f32; 3] = [55.0 / 255.0, 1.0, 55.0 / 255.0];
const MAP_ALPHA: f32 = 128.0 / 255.0;

pub(super) struct SatelliteMap {
    background: EnvironmentGpuRange,
    compass: EnvironmentGpuRange,
    compass_size: [f32; 2],
    visible: bool,
}

impl SatelliteMap {
    pub(super) fn load(
        root: &Path,
        mission: &str,
        preview: &mut StaticPreviewScene,
    ) -> Result<Option<Self>, String> {
        let Some(assets) = load_satellite_map(Arc::new(DirectoryVfs::new(root)), mission)? else {
            return Ok(None);
        };
        let compass_size = [assets.compass.width as f32, assets.compass.height as f32];
        Ok(Some(Self {
            background: add_sprite(preview, assets.background)?,
            compass: add_sprite(preview, assets.compass)?,
            compass_size,
            visible: false,
        }))
    }

    pub(super) fn ranges(&self) -> [usize; 2] {
        [self.background.range_index, self.compass.range_index]
    }

    pub(super) fn toggle(&mut self) {
        self.visible = !self.visible;
    }

    pub(super) fn draw(
        &self,
        renderer: &mut VulkanSmokeRenderer,
        mesh: &mut VulkanStaticMesh,
        viewport: [f32; 2],
    ) -> Result<(), String> {
        let count = if self.visible { 6 } else { 0 };
        for index in self.ranges() {
            renderer
                .set_draw_range_index_count(index, count)
                .map_err(|error| error.to_string())?;
        }
        if !self.visible {
            return Ok(());
        }

        let size = (viewport[0].min(viewport[1]) - 32.0).clamp(1.0, 256.0);
        let left = 16.0;
        let bottom = viewport[1] - 16.0;
        let center = [left + size * 0.5, bottom - size * 0.5];
        let background = screen_tl_quad_vertices_pixels(
            center,
            size * 0.5,
            size * 0.5,
            viewport,
            MAP_TINT,
            MAP_ALPHA,
            UV,
        );
        mesh.vertices[self.background.vertex_start..self.background.vertex_start + 4]
            .copy_from_slice(&background);

        let scale = size / 256.0;
        let [width, height] = self.compass_size.map(|dimension| dimension * scale);
        let center = [
            left + size - scale - width * 0.5,
            bottom - scale - height * 0.5,
        ];
        let compass = screen_tl_quad_vertices_pixels(
            center,
            width * 0.5,
            height * 0.5,
            viewport,
            [1.0; 3],
            1.0,
            UV,
        );
        mesh.vertices[self.compass.vertex_start..self.compass.vertex_start + 4]
            .copy_from_slice(&compass);
        Ok(())
    }
}

fn add_sprite(
    preview: &mut StaticPreviewScene,
    image: RgbaImage,
) -> Result<EnvironmentGpuRange, String> {
    let material = append_environment_gradient_material(&mut preview.materials)?;
    preview.materials[material].screen_tl = true;
    preview.materials[material].sky_far_depth = false;
    preview.materials[material].texture = VulkanStaticTexture {
        width: image.width,
        height: image.height,
        rgba8: image.rgba8,
        mip_levels: Vec::new(),
    };
    append_environment_range(
        &mut preview.mesh,
        material,
        vec![environment_vertex([0.0; 3], [1.0; 3], [0.0; 2]); 4],
        quad_indices(1)?,
        world_pipeline_state(LegacyBlendMode::SourceAlpha, LegacyDepthMode::Disabled),
    )
}
