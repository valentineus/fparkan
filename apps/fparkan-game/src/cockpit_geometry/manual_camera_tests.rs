use super::*;

// Characterizes the Rust path only. The matching GOG orientation is unknown.
#[test]
fn manual_pitch_and_node_rotation_are_separate_rust_paths() {
    let hull = LegacyIron3dEulerTransform {
        translation: [10.0, 0.0, 0.0],
        orientation_radians: [0.0; 3],
    };
    let half = std::f32::consts::FRAC_PI_4;
    let rotations = [[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, half.sin(), half.cos()]];
    let point = [0.0, 2.0, 3.0];
    let sights = |rotation, pitch| cockpit_sights(hull, [1.0; 3], point, rotation, pitch).unwrap();
    let forward =
        |sights: RawCameraTransform| [0, 4, 8].map(|index| f32::from_bits(sights.words[index]));
    let close = |actual: [f32; 3], expected: [f32; 3]| {
        for (actual, expected) in actual.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
        }
    };
    let node_neutral = sights(rotations[0], None);
    let node_turned = sights(rotations[1], None);
    close(forward(node_neutral), [0.0, 1.0, 0.0]);
    close(forward(node_turned), [-1.0, 0.0, 0.0]);
    for pitch in [0.0_f32, std::f32::consts::FRAC_PI_6] {
        let a = sights(rotations[0], Some(pitch));
        let b = sights(rotations[1], Some(pitch));
        close(forward(a), [0.0, pitch.cos(), pitch.sin()]);
        close(forward(b), forward(a));
        assert_eq!(a.translation(), node_neutral.translation());
        assert_eq!(b.translation(), node_turned.translation());
    }
    assert_ne!(
        forward(node_neutral),
        forward(sights(rotations[0], Some(std::f32::consts::FRAC_PI_6)))
    );
    // The fixed yaw changes None, while a fixed nonzero pitch changes Some.
    let pitched = sights(rotations[0], Some(std::f32::consts::FRAC_PI_6));
    assert_ne!(forward(node_neutral), forward(pitched));
    assert_ne!(
        forward(node_turned),
        forward(sights(rotations[1], Some(0.0)))
    );
}

#[derive(Debug)]
struct CameraSample {
    clock: u32,
    hull_orientation: [u32; 3],
    mount: Option<([f32; 3], [f32; 4])>,
    node_translation: [f32; 3],
    node_rotation: [f32; 4],
    pitch_bits: u32,
    view_offset_bits: [u32; 2],
    automatic: bool,
    distinguishes_modes: bool,
    sights_forward: [f32; 3],
    view_forward: [f32; 3],
    aim_direction: Option<[f32; 3]>,
}

fn sample(app: &StaticVulkanApp, cockpit: StartingCockpit, clock: u32) -> CameraSample {
    let frame = app.mission_frame.as_ref().unwrap();
    let engine = app.mission_engine.as_ref().unwrap();
    let root = live_root_pose(cockpit.handle, &frame.snapshot).expect("live cockpit owner");
    let hierarchy = app.component_pose_buffers[cockpit.object_index][cockpit.component_index]
        .as_ref()
        .expect("live cockpit hierarchy");
    let mount = app.component_mount_poses[cockpit.object_index][cockpit.component_index];
    let node = control_effect_owner_node_pose(Some(hierarchy), mount.is_some(), cockpit.node_index)
        .expect("live camera node");
    assert!(fparkan_runtime::bunker_control::aim(engine, cockpit).is_none());
    let pose = mount.map_or(node, |mount| compose_unit_pose(mount, node));
    let point = add3(
        pose.translation,
        rotate_unit_vector(cockpit.node_point, pose.rotation),
    );
    let mut translation = root.position.map(f32::from_bits);
    translation[2] += fparkan_runtime::player_walk_camera_lift(engine, cockpit);
    let hull = LegacyIron3dEulerTransform {
        translation,
        orientation_radians: root.orientation.map(f32::from_bits),
    };
    let automatic = app.uses_automatic_weapons();
    let pitch = f32::from_bits(frame.player_pitch_bits);
    let project = |pitch| {
        cockpit_sights(
            hull,
            root.scale.map(f32::from_bits),
            point,
            pose.rotation,
            pitch,
        )
        .unwrap()
    };
    let selected = project((!automatic).then_some(pitch));
    let alternate = project(automatic.then_some(pitch));
    let actual = app
        .sample_cockpit_sights(engine, frame, cockpit)
        .expect("live camera sights");
    assert_eq!(actual, selected, "clock={clock} automatic={automatic}");
    let sights = actual.try_view_input().unwrap();
    let other = alternate.try_view_input().unwrap();
    let distinguishes_modes = [0, 1, 2, 4, 5, 6, 8, 9, 10]
        .into_iter()
        .any(|index| (sights[index] - other[index]).abs() > 1e-5);
    let sights_forward = [sights[0], sights[4], sights[8]];
    assert_eq!(app.player_aim_direction, Some(sights_forward));
    let [yaw, view_pitch] = frame.player_view_offset_bits.map(f32::from_bits);
    let published = selected
        .with_cockpit_yaw(yaw)
        .and_then(|camera| camera.with_cockpit_pitch(view_pitch))
        .unwrap();
    assert_eq!(app.view_camera.raw_sample.unwrap().0, published);
    assert_eq!(
        app.view_camera.cockpit_projection.unwrap().object,
        cockpit.handle
    );
    CameraSample {
        clock,
        hull_orientation: root.orientation,
        mount: mount.map(|pose| (pose.translation, pose.rotation)),
        node_translation: node.translation,
        node_rotation: node.rotation,
        pitch_bits: frame.player_pitch_bits,
        view_offset_bits: frame.player_view_offset_bits,
        automatic,
        distinguishes_modes,
        sights_forward,
        view_forward: app.view_camera.forward,
        aim_direction: app.player_aim_direction,
    }
}

