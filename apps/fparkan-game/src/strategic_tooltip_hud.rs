use super::{
    mission_overlay::add_overlay_sprite, screen_tl_quad_vertices_pixels, DirectoryVfs,
    EnvironmentGpuRange, StaticPreviewScene, VulkanSmokeRenderer, VulkanStaticMesh,
};
use fparkan_assets::{
    game_font::{load_tool_font, TOOL_FONT_EXTENTS},
    strategic_buildings::{COMMAND_TOOLTIP, MANUAL_TOOLTIP},
    strategic_factory,
    strategic_roster::{hit_test, CockpitControl, ListHit},
    strategy_toolbar::{button_index_at, ToolbarLayout, TOOLTIP_IDS},
    ui_tooltip::{self, TooltipHover},
    RgbaImage,
};
use fparkan_platform_winit::text::StringResources;
use std::path::Path;

// In the order in which iron3d+0x82930 assigns the original texts to the buttons.
const CARD_LABELS: [u32; 4] = [MANUAL_TOOLTIP, 0x05ef, 0x05ee, 0x1864];
const FACTORY_OFFSET: usize = TOOLTIP_IDS.len() + CARD_LABELS.len();
const BUNKER_OFFSET: usize = FACTORY_OFFSET + strategic_factory::TOOLTIP_IDS.len();
const LABEL_COUNT: usize = BUNKER_OFFSET + 1;

fn panel_label(id: u32) -> Option<usize> {
    strategic_factory::TOOLTIP_IDS
        .iter()
        .position(|&known| id == known)
        .map(|index| FACTORY_OFFSET + index)
        .or_else(|| (id == COMMAND_TOOLTIP).then_some(BUNKER_OFFSET))
        .or_else(|| (id == MANUAL_TOOLTIP).then_some(TOOLTIP_IDS.len()))
}

#[derive(Clone, Copy, Default)]
struct Frame {
    top: u32,
    size: [u32; 2],
}

pub(super) struct StrategicTooltipHud {
    range: EnvironmentGpuRange,
    frames: [[Frame; LABEL_COUNT]; TOOL_FONT_EXTENTS.len()],
    atlas_size: [u32; 2],
    hover: TooltipHover,
}

impl StrategicTooltipHud {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let strings = StringResources::open(&root.join("iron3d.dll"))?;
        let labels = TOOLTIP_IDS
            .into_iter()
            .chain(CARD_LABELS)
            .chain(strategic_factory::TOOLTIP_IDS)
            .chain([COMMAND_TOOLTIP])
            .map(|id| {
                strings
                    .get(id)
                    .ok_or_else(|| format!("missing strategic tooltip {id:#x}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let vfs = DirectoryVfs::new(root);
        let mut images = Vec::new();
        let mut frames = [[Frame::default(); LABEL_COUNT]; TOOL_FONT_EXTENTS.len()];
        let [mut width, mut height] = [0, 0];
        for (profile, frames) in frames.iter_mut().enumerate() {
            let font = load_tool_font(&vfs, profile)?;
            for (frame, label) in frames.iter_mut().zip(&labels) {
                let image = ui_tooltip::paint(&font, label)?;
                *frame = Frame {
                    top: height,
                    size: [image.width, image.height],
                };
                width = width.max(image.width);
                height += image.height;
                images.push(image);
            }
        }
        let mut rgba8 = vec![0; (width * height * 4) as usize];
        for (frame, image) in frames.iter().flatten().zip(images) {
            let rows = rgba8
                .chunks_exact_mut((width * 4) as usize)
                .skip(frame.top as usize);
            for (dest, source) in rows.zip(image.rgba8.chunks_exact((image.width * 4) as usize)) {
                dest[..source.len()].copy_from_slice(source);
            }
        }
        let range = add_overlay_sprite(
            preview,
            RgbaImage {
                width,
                height,
                rgba8,
            },
            [0.0; 4],
            [1.0; 3],
            1.0,
        )?;
        Ok(Self {
            range,
            frames,
            atlas_size: [width, height],
            hover: TooltipHover::default(),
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
        pointer: Option<[f32; 2]>,
        toolbar_layout: Option<ToolbarLayout>,
        card_rows: usize,
        panel_tip: Option<u32>,
    ) -> Result<(), String> {
        let tooltip = pointer.and_then(|xy| {
            let toolbar_label = toolbar_layout
                .filter(|layout| layout.button_visible(xy[1]))
                .and_then(|_| button_index_at(xy));
            let panel_label = panel_tip.and_then(panel_label);
            let label = toolbar_label.or(panel_label).or_else(|| {
                let card = match hit_test(xy, card_rows)? {
                    ListHit::Cockpit(CockpitControl::Manual) => 0,
                    ListHit::Cockpit(CockpitControl::AutoGunner) => 1,
                    ListHit::Cockpit(CockpitControl::Autopilot) => 2,
                    ListHit::SelfDestruct => 3,
                    _ => return None,
                };
                Some(TOOLTIP_IDS.len() + card)
            })?;
            let pointer = std::array::from_fn(|i| {
                (xy[i] * viewport[i] / [640.0, 480.0][i]).round_ties_even() as i32
            });
            self.hover
                .visible(pointer, fparkan_platform_winit::time_get_time())
                .then_some((pointer, label))
        });
        renderer
            .set_draw_range_index_count(self.range_index(), if tooltip.is_some() { 6 } else { 0 })
            .map_err(|error| error.to_string())?;
        let Some((pointer, label)) = tooltip else {
            return Ok(());
        };
        let extent = viewport.map(|value| value as u32);
        let profile = TOOL_FONT_EXTENTS
            .iter()
            .rposition(|&[width, height]| extent[0] >= width && extent[1] >= height)
            .unwrap_or(0);
        let frame = self.frames[profile][label];
        let [x, y] = ui_tooltip::origin(
            pointer,
            frame.size.map(|value| value as i32),
            extent.map(|value| value as i32),
            (16.0 * viewport[1] / 480.0).round_ties_even() as i32,
        );
        let [half_width, half_height] = frame.size.map(|value| value as f32 * 0.5);
        let right = frame.size[0] as f32 / self.atlas_size[0] as f32;
        let top = frame.top as f32 / self.atlas_size[1] as f32;
        let bottom = (frame.top + frame.size[1]) as f32 / self.atlas_size[1] as f32;
        let vertices = screen_tl_quad_vertices_pixels(
            [x as f32 + half_width, y as f32 + half_height],
            half_width,
            half_height,
            viewport,
            [1.0; 3],
            1.0,
            [[0.0, top], [0.0, bottom], [right, bottom], [right, top]],
        );
        let start = self.range.vertex_start;
        mesh.vertices[start..start + vertices.len()].copy_from_slice(&vertices);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
