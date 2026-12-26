use super::*;
use crate::input::{
    manual_flags::ManualFlagState,
    manual_keyboard::{
        modifiers::ManualModifierLink,
        owner::{manual_owner_event_ec80, ManualOwnerState, ManualOwnerTickHost, ManualOwnerWorld},
    },
    InputSnapshot,
};
use std::{path::PathBuf, process::Command};

const SNAPSHOTS: usize = 9;
const SNAPSHOT_WORDS: usize = 35;
const REQUEST: usize = 12;
const RESPONSE: usize = 4 * SNAPSHOTS * SNAPSHOT_WORDS;

const FIRST_KEY: ManualModifierLink = ManualModifierLink {
    source: ManualOwnerDevice::Keyboard,
    physical_index: 0,
};

fn initial_owner() -> ManualOwnerState {
    ManualOwnerState::from_b270(ManualFlagState {
        rows: [[0; 4]; 0x46],
        owner_pose_words: [0; 2],
        owner_pose_bytes: [0; 2],
        owner_pose_reference: 0,
        device_pose_pending: 0,
    })
}

fn axis(words: [u32; 8]) -> ManualAxisManager {
    let [a, b, c, d, e, f, g, h] = words;
    ManualAxisManager {
        command_19_20: ManualAxisOverride {
            enabled: g as u8,
            baseline: a,
            magnitude: b,
            duration: c,
        },
        command_4: ManualAxisOverride {
            enabled: h as u8,
            baseline: d,
            magnitude: e,
            duration: f,
        },
    }
}

fn initial_axis() -> ManualAxisManager {
    axis([0, 0x3f80_0000, 0, 0, 0x3f33_3333, 0, 0, 0])
}

struct PrefixHost(u32);

impl ManualOwnerTickHost<ManualProfileCache> for PrefixHost {
    type Error = ManualOwnerGateError;

    fn clear_keyboard_11830(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        unreachable!("fixture uses an adjacent input serial");
    }

    fn dispatch_f100(
        &mut self,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        assert!(prepare_manual_profile_f100(context, self.0)?);
        Ok(())
    }

    fn event_b300(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
        _: u32,
    ) -> Result<(), Self::Error> {
        unreachable!("fixture only sends a cycle event");
    }
}

struct Replay {
    owners: [ManualOwnerState; 2],
    axes: [ManualAxisManager; 2],
    world: ManualOwnerWorld,
    input: InputSnapshot,
    cache: ManualProfileCache,
}

impl Replay {
    fn new() -> Self {
        Self {
            owners: [initial_owner(), initial_owner()],
            axes: [initial_axis(); 2],
            world: ManualOwnerWorld {
                input_serial: 1,
                shared_input_words: [0; 3],
            },
            input: InputSnapshot::default(),
            cache: ManualProfileCache::default(),
        }
    }

    fn prime(&mut self, owner: usize) {
        let flags = &mut self.owners[owner].flags;
        flags.owner_pose_words = [0xdead_0020, 0xdead_0024];
        flags.owner_pose_bytes = [0xeb; 2];
        flags.owner_pose_reference = 0xdead_002c;
        self.world.shared_input_words = [0xbeef_0000, 0xbeef_0001, 0xbeef_0002];
        self.axes[owner] = axis([
            0xdead_0044,
            0xdead_004c,
            0xdead_0050,
            0xdead_0040,
            0xdead_0048,
            0xdead_0054,
            0xeb,
            0xeb,
        ]);
    }

    fn bind(
        &mut self,
        owner: usize,
        name: Option<&[u8]>,
        token: u32,
        read: &mut impl FnMut(&[u8]) -> Vec<u8>,
    ) {
        let mut context = ManualOwnerContext {
            owner: &mut self.owners[owner],
            world: &mut self.world,
            input: &mut self.input,
            rows: &mut self.cache,
        };
        bind_manual_profile_b3e0(
            &mut context,
            name,
            token,
            &mut self.axes[owner],
            |name, profile| profile.load_b4d0(name, &read(name), 0),
        )
        .unwrap();
    }

    fn update(&mut self, owner: usize, time: u32, token: u32) {
        let mut context = ManualOwnerContext {
            owner: &mut self.owners[owner],
            world: &mut self.world,
            input: &mut self.input,
            rows: &mut self.cache,
        };
        manual_owner_event_ec80(&mut context, 1, time, &mut PrefixHost(token)).unwrap();
    }

    fn snapshot(&self) -> [u32; SNAPSHOT_WORDS] {
        let mut out = [0; SNAPSHOT_WORDS];
        for (slot, (owner, axis)) in out[..26]
            .chunks_exact_mut(13)
            .zip(self.owners.iter().zip(&self.axes))
        {
            let pose = &owner.flags;
            slot.copy_from_slice(&[
                owner.profile_id as u32,
                pose.owner_pose_words[0],
                pose.owner_pose_words[1],
                pose.owner_pose_reference,
                axis.command_4.baseline,
                axis.command_19_20.baseline,
                axis.command_4.magnitude,
                axis.command_19_20.magnitude,
                axis.command_19_20.duration,
                axis.command_4.duration,
                u16::from_le_bytes(pose.owner_pose_bytes).into(),
                axis.command_19_20.enabled.into(),
                axis.command_4.enabled.into(),
            ]);
        }
        out[26] = self.cache.profiles.len() as u32;
        for id in 0..3 {
            out[27 + id] = self
                .cache
                .profile(id as i32)
                .map_or(0, ManualProfileTable::owner_token);
        }
        if let Some(row) = self
            .cache
            .profile(1)
            .and_then(|p| p.physical_row(FIRST_KEY))
        {
            out[30..32].copy_from_slice(&row[0x80 / 4..=0x84 / 4]);
        }
        out[32..].copy_from_slice(&self.world.shared_input_words);
        out
    }
}

