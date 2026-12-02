use super::{
    mission_overlay::{add_overlay_sprite, overlay_texture},
    DirectoryVfs, EnvironmentGpuRange, StaticPreviewScene, VulkanSmokeRenderer,
};
use fparkan_assets::strategic_balance::{BalancePanel, EXTENT};
use fparkan_platform_winit::text::StringResources;
use fparkan_runtime::strategic_balance::BalanceDisplay;
use std::path::Path;

pub(super) struct StrategicBalanceHud {
    range: EnvironmentGpuRange,
    panel: BalancePanel,
    display: BalanceDisplay,
    painted: [Option<u8>; 2],
}

impl StrategicBalanceHud {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let strings = StringResources::open(&root.join("iron3d.dll"))?;
        let minerals = strings.get(0x13e4).ok_or("missing mineral balance label")?;
        let energy = strings.get(0x13e5).ok_or("missing energy balance label")?;
        let panel = BalancePanel::load(&DirectoryVfs::new(root), [&minerals, &energy])?;
        let painted = [None; 2];
        let [width, height] = EXTENT.map(|axis| axis as f32);
        let range = add_overlay_sprite(
            preview,
            panel.paint(painted)?,
            [640.0 - width, 0.0, 640.0, height],
            [1.0; 3],
            1.0,
        )?;
        Ok(Self {
            range,
            panel,
            display: BalanceDisplay::default(),
            painted,
        })
    }

    pub(super) fn range_index(&self) -> usize {
        self.range.range_index
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        target: Option<[u8; 2]>,
        now_ms: u32,
    ) -> Result<(), String> {
        renderer
            .set_draw_range_index_count(self.range_index(), if target.is_some() { 6 } else { 0 })
            .map_err(|error| error.to_string())?;
        if let Some(target) = target {
            let reading = self.display.sample(target, now_ms);
            let paint = reading
                .percent
                .map(|percent| (percent != 0 || reading.blink_on).then_some(percent));
            if paint != self.painted {
                renderer
                    .update_material_texture(
                        self.range.material_index,
                        0,
                        &overlay_texture(self.panel.paint(paint)?),
                    )
                    .map_err(|error| error.to_string())?;
                self.painted = paint;
            }
        }
        Ok(())
    }
}
