use super::*;
use fparkan_world::{
    manual_axis::{ManualAxisManager, ManualAxisOverride},
    manual_flags::ManualFlagState,
    manual_profile::bind_manual_profile_b3e0,
    manual_weapon::{ManualWeaponHost, ManualWeaponRowState},
    ManualMouseState,
};
use fparkan_x87::X87Stack;
use std::{convert::Infallible, path::PathBuf, process::Command};

const ROWS: [usize; 4] = [0, 2, 4, 6];
const TAGS: [u32; 9] = [2, 24, 2, 18, 2, 24, 2, 24, 24];
const PROFILE_WORDS: usize = 0xc7a4 / 4;
const SNAPSHOT_WORDS: usize = PROFILE_WORDS + 120;

mod loaded;

struct NativeWeaponHost<'a> {
    rows: &'a mut [[u8; 4]],
    permit: bool,
    writes: &'a mut Vec<[u32; 2]>,
}

impl ManualWeaponHost for NativeWeaponHost<'_> {
    type Error = Infallible;

    fn find(&mut self, start: u32, tag: u32) -> Result<Option<u32>, Self::Error> {
        Ok(TAGS
            .iter()
            .enumerate()
            .skip(start as usize)
            .find_map(|(i, &current)| (current == tag).then_some(i as u32)))
    }

    fn read_property_one(&mut self, _: u32) -> Result<Option<[u32; 3]>, Self::Error> {
        Ok(None)
    }

    fn row_state(&self, row: u32) -> Option<ManualWeaponRowState> {
        self.rows.get(row as usize).map(|r| ManualWeaponRowState {
            permitted: r[1],
            selected: r[2],
        })
    }

    fn owner_permitted(&self) -> bool {
        self.permit
    }

    fn set_selected(&mut self, row: u32, selected: u8) -> Result<(), Self::Error> {
        self.rows[row as usize][2] = selected;
        Ok(())
    }

    fn set_mode(&mut self, row: u32, mode: u32) -> Result<(), Self::Error> {
        self.writes.push([row, mode]);
        Ok(())
    }
}

#[derive(Default)]
struct Recorder {
    writes: [Vec<[u32; 2]>; 2],
}

impl SceneBackend for Recorder {
    type Id = usize;
    type Error = ManualWeaponError<Infallible>;

    fn clear_keyboard(
        &mut self,
        _: usize,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        unreachable!("the replay keeps the input serial adjacent")
    }

    fn event(
        &mut self,
        _: usize,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
        _: u32,
    ) -> Result<(), Self::Error> {
        unreachable!("the replay does not send selector 4")
    }

    fn weapon(
        &mut self,
        object: usize,
        host: &mut ManualProfileCommandHost<'_>,
        active: &mut u32,
        repeat: u32,
        ordinal: i32,
        action: ManualWeaponAction,
    ) -> Result<(), Self::Error> {
        let mut native = NativeWeaponHost {
            rows: &mut host.owner.flags.rows,
            permit: host.owner.permit != 0,
            writes: &mut self.writes[object],
        };
        apply_manual_weapon_action(active, repeat, ordinal, action, &mut native)
    }

    fn other(
        &mut self,
        _: usize,
        _: &mut ManualProfileCommandHost<'_>,
        _: &mut ManualProfileDispatchContext<'_>,
        _: ManualModifierLink,
    ) -> Result<(), Self::Error> {
        unreachable!("the replay only activates its select command")
    }
}

fn owner() -> ManualOwnerState {
    let mut flags = ManualFlagState {
        rows: [[0; 4]; 0x46],
        owner_pose_words: [0; 2],
        owner_pose_bytes: [0; 2],
        owner_pose_reference: 0,
        device_pose_pending: 0,
    };
    for row in ROWS {
        flags.rows[row] = [1, 1, 1, 0];
    }
    let mut owner = ManualOwnerState::from_b270(flags);
    owner.input_serial = 1;
    owner
}

struct Replay {
    owners: [ManualOwnerState; 2],
    world: ManualOwnerWorld,
    input: InputSnapshot,
    profiles: ManualProfileCache,
    mouse: ManualMouseState,
    stack: X87Stack,
    epoch: u32,
    joy: u32,
    recorder: Recorder,
}

