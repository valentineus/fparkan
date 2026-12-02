use super::designer_projects::{
    browse_projects, name_character, save_project, PreparedProjectModel, ProjectDialog,
    SavedLayout, NAME_LIMIT,
};
#[cfg(windows)]
use super::robot_designer::RobotDesignerPanel;
use super::{
    append_environment_gradient_material, append_environment_range, quad_indices,
    screen_tl_quad_vertices_pixels, world_pipeline_state, DirectoryVfs, EnvironmentGpuRange,
    LegacyBlendMode, LegacyDepthMode, StaticPreviewScene, StaticVulkanApp, VulkanSmokeRenderer,
    VulkanStaticTexture,
};
use fparkan_assets::designer_screen::{
    self, designer_sockets, DesignerAction, DesignerCategory, DesignerPartsPane, DesignerSocket,
    PART_ROWS,
};
use fparkan_assets::factory_projects::{
    hit_test, FactoryProjectAction, FactoryProjectImages, EXTENT, ORIGIN, PROJECT_SLOTS,
};
use fparkan_prototype::{decode_unit_dat, UnitComponentRecord};
use fparkan_runtime::{
    check_factory_design, edit_factory_project, edit_factory_socket, factory_chassis_choices,
    factory_design_bytes, factory_part_variants, factory_project_components, factory_project_root,
    factory_saved_schemes, factory_socket_choices, loaded_mission_assets, prepare_factory_chassis,
    register_saved_factory_project, Engine, FactoryPartChange, StartingCockpit,
};
use fparkan_world::ObjectHandle;
use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

#[cfg(windows)]
mod strategic;

#[derive(Clone)]
pub(super) struct FactoryChoice {
    pub(super) factory: Option<ObjectHandle>,
    pub(super) scheme: usize,
    pub(super) name: String,
    pub(super) changes: Vec<FactoryPartChange>,
}

pub(super) struct FactoryMenu {
    pub(super) choices: Vec<FactoryChoice>,
    selected: usize,
    cursor: [f32; 2],
    pressed: Option<usize>,
    pub(super) designer: Option<DesignerSession>,
    strategy_plant: Option<ObjectHandle>,
}

pub(super) struct DesignerSession {
    pub(super) slots: Range<usize>,
    pub(super) selected: Option<usize>,
    pub(super) first_part: usize,
    pub(super) first_variant: usize,
    pub(super) category: DesignerCategory,
    pub(super) hover: Option<DesignerAction>,
    pub(super) dirty: bool,
    pub(super) model_started_ms: u32,
    pub(super) changes: Vec<FactoryPartChange>,
    variants: Option<(DesignerAction, Vec<String>)>,
    pub(super) sockets: Vec<DesignerSocket>,
    chassis: Vec<String>,
    pub(super) file_dialog: Option<ProjectDialog>,
    pub(super) file_status: Option<String>,
    pub(super) file_name: Option<String>,
    pub(super) preview_project: Option<Arc<PreparedProjectModel>>,
    imported_scheme: Option<usize>,
    #[cfg(windows)]
    transfer: Option<strategic::StrategicTransfer>,
}

impl DesignerSession {
    pub(super) fn active_scheme(&self, choices: &[FactoryChoice]) -> Option<usize> {
        self.imported_scheme.or_else(|| {
            self.selected
                .map(|slot| choices[self.slots.start + slot].scheme)
        })
    }

    pub(super) fn project_parts<'a>(
        &'a self,
        engine: Option<&'a Engine>,
        choices: &[FactoryChoice],
    ) -> &'a [UnitComponentRecord] {
        self.preview_project
            .as_ref()
            .map(|model| model.project.records.as_slice())
            .or_else(|| {
                self.active_scheme(choices)
                    .and_then(|scheme| factory_project_components(engine?, scheme))
            })
            .unwrap_or_default()
    }

    fn point(&mut self, cursor: [f32; 2], engine: Option<&Engine>, choices: &[FactoryChoice]) {
        let next = designer_screen::hit_test(
            cursor,
            self.slots.len(),
            self.selected.is_some()
                || self.imported_scheme.is_some()
                || self.preview_project.is_some(),
        )
        .or_else(|| {
            designer_screen::category_hit(
                cursor,
                self.project_parts(engine, choices),
                &self.sockets,
            )
            .map(DesignerAction::Category)
        });
        self.dirty |= next != self.hover;
        self.hover = next;
    }

    fn reset_equipment(&mut self) {
        self.category = DesignerCategory::Chassis;
        self.first_part = 0;
        self.first_variant = 0;
        self.variants = None;
    }

    fn scroll_parts(&mut self, pane: DesignerPartsPane, lines: isize, count: usize) {
        let first = match pane {
            DesignerPartsPane::Model => &mut self.first_part,
            DesignerPartsPane::Parts => &mut self.first_variant,
        };
        let next = first
            .saturating_add_signed(lines)
            .min(count.saturating_sub(PART_ROWS));
        self.dirty |= next != *first;
        *first = next;
    }

    fn pane_len(&self, pane: DesignerPartsPane, records: &[UnitComponentRecord]) -> usize {
        match pane {
            DesignerPartsPane::Model => {
                designer_screen::model_rows(self.category, records, &self.sockets).count()
            }
            DesignerPartsPane::Parts => self.visible_variants().map_or(0, |(_, parts)| parts.len()),
        }
    }

    pub(super) fn visible_variants(&self) -> Option<(DesignerAction, &[String])> {
        if self.category == DesignerCategory::Chassis {
            return Some((DesignerAction::Part(0), &self.chassis));
        }
        self.variants
            .as_ref()
            .map(|(component, variants)| (*component, variants.as_slice()))
    }

    fn scroll_files(&mut self, lines: isize) {
        if let Some(ProjectDialog::Load { projects, first }) = &mut self.file_dialog {
            let next = first
                .saturating_add_signed(lines)
                .min(projects.len().saturating_sub(designer_screen::FILE_ROWS));
            self.dirty |= next != *first;
            *first = next;
        }
    }
}

