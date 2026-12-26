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
    use super::flags::{LoadedManualFlagHost, ManualWeaponFlagError};
    use crate::control::device_mode::DeviceModeFields;
    use crate::control::{category_word, device_category, device_count};
    use crate::wizard::manual_policy::{set_manual_policy, ManualPolicyHost, WizardPolicyState};
    use crate::{
        create, load_gameplay_mission, loaded_mission_control_device_tables,
        loaded_mission_object_drafts, starting_cockpit, EngineServices, MissionMode,
        MissionRequest, MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use fparkan_world::manual_flags::{
        manual_row_flags_f000, set_manual_row_flags_ed20, ManualFlagError, ManualFlagState,
    };
    use std::sync::Arc;

    struct PolicyHost<'a> {
        man: &'a mut ManualFlagState,
        control: LoadedManualFlagHost<'a>,
        writes: Vec<(u32, u32)>,
    }

    impl ManualPolicyHost for PolicyHost<'_> {
        type Error = ManualFlagError<ManualWeaponFlagError>;

        fn has_provider(&self) -> bool {
            false
        }

        fn has_manual(&self) -> bool {
            true
        }

        fn set_provider(
            &mut self,
            _state: &mut WizardPolicyState,
            _row: u32,
            _flags: u32,
        ) -> Result<(), Self::Error> {
            panic!("the isolated MAN publication has no provider")
        }

        fn set_manual(
            &mut self,
            _state: &mut WizardPolicyState,
            row: u32,
            flags: u32,
        ) -> Result<(), Self::Error> {
            self.writes.push((row, flags));
            set_manual_row_flags_ed20(self.man, row, flags, &mut self.control)
        }

        fn device_count(&mut self, _state: &mut WizardPolicyState) -> Result<u32, Self::Error> {
            Ok(device_count(self.control.devices().unwrap()))
        }

        fn category(
            &mut self,
            _state: &mut WizardPolicyState,
            row: u32,
        ) -> Result<u32, Self::Error> {
            Ok(
                device_category(self.control.devices().unwrap(), row, category_word)
                    .expect("known current hero descriptor category"),
            )
        }

        fn reset_motion(&mut self, _state: &mut WizardPolicyState) -> Result<(), Self::Error> {
            panic!("the isolated MAN publication does not activate behavior 1")
        }
    }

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
    let owner_kind = loaded_mission_object_drafts(&engine).unwrap()[hero.object_index]
        .unit_dat_header_flags
        .expect("ArealMap+0x1559c passes this root class to Behavior+0x8730");
    assert_eq!(owner_kind, 0x0102_0000);
    let table = &loaded_mission_control_device_tables(&engine).unwrap()[hero.object_index];
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("hero physical Control table unavailable");
    };
    let initial_ammo = [Some(500), Some(150), None, Some(4)];
    let turret = devices
        .iter()
        .position(|device| device.descriptor.tag == 1)
        .expect("a physical turret row in the hero table");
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
        weapons
            .iter()
            .map(|&index| devices[index].weapon_profile_fc)
            .collect::<Vec<_>>(),
        [Some(4), Some(0x10), Some(4), Some(0x10)],
        "physical weapon profile words must come from the resolved BULL roots"
    );
    assert_eq!(
        pairs
            .iter()
            .map(|&index| devices[index].descriptor.fixed_words[1])
            .collect::<Vec<_>>(),
        [12, 8, 19, 15]
    );
    let device_count = devices.len();
    let mut man = ManualFlagState {
        rows: [[0; 4]; 0x46],
        owner_pose_words: [0; 2],
        owner_pose_bytes: [0; 2],
        owner_pose_reference: 0,
        device_pose_pending: 0,
    };
    let mut wizard = WizardPolicyState {
        words: [0; 8],
        word_50: 0,
        motion_track: u32::MAX,
        enabled_mirror: 0,
        gate: 0,
        mode_mirror: 0,
        behavior: 0,
    };
    let mut stack = X87Stack::EMPTY;
    // Control+0x6bf0 constructs the owner subobject at +0x1b4 through
    // Control+0x14260. This sets the accumulator at owner +0x1ec to 0.5.
    let mut owner_phase_accumulator = 0x3f00_0000;
    let mut errno = 0;
    let table = loaded_device_table_mut(&mut engine, hero.handle).unwrap();
    let expected_published_rows: Vec<_> = std::iter::once(u32::MAX)
        .chain((0..device_count as u32).rev())
        .collect();
    let publish = |table: &mut MissionControlDeviceTableState,
                   man: &mut ManualFlagState,
                   stack: &mut X87Stack,
                   wizard: &mut WizardPolicyState,
                   owner_phase_accumulator: &mut u32,
                   errno: &mut u32| {
        let mut host = PolicyHost {
            man,
            control: LoadedManualFlagHost::from_table(
                table,
                stack,
                Some(owner_kind),
                owner_phase_accumulator,
                errno,
            )
            .unwrap(),
            writes: Vec::new(),
        };
        set_manual_policy(wizard, &mut host, 0x20, 3).unwrap();
        assert_eq!(
            host.writes.iter().map(|&(row, _)| row).collect::<Vec<_>>(),
            expected_published_rows
        );
        assert_eq!(host.writes[0], (u32::MAX, 0));
        assert_eq!(
            weapons
                .iter()
                .map(|&row| manual_row_flags_f000(&host.man.rows, row as u32))
                .collect::<Vec<_>>(),
            [Some(7), Some(3), Some(7), Some(3)]
        );
        assert_eq!(
            pairs
                .iter()
                .map(|&row| host.control.devices().unwrap()[row].native_word_50_bits)
                .collect::<Vec<_>>(),
            [Some(0x21), Some(0x22), Some(0x21), Some(0x22)]
        );
        let turret = &host.control.devices().unwrap()[turret];
        let Some(DeviceModeFields::Turret(fields)) = turret.device_mode_fields else {
            panic!("native turret state available on the resolved factory-1 row");
        };
        assert_eq!(turret.native_word_50_bits, Some(0x200));
        assert_eq!(fields.raw, [0x3f00_0000, 0x3f00_0000, 0]);
        assert_eq!(turret.timeline_schedule.ready, 0);
        assert_eq!(fields.aim.ec, 3);
        assert_eq!(fields.aim.f0, 0);
    };
    publish(
        table,
        &mut man,
        &mut stack,
        &mut wizard,
        &mut owner_phase_accumulator,
        &mut errno,
    );
    // World3D+0xb270 initially sets the owner selection gate at +0x30.
    let mut host = LoadedManualWeaponHost::from_table(table, &mut man.rows, 1, &mut stack).unwrap();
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
        [Some(0x21), Some(1), Some(0x21), Some(0x22)]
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

    publish(
        table,
        &mut man,
        &mut stack,
        &mut wizard,
        &mut owner_phase_accumulator,
        &mut errno,
    );
    assert_eq!(owner_phase_accumulator, 0x3f00_0000);
    assert_eq!(errno, 0);
}
