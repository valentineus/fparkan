use super::{
    player_movement_key, screen_ray_from_pixels, LegacyD3d7Projection, PreviewCameraFrame,
    StaticVulkanApp,
};
use fparkan_assets::strategic_roster::{covers_pointer, hit_test, order_at, ListHit, RosterOrder};
use fparkan_assets::strategy_cursor::StrategyCursor;
use fparkan_assets::strategy_toolbar::{command_button_at, ToolbarAction};
use fparkan_runtime::strategic_orders;
use fparkan_runtime::strategic_roster::{warbot_rows, WarbotRow};
use fparkan_runtime::strategic_view::{
    command_post, CommandCamera, CommandCameraInput, COMMAND_FOV,
};
use fparkan_terrain::{FullSurfaceMask, SurfaceQuery, TerrainWorld};
use fparkan_world::ObjectHandle;
use winit::{
    event::{ElementState, KeyEvent, MouseButton, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

pub(super) struct ActiveCommandView {
    camera: CommandCamera,
    pointer: Option<[f32; 2]>,
    warbots_open: bool,
    pub(super) selected_warbot: Option<ObjectHandle>,
    route_draft: Option<Vec<[f32; 2]>>,
}

impl ActiveCommandView {
    pub(super) fn refresh_warbots(&mut self, rows: &[WarbotRow]) {
        if !rows
            .iter()
            .any(|row| Some(row.handle) == self.selected_warbot)
        {
            self.selected_warbot = rows.iter().find(|row| row.selectable).map(|row| row.handle);
            self.route_draft = None;
        }
        self.warbots_open = !rows.is_empty();
    }

    pub(super) fn route_draft(&self) -> Option<&[[f32; 2]]> {
        self.route_draft.as_deref()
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
        let kind = if view.route_draft.is_none() || over_strategy_controls(xy, rows) {
            StrategyCursor::Arrow
        } else if self.pick_route_point(xy, view.selected_warbot).is_some() {
            StrategyCursor::Place
        } else {
            StrategyCursor::WrongPlace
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
        let Some(post) = command_post(engine, cockpit) else {
            return false;
        };
        let Some(camera) = CommandCamera::new(engine, post) else {
            return false;
        };
        self.command_view = Some(ActiveCommandView {
            camera,
            pointer: None,
            warbots_open: false,
            selected_warbot: None,
            route_draft: None,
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
                PreviewCameraFrame::from_legacy_d3d7(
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
        if pressed {
            match event.physical_key {
                PhysicalKey::Code(KeyCode::Escape) => {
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
                        } else {
                            self.close_strategy();
                        }
                    }
                }
                PhysicalKey::Code(KeyCode::KeyM) => {
                    if let Some(map) = &mut self.overlay.satellite_map {
                        map.toggle();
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
        let Some(view) = self.command_view.as_ref() else {
            return;
        };
        let Some(xy) = view.pointer else {
            return;
        };
        let rows = self
            .mission_engine
            .as_ref()
            .zip(self.cockpit)
            .filter(|_| button == MouseButton::Left && view.warbots_open)
            .map_or_else(Vec::new, |(engine, cockpit)| warbot_rows(engine, cockpit));
        let point = (button == MouseButton::Left
            && view.route_draft.is_some()
            && !over_strategy_controls(xy, rows.len()))
        .then(|| self.pick_route_point(xy, view.selected_warbot))
        .flatten();
        let view = self
            .command_view
            .as_mut()
            .expect("active command view above");
        let map = self.overlay.satellite_map.as_mut();
        let Some((engine, cockpit)) = self.mission_engine.as_mut().zip(self.cockpit) else {
            return;
        };
        if button == MouseButton::Right {
            if let Some((actor, draft)) = view.selected_warbot.zip(
                view.route_draft
                    .as_ref()
                    .filter(|points| !points.is_empty()),
            ) {
                strategic_orders::follow_route(engine, cockpit, actor, draft);
                view.route_draft = None;
            }
            return;
        }
        if button != MouseButton::Left {
            return;
        }
        match command_button_at(xy) {
            Some(ToolbarAction::Hero) => {
                self.close_strategy();
                self.player_disembark_pressed = self.boarded_hero_index.is_some();
            }
            Some(ToolbarAction::Map) => {
                if let Some(map) = map {
                    map.toggle();
                }
            }
            Some(ToolbarAction::Warbots) if view.warbots_open => view.warbots_open = false,
            Some(ToolbarAction::Warbots) => view.refresh_warbots(&warbot_rows(engine, cockpit)),
            None => {
                if view.warbots_open {
                    match hit_test(xy, rows.len()) {
                        Some(ListHit::Close) => {
                            view.warbots_open = false;
                            return;
                        }
                        Some(ListHit::Row(index)) => {
                            if Some(rows[index].handle) != view.selected_warbot {
                                view.route_draft = None;
                                view.selected_warbot = Some(rows[index].handle);
                            }
                            return;
                        }
                        None => {}
                    }
                    let actor = view.selected_warbot.filter(|actor| {
                        rows.iter()
                            .any(|row| row.handle == *actor && row.selectable)
                    });
                    match actor.zip(order_at(xy, rows.len())) {
                        Some((actor, RosterOrder::Stand)) => {
                            strategic_orders::stand(engine, cockpit, actor);
                            view.route_draft = None;
                            return;
                        }
                        Some((_, RosterOrder::FollowRoute)) => {
                            if let Some(map) = map {
                                map.show();
                            }
                            view.route_draft = Some(Vec::new());
                            return;
                        }
                        None => {}
                    }
                }
                if let Some((draft, point)) = view.route_draft.as_mut().zip(point) {
                    draft.push(point);
                }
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
            let size = self.window.as_ref()?.inner_size();
            terrain_destination(
                &self.terrain,
                &self.view_camera,
                [size.width as f32, size.height as f32],
                xy,
            )
        }?;
        strategic_orders::accepts_waypoint(engine, actor, point).then_some(point)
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
        view.refresh_warbots(&rows);
        rows
    }
}

fn over_strategy_controls(xy: [f32; 2], rows: usize) -> bool {
    (0.0..fparkan_assets::strategy_toolbar::EXTENT[0] as f32).contains(&xy[0])
        || covers_pointer(xy, rows)
}

fn terrain_destination(
    terrain: &TerrainWorld,
    camera: &PreviewCameraFrame,
    viewport: [f32; 2],
    [x, y]: [f32; 2],
) -> Option<[f32; 2]> {
    let pixels = [x * viewport[0] / 640.0, y * viewport[1] / 480.0];
    let ray = screen_ray_from_pixels(camera, pixels, viewport)?;
    let hit = terrain
        .raycast(camera.position, ray, FullSurfaceMask(0))
        .ok()??;
    let [x, y, _] = hit.position;
    (hit.distance <= camera.far_plane).then_some([x, y])
}