impl FactoryMenu {
    pub(super) fn new(choices: Vec<FactoryChoice>) -> Self {
        Self {
            choices,
            selected: 0,
            cursor: [f32::NAN; 2],
            pressed: None,
            designer: None,
            strategy_plant: None,
        }
    }

    pub(super) fn selected(&self) -> &FactoryChoice {
        &self.choices[self.selected]
    }

    fn factory(&self) -> Option<ObjectHandle> {
        self.strategy_plant
            .or_else(|| self.choices.get(self.selected)?.factory)
    }

    fn navigate(&mut self, backwards: bool) {
        let len = self.choices.len();
        let offset = if backwards { len - 1 } else { 1 };
        self.selected = (self.selected + offset) % len;
    }

    fn visible_slots(&self) -> Range<usize> {
        if self.choices.is_empty() {
            0..0
        } else {
            self.slots_for(self.selected)
        }
    }

    fn slots_for(&self, index: usize) -> Range<usize> {
        let factory = self.choices[index].factory;
        let group_start = self.choices[..index]
            .iter()
            .rposition(|choice| choice.factory != factory)
            .map_or(0, |previous| previous + 1);
        let start = group_start + (index - group_start) / PROJECT_SLOTS * PROJECT_SLOTS;
        let count = self.choices[start..]
            .iter()
            .take(PROJECT_SLOTS)
            .take_while(|choice| choice.factory == factory)
            .count();
        start..start + count
    }

    fn open_designer(&mut self, engine: Option<&Engine>, cockpit: Option<StartingCockpit>) {
        let chassis = engine
            .zip(cockpit)
            .map_or_else(Vec::new, |(engine, cockpit)| {
                factory_chassis_choices(engine, cockpit, self.factory()).unwrap_or_else(|error| {
                    eprintln!("designer_chassis_catalogue_failed {error}");
                    Vec::new()
                })
            });
        let mut designer = DesignerSession {
            slots: self.visible_slots(),
            selected: None,
            first_part: 0,
            first_variant: 0,
            category: DesignerCategory::Chassis,
            hover: None,
            dirty: true,
            model_started_ms: 0,
            changes: Vec::new(),
            variants: None,
            sockets: Vec::new(),
            chassis,
            file_dialog: None,
            file_status: None,
            file_name: None,
            preview_project: None,
            imported_scheme: None,
            #[cfg(windows)]
            transfer: None,
        };
        designer.point(self.cursor, None, &self.choices);
        self.designer = Some(designer);
    }

    fn designer_action(&mut self, action: DesignerAction, clock_ms: u32) {
        let Some(designer) = &mut self.designer else {
            return;
        };
        match action {
            DesignerAction::Project(slot) if slot < designer.slots.len() => {
                designer.selected = Some(slot);
                designer.reset_equipment();
                designer.dirty = true;
                designer.model_started_ms = clock_ms;
                designer
                    .changes
                    .clone_from(&self.choices[designer.slots.start + slot].changes);
                designer.file_name = None;
                designer.imported_scheme = None;
                designer.preview_project = None;
                designer.file_status = None;
            }
            DesignerAction::Send => {
                let destination = if let Some(scheme) = designer.imported_scheme {
                    let factory = self.choices[self.selected].factory;
                    let index = self.selected
                        + self.choices[self.selected..]
                            .iter()
                            .take_while(|choice| choice.factory == factory)
                            .count();
                    self.choices.insert(
                        index,
                        FactoryChoice {
                            factory,
                            scheme,
                            name: designer.file_name.clone().unwrap_or_default(),
                            changes: Vec::new(),
                        },
                    );
                    Some(index)
                } else {
                    designer.selected.map(|slot| designer.slots.start + slot)
                };
                if let Some(index) = destination {
                    self.selected = index;
                    self.choices[self.selected].changes = std::mem::take(&mut designer.changes);
                    if let Some(name) = designer.file_name.take() {
                        self.choices[self.selected].name = name;
                    }
                    self.designer = None;
                }
            }
            DesignerAction::Exit => self.designer = None,
            _ => {}
        }
    }

