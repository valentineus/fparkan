use super::{
    mission_overlay::{add_overlay_sprite, overlay_texture},
    DirectoryVfs, EnvironmentGpuRange, StaticPreviewScene, VulkanSmokeRenderer,
};
use fparkan_assets::strategy_toolbar::{
    ButtonVisual, ToolbarHover, ToolbarImages, ToolbarLayout, CONTROL_COUNT, EXTENT,
};
use fparkan_runtime::strategic_buildings::BuildingSection;
use std::path::Path;

pub(super) struct StrategicToolbarHud {
    range: EnvironmentGpuRange,
    images: ToolbarImages,
    hover: ToolbarHover,
    painted: (ToolbarLayout, [ButtonVisual; CONTROL_COUNT]),
}

impl StrategicToolbarHud {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let images = ToolbarImages::load(&DirectoryVfs::new(root))?;
        let painted = (
            ToolbarLayout::default(),
            [ButtonVisual::Idle; CONTROL_COUNT],
        );
        let [width, height] = EXTENT.map(|axis| axis as f32);
        let range = add_overlay_sprite(
            preview,
            images.paint(painted.1, painted.0),
            [0.0, 0.0, width, height],
            [1.0; 3],
            1.0,
        )?;
        Ok(Self {
            range,
            images,
            hover: ToolbarHover::default(),
            painted,
        })
    }

    pub(super) fn range_index(&self) -> usize {
        self.range.range_index
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        visible: bool,
        frame: Option<ToolbarFrame>,
    ) -> Result<(), String> {
        renderer
            .set_draw_range_index_count(self.range_index(), if visible { 6 } else { 0 })
            .map_err(|error| error.to_string())?;
        if !visible {
            return Ok(());
        }
        let layout = frame
            .as_ref()
            .map_or_else(ToolbarLayout::default, |frame| frame.layout);
        let mut visuals = [ButtonVisual::Idle; CONTROL_COUNT];
        if let Some(frame) = frame {
            for (visual, available) in visuals[1..9].iter_mut().zip(frame.sections) {
                if !available {
                    *visual = ButtonVisual::Disabled;
                }
            }
            if frame.warbots_open && frame.sections[0] {
                visuals[1] = ButtonVisual::Lit;
            }
            if frame.factories_open && frame.sections[4] {
                visuals[5] = ButtonVisual::Lit;
            }
            if let Some(section) = frame.building_section {
                let index = match section {
                    BuildingSection::Bunkers => 7,
                    BuildingSection::Other => 8,
                };
                if frame.sections[index - 1] {
                    visuals[index] = ButtonVisual::Lit;
                }
            }
            // The chat button is disabled in a local mission.
            visuals[9] = ButtonVisual::Disabled;
            if frame.map_open {
                visuals[10] = ButtonVisual::Lit;
            }
            if let Some(pointer) = frame.pointer {
                self.hover
                    .apply(&mut visuals, pointer, frame.now_ms, layout);
            }
        }
        if (layout, visuals) != self.painted {
            renderer
                .update_material_texture(
                    self.range.material_index,
                    0,
                    &overlay_texture(self.images.paint(visuals, layout)),
                )
                .map_err(|error| error.to_string())?;
            self.painted = (layout, visuals);
        }
        Ok(())
    }
}

pub(super) struct ToolbarFrame {
    pub layout: ToolbarLayout,
    pub sections: [bool; 8],
    pub warbots_open: bool,
    pub factories_open: bool,
    pub building_section: Option<BuildingSection>,
    pub map_open: bool,
    pub pointer: Option<[f32; 2]>,
    pub now_ms: u32,
}
