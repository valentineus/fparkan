//! Mission startup before attaching the gameplay renderer to the window.

use super::world3d_system;
use super::{
    append_environment_range, audio, chassis_animation, cockpit_geometry, create,
    destruction_effects, launch_menu::LaunchMenu, load_environment, load_legacy_camera_capture,
    load_requested_mission, loaded_mission_assets, loaded_mission_object_drafts, loaded_terrain,
    log_mission_event_stop, mission_camera_coverage, mission_loading, mission_object_handle,
    mission_overlay, player_footsteps, prepare_projectile_draw, prepared_warbot_weapons,
    projected_shadow_pipeline_state, projectile_render, quad_indices, script_coverage,
    selected_atmosphere_seconds, shadow_placeholder_vertices, shield_effects, shot_sound,
    starting_cockpit, starting_player_weapons, static_preview_mesh_and_materials, Args,
    AutoDemoCamera, DirectoryVfs, DynamicEnvironment, EffectMaterials, Engine, EngineServices,
    EnvironmentGpuScene, LegacyCameraCapture, LegacyIron3dEulerTransform, LivePlacement,
    LoadedMission, MissionMode, MissionRenderRoot, StartupTimings, StaticPreviewScene,
    StaticVulkanApp, SIMULATION_COVERAGE,
};
use fparkan_assets::{game_settings::GameSettings, mission_catalog::list_mission_keys};
use fparkan_runtime::{autodemo_camera, simulate_mission_report};
use std::{
    collections::HashMap,
    num::NonZeroU32,
    sync::Arc,
    time::{Duration, Instant},
};

use mission_loading::Stage;

#[cfg(test)]
#[test]
fn omitted_game_root_uses_the_working_directory() {
    let args = Args::parse(&["--list-missions".into()]).unwrap();
    assert_eq!(args.root, std::env::current_dir().unwrap());
    let args = Args::parse(&[
        "--root".into(),
        "other-root".into(),
        "--list-missions".into(),
    ])
    .unwrap();
    assert_eq!(args.root, std::path::Path::new("other-root"));
}

#[cfg(test)]
#[test]
fn audio_is_enabled_unless_explicitly_disabled() {
    let default = Args::parse(&["--mission".into(), "MISSIONS/Single.01/data.tma".into()]).unwrap();
    assert!(!default.no_audio);
    let disabled = Args::parse(&[
        "--mission".into(),
        "MISSIONS/Single.01/data.tma".into(),
        "--no-audio".into(),
    ])
    .unwrap();
    assert!(disabled.no_audio);
}

#[cfg(test)]
#[test]
fn omitted_mission_opens_the_interactive_menu() {
    let args = Args::parse(&["--root".into(), "data".into()]).unwrap();
    assert!(args.mission.is_empty());
    assert!(!args.list_missions);
    assert!(Args::parse(&["--sim-report".into(), "1".into()]).is_err());
    assert!(Args::parse(&["--viewer".into()]).is_err());
}