    fn choose_project_file(&mut self, engine: &Engine, clock_ms: u32) {
        let Some(dialog) = self
            .designer
            .as_mut()
            .and_then(|designer| designer.file_dialog.as_mut())
        else {
            return;
        };
        let ProjectDialog::Load { projects, first } = dialog else {
            return;
        };
        let Some(row) =
            designer_screen::project_file_hit(self.cursor, projects.len().saturating_sub(*first))
        else {
            return;
        };
        let file = projects.remove(*first + row);
        let (choice, scheme, changes, model) = match file.layout {
            SavedLayout::Factory {
                choice,
                scheme,
                changes,
            } => (choice, choice.is_none().then_some(scheme), changes, None),
            SavedLayout::Preview { project, bytes } => {
                let model = match PreparedProjectModel::prepare(engine, project, bytes) {
                    Ok(model) => model,
                    Err(error) => {
                        eprintln!(
                            "designer_project_geometry_failed file={:?} {error}",
                            file.name
                        );
                        let designer = self.designer.as_mut().expect("the designer is open");
                        designer.file_status = Some("Не удалось загрузить модель".into());
                        designer.dirty = true;
                        return;
                    }
                };
                (None, None, Vec::new(), Some(Arc::new(model)))
            }
        };
        let slots = choice.map(|choice| self.slots_for(choice));
        let designer = self.designer.as_mut().expect("the designer is open");
        designer.selected = choice
            .zip(slots.as_ref())
            .map(|(choice, slots)| choice - slots.start);
        if let Some(slots) = slots {
            designer.slots = slots;
        }
        designer.imported_scheme = scheme;
        designer.preview_project = model;
        designer.changes = changes;
        designer.file_name = Some(file.name);
        designer.file_dialog = None;
        designer.file_status = None;
        designer.reset_equipment();
        designer.model_started_ms = clock_ms;
        designer.dirty = true;
        self.refresh_sockets(Some(engine));
    }

    fn refresh_sockets(&mut self, engine: Option<&Engine>) {
        let Some(view) = &mut self.designer else {
            return;
        };
        view.sockets = if let Some(model) = &view.preview_project {
            model.sockets.clone()
        } else {
            engine
                .and_then(|engine| {
                    let scheme = view.active_scheme(&self.choices)?;
                    Some(designer_sockets(
                        loaded_mission_assets(engine)?,
                        factory_project_root(engine, scheme)?,
                        factory_project_components(engine, scheme)?,
                    ))
                })
                .unwrap_or_default()
        };
    }

    fn choose_equipment(
        &mut self,
        engine: Option<&Engine>,
        cockpit: Option<StartingCockpit>,
        clock_ms: u32,
    ) -> bool {
        let Some(view) = &self.designer else {
            return false;
        };
        let records = view.project_parts(engine, &self.choices);
        let Some(action) = designer_screen::equipment_hit(
            self.cursor,
            view.category,
            view.first_part,
            records,
            view.first_variant,
            view.pane_len(DesignerPartsPane::Parts, records),
            &view.sockets,
        ) else {
            return false;
        };
        match action {
            DesignerAction::Category(category) => {
                let view = self.designer.as_mut().expect("designer is open");
                if view.category != category {
                    view.reset_equipment();
                    view.category = category;
                }
            }
            DesignerAction::Part(component) => {
                if component == 0 {
                    let view = self.designer.as_mut().expect("designer is open");
                    view.selected = None;
                    view.imported_scheme = None;
                    view.preview_project = None;
                    view.file_name = None;
                    view.file_status = None;
                    view.changes.clear();
                    view.sockets.clear();
                    view.reset_equipment();
                    view.dirty = true;
                    return true;
                }
                let variants = engine
                    .zip(cockpit)
                    .map(|(engine, cockpit)| {
                        factory_part_variants(engine, cockpit, records, component)
                    })
                    .transpose()
                    .unwrap_or_else(|error| {
                        eprintln!("designer_equipment_unavailable {error}");
                        None
                    })
                    .unwrap_or_default();
                let view = self.designer.as_mut().expect("designer is open");
                view.first_variant = 0;
                view.variants = Some((action, variants));
            }
            DesignerAction::Socket(socket) => {
                if let Some((engine, cockpit)) = engine.zip(cockpit) {
                    if view.sockets[socket].part.is_some() {
                        self.change_socket(engine, cockpit, socket, None, clock_ms);
                    } else {
                        self.select_socket(engine, cockpit, socket);
                    }
                }
            }
            DesignerAction::Variant(index) => {
                let (target, variants) = view.visible_variants().expect("selected mount");
                let resource = variants[index].clone();
                if let DesignerAction::Socket(socket) = target {
                    if view.sockets[socket].part.is_none() {
                        if let Some((engine, cockpit)) = engine.zip(cockpit) {
                            self.change_socket(engine, cockpit, socket, Some(&resource), clock_ms);
                        }
                    }
                    return true;
                }
                let DesignerAction::Part(component) = target else {
                    return false;
                };
                if component == 0 {
                    if records.is_empty() {
                        if let Some((engine, cockpit)) = engine.zip(cockpit) {
                            self.choose_chassis(engine, cockpit, resource, clock_ms);
                        }
                    }
                    return true;
                }
                let base = &records[component].resource_raw;
                let base = base.split(|&byte| byte == 0).next().unwrap_or_default();
                let replace = !base.eq_ignore_ascii_case(resource.as_bytes());
                let view = self.designer.as_mut().expect("designer is open");
                view.changes.retain(|change| change.component != component);
                if replace {
                    view.changes.push(FactoryPartChange {
                        component,
                        resource,
                    });
                }
            }
            DesignerAction::Scroll(pane, forward) => {
                let count = view.pane_len(pane, records);
                self.designer
                    .as_mut()
                    .expect("designer is open")
                    .scroll_parts(pane, if forward { 1 } else { -1 }, count);
            }
            _ => return false,
        }
        self.designer.as_mut().expect("designer is open").dirty = true;
        true
    }

