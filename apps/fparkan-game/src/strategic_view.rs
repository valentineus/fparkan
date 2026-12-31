use super::{
    add3, player_movement_key, scale3, screen_ray_from_pixels, LegacyD3d7Projection,
    PreviewCameraFrame, StaticVulkanApp,
};
#[cfg(windows)]
use fparkan_assets::strategic_buildings::{self, Hit as BuildingHit};
#[cfg(windows)]
use fparkan_assets::strategic_factory::FactoryAction;
use fparkan_assets::strategic_roster::{
    covers_pointer, hit_test, order_at, CockpitControl, ListHit, RosterOrder,
};
use fparkan_assets::strategy_cursor::StrategyCursor;
use fparkan_assets::strategy_toolbar::{
    command_button_at, ToolbarAction, ToolbarFold, ToolbarLayout,
};
use fparkan_runtime::strategic_buildings::BuildingSection;
#[cfg(windows)]
use fparkan_runtime::strategic_buildings::{building_rows, BuildingRow};
use fparkan_runtime::strategic_roster::{warbot_rows, WarbotRow};
use fparkan_runtime::strategic_view::{
    command_post, mobile_command_post, CommandCamera, CommandCameraInput, CommandPost, COMMAND_FOV,
};
use fparkan_runtime::{
    projectile_unit_hit, satellite_contacts,
    strategic_orders::{self, PatrolTarget},
    RemoteWarbotControl,
};
use fparkan_terrain::{FullSurfaceMask, SurfaceHit, SurfaceQuery};
use fparkan_world::{ObjectHandle, OriginalObjectId};
use winit::{
    event::{ElementState, KeyEvent, MouseButton, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

pub(super) fn captured_command_target(
    engine: &super::Engine,
    hero: super::StartingCockpit,
    id: OriginalObjectId,
) -> Option<ObjectHandle> {
    let target = fparkan_runtime::mission_object_handle(engine, id)?;
    mobile_command_post(engine, hero, target).map(|_| target)
}

pub(super) struct ActiveCommandView {
    camera: CommandCamera,
    command_posts: Vec<CommandPost>,
    pointer: Option<[f32; 2]>,
    toolbar: ToolbarFold,
    pub(super) warbots_open: bool,
    #[cfg(windows)]
    factory: Option<FactorySelection>,
    #[cfg(windows)]
    building_section: Option<BuildingSection>,
    #[cfg(windows)]
    selected_building: Option<ObjectHandle>,
    pub(super) selected_warbot: Option<ObjectHandle>,
    order_input: Option<OrderInput>,
}

enum OrderInput {
    Route(Vec<[f32; 2]>),
    Patrol,
}

#[cfg(windows)]
#[derive(Default)]
struct FactorySelection {
    plant: Option<ObjectHandle>,
    scheme: Option<usize>,
    viewing_active: bool,
    model_started_ms: u32,
}

#[cfg(windows)]
impl FactorySelection {
    fn select_project(&mut self, scheme: usize, now_ms: u32) {
        self.scheme = Some(scheme);
        self.viewing_active = false;
        self.model_started_ms = now_ms;
    }

    fn cancel_order(
        &mut self,
        engine: &mut super::Engine,
        cockpit: super::StartingCockpit,
        plant: &fparkan_runtime::FactoryPanelPlant,
        now_ms: u32,
    ) -> Result<(), fparkan_runtime::EngineError> {
        fparkan_runtime::cancel_clan_factory_order(engine, cockpit, plant.handle)?;
        // Stopping returns the card to the first recent project, if one exists.
        self.scheme = plant.projects.first().copied();
        self.viewing_active = false;
        self.model_started_ms = now_ms;
        Ok(())
    }

    fn frame(
        &mut self,
        plants: Vec<fparkan_runtime::FactoryPanelPlant>,
        now_ms: u32,
        designer_available: bool,
    ) -> Option<super::strategic_factory_hud::FactoryFrame> {
        let active_plant = plants
            .iter()
            .position(|plant| Some(plant.handle) == self.plant)
            .unwrap_or(0);
        let plant = plants.get(active_plant)?;
        let changed_plant = Some(plant.handle) != self.plant;
        if changed_plant || (self.viewing_active && plant.active_project.is_none()) {
            self.viewing_active = false;
            self.scheme = None;
            self.model_started_ms = now_ms;
        }
        let selected = plant
            .projects
            .iter()
            .position(|&scheme| Some(scheme) == self.scheme)
            .or_else(|| (!plant.projects.is_empty()).then_some(0));
        let scheme = selected.map(|slot| plant.projects[slot]);
        if scheme != self.scheme {
            self.model_started_ms = now_ms;
        }
        self.plant = Some(plant.handle);
        self.scheme = scheme;
        Some(super::strategic_factory_hud::FactoryFrame {
            plants,
            active_plant,
            selected,
            viewing_active: self.viewing_active,
            model_started_ms: self.model_started_ms,
            designer_available,
        })
    }
}

impl ActiveCommandView {
    pub(super) fn building_section(&self) -> Option<BuildingSection> {
        #[cfg(windows)]
        return self.building_section;
        #[cfg(not(windows))]
        None
    }

    pub(super) fn selected_building(&self) -> Option<ObjectHandle> {
        #[cfg(windows)]
        return self.selected_building;
        #[cfg(not(windows))]
        None
    }

    #[cfg(windows)]
    fn select_building(&mut self, row: BuildingRow) -> Option<BuildingRow> {
        if self.selected_building == Some(row.handle) {
            return None;
        }
        self.selected_building = Some(row.handle);
        self.selected_warbot = None;
        Some(row)
    }

    #[cfg(windows)]
    fn refresh_building_selection(&mut self, rows: &[BuildingRow]) -> Option<BuildingRow> {
        if rows
            .iter()
            .any(|row| Some(row.handle) == self.selected_building)
        {
            return None;
        }
        if let Some(&row) = rows.first() {
            return self.select_building(row);
        }
        self.selected_building = None;
        None
    }

    #[cfg(windows)]
    fn focus_bunker(
        &mut self,
        engine: &super::Engine,
        cockpit: super::StartingCockpit,
        target: ObjectHandle,
    ) {
        let Some(previous) = self.camera.focus_bunker(engine, cockpit, target) else {
            return;
        };
        let post = CommandPost::Bunker(target);
        if let Some(index) = self.command_posts.iter().position(|&entry| entry == post) {
            self.command_posts.truncate(index);
        } else {
            self.command_posts.push(previous);
        }
    }

    pub(super) fn factories_open(&self) -> bool {
        #[cfg(windows)]
        {
            self.factory.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
    fn refresh_warbots(&mut self, rows: &[WarbotRow]) -> Option<WarbotRow> {
        let opening = !self.warbots_open;
        self.warbots_open = !rows.is_empty();
        // Opening filters depleted controllers; an already open list keeps its
        // manually selected row until that row leaves the registry.
        if rows
            .iter()
            .any(|row| Some(row.handle) == self.selected_warbot && (!opening || row.selectable))
        {
            return None;
        }
        let first = rows.iter().copied().find(|row| row.selectable);
        self.selected_warbot = first.map(|row| row.handle);
        self.order_input = None;
        first
    }

    fn toggle_warbots(
        &mut self,
        engine: &super::Engine,
        cockpit: super::StartingCockpit,
    ) -> Option<WarbotRow> {
        // Use the same availability as the toolbar before changing another panel.
        if !fparkan_runtime::strategic_toolbar::available_sections(engine, cockpit)[0] {
            return None;
        }
        if self.warbots_open {
            self.warbots_open = false;
            return None;
        }
        #[cfg(windows)]
        {
            self.factory = None;
            self.building_section = None;
            self.selected_building = None;
        }
        self.refresh_warbots(&warbot_rows(engine, cockpit))
    }
    fn select_warbot(&mut self, row: WarbotRow) -> bool {
        if Some(row.handle) == self.selected_warbot {
            return false;
        }
        self.selected_warbot = Some(row.handle);
        self.order_input = None;
        row.selectable
    }

    pub(super) fn route_draft(&self) -> Option<&[[f32; 2]]> {
        match &self.order_input {
            Some(OrderInput::Route(points)) => Some(points),
            _ => None,
        }
    }

    pub(super) fn pointer(&self) -> Option<[f32; 2]> {
        self.pointer
    }

    pub(super) fn toolbar_layout(&self) -> ToolbarLayout {
        self.toolbar.layout()
    }

    #[cfg(windows)]
    pub(super) fn order_panel(&self, rows: &[WarbotRow]) -> Option<Option<RosterOrder>> {
        rows.iter()
            .any(|row| Some(row.handle) == self.selected_warbot && row.selectable)
            .then(|| self.pointer.and_then(|xy| order_at(xy, rows.len())))
    }
}

impl StaticVulkanApp {
    pub(super) fn shows_strategy_cursor(&self) -> bool {
        self.overlay.strategy_cursor.is_some()
            && self.window_focused
            && !self.mission_paused
            && self.factory_menu.is_none()
            && self
                .command_view
                .as_ref()
                .is_some_and(|view| view.pointer.is_some())
    }

    pub(super) fn strategy_cursor(&self, rows: usize) -> Option<([f32; 2], StrategyCursor)> {
        let view = self
            .command_view
            .as_ref()
            .filter(|_| self.shows_strategy_cursor())?;
        let xy = view.pointer?;
        let kind = match view
            .order_input
            .as_ref()
            .filter(|_| !self.over_strategy_controls(xy, rows))
        {
            Some(OrderInput::Route(_)) => {
                if self.pick_route_point(xy, view.selected_warbot).is_some() {
                    StrategyCursor::Place
                } else {
                    StrategyCursor::WrongPlace
                }
            }
            Some(OrderInput::Patrol)
                if self.pick_patrol_target(xy, view.selected_warbot).is_some() =>
            {
                StrategyCursor::Guard
            }
            _ => StrategyCursor::Arrow,
        };
        Some((xy, kind))
    }

    pub(super) fn open_strategy(&mut self) -> bool {
        if self.factory_menu.is_some() || self.demo_camera.is_some() || self.mission_paused {
            return false;
        }
        let Some((engine, cockpit)) = self.mission_engine.as_ref().zip(self.cockpit) else {
            return false;
        };
        let Some(post) = command_post(engine, cockpit)
            .or_else(|| mobile_command_post(engine, cockpit, self.selected_contact?))
        else {
            return false;
        };
        let Some(camera) = CommandCamera::new(engine, post) else {
            return false;
        };
        self.command_view = Some(ActiveCommandView {
            camera,
            command_posts: Vec::new(),
            pointer: None,
            toolbar: ToolbarFold::default(),
            warbots_open: false,
            #[cfg(windows)]
            factory: None,
            #[cfg(windows)]
            building_section: None,
            #[cfg(windows)]
            selected_building: None,
            selected_warbot: None,
            order_input: None,
        });
        self.camera_mode = "strategic";
        self.player_mouse = [0.0; 2];
        self.player_move_pressed = Default::default();
        self.pressed_keys.clear();
        self.set_mouse_look(false);
        true
    }

    pub(super) fn close_strategy(&mut self) {
        self.command_view = None;
        self.pressed_keys.clear();
        self.camera_mode = if self.boarded_hero_index.is_some() {
            "vehicle-cockpit"
        } else {
            "starting-cockpit"
        };
        self.set_mouse_look(self.window_focused && !self.mission_paused);
    }

    pub(super) fn strategic_frame(
        &mut self,
        viewport: [f32; 2],
        dt: f32,
    ) -> Option<PreviewCameraFrame> {
        let mut view = self.command_view.take()?;
        let axis = |first, second, first_sign: i8| {
            if self.pressed_keys.contains(&first) {
                first_sign
            } else {
                -first_sign * i8::from(self.pressed_keys.contains(&second))
            }
        };
        let input = CommandCameraInput {
            translation: [
                axis(KeyCode::ArrowLeft, KeyCode::ArrowRight, -1),
                axis(KeyCode::ArrowUp, KeyCode::ArrowDown, 1),
                axis(KeyCode::PageUp, KeyCode::PageDown, 1),
            ],
            rotation: view
                .pointer
                .map_or([0, 0], CommandCameraInput::edge_rotation),
        };
        let dt = if self.mission_paused || !self.window_focused {
            0.0
        } else {
            dt
        };
        let frame = self
            .mission_engine
            .as_ref()
            .and_then(|engine| {
                view.camera.sample(engine, dt, input, |segment| {
                    self.building_segment_hit(segment, true)
                        .inspect_err(|error| eprintln!("strategic camera height: {error}"))
                        .ok()
                        .flatten()
                        .map(|hit| hit[2])
                })
            })
            .and_then(|transform| {
                PreviewCameraFrame::from_terrain_sample(
                    transform,
                    LegacyD3d7Projection {
                        viewport: [0, 0, viewport[0] as i32, viewport[1] as i32],
                        near_plane: 0.5,
                        far_plane: 700.0,
                        field_of_view_radians: COMMAND_FOV,
                    },
                )
            });
        if frame.is_some() {
            self.command_view = Some(view);
        } else {
            self.close_strategy();
        }
        frame
    }

    pub(super) fn handle_strategy_key(&mut self, event: &KeyEvent) -> bool {
        if self.factory_menu.is_some() {
            return false;
        }
        let pressed = event.state == ElementState::Pressed && !event.repeat && !self.mission_paused;
        if self.command_view.is_none() {
            return pressed
                && matches!(
                    event.physical_key,
                    PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter)
                )
                && self.open_strategy();
        }
        if let Some(code) = player_movement_key(event.physical_key, &event.logical_key) {
            match event.state {
                ElementState::Pressed => {
                    self.pressed_keys.insert(code);
                }
                ElementState::Released => {
                    self.pressed_keys.remove(&code);
                }
            }
        }
        if event.state == ElementState::Pressed && !self.mission_paused {
            match event.physical_key {
                PhysicalKey::Code(KeyCode::Escape) if !event.repeat => {
                    if !self
                        .overlay
                        .satellite_map
                        .as_mut()
                        .is_some_and(|map| map.hide())
                    {
                        if let Some(view) =
                            self.command_view.as_mut().filter(|view| view.warbots_open)
                        {
                            view.warbots_open = false;
                        } else if self.close_strategic_buildings()
                            || self.close_strategic_factory_panel()
                            || self.back_to_previous_command_post()
                        {
                            return true;
                        } else {
                            self.close_strategy();
                        }
                    }
                }
                PhysicalKey::Code(code) => {
                    if let Some(map) = &mut self.overlay.satellite_map {
                        map.handle_key(code, event.repeat);
                    }
                }
                _ => {}
            }
        }
        true
    }

    pub(super) fn handle_strategy_pointer(&mut self, event: &WindowEvent) -> bool {
        let Some(view) = &mut self.command_view else {
            return false;
        };
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                view.pointer = self.window.as_ref().and_then(|window| {
                    let size = window.inner_size();
                    (size.width != 0 && size.height != 0).then_some([
                        position.x as f32 * 640.0 / size.width as f32,
                        position.y as f32 * 480.0 / size.height as f32,
                    ])
                });
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                view.pointer = None;
                return false;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *state == ElementState::Pressed && !self.mission_paused {
                    self.click_strategy(*button);
                }
            }
            _ => return false,
        }
        true
    }

    fn click_strategy(&mut self, button: MouseButton) {
        #[cfg(windows)]
        let designer_available = self.factory_designer_available();
        let Some(view) = self.command_view.as_mut() else {
            return;
        };
        let Some(xy) = view.pointer else {
            return;
        };
        if button == MouseButton::Left
            && view.order_input.is_none()
            && view.toolbar.start_closing(xy, self.simulation_time_ms)
        {
            self.play_toolbar_latch();
            return;
        }
        let view = self
            .command_view
            .as_ref()
            .expect("active command view above");
        if button == MouseButton::Left
            && self
                .overlay
                .satellite_map
                .as_mut()
                .is_some_and(|map| map.close_command_at(xy))
        {
            return;
        }
        let rows = self
            .mission_engine
            .as_ref()
            .zip(self.cockpit)
            .filter(|_| view.warbots_open || view.order_input.is_some())
            .map_or_else(Vec::new, |(engine, cockpit)| warbot_rows(engine, cockpit));
        let selected = rows
            .iter()
            .copied()
            .find(|row| Some(row.handle) == view.selected_warbot && row.selectable);
        let visible_rows = if view.warbots_open && view.toolbar_layout().sections_visible() {
            rows.len()
        } else {
            0
        };
        let target = if !self.over_strategy_controls(xy, visible_rows) {
            match (&view.order_input, button) {
                (Some(OrderInput::Route(_)), MouseButton::Left | MouseButton::Right) => self
                    .pick_route_point(xy, view.selected_warbot)
                    .map(PatrolTarget::Point),
                (Some(OrderInput::Patrol), MouseButton::Left) => {
                    self.pick_patrol_target(xy, view.selected_warbot)
                }
                _ => None,
            }
        } else {
            None
        };
        let view = self
            .command_view
            .as_mut()
            .expect("active command view above");
        let map = self.overlay.satellite_map.as_mut();
        let Some((engine, cockpit)) = self.mission_engine.as_mut().zip(self.cockpit) else {
            return;
        };
        if button == MouseButton::Right {
            match (&mut view.order_input, target) {
                (Some(OrderInput::Route(draft)), Some(PatrolTarget::Point(point))) => {
                    if let Some(row) = selected {
                        // iron3d+0x900d0 appends the last valid point before dispatch.
                        draft.push(point);
                        let issued =
                            strategic_orders::follow_route(engine, cockpit, row.handle, draft);
                        view.order_input = None;
                        if issued {
                            self.play_order_acknowledgement(row);
                        }
                    }
                }
                (Some(OrderInput::Patrol), _) => {
                    view.order_input = None;
                    view.selected_warbot = None;
                    view.warbots_open = false;
                }
                _ => {}
            }
            return;
        }
        if button != MouseButton::Left {
            return;
        }
        match command_button_at(xy).filter(|_| view.toolbar_layout().sections_visible()) {
            Some(ToolbarAction::Hero) => {
                self.close_strategy();
                self.player_disembark_pressed = self.boarded_hero_index.is_some();
            }
            Some(ToolbarAction::Map) => {
                if let Some(map) = map {
                    map.toggle();
                }
            }
            Some(ToolbarAction::Warbots) => {
                if let Some(row) = view.toggle_warbots(engine, cockpit) {
                    self.play_warbot_selection(row);
                }
            }
            Some(ToolbarAction::Factories) => {
                #[cfg(windows)]
                if view.factory.take().is_none() && self.overlay.strategic_factory.is_some() {
                    let mut factory = FactorySelection::default();
                    if factory
                        .frame(
                            fparkan_runtime::factory_panel_plants(
                                engine,
                                cockpit,
                                self.simulation_time_ms,
                            ),
                            self.simulation_time_ms,
                            designer_available,
                        )
                        .is_some()
                    {
                        view.factory = Some(factory);
                        view.warbots_open = false;
                        view.building_section = None;
                        view.selected_building = None;
                        view.selected_warbot = None;
                        view.order_input = None;
                    }
                }
            }
            Some(action @ (ToolbarAction::Bunkers | ToolbarAction::OtherBuildings)) => {
                #[cfg(windows)]
                {
                    let section = if action == ToolbarAction::Bunkers {
                        BuildingSection::Bunkers
                    } else {
                        BuildingSection::Other
                    };
                    if view.building_section == Some(section) {
                        view.building_section = None;
                    } else if self.overlay.strategic_buildings.is_some() {
                        let rows = building_rows(engine, cockpit, section);
                        if !rows.is_empty() {
                            view.building_section = Some(section);
                            view.factory = None;
                            view.warbots_open = false;
                            view.selected_warbot = None;
                            view.order_input = None;
                            if let Some(row) = view.refresh_building_selection(&rows) {
                                self.play_building_selection(row);
                            }
                        }
                    }
                }
            }
            None => {
                #[cfg(windows)]
                if !view.warbots_open && view.factory.is_none() && view.order_input.is_none() {
                    let map_hit = map
                        .as_deref()
                        .and_then(|map| map.command_destination(xy))
                        .and_then(|point| satellite_contacts::pick_contact(engine, cockpit, point));
                    if let Some(section) = view.building_section {
                        let rows = building_rows(engine, cockpit, section);
                        let hit = view
                            .toolbar_layout()
                            .sections_visible()
                            .then(|| {
                                strategic_buildings::hit_test(
                                    xy,
                                    rows.len(),
                                    section == BuildingSection::Bunkers,
                                )
                            })
                            .flatten();
                        let row = match hit {
                            Some(BuildingHit::Close) => {
                                view.building_section = None;
                                return;
                            }
                            Some(BuildingHit::Command(index)) => {
                                let row = rows[index];
                                view.focus_bunker(engine, cockpit, row.handle);
                                Some(row)
                            }
                            Some(BuildingHit::Manual(index)) => {
                                let row = rows[index];
                                let vehicle = match fparkan_runtime::bunker_control::enter(
                                    engine, cockpit, row.handle,
                                ) {
                                    Ok(vehicle) => vehicle,
                                    Err(error) => {
                                        eprintln!("bunker control rejected: {error}");
                                        return;
                                    }
                                };
                                let selected = view.select_building(row);
                                if let Some(vehicle) = vehicle {
                                    self.enter_remote_cockpit(
                                        cockpit,
                                        vehicle,
                                        RemoteWarbotControl::Manual,
                                    );
                                }
                                if let Some(row) = selected {
                                    self.play_building_selection(row);
                                }
                                return;
                            }
                            Some(BuildingHit::Row(index)) => rows.get(index).copied(),
                            None => rows.into_iter().find(|row| Some(row.handle) == map_hit),
                        };
                        if let Some(row) = row.and_then(|row| view.select_building(row)) {
                            self.play_building_selection(row);
                        }
                        return;
                    }
                    if let Some(target) = map_hit {
                        let row = [BuildingSection::Other, BuildingSection::Bunkers]
                            .into_iter()
                            .flat_map(|section| building_rows(engine, cockpit, section))
                            .find(|row| row.handle == target);
                        if let Some(row) = row.and_then(|row| view.select_building(row)) {
                            self.play_building_selection(row);
                        }
                        return;
                    }
                }
                #[cfg(windows)]
                if let Some(factory) = view
                    .factory
                    .as_mut()
                    .filter(|_| view.toolbar.layout().sections_visible())
                {
                    let now = self.simulation_time_ms;
                    if let Some(frame) = factory.frame(
                        fparkan_runtime::factory_panel_plants(engine, cockpit, now),
                        now,
                        designer_available,
                    ) {
                        let plant = &frame.plants[frame.active_plant];
                        match frame.controls().hit_test(xy) {
                            Some(FactoryAction::Close) => view.factory = None,
                            Some(FactoryAction::Plant(index)) => {
                                factory.plant = Some(frame.plants[index].handle);
                                factory.scheme = frame.plants[index].projects.first().copied();
                                factory.viewing_active = false;
                                factory.model_started_ms = now;
                            }
                            Some(FactoryAction::Project(index)) => {
                                factory.select_project(plant.projects[index], now);
                            }
                            Some(FactoryAction::ActiveProject) => {
                                factory.viewing_active = true;
                                factory.model_started_ms = now;
                            }
                            Some(action @ (FactoryAction::Build | FactoryAction::Batch)) => {
                                if let Some(scheme) = frame.scheme() {
                                    let order = match action {
                                        FactoryAction::Batch => {
                                            fparkan_runtime::start_clan_factory_batch
                                        }
                                        _ => fparkan_runtime::order_clan_factory_scheme,
                                    };
                                    if let Err(error) =
                                        order(engine, cockpit, plant.handle, scheme, now)
                                    {
                                        eprintln!(
                                            "strategic_factory_order_rejected reason={error}"
                                        );
                                    }
                                }
                            }
                            Some(FactoryAction::Cancel) => {
                                if let Err(error) =
                                    factory.cancel_order(engine, cockpit, plant, now)
                                {
                                    eprintln!("strategic_factory_cancel_rejected reason={error}");
                                }
                            }
                            Some(FactoryAction::Designer) => {
                                view.pointer = None;
                                self.open_strategic_designer(plant.handle, xy);
                            }
                            None => {}
                        }
                    }
                    return;
                }
                if view.warbots_open && view.toolbar_layout().sections_visible() {
                    match hit_test(xy, rows.len()) {
                        Some(ListHit::Close) => {
                            view.warbots_open = false;
                            return;
                        }
                        Some(ListHit::Cockpit(button)) => {
                            if let Some(row) = selected {
                                let mode = match button {
                                    CockpitControl::Manual => RemoteWarbotControl::Manual,
                                    CockpitControl::AutoGunner => RemoteWarbotControl::AutoGunner,
                                    CockpitControl::Autopilot => RemoteWarbotControl::Autopilot,
                                };
                                self.take_warbot_control(row.handle, mode);
                            }
                            return;
                        }
                        Some(ListHit::SelfDestruct) => {
                            if let Some(row) = selected {
                                let now_ms = if self.control_clock_target_ms.is_some() {
                                    self.simulation_time_ms
                                } else {
                                    self.simulation_elapsed
                                        .saturating_add(self.simulation_last_tick.elapsed())
                                        .as_millis() as u32
                                };
                                fparkan_runtime::arm_warbot_self_destruct(
                                    engine, cockpit, row.handle, now_ms,
                                );
                            }
                            return;
                        }
                        Some(ListHit::Row(index)) => {
                            let row = rows[index];
                            if view.select_warbot(row) {
                                self.play_warbot_selection(row);
                            }
                            return;
                        }
                        None => {}
                    }
                    if let Some((row, order)) = selected.zip(order_at(xy, rows.len())) {
                        let issued = match order {
                            RosterOrder::Stand => {
                                strategic_orders::stand(engine, cockpit, row.handle)
                            }
                            RosterOrder::FollowRoute => {
                                if let Some(map) = map {
                                    map.show();
                                }
                                view.order_input = Some(OrderInput::Route(Vec::new()));
                                return;
                            }
                            RosterOrder::SearchAndDestroy => {
                                strategic_orders::search_and_destroy(engine, cockpit, row.handle)
                            }
                            RosterOrder::Patrol => {
                                view.order_input = Some(OrderInput::Patrol);
                                return;
                            }
                            RosterOrder::Recharge => {
                                strategic_orders::recharge(engine, cockpit, row.handle)
                            }
                        };
                        view.order_input = None;
                        if issued {
                            self.play_order_acknowledgement(row);
                        }
                        return;
                    }
                }
                match (view.order_input.as_mut(), target) {
                    (Some(OrderInput::Route(draft)), Some(PatrolTarget::Point(point))) => {
                        draft.push(point)
                    }
                    (Some(OrderInput::Patrol), Some(target)) => {
                        if let Some(row) = selected.filter(|row| {
                            strategic_orders::patrol_at(engine, cockpit, row.handle, target)
                        }) {
                            view.order_input = None;
                            self.play_order_acknowledgement(row);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn take_warbot_control(&mut self, target: ObjectHandle, mode: RemoteWarbotControl) {
        let Some((engine, hero)) = self.mission_engine.as_mut().zip(self.cockpit) else {
            return;
        };
        let Ok(Some(vehicle)) =
            fparkan_runtime::control_warbot_remotely(engine, hero, target, mode)
                .inspect_err(|error| eprintln!("remote control rejected: {error}"))
        else {
            return;
        };
        self.enter_remote_cockpit(hero, vehicle, mode);
    }

    fn enter_remote_cockpit(
        &mut self,
        hero: super::StartingCockpit,
        vehicle: super::StartingCockpit,
        mode: RemoteWarbotControl,
    ) {
        self.remote_command_view = self.command_view.take();
        if let Some(view) = &mut self.remote_command_view {
            view.order_input = None;
            view.pointer = None;
            if mode != RemoteWarbotControl::Manual {
                view.warbots_open = false;
            }
        }
        self.cockpit = Some(vehicle);
        self.boarded_hero_index = Some(hero.object_index);
        self.selected_contact = None;
        self.player_mouse = [0.0; 2];
        self.player_move_pressed = Default::default();
        if let Some(layout) = self
            .player_weapon_layouts
            .get(&vehicle.object_index)
            .filter(|_| mode == RemoteWarbotControl::Manual)
        {
            self.player_weapon_banks
                .entry(vehicle.handle)
                .or_insert_with(|| layout.weapons.clone());
        }
        self.close_strategy();
    }

    pub(super) fn resume_remote_command_view(&mut self) {
        let Some(view) = self.remote_command_view.take() else {
            return;
        };
        if self
            .mission_engine
            .as_ref()
            .zip(self.cockpit)
            .is_some_and(|(engine, hero)| command_post(engine, hero).is_some())
        {
            self.command_view = Some(view);
            self.camera_mode = "strategic";
            self.pressed_keys.clear();
            self.set_mouse_look(false);
        }
    }

    fn play_order_acknowledgement(&mut self, row: WarbotRow) {
        let Some(audio) = self.audio.as_mut() else {
            return;
        };
        match audio.queue_unit_acknowledgement(row.size) {
            Ok(resource) => eprintln!("strategic_order_voice unit={} resource={resource}", row.handle.slot),
            Err(error) => eprintln!(
                "sim_coverage mission_voice_unavailable=1 notice=order_acknowledgement reason={error}"
            ),
        }
    }

    fn play_warbot_selection(&mut self, row: WarbotRow) {
        let Some(audio) = self.audio.as_mut() else {
            return;
        };
        match audio.queue_game_voice(row.selection_voice) {
            Ok(resource) => eprintln!(
                "strategic_warbot_voice unit={} symbol={} resource={resource}",
                row.handle.slot, row.selection_voice
            ),
            Err(error) => eprintln!(
                "sim_coverage mission_voice_unavailable=1 notice={} reason={error}",
                row.selection_voice
            ),
        }
    }

    #[cfg(windows)]
    fn play_building_selection(&mut self, row: BuildingRow) {
        if let Some(audio) = self.audio.as_mut() {
            let voice = match row.size {
                1 | 2 => "VOICE_SELECTED_S",
                4 | 5 => "VOICE_SELECTED_B",
                _ => "VOICE_SELECTED",
            };
            if let Err(error) = audio.queue_game_voice(voice) {
                eprintln!("sim_coverage mission_voice_unavailable=1 notice={voice} reason={error}");
            }
        }
    }

    pub(super) fn advance_strategy_toolbar(&mut self, now_ms: u32) {
        let Some(view) = self
            .command_view
            .as_mut()
            .filter(|view| view.order_input.is_none())
        else {
            return;
        };
        if self.mission_paused || self.factory_menu.is_some() {
            return;
        }
        let opening = self.window_focused
            && view
                .pointer
                .is_some_and(|xy| view.toolbar.start_opening(xy, now_ms));
        view.toolbar.advance(now_ms);
        if opening {
            self.play_toolbar_latch();
        }
    }

    fn close_strategic_factory_panel(&mut self) -> bool {
        #[cfg(windows)]
        {
            self.command_view
                .as_mut()
                .and_then(|view| view.factory.take())
                .is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn close_strategic_buildings(&mut self) -> bool {
        #[cfg(windows)]
        return self
            .command_view
            .as_mut()
            .is_some_and(|view| view.building_section.take().is_some());
        #[cfg(not(windows))]
        false
    }

    fn back_to_previous_command_post(&mut self) -> bool {
        let Some((view, engine)) = self.command_view.as_mut().zip(self.mission_engine.as_ref())
        else {
            return false;
        };
        while let Some(post) = view.command_posts.pop() {
            if let Some(camera) = CommandCamera::new(engine, post) {
                view.camera = camera;
                return true;
            }
        }
        false
    }

    #[cfg(windows)]
    pub(super) fn strategic_buildings_frame(
        &mut self,
    ) -> Option<super::strategic_buildings_hud::BuildingsFrame> {
        let view = self.command_view.as_mut()?;
        let section = view.building_section?;
        let (engine, cockpit) = self.mission_engine.as_ref().zip(self.cockpit)?;
        let rows = building_rows(engine, cockpit, section);
        let changed = view.refresh_building_selection(&rows);
        let frame = view.toolbar_layout().sections_visible().then_some(
            super::strategic_buildings_hud::BuildingsFrame {
                section,
                rows,
                selected: view.selected_building,
            },
        );
        if let Some(row) = changed {
            self.play_building_selection(row);
        }
        frame
    }

    #[cfg(windows)]
    pub(super) fn strategic_factory_frame(
        &mut self,
        now_ms: u32,
    ) -> Option<super::strategic_factory_hud::FactoryFrame> {
        if self.factory_menu.is_some() {
            return None;
        }
        let designer_available = self.factory_designer_available();
        let view = self.command_view.as_mut()?;
        let visible = view.toolbar.layout().sections_visible();
        let selection = view.factory.as_mut()?;
        let engine = self.mission_engine.as_ref()?;
        let plants = fparkan_runtime::factory_panel_plants(engine, self.cockpit?, now_ms);
        let frame = selection.frame(plants, now_ms, designer_available);
        if frame.is_none() {
            view.factory = None;
        }
        frame.filter(|_| visible)
    }

    #[cfg(windows)]
    fn factory_designer_available(&self) -> bool {
        self.overlay
            .factory_projects
            .as_ref()
            .is_some_and(super::factory_menu::FactoryProjectPanel::designer_available)
    }

    #[cfg(windows)]
    pub(super) fn select_transferred_factory_project(
        &mut self,
        plant: ObjectHandle,
        scheme: usize,
    ) {
        if let Some(factory) = self
            .command_view
            .as_mut()
            .and_then(|view| view.factory.as_mut())
        {
            factory.plant = Some(plant);
            factory.scheme = Some(scheme);
            factory.viewing_active = false;
            factory.model_started_ms = self.simulation_time_ms;
        }
    }

    fn play_toolbar_latch(&mut self) {
        if let Some(audio) = &mut self.audio {
            if let Err(error) = audio.play_interface_sound("BAR_OPEN") {
                eprintln!("toolbar_latch_audio_unavailable reason={error}");
            }
        }
    }

    fn pick_route_point(&self, xy: [f32; 2], actor: Option<ObjectHandle>) -> Option<[f32; 2]> {
        let engine = self.mission_engine.as_ref()?;
        let actor = actor?;
        let point = if let Some(map) = self
            .overlay
            .satellite_map
            .as_ref()
            .filter(|map| map.covers_command_point(xy))
        {
            map.command_destination(xy)
        } else {
            let [x, y, _] = self.strategy_ground_hit(self.strategy_ray(xy)?)?.position;
            Some([x, y])
        }?;
        strategic_orders::accepts_waypoint(engine, actor, point).then_some(point)
    }

    fn pick_patrol_target(
        &self,
        xy: [f32; 2],
        actor: Option<ObjectHandle>,
    ) -> Option<PatrolTarget> {
        let engine = self.mission_engine.as_ref()?;
        let cockpit = self.cockpit?;
        let actor = actor?;
        let point = if let Some(map) = self
            .overlay
            .satellite_map
            .as_ref()
            .filter(|map| map.covers_command_point(xy))
        {
            let point = map.command_destination(xy)?;
            if let Some(handle) = satellite_contacts::pick_contact(engine, cockpit, point) {
                return Some(PatrolTarget::Object(handle));
            }
            point
        } else {
            let ray = self.strategy_ray(xy)?;
            let ground = self.strategy_ground_hit(ray);
            let origin = self.view_camera.position;
            let end = ground.map_or_else(
                || add3(origin, scale3(ray, self.view_camera.far_plane)),
                |hit| hit.position,
            );
            if let Some(hit) = projectile_unit_hit(engine, cockpit.handle, [origin, end]) {
                return strategic_orders::accepts_patrol_object(engine, hit.handle)
                    .then_some(PatrolTarget::Object(hit.handle));
            }
            let [x, y, _] = ground?.position;
            [x, y]
        };
        strategic_orders::accepts_waypoint(engine, actor, point)
            .then_some(PatrolTarget::Point(point))
    }

    fn strategy_ray(&self, [x, y]: [f32; 2]) -> Option<[f32; 3]> {
        let size = self.window.as_ref()?.inner_size();
        let viewport = [size.width as f32, size.height as f32];
        let pixels = [x * viewport[0] / 640.0, y * viewport[1] / 480.0];
        screen_ray_from_pixels(&self.view_camera, pixels, viewport)
    }

    fn strategy_ground_hit(&self, ray: [f32; 3]) -> Option<SurfaceHit> {
        let hit = self
            .terrain
            .raycast(self.view_camera.position, ray, FullSurfaceMask(0))
            .ok()??;
        (hit.distance <= self.view_camera.far_plane).then_some(hit)
    }

    fn over_strategy_controls(&self, xy: [f32; 2], rows: usize) -> bool {
        self.command_view
            .as_ref()
            .is_some_and(|view| view.toolbar_layout().covers_pointer(xy))
            || covers_pointer(xy, rows)
            || self
                .overlay
                .satellite_map
                .as_ref()
                .is_some_and(|map| map.chrome_at(xy))
    }

    #[cfg(windows)]
    pub(super) fn strategic_warbot_rows(&mut self) -> Vec<WarbotRow> {
        let Some(view) = self.command_view.as_mut().filter(|view| view.warbots_open) else {
            return Vec::new();
        };
        let rows = self
            .mission_engine
            .as_ref()
            .zip(self.cockpit)
            .map_or_else(Vec::new, |(engine, cockpit)| warbot_rows(engine, cockpit));
        if let Some(row) = view.refresh_warbots(&rows) {
            self.play_warbot_selection(row);
        }
        if self
            .command_view
            .as_ref()
            .is_some_and(|view| view.toolbar_layout().sections_visible())
        {
            rows
        } else {
            Vec::new()
        }
    }
}

#[cfg(all(test, windows))]
#[path = "scenario_actions.rs"]
mod scenario_actions;

#[cfg(all(test, windows))]
#[path = "strategic_view_selection_tests.rs"]
mod selection_tests;
