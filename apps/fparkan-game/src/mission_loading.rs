//! Lifecycle of the single window used for loading and playing a mission.

use super::{
    audio,
    launch_menu::{LaunchMenu, MenuEvent},
    mission_startup::{self, PreparedMission},
    Args, Engine, LegacyCameraCapture, StaticVulkanApp,
};
use fparkan_assets::game_settings::{DisplaySettings, GameSettings};
use fparkan_platform_winit::{new_game_event_loop, WinitWindowPlan};
use fparkan_render_vulkan::Ngi32DisplaySettings;
use fparkan_vfs::DirectoryVfs;
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    path::Path,
    sync::mpsc,
    thread,
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy},
    monitor::MonitorHandle,
    window::{Fullscreen, Window, WindowId},
};

#[cfg(test)]
mod clock_launch_tests;

#[path = "game_session.rs"]
mod game_session;

use game_session::GameSession;

#[cfg(windows)]
use {
    super::startup_intro::StartupIntro,
    fparkan_assets::mission_loader::MissionLoader,
    fparkan_platform_winit::{startup_window, text::StringResources},
    std::time::{Duration, Instant},
    winit::event::{ElementState, MouseButton},
};

#[derive(Clone, Copy)]
pub(super) enum Stage {
    World,
    Atmosphere,
    Objects,
    Camera,
    Ready,
}

enum LoadEvent {
    Stage(Stage),
    Prepared(Result<Box<PreparedMission>, String>),
}

pub(super) fn fullscreen_mode(
    display: DisplaySettings,
    monitor: Option<MonitorHandle>,
) -> Result<Option<Fullscreen>, String> {
    if display.windowed || !cfg!(windows) {
        return Ok(None);
    }
    let mode = monitor.and_then(|monitor| {
        monitor.video_modes().min_by_key(|mode| {
            let size = mode.size();
            display.mode_distance([size.width, size.height], mode.bit_depth().into())
        })
    });
    mode.map(|mode| Some(Fullscreen::Exclusive(mode)))
        .ok_or_else(|| "Iron_3D.ini requests fullscreen with no video modes".into())
}

/// The [CS] values the original's services 0x1340 (DISPLAY_WIDTH,
/// DISPLAY_HEIGHT, BITDEPTH, WINDOW_MODE) and iron3d 0x5400
/// (CURRENT_D3DCARD) read through GetPrivateProfileStringA and atol: the
/// same `display` the window is set up from, so the window and Ngi32 get
/// the same values. 0x1340 tests only WINDOW_MODE != 0.
fn ngi32_display(display: DisplaySettings, card: i32) -> Ngi32DisplaySettings {
    let [width, height] = display.extent;
    Ngi32DisplaySettings {
        width,
        height,
        bpp: display.bit_depth,
        window_mode: u32::from(display.windowed),
        card,
    }
}