fn replay(
    case: [u32; 3],
    mut read: impl FnMut(&[u8]) -> Vec<u8>,
) -> [[u32; SNAPSHOT_WORDS]; SNAPSHOTS] {
    let [a_token, b_token, stamp] = case;
    let mut replay = Replay::new();
    replay.bind(0, Some(b"hero.tbl"), 0, &mut read);
    replay.bind(1, Some(b"HeRo.TbL"), 0, &mut read);
    let mut out = [[0; SNAPSHOT_WORDS]; SNAPSHOTS];
    out[0] = replay.snapshot();
    replay.prime(0);
    replay.bind(0, None, a_token, &mut read);
    out[1] = replay.snapshot();
    replay.bind(0, Some(b"HeRo.TbL"), a_token, &mut read);
    out[2] = replay.snapshot();
    replay.bind(0, Some(b""), a_token, &mut read);
    out[3] = replay.snapshot();
    replay.prime(1);
    replay.bind(1, Some(b"m1.tbl"), b_token, &mut read);
    out[4] = replay.snapshot();
    replay.prime(0);
    replay.update(0, 1, a_token);
    out[5] = replay.snapshot();
    let row = replay
        .cache
        .profile_mut(1)
        .unwrap()
        .physical_row_mut(FIRST_KEY)
        .unwrap();
    row[0x80 / 4] = 1;
    row[0x84 / 4] = stamp;
    replay.update(1, 1, b_token);
    out[6] = replay.snapshot();
    replay.prime(1);
    replay.update(1, 2, b_token);
    out[7] = replay.snapshot();
    replay.bind(0, Some(b"m2.tbl"), a_token, &mut read);
    out[8] = replay.snapshot();
    out
}

#[test]
fn cache_hits_leave_owner_pose_and_only_adoption_resets_shared_rows() {
    let mut loads = Vec::new();
    let out = replay([0x11, 0x22, 7000], |name| {
        loads.push(name.to_vec());
        b"KEY SCAN_NULL SCAN_W_1 1 CICLS_MULTIGUN MCMD_SELECT 1 1 MAN_WRAP 0 0".to_vec()
    });
    assert_eq!(loads, [b"hero.tbl".as_slice(), b"M1.TBL", b"m2.tbl"]);
    assert_eq!(out[1], out[2]);
    assert_eq!(&out[4][27..30], &[0, 0x11, 0]);
    assert_eq!(&out[5][32..], &[0xbeef_0000, 0xbeef_0001, 0xbeef_0002]);
    assert_eq!(&out[6][28..], &[0x22, 0, 0, 7000, 0, 0, 0]);
    assert_eq!(&out[7][32..], &[0xbeef_0000, 0xbeef_0001, 0xbeef_0002]);
    assert_eq!(&out[8][26..32], &[3, 0, 0x22, 0x11, 0, 7000]);
}

#[test]
#[ignore = "requires the GOG World3D DLL and stock TBL profiles plus the x86 cache oracle"]
fn cache_binding_and_adoption_match_original() {
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_PROFILE_CACHE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world3d_manual_profile_cache.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.current_dir(&root).arg(root.join("World3D.dll"));
    let cases = [
        [0x11, 0x22, 7000],
        [0, 0xffff_ffff, 0],
        [0xffff_ffff, 0, 0xffff_ffff],
        [0x8000_0000, 0x1111, 0xcafe_f00d],
    ];
    let packets: Vec<_> = cases
        .iter()
        .map(|case| {
            let mut bytes = case
                .iter()
                .copied()
                .flat_map(u32::to_le_bytes)
                .collect::<Vec<_>>();
            bytes.resize(REQUEST + RESPONSE, 0);
            bytes
        })
        .collect();
    let native = crate::oracle::standalone_results(command, REQUEST, RESPONSE, &packets);
    for (case, (_, bytes)) in cases.into_iter().zip(native) {
        let expected = replay(case, |name| {
            let mut name = name.to_vec();
            name.make_ascii_lowercase();
            std::fs::read(root.join(String::from_utf8(name).unwrap())).unwrap()
        });
        for (t, (step, actual)) in bytes[REQUEST..]
            .chunks_exact(4 * SNAPSHOT_WORDS)
            .zip(expected)
            .enumerate()
        {
            let native = std::array::from_fn(|i| {
                u32::from_le_bytes(step[4 * i..4 * i + 4].try_into().unwrap())
            });
            assert_eq!(actual, native, "case {case:x?}, step {t}");
        }
    }
}
