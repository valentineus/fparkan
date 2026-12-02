use super::{
    designer_model::{DesignerModel, DesignerModels},
    designer_projects::{PreparedProjectModel, ProjectDialog},
    factory_menu::{append_picture, picture_texture, FactoryMenu},
    DirectoryVfs, EnvironmentGpuRange, StaticPreviewScene, VulkanSmokeRenderer,
};
use fparkan_assets::designer_screen::{
    DesignerCategory, DesignerFileView, DesignerLabels, DesignerPicture, DesignerScreen, EXTENT,
    FILE_ROWS, MODEL_VIEWPORT,
};
use fparkan_platform_winit::text::StringResources;
use fparkan_runtime::{factory_design_parts, factory_project_components, Engine};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Weak},
};

pub(super) struct RobotDesignerPanel {
    assets: DesignerScreen,
    background: EnvironmentGpuRange,
    models: DesignerModels,
    live_models: HashMap<usize, Arc<PreparedProjectModel>>,
    uploaded: Option<(Weak<PreparedProjectModel>, DesignerModel)>,
    range: EnvironmentGpuRange,
}

impl RobotDesignerPanel {
    pub(super) fn draw_factory_model(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        active: (usize, u32),
        viewport: [f32; 2],
    ) -> Result<(), String> {
        let rect = fparkan_assets::strategic_factory::MODEL_RECT;
        let live = self.live_models.get(&active.0);
        self.models
            .draw_in(renderer, live.is_none().then_some(active), viewport, rect)?;
        if let Some(project) = live {
            Self::draw_uploaded(
                &mut self.uploaded,
                renderer,
                project,
                active.1,
                viewport,
                rect,
                self.background.range_index,
            )?;
        }
        Ok(())
    }
    pub(super) fn load(
        root: &Path,
        preview: &mut StaticPreviewScene,
        engine: &Engine,
    ) -> Result<Self, String> {
        let strings = StringResources::open(&root.join("iron3d.dll"))?;
        let read = |id| {
            strings
                .get(id)
                .ok_or_else(|| format!("missing designer label {id:#06x}"))
        };
        let categories = DesignerCategory::ALL
            .into_iter()
            .map(|category| read(u32::from(category.label_id())))
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| "designer category label count mismatch")?;
        let assets = DesignerScreen::load(
            &DirectoryVfs::new(root),
            DesignerLabels {
                title: read(0x5e7)?,
                recent: read(0x616)?,
                send: read(0x184e)?,
                save: read(0x613)?,
                load: read(0x614)?,
                filename: read(0xbf0)?,
                exit: read(0x615)?,
                categories,
                parts_panel: read(0xbe9)?,
                model_panel: read(0xbea)?,
            },
        )?;
        let screen = [0.0, 0.0, 640.0, 480.0];
        let background = append_picture(preview, EXTENT, screen)?;
        preview.materials[background.material_index].texture =
            picture_texture(EXTENT, assets.paint_background().rgba8);
        let models = DesignerModels::prepare(engine, preview)?;
        let range = append_picture(preview, EXTENT, screen)?;
        Ok(Self {
            assets,
            background,
            models,
            live_models: HashMap::new(),
            uploaded: None,
            range,
        })
    }

    pub(super) fn ranges(&self) -> impl Iterator<Item = usize> + '_ {
        [self.background.range_index, self.range.range_index]
            .into_iter()
            .chain(self.models.ranges())
    }

    pub(super) fn remember_live_model(
        &mut self,
        scheme: usize,
        project: Arc<PreparedProjectModel>,
    ) {
        self.live_models.entry(scheme).or_insert(project);
        self.uploaded = None;
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        menu: Option<&mut FactoryMenu>,
        engine: Option<&Engine>,
        viewport: [f32; 2],
        clock_ms: u32,
    ) -> Result<(), String> {
        let visible = menu.as_ref().is_some_and(|menu| menu.designer.is_some());
        let active = menu.as_ref().and_then(|menu| {
            let designer = menu.designer.as_ref()?;
            Some((
                designer.active_scheme(&menu.choices)?,
                clock_ms.saturating_sub(designer.model_started_ms),
            ))
        });
        let live = menu.as_ref().and_then(|menu| {
            let designer = menu.designer.as_ref()?;
            Some((
                designer.preview_project.as_ref().or_else(|| {
                    self.live_models
                        .get(&designer.active_scheme(&menu.choices)?)
                })?,
                clock_ms.saturating_sub(designer.model_started_ms),
            ))
        });
        self.models
            .draw(renderer, active.filter(|_| live.is_none()), viewport)?;
        if let Some((project, elapsed)) = live {
            Self::draw_uploaded(
                &mut self.uploaded,
                renderer,
                project,
                elapsed,
                viewport,
                MODEL_VIEWPORT,
                self.range.range_index,
            )?;
        }
        if let Some(menu) = menu {
            if let Some(designer) = menu.designer.as_mut().filter(|view| view.dirty) {
                let buildable = designer.active_scheme(&menu.choices);
                let project = buildable
                    .and_then(|scheme| {
                        let parts = factory_project_components(engine?, scheme)?;
                        let slot = designer.selected.unwrap_or(designer.slots.len());
                        let name = designer.file_name.as_deref().or_else(|| {
                            designer
                                .selected
                                .map(|slot| menu.choices[designer.slots.start + slot].name.as_str())
                        })?;
                        Some((slot, name, parts))
                    })
                    .or_else(|| {
                        let project = designer.preview_project.as_ref()?;
                        Some((
                            designer.slots.len(),
                            designer.file_name.as_deref()?,
                            project.project.records.as_slice(),
                        ))
                    });
                let modified = project
                    .filter(|_| !designer.changes.is_empty())
                    .map(|(_, _, parts)| factory_design_parts(parts, &designer.changes))
                    .transpose()
                    .map_err(|error| error.to_string())?;
                let files;
                let file_dialog = match &designer.file_dialog {
                    Some(ProjectDialog::Save { name }) => Some(DesignerFileView::Save(name)),
                    Some(ProjectDialog::Load { projects, first }) => {
                        files = projects
                            .iter()
                            .skip(*first)
                            .take(FILE_ROWS)
                            .map(|project| project.name.as_str())
                            .collect::<Vec<_>>();
                        Some(DesignerFileView::Load(&files))
                    }
                    None => None,
                };
                let image = self.assets.paint(DesignerPicture {
                    count: designer.slots.len(),
                    project: project.map(|(slot, name, parts)| {
                        (slot, name, modified.as_deref().unwrap_or(parts))
                    }),
                    first_part: designer.first_part,
                    first_variant: designer.first_variant,
                    category: designer.category,
                    variants: designer.visible_variants(),
                    sockets: &designer.sockets,
                    hover: designer.hover,
                    file_dialog,
                    file_status: designer.file_status.as_deref(),
                    buildable: buildable.is_some() || designer.preview_project.is_some(),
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
        for range in [self.background, self.range] {
            renderer
                .set_draw_range_index_count(range.range_index, if visible { 6 } else { 0 })
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn draw_uploaded(
        uploaded: &mut Option<(Weak<PreparedProjectModel>, DesignerModel)>,
        renderer: &mut VulkanSmokeRenderer,
        project: &Arc<PreparedProjectModel>,
        elapsed: u32,
        viewport: [f32; 2],
        rect: [f32; 4],
        draw_before: usize,
    ) -> Result<(), String> {
        let source = Arc::downgrade(project);
        if !uploaded
            .as_ref()
            .is_some_and(|(previous, _)| Weak::ptr_eq(previous, &source))
        {
            let geometry = &project.geometry;
            let ranges = renderer
                .upload_preview_mesh(&geometry.mesh, &geometry.materials)
                .map_err(|error| error.to_string())?;
            *uploaded = Some((
                source,
                DesignerModel::uploaded(ranges, geometry.center, geometry.radius),
            ));
        }
        let mut view = uploaded
            .as_ref()
            .expect("uploaded designer mesh")
            .1
            .view_in(elapsed, viewport, rect);
        view.draw_before = Some(draw_before);
        renderer
            .set_model_preview(Some(view))
            .map_err(|error| error.to_string())
    }
}
