use super::*;
use crate::control::manual_weapon_selection::flags::{LoadedManualFlagHost, ManualWeaponFlagError};
use crate::control::{category_word, device_category};
use crate::wizard::manual_policy::{set_manual_policy, ManualPolicyHost, WizardPolicyState};
use crate::{MissionControlDeviceTableState, MissionControlDeviceTableStatus};
use fparkan_world::manual_flags::{
    manual_row_flags_f000, set_manual_row_flags_ed20, ManualFlagError, ManualFlagState,
};
use fparkan_x87::X87Stack;

// This bounded fixture uses the production Wizard and MAN setters. The scene
// identity is already a raw ID, and publication is observed at the interface.
struct PolicyFixture {
    table: MissionControlDeviceTableState,
    man: ManualFlagState,
    stack: X87Stack,
    accumulator: u32,
    errno: u32,
    published: Vec<(u32, u32, u32)>,
}

impl PolicyFixture {
    fn devices(&self) -> &[crate::EffectiveControlDevice] {
        match &self.table.status {
            MissionControlDeviceTableStatus::Available(rows) => rows,
            _ => unreachable!("the bounded fixture has a Control table"),
        }
    }
}

impl ManualPolicyHost for PolicyFixture {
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
        unreachable!("the fixture has no provider")
    }
    fn set_manual(
        &mut self,
        _: &mut WizardPolicyState,
        row: u32,
        flags: u32,
    ) -> Result<(), Self::Error> {
        let mut host = LoadedManualFlagHost::from_table(
            &mut self.table,
            &mut self.stack,
            Some(0x0102_0000),
            &mut self.accumulator,
            &mut self.errno,
        )
        .map_err(|error| ManualFlagError::Host(error.into()))?;
        set_manual_row_flags_ed20(&mut self.man, row, flags, &mut host)
    }
    fn device_count(&mut self, _: &mut WizardPolicyState) -> Result<u32, Self::Error> {
        Ok(self.devices().len() as u32)
    }
    fn category(&mut self, _: &mut WizardPolicyState, row: u32) -> Result<u32, Self::Error> {
        Ok(device_category(self.devices(), row, category_word).expect("bounded descriptor"))
    }
    fn reset_motion(&mut self, _: &mut WizardPolicyState) -> Result<(), Self::Error> {
        unreachable!("behavior 1 is outside this fixture")
    }
}

impl AimTargetHost for PolicyFixture {
    type Scene = u32;
    type Error = std::convert::Infallible;
    fn scene_id(&mut self, scene: u32) -> Result<u32, Self::Error> {
        Ok(scene)
    }
    fn row_span(&mut self) -> Result<u32, Self::Error> {
        Ok(4 * 0x24)
    }
    fn physical_count(&mut self) -> Result<u32, Self::Error> {
        Ok(self.devices().len() as u32)
    }
    fn physical_row(&mut self, logical: u32) -> Result<u32, Self::Error> {
        Ok(10 + logical)
    }
    fn manual_flags(&mut self, physical: u32) -> Result<u32, Self::Error> {
        Ok(manual_row_flags_f000(&self.man.rows, physical).expect("bounded MAN row"))
    }
    fn publish(&mut self, physical: u32, id: u32, node: u32) -> Result<(), Self::Error> {
        self.published.push((physical, id, node));
        Ok(())
    }
}

fn hero() -> (PolicyFixture, WizardPolicyState) {
    use crate::tests::{
        synthetic_control_device_table_with_providers, synthetic_effective_control_device,
    };
    let mut devices: Vec<_> = (0..18)
        .map(|row| {
            let tag = match row {
                10..=13 => 2,
                14..=17 => 24,
                _ => 0,
            };
            synthetic_effective_control_device(tag, tag, 0x3f80_0000, None, None)
        })
        .collect();
    for (device, flags) in devices[10..14].iter_mut().zip([4, 0x10, 4, 0x10]) {
        device.weapon_profile_fc = Some(flags);
    }
    let table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(devices),
        crate::MissionControlNodeProviderTableStatus::Available(Vec::new()),
    );
    let mut fixture = PolicyFixture {
        table,
        man: ManualFlagState {
            rows: [[0; 4]; 0x46],
            owner_pose_words: [0; 2],
            owner_pose_bytes: [0; 2],
            owner_pose_reference: 0,
            device_pose_pending: 0,
        },
        stack: X87Stack::EMPTY,
        accumulator: 0x3f00_0000,
        errno: 0,
        published: Vec::new(),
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
    set_manual_policy(&mut wizard, &mut fixture, 0x20, 3).unwrap();
    (fixture, wizard)
}

