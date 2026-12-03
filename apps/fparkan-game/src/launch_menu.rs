//! Mission selection before loading a world into the game window.

use fparkan_assets::{
    game_font::{load_menu_font, BitmapFont},
    mission_catalog::MissionCatalog,
};
use fparkan_vfs::Vfs;
use std::path::{Path, PathBuf};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};

mod graphics;
mod profile;
mod sound;
use graphics::{GraphicsControl, GraphicsSettings};
use sound::{SoundSettings, Volume};

const EXTENT: [u32; 2] = [960, 540];
const LEFT: usize = 56;
const TOP: usize = 132;
const WIDTH: usize = 848;
const ROW_HEIGHT: usize = 42;
const VISIBLE_ROWS: usize = 8;
const GAP: usize = 6;
const BACKGROUND: u32 = 0x141c24;
const VOLUME_LEFT: usize = 480;
const VOLUME_WIDTH: usize = 300;
const GRAPHICS_VALUE_LEFT: usize = 480;
const RESOLUTION_STEP_WIDTH: usize = 180;

pub(super) struct LaunchMenu {
    catalog: MissionCatalog,
    font: BitmapFont,
    root: PathBuf,
    screen: Screen,
    selected: usize,
    pointer: Option<PhysicalPosition<f64>>,
    sound: Option<SoundSettings>,
    graphics: Option<GraphicsSettings>,
}

#[derive(Clone, Copy)]
enum Screen {
    Main,
    Start,
    Campaigns,
    Campaign(usize),
    Single,
    Settings,
    Sound,
    Graphics,
}

struct Row<'a> {
    label: &'a str,
    action: Action<'a>,
}

#[derive(Clone, Copy)]
enum Action<'a> {
    Open(Screen),
    Launch(&'a str),
    Volume(Volume),
    ToggleMusic,
    ApplySound,
    Graphics(GraphicsControl),
    ApplyGraphics,
    Exit,
}

pub(super) enum MenuEvent {
    None,
    Redraw,
    Launch(String),
    Exit,
}

impl LaunchMenu {
    pub(super) fn open(vfs: &dyn Vfs, root: &Path) -> Result<Self, String> {
        if !cfg!(windows) {
            return Err("the mission menu requires a Win32 window; specify --mission".into());
        }
        let catalog = MissionCatalog::load(vfs)?;
        if catalog.campaigns.is_empty() && catalog.single.is_empty() && catalog.demo.is_none() {
            return Err("no missions with a descr caption found in the game directory".into());
        }
        Ok(Self {
            catalog,
            font: load_menu_font(vfs)?,
            root: root.to_path_buf(),
            screen: Screen::Main,
            selected: 0,
            pointer: None,
            sound: None,
            graphics: None,
        })
    }

