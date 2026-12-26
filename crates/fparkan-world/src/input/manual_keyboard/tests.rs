use super::*;
use crate::input::manual_flags::manual_row_flags_f000;
use crate::input::manual_weapon::{
    apply_manual_weapon_action, ManualWeaponAction, ManualWeaponHost, ManualWeaponRowState,
};
use std::{convert::Infallible, path::PathBuf, process::Command};

const WEAPONS: [usize; 4] = [0, 2, 4, 6];
const TAGS: [u32; 9] = [2, 24, 2, 18, 2, 24, 2, 24, 24];
const SNAPSHOTS: usize = 10;
const SNAPSHOT_WORDS: usize = 24;
const REQUEST_SIZE: usize = 8;
const REPLY_SIZE: usize = 4 * (1 + SNAPSHOTS * SNAPSHOT_WORDS);
const GAME_EPOCH: u32 = 0x1234_5678;
const NEXT_TICK_EPOCH: u32 = 0x3344_5566;
const CALLBACK_EPOCH: u32 = 0x5566_7788;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Snapshot {
    mask: u32,
    active: [u32; 3],
    stamps: [u32; 3],
    flags: [u32; 4],
    writes: Vec<[u32; 2]>,
}

struct WeaponHost {
    rows: [[u8; 4]; 0x46],
    writes: Vec<[u32; 2]>,
    epoch: u32,
    clock_on_write: Option<u32>,
}

impl WeaponHost {
    fn initial() -> Self {
        let mut rows = [[0; 4]; 0x46];
        for (ordinal, row) in WEAPONS.into_iter().enumerate() {
            rows[row] = [1, 1, u8::from(ordinal % 2 == 0), 0];
        }
        Self {
            rows,
            writes: Vec::new(),
            epoch: GAME_EPOCH,
            clock_on_write: None,
        }
    }

    fn snapshot(&mut self, bindings: &[ManualKeyboardBinding<i32>; 3]) -> Snapshot {
        let flags = WEAPONS.map(|row| manual_row_flags_f000(&self.rows, row as u32).unwrap());
        Snapshot {
            mask: flags
                .iter()
                .enumerate()
                .fold(0, |mask, (index, flags)| mask | ((flags & 4) >> 2) << index),
            active: std::array::from_fn(|i| bindings[i].active),
            stamps: std::array::from_fn(|i| bindings[i].stamped_at),
            flags,
            writes: std::mem::take(&mut self.writes),
        }
    }
}

impl ManualWeaponHost for WeaponHost {
    type Error = Infallible;

    fn find(&mut self, start: u32, tag: u32) -> Result<Option<u32>, Self::Error> {
        Ok(TAGS
            .iter()
            .enumerate()
            .skip(start as usize)
            .find_map(|(row, &current)| (current == tag).then_some(row as u32)))
    }
    fn read_property_one(&mut self, _: u32) -> Result<Option<[u32; 3]>, Self::Error> {
        Ok(None)
    }
    fn row_state(&self, row: u32) -> Option<ManualWeaponRowState> {
        let [_, permitted, selected, _] = *self.rows.get(row as usize)?;
        Some(ManualWeaponRowState {
            permitted,
            selected,
        })
    }
    fn owner_permitted(&self) -> bool {
        true
    }
    fn set_selected(&mut self, row: u32, selected: u8) -> Result<(), Self::Error> {
        self.rows[row as usize][2] = selected;
        Ok(())
    }
    fn set_mode(&mut self, row: u32, mode: u32) -> Result<(), Self::Error> {
        self.writes.push([row, mode]);
        if let Some(epoch) = self.clock_on_write {
            self.epoch = epoch;
        }
        Ok(())
    }
}

fn fixture_binding(ordinal: i32) -> ManualKeyboardBinding<i32> {
    ManualKeyboardBinding {
        code: (ordinal + 1) as u32,
        event_state: 1,
        required_modifier: 0,
        excluded_modifiers: Box::new([]),
        active: 0,
        stamped_at: 0,
        command: ordinal,
    }
}

fn fixture_events(scenario: u32) -> Vec<Vec<[u32; 3]>> {
    let down = |digit: u32| [1, digit + 1, 0];
    let up = |digit: u32| [0, digit + 1, 0];
    match scenario {
        0 => [1, 3, 2]
            .into_iter()
            .flat_map(|digit| [vec![down(digit)], vec![], vec![up(digit)]])
            .collect(),
        1 => vec![[1, 3, 2].map(down).into(), vec![]],
        2 => vec![
            [1, 3, 2]
                .into_iter()
                .flat_map(|digit| [down(digit), up(digit)])
                .collect(),
            vec![],
        ],
        3 => vec![vec![down(1)], vec![down(3)], vec![]],
        _ => panic!("unknown keyboard fixture {scenario}"),
    }
}

