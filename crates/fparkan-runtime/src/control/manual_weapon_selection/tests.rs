use super::*;
use crate::tests::{
    synthetic_control_device_table_with_providers, synthetic_effective_control_device,
};
use crate::MissionControlNodeProviderTableStatus;
use fparkan_world::manual_weapon::{apply_manual_weapon_action, ManualWeaponAction};

#[test]
fn manual_lookup_uses_current_tags_and_dispatches_the_physical_factories() {
    let devices = [(1, 18), (2, 2), (24, 24), (24, 2), (2, 24)].map(|(factory, descriptor)| {
        synthetic_effective_control_device(factory, descriptor, 0, None, None)
    });
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::from(devices)),
        MissionControlNodeProviderTableStatus::Available(Vec::new()),
    );
    let mut rows = [[0, 0, 0, 0]; 5];
    rows[1] = [0, 1, 1, 0];
    rows[3] = [0, 1, 0, 0];
    let mut stack = X87Stack::EMPTY;
    let mut host = LoadedManualWeaponHost {
        table: &mut table,
        rows: &mut rows,
        owner_permitted: true,
        stack: &mut stack,
    };

    let mut active = 1;
    apply_manual_weapon_action(&mut active, 0, 2, ManualWeaponAction::Select, &mut host).unwrap();
    assert_eq!(active, 0);
    assert_eq!(host.rows[3][2], 1);
    let devices = host.devices().unwrap();
    assert_eq!(devices[1].native_word_50_bits, Some(0));
    assert_eq!(devices[2].native_word_50_bits, Some(5));
    assert_eq!(devices[3].native_word_50_bits, Some(0x1000));
    assert_eq!(devices[4].native_word_50_bits, Some(1));

    active = 1;
    apply_manual_weapon_action(
        &mut active,
        0,
        0,
        ManualWeaponAction::Mode(0x100),
        &mut host,
    )
    .unwrap();
    let devices = host.devices().unwrap();
    assert_eq!(devices[1].native_word_50_bits, Some(0x100));
    assert_eq!(devices[2].native_word_50_bits, Some(5));
    assert_eq!(devices[3].native_word_50_bits, Some(0x100));
    assert_eq!(devices[4].native_word_50_bits, Some(1));
}

#[test]
#[ignore = "requires licensed Firing Range mission"]
fn licensed_manual_weapon_host_applies_actions_to_the_hero_table() {
    use crate::{
        create, load_gameplay_mission, loaded_mission_control_device_tables, starting_cockpit,
        EngineServices, MissionMode, MissionRequest, MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;

    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").unwrap();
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
    let table = &loaded_mission_control_device_tables(&engine).unwrap()[hero.object_index];
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("hero physical Control table unavailable");
    };
    let initial_ammo = [Some(500), Some(150), None, Some(4)];
    let weapons: Vec<_> = devices
        .iter()
        .enumerate()
        .filter_map(|(index, device)| (device.descriptor.tag == 2).then_some(index))
        .collect();
    let pairs: Vec<_> = devices
        .iter()
        .enumerate()
        .filter_map(|(index, device)| (device.descriptor.tag == 24).then_some(index))
        .collect();
    assert_eq!(
        weapons
            .iter()
            .map(|&index| devices[index].descriptor.fixed_words[1])
            .collect::<Vec<_>>(),
        [13, 9, 22, 17]
    );
    assert_eq!(
        pairs
            .iter()
            .map(|&index| devices[index].descriptor.fixed_words[1])
            .collect::<Vec<_>>(),
        [12, 8, 19, 15]
    );
    let mut rows = vec![[0; 4]; devices.len()];
    for &index in &weapons {
        rows[index][1] = 1;
    }
    rows[weapons[0]][2] = 1;
    rows[weapons[2]][2] = 1;

    let mut stack = X87Stack::EMPTY;
    let mut host =
        LoadedManualWeaponHost::new(&mut engine, hero.handle, &mut rows, 1, &mut stack).unwrap();
    let mut active = 1;
    apply_manual_weapon_action(&mut active, 0, 2, ManualWeaponAction::Select, &mut host).unwrap();
    assert_eq!(active, 0);
    assert_eq!(
        weapons
            .iter()
            .map(|&index| host.rows[index][2])
            .collect::<Vec<_>>(),
        [1, 1, 1, 0]
    );
    assert_eq!(
        host.devices().unwrap()[pairs[1]].native_word_50_bits,
        Some(1)
    );

    active = 1;
    apply_manual_weapon_action(
        &mut active,
        0,
        -1,
        ManualWeaponAction::Mode(0x100),
        &mut host,
    )
    .unwrap();
    let devices = host.devices().unwrap();
    assert_eq!(
        weapons
            .iter()
            .map(|&index| devices[index].native_word_50_bits)
            .collect::<Vec<_>>(),
        [Some(0x100), Some(0x100), Some(0x100), Some(0)]
    );
    assert_eq!(
        pairs
            .iter()
            .map(|&index| devices[index].native_word_50_bits)
            .collect::<Vec<_>>(),
        [Some(0x21), Some(1), Some(0x21), Some(0x21)]
    );
    assert_eq!(
        weapons
            .iter()
            .map(|&index| devices[index].weapon_rounds())
            .collect::<Vec<_>>(),
        initial_ammo
    );

    active = 1;
    apply_manual_weapon_action(&mut active, 0, -1, ManualWeaponAction::Mode(0), &mut host).unwrap();
    let devices = host.devices().unwrap();
    assert_eq!(
        weapons
            .iter()
            .map(|&index| devices[index].native_word_50_bits)
            .collect::<Vec<_>>(),
        [Some(0); 4]
    );
    assert_eq!(
        weapons
            .iter()
            .map(|&index| devices[index].weapon_rounds())
            .collect::<Vec<_>>(),
        initial_ammo
    );
}