    fn rows(&self) -> Vec<Row<'_>> {
        let mut rows = Vec::new();
        match self.screen {
            Screen::Main => {
                if let Some(demo) = &self.catalog.demo {
                    rows.push(Row {
                        label: "Демо",
                        action: Action::Launch(&demo.key),
                    });
                }
                if !self.catalog.campaigns.is_empty() || !self.catalog.single.is_empty() {
                    rows.push(Row {
                        label: "Начать игру",
                        action: Action::Open(Screen::Start),
                    });
                }
                rows.push(Row {
                    label: "Настройки",
                    action: Action::Open(Screen::Settings),
                });
                rows.push(Row {
                    label: "Выход",
                    action: Action::Exit,
                });
            }
            Screen::Start => {
                if !self.catalog.campaigns.is_empty() {
                    rows.push(Row {
                        label: "Кампании",
                        action: Action::Open(Screen::Campaigns),
                    });
                }
                if !self.catalog.single.is_empty() {
                    rows.push(Row {
                        label: "Одиночные миссии",
                        action: Action::Open(Screen::Single),
                    });
                }
            }
            Screen::Campaigns => {
                rows.extend(
                    self.catalog
                        .campaigns
                        .iter()
                        .enumerate()
                        .map(|(index, campaign)| Row {
                            label: &campaign.title,
                            action: Action::Open(Screen::Campaign(index)),
                        }),
                );
            }
            Screen::Campaign(index) => {
                rows.extend(
                    self.catalog.campaigns[index]
                        .missions
                        .iter()
                        .map(|mission| Row {
                            label: &mission.title,
                            action: Action::Launch(&mission.key),
                        }),
                );
            }
            Screen::Single => {
                rows.extend(self.catalog.single.iter().map(|mission| Row {
                    label: &mission.title,
                    action: Action::Launch(&mission.key),
                }));
            }
            Screen::Settings => rows.extend([
                Row {
                    label: "Графика",
                    action: Action::Open(Screen::Graphics),
                },
                Row {
                    label: "Звук",
                    action: Action::Open(Screen::Sound),
                },
            ]),
            Screen::Sound => {
                if self.sound.is_some() {
                    rows.extend([
                        Row {
                            label: "Громкость эффектов",
                            action: Action::Volume(Volume::Effects),
                        },
                        Row {
                            label: "Громкость музыки",
                            action: Action::Volume(Volume::Music),
                        },
                        Row {
                            label: "Музыка",
                            action: Action::ToggleMusic,
                        },
                        Row {
                            label: "Применить",
                            action: Action::ApplySound,
                        },
                    ]);
                }
            }
            Screen::Graphics => {
                if self.graphics.is_some() {
                    rows.extend([
                        Row {
                            label: "Разрешение",
                            action: Action::Graphics(GraphicsControl::Resolution),
                        },
                        Row {
                            label: "Режим экрана",
                            action: Action::Graphics(GraphicsControl::WindowMode),
                        },
                        Row {
                            label: "Отражения на воде",
                            action: Action::Graphics(GraphicsControl::Reflections),
                        },
                        Row {
                            label: "Применить",
                            action: Action::ApplyGraphics,
                        },
                    ]);
                }
            }
        }
        if let Some(parent) = self.parent() {
            rows.push(Row {
                label: "Назад",
                action: Action::Open(parent),
            });
        }
        rows
    }

    fn parent(&self) -> Option<Screen> {
        match self.screen {
            Screen::Main => None,
            Screen::Start | Screen::Settings => Some(Screen::Main),
            Screen::Campaigns | Screen::Single => Some(Screen::Start),
            Screen::Campaign(_) => Some(Screen::Campaigns),
            Screen::Sound | Screen::Graphics => Some(Screen::Settings),
        }
    }

    fn enter(&mut self, screen: Screen, window: &Window) -> MenuEvent {
        self.sound = if matches!(screen, Screen::Sound) {
            SoundSettings::open(&self.root)
                .map_err(|error| eprintln!("read Iron_3D.ini: {error}"))
                .ok()
        } else {
            None
        };
        self.graphics = if matches!(screen, Screen::Graphics) {
            GraphicsSettings::open(&self.root, window)
                .map_err(|error| eprintln!("read Iron_3D.ini: {error}"))
                .ok()
        } else {
            None
        };
        self.screen = screen;
        self.selected = 0;
        MenuEvent::Redraw
    }

    fn activate(&mut self, index: usize, window: &Window) -> MenuEvent {
        match self.rows().get(index).map(|row| row.action) {
            Some(Action::Open(screen)) => self.enter(screen, window),
            Some(Action::Launch(key)) => MenuEvent::Launch(key.to_string()),
            Some(Action::ToggleMusic) => {
                if let Some(sound) = &mut self.sound {
                    sound.toggle_music();
                }
                MenuEvent::Redraw
            }
            Some(Action::ApplySound) => {
                if let Some(sound) = &mut self.sound {
                    if let Err(error) = sound.apply(&self.root) {
                        eprintln!("save Iron_3D.ini: {error}");
                        sound.status = "Не удалось сохранить настройки";
                    }
                }
                MenuEvent::Redraw
            }
            Some(Action::Graphics(control)) => self.change_graphics(control, true),
            Some(Action::ApplyGraphics) => {
                if let Some(graphics) = &mut self.graphics {
                    if let Err(error) = graphics.apply(&self.root, window) {
                        eprintln!("apply graphics settings: {error}");
                        graphics.status = "Не удалось применить настройки";
                    }
                }
                MenuEvent::Redraw
            }
            Some(Action::Exit) => MenuEvent::Exit,
            Some(Action::Volume(_)) | None => MenuEvent::None,
        }
    }

    fn change_graphics(&mut self, control: GraphicsControl, forward: bool) -> MenuEvent {
        if let Some(graphics) = &mut self.graphics {
            graphics.change(control, forward);
        }
        MenuEvent::Redraw
    }

    pub(super) fn input(&mut self, event: &WindowEvent, window: &Window) -> MenuEvent {
        let size = window.inner_size();
        match event {
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown) => {
                        let count = self.rows().len();
                        let step = if event.logical_key == Key::Named(NamedKey::ArrowUp) {
                            count - 1
                        } else {
                            1
                        };
                        self.selected = (self.selected + step) % count;
                        MenuEvent::Redraw
                    }
                    Key::Named(NamedKey::Enter) if !event.repeat => {
                        self.activate(self.selected, window)
                    }
                    Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) => {
                        let forward = event.logical_key == Key::Named(NamedKey::ArrowRight);
                        match self.rows().get(self.selected).map(|row| row.action) {
                            Some(Action::Volume(volume)) => {
                                if let Some(sound) = &mut self.sound {
                                    let step = if forward { 1 } else { -1 };
                                    sound.set_volume(
                                        volume,
                                        sound.volume(volume).saturating_add_signed(step),
                                    );
                                }
                                MenuEvent::Redraw
                            }
                            Some(Action::Graphics(control)) => {
                                self.change_graphics(control, forward)
                            }
                            _ => MenuEvent::None,
                        }
                    }
                    Key::Named(NamedKey::Escape) if !event.repeat => match self.parent() {
                        Some(parent) => self.enter(parent, window),
                        None => MenuEvent::Exit,
                    },
                    _ => MenuEvent::None,
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = Some(*position);
                let x = self.pointer_x(size);
                if let Some((sound, x)) = self.sound.as_mut().zip(x) {
                    if let Some(volume) = sound.drag {
                        sound.set_volume(volume, slider_percent(x));
                        return MenuEvent::Redraw;
                    }
                }
                match self.hit(size) {
                    Some(index) if index != self.selected => {
                        self.selected = index;
                        MenuEvent::Redraw
                    }
                    _ => MenuEvent::None,
                }
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Resized(_) => {
                self.pointer = None;
                if let Some(sound) = &mut self.sound {
                    sound.drag = None;
                }
                MenuEvent::None
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let Some(index) = self.hit(size) else {
                    return MenuEvent::None;
                };
                if let Some(Action::Volume(volume)) = self.rows().get(index).map(|row| row.action) {
                    let x = self.pointer_x(size).filter(|x| *x >= VOLUME_LEFT as f64);
                    if let Some((sound, x)) = self.sound.as_mut().zip(x) {
                        sound.drag = Some(volume);
                        sound.set_volume(volume, slider_percent(x));
                        return MenuEvent::Redraw;
                    }
                    return MenuEvent::None;
                }
                if let Some(Action::Graphics(GraphicsControl::Resolution)) =
                    self.rows().get(index).map(|row| row.action)
                {
                    let center = (GRAPHICS_VALUE_LEFT + RESOLUTION_STEP_WIDTH / 2) as f64;
                    return self.change_graphics(
                        GraphicsControl::Resolution,
                        self.pointer_x(size).is_some_and(|x| x >= center),
                    );
                }
                self.activate(index, window)
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            }
            | WindowEvent::Focused(false) => {
                if let Some(sound) = &mut self.sound {
                    sound.drag = None;
                }
                MenuEvent::None
            }
            _ => MenuEvent::None,
        }
    }

    fn pointer_x(&self, size: PhysicalSize<u32>) -> Option<f64> {
        if size.width == 0 {
            return None;
        }
        Some(self.pointer?.x * f64::from(EXTENT[0]) / f64::from(size.width))
    }

    fn hit(&self, size: PhysicalSize<u32>) -> Option<usize> {
        let cursor = self.pointer?;
        if size.width == 0 || size.height == 0 {
            return None;
        }
        let x = cursor.x * f64::from(EXTENT[0]) / f64::from(size.width);
        let y = cursor.y * f64::from(EXTENT[1]) / f64::from(size.height);
        if x < LEFT as f64 || x >= (LEFT + WIDTH) as f64 || y < TOP as f64 {
            return None;
        }
        let row = (y as usize - TOP) / ROW_HEIGHT;
        let first = self.first_row();
        (row < VISIBLE_ROWS
            && (y as usize - TOP) % ROW_HEIGHT < ROW_HEIGHT - GAP
            && first + row < self.rows().len())
        .then_some(first + row)
    }

    fn first_row(&self) -> usize {
        self.selected.saturating_sub(VISIBLE_ROWS - 1)
    }

    pub(super) fn paint(&self, _window: &Window) -> Result<(), String> {
        #[cfg(windows)]
        {
            let pixels = self.frame()?;
            fparkan_platform_winit::startup_window::paint(_window, EXTENT, &pixels)
                .map_err(|error| format!("draw mission menu: {error}"))?;
        }
        Ok(())
    }

    fn frame(&self) -> Result<Vec<u32>, String> {
        let mut frame = vec![BACKGROUND; EXTENT[0] as usize * EXTENT[1] as usize];
        let title = match self.screen {
            Screen::Main => "FParkan",
            Screen::Start => "Начать игру",
            Screen::Campaigns => "Кампании",
            Screen::Campaign(index) => &self.catalog.campaigns[index].title,
            Screen::Single => "Одиночные миссии",
            Screen::Settings => "Настройки",
            Screen::Sound => "Звук",
            Screen::Graphics => "Графика",
        };
        self.text(&mut frame, title, [LEFT, 57], 2)?;
        let rows = self.rows();
        let first = self.first_row();
        for (visible, row) in rows[first..].iter().take(VISIBLE_ROWS).enumerate() {
            let top = TOP + visible * ROW_HEIGHT;
            let selected = first + visible == self.selected;
            let color = if selected { 0x205960 } else { 0x26333d };
            fill(&mut frame, LEFT, top, WIDTH, ROW_HEIGHT - GAP, color);
            if selected {
                fill(&mut frame, LEFT, top, 4, ROW_HEIGHT - GAP, 0x65dacc);
            }
            self.text(&mut frame, row.label, [LEFT + 20, top + 9], 1)?;
            if let Some(sound) = &self.sound {
                match row.action {
                    Action::Volume(volume) => {
                        let value = usize::from(sound.volume(volume));
                        let thumb = VOLUME_LEFT + value * VOLUME_WIDTH / 100;
                        fill(&mut frame, VOLUME_LEFT, top + 16, VOLUME_WIDTH, 4, 0x141c24);
                        fill(&mut frame, thumb - 3, top + 10, 6, 16, 0x65dacc);
                        self.text(
                            &mut frame,
                            &format!("{value}%"),
                            [VOLUME_LEFT + VOLUME_WIDTH + 24, top + 9],
                            1,
                        )?;
                    }
                    Action::ToggleMusic => {
                        let value = if sound.music_enabled() {
                            "Вкл"
                        } else {
                            "Выкл"
                        };
                        self.text(&mut frame, value, [VOLUME_LEFT, top + 9], 1)?;
                    }
                    _ => {}
                }
            }
            if let (Some(graphics), Action::Graphics(control)) = (&self.graphics, row.action) {
                let mut left = GRAPHICS_VALUE_LEFT;
                if matches!(control, GraphicsControl::Resolution) {
                    self.text(&mut frame, "<", [left, top + 9], 1)?;
                    self.text(&mut frame, ">", [left + RESOLUTION_STEP_WIDTH, top + 9], 1)?;
                    left += 32;
                }
                self.text(&mut frame, &graphics.value(control), [left, top + 9], 1)?;
            }
        }
        let status = match self.screen {
            Screen::Sound => self.sound.as_ref().map(|sound| sound.status),
            Screen::Graphics => self.graphics.as_ref().map(|graphics| graphics.status),
            _ => Some(""),
        }
        .unwrap_or("Не удалось прочитать настройки");
        if !status.is_empty() {
            self.text(&mut frame, status, [LEFT + 20, TOP + ROW_HEIGHT * 5 + 9], 1)?;
        }
        Ok(frame)
    }

    fn text(
        &self,
        frame: &mut [u32],
        label: &str,
        at: [usize; 2],
        scale: usize,
    ) -> Result<(), String> {
        let [width, height] = self.font.line_metrics(label)?;
        let source = self.font.centered_line(label, width, height)?;
        for y in 0..source.height as usize * scale {
            if at[1] + y >= EXTENT[1] as usize {
                break;
            }
            for x in 0..(source.width as usize * scale).min(LEFT + WIDTH - at[0]) {
                let src = (y / scale * source.width as usize + x / scale) * 4;
                let index = (at[1] + y) * EXTENT[0] as usize + at[0] + x;
                let alpha = u32::from(source.rgba8[src + 3]);
                if alpha == 0 {
                    continue;
                }
                let background = frame[index];
                let mut pixel = 0;
                for (channel, shift) in [16, 8, 0].into_iter().enumerate() {
                    let foreground = u32::from(source.rgba8[src + channel]);
                    let back = (background >> shift) & 0xff;
                    pixel |= ((foreground * alpha + back * (255 - alpha)) / 255) << shift;
                }
                frame[index] = pixel;
            }
        }
        Ok(())
    }
}

