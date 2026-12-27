use super::{binding::bind_table_turret_27170, host::send_loaded_target, TargetDeviceState};
use crate::control::device_mode::{
    loaded::{loaded_device_table_mut, set_table_device_mode},
    DeviceModeFields,
};
use crate::{
    tests::{synthetic_control_device_table_with_providers, synthetic_effective_control_device},
    MissionControlDeviceTableStatus, MissionControlNodeProviderTableStatus,
};
use fparkan_x87::X87Stack;

mod weapon_motion;

#[test]
fn factory30_has_physical_activation_fields_without_a_selector_600_writer() {
    let mut fields = DeviceModeFields::for_factory(30).unwrap();
    let initial = DeviceModeFields::for_factory(2).unwrap();
    assert_eq!(fields, initial);
    let mut mode = Some(0);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        fields.set_mode_600(30, 13, Some(&[0; 16]), &mut mode, 0x100, &mut stack),
        Err(crate::ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 30 }),
    );
    assert_eq!(fields, initial);
    assert_eq!(mode, Some(0));
    assert_eq!(stack, X87Stack::EMPTY);
}

#[test]
fn secondary_cache_keeps_the_appended_physical_instance_after_into() {
    let mut devices = vec![
        synthetic_effective_control_device(17, 17, 0, None, None),
        synthetic_effective_control_device(17, 17, 0, None, None),
        synthetic_effective_control_device(2, 17, 0, None, None),
    ];
    devices[1].descriptor.tag = 2;
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(devices),
        MissionControlNodeProviderTableStatus::Available(Vec::new()),
    );
    let mut stack = X87Stack::EMPTY;
    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        panic!("test table is available");
    };
    table
        .timeline
        .finish_component_8b10(0, 0, &mut devices[..1], &mut stack);
    assert_eq!(
        super::host::send_table_target(&mut table, u32::MAX, [23, u32::MAX], &mut stack),
        Ok(Some(0))
    );
    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        panic!("test table is available");
    };
    table
        .timeline
        .finish_component_8b10(0, 1, devices, &mut stack);
    assert_eq!(
        super::host::send_table_target(&mut table, 500, [42, 8], &mut stack),
        Ok(Some(1))
    );
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("test table is available")
    };
    assert_eq!(
        devices[0].target,
        Some(TargetDeviceState::Secondary {
            pair: [23, u32::MAX]
        })
    );
    assert_eq!(
        devices[1].target,
        Some(TargetDeviceState::Secondary { pair: [42, 8] })
    );
    assert!(matches!(
        devices[2].target,
        Some(TargetDeviceState::Auxiliary(_))
    ));
}

