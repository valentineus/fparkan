use super::*;
use crate::control::device_mode::DeviceModeFields;
use crate::control::weapon::{pair_mode::PairModeFields, WeaponModeFields};
use crate::tests::{
    synthetic_component_control, synthetic_control_device_table_with_providers,
    synthetic_control_record,
};
use crate::{
    append_effective_control_device, apply_effective_control_override, apply_factory2_pair_update,
    factory2_pair_from_record, MissionControlNodeProviderTableStatus,
};
use fparkan_assets::PreparedControlEffectSection;

#[test]
fn loaded_table_dispatches_the_physical_families_after_into() {
    let mut stack = X87Stack::EMPTY;
    let mut devices = Vec::new();
    let source = synthetic_component_control(
        0,
        vec![
            synthetic_control_record(2, 13, 500.0_f32.to_bits(), None),
            synthetic_control_record(24, 12, 0, None),
        ],
        PreparedControlEffectSection::Parsed(Vec::new()),
    );
    for (index, descriptor) in source.typed_records.iter().enumerate() {
        append_effective_control_device(
            &mut devices,
            0,
            descriptor.fixed_words[1],
            0,
            index,
            &source,
            descriptor,
            &mut stack,
        )
        .unwrap();
    }
    assert_eq!(devices[0].native_word_50_bits, Some(0));
    assert_eq!(devices[0].weapon_rounds(), Some(500));
    assert_eq!(devices[1].native_word_50_bits, Some(5));
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(devices),
        MissionControlNodeProviderTableStatus::Available(Vec::new()),
    );
    assert_eq!(
        set_table_device_mode(&mut table, 0, 0x100, &mut stack),
        Ok(0x10001)
    );
    assert_eq!(
        set_table_device_mode(&mut table, 1, 2, &mut stack),
        Ok(0x10001)
    );

    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        unreachable!();
    };
    let mut new_weapon = synthetic_control_record(24, 32, (-1.0_f32).to_bits(), None);
    new_weapon.fixed_words[20] = 0x8000_0000;
    new_weapon.fixed_words[27] = u32::from(b'a');
    let new_pair = synthetic_control_record(2, 31, 0, Some(0x21));
    let into = synthetic_component_control(
        1,
        vec![new_weapon, new_pair],
        PreparedControlEffectSection::Parsed(Vec::new()),
    );
    let previous_pair = factory2_pair_from_record(&devices[0].descriptor);
    let Some(DeviceModeFields::Weapon(weapon)) = &mut devices[0].device_mode_fields else {
        unreachable!();
    };
    weapon.step_word = 0x6543_abcd;
    apply_factory2_pair_update(
        &mut devices[0],
        previous_pair,
        &into.typed_records[0],
        &mut |_| panic!("a pair with an empty name cannot resolve a resource"),
    );
    for (device, replacement) in devices.iter_mut().zip(&into.typed_records) {
        apply_effective_control_override(device, replacement, 1, 0, &into, &mut stack).unwrap();
    }
    assert_eq!(devices[0].native_word_50_bits, Some(0x100));
    assert_eq!(devices[0].weapon_rounds(), None);
    assert_eq!(devices[0].factory2_weapon.as_ref().unwrap().rounds, -1);
    assert_eq!(
        devices[0].device_mode_fields,
        Some(DeviceModeFields::Weapon(WeaponModeFields {
            flags: 0x0041_0000,
            activation_state: 2,
            prime_value_bits: 0,
            step_word: 0x6543_abcd,
        }))
    );
    assert_eq!(devices[1].native_word_50_bits, Some(0x21));
    assert_eq!(
        devices[1].device_mode_fields,
        Some(DeviceModeFields::Pair(PairModeFields {
            flags: 0x0001_0000,
            activation_state: 3,
            step_word: 0,
        }))
    );
    let before_guard = table.clone();
    let before_stack = stack;
    assert_eq!(
        set_table_device_mode(&mut table, 2, 0x1000, &mut stack),
        Err(ControlResourceAccessError::DeviceIndexOutOfRange {
            device_index: 2,
            device_count: 2
        })
    );
    assert_eq!(table.status, before_guard.status);
    assert_eq!(stack, before_stack);

    stack.fld_m32(1.0_f32.to_bits());
    assert_eq!(
        set_table_device_mode(&mut table, 0, 0x1000, &mut stack),
        Ok(1)
    );
    assert_eq!(
        set_table_device_mode(&mut table, 1, 0x1000, &mut stack),
        Ok(0x10001)
    );
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        unreachable!();
    };
    assert_eq!(devices[0].native_word_50_bits, Some(0x100));
    assert_eq!(devices[0].factory2_weapon.as_ref().unwrap().rounds, -1);
    assert_eq!(
        devices[0].device_mode_fields,
        Some(DeviceModeFields::Weapon(WeaponModeFields {
            flags: 0x0041_0000,
            activation_state: 2,
            prime_value_bits: 0x8000_0000,
            step_word: 0,
        }))
    );
    assert_eq!(devices[1].native_word_50_bits, Some(0x1000));
    assert_eq!(stack.fstp_m32(), 1.0_f32.to_bits());

    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        unreachable!();
    };
    devices[0].device_mode_fields = None;
    let before_guard = table.status.clone();
    let before_stack = stack;
    assert_eq!(
        set_table_device_mode(&mut table, 0, 0x1000, &mut stack),
        Err(ControlResourceAccessError::UnsupportedField {
            factory_tag: 2,
            field: "device mode state",
        })
    );
    assert_eq!(table.status, before_guard);
    assert_eq!(stack, before_stack);
}

#[test]
#[ignore = "requires licensed Firing Range mission"]
fn licensed_hero_device_modes_use_the_live_physical_rows() {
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
    let MissionControlDeviceTableStatus::Available(rows) = &table.status else {
        panic!("hero's physical Control table unavailable");
    };
    assert_eq!(table.handle, hero.handle);
    let weapon = rows.iter().position(|row| row.descriptor.tag == 2).unwrap();
    let pair = rows
        .iter()
        .position(|row| row.descriptor.tag == 24)
        .unwrap();
    assert_eq!(rows[weapon].descriptor.fixed_words[1], 13);
    assert_eq!(rows[pair].descriptor.fixed_words[1], 12);
    assert_eq!(rows[weapon].weapon_rounds(), Some(500));
    assert_eq!(rows[weapon].native_word_50_bits, Some(0));
    assert_eq!(rows[pair].native_word_50_bits, Some(0x21));

    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        set_loaded_device_mode(&mut engine, hero.handle, pair, 1, &mut stack),
        Ok(0x10001)
    );
    assert_eq!(
        set_loaded_device_mode(&mut engine, hero.handle, weapon, 0x100, &mut stack),
        Ok(0x410001)
    );
    assert_eq!(
        set_loaded_device_mode(&mut engine, hero.handle, weapon, 0x1000, &mut stack),
        Ok(1)
    );
    let table = &loaded_mission_control_device_tables(&engine).unwrap()[hero.object_index];
    let MissionControlDeviceTableStatus::Available(rows) = &table.status else {
        panic!("hero's physical Control table unavailable after requests");
    };
    assert_eq!(rows[weapon].native_word_50_bits, Some(0x100));
    assert_eq!(rows[weapon].weapon_rounds(), Some(500));
    assert_eq!(rows[pair].native_word_50_bits, Some(1));
}
