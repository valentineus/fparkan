use super::*;
use crate::input::{
    manual_flags::ManualFlagState,
    manual_keyboard::owner::{ManualOwnerDevice, ManualOwnerWorld},
    InputSnapshot,
};
use std::{path::PathBuf, process::Command};

#[path = "../../../../../../../tools/oracle/property.rs"]
mod property;

const COUNTS: [[usize; 3]; 3] = [[26, 8, 4], [31, 8, 4], [35, 8, 4]];
const DIGIT_ONE: [usize; 3] = [15, 20, 24];
const DEVICES: [ManualOwnerDevice; 3] = [
    ManualOwnerDevice::Keyboard,
    ManualOwnerDevice::Mouse,
    ManualOwnerDevice::Joystick,
];
const REQUEST: usize = 6 * 4;
const SNAPSHOT: usize = 16 + 2 * 128;
const RESPONSE: usize = (4 + 5 * SNAPSHOT) * 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Pending {
    active: u32,
    stamp: u32,
}

struct Profile {
    token: u32,
    rows: [Vec<Pending>; 3],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Call {
    Store(i32, u32),
    Visit(i32, ManualOwnerDevice),
}

struct Profiles {
    entries: [Profile; 3],
    fail_store: bool,
    fail_visit: Option<ManualOwnerDevice>,
    calls: Vec<Call>,
}

impl Profiles {
    fn new(seed: u32) -> Self {
        let mut ordinal = 0u32;
        let entries = std::array::from_fn(|profile| {
            let rows = std::array::from_fn(|device| {
                (0..COUNTS[profile][device])
                    .map(|_| {
                        let raw = seed.wrapping_add(ordinal) & 3;
                        let active = if raw == 3 { u32::MAX } else { raw };
                        let stamp = seed ^ 0x9e37_79b9u32.wrapping_mul(ordinal.wrapping_add(1));
                        ordinal += 1;
                        Pending { active, stamp }
                    })
                    .collect()
            });
            Profile {
                token: seed ^ (0x25b7_0000 + profile as u32),
                rows,
            }
        });
        assert_eq!(ordinal, 128);
        Self {
            entries,
            fail_store: false,
            fail_visit: None,
            calls: Vec::new(),
        }
    }
}

impl ManualOwnerRows for Profiles {
    fn visit_pending(
        &mut self,
        profile: i32,
        device: ManualOwnerDevice,
        visit: &mut dyn FnMut(&mut u32),
    ) -> bool {
        self.calls.push(Call::Visit(profile, device));
        if self.fail_visit == Some(device) {
            return false;
        }
        let Some(profile) = self.entries.get_mut(profile as usize) else {
            return false;
        };
        let index = match device {
            ManualOwnerDevice::Keyboard => 0,
            ManualOwnerDevice::Mouse => 1,
            ManualOwnerDevice::Joystick => 2,
        };
        for row in &mut profile.rows[index] {
            visit(&mut row.active);
        }
        true
    }
}

impl ManualOwnerProfileTokens for Profiles {
    fn store_owner_token(&mut self, profile: i32, token: u32) -> bool {
        self.calls.push(Call::Store(profile, token));
        if self.fail_store {
            return false;
        }
        let Some(profile) = self.entries.get_mut(profile as usize) else {
            return false;
        };
        profile.token = token;
        true
    }
}

fn owner(profile: i32, seed: u32, gate: u8) -> ManualOwnerState {
    let mut owner = ManualOwnerState::from_b270(ManualFlagState {
        rows: [[0x91; 4]; 0x46],
        owner_pose_words: [seed ^ 0x1234_5678, seed ^ 0xaabb_ccdd],
        owner_pose_bytes: ((seed ^ 0xab10) as u16).to_le_bytes(),
        owner_pose_reference: seed ^ 0x6789_1011,
        device_pose_pending: 0xa5,
    });
    owner.profile_id = profile;
    owner.dispatch = gate;
    owner.owner_time = 0x1234;
    owner.input_serial = 0x5678;
    owner.timer_34 = 17;
    owner.timer_38 = 19;
    owner
}

fn snapshot(
    a: &ManualOwnerState,
    b: &ManualOwnerState,
    world: &ManualOwnerWorld,
    profiles: &Profiles,
) -> Vec<u32> {
    let mut out = Vec::with_capacity(SNAPSHOT);
    for owner in [a, b] {
        out.extend([
            u32::from(owner.dispatch),
            owner.flags.owner_pose_words[0],
            owner.flags.owner_pose_words[1],
            u32::from(u16::from_le_bytes(owner.flags.owner_pose_bytes)),
            owner.flags.owner_pose_reference,
        ]);
    }
    out.extend(profiles.entries.iter().map(|profile| profile.token));
    out.extend(world.shared_input_words);
    for profile in &profiles.entries {
        for rows in &profile.rows {
            for row in rows {
                out.extend([row.active, row.stamp]);
            }
        }
    }
    assert_eq!(out.len(), SNAPSHOT);
    out
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[4 * index..4 * index + 4].try_into().unwrap())
}