pub(super) fn run(args: &[String]) -> Result<String, String> {
    let mut args = Args::parse(args)?;
    let vfs = Arc::new(DirectoryVfs::new(&args.root));
    if args.list_missions {
        return Ok(list_mission_keys(vfs.as_ref())?
            .iter()
            .enumerate()
            .map(|(index, path)| format!("{}\t{path}", index + 1))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    if !args.mission.is_empty() && args.mission.bytes().all(|byte| byte.is_ascii_digit()) {
        let missions = list_mission_keys(vfs.as_ref())?;
        args.mission = args
            .mission
            .parse::<usize>()
            .ok()
            .and_then(|number| number.checked_sub(1))
            .and_then(|index| missions.get(index))
            .cloned()
            .ok_or_else(|| {
                format!(
                    "mission number '{}' is out of range; use --list-missions",
                    args.mission
                )
            })?;
    }
    let menu = args
        .mission
        .is_empty()
        .then(|| LaunchMenu::open(vfs.as_ref(), &args.root))
        .transpose()?;
    let mut engine = create(EngineServices::new(vfs)).map_err(|error| error.to_string())?;
    if let Some(duration) = args.sim_report_ms {
        let world = load_world(&mut engine, &args, || {})?;
        return report(&args, &mut engine, world, duration);
    }
    let camera = args
        .legacy_camera_capture
        .as_deref()
        .map(load_legacy_camera_capture)
        .transpose()?;
    mission_loading::run(args, engine, camera, menu)
}

struct LoadedWorld {
    mission: LoadedMission,
    demo_camera: Option<AutoDemoCamera>,
    guard_clans: usize,
    load_duration: Duration,
}

fn load_world(
    engine: &mut Engine,
    args: &Args,
    world_loaded: impl FnOnce(),
) -> Result<LoadedWorld, String> {
    let mission_assets_started = Instant::now();
    let loaded = load_requested_mission(engine, args).map_err(|error| error.to_string())?;
    world_loaded();
    let guard_clans = fparkan_runtime::mission_guard_fallback_count(engine);
    if guard_clans != 0 {
        eprintln!("sim_coverage mission_guard_fallback={guard_clans}");
    }
    let factory_raids = fparkan_runtime::mission_factory_raid_count(engine);
    if factory_raids != 0 {
        eprintln!("sim_coverage mission_factory_raid_approx={factory_raids}");
    }
    if !args.viewer {
        if args.mission_mode() == MissionMode::AutoDemo {
            let roots = loaded_mission_object_drafts(engine).unwrap_or_default();
            eprintln!(
                "sim_coverage autodemo_spawn_position_approx={} autodemo_replenishment_pool_approx=1 autodemo_patrol_approx=1 autodemo_combat_approx=1 autodemo_weapon_unavailable={}",
                loaded.registered_objects.saturating_sub(loaded.object_count),
                fparkan_runtime::autodemo_combat_unavailable(engine),
            );
            for root in roots
                .iter()
                .take(loaded.registered_objects)
                .skip(loaded.object_count)
            {
                eprintln!(
                    "autodemo_reinforcement clan={} resource={} position={:?}",
                    root.raw_after_resource,
                    String::from_utf8_lossy(&root.resource_name_raw),
                    root.position,
                );
            }
        }
        script_coverage::log_script_init(engine, &loaded.key);
    }
    let demo_camera = match autodemo_camera(engine) {
        Ok(camera) => camera,
        Err(error) => {
            eprintln!(
                "sim_coverage mission_camera_stub=1 mission={} reason={error}",
                loaded.key
            );
            None
        }
    };
    Ok(LoadedWorld {
        mission: loaded,
        demo_camera,
        guard_clans,
        load_duration: mission_assets_started.elapsed(),
    })
}

fn report(
    args: &Args,
    engine: &mut Engine,
    world: LoadedWorld,
    duration_ms: NonZeroU32,
) -> Result<String, String> {
    let LoadedWorld {
        mission: loaded,
        demo_camera,
        guard_clans,
        ..
    } = world;
    let camera_coverage = mission_camera_coverage(starting_cockpit(engine), demo_camera.is_some());
    let report = simulate_mission_report(engine, duration_ms.get()).map_err(|error| {
        format!(
            "sim_coverage mission_step_failed=1 mission={}\n{error}",
            loaded.key
        )
    })?;
    for stop in &report.mission_event_stops {
        log_mission_event_stop(stop);
    }
    script_coverage::log_clan_ai_stops(&report);
    if guard_clans != 0 {
        eprintln!(
            "mission_guard_combat first_shot_ms={:?} first_destroyed_ms={:?}",
            report.autodemo_first_shot_ms, report.autodemo_first_destroyed_ms
        );
    }
    if args.mission_mode() == MissionMode::AutoDemo {
        eprintln!(
            "autodemo_combat first_shot_ms={:?} first_destroyed_ms={:?}\nautodemo_reinforcements first_ms={:?} count={}\nsim_coverage autodemo_combat_unavailable={} autodemo_reinforcement_unavailable={}",
            report.autodemo_first_shot_ms, report.autodemo_first_destroyed_ms, report.autodemo_first_reinforcement_ms,
            report.autodemo_reinforcement_count, report.autodemo_combat_unavailable, report.autodemo_reinforcement_unavailable,
        );
    }
    Ok(format!(
        "simulation mission={} ticks={} queue_time_ms={} live_objects={} world_events={} init_states={} mission_events={} mission_messages={} outcome={:?}\n{SIMULATION_COVERAGE} {camera_coverage}",
        loaded.key, report.ticks, duration_ms, report.live_objects, report.world_events,
        loaded.script_init_state_count, report.mission_events, report.mission_messages,
        fparkan_runtime::loaded_mission_script_outcome(engine).unwrap_or_default(),
    ))
}

pub(super) struct PreparedMission {
    args: Args,
    preview: StaticPreviewScene,
    environment: Option<DynamicEnvironment>,
    emulate_point_lights: bool,
    /// World3D.dll and Terrain.dll settings prepared by iron3d.dll RVA 0x61800.
    world3d_system: world3d_system::World3dSystem,
    mission_engine: Option<Engine>,
    demo_camera: Option<AutoDemoCamera>,
    object_count: usize,
    startup_timings: StartupTimings,
}

pub(super) fn prepare(
    args: Args,
    mut engine: Engine,
    camera: Option<LegacyCameraCapture>,
    mut stage: impl FnMut(Stage),
) -> Result<PreparedMission, String> {
    let settings = GameSettings::load(&DirectoryVfs::new(&args.root))
        .map_err(|error| format!("read Iron_3D.ini: {error}"))?;
    let LoadedWorld {
        mission: loaded,
        demo_camera,
        load_duration,
        ..
    } = load_world(&mut engine, &args, || stage(Stage::World))?;
    let mission_assets = loaded_mission_assets(&engine)
        .ok_or_else(|| "mission assets are unavailable after loading".to_string())?;
    let terrain = loaded_terrain(&engine)
        .ok_or_else(|| "mission terrain is unavailable after loading".to_string())?;
    let roots = loaded_mission_object_drafts(&engine)
        .map(|drafts| &drafts[..args.preview_roots.get().min(drafts.len())])
        .ok_or_else(|| {
            "selected mission object drafts are unavailable after loading".to_string()
        })?;
    let atmosphere_seconds = selected_atmosphere_seconds(args.atmosphere_seconds, camera.as_ref());
    let captured_sky_uv_ms = camera
        .as_ref()
        .and_then(|c| c.sky_uv_clock.as_ref())
        .map(|c| c.elapsed_milliseconds);
    let captured_celestial_births = camera
        .as_ref()
        .filter(|_| args.atmosphere_seconds.is_none())
        .and_then(|c| c.sky_uv_clock.as_ref())
        .and_then(|c| c.celestial_births.clone());
    let hold_schedule_phase = camera.is_some() && atmosphere_seconds.is_some();
    // Resolve the mission-local atmosphere before baking the visible objects.
    let sky_started = Instant::now();
    let mut environment = load_environment(
        &args.root,
        &args.mission,
        atmosphere_seconds,
        hold_schedule_phase,
    )?;
    let render_quality = settings.render_quality();
    let emboss_bump = settings.emboss_bump();
    let embm = settings.embm();
    let reflections = settings.water_reflections();
    let mut world3d = world3d_system::World3dSystem::new(Arc::new(DirectoryVfs::new(&args.root)));
    world3d.initialize_terrain_settings();
    world3d.options_61800(render_quality, emboss_bump, embm, reflections);
    // iron3d.dll RVA 0x5cbb0 @0x5cbd7..0x5cc32, [CS] DEBUG_KEYS_ON.
    world3d.iron3d_debug_keys_ea = u8::from(settings.cs_atol("DEBUG_KEYS_ON") != 0);
    world3d.game_settings = settings;
    world3d.report_terrain_options(render_quality);
    if let Some(environment) = &mut environment {
        // Terrain.dll RVA 0x487d2, AtmCloudsOn read at 0x489c2.
        environment
            .sky
            .set_clouds_enabled(world3d.terrain_settings.values[20] != 0);
        environment.fixed_sky_uv_ms = captured_sky_uv_ms;
        environment.captured_celestial_births = captured_celestial_births;
    }
    let sky_duration = sky_started.elapsed();
    stage(Stage::Atmosphere);
    let terrain_materials_duration_started = Instant::now();
    let mut preview = static_preview_mesh_and_materials(
        mission_assets,
        terrain,
        roots,
        loaded.object_count,
        camera,
        args.static_animation_frame,
        args.static_material_phase,
        &args.root,
        &loaded.land_msh_path,
        !args.viewer,
        (!args.viewer).then(|| starting_cockpit(&engine)).flatten(),
        fparkan_fx::shadow::RobotShadowQuality::from_render_quality(Some(render_quality)),
    )?;
    preview.model_detail =
        fparkan_render::model_lod::ModelDetail::from_render_quality(Some(render_quality));
    // Terrain.dll RVA 0x2a760, MicroTexturingOn; UseReflections is settings[26].
    let terrain_microtexturing = world3d.terrain_settings.values[4] != 0;
    let water_reflections = world3d.terrain_settings.values[26] != 0;
    for range in &mut preview.mesh.draw_ranges {
        if range.terrain_surface && !terrain_microtexturing {
            range.terrain_base_only = true;
        }
        range.terrain_reflection &= water_reflections;
    }
    if !args.viewer {
        chassis_animation::connect_walkers(&engine, &mut preview);
        chassis_animation::connect_treads(&engine, &mut preview);
    }
    let terrain_materials_duration = terrain_materials_duration_started.elapsed();
    stage(Stage::Objects);
    Ok(PreparedMission {
        preview,
        environment,
        // Terrain.dll RVA 0x2a76c, EmulatePointLight.
        emulate_point_lights: world3d.terrain_settings.values[3] != 0,
        world3d_system: world3d,
        mission_engine: (!args.viewer).then_some(engine),
        demo_camera,
        object_count: loaded.registered_objects,
        startup_timings: StartupTimings {
            mission_assets: load_duration,
            terrain_materials: terrain_materials_duration,
            sky: sky_duration,
            gpu_initialization: Duration::ZERO,
        },
        args,
    })
}

impl PreparedMission {
    pub(super) fn into_app(
        self,
        game_variations: audio::GameVariations,
    ) -> Result<Box<StaticVulkanApp>, String> {
        let Self {
            args,
            mut preview,
            mut environment,
            emulate_point_lights,
            world3d_system: world3d,
            mission_engine,
            demo_camera,
            object_count,
            startup_timings,
        } = self;
        let root = &args.root;
        let mission = &args.mission;
        let audio = if args.no_audio {
            None
        } else {
            match audio::GameAudio::new(
                Arc::new(DirectoryVfs::new(&args.root)),
                &args.mission,
                &game_variations,
            ) {
                Ok(audio) => Some(audio),
                Err(audio::AudioError::DeviceUnavailable { message }) => {
                    eprintln!("audio output unavailable; continuing without sound: {message}");
                    None
                }
                Err(error) => return Err(format!("load mission audio: {error}")),
            }
        };
        // Reserve the projected-shadow draw range before the environment builder
        // reorders its fixed passes. The range itself remains a stable draw slot;
        // frame geometry is appended after every static environment allocation.
        let mut shadow_range = append_environment_range(
            &mut preview.mesh,
            preview.shadow_material_index,
            shadow_placeholder_vertices(),
            quad_indices(1)?,
            projected_shadow_pipeline_state(),
        )?;
        let environment_gpu = match environment.as_mut() {
            Some(environment) => {
                let camera = preview.view_camera;
                let environment_materials = environment.materials.clone();
                let material_assets = environment.material_assets.clone();
                let sky_mesh = environment.sky.mesh().clone();
                Some(EnvironmentGpuScene::new(
                    &mut preview.mesh,
                    &mut preview.native_handedness_by_range,
                    &mut preview.type16_present_ranges,
                    &mut preview.materials,
                    &mut preview.material_animations,
                    &mut preview.ambient_effect_slots,
                    &mut preview.dynamic_shadow_casters,
                    &mut preview.dynamic_component_geometry,
                    &mut preview.model_lod_masks,
                    &mut preview.sun_occlusion_range_indices,
                    &environment_materials,
                    &material_assets,
                    &sky_mesh,
                    &camera,
                    &mut shadow_range.range_index,
                )?)
            }
            None => None,
        };
        let cockpit = mission_engine.as_ref().and_then(starting_cockpit);
        let mut player_weapon_layouts = HashMap::new();
        let mut projectile_draws = Vec::new();
        let mut projectile_effect_materials = EffectMaterials::new(root);
        if let (Some(engine), Some(cockpit)) = (&mission_engine, cockpit) {
            let hero = (
                cockpit.object_index,
                starting_player_weapons(engine, cockpit),
            );
            (player_weapon_layouts, projectile_draws) = projectile_render::prepare_player_draws(
                root,
                &|archive, name| fparkan_runtime::load_player_projectile(engine, archive, name),
                std::iter::once(hero)
                    .chain(prepared_warbot_weapons(engine))
                    .chain(fparkan_runtime::bunker_control::prepared_weapons(engine)),
                0,
                &mut preview.mesh,
                &mut preview.materials,
                &mut preview.material_animations,
                &mut preview.wear_requests,
                &mut projectile_effect_materials,
            )?;
            shot_sound::report_missing_player_sounds(
                &player_weapon_layouts,
                &projectile_draws,
                &preview.control_sound_slots,
            );
        }
        let autodemo_draws = if let Some(engine) = mission_engine.as_ref() {
            fparkan_runtime::autodemo_projectile_types(engine).iter().map(|kind| {
                match prepare_projectile_draw(root, engine, &kind.archive, &kind.name, |_| kind.capacity, &mut preview, &mut projectile_effect_materials) {
                    Ok(Some(draw)) => Ok(Some(draw)),
                    Err(projectile_render::ProjectilePreparationError::Effect(error)) => Err(error),
                    result => {
                        let reason = match result {
                            Err(projectile_render::ProjectilePreparationError::Geometry(error)) => error,
                            _ => "effect-only body".into(),
                        };
                        eprintln!("sim_coverage autodemo_projectile_visual_stub=1 projectile={} reason={reason}", kind.name);
                        Ok(None)
                    }
                }
            }).collect::<Result<Vec<_>, String>>()?
        } else {
            Vec::new()
        };
        preview
            .effect_slots
            .extend(projectile_effect_materials.take_slots());
        let autonomous_shot_sounds = mission_engine.as_ref().map_or_else(Vec::new, |engine| {
            fparkan_runtime::autonomous_weapon_effects(engine)
                .iter()
                .map(|(archive, name)| shot_sound::load(root, archive, name))
                .collect()
        });
        let destruction_effects = mission_engine
            .as_ref()
            .map(|engine| {
                destruction_effects::DestructionEffects::prepare(root, engine, &mut preview)
            })
            .transpose()?;
        let shield_effects = mission_engine
            .as_ref()
            .map(|engine| shield_effects::ShieldEffects::prepare(root, engine, &mut preview))
            .transpose()?;
        // Fixed screen-space ranges must follow the cockpit's 3D draw ranges.
        let cockpit_geometry = mission_engine
            .as_ref()
            .map(|engine| cockpit_geometry::CockpitGeometry::prepare(engine, &mut preview))
            .transpose()?
            .unwrap_or_default();
        let overlay = mission_overlay::MissionOverlay::load(
            root,
            mission,
            mission_engine.as_ref(),
            cockpit,
            demo_camera.is_some(),
            &mut preview,
        );
        let shadow_base_vertex = preview.mesh.vertices.len();
        let shadow_base_index = preview.mesh.indices.len();
        let mut app = Box::new(StaticVulkanApp::new(
            preview,
            environment,
            environment_gpu,
            shadow_range,
            shadow_base_vertex,
            shadow_base_index,
            audio,
            game_variations,
            args.frames,
            mission,
            object_count,
            args.readback_out.clone(),
            args.readback_sequence_out.clone(),
            args.validation,
            args.control_clock_ms,
            startup_timings,
        ));
        app.emulate_point_lights = emulate_point_lights;
        app.world3d_system = Some(world3d);
        app.mission_engine = mission_engine;
        if let Some(engine) = app.mission_engine.as_mut() {
            fparkan_runtime::collect_unit_destruction_effects(engine);
            fparkan_runtime::collect_shield_impacts(engine);
        }
        app.destruction_effects = destruction_effects;
        if let Some(effects) = &shield_effects {
            for index in effects.ranges() {
                app.world_range_index_counts.remove(&index);
            }
            app.world_range_indices
                .retain(|index| app.world_range_index_counts.contains_key(index));
        }
        app.shield_effects = shield_effects;
        overlay.remove_world_ranges(
            &mut app.world_range_indices,
            &mut app.world_range_index_counts,
        );
        app.overlay = overlay;
        app.demo_camera = demo_camera;
        app.cockpit = cockpit;
        app.cockpit_geometry = cockpit_geometry;
        if let Some((engine, cockpit)) = app.mission_engine.as_ref().zip(cockpit) {
            app.player_footsteps =
                player_footsteps::PlayerFootsteps::load(root, engine, cockpit).unwrap_or_default();
        }
        app.player_weapon_layouts = player_weapon_layouts;
        if let Some(cockpit) = cockpit {
            let layout = &app.player_weapon_layouts[&cockpit.object_index];
            app.player_weapon_banks
                .insert(cockpit.handle, layout.weapons.clone());
            if layout.slots.is_empty() {
                eprintln!(
                    "sim_coverage player_weapon_layout_stub=1 object={}",
                    cockpit.object_index
                );
            }
        }
        app.projectile_draws = projectile_draws;
        app.autodemo_draws = autodemo_draws;
        app.autonomous_shot_sounds = autonomous_shot_sounds;
        if let Some(engine) = &app.mission_engine {
            app.mission_render_roots = loaded_mission_object_drafts(engine)
                .unwrap_or_default()
                .iter()
                .enumerate()
                .map(|(index, draft)| {
                    let handle = draft
                        .original_id
                        .and_then(|id| mission_object_handle(engine, id));
                    let Some(handle) = handle else {
                        app.removed_mission_roots.insert(index);
                        return None;
                    };
                    let initial = LivePlacement {
                        transform: LegacyIron3dEulerTransform {
                            translation: draft.position,
                            orientation_radians: draft.orientation_raw,
                        },
                        scale: draft.scale,
                    };
                    Some(MissionRenderRoot {
                        handle,
                        initial,
                        rendered: initial,
                    })
                })
                .collect();
            if app.cockpit.is_some() {
                app.camera_mode = "starting-cockpit";
            }
            eprintln!(
                "{SIMULATION_COVERAGE} {}",
                mission_camera_coverage(app.cockpit, app.demo_camera.is_some()),
            );
        }
        Ok(app)
    }
}
