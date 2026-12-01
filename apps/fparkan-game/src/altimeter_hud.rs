use super::{
    append_environment_gradient_material, append_environment_range, environment_vertex,
    mission_overlay::source_over, quad_indices, screen_tl_quad_vertices_pixels,
    world_pipeline_state, DirectoryVfs, EnvironmentGpuRange, LegacyBlendMode, LegacyDepthMode,
    StaticPreviewScene, VulkanSmokeRenderer, VulkanStaticMesh, VulkanStaticTexture,
};
use fparkan_assets::{
    game_font::{load_layout_font, BitmapFont},
    ui_sprite::load_ui_page,
    RgbaImage,
};
use fparkan_runtime::cockpit_altimeter::Altimeter;
use std::path::Path;

const LEFT: u32 = 221;
const TOP: u32 = 347;
const WIDTH: u32 = 50;
const HEIGHT: u32 = 110;
const WHITE: [u8; 3] = [255; 3];
const UV: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];

pub(super) struct AltimeterHud {
    range: EnvironmentGpuRange,
    backing: VulkanStaticTexture,
    page: RgbaImage,
    font: BitmapFont,
    previous: Option<Altimeter>,
}

impl AltimeterHud {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let vfs = DirectoryVfs::new(root);
        let page = load_ui_page(&vfs, "page6")?;
        let icons = load_ui_page(&vfs, "ui_menu3")?;
        if [page.width, page.height, icons.width, icons.height] != [256; 4] {
            return Err("unexpected native altimeter atlas dimensions".into());
        }
        let font = load_layout_font(&vfs)?;
        let mut backing = VulkanStaticTexture {
            width: WIDTH,
            height: HEIGHT,
            rgba8: vec![0; (WIDTH * HEIGHT * 4) as usize],
            mip_levels: Vec::new(),
        };
        // The gauge bracket and number well are part of the mirrored radar frame.
        blit(
            &mut backing,
            &page,
            [228, 52, 21, 63],
            [227, 379],
            true,
            WHITE,
        );
        blit(
            &mut backing,
            &page,
            [219, 115, 36, 14],
            [221, 442],
            true,
            WHITE,
        );
        // iron3d+0x3f6a0 and +0x3ff00 select and position the altitude icon.
        blit(
            &mut backing,
            &icons,
            [215, 0, 15, 28],
            [230, 383],
            false,
            WHITE,
        );

        let material = append_environment_gradient_material(&mut preview.materials)?;
        preview.materials[material].screen_tl = true;
        preview.materials[material].sky_far_depth = false;
        preview.materials[material].texture = backing.clone();
        let range = append_environment_range(
            &mut preview.mesh,
            material,
            vec![environment_vertex([0.0; 3], [1.0; 3], [0.0; 2]); 4],
            quad_indices(1)?,
            world_pipeline_state(LegacyBlendMode::SourceAlpha, LegacyDepthMode::Disabled),
        )?;
        Ok(Self {
            range,
            backing,
            page,
            font,
            previous: None,
        })
    }

    pub(super) fn range_index(&self) -> usize {
        self.range.range_index
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        mesh: &mut VulkanStaticMesh,
        viewport: [f32; 2],
        state: Option<Altimeter>,
    ) -> Result<(), String> {
        renderer
            .set_draw_range_index_count(self.range_index(), if state.is_some() { 6 } else { 0 })
            .map_err(|error| error.to_string())?;
        let Some(state) = state else { return Ok(()) };
        if self.previous != Some(state) {
            let mut sprite = self.backing.clone();
            let text = self
                .font
                .centered_line(&state.altitude.to_string(), 28, 11)?;
            blit(
                &mut sprite,
                &text,
                [0, 0, text.width, text.height],
                [226, 445],
                false,
                WHITE,
            );
            // iron3d+0x3fc18 crops the same rows from the texture and the screen;
            // the lower end stays fixed and the top follows the indicated altitude.
            blit(
                &mut sprite,
                &self.page,
                [
                    121,
                    state.scale_top,
                    31,
                    Altimeter::SCALE_HEIGHT - state.scale_top,
                ],
                [240, TOP + state.scale_top],
                true,
                [0xff, 0xb4, 0x50],
            );
            renderer
                .update_material_texture(self.range.material_index, 0, &sprite)
                .map_err(|error| error.to_string())?;
            self.previous = Some(state);
        }

        let [sx, sy] = [viewport[0] / 640.0, viewport[1] / 480.0];
        let half_width = WIDTH as f32 * 0.5;
        let half_height = HEIGHT as f32 * 0.5;
        let center = [
            (LEFT as f32 + half_width) * sx,
            (TOP as f32 + half_height) * sy,
        ];
        let start = self.range.vertex_start;
        mesh.vertices[start..start + 4].copy_from_slice(&screen_tl_quad_vertices_pixels(
            center,
            half_width * sx,
            half_height * sy,
            viewport,
            [1.0; 3],
            1.0,
            UV,
        ));
        Ok(())
    }
}

fn blit(
    target: &mut VulkanStaticTexture,
    source: &RgbaImage,
    [x, y, width, height]: [u32; 4],
    [left, top]: [u32; 2],
    flip_x: bool,
    tint: [u8; 3],
) {
    for row in 0..height {
        for col in 0..width {
            let sx = x + if flip_x { width - 1 - col } else { col };
            let src = (((y + row) * source.width + sx) * 4) as usize;
            let mut pixel: [u8; 4] = source.rgba8[src..src + 4].try_into().expect("RGBA pixel");
            for (channel, tint) in pixel.iter_mut().zip(tint) {
                *channel = ((u16::from(*channel) * u16::from(tint) + 127) / 255) as u8;
            }
            let dst = (((top - TOP + row) * WIDTH + left - LEFT + col) * 4) as usize;
            source_over(&mut target.rgba8[dst..dst + 4], &pixel);
        }
    }
}
