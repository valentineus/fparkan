use super::{LegacyD3d7Projection, PreviewCameraFrame, StaticVulkanApp};
use fparkan_assets::strategy_toolbar::{command_button_at, ToolbarAction};
use fparkan_runtime::strategic_view::{command_post, command_view, CommandPost};
use winit::{
    event::{ElementState, KeyEvent, MouseButton, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

pub(super) struct ActiveCommandView {
    post: CommandPost,
    pointer_button: Option<ToolbarAction>,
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
        self.command_view = Some(ActiveCommandView {
            post,
            pointer_button: None,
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
        self.camera_mode = if self.boarded_hero_index.is_some() {
            "vehicle-cockpit"
        } else {
            "starting-cockpit"
        };
        self.set_mouse_look(self.window_focused && !self.mission_paused);
    }

    pub(super) fn strategic_frame(&mut self, viewport: [f32; 2]) -> Option<PreviewCameraFrame> {
        let post = self.command_view.as_ref()?.post;
        let frame = self
            .mission_engine
            .as_ref()
            .and_then(|engine| {
                command_view(engine, post, |segment| {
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
                        field_of_view_radians: 1.04,
                    },
                )
            });
        if frame.is_none() {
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
                view.pointer_button = self.window.as_ref().and_then(|window| {
                    let size = window.inner_size();
                    command_button_at([
                        position.x as f32 * 640.0 / size.width as f32,
                        position.y as f32 * 480.0 / size.height as f32,
                    ])
                });
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                view.pointer_button = None;
                return false;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *state == ElementState::Pressed
                    && *button == MouseButton::Left
                    && !self.mission_paused
                {
                    match view.pointer_button {
                        Some(ToolbarAction::Hero) => {
                            self.close_strategy();
                            self.player_disembark_pressed = self.boarded_hero_index.is_some();
                        }
                        Some(ToolbarAction::Map) => {
                            if let Some(map) = &mut self.overlay.satellite_map {
                                map.toggle();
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
}
