use super::{
    mission_overlay::{add_overlay_sprite, overlay_texture},
    DirectoryVfs, EnvironmentGpuRange, StaticPreviewScene, VulkanSmokeRenderer,
};
use fparkan_assets::strategic_roster::{RosterImages, RosterOrder, Row, EXTENT, ORIGIN};
use fparkan_assets::warbot_card::{CardLabels, RatingScale};
use fparkan_platform_winit::text::StringResources;
use fparkan_runtime::strategic_roster::WarbotRow;
use fparkan_runtime::warbot_stats::WarbotStats;
use fparkan_world::ObjectHandle;
use std::path::Path;

pub(super) struct StrategicRosterHud {
    range: EnvironmentGpuRange,
    images: RosterImages,
    strings: StringResources,
    card_labels: CardLabels,
    rating_scale: RatingScale,
    card: Option<WarbotStats>,
    manual_control_enabled: bool,
    rows: Vec<WarbotRow>,
    selected: Option<ObjectHandle>,
    order_labels: [String; 6],
    orders: Option<Option<RosterOrder>>,
}

impl StrategicRosterHud {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let strings = StringResources::open(&root.join("iron3d.dll"))?;
        let title = strings.get(0x640).ok_or("missing strategic roster title")?;
        let vfs = DirectoryVfs::new(root);
        let images = RosterImages::load(&vfs, &title)?;
        let localized = |id| {
            strings
                .get(id)
                .ok_or_else(|| format!("missing warbot card string {id:#x}"))
        };
        let [weight, speed, defence, offence, radar] =
            [0x13cd, 0x13ce, 0x13cf, 0x13d0, 0x13d1].map(localized);
        let card_labels = CardLabels {
            labels: [weight?, speed?, defence?, offence?, radar?],
            tonnes: localized(0x183e)?,
            speed: localized(0x1820)?,
            metres: localized(0x1822)?,
        };
        let profile = match std::fs::read(root.join("iron_3d.ini")) {
            Ok(profile) => profile,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error.to_string()),
        };
        let rating_scale = RatingScale::from_ini(&String::from_utf8_lossy(&profile));
        let [left, top] = ORIGIN.map(|value| value as f32);
        let [width, height] = EXTENT.map(|value| value as f32);
        let range = add_overlay_sprite(
            preview,
            images.paint(&[], &[], false, None)?,
            [left, top, left + width, top + height],
            [1.0; 3],
            1.0,
        )?;
        let [orders, stand, follow, search, patrol, recharge] =
            [0x13dc, 0x1388, 0x1389, 0x138b, 0x138e, 0x138f].map(localized);
        let order_labels = [orders?, stand?, follow?, search?, patrol?, recharge?];
        Ok(Self {
            range,
            images,
            strings,
            card_labels,
            rating_scale,
            card: None,
            manual_control_enabled: false,
            rows: Vec::new(),
            selected: None,
            order_labels,
            orders: None,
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
        card: Option<WarbotStats>,
        manual_control_enabled: bool,
        orders: Option<Option<RosterOrder>>,
    ) -> Result<(), String> {
        renderer
            .set_draw_range_index_count(self.range_index(), if rows.is_empty() { 0 } else { 6 })
            .map_err(|error| error.to_string())?;
        if rows.is_empty()
            || (rows == self.rows
                && selected == self.selected
                && card == self.card
                && manual_control_enabled == self.manual_control_enabled
                && orders == self.orders)
        {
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
                durability_percent: row.durability_percent,
            })
            .collect();
        let stats = card.unwrap_or_default();
        let lines = self.card_labels.lines(
            stats.weight,
            [stats.speed, stats.defence, stats.offence, stats.radar],
            &self.rating_scale,
        );
        renderer
            .update_material_texture(
                self.range.material_index,
                0,
                &overlay_texture(
                    self.images.paint(
                        &visible,
                        &lines,
                        manual_control_enabled,
                        orders.map(|hovered| {
                            (self.order_labels.each_ref().map(String::as_str), hovered)
                        }),
                    )?,
                ),
            )
            .map_err(|error| error.to_string())?;
        self.rows = rows;
        self.selected = selected;
        self.card = card;
        self.manual_control_enabled = manual_control_enabled;
        self.orders = orders;
        Ok(())
    }
}