    fn choose_chassis(
        &mut self,
        engine: &Engine,
        cockpit: StartingCockpit,
        resource: String,
        clock_ms: u32,
    ) {
        let result = prepare_factory_chassis(engine, cockpit, self.factory(), &resource)
            .and_then(|project| edit_factory_project(&project, &[]).map(|bytes| (project, bytes)))
            .map_err(|error| error.to_string())
            .and_then(|(project, bytes)| PreparedProjectModel::prepare(engine, project, bytes));
        let view = self.designer.as_mut().expect("designer is open");
        view.dirty = true;
        match result {
            Ok(model) => {
                view.selected = None;
                view.imported_scheme = None;
                view.preview_project = Some(Arc::new(model));
                view.file_name = Some(format!("{resource}.dat"));
                view.model_started_ms = clock_ms;
                view.changes.clear();
                view.file_status = None;
            }
            Err(error) => {
                eprintln!("designer_chassis_preview_failed {error}");
                view.file_status = Some("Не удалось загрузить шасси".into());
            }
        }
        self.refresh_sockets(Some(engine));
    }

    fn select_socket(&mut self, engine: &Engine, cockpit: StartingCockpit, index: usize) {
        let view = self.designer.as_mut().expect("designer is open");
        let variants = factory_socket_choices(engine, cockpit, &view.sockets[index])
            .unwrap_or_else(|error| {
                eprintln!("designer_socket_catalogue_failed {error}");
                Vec::new()
            });
        view.first_variant = 0;
        view.variants = Some((DesignerAction::Socket(index), variants));
        view.dirty = true;
    }

    fn change_socket(
        &mut self,
        engine: &Engine,
        cockpit: StartingCockpit,
        index: usize,
        resource: Option<&str>,
        clock_ms: u32,
    ) {
        let view = self.designer.as_ref().expect("designer is open");
        let socket = view.sockets[index].clone();
        let name = view.file_name.clone().or_else(|| {
            view.selected
                .map(|slot| self.choices[view.slots.start + slot].name.clone())
        });
        let prepare = || {
            let bytes: Arc<[u8]> = if let Some(model) = &view.preview_project {
                model
                    .bytes_with_parts(&view.changes)
                    .map_err(|error| error.to_string())?
            } else {
                let scheme = view
                    .active_scheme(&self.choices)
                    .ok_or("no selected project")?;
                factory_design_bytes(engine, scheme, &view.changes)
                    .map_err(|error| error.to_string())?
                    .into()
            };
            let project = decode_unit_dat(&bytes).map_err(|error| error.to_string())?;
            let project = edit_factory_socket(engine, cockpit, project, &socket, resource)
                .map_err(|error| error.to_string())?;
            let bytes = edit_factory_project(&project, &[]).map_err(|error| error.to_string())?;
            PreparedProjectModel::prepare(engine, project, bytes)
        };
        let result = prepare();
        let view = self.designer.as_mut().expect("designer is open");
        view.dirty = true;
        match result {
            Ok(model) => {
                view.sockets.clone_from(&model.sockets);
                view.preview_project = Some(Arc::new(model));
                view.selected = None;
                view.imported_scheme = None;
                view.file_name = name;
                view.file_status = None;
                view.changes.clear();
                view.variants = None;
                view.model_started_ms = clock_ms;
                let same = view.sockets.iter().position(|mount| {
                    mount.parent == socket.parent
                        && mount.node == socket.node
                        && mount.category == socket.category
                });
                if let Some(same) = same {
                    let target = if resource.is_some() {
                        (same + 1..view.sockets.len())
                            .chain(0..=same)
                            .find(|&index| view.sockets[index].category == socket.category)
                            .unwrap_or(same)
                    } else {
                        same
                    };
                    self.select_socket(engine, cockpit, target);
                }
            }
            Err(error) => {
                eprintln!("designer_socket_edit_failed {error}");
                view.file_status = Some("Не удалось изменить крепление".into());
            }
        }
    }

