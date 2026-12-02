use super::{player_movement_key, LegacyD3d7Projection, PreviewCameraFrame, StaticVulkanApp};
use fparkan_assets::strategic_roster::{hit_test, ListHit};
use fparkan_assets::strategy_toolbar::{command_button_at, ToolbarAction};
use fparkan_runtime::strategic_roster::{warbot_rows, WarbotRow};
use fparkan_runtime::strategic_view::{
    command_post, CommandCamera, CommandCameraInput, COMMAND_FOV,
};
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
}

impl ActiveCommandView {
    pub(super) fn refresh_warbots(&mut self, rows: &[WarbotRow]) {
        if !rows
            .iter()
            .any(|row| Some(row.handle) == self.selected_warbot)
        {
            self.selected_warbot = rows.iter().find(|row| row.selectable).map(|row| row.handle);
        }
        self.warbots_open = !rows.is_empty();
    }
}

impl StaticVulkanApp {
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
                PhysicalKey::Code(KeyCode::Escape) => self.close_strategy(),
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
                if *state == ElementState::Pressed
                    && *button == MouseButton::Left
                    && !self.mission_paused
                {
                    match view.pointer.and_then(command_button_at) {
                        Some(ToolbarAction::Hero) => {
                            self.close_strategy();
                            self.player_disembark_pressed = self.boarded_hero_index.is_some();
                        }
                        Some(ToolbarAction::Map) => {
                            if let Some(map) = &mut self.overlay.satellite_map {
                                map.toggle();
                            }
                        }
                        Some(ToolbarAction::Warbots) if view.warbots_open => {
                            view.warbots_open = false;
                        }
                        Some(ToolbarAction::Warbots) => {
                            let rows = self
                                .mission_engine
                                .as_ref()
                                .zip(self.cockpit)
                                .map_or_else(Vec::new, |(engine, cockpit)| {
                                    warbot_rows(engine, cockpit)
                                });
                            view.refresh_warbots(&rows);
                        }
                        None if view.warbots_open => {
                            let rows = self
                                .mission_engine
                                .as_ref()
                                .zip(self.cockpit)
                                .map_or_else(Vec::new, |(engine, cockpit)| {
                                    warbot_rows(engine, cockpit)
                                });
                            match view.pointer.and_then(|xy| hit_test(xy, rows.len())) {
                                Some(ListHit::Close) => view.warbots_open = false,
                                Some(ListHit::Row(index)) => {
                                    view.selected_warbot = Some(rows[index].handle)
                                }
                                None => {}
                            }
                        }
                        None => {}
                    }
                }
            }
            _ => return false,
        }
        true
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