#[test]
fn wizard_manual_flags_publish_all_four_hero_weapon_rows_and_skip_disabled_rows() {
    let (mut fixture, mut wizard) = hero();
    let flags = |fixture: &PolicyFixture| {
        (10..14)
            .map(|row| manual_row_flags_f000(&fixture.man.rows, row).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(flags(&fixture), [7, 3, 7, 3]);
    assert_eq!(publish_aim_target(Some(0x1300_0004), &mut fixture), Ok(4));
    assert_eq!(
        fixture.published,
        (10..14)
            .map(|row| (row, 0x1300_0004, 0))
            .collect::<Vec<_>>()
    );
    fixture.published.clear();
    assert_eq!(publish_aim_target(None, &mut fixture), Ok(4));
    assert_eq!(
        fixture.published,
        (10..14).map(|row| (row, 0, 0)).collect::<Vec<_>>()
    );
    fixture.published.clear();
    set_manual_policy(&mut wizard, &mut fixture, 0x20, 0).unwrap();
    assert_eq!(flags(&fixture), [0, 0, 0, 0]);
    assert_eq!(publish_aim_target(Some(0x1300_0004), &mut fixture), Ok(4));
    assert!(fixture.published.is_empty());
    assert_eq!(fixture.errno, 0);
}

#[test]
#[ignore = "requires the x86 aim-target oracle and GOG iron3d, World3D and Control"]
fn hero_targets_match_original_control_and_man_readers() {
    use std::path::PathBuf;
    let root = PathBuf::from(
        std::env::var_os("FPARKAN_GOG_ROOT")
            .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into()),
    );
    let mut command = native::command();
    command
        .arg("--hero")
        .arg(root.join("World3D.dll"))
        .arg(root.join("Control.dll"));
    const SIZE: usize = 7 * 4;
    let mut input = Vec::new();
    let mut actual = Vec::new();
    for count in [18, 13, 11, 10] {
        for scene in [Some(0x1300_0004), None] {
            for disabled in 0u32..16 {
                let (mut fixture, _) = hero();
                if let MissionControlDeviceTableStatus::Available(rows) = &mut fixture.table.status
                {
                    rows.truncate(count);
                }
                let mut packet = vec![0; SIZE + RESPONSE];
                put(&mut packet, 0, u32::from(scene.is_some()));
                put(&mut packet, 1, scene.unwrap_or(0));
                put(&mut packet, 2, count as u32);
                for (i, row) in fixture.man.rows[10..14].iter_mut().enumerate() {
                    if disabled & (1 << i) != 0 {
                        row[0] = 0;
                    }
                    put(&mut packet, 3 + i, u32::from_le_bytes(*row));
                }
                let eax = publish_aim_target(scene, &mut fixture).unwrap();
                let mut expected = vec![0; RESPONSE];
                put(&mut expected, 0, eax);
                let mut events = 0;
                if scene.is_some() {
                    put(&mut expected, 2, 1);
                    events += 1;
                }
                for (row, id, node) in fixture.published {
                    for (j, word) in [4, 0, row, id, node].into_iter().enumerate() {
                        put(&mut expected, 2 + 5 * events + j, word);
                    }
                    events += 1;
                }
                put(&mut expected, 1, events as u32);
                input.push(packet);
                actual.push(expected);
            }
        }
    }
    for ((_, native), rust) in crate::oracle::standalone_results(command, SIZE, RESPONSE, &input)
        .into_iter()
        .zip(actual)
    {
        assert_eq!(native[SIZE..], rust, "hero input {:02x?}", &native[..SIZE]);
    }
}