    pub(super) fn title(&self) -> String {
        if self.strategy_plant.is_some() {
            return "Конструктор варботов".into();
        }
        let choice = self.selected();
        let factory = choice.factory.map_or_else(
            || "Завод".to_owned(),
            |factory| format!("Завод №{}", factory.slot + 1),
        );
        format!(
            "{factory} — {}/{} {} · ↑/↓ выбор · B или Enter заказ · Esc отмена",
            self.selected + 1,
            self.choices.len(),
            choice.name,
        )
    }
}

pub(super) struct FactoryProjectPanel {
    asset_root: PathBuf,
    images: FactoryProjectImages,
    range: EnvironmentGpuRange,
    displayed: Option<ProjectPicture>,
    pub(super) units_directory: PathBuf,
    #[cfg(windows)]
    designer: Option<RobotDesignerPanel>,
}

#[derive(PartialEq, Eq)]
struct ProjectPicture {
    count: usize,
    selected: usize,
    pressed: Option<usize>,
    name: String,
}

impl FactoryProjectPanel {
    #[cfg(windows)]
    pub(super) fn draw_strategic_model(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        active: (usize, u32),
        viewport: [f32; 2],
    ) -> Result<(), String> {
        if let Some(designer) = &mut self.designer {
            designer.draw_factory_model(renderer, active, viewport)?;
        }
        Ok(())
    }
    pub(super) fn load(
        root: &Path,
        preview: &mut StaticPreviewScene,
        engine: &Engine,
    ) -> Result<Self, String> {
        let images = FactoryProjectImages::load(&DirectoryVfs::new(root))?;
        let range = append_picture(
            preview,
            EXTENT,
            [
                ORIGIN[0] as f32,
                ORIGIN[1] as f32,
                EXTENT[0] as f32,
                EXTENT[1] as f32,
            ],
        )?;
        #[cfg(windows)]
        let designer = RobotDesignerPanel::load(root, preview, engine)
            .map(Some)
            .unwrap_or_else(|error| {
                eprintln!("robot_designer_unavailable reason={error}");
                None
            });
        #[cfg(not(windows))]
        let _ = engine;
        Ok(Self {
            asset_root: root.to_owned(),
            images,
            range,
            displayed: None,
            units_directory: root.join("UNITS"),
            #[cfg(windows)]
            designer,
        })
    }