fn replay(scenario: u32) -> Vec<Snapshot> {
    let mut host = WeaponHost::initial();
    let mut bindings = [1, 2, 3].map(fixture_binding);
    let mut snapshots = vec![host.snapshot(&bindings)];
    for (index, tick) in fixture_events(scenario).into_iter().enumerate() {
        if scenario == 3 && index == 1 {
            host.epoch = NEXT_TICK_EPOCH;
            host.clock_on_write = Some(CALLBACK_EPOCH);
        }
        dispatch_pending_manual_keyboard(&mut bindings, |binding| {
            apply_manual_weapon_action(
                &mut binding.active,
                0,
                binding.command,
                ManualWeaponAction::Select,
                &mut host,
            )
        })
        .unwrap();
        host.clock_on_write = None;
        for event in tick {
            latch_manual_keyboard_event(&mut bindings, &[], event, host.epoch);
        }
        snapshots.push(host.snapshot(&bindings));
    }
    snapshots
}

#[test]
fn numbers_1_3_2_separate_held_and_tapped_keep_native_masks_and_write_order() {
    let separate = replay(0);
    assert_eq!(
        separate
            .iter()
            .map(|snapshot| snapshot.mask)
            .collect::<Vec<_>>(),
        [5, 5, 4, 4, 4, 0, 0, 0, 2, 2]
    );
    assert_eq!(separate[1].active, [1, 0, 0]);
    assert_eq!(separate[4].active, [0, 0, 1]);
    assert_eq!(separate[7].active, [0, 1, 0]);
    assert_eq!(separate[2].writes, [[0, 0], [1, 2]]);
    assert_eq!(separate[5].writes, [[4, 0], [7, 2]]);
    assert_eq!(separate[8].writes, [[2, 0x1000], [5, 1]]);
    assert_eq!(separate[9].stamps, [GAME_EPOCH; 3]);
    assert_eq!(
        separate
            .iter()
            .map(|frame| frame.writes.len())
            .sum::<usize>(),
        6
    );
    assert_eq!(separate.last().unwrap().flags, [3, 7, 3, 3]);

    let held = replay(1);
    assert_eq!(held[1].active, [1, 1, 1]);
    assert!(held[1].writes.is_empty());
    assert_eq!(held[2].mask, 2);
    assert_eq!(
        held[2].writes,
        [[0, 0], [1, 2], [2, 0x1000], [5, 1], [4, 0], [7, 2]]
    );

    for snapshot in replay(2) {
        assert_eq!(snapshot.mask, 5);
        assert_eq!(snapshot.flags, [7, 3, 7, 3]);
        assert_eq!(snapshot.active, [0; 3]);
        assert!(snapshot.writes.is_empty());
    }
}

#[test]
fn pending_dispatch_precedes_the_clock_read_for_new_keyboard_events() {
    let snapshots = replay(3);
    assert_eq!(snapshots[1].active, [1, 0, 0]);
    assert_eq!(snapshots[1].stamps, [GAME_EPOCH, 0, 0]);
    assert_eq!(snapshots[2].active, [0, 0, 1]);
    assert_eq!(snapshots[2].stamps, [GAME_EPOCH, 0, CALLBACK_EPOCH]);
    assert_eq!(snapshots[2].writes, [[0, 0], [1, 2]]);
    assert_eq!(snapshots[3].active, [0; 3]);
    assert_eq!(snapshots[3].stamps, snapshots[2].stamps);
    assert_eq!(snapshots[3].writes, [[4, 0], [7, 2]]);
}