impl Replay {
    fn new(table: &[u8]) -> Self {
        let mut replay = Self {
            owners: [owner(), owner()],
            world: ManualOwnerWorld {
                input_serial: 1,
                shared_input_words: [0; 3],
            },
            input: InputSnapshot {
                active: 0,
                ..InputSnapshot::default()
            },
            profiles: ManualProfileCache::default(),
            mouse: ManualMouseState::default(),
            stack: X87Stack::EMPTY,
            epoch: 91,
            joy: 0,
            recorder: Recorder::default(),
        };
        let zero = ManualAxisOverride {
            enabled: 0,
            baseline: 0,
            magnitude: 0,
            duration: 0,
        };
        let mut axis = ManualAxisManager {
            command_19_20: zero,
            command_4: zero,
        };
        for (i, token) in [0x101, 0x202].into_iter().enumerate() {
            let mut context = ManualOwnerContext {
                owner: &mut replay.owners[i],
                world: &mut replay.world,
                input: &mut replay.input,
                rows: &mut replay.profiles,
            };
            bind_manual_profile_b3e0(
                &mut context,
                Some(b"m1.tbl"),
                token,
                &mut axis,
                |name, profile| profile.load_b4d0(name, table, 0),
            )
            .unwrap();
            assert_eq!(context.owner.profile_id, 0);
        }
        replay
    }

    fn event(
        &mut self,
        owner: Option<usize>,
        event: u32,
        selector: u32,
        argument: u32,
    ) -> ManualSceneResult {
        let owner = owner.map(|i| SceneOwner {
            state: &mut self.owners[i],
            object: i,
            token: [0x101, 0x202][i],
        });
        let mut frame = ManualProfileFrame {
            game_epoch: &mut self.epoch,
            joystick_state: &mut self.joy,
            mouse: &mut self.mouse,
            mouse_sensitivity: 0x3f80_0000,
            stack: &mut self.stack,
        };
        let mut shared = ManualSceneShared {
            world: &mut self.world,
            input: &mut self.input,
            profiles: &mut self.profiles,
            frame: &mut frame,
        };
        run_scene_event(
            ManualScenePacket {
                event,
                selector,
                argument,
            },
            owner,
            &mut shared,
            &mut || unreachable!("inactive input does not sample WinMM"),
            &mut self.recorder,
        )
        .unwrap()
    }

    fn snapshot(&self) -> Vec<u32> {
        let mut out = self.profiles.profile(0).unwrap().words().to_vec();
        for owner in &self.owners {
            out.push(owner.owner_time);
        }
        for owner in &self.owners {
            out.push(owner.input_serial);
        }
        for byte in [2, 1] {
            for owner in &self.owners {
                out.push(ROWS.iter().enumerate().fold(0, |mask, (i, &row)| {
                    mask | (u32::from(owner.flags.rows[row][byte] != 0) << i)
                }));
            }
        }
        for writes in &self.recorder.writes {
            out.push(writes.len() as u32);
        }
        out.push(u32::from(self.input.keys[2]));
        out.push(self.input.manual_events.len() as u32);
        for i in 0..4 {
            out.extend(self.input.manual_events.get(i).copied().unwrap_or([0; 3]));
        }
        for writes in &self.recorder.writes {
            assert!(writes.len() <= 24);
            for i in 0..24 {
                out.extend(writes.get(i).copied().unwrap_or([0; 2]));
            }
        }
        assert_eq!(out.len(), SNAPSHOT_WORDS);
        out
    }
}

fn replay(table: &[u8]) -> Vec<Vec<u32>> {
    let mut r = Replay::new(table);
    let mut out = Vec::new();
    r.input.clear_manual_input_prefix_11200();
    r.input.queue_manual_key_down_10e90(2);
    assert_eq!(r.event(None, 0x19, 1, 10), ManualSceneResult::Handled);
    r.event(Some(0), 0x19, 0, 11);
    out.push(r.snapshot());
    r.event(Some(0), 0x19, 1, 12);
    r.input.clear_manual_input_prefix_11200();
    out.push(r.snapshot());
    r.event(Some(0), 0x19, 1, 12);
    out.push(r.snapshot());
    assert_eq!(r.event(Some(0), 6, 1, 13), ManualSceneResult::Unhandled);
    out.push(r.snapshot());
    r.event(Some(1), 0x19, 1, 13);
    out.push(r.snapshot());
    r.input.queue_manual_key_up_10e90(2);
    r.input.queue_manual_key_down_10e90(2);
    r.epoch = 93;
    r.event(Some(1), 0x19, 1, 14);
    r.input.clear_manual_input_prefix_11200();
    out.push(r.snapshot());
    r.event(Some(1), 0x19, 1, 15);
    out.push(r.snapshot());
    out
}