    pub(super) fn designer_available(&self) -> bool {
        #[cfg(windows)]
        {
            self.designer.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub(super) fn ranges(&self) -> impl Iterator<Item = usize> + '_ {
        #[cfg(windows)]
        let designer = self.designer.iter().flat_map(RobotDesignerPanel::ranges);
        #[cfg(not(windows))]
        let designer = std::iter::empty();
        std::iter::once(self.range.range_index).chain(designer)
    }

    pub(super) fn draw(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        mut menu: Option<&mut FactoryMenu>,
        engine: Option<&Engine>,
        viewport: [f32; 2],
        clock_ms: u32,
    ) -> Result<(), String> {
        #[cfg(windows)]
        if let Some(designer) = &mut self.designer {
            designer.draw(renderer, menu.as_deref_mut(), engine, viewport, clock_ms)?;
        }
        #[cfg(not(windows))]
        let _ = (&mut menu, engine, viewport, clock_ms);
        if let Some(menu) = menu.filter(|menu| menu.designer.is_none()) {
            let slots = menu.visible_slots();
            let count = slots.len();
            let selected = menu.selected - slots.start;
            let pressed = menu.pressed.take();
            let name = &menu.selected().name;
            let unchanged = self.displayed.as_ref().is_some_and(|picture| {
                picture.count == count
                    && picture.selected == selected
                    && picture.pressed == pressed
                    && picture.name == *name
            });
            if !unchanged {
                let image =
                    self.images
                        .paint(count, selected, pressed, name, self.designer_available())?;
                renderer
                    .update_material_texture(
                        self.range.material_index,
                        0,
                        &picture_texture(EXTENT, image.rgba8),
                    )
                    .map_err(|error| error.to_string())?;
                self.displayed = Some(ProjectPicture {
                    count,
                    selected,
                    pressed,
                    name: name.clone(),
                });
            }
            renderer
                .set_draw_range_index_count(self.range.range_index, 6)
                .map_err(|error| error.to_string())
        } else {
            renderer
                .set_draw_range_index_count(self.range.range_index, 0)
                .map_err(|error| error.to_string())
        }
    }
}

impl StaticVulkanApp {
    fn send_designer_project(&mut self) {
        #[cfg(windows)]
        if let Some(plant) = self
            .factory_menu
            .as_ref()
            .and_then(|menu| menu.strategy_plant)
        {
            self.send_strategic_project(plant);
            return;
        }
        let (Some(menu), Some(engine), Some(cockpit)) =
            (&self.factory_menu, &mut self.mission_engine, self.cockpit)
        else {
            return;
        };
        let Some(designer) = &menu.designer else {
            return;
        };
        let Some(panel) = &self.overlay.factory_projects else {
            return;
        };
        let root = panel.asset_root.clone();
        let detached = designer.preview_project.clone();
        let scheme = if let Some(project) = &detached {
            project
                .bytes_with_parts(&designer.changes)
                .and_then(|bytes| {
                    register_saved_factory_project(engine, cockpit, menu.selected().factory, bytes)
                })
        } else if let Some(scheme) = designer.active_scheme(&menu.choices) {
            check_factory_design(engine, cockpit, scheme, &designer.changes).map(|()| scheme)
        } else {
            return;
        };
        let scheme = match scheme {
            Ok(scheme) => scheme,
            Err(error) => {
                eprintln!("designer_transfer_rejected {error}");
                #[cfg(windows)]
                self.present_computer_notice(0x83f, self.simulation_time_ms);
                return;
            }
        };
        if let Err(error) = self.append_factory_scene(&root) {
            eprintln!("designer_transfer_geometry_failed {error}");
            if let Some(designer) = self
                .factory_menu
                .as_mut()
                .and_then(|menu| menu.designer.as_mut())
            {
                designer.file_status = Some("Не удалось подготовить модель".into());
                designer.dirty = true;
            }
            return;
        }
        let menu = self
            .factory_menu
            .as_mut()
            .expect("designer menu remains open");
        if let (Some(project), Some(designer)) = (detached, &mut menu.designer) {
            designer.imported_scheme = Some(scheme);
            designer.changes.clear();
            #[cfg(windows)]
            if let Some(panel) = self
                .overlay
                .factory_projects
                .as_mut()
                .and_then(|panel| panel.designer.as_mut())
            {
                panel.remember_live_model(scheme, project);
            }
            #[cfg(not(windows))]
            let _ = project;
        }
        menu.designer_action(DesignerAction::Send, self.simulation_time_ms);
    }

    fn leave_designer(&mut self) {
        if let Some(menu) = &mut self.factory_menu {
            if menu.strategy_plant.is_some() {
                self.factory_menu = None;
            } else {
                menu.designer_action(DesignerAction::Exit, self.simulation_time_ms);
            }
        }
    }

    pub(super) fn handle_designer_project_key(
        &mut self,
        key: PhysicalKey,
        text: Option<&str>,
        state: ElementState,
        repeat: bool,
    ) -> bool {
        let Some(menu) = &mut self.factory_menu else {
            return false;
        };
        let Some(designer) = menu
            .designer
            .as_mut()
            .filter(|view| view.file_dialog.is_some())
        else {
            return false;
        };
        if state != ElementState::Pressed || self.mission_paused {
            return true;
        }
        if key == PhysicalKey::Code(KeyCode::Escape) {
            designer.file_dialog = None;
            designer.dirty = true;
            return true;
        }
        let active_scheme = designer.active_scheme(&menu.choices);
        let Some(ProjectDialog::Save { name }) = &mut designer.file_dialog else {
            match key {
                PhysicalKey::Code(KeyCode::ArrowUp) => designer.scroll_files(-1),
                PhysicalKey::Code(KeyCode::ArrowDown) => designer.scroll_files(1),
                _ => {}
            }
            return true;
        };
        match key {
            PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => {
                if repeat {
                    return true;
                }
                let result = (|| {
                    let panel = self
                        .overlay
                        .factory_projects
                        .as_ref()
                        .ok_or("no factory panel")?;
                    let bytes: Arc<[u8]> = if let Some(project) = &designer.preview_project {
                        project
                            .bytes_with_parts(&designer.changes)
                            .map_err(|error| error.to_string())?
                    } else {
                        let engine = self.mission_engine.as_ref().ok_or("no mission")?;
                        let scheme = active_scheme.ok_or("no selected project")?;
                        factory_design_bytes(engine, scheme, &designer.changes)
                            .map_err(|error| error.to_string())?
                            .into()
                    };
                    save_project(&panel.units_directory, name, &bytes)
                        .map_err(|error| error.to_string())
                })();
                match result {
                    Ok(filename) => {
                        designer.file_status = Some(filename.clone());
                        designer.file_name = Some(filename);
                        designer.file_dialog = None;
                    }
                    Err(error) => {
                        eprintln!("designer_project_save_failed {error}");
                        designer.file_status = Some("Не удалось сохранить проект".into());
                    }
                }
            }
            PhysicalKey::Code(KeyCode::Backspace) => {
                name.pop();
                designer.file_status = None;
            }
            _ => {
                if let Some(text) = text {
                    let remaining = NAME_LIMIT.saturating_sub(name.chars().count());
                    name.extend(
                        text.chars()
                            .filter(|&character| name_character(character))
                            .take(remaining),
                    );
                    designer.file_status = None;
                }
            }
        }
        designer.dirty = true;
        true
    }