#[test]
fn modifiers_gate_matching_edges_after_the_mismatched_state_clears() {
    let modifiers = [
        ManualKeyboardModifier {
            code: 21,
            active: 0,
        },
        ManualKeyboardModifier {
            code: 21,
            active: 7,
        },
        ManualKeyboardModifier {
            code: 22,
            active: 2,
        },
    ];
    for (required, excluded, accept) in [
        (0, &[0][..], false),
        (0, &[22], false),
        (0, &[21, 23], true),
        (21, &[], false),
        (22, &[0, 22], true),
        (23, &[], false),
    ] {
        let mut binding = fixture_binding(1);
        binding.required_modifier = required;
        binding.excluded_modifiers = excluded.into();
        binding.active = 2;
        binding.stamped_at = 0xdead_beef;
        let mut bindings = [binding];
        latch_manual_keyboard_event(&mut bindings, &modifiers, [1, 2, 1], 35);
        assert_eq!(bindings[0].active, 2);
        latch_manual_keyboard_event(&mut bindings, &modifiers, [1, 2, 0], 43);
        assert_eq!(bindings[0].active, if accept { 1 } else { 2 });
        assert_eq!(
            bindings[0].stamped_at,
            if accept { 43 } else { 0xdead_beef }
        );
        latch_manual_keyboard_event(&mut bindings, &modifiers, [0, 2, 0], 68);
        assert_eq!(bindings[0].active, 0);
        assert_eq!(
            bindings[0].stamped_at,
            if accept { 43 } else { 0xdead_beef }
        );
    }
}

#[test]
fn only_active_one_dispatches_and_the_dispatcher_owns_the_pending_word() {
    let mut bindings = [1, 2, 3, 4].map(fixture_binding);
    for (binding, active) in bindings.iter_mut().zip([1, 2, 1, 0]) {
        binding.active = active;
    }
    let mut dispatched = Vec::new();
    dispatch_pending_manual_keyboard(&mut bindings, |binding| {
        dispatched.push(binding.command);
        binding.active = 3;
        Ok::<_, Infallible>(())
    })
    .unwrap();
    assert_eq!(dispatched, [1, 3]);
    assert_eq!(bindings.map(|binding| binding.active), [3, 2, 3, 0]);
}

fn native(profile: u32, scenario: u32, shared_profiles: bool) -> Vec<u8> {
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_KEYBOARD_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world3d_manual_keyboard.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.current_dir(&root).arg(root.join("World3D.dll"));
    if shared_profiles {
        command.arg("--profiles");
    }
    let mut input = vec![0; REQUEST_SIZE + REPLY_SIZE];
    input[..4].copy_from_slice(&profile.to_le_bytes());
    input[4..8].copy_from_slice(&scenario.to_le_bytes());
    crate::oracle::standalone_results(command, REQUEST_SIZE, REPLY_SIZE, &[input])
        .remove(0)
        .1
}

fn compare_stock_profiles(scenarios: std::ops::Range<u32>, shared_profiles: bool) {
    for profile in 0..3 {
        for scenario in scenarios.clone() {
            let result = native(profile, scenario, shared_profiles);
            let reply: Vec<_> = result[REQUEST_SIZE..]
                .chunks_exact(4)
                .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()))
                .collect();
            let mut expected = vec![0; 1 + SNAPSHOTS * SNAPSHOT_WORDS];
            expected[0] = GAME_EPOCH;
            for (frame, snapshot) in replay(scenario).into_iter().enumerate() {
                let frame = &mut expected[1 + frame * SNAPSHOT_WORDS..][..SNAPSHOT_WORDS];
                frame[0] = snapshot.mask;
                frame[1..4].copy_from_slice(&snapshot.active);
                frame[4..7].copy_from_slice(&snapshot.stamps);
                frame[7..11].copy_from_slice(&snapshot.flags);
                frame[11] = snapshot.writes.len() as u32;
                for (slot, words) in frame[12..].chunks_exact_mut(2).zip(snapshot.writes) {
                    slot.copy_from_slice(&words);
                }
            }
            for (index, (actual, original)) in expected.into_iter().zip(reply).enumerate() {
                assert_eq!(
                    actual, original,
                    "profile {profile} scenario {scenario} word {index}"
                );
            }
        }
    }
}

#[test]
#[ignore = "requires x86 keyboard oracle and GOG World3D.dll, MAN and TBL"]
fn nine_stock_profile_sequences_match_original() {
    compare_stock_profiles(0..3, false);
}

#[test]
#[ignore = "requires x86 keyboard oracle and GOG World3D.dll, MAN and TBL"]
fn three_stock_profile_clock_rereads_match_original() {
    compare_stock_profiles(3..4, false);
}

#[test]
#[ignore = "requires x86 keyboard oracle and GOG World3D.dll, MAN and TBL"]
fn distinct_stock_managers_keep_their_own_pending_and_stamps() {
    compare_stock_profiles(0..4, true);
}