// A small authored profile keeps the event-gate regression independent of GOG.
const TABLE: &[u8] = b"KEY SCAN_NULL SCAN_W_1 1 CICLS_MULTIGUN MCMD_SELECT 0 1 0 0 0\n";

#[test]
fn scene_event_gate_preserves_shared_profile_and_defers_weapon_selection() {
    let snapshots = replay(TABLE);
    fn metadata(s: &[u32]) -> &[u32] {
        &s[PROFILE_WORDS..PROFILE_WORDS + 12]
    }
    assert_eq!(
        metadata(&snapshots[0]),
        &[0, 0, 1, 1, 15, 15, 15, 15, 0, 0, 1, 1]
    );
    assert_eq!(
        metadata(&snapshots[1]),
        &[12, 0, 1, 1, 15, 15, 15, 15, 0, 0, 1, 0]
    );
    assert_eq!(snapshots[1], snapshots[2]);
    assert_eq!(snapshots[2], snapshots[3]);
    assert_eq!(
        metadata(&snapshots[4]),
        &[12, 13, 1, 1, 15, 15, 15, 15, 0, 0, 1, 0]
    );
    assert_eq!(
        metadata(&snapshots[5]),
        &[12, 14, 1, 1, 15, 15, 15, 15, 0, 0, 1, 0]
    );
    assert_eq!(
        metadata(&snapshots[6]),
        &[12, 15, 1, 1, 15, 14, 15, 15, 0, 2, 1, 0]
    );
    let row = 0x28 / 4;
    assert_eq!(&snapshots[0][row + 0x80 / 4..row + 0x88 / 4], &[0, 0]);
    assert_eq!(&snapshots[1][row + 0x80 / 4..row + 0x88 / 4], &[1, 91]);
    assert_eq!(&snapshots[4][row + 0x80 / 4..row + 0x88 / 4], &[0, 91]);
    assert_eq!(&snapshots[5][row + 0x80 / 4..row + 0x88 / 4], &[1, 93]);
    assert_eq!(&snapshots[6][row + 0x80 / 4..row + 0x88 / 4], &[0, 93]);
    let writes = PROFILE_WORDS + 12 + 12 + 48;
    assert_eq!(&snapshots[6][writes..writes + 4], &[0, 0, 1, 2]);
}

fn gog_root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}

#[test]
#[ignore = "requires the licensed m1.tbl profile"]
fn licensed_scene_replay() {
    let table = std::fs::read(gog_root().join("m1.tbl")).unwrap();
    let snapshots = replay(&table);
    assert_eq!(snapshots[6][PROFILE_WORDS + 5], 14);
    assert_eq!(snapshots[6][PROFILE_WORDS + 9], 2);
}

#[test]
#[ignore = "requires GOG AniMesh.dll, World3D.dll and m1.tbl plus the x86 scene oracle"]
fn scene_replay_matches_native_profile_and_effects() {
    let root = gog_root();
    let exe = std::env::var_os("FPARKAN_ANIMESH_MANUAL_OWNER_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_manual_owner.exe")
        });
    let mut command = Command::new(exe);
    command
        .current_dir(&root)
        .arg(root.join("AniMesh.dll"))
        .arg(root.join("World3D.dll"));
    let response = 7 * SNAPSHOT_WORDS * 4;
    let mut packet = vec![0; 4 + response];
    packet[..4].copy_from_slice(&1u32.to_le_bytes());
    let replies = crate::oracle::standalone_results(command, 4, response, &[packet]);
    let output = &replies[0].1[4..];
    let table = std::fs::read(root.join("m1.tbl")).unwrap();
    for (stage, (bytes, rust)) in output
        .chunks_exact(SNAPSHOT_WORDS * 4)
        .zip(replay(&table))
        .enumerate()
    {
        for (word, (bytes, actual)) in bytes.chunks_exact(4).zip(rust).enumerate() {
            let expected = u32::from_le_bytes(bytes.try_into().unwrap());
            assert_eq!(
                actual,
                expected,
                "stage {stage}, word {word:#x}, byte {:#x}",
                word * 4
            );
        }
    }
}