fn put(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn packet(profile: u32, token_a: u32, token_b: u32, seed: u32, gate_a: u8, gate_b: u8) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for word in [
        profile,
        token_a,
        token_b,
        seed,
        u32::from(gate_a),
        u32::from(gate_b),
    ] {
        put(&mut bytes, word);
    }
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let profile = word(bytes, 0) as i32;
    let token_a = word(bytes, 1);
    let token_b = word(bytes, 2);
    let seed = word(bytes, 3);
    let mut a = owner(profile, seed, word(bytes, 4) as u8);
    let mut b = owner(profile, !seed, word(bytes, 5) as u8);
    let mut profiles = Profiles::new(seed);
    let mut world = ManualOwnerWorld {
        input_serial: 0,
        shared_input_words: std::array::from_fn(|i| seed.wrapping_add(i as u32 + 1)),
    };
    let mut input = InputSnapshot::default();
    let mut out = Vec::with_capacity(RESPONSE);
    let mut snapshots = Vec::new();
    let mut eax = [0; 4];
    snapshots.extend(snapshot(&a, &b, &world, &profiles));
    let a_ptr = std::ptr::from_mut(&mut a);
    assert!(std::ptr::eq(disable_manual_owner_f0a0(&mut a), a_ptr));
    eax[0] = 1;
    snapshots.extend(snapshot(&a, &b, &world, &profiles));
    eax[1] = enable_manual_owner_f0b0(
        &mut ManualOwnerContext {
            owner: &mut a,
            world: &mut world,
            input: &mut input,
            rows: &mut profiles,
        },
        token_a,
    )
    .unwrap();
    snapshots.extend(snapshot(&a, &b, &world, &profiles));
    let row = &mut profiles.entries[profile as usize].rows[0][DIGIT_ONE[profile as usize]];
    row.active = 1;
    row.stamp = seed ^ 0x02d1_03a9;
    let b_ptr = std::ptr::from_mut(&mut b);
    assert!(std::ptr::eq(disable_manual_owner_f0a0(&mut b), b_ptr));
    eax[2] = 1;
    snapshots.extend(snapshot(&a, &b, &world, &profiles));
    eax[3] = enable_manual_owner_f0b0(
        &mut ManualOwnerContext {
            owner: &mut b,
            world: &mut world,
            input: &mut input,
            rows: &mut profiles,
        },
        token_b,
    )
    .unwrap();
    snapshots.extend(snapshot(&a, &b, &world, &profiles));
    for word in eax.into_iter().chain(snapshots) {
        put(&mut out, word);
    }
    assert_eq!(out.len(), RESPONSE);
    bytes[REQUEST..].copy_from_slice(&out);
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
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
    command
        .current_dir(&root)
        .arg(root.join("World3D.dll"))
        .arg("--owner-gates");
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn fixed_packets() -> Vec<Vec<u8>> {
    let seeds = [
        0,
        1,
        2,
        3,
        4,
        0x8000_0000,
        u32::MAX,
        u32::MAX - 1,
        0x1234_5678,
        0xaabb_ccdd,
        0x25b7_0000,
    ];
    let gates = [
        (0, 0),
        (0, 255),
        (255, 0),
        (1, 1),
        (2, 254),
        (255, 255),
        (1, 0),
        (0, 1),
        (127, 128),
        (2, 2),
        (1, 255),
    ];
    let mut cases = Vec::new();
    for profile in 0..3 {
        for (i, seed) in seeds.into_iter().enumerate() {
            let (a, b) = gates[i];
            cases.push(packet(profile, seed, !seed, seed, a, b));
            cases.push(packet(profile, seed, seed, !seed, b, a));
        }
    }
    assert_eq!(cases.len(), 66);
    cases
}

#[test]
fn shared_profile_tokens_and_rows_follow_both_owners() {
    for profile in 0..3 {
        let mut bytes = packet(profile, 0x1234, 0x5678, 0, 7, 255);
        run_packet(&mut bytes);
        let response = &bytes[REQUEST..];
        assert_eq!(
            [
                word(response, 0),
                word(response, 1),
                word(response, 2),
                word(response, 3)
            ],
            [1, profile * 0xc7a4, 1, profile * 0xc7a4]
        );
        let snapshot = |step: usize, index: usize| word(response, 4 + step * SNAPSHOT + index);
        assert_eq!(snapshot(0, 0), 7);
        assert_eq!(snapshot(1, 0), 0);
        assert_eq!(snapshot(1, 1), 0x1234_5678);
        assert_eq!(snapshot(2, 0), 1);
        assert_eq!(snapshot(2, 10 + profile as usize), 0x1234);
        let preceding: usize = COUNTS[..profile as usize].iter().flatten().sum();
        let row = 16 + 2 * (preceding + DIGIT_ONE[profile as usize]);
        assert_eq!(snapshot(3, row), 1);
        assert_eq!(snapshot(3, row + 1), 0x02d1_03a9);
        assert_eq!(snapshot(4, row), 0);
        assert_eq!(snapshot(4, row + 1), 0x02d1_03a9);
        assert_eq!(snapshot(4, 10 + profile as usize), 0x5678);
    }
}

#[test]
fn errors_preserve_the_prefix_and_old_gate() {
    for failure in 0..3 {
        let mut owner = owner(if failure == 0 { -1 } else { 1 }, 7, 0x91);
        let mut world = ManualOwnerWorld {
            input_serial: 42,
            shared_input_words: [1, 2, 3],
        };
        let mut profiles = Profiles::new(1);
        profiles.fail_store = failure == 1;
        profiles.fail_visit = (failure == 2).then_some(ManualOwnerDevice::Mouse);
        let mut input = InputSnapshot::default();
        let result = enable_manual_owner_f0b0(
            &mut ManualOwnerContext {
                owner: &mut owner,
                world: &mut world,
                input: &mut input,
                rows: &mut profiles,
            },
            0xfeed_beef,
        );
        assert_eq!(owner.dispatch, 0x91);
        assert_eq!(owner.flags.owner_pose_words, [0; 2]);
        assert_eq!(owner.flags.owner_pose_bytes, [0; 2]);
        assert_eq!(owner.flags.owner_pose_reference, 0);
        assert_eq!(owner.flags.device_pose_pending, 0xa5);
        match failure {
            0 => {
                assert_eq!(
                    result,
                    Err(ManualOwnerGateError::MissingTokenProfile { profile: -1 })
                );
                assert!(profiles.calls.is_empty());
                assert_eq!(world.shared_input_words, [1, 2, 3]);
            }
            1 => {
                assert_eq!(
                    result,
                    Err(ManualOwnerGateError::MissingTokenProfile { profile: 1 })
                );
                assert_eq!(profiles.calls, [Call::Store(1, 0xfeed_beef)]);
                assert_eq!(world.shared_input_words, [1, 2, 3]);
            }
            2 => {
                assert_eq!(
                    result,
                    Err(ManualOwnerGateError::Reset(MissingManualOwnerProfile {
                        profile: 1,
                        device: ManualOwnerDevice::Mouse
                    }))
                );
                assert_eq!(
                    profiles.calls,
                    [
                        Call::Store(1, 0xfeed_beef),
                        Call::Visit(1, DEVICES[0]),
                        Call::Visit(1, DEVICES[1])
                    ]
                );
                assert_eq!(profiles.entries[1].token, 0xfeed_beef);
                assert_eq!(world.shared_input_words, [0; 3]);
                assert!(profiles.entries[1].rows[0]
                    .iter()
                    .all(|row| row.active != 1));
            }
            _ => unreachable!(),
        }
    }
}

#[test]
#[ignore = "requires x86 keyboard oracle --owner-gates and original GOG World3D.dll and TBL"]
fn fixed_matches_original() {
    let inputs = fixed_packets();
    for (input, (eax, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), eax);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires x86 keyboard oracle --owner-gates and original GOG World3D.dll and TBL"]
fn generated_matches_original() {
    use proptest::{prelude::*, sample};
    let word = || prop_oneof![3 => sample::select(vec![0, 1, 2, 3, 0x8000_0000, u32::MAX]), 2 => any::<u32>()];
    let gate =
        || prop_oneof![3 => sample::select(vec![0u8, 1, 2, 127, 128, 255]), 2 => any::<u8>()];
    let strategy = (
        (0u32..3, word(), word(), word(), gate(), gate()),
        any::<bool>(),
    )
        .prop_map(|((profile, a, mut b, seed, ga, gb), equal)| {
            if equal {
                b = a;
            }
            (profile, a, b, seed, ga, gb)
        })
        .boxed();
    for seed in [property::seed(0xf0b0), 0] {
        property::compare(
            "World3D.dll RVA 0xf0a0 and 0xf0b0",
            seed,
            1024,
            strategy.clone(),
            |(profile, a, b, seed, ga, gb)| packet(profile, a, b, seed, ga, gb),
            native,
            run_packet,
        );
    }
}