fn install_cockpit_scene(
    app: &mut StaticVulkanApp,
    root: &Path,
    engine: &Engine,
    cockpit: StartingCockpit,
) {
    let assets = loaded_mission_assets(engine).unwrap();
    let drafts = loaded_mission_object_drafts(engine).unwrap();
    let draft = &drafts[cockpit.object_index];
    let mut builder = object_render::ObjectRenderBuilder::new(
        root,
        &mut app.mesh,
        &mut app.materials,
        &mut app.material_animations,
        0,
        false,
    );
    builder
        .append(
            root,
            assets,
            cockpit.object_index,
            cockpit.object_index,
            draft,
            None,
            None,
            true,
            Some(cockpit),
            false,
        )
        .expect("prepare the actual cockpit component tree");
    let mut parts = builder.into_parts();
    let index = cockpit.object_index;
    app.component_pose_buffers.resize_with(index + 1, Vec::new);
    app.component_pose_buffers[index] = parts.component_pose_buffers_by_object.pop().unwrap();
    app.component_mount_poses.resize_with(index + 1, Vec::new);
    app.component_mount_poses[index] = parts.component_mount_poses_by_object.pop().unwrap();
    app.dynamic_component_geometry
        .resize_with(index + 1, Vec::new);
    app.dynamic_component_geometry[index] =
        parts.dynamic_component_geometry_by_object.pop().unwrap();
    app.control_animation_instances
        .resize_with(index + 1, Vec::new);
    app.control_animation_instances[index] =
        parts.control_animation_instances_by_object.pop().unwrap();
    app.mission_render_roots.resize_with(index + 1, || None);
    let placement = LivePlacement {
        transform: LegacyIron3dEulerTransform {
            translation: draft.position,
            orientation_radians: draft.orientation_raw,
        },
        scale: draft.scale,
    };
    app.mission_render_roots[index] = Some(MissionRenderRoot {
        handle: cockpit.handle,
        initial: placement,
        rendered: placement,
    });
    app.cockpit = Some(cockpit);
}

fn scene_step(app: &mut StaticVulkanApp, clock: u32, mouse: [f32; 2], shift: bool) {
    app.player_mouse = mouse;
    if shift {
        app.pressed_keys.insert(KeyCode::ShiftLeft);
    } else {
        app.pressed_keys.remove(&KeyCode::ShiftLeft);
    }
    app.prepare_scene_update(
        FrameClockSample {
            id: SceneSampleId::Live(u64::from(clock)),
            time_ms: clock,
            delta_seconds: 0.016,
        },
        [800.0, 600.0],
    )
    .unwrap();
    app.record_presented_scene_frame();
}

