use super::*;
use crate::control::device_mode::{
    loaded::set_table_camera_phase, loaded::set_table_device_mode, DeviceModeFields,
};
use crate::tests::{
    synthetic_component_control, synthetic_control_device_table_with_providers,
    synthetic_control_record,
};
use crate::{
    append_effective_control_device, apply_effective_control_override,
    MissionControlDeviceTableStatus, MissionControlNodeProviderTableStatus,
};
use fparkan_assets::PreparedControlEffectSection;
use fparkan_x87::X87Stack;

#[test]
fn camera_constructor_and_plain_modes_share_the_loaded_physical_row() {
    let mut stack = X87Stack::EMPTY;
    let mut devices = Vec::new();
    let source = synthetic_component_control(
        0,
        vec![synthetic_control_record(4, 11, 0, None)],
        PreparedControlEffectSection::Parsed(Vec::new()),
    );
    let descriptor = &source.typed_records[0];
    append_effective_control_device(
        &mut devices,
        0,
        descriptor.fixed_words[1],
        0,
        0,
        &source,
        descriptor,
        &mut crate::control::timeline::isolated_reader(&mut stack),
    )
    .unwrap();
    assert_eq!(devices[0].factory_tag, 4);
    assert_eq!(devices[0].native_word_50_bits, Some(0x200));
    assert_eq!(
        devices[0].device_mode_fields,
        Some(DeviceModeFields::Camera(CameraModeFields::default()))
    );
    assert_eq!(devices[0].timeline_schedule.ready, 1);
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(devices),
        MissionControlNodeProviderTableStatus::Available(Vec::new()),
    );
    assert_eq!(
        set_table_device_mode(&mut table, 0, 0x200, &mut stack),
        Ok(0x201)
    );
    assert_eq!(
        set_table_device_mode(&mut table, 0, 0x100, &mut stack),
        Ok(0x10001)
    );
    assert_eq!(
        set_table_device_mode(&mut table, 0, 0x100, &mut stack),
        Ok(0x101)
    );
    let mut errno = 0;
    set_table_camera_phase(
        &mut table,
        0,
        [0x3f40_0000, 0x3f00_0000, 0],
        &mut stack,
        &mut errno,
    )
    .unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        panic!()
    };
    let Some(DeviceModeFields::Camera(camera)) = &mut devices[0].device_mode_fields else {
        panic!()
    };
    assert_eq!(camera.flags, 0x10000);
    assert_eq!(camera.phase, [0x3f40_0000, 0x3f00_0000, 0]);
    assert_eq!(devices[0].timeline_schedule.ready, 0);
    devices[0].timeline_schedule.ready = 1;
    set_table_camera_phase(
        &mut table,
        0,
        [0x3f40_0000, 0x3f00_0000, 0],
        &mut stack,
        &mut errno,
    )
    .unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        panic!()
    };
    assert_eq!(devices[0].timeline_schedule.ready, 1);
    let before = devices[0].device_mode_fields;
    let replacement = synthetic_component_control(
        1,
        vec![synthetic_control_record(24, 8, 0, Some(5))],
        PreparedControlEffectSection::Parsed(Vec::new()),
    );
    apply_effective_control_override(
        &mut devices[0],
        None,
        &replacement.typed_records[0],
        1,
        0,
        &replacement,
        &mut crate::control::timeline::isolated_reader(&mut stack),
    )
    .unwrap();
    assert_eq!(devices[0].device_mode_fields, before);
    assert_eq!(devices[0].factory_tag, 4);
    assert_eq!(
        set_table_camera_phase(&mut table, 0, [0; 3], &mut stack, &mut errno),
        Err(ControlResourceAccessError::UnsupportedCurrentTag { tag: 24 })
    );
}

