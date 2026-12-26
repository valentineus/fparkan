use super::*;
use fparkan_world::{
    manual_axis::{ManualAxisManager, ManualAxisOverride},
    manual_flags::ManualFlagState,
    manual_keyboard::{
        modifiers::ManualModifierLink,
        owner::{ManualOwnerContext, ManualOwnerDevice, ManualOwnerWorld},
    },
    manual_profile::{bind_manual_profile_b3e0, ManualProfileCache},
    InputSnapshot,
};
use std::{convert::Infallible, path::PathBuf, process::Command};

const MAN_WORDS: usize = 0x170 / 4;
const PROFILE_WORDS: usize = 0xc7a4 / 4;
const SNAPSHOT_WORDS: usize = MAN_WORDS + PROFILE_WORDS + 4;
const KEY: ManualModifierLink = ManualModifierLink {
    source: ManualOwnerDevice::Keyboard,
    physical_index: 0,
};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Direct,
    Miss,
    WriteOnMiss,
    Swap,
}

struct Scene {
    mode: Mode,
    present: bool,
    selectors: Vec<u32>,
    actors: Vec<u32>,
}

impl ManualAttachmentScene<u32, u32> for Scene {
    type Error = Infallible;

    fn outer(&mut self, actor: u32) -> Result<u32, Self::Error> {
        self.actors.push(actor);
        Ok(u32::from(actor == 1 && self.mode != Mode::Direct) * 0x100)
    }

    fn token_slot(&mut self, actor: u32, offset: u32) -> Result<u32, Self::Error> {
        assert_eq!(offset, 0x1c0);
        assert_eq!(actor, 1);
        Ok(if self.present { 0xabcd_1234 } else { 0 })
    }

    fn control_slot(&mut self, actor: u32, offset: u32) -> Result<Option<u32>, Self::Error> {
        assert_eq!(offset, 0x320);
        Ok(match actor {
            1 if self.present => Some(1),
            1 => None,
            2 => Some(2),
            _ => unreachable!(),
        })
    }

    fn delegate_token(
        &mut self,
        outer: u32,
        iid: u32,
        actor: &mut u32,
        out: &mut u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!((outer, iid), (0x100, 0x0a));
        self.selectors.push(iid);
        if self.mode == Mode::WriteOnMiss {
            *out = 0xface_1234;
        }
        if self.mode == Mode::Swap {
            *actor = 2;
        }
        Ok(0)
    }

    fn delegate_control(
        &mut self,
        outer: u32,
        iid: u32,
        _: &mut u32,
        out: &mut Option<u32>,
    ) -> Result<u32, Self::Error> {
        assert_eq!((outer, iid), (0x100, 0x202));
        self.selectors.push(iid);
        if self.mode == Mode::WriteOnMiss {
            *out = Some(2);
        }
        Ok(0)
    }
}

struct Fixture {
    owner: ManualOwnerState,
    attachment: ManualOwnerAttachment<u32, u32>,
    profiles: ManualProfileCache,
    scene: Scene,
    opaque_man: Vec<u32>,
}

