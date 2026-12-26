use super::super::*;
use crate::control::{
    category_word, device_category, device_count,
    device_mode::{loaded::loaded_device_table_mut, DeviceModeFields},
    manual_weapon_selection::flags::{LoadedManualFlagHost, ManualWeaponFlagError},
};
use crate::wizard::manual_policy::{set_manual_policy, ManualPolicyHost, WizardPolicyState};
use crate::{
    create, load_gameplay_mission, loaded_mission_control_device_tables,
    loaded_mission_object_drafts, starting_cockpit, EngineServices,
    MissionControlDeviceTableStatus, MissionMode, MissionRequest, MissionStartupInput,
};
use fparkan_vfs::DirectoryVfs;
use fparkan_world::{
    manual_axis::{ManualAxisManager, ManualAxisOverride},
    manual_flags::{set_manual_row_flags_ed20, ManualFlagError, ManualFlagState},
    manual_profile::bind_manual_profile_b3e0,
    ManualMouseState,
};
use fparkan_x87::X87Stack;
use std::{convert::Infallible, sync::Arc};

struct PolicyHost<'a> {
    man: &'a mut ManualFlagState,
    control: LoadedManualFlagHost<'a>,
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
        _: &mut WizardPolicyState,
        _: u32,
        _: u32,
    ) -> Result<(), Self::Error> {
        unreachable!("this publication has only the MAN interface")
    }

    fn set_manual(
        &mut self,
        _: &mut WizardPolicyState,
        row: u32,
        flags: u32,
    ) -> Result<(), Self::Error> {
        set_manual_row_flags_ed20(self.man, row, flags, &mut self.control)
    }

    fn device_count(&mut self, _: &mut WizardPolicyState) -> Result<u32, Self::Error> {
        Ok(device_count(self.control.devices().unwrap()))
    }

    fn category(&mut self, _: &mut WizardPolicyState, row: u32) -> Result<u32, Self::Error> {
        Ok(device_category(self.control.devices().unwrap(), row, category_word).unwrap())
    }

    fn reset_motion(&mut self, _: &mut WizardPolicyState) -> Result<(), Self::Error> {
        unreachable!("this publication does not activate behavior 1")
    }
}

struct Effects;

impl ManualSceneEffects for Effects {
    type Error = Infallible;

    fn clear_keyboard_11830(
        &mut self,
        _: &mut Engine,
        _: ObjectHandle,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        unreachable!("the input serial stays adjacent")
    }

    fn event_b300(
        &mut self,
        _: &mut Engine,
        _: ObjectHandle,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
        _: u32,
    ) -> Result<(), Self::Error> {
        unreachable!("the replay uses selector 1")
    }

    fn other_fb40(
        &mut self,
        _: &mut Engine,
        _: ObjectHandle,
        _: &mut ManualProfileCommandHost<'_>,
        _: &mut ManualProfileDispatchContext<'_>,
        _: ManualModifierLink,
    ) -> Result<(), Self::Error> {
        unreachable!("scan 2 selects the first multigun")
    }
}