#[test]
fn camera_flag_commands_observe_wrapper_and_suspension() {
    let mut stack = X87Stack::EMPTY;
    let mut devices = Vec::new();
    let source = synthetic_component_control(
        0,
        vec![synthetic_control_record(4, 11, 0, None)],
        PreparedControlEffectSection::Parsed(Vec::new()),
    );
    let descriptor = &source.typed_records[0];
    append_effective_control_device(
        &mut devices,
        0,
        descriptor.fixed_words[1],
        0,
        0,
        &source,
        descriptor,
        &mut crate::control::timeline::isolated_reader(&mut stack),
    )
    .unwrap();
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(devices),
        MissionControlNodeProviderTableStatus::Available(Vec::new()),
    );
    assert_eq!(
        set_table_device_mode(&mut table, 0, 0x1000, &mut stack),
        Ok(1)
    );
    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        panic!()
    };
    let Some(DeviceModeFields::Camera(camera)) = &mut devices[0].device_mode_fields else {
        panic!()
    };
    camera.wrapper = Some(fparkan_x87::control::camera::receiver::CameraWrapper(
        0xaabb_ccdd,
    ));
    let before = devices[0].device_mode_fields;
    assert_eq!(
        set_table_device_mode(&mut table, 0, 0x1000, &mut stack),
        Err(ControlResourceAccessError::UnsupportedField {
            factory_tag: 4,
            field: "registered camera flag command (Control+0x23a00)",
        })
    );
    table.node_provider_distribution_suspended = true;
    assert_eq!(
        set_table_device_mode(&mut table, 0, 0x1000, &mut stack),
        Ok(0xaabb_cc01)
    );
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!()
    };
    assert_eq!(devices[0].device_mode_fields, before);
    assert_eq!(devices[0].native_word_50_bits, Some(0x200));
}

#[test]
#[ignore = "requires licensed GOG corpus"]
fn licensed_hero_camera_uses_the_loaded_physical_factory() {
    use crate::control::device_mode::{set_loaded_camera_phase, set_loaded_device_mode};
    use crate::{
        create, load_gameplay_mission, loaded_mission_control_device_tables, starting_cockpit,
        EngineServices, MissionMode, MissionRequest, MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;

    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".into(),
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
    let camera_index = {
        let camera = hero.camera_device(&engine).expect("loaded tag-4 camera");
        assert_eq!(camera.factory_tag, 4);
        assert_eq!(camera.descriptor.tag, 4);
        assert_eq!(
            camera.device_mode_fields,
            Some(DeviceModeFields::Camera(CameraModeFields::default()))
        );
        let table = loaded_mission_control_device_tables(&engine)
            .unwrap()
            .iter()
            .find(|table| table.handle == hero.handle)
            .unwrap();
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            panic!()
        };
        devices
            .iter()
            .position(|row| std::ptr::eq(row, camera))
            .unwrap()
    };
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    set_loaded_camera_phase(
        &mut engine,
        hero.handle,
        camera_index,
        [0x3f40_0000, 0x3f00_0000, 0x3f00_0000],
        &mut stack,
        &mut errno,
    )
    .unwrap();
    let camera = hero.camera_device(&engine).unwrap();
    let Some(DeviceModeFields::Camera(fields)) = camera.device_mode_fields else {
        panic!()
    };
    assert_eq!(fields.phase, [0x3f40_0000, 0x3f00_0000, 0x3f00_0000]);
    let previous_mode = camera.native_word_50_bits.unwrap();
    let expected = if previous_mode == 0x100 {
        0x101
    } else {
        0x10001
    };
    assert_eq!(
        set_loaded_device_mode(&mut engine, hero.handle, camera_index, 0x100, &mut stack),
        Ok(expected)
    );
    let camera = hero.camera_device(&engine).unwrap();
    assert_eq!(camera.native_word_50_bits, Some(0x100));
    let Some(DeviceModeFields::Camera(fields)) = camera.device_mode_fields else {
        panic!()
    };
    assert_eq!(fields.phase, [0x3f40_0000, 0x3f00_0000, 0x3f00_0000]);
}