pub(super) fn run(
    args: Args,
    engine: Engine,
    camera: Option<LegacyCameraCapture>,
    menu: Option<LaunchMenu>,
) -> Result<String, String> {
    let plan = WinitWindowPlan::smoke()
        .validate()
        .map_err(|error| error.to_string())?;
    let capture = camera
        .as_ref()
        .map(LegacyCameraCapture::captured_viewport)
        .transpose()?;
    let settings = if capture.is_none() && !args.viewer {
        Some(
            GameSettings::load(&DirectoryVfs::new(&args.root))
                .map_err(|error| format!("read Iron_3D.ini: {error}"))?,
        )
    } else {
        None
    };
    // A missing Iron_3D.ini reads as an empty one, as GetPrivateProfileStringA
    // answers "error" for every key: the missing DISPLAY_WIDTH stops the
    // startup (GameSettings::display).
    let display = settings.as_ref().map(GameSettings::display).transpose()?;
    let extent = capture.map_or_else(
        || display.map_or([plan.width, plan.height], |display| display.extent),
        |viewport| viewport.extent,
    );
    let ngi32_display = match (&settings, display) {
        (Some(settings), Some(display)) => ngi32_display(display, settings.d3d_card()),
        // Runs that read no Iron_3D.ini (the viewer and the camera captures)
        // pass explicit settings: the window extent, 32 bits, windowed, card 0.
        _ => Ngi32DisplaySettings {
            width: extent[0],
            height: extent[1],
            bpp: 32,
            window_mode: 1,
            card: 0,
        },
    };
    let event_loop = new_game_event_loop().map_err(|error| format!("winit event loop: {error}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut startup = WindowedMission {
        #[cfg(windows)]
        intro: menu.as_ref().and_then(|_| StartupIntro::open(&args.root)),
        extent,
        ngi32_display,
        exclusive_display: display.filter(|display| cfg!(windows) && !display.windowed),
        menu,
        loading: MissionLoading::default(),
        session: GameSession::new(Box::new(LoadRequest {
            args,
            engine,
            camera,
            proxy: event_loop.create_proxy(),
        })),
        window: None,
        game: None,
        error: None,
    };
    if startup.menu.is_none() {
        startup.start_loading()?;
    }
    event_loop
        .run_app(&mut startup)
        .map_err(|error| format!("winit event loop: {error}"))?;
    if let Some(error) = startup.error {
        return Err(error);
    }
    startup.game.map_or_else(
        || {
            let report = if startup.menu.is_some() {
                "mission menu closed"
            } else {
                "mission loading cancelled"
            };
            Ok(report.into())
        },
        |mut game| game.finish(),
    )
}

fn prepare_launch_engine(engine: &mut Engine, viewer: bool) -> Result<(), String> {
    if !viewer {
        fparkan_runtime::construct_mission_system_rows(engine).map_err(str::to_owned)?;
    }
    Ok(())
}

#[cfg(test)]
mod session_system_rows_tests {
    use super::{prepare_launch_engine, DirectoryVfs, GameSession};
    use fparkan_runtime::{construct_mission_system_rows, create, EngineServices};
    use std::sync::Arc;

    #[test]
    fn launch_constructs_rows_after_clocks_and_preview_skips_them() {
        let engine =
            || create(EngineServices::new(Arc::new(DirectoryVfs::new(".")))).expect("engine");
        let mut session = GameSession::<_, (), ()>::new(engine());
        let mut ticks = 0;
        let mut launched = session
            .begin_with(|| {
                ticks += 1;
                ticks
            })
            .expect("launch");
        assert_eq!(ticks, 2);
        prepare_launch_engine(&mut launched, false).expect("construct rows");
        assert!(construct_mission_system_rows(&mut launched).is_err());

        let mut preview = engine();
        prepare_launch_engine(&mut preview, true).expect("preview");
        assert!(construct_mission_system_rows(&mut preview).is_ok());
    }
}

#[cfg(test)]
mod session_menu_tests {
    use super::{dispatch_menu, select_mission, GameSession, MenuEvent};
    use std::cell::Cell;

    #[test]
    fn queued_launch_after_menu_exit_does_not_start_or_read_clocks() {
        let mut session = GameSession::<String, (), ()>::new(String::from("initial"));
        let reads = Cell::new(0);
        let exit = dispatch_menu(MenuEvent::Exit, |_| unreachable!()).unwrap();
        if matches!(exit, MenuEvent::Exit) {
            session.cancel();
        }
        let result = dispatch_menu(MenuEvent::Launch("queued".into()), |mission| {
            select_mission(&mut session, mission, |_, _| {
                panic!("cancelled request was modified")
            })?;
            session
                .begin_with(|| {
                    reads.set(reads.get() + 1);
                    0
                })
                .map_err(str::to_owned)?;
            Ok(())
        });
        assert_eq!(
            result.err().as_deref(),
            Some("mission launch has already been started or cancelled")
        );
        assert_eq!(reads.get(), 0);
        assert!(session.take_ready().is_none());
    }

    #[test]
    fn queued_second_launch_does_not_read_clocks_again() {
        let mut session = GameSession::<String, (), ()>::new(String::from("initial"));
        let reads = Cell::new(0);
        for (mission, succeeds) in [("first", true), ("second", false)] {
            let result = dispatch_menu(MenuEvent::Launch(mission.into()), |mission| {
                select_mission(&mut session, mission, |request, mission| *request = mission)?;
                let request = session
                    .begin_with(|| {
                        reads.set(reads.get() + 1);
                        0
                    })
                    .map_err(str::to_owned)?;
                assert_eq!(request, "first");
                Ok(())
            });
            assert_eq!(result.is_ok(), succeeds);
        }
        assert_eq!(reads.get(), 2);
    }
}

struct LoadRequest {
    args: Args,
    engine: Engine,
    camera: Option<LegacyCameraCapture>,
    proxy: EventLoopProxy<()>,
}

#[derive(Default)]
struct VariationLaunch(Option<audio::GameVariationSeeds>);

impl VariationLaunch {
    // createGame is called after Launch. Opening or leaving the menu draws no clocks.
    fn start_with(&mut self, clock: impl FnMut() -> u64) {
        assert!(self.0.is_none(), "game already started");
        self.0 = Some(audio::GameVariationSeeds::from_clocks(clock));
    }
}

fn select_mission<Request, Prepared, Event>(
    session: &mut GameSession<Request, Prepared, Event>,
    mission: String,
    select: impl FnOnce(&mut Request, String),
) -> Result<(), String> {
    let request = session.requested_mut().map_err(str::to_owned)?;
    select(request, mission);
    Ok(())
}

fn dispatch_menu(
    event: MenuEvent,
    launch: impl FnOnce(String) -> Result<(), String>,
) -> Result<MenuEvent, String> {
    match event {
        MenuEvent::Launch(mission) => {
            launch(mission)?;
            Ok(MenuEvent::Redraw)
        }
        other => Ok(other),
    }
}

struct WindowedMission {
    extent: [u32; 2],
    /// What the original's startup reads from Iron_3D.ini before it creates
    /// the renderer.
    ngi32_display: Ngi32DisplaySettings,
    exclusive_display: Option<DisplaySettings>,
    menu: Option<LaunchMenu>,
    // The DirectShow child and its graph must release before the window.
    #[cfg(windows)]
    intro: Option<StartupIntro>,
    loading: MissionLoading,
    session: GameSession<Box<LoadRequest>, Box<PreparedMission>, LoadEvent>,
    window: Option<Window>,
    game: Option<Box<StaticVulkanApp>>,
    error: Option<String>,
}

impl WindowedMission {
    fn start_loading(&mut self) -> Result<(), String> {
        // iron_3d.exe +0x129e calls createGame only after the menu launches.
        let clock = fparkan_platform_winit::NgiClock::new().map_err(|error| {
            self.session.fail();
            format!("initialize Ngi clock: {error}")
        })?;
        let LoadRequest {
            args,
            mut engine,
            camera,
            proxy,
        } = *self
            .session
            .begin_with(|| clock.ticks())
            .map_err(str::to_owned)?;
        // createGame has read its clocks. Construct the System row storage
        // before the worker loads the mission. The preview has no System.
        prepare_launch_engine(&mut engine, args.viewer).map_err(|error| {
            self.session.fail();
            error
        })?;
        if let Some(window) = &self.window {
            let size = window.inner_size();
            if size.width > 0 && size.height > 0 {
                self.extent = [size.width, size.height];
            }
        }
        self.loading = MissionLoading::open(&args.root, self.extent);
        let (send, receive) = mpsc::channel();
        thread::Builder::new()
            .name("mission-loader".into())
            .spawn(move || {
                let publish = |message| {
                    if send.send(message).is_ok() {
                        let _ = proxy.send_event(());
                    }
                };
                let prepared = catch_unwind(AssertUnwindSafe(|| {
                    mission_startup::prepare(args, engine, camera, |stage| {
                        publish(LoadEvent::Stage(stage))
                    })
                }))
                .map_err(|_| "mission preparation panicked".to_string())
                .and_then(|result| result.map(Box::new));
                publish(LoadEvent::Prepared(prepared));
            })
            .map_err(|error| {
                self.session.fail();
                format!("start mission loader: {error}")
            })?;
        self.session.start_worker(receive);
        Ok(())
    }

    fn attach_game(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let Some(window) = &self.window else {
            return Ok(());
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 || window.is_minimized() == Some(true) {
            return Ok(());
        }
        let Some((prepared, variation_seeds)) = self.session.take_ready() else {
            return Ok(());
        };
        let mut game = prepared.into_app(variation_seeds).map_err(|error| {
            self.session.fail();
            error
        })?;
        self.loading.stage(Stage::Camera);
        self.loading.paint(window);
        let window = self.window.take().expect("loading owns the window");
        game.initialize_window(event_loop, window, self.ngi32_display);
        if let Some(window) = &game.window {
            self.loading.stage(Stage::Ready);
            self.loading.paint(window);
        }
        self.loading = MissionLoading::default();
        self.game = Some(game);
        Ok(())
    }
}

impl ApplicationHandler for WindowedMission {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() || self.game.is_some() {
            return;
        }
        let [width, height] = self.extent;
        let fullscreen = match self.exclusive_display.map_or(Ok(None), |display| {
            fullscreen_mode(display, event_loop.primary_monitor())
        }) {
            Ok(fullscreen) => fullscreen,
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
                return;
            }
        };
        let attributes = Window::default_attributes()
            .with_title("FParkan")
            .with_inner_size(PhysicalSize::new(width, height))
            .with_fullscreen(fullscreen)
            // iron3d 0xa07d0 creates the window without WS_THICKFRAME or a
            // maximise box: the client size stays the Ngi32 back-buffer size.
            .with_resizable(false);
        match event_loop.create_window(attributes) {
            Ok(window) => {
                window.request_redraw();
                self.window = Some(window);
            }
            Err(error) => {
                self.error = Some(format!("winit window: {error}"));
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, (): ()) {
        while let Ok(event) = self.session.try_event() {
            match event {
                LoadEvent::Stage(stage) => self.loading.stage(stage),
                LoadEvent::Prepared(Ok(prepared)) => self.session.prepared(prepared),
                LoadEvent::Prepared(Err(error)) => {
                    self.session.fail();
                    self.error = Some(error);
                    event_loop.exit();
                    return;
                }
            }
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(game) = &mut self.game {
            game.window_event(event_loop, id, event);
            return;
        }
        let Some(window) = self.window.as_ref().filter(|window| window.id() == id) else {
            return;
        };
        if matches!(event, WindowEvent::CloseRequested) {
            self.session.cancel();
            event_loop.exit();
            return;
        }
        #[cfg(windows)]
        if let Some(intro) = &self.intro {
            match event {
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed && !event.repeat =>
                {
                    self.intro = None;
                    window.request_redraw();
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    button: MouseButton::Left,
                    ..
                } => {
                    self.intro = None;
                    window.request_redraw();
                }
                WindowEvent::Resized(_) => intro.resize(window),
                _ => {}
            }
            return;
        }
        if let Some(menu) = &mut self.menu {
            if matches!(event, WindowEvent::RedrawRequested) {
                if let Err(error) = menu.paint(window) {
                    self.error = Some(error);
                    event_loop.exit();
                }
                return;
            }
            if matches!(
                event,
                WindowEvent::Resized(_) | WindowEvent::Occluded(false)
            ) {
                window.request_redraw();
            }
            let selected = menu.input(&event, window);
            let action = dispatch_menu(selected, |mission| {
                select_mission(&mut self.session, mission, |request, mission| {
                    request.args.mission = mission;
                })?;
                self.menu = None;
                self.start_loading()
            });
            match action {
                Ok(MenuEvent::None) => {}
                Ok(MenuEvent::Redraw) => {
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
                Ok(MenuEvent::Exit) => {
                    self.session.cancel();
                    event_loop.exit();
                }
                Ok(MenuEvent::Launch(_)) => unreachable!("launch was dispatched"),
                Err(error) => {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
            return;
        }
        match event {
            WindowEvent::Resized(_) | WindowEvent::Occluded(false) => window.request_redraw(),
            WindowEvent::RedrawRequested => {
                self.loading.paint(window);
                if let Err(error) = self.attach_game(event_loop) {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        if let Some(game) = &mut self.game {
            game.device_event(event_loop, id, event);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if event_loop.exiting() {
            return;
        }
        if let Some(game) = &mut self.game {
            game.about_to_wait(event_loop);
            return;
        }
        #[cfg(windows)]
        if let Some((intro, window)) = self.intro.as_mut().zip(self.window.as_ref()) {
            if intro.update(window) {
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    Instant::now() + Duration::from_millis(50),
                ));
            } else {
                self.intro = None;
                event_loop.set_control_flow(ControlFlow::Wait);
                window.request_redraw();
            }
        } else if self.menu.is_some() {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

#[derive(Default)]
struct MissionLoading {
    #[cfg(windows)]
    presentation: Option<Box<Presentation>>,
}

#[cfg(windows)]
struct Presentation {
    extent: [u32; 2],
    frame: Vec<u32>,
    screen: MissionLoader,
    strings: StringResources,
}

impl MissionLoading {
    fn open(_root: &Path, _extent: [u32; 2]) -> Self {
        #[cfg(windows)]
        {
            let presentation = Presentation::open(_root, _extent)
                .map_err(|error| eprintln!("mission loader: {error}"))
                .ok()
                .map(Box::new);
            Self { presentation }
        }
        #[cfg(not(windows))]
        Self::default()
    }

    fn stage(&mut self, _stage: Stage) {
        #[cfg(windows)]
        if let Some(presentation) = &mut self.presentation {
            if let Err(error) = presentation.update(_stage) {
                eprintln!("mission loader: {error}");
            }
        }
    }

    fn paint(&self, _window: &Window) {
        #[cfg(windows)]
        if let Some(presentation) = &self.presentation {
            if let Err(error) =
                startup_window::paint(_window, presentation.extent, &presentation.frame)
            {
                eprintln!("mission loader: {error}");
            }
        }
    }
}

#[cfg(windows)]
impl Presentation {
    fn open(root: &Path, extent: [u32; 2]) -> Result<Self, String> {
        let strings = StringResources::open(&root.join("iron3d.dll"))?;
        let mut screen = MissionLoader::new(
            &DirectoryVfs::new(root),
            extent,
            &original_text(&strings, 0x13e3)?,
        )?;
        screen.append(&original_text(&strings, 0x1194)?)?;
        let frame = screen.frame(10);
        Ok(Self {
            extent,
            frame,
            screen,
            strings,
        })
    }

    fn update(&mut self, stage: Stage) -> Result<(), String> {
        // The Rust loader prepares several original stages in one operation.
        // Publish their messages together when that operation has completed.
        let (ids, percent): (&[u32], u8) = match stage {
            Stage::World => (&[0x1198, 0x1199, 0x119a], 45),
            Stage::Atmosphere => (&[0x119b], 48),
            Stage::Objects => (&[0x119c, 0x119d, 0x119e, 0x119f, 0x11a0, 0x11a2], 90),
            Stage::Camera => (&[0x11a3], 95),
            Stage::Ready => (&[0x11a4], 100),
        };
        for &id in ids {
            self.screen.append(&original_text(&self.strings, id)?)?;
        }
        self.frame = self.screen.frame(percent);
        Ok(())
    }
}

#[cfg(windows)]
fn original_text(strings: &StringResources, id: u32) -> Result<String, String> {
    strings
        .get(id)
        .ok_or_else(|| format!("missing iron3d.dll string {id:#06x}"))
}