impl Fixture {
    fn new(table: &[u8], opaque_man: &[u32]) -> Self {
        assert_eq!(opaque_man.len(), MAN_WORDS);
        assert_eq!(&opaque_man[..6], &[0x20b14, 0x20b0c, 1, 0, 0, 0]);
        let mut owner = ManualOwnerState::from_b270(ManualFlagState {
            rows: std::array::from_fn(|i| (0xdead_0000 + i as u32).to_le_bytes()),
            owner_pose_words: [0; 2],
            owner_pose_bytes: [0; 2],
            owner_pose_reference: 0,
            device_pose_pending: 0,
        });
        let mut world = ManualOwnerWorld {
            input_serial: 0,
            shared_input_words: [0; 3],
        };
        let mut input = InputSnapshot::default();
        let mut profiles = ManualProfileCache::default();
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
        bind_manual_profile_b3e0(
            &mut ManualOwnerContext {
                owner: &mut owner,
                world: &mut world,
                input: &mut input,
                rows: &mut profiles,
            },
            Some(b"m1.tbl"),
            0x1234_5678,
            &mut axis,
            |name, profile| profile.load_b4d0(name, table, 0),
        )
        .unwrap();
        let profile = profiles.profile_mut(0).unwrap();
        let key = profile
            .rows(ManualOwnerDevice::Keyboard)
            .enumerate()
            .find_map(|(i, row)| {
                (row[0x64 / 4] == 2 && row[0x68 / 4] == 13 && row[0x70 / 4] == 1)
                    .then_some(i as u32)
            })
            .unwrap();
        let row = profile
            .physical_row_mut(ManualModifierLink {
                physical_index: key,
                ..KEY
            })
            .unwrap();
        row[0x80 / 4] = 1;
        row[0x84 / 4] = 0x8765_4321;
        Self {
            owner,
            profiles,
            opaque_man: opaque_man.to_vec(),
            attachment: ManualOwnerAttachment {
                actor: 1,
                control: None,
                token: 0,
            },
            scene: Scene {
                mode: Mode::Direct,
                present: true,
                selectors: Vec::new(),
                actors: Vec::new(),
            },
        }
    }

    fn fire(&mut self, argument: u32) -> u32 {
        manual_owner_attachment_b300(
            &mut self.owner,
            &mut self.attachment,
            &mut self.profiles,
            argument,
            &mut self.scene,
        )
        .unwrap()
    }

    fn snapshot(&mut self, eax: u32) -> Vec<u32> {
        let mut out = self.opaque_man.clone();
        out[2] = self.attachment.actor;
        out[3] = self.attachment.control.unwrap_or(0);
        out[4] = self.attachment.token;
        out[5] = self.owner.profile_id as u32;
        for (i, row) in self.owner.flags.rows.iter().enumerate() {
            out[0x58 / 4 + i] = u32::from_le_bytes(*row);
        }
        out.extend(self.profiles.profile(0).unwrap().words());
        out.push(eax);
        out.push(self.scene.selectors.len() as u32);
        for i in 0..2 {
            out.push(self.scene.selectors.get(i).copied().unwrap_or(0));
        }
        self.scene.selectors.clear();
        assert_eq!(out.len(), SNAPSHOT_WORDS);
        out
    }
}

fn replay(table: &[u8], baseline: &[u32]) -> Vec<Vec<u32>> {
    let mut f = Fixture::new(table, baseline);
    let mut out = vec![f.snapshot(0)];
    let eax = f.fire(0);
    out.push(f.snapshot(eax));
    f.scene.present = false;
    let eax = f.fire(0);
    out.push(f.snapshot(eax));
    f.scene.present = true;
    assert_eq!(f.fire(0), 1);
    f.scene.mode = Mode::Miss;
    let eax = f.fire(0);
    out.push(f.snapshot(eax));
    f.scene.mode = Mode::WriteOnMiss;
    let eax = f.fire(0);
    out.push(f.snapshot(eax));
    f.scene.mode = Mode::Swap;
    f.scene.actors.clear();
    let eax = f.fire(0);
    assert_eq!(f.scene.actors, [1, 2]);
    out.push(f.snapshot(eax));
    let eax = f.fire(1);
    out.push(f.snapshot(eax));
    f.owner.profile_id = -1;
    f.owner.flags.rows[0x45] = 0x4235_0289u32.to_le_bytes();
    let eax = f.fire(0x8000_0000);
    out.push(f.snapshot(eax));
    out
}

const TABLE: &[u8] = b"KEY SCAN_NULL SCAN_W_1 1 CICLS_MULTIGUN MCMD_SELECT 0 1 0 0 0\n";