fn slider_percent(x: f64) -> u8 {
    ((x - VOLUME_LEFT as f64) * 100.0 / VOLUME_WIDTH as f64)
        .round()
        .clamp(0.0, 100.0) as u8
}

#[cfg(test)]
#[test]
fn volume_slider_maps_its_track_to_profile_percent() {
    let start = VOLUME_LEFT as f64;
    let width = VOLUME_WIDTH as f64;
    assert_eq!(slider_percent(start - 15.0), 0);
    assert_eq!(slider_percent(start + width * 0.2), 20);
    assert_eq!(slider_percent(start + width), 100);
    assert_eq!(slider_percent(start + width + 15.0), 100);
}

#[cfg(all(test, windows))]
#[test]
#[ignore = "requires licensed corpus"]
fn licensed_campaign_menu_launches_the_same_missions_as_numbered_cli() {
    use fparkan_assets::mission_catalog::list_mission_keys;
    use fparkan_vfs::DirectoryVfs;

    let root =
        PathBuf::from(std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus"));
    let vfs = DirectoryVfs::new(&root);
    let mut menu = LaunchMenu::open(&vfs, &root).expect("campaign menu");
    menu.screen = Screen::Campaigns;
    let campaigns = menu
        .rows()
        .into_iter()
        .filter_map(|row| match row.action {
            Action::Open(Screen::Campaign(index)) => Some(index),
            Action::Open(Screen::Start) => None,
            _ => panic!("missing campaign action for {}", row.label),
        })
        .collect::<Vec<_>>();
    assert_eq!(campaigns.len(), 6);

    let mut menu_keys = Vec::new();
    for index in campaigns {
        menu.screen = Screen::Campaign(index);
        menu_keys.extend(menu.rows().into_iter().filter_map(|row| match row.action {
            Action::Launch(key) => Some(key.to_string()),
            Action::Open(Screen::Campaigns) => None,
            _ => panic!("missing mission action for {}", row.label),
        }));
    }
    let cli_keys = list_mission_keys(&vfs)
        .expect("numbered missions")
        .into_iter()
        .filter(|key| key.to_ascii_lowercase().starts_with("missions/campaign/"))
        .collect::<Vec<_>>();
    assert_eq!(menu_keys.len(), 20);
    assert_eq!(menu_keys, cli_keys);
}

fn fill(frame: &mut [u32], x: usize, y: usize, width: usize, height: usize, color: u32) {
    for row in y..y + height {
        let start = row * EXTENT[0] as usize + x;
        frame[start..start + width].fill(color);
    }
}