    pub(super) fn handle_factory_key(
        &mut self,
        code: KeyCode,
        state: ElementState,
        repeat: bool,
    ) -> bool {
        let Some(menu) = &mut self.factory_menu else {
            return false;
        };
        if state == ElementState::Pressed && !repeat && !self.mission_paused {
            if menu.designer.is_some() {
                match code {
                    KeyCode::Escape => self.leave_designer(),
                    KeyCode::Enter | KeyCode::NumpadEnter => self.send_designer_project(),
                    _ => {}
                }
                self.update_mission_title();
                return true;
            }
            match code {
                KeyCode::ArrowUp => menu.navigate(true),
                KeyCode::ArrowDown => menu.navigate(false),
                KeyCode::KeyB | KeyCode::Enter | KeyCode::NumpadEnter => {
                    self.player_build_pressed = true;
                }
                KeyCode::Escape => {
                    self.factory_menu = None;
                    self.set_mouse_look(self.window_focused && self.cockpit.is_some());
                }
                _ => {}
            }
            self.update_mission_title();
        }
        true
    }

    pub(super) fn handle_factory_pointer(&mut self, event: &WindowEvent) -> bool {
        let designer_available = self
            .overlay
            .factory_projects
            .as_ref()
            .is_some_and(FactoryProjectPanel::designer_available);
        let Some(menu) = &mut self.factory_menu else {
            return false;
        };
        #[cfg(windows)]
        if menu
            .designer
            .as_ref()
            .is_some_and(|view| view.transfer.is_some())
            && matches!(
                event,
                WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. }
            )
        {
            return true;
        }
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(window) = self.window.as_ref() {
                    let size = window.inner_size();
                    if size.width != 0 && size.height != 0 {
                        menu.cursor = [
                            position.x as f32 * 640.0 / size.width as f32,
                            position.y as f32 * 480.0 / size.height as f32,
                        ];
                        if let Some(designer) = &mut menu.designer {
                            designer.point(
                                menu.cursor,
                                self.mission_engine.as_ref(),
                                &menu.choices,
                            );
                        }
                    }
                }
                true
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                menu.cursor = [f32::NAN; 2];
                if let Some(designer) = &mut menu.designer {
                    designer.point(menu.cursor, self.mission_engine.as_ref(), &menu.choices);
                }
                false
            }
            WindowEvent::MouseWheel { delta, .. } if menu.designer.is_some() => {
                let designer = menu.designer.as_mut().expect("the designer is open");
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(point) => point.y as f32,
                };
                if y == 0.0 {
                    return true;
                }
                if designer.file_dialog.is_some() {
                    designer.scroll_files(-y.signum() as isize);
                    return true;
                }
                if let Some(pane) = DesignerPartsPane::at(menu.cursor) {
                    let parts = designer.project_parts(self.mission_engine.as_ref(), &menu.choices);
                    let count = designer.pane_len(pane, parts);
                    designer.scroll_parts(pane, -y.signum() as isize, count);
                }
                true
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *state == ElementState::Pressed
                    && *button == MouseButton::Left
                    && !self.mission_paused
                {
                    if let Some(designer) = &menu.designer {
                        if designer.file_dialog.is_some() {
                            if let Some(engine) = &self.mission_engine {
                                menu.choose_project_file(engine, self.simulation_time_ms);
                            }
                            return true;
                        }
                        match designer.hover {
                            Some(DesignerAction::Save) => {
                                let designer =
                                    menu.designer.as_mut().expect("the designer is open");
                                designer.file_dialog = Some(ProjectDialog::Save {
                                    name: String::new(),
                                });
                                designer.file_status = None;
                                designer.dirty = true;
                                return true;
                            }
                            Some(DesignerAction::Load) => {
                                let factory = menu.factory();
                                let choices: Vec<_> = menu
                                    .choices
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, choice)| choice.factory == factory)
                                    .map(|(index, choice)| (index, choice.scheme))
                                    .collect();
                                let designer =
                                    menu.designer.as_mut().expect("the designer is open");
                                if let (Some(engine), Some(panel), Some(cockpit)) = (
                                    &self.mission_engine,
                                    &self.overlay.factory_projects,
                                    self.cockpit,
                                ) {
                                    let prepared = factory_saved_schemes(engine, cockpit, factory)
                                        .unwrap_or_default();
                                    match browse_projects(
                                        &panel.units_directory,
                                        engine,
                                        cockpit,
                                        factory,
                                        &choices,
                                        &prepared,
                                    ) {
                                        Ok(projects) if !projects.is_empty() => {
                                            designer.file_status = None;
                                            designer.file_dialog =
                                                Some(ProjectDialog::Load { projects, first: 0 });
                                        }
                                        Ok(_) => {
                                            designer.file_status =
                                                Some("Нет доступных проектов".into())
                                        }
                                        Err(error) => {
                                            eprintln!("designer_project_list_failed {error}");
                                            designer.file_status =
                                                Some("Не удалось открыть список проектов".into());
                                        }
                                    }
                                }
                                designer.dirty = true;
                                return true;
                            }
                            _ => {}
                        }
                        let hover = designer.hover;
                        if menu.choose_equipment(
                            self.mission_engine.as_ref(),
                            self.cockpit,
                            self.simulation_time_ms,
                        ) {
                            return true;
                        }
                        if let Some(action) = hover {
                            match action {
                                DesignerAction::Send => self.send_designer_project(),
                                DesignerAction::Exit => self.leave_designer(),
                                _ => {
                                    menu.designer_action(action, self.simulation_time_ms);
                                    if matches!(action, DesignerAction::Project(_)) {
                                        menu.refresh_sockets(self.mission_engine.as_ref());
                                    }
                                }
                            }
                            self.update_mission_title();
                        }
                        return true;
                    }
                    let slots = menu.visible_slots();
                    match hit_test(menu.cursor, slots.len()) {
                        Some(FactoryProjectAction::Select(index)) => {
                            menu.selected = slots.start + index;
                            menu.pressed = Some(index);
                            self.update_mission_title();
                        }
                        Some(FactoryProjectAction::Build) => self.player_build_pressed = true,
                        Some(FactoryProjectAction::Designer) if designer_available => {
                            menu.open_designer(self.mission_engine.as_ref(), self.cockpit)
                        }
                        Some(FactoryProjectAction::Designer) => {}
                        None => {}
                    }
                }
                true
            }
            _ => false,
        }
    }
}