#[test]
#[ignore = "requires licensed Campaign 00 Mission 01 and hero.tbl"]
fn loaded_hero_scene_event_selects_the_physical_weapon_pair() {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT")
        .or_else(|| std::env::var_os("FPARKAN_GOG_ROOT"))
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let table = std::fs::read(std::path::Path::new(&root).join("hero.tbl")).unwrap();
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
    let kind = loaded_mission_object_drafts(&engine).unwrap()[hero.object_index]
        .unit_dat_header_flags
        .unwrap();
    assert_eq!(kind, 0x0102_0000);
    let mut owner = ManualOwnerState::from_b270(ManualFlagState {
        rows: [[0; 4]; 0x46],
        owner_pose_words: [0; 2],
        owner_pose_bytes: [0; 2],
        owner_pose_reference: 0,
        device_pose_pending: 0,
    });
    let mut stack = X87Stack::EMPTY;
    let mut accumulator = 0x3f00_0000;
    let mut errno = 0;
    let mut wizard = WizardPolicyState {
        words: [0; 8],
        word_50: 0,
        motion_track: u32::MAX,
        enabled_mirror: 0,
        gate: 0,
        mode_mirror: 0,
        behavior: 0,
    };
    {
        let table = loaded_device_table_mut(&mut engine, hero.handle).unwrap();
        let mut host = PolicyHost {
            man: &mut owner.flags,
            control: LoadedManualFlagHost::from_table(
                table,
                &mut stack,
                Some(kind),
                &mut accumulator,
                &mut errno,
            )
            .unwrap(),
        };
        set_manual_policy(&mut wizard, &mut host, 0x20, 3).unwrap();
    }
    let devices = || {
        let table = &loaded_mission_control_device_tables(&engine).unwrap()[hero.object_index];
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            panic!("hero Control table unavailable");
        };
        devices.clone()
    };
    let before = devices();
    let weapons: Vec<_> = before
        .iter()
        .enumerate()
        .filter_map(|(i, d)| (d.descriptor.tag == 2).then_some(i))
        .collect();
    let pairs: Vec<_> = before
        .iter()
        .enumerate()
        .filter_map(|(i, d)| (d.descriptor.tag == 24).then_some(i))
        .collect();
    assert_eq!(weapons.len(), 4);
    assert_eq!(pairs.len(), 4);
    let selection = |owner: &ManualOwnerState| -> u32 {
        weapons.iter().enumerate().fold(0, |mask, (i, &row)| {
            mask | (u32::from(owner.flags.rows[row][2] != 0) << i)
        })
    };
    assert_eq!(selection(&owner), 5);
    assert_eq!(
        pairs
            .iter()
            .map(|&i| before[i].native_word_50_bits)
            .collect::<Vec<_>>(),
        [Some(0x21), Some(0x22), Some(0x21), Some(0x22)]
    );
    for &i in &weapons {
        assert!(matches!(
            before[i].device_mode_fields,
            Some(DeviceModeFields::Weapon(_))
        ));
        assert_eq!(before[i].native_word_50_bits, Some(0));
    }

    let mut world = ManualOwnerWorld {
        input_serial: 1,
        shared_input_words: [0; 3],
    };
    let mut input = InputSnapshot {
        active: 0,
        ..InputSnapshot::default()
    };
    let mut profiles = ManualProfileCache::default();
    let zero = ManualAxisOverride {
        enabled: 0,
        baseline: 0,
        magnitude: 0x3f80_0000,
        duration: 0,
    };
    let mut axis = ManualAxisManager {
        command_19_20: zero,
        command_4: zero,
    };
    let token = 0x101;
    bind_manual_profile_b3e0(
        &mut ManualOwnerContext {
            owner: &mut owner,
            world: &mut world,
            input: &mut input,
            rows: &mut profiles,
        },
        Some(b"hero.tbl"),
        token,
        &mut axis,
        |name, profile| profile.load_b4d0(name, &table, 0),
    )
    .unwrap();
    let mut mouse = ManualMouseState::default();
    let mut epoch = 91;
    let mut joy = 0;
    let mut frame = ManualProfileFrame {
        game_epoch: &mut epoch,
        joystick_state: &mut joy,
        mouse: &mut mouse,
        mouse_sensitivity: 0x3f80_0000,
        stack: &mut stack,
    };
    let mut effects = Effects;
    input.queue_manual_key_down_10e90(2);
    for time in [12, 13] {
        let mut shared = ManualSceneShared {
            world: &mut world,
            input: &mut input,
            profiles: &mut profiles,
            frame: &mut frame,
        };
        let result = manual_scene_event_1370(
            ManualScenePacket {
                event: 0x19,
                selector: 1,
                argument: time,
            },
            Some(ManualSceneOwner {
                state: &mut owner,
                object: hero.handle,
                token,
            }),
            &mut shared,
            &mut engine,
            &mut effects,
            || unreachable!("inactive input"),
        )
        .unwrap();
        assert_eq!(result, ManualSceneResult::Handled);
        assert_eq!(selection(&owner), if time == 12 { 5 } else { 4 });
        if time == 12 {
            assert_eq!(
                loaded_mission_control_device_tables(&engine).unwrap()[hero.object_index].handle,
                hero.handle
            );
            input.clear_manual_input_prefix_11200();
        }
    }
    let after = {
        let table = &loaded_mission_control_device_tables(&engine).unwrap()[hero.object_index];
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            panic!("hero Control table unavailable");
        };
        devices.clone()
    };
    let mut expected = before;
    let pair = &mut expected[pairs[0]];
    pair.native_word_50_bits = Some(2);
    let Some(DeviceModeFields::Pair(fields)) = &mut pair.device_mode_fields else {
        panic!("first paired device lacks its native mode fields");
    };
    fields.flags |= 0x0001_0000;
    fields.activation_state = 3;
    fields.step_word = 0;
    assert_eq!(after, expected);
    assert_eq!(after[pairs[0]].native_word_50_bits, Some(2));
    assert_eq!(accumulator, 0x3f00_0000);
    assert_eq!(errno, 0);
}
