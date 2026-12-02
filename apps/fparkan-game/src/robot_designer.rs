use super::{
    factory_menu::{append_picture, picture_texture, FactoryMenu},
    DirectoryVfs, EnvironmentGpuRange, StaticPreviewScene, VulkanSmokeRenderer,
};
use fparkan_assets::designer_screen::{DesignerLabels, DesignerPicture, DesignerScreen, EXTENT};
use fparkan_platform_winit::text::StringResources;
use fparkan_runtime::{factory_project_components, Engine};
use std::path::Path;

pub(super) struct RobotDesignerPanel {
    assets: DesignerScreen,
    range: EnvironmentGpuRange,
}

impl RobotDesignerPanel {
    pub(super) fn load(root: &Path, preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let strings = StringResources::open(&root.join("iron3d.dll"))?;
        let read = |id| {
            strings
                .get(id)
                .ok_or_else(|| format!("missing designer label {id:#06x}"))
        };
        let assets = DesignerScreen::load(
            &DirectoryVfs::new(root),
            DesignerLabels {
                title: read(0x5e7)?,
                recent: read(0x616)?,
                send: read(0x184e)?,
                exit: read(0x615)?,
            },
        )?;
        let range = append_picture(preview, EXTENT, [0.0, 0.0, 640.0, 480.0])?;
        Ok(Self { assets, range })
    }

    pub(super) fn range_index(&self) -> usize {
        self.range.range_index
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        menu: Option<&mut FactoryMenu>,
        engine: Option<&Engine>,
    ) -> Result<(), String> {
        let visible = menu.as_ref().is_some_and(|menu| menu.designer.is_some());
        if let Some(menu) = menu {
            if let Some(designer) = menu.designer.as_mut().filter(|view| view.dirty) {
                let project = designer.selected.and_then(|slot| {
                    let choice = &menu.choices[designer.slots.start + slot];
                    let parts = factory_project_components(engine?, choice.scheme)?;
                    Some((slot, choice.name.as_str(), parts))
                });
                let image = self.assets.paint(DesignerPicture {
                    count: designer.slots.len(),
                    project,
                    first_part: designer.first_part,
                    hover: designer.hover,
                })?;
                renderer
                    .update_material_texture(
                        self.range.material_index,
                        0,
                        &picture_texture(EXTENT, image.rgba8),
                    )
                    .map_err(|error| error.to_string())?;
                designer.dirty = false;
            }
        }
        renderer
            .set_draw_range_index_count(self.range.range_index, if visible { 6 } else { 0 })
            .map_err(|error| error.to_string())
    }
}