pub(super) fn append_picture(
    preview: &mut StaticPreviewScene,
    extent: [u32; 2],
    [x, y, width, height]: [f32; 4],
) -> Result<EnvironmentGpuRange, String> {
    let material = append_environment_gradient_material(&mut preview.materials)?;
    preview.materials[material].screen_tl = true;
    preview.materials[material].sky_far_depth = false;
    preview.materials[material].texture =
        picture_texture(extent, vec![0; (extent[0] * extent[1] * 4) as usize]);
    let vertices = screen_tl_quad_vertices_pixels(
        [x + width * 0.5, y + height * 0.5],
        width * 0.5,
        height * 0.5,
        [640.0, 480.0],
        [1.0; 3],
        1.0,
        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
    );
    append_environment_range(
        &mut preview.mesh,
        material,
        vertices.to_vec(),
        quad_indices(1)?,
        world_pipeline_state(LegacyBlendMode::SourceAlpha, LegacyDepthMode::Disabled),
    )
}

pub(super) fn picture_texture([width, height]: [u32; 2], rgba8: Vec<u8>) -> VulkanStaticTexture {
    VulkanStaticTexture {
        width,
        height,
        rgba8,
        mip_levels: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_slots_are_scoped_to_the_selected_factory() {
        let choices = (0..8)
            .map(|scheme| FactoryChoice {
                factory: Some(ObjectHandle {
                    slot: u32::from(scheme >= 6),
                    generation: 0,
                }),
                scheme,
                name: format!("{scheme}.dat"),
                changes: Vec::new(),
            })
            .collect();
        let mut menu = FactoryMenu::new(choices);
        assert_eq!(menu.visible_slots(), 0..5);
        menu.selected = 5;
        assert_eq!(menu.visible_slots(), 5..6);
        menu.navigate(false);
        assert_eq!(menu.visible_slots(), 6..8);
    }

    #[test]
    fn previewing_a_project_changes_the_factory_selection_only_on_transfer() {
        let mut menu = FactoryMenu::new(
            (0..2)
                .map(|scheme| FactoryChoice {
                    factory: None,
                    scheme,
                    name: format!("{scheme}.dat"),
                    changes: Vec::new(),
                })
                .collect(),
        );
        menu.open_designer(None, None);
        menu.designer_action(DesignerAction::Send, 0);
        assert!(menu.designer.is_some());
        menu.designer_action(DesignerAction::Project(1), 0);
        menu.designer_action(DesignerAction::Exit, 0);
        assert_eq!(menu.selected().scheme, 0);

        menu.open_designer(None, None);
        menu.designer_action(DesignerAction::Project(1), 0);
        menu.designer_action(DesignerAction::Send, 0);
        assert!(menu.designer.is_none());
        assert_eq!(menu.selected().scheme, 1);
    }
}