#[test]
fn attachment_queries_and_reset_preserve_native_order_and_pending() {
    let mut baseline = [0; MAN_WORDS];
    baseline[0] = 0x20b14;
    baseline[1] = 0x20b0c;
    baseline[2] = 1;
    let out = replay(TABLE, &baseline);
    assert_eq!(&out[1][2..6], &[1, 1, 0xabcd_1234, 0]);
    assert_eq!(&out[2][2..6], &[1, 0, 0, 0]);
    assert_eq!(&out[3][2..6], &[1, 1, 0xabcd_1234, 0]);
    assert_eq!(&out[4][2..6], &[1, 2, 0xface_1234, 0]);
    assert_eq!(&out[5][2..6], &[2, 2, 0xface_1234, 0]);
    assert_eq!(&out[4][MAN_WORDS + PROFILE_WORDS..], &[0, 2, 0xa, 0x202]);
    assert_eq!(&out[5][MAN_WORDS + PROFILE_WORDS..], &[1, 1, 0xa, 0]);
    for stage in [6, 7] {
        assert!(out[stage][0x58 / 4..0x170 / 4]
            .iter()
            .all(|&word| word == 0x0001_0101));
        let row = MAN_WORDS + 0x28 / 4;
        assert_eq!(
            &out[stage][row + 0x80 / 4..row + 0x88 / 4],
            &[1, 0x8765_4321]
        );
        assert_eq!(out[stage][MAN_WORDS + 0x20 / 4], 0xface_1234);
    }
    assert_eq!(out[7][MAN_WORDS + PROFILE_WORDS], u32::MAX);
}

#[test]
fn missing_profile_preserves_the_prior_row_writes() {
    let mut baseline = [0; MAN_WORDS];
    baseline[0] = 0x20b14;
    baseline[1] = 0x20b0c;
    baseline[2] = 1;
    let mut f = Fixture::new(TABLE, &baseline);
    f.owner.profile_id = 1;
    let result = manual_owner_attachment_b300(
        &mut f.owner,
        &mut f.attachment,
        &mut f.profiles,
        1,
        &mut f.scene,
    );
    assert_eq!(
        result,
        Err(ManualAttachmentError::MissingProfile { profile: 1 })
    );
    assert!(f.owner.flags.rows.iter().all(|row| *row == [1, 1, 1, 0]));
    assert_eq!(
        f.profiles.profile(0).unwrap().words()[0x20 / 4],
        0x1234_5678
    );
}

#[test]
#[ignore = "requires GOG AniMesh.dll, World3D.dll, m1.tbl and the x86 attachment oracle"]
fn attachment_matches_native_man_profile_and_eax() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_ANIMESH_MANUAL_ATTACHMENT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_manual_attachment.exe")
        });
    let mut command = Command::new(exe);
    command
        .current_dir(&root)
        .arg(root.join("AniMesh.dll"))
        .arg(root.join("World3D.dll"));
    let response = 8 * SNAPSHOT_WORDS * 4;
    let mut packet = vec![0; 4 + response];
    packet[..4].copy_from_slice(&1u32.to_le_bytes());
    let replies = crate::oracle::standalone_results(command, 4, response, &[packet]);
    let bytes = &replies[0].1[4..];
    let native: Vec<Vec<u32>> = bytes
        .chunks_exact(SNAPSHOT_WORDS * 4)
        .map(|stage| {
            stage
                .chunks_exact(4)
                .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
                .collect()
        })
        .collect();
    let table = std::fs::read(root.join("m1.tbl")).unwrap();
    // Preserve opaque MAN fields from the initial native image. All fields
    // touched by B300 and the entire profile are independently replayed.
    let rust = replay(&table, &native[0][..MAN_WORDS]);
    assert_eq!(native.len(), rust.len());
    for (stage, (native, rust)) in native.iter().zip(rust).enumerate() {
        for (word, (&expected, actual)) in native.iter().zip(rust).enumerate() {
            assert_eq!(
                actual,
                expected,
                "stage {stage}, word {word:#x}, byte {:#x}",
                word * 4
            );
        }
    }
}