fn game_root() -> PathBuf {
    std::env::var_os("FPARKAN_GAME_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}

fn exercise_manual_and_shift(app: &mut StaticVulkanApp, cockpit: StartingCockpit) {
    scene_step(app, 0, [0.0; 2], false);
    let before = sample(app, cockpit, 0);
    assert!(!before.automatic);
    scene_step(app, 16, [0.0, -100.0], false);
    let manual = sample(app, cockpit, 16);
    assert!(!manual.automatic);
    assert_ne!(
        before.pitch_bits, manual.pitch_bits,
        "{before:?} -> {manual:?}"
    );
    scene_step(app, 32, [100.0, -40.0], true);
    let shifted = sample(app, cockpit, 32);
    assert_eq!(
        manual.pitch_bits, shifted.pitch_bits,
        "{manual:?} -> {shifted:?}"
    );
    assert_ne!(
        manual.view_offset_bits, shifted.view_offset_bits,
        "{manual:?} -> {shifted:?}"
    );
    scene_step(app, 48, [0.0; 2], false);
    let released = sample(app, cockpit, 48);
    eprintln!("Rust cockpit samples {before:?} {manual:?} {shifted:?} {released:?}");
    assert!(
        before.distinguishes_modes || manual.distinguishes_modes || shifted.distinguishes_modes
            || released.distinguishes_modes,
        "live inputs do not distinguish manual and automatic sights: {before:?} {manual:?} {shifted:?} {released:?}"
    );
    // A live sample may retain the same camera-node orientation throughout.
    // Record that boundary without claiming that node rotation was exercised.
    let rotation = |sample: &CameraSample| {
        sample
            .mount
            .map_or(sample.node_rotation, |(_, mount_rotation)| {
                multiply_unit_quaternions(mount_rotation, sample.node_rotation)
            })
    };
    let changed = |a, b| {
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .into_iter()
            .any(|axis| {
                let a = rotate_unit_vector(axis, a);
                let b = rotate_unit_vector(axis, b);
                a.into_iter().zip(b).any(|(x, y)| (x - y).abs() > 1e-5)
            })
    };
    let initial_rotation = rotation(&before);
    let first_rotated_clock = [&manual, &shifted, &released]
        .into_iter()
        .find(|sample| changed(initial_rotation, rotation(sample)))
        .map(|sample| sample.clock);
    eprintln!(
        "Rust live camera node rotation first_changed_clock={first_rotated_clock:?}; None means rotation was not exercised by this input"
    );
}

#[test]
#[ignore = "requires installed GOG resources; set FPARKAN_GAME_ROOT"]
fn licensed_hero_camera_manual_pitch_and_shift_through_scene() {
    let root = game_root();
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(
        root.clone(),
    ))))
    .unwrap();
    load_mission_with_init_stubs(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.02/data.tma".into(),
            mode: MissionMode::SingleMission,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
    )
    .unwrap();
    let cockpit = starting_cockpit(&engine).unwrap();
    let (mut app, _) = crate::tests::clock_test_app(None);
    install_cockpit_scene(&mut app, &root, &engine, cockpit);
    app.mission_engine = Some(engine);
    exercise_manual_and_shift(&mut app, cockpit);
}

#[test]
#[ignore = "requires installed GOG resources; set FPARKAN_GAME_ROOT"]
fn licensed_remote_warbot_manual_and_automatic_camera_through_scene() {
    let root = game_root();
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(
        root.clone(),
    ))))
    .unwrap();
    fparkan_runtime::load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Single.01/data.tma".into(),
            mode: MissionMode::SingleMission,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .unwrap();
    let hero = starting_cockpit(&engine).unwrap();
    let target = fparkan_runtime::strategic_roster::warbot_rows(&engine, hero)
        .into_iter()
        .find(|row| {
            row.selectable
                && fparkan_runtime::can_control_warbot_remotely(&engine, hero, row.handle)
        })
        .expect("a controllable stock warbot")
        .handle;
    assert!(fparkan_runtime::strategic_orders::stand(
        &mut engine,
        hero,
        target
    ));
    let cockpit = fparkan_runtime::control_warbot_remotely(
        &mut engine,
        hero,
        target,
        fparkan_runtime::RemoteWarbotControl::Manual,
    )
    .unwrap()
    .expect("enter the stock warbot");
    let (mut app, _) = crate::tests::clock_test_app(None);
    install_cockpit_scene(&mut app, &root, &engine, cockpit);
    app.mission_engine = Some(engine);
    exercise_manual_and_shift(&mut app, cockpit);
    app.cycle_cockpit_control();
    assert!(app.uses_automatic_weapons());
    assert_eq!(
        fparkan_runtime::warbot_control_mode(app.mission_engine.as_ref().unwrap()),
        Some(fparkan_runtime::RemoteWarbotControl::AutoGunner)
    );
    scene_step(&mut app, 64, [0.0, -100.0], false);
    let automatic = sample(&app, cockpit, 64);
    assert!(automatic.automatic);
    scene_step(&mut app, 80, [100.0, -40.0], true);
    let shifted = sample(&app, cockpit, 80);
    assert!(shifted.automatic);
    assert!(
        automatic.distinguishes_modes || shifted.distinguishes_modes,
        "{automatic:?} {shifted:?}"
    );
    assert_eq!(automatic.pitch_bits, shifted.pitch_bits);
    assert_ne!(automatic.view_offset_bits, shifted.view_offset_bits);
    eprintln!("Rust automatic cockpit samples {automatic:?} {shifted:?}");
}