#[test]
#[ignore = "requires licensed AutoDemo mission resources"]
fn autodemo_target_replay_updates_the_loaded_physical_turret_and_its_children() {
    use crate::control::manual_weapon_selection::flags::LoadedManualFlagHost;
    use crate::iron3d::aim_target::loaded::{
        publish_loaded_aim_target, ActiveAimManual, LoadedAimRows,
    };
    use crate::{
        create, load_gameplay_mission, mission_object_handle, EngineServices, MissionMode,
        MissionRequest, MissionStartupInput, OriginalObjectId,
    };
    use fparkan_vfs::DirectoryVfs;
    use fparkan_world::manual_flags::{
        manual_row_flags_f000, set_manual_row_flags_ed20, ManualFlagState,
    };
    use std::num::NonZeroU32;
    use std::sync::Arc;

    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("GOG root");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .unwrap();
    let owner = mission_object_handle(&engine, OriginalObjectId(3)).unwrap();
    let mut stack = X87Stack::EMPTY;
    let table = loaded_device_table_mut(&mut engine, owner).unwrap();
    assert_eq!(table.timeline.physical_turret_5c8(), Some(6));
    bind_table_turret_27170(table, 6, [0x3f80_0000; 3], &mut stack).unwrap();
    set_table_device_mode(table, 6, 0x400, &mut stack).unwrap();

    // Native `warbot-turret/turret-target-20261226-084023-397/window-native.log`.
    let pair = [0x1400_0008, 0x12];
    send_loaded_target(&mut engine, owner, 6, pair, &mut stack).unwrap();

    let table = loaded_device_table_mut(&mut engine, owner).unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        panic!("AutoDemo table must be available")
    };
    let Some(TargetDeviceState::Turret(turret)) = &devices[6].target else {
        panic!("missing turret")
    };
    assert_eq!(turret.current, pair);
    assert_eq!(turret.published, pair);
    assert_eq!(
        turret.children().unwrap().primary(),
        [Some(10), Some(11), Some(12)]
    );
    assert_eq!(turret.children().unwrap().secondary(), [None, None, None]);
    let Some(DeviceModeFields::Turret(mode)) = devices[6].device_mode_fields else {
        panic!("missing turret mode")
    };
    assert_eq!(mode.flags, 0x0015_0000);
    assert_eq!(mode.aim.ec, 3);
    assert_eq!(mode.aim.f0, 0);
    assert_eq!(devices[6].timeline_schedule.ready, 0);

    for ordinal in [10, 11, 12] {
        let child = &mut devices[ordinal];
        let Some(TargetDeviceState::Auxiliary(fields)) = &child.target else {
            panic!("missing child {ordinal}")
        };
        assert_eq!(fields.pair, pair);
        assert_eq!([fields.cpt_b, fields.cpt_a], [15, 12]);
        let Some(DeviceModeFields::Weapon(mode)) = &mut child.device_mode_fields else {
            panic!("missing activation {ordinal}")
        };
        assert_eq!(mode.activation_state, 2);
        assert_eq!(mode.prime_value_bits, child.coefficient_bits.unwrap()[9]);
        assert_eq!(mode.step_word, 0);
        mode.step_word = ordinal as u32;
    }

    send_loaded_target(&mut engine, owner, u32::MAX, pair, &mut stack).unwrap();
    let table = loaded_device_table_mut(&mut engine, owner).unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("AutoDemo table must remain available")
    };
    for ordinal in [10, 11, 12] {
        let Some(DeviceModeFields::Weapon(mode)) = devices[ordinal].device_mode_fields else {
            panic!("missing activation {ordinal}")
        };
        assert_eq!(mode.step_word, ordinal as u32);
    }

    let rows = LoadedAimRows::for_vehicle(&engine, owner).unwrap();
    assert!(rows
        .rows()
        .iter()
        .any(|row| row.turret_row == 6 && row.weapon_row != 6));
    let mut manual = ManualFlagState {
        rows: [[0; 4]; 0x46],
        owner_pose_words: [0; 2],
        owner_pose_bytes: [0; 2],
        owner_pose_reference: 0,
        device_pose_pending: 0,
    };
    let raw_id = NonZeroU32::new(pair[0]);
    let logical_count = rows.rows().len() as u32;
    assert_eq!(
        publish_loaded_aim_target(
            &mut engine,
            &rows,
            ActiveAimManual {
                owner,
                flags: &manual
            },
            raw_id,
            &mut stack
        ),
        Ok(logical_count)
    );
    let table = loaded_device_table_mut(&mut engine, owner).unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("AutoDemo table must remain available")
    };
    let Some(TargetDeviceState::Turret(turret)) = &devices[6].target else {
        panic!("missing turret")
    };
    assert_eq!(turret.current, pair);

    let mut accumulator = 0x3f00_0000;
    let mut errno = 0;
    let mut manual_host =
        LoadedManualFlagHost::from_table(table, &mut stack, None, &mut accumulator, &mut errno)
            .unwrap();
    set_manual_row_flags_ed20(&mut manual, 6, 1, &mut manual_host).unwrap();
    assert_eq!(manual_row_flags_f000(&manual.rows, 6), Some(1));
    assert!(rows
        .rows()
        .iter()
        .all(|row| manual_row_flags_f000(&manual.rows, row.weapon_row) == Some(0)));
    assert_eq!(
        publish_loaded_aim_target(
            &mut engine,
            &rows,
            ActiveAimManual {
                owner,
                flags: &manual
            },
            raw_id,
            &mut stack
        ),
        Ok(logical_count)
    );
    let table = loaded_device_table_mut(&mut engine, owner).unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("AutoDemo table must remain available")
    };
    let Some(TargetDeviceState::Turret(turret)) = &devices[6].target else {
        panic!("missing turret")
    };
    assert_eq!(turret.current, [pair[0], 0]);
    assert_eq!(turret.published, [pair[0], 0]);

    assert_eq!(
        publish_loaded_aim_target(
            &mut engine,
            &rows,
            ActiveAimManual {
                owner,
                flags: &manual
            },
            None,
            &mut stack
        ),
        Ok(logical_count)
    );
    let table = loaded_device_table_mut(&mut engine, owner).unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("AutoDemo table must remain available")
    };
    let Some(TargetDeviceState::Turret(turret)) = &devices[6].target else {
        panic!("missing turret")
    };
    assert_eq!(turret.current, [0, 0]);
    assert_eq!(turret.published, [0, 0]);
}
