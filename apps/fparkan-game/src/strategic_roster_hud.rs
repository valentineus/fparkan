use super::{
    mission_overlay::{add_overlay_sprite, overlay_texture},
    DirectoryVfs, EnvironmentGpuRange, StaticPreviewScene, VulkanSmokeRenderer,
};
use fparkan_assets::strategic_roster::{RosterImages, Row, EXTENT, ORIGIN};
use fparkan_platform_winit::text::StringResources;
use fparkan_runtime::strategic_roster::WarbotRow;
use fparkan_world::ObjectHandle;
use std::path::Path;

pub(super) struct StrategicRosterHud {
    range: EnvironmentGpuRange,
    images: RosterImages,
    strings: StringResources,
    rows: Vec<WarbotRow>,
    selected: Option<ObjectHandle>,
}

impl StrategicRosterHud {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let strings = StringResources::open(&root.join("iron3d.dll"))?;
        let title = strings.get(0x640).ok_or("missing strategic roster title")?;
        let images = RosterImages::load(&DirectoryVfs::new(root), &title)?;
        let [left, top] = ORIGIN.map(|value| value as f32);
        let [width, height] = EXTENT.map(|value| value as f32);
        let range = add_overlay_sprite(
            preview,
            images.paint(&[])?,
            [left, top, left + width, top + height],
            [1.0; 3],
            1.0,
        )?;
        Ok(Self {
            range,
            images,
            strings,
            rows: Vec::new(),
            selected: None,
        })
    }

    pub(super) fn range_index(&self) -> usize {
        self.range.range_index
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        rows: Vec<WarbotRow>,
        selected: Option<ObjectHandle>,
    ) -> Result<(), String> {
        renderer
            .set_draw_range_index_count(self.range_index(), if rows.is_empty() { 0 } else { 6 })
            .map_err(|error| error.to_string())?;
        if rows.is_empty() || (rows == self.rows && selected == self.selected) {
            return Ok(());
        }
        let names = rows
            .iter()
            .map(|row| {
                let prefix: String = row.prefix.into_iter().collect();
                let class = self
                    .strings
                    .get(row.class_label)
                    .ok_or("missing strategic unit class")?;
                let order = self
                    .strings
                    .get(row.order_label)
                    .ok_or("missing strategic unit order")?;
                Ok(format!("{prefix}-{} {class} [{order}]", row.serial))
            })
            .collect::<Result<Vec<_>, &str>>()?;
        let visible: Vec<_> = rows
            .iter()
            .zip(&names)
            .map(|(row, label)| Row {
                label,
                size: row.size,
                chassis: row.chassis,
                selected: Some(row.handle) == selected,
            })
            .collect();
        renderer
            .update_material_texture(
                self.range.material_index,
                0,
                &overlay_texture(self.images.paint(&visible)?),
            )
            .map_err(|error| error.to_string())?;
        self.rows = rows;
        self.selected = selected;
        Ok(())
    }
}
