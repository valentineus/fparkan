use super::{
    camera_motion_offset_234c0, camera_motion_update_23ab0, cubic_power_33460, CameraMotion,
    CameraMotionError,
};
use crate::X87Stack;

mod live;

const INITIAL: CameraMotion = CameraMotion {
    time_origin: 0x3f80_0000,
    power: 0x4040_0000,
    frequency: 0x4040_0000,
    transition_seconds: 0x4020_0000,
    target: [0x3f80_0000, 0xc000_0000, 0x4040_0000],
    offset: [0x4080_0000, 0xc0a0_0000, 0x40c0_0000],
    previous: [0x4110_0000, 0xc120_0000, 0x4130_0000],
    transitioning: 0,
};

enum Expected {
    Refresh(u32, [u32; 3]),
    Finish(u32),
    Unchanged,
}

fn check(motion: &mut CameraMotion, clock: u32, vector: [u32; 3], action: Expected, status: u16) {
    let mut expected = *motion;
    match action {
        Expected::Refresh(time, half) => {
            expected.time_origin = time;
            expected.previous = expected.offset;
            expected.target = half;
            expected.transitioning = 1;
        }
        Expected::Finish(time) => {
            expected.time_origin = time;
            expected.previous = expected.offset;
            expected.target = expected.offset;
            expected.transitioning = 0;
        }
        Expected::Unchanged => {}
    }
    let mut stack = X87Stack::EMPTY;
    camera_motion_update_23ab0(motion, &mut stack, clock, vector);
    assert_eq!(*motion, expected);
    assert_eq!(stack.status, status);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
}

#[test]
fn native_boundary_words_and_status() {
    let cases = [
        (
            0x449a_5000,
            [0x3f80_0000, 0xc000_0000, 0x4040_0000],
            0,
            Expected::Refresh(0x3f9e_0419, [0x3f00_0000, 0xbf80_0000, 0x3fc0_0000]),
            0x0020,
        ),
        (
            0x447a_0000,
            [0x3f0c_378b, 0, 0],
            0x80,
            Expected::Finish(0x3f80_0000),
            0x0120,
        ),
        (
            0x447a_0000,
            [0x3f0c_378c, 0, 0],
            0,
            Expected::Refresh(0x3f80_0000, [0x3e8c_378c, 0, 0]),
            0x4020,
        ),
        (
            0x447a_0000,
            [0x3f0c_378d, 0, 0],
            0,
            Expected::Refresh(0x3f80_0000, [0x3e8c_378d, 0, 0]),
            0x0020,
        ),
        (
            0x447a_0000,
            [0x3ea1_e893, 0x3ea1_e89b, 0x3ea1_e8a3],
            1,
            Expected::Finish(0x3f80_0000),
            0x0120,
        ),
        (
            0x447a_0000,
            [0x3ea1_e893, 0x3ea1_e89c, 0x3ea1_e8a2],
            1,
            Expected::Refresh(0x3f80_0000, [0x3e21_e893, 0x3e21_e89c, 0x3e21_e8a2]),
            0x4020,
        ),
        (
            0xc37a_0000,
            [0x8000_0000, 0, 0x8000_0000],
            0x80,
            Expected::Finish(0xbe80_0000),
            0x0120,
        ),
        (
            0x40a0_0000,
            [1, 0x8000_0001, 0x007f_ffff],
            0xff,
            Expected::Finish(0x3ba3_d70b),
            0x0122,
        ),
        (
            0x42c8_0000,
            [0x7fc1_2345, 0, 0],
            0x80,
            Expected::Finish(0x3dcc_cccd),
            0x4521,
        ),
        (
            0x42c8_0000,
            [0xffc1_2345, 0, 0],
            0,
            Expected::Unchanged,
            0x4521,
        ),
        (
            0x8000_0000,
            [0x4000_0000, 0x8000_0000, 0x8000_0001],
            0,
            Expected::Refresh(0x8000_0000, [0x3f80_0000, 0x8000_0000, 0x8000_0000]),
            0x0032,
        ),
        (
            0x40a0_0000,
            [0x4000_0000, 0x007f_ffff, 0x8000_0001],
            0,
            Expected::Refresh(0x3ba3_d70b, [0x3f80_0000, 0x0040_0000, 0x8000_0000]),
            0x0032,
        ),
        (
            0,
            [0x7f80_0000, 0, 0],
            0,
            Expected::Refresh(0, [0x7f80_0000, 0, 0]),
            0,
        ),
    ];
    for (clock, vector, active, action, status) in cases {
        let mut motion = CameraMotion {
            transitioning: active,
            ..INITIAL
        };
        check(&mut motion, clock, vector, action, status);
    }
}

#[test]
fn native_linked_high_high_low_low_high() {
    let mut motion = INITIAL;
    for (clock, vector, action, status) in [
        (
            0x447a_0000,
            [0x4000_0000, 0x4080_0000, 0xc0c0_0000],
            Expected::Refresh(0x3f80_0000, [0x3f80_0000, 0x4000_0000, 0xc040_0000]),
            0x0020,
        ),
        (
            0x4482_0000,
            [0x4080_0000, 0xc100_0000, 0x4140_0000],
            Expected::Refresh(0x3f85_1eb9, [0x4000_0000, 0xc080_0000, 0x40c0_0000]),
            0x0020,
        ),
        (
            0x42c8_0000,
            [0x3dcc_cccd, 0, 0],
            Expected::Finish(0x3dcc_cccd),
            0x0120,
        ),
        (0xc248_0000, [0, 0, 0], Expected::Unchanged, 0x0120),
        (
            0x451c_4000,
            [0x3f80_0000, 0xc000_0000, 0x4040_0000],
            Expected::Refresh(0x4020_0000, [0x3f00_0000, 0xbf80_0000, 0x3fc0_0000]),
            0x0020,
        ),
    ] {
        check(&mut motion, clock, vector, action, status);
    }
}

#[test]
fn occupied_stack_survives_update() {
    let mut motion = INITIAL;
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3fc0_0000);
    camera_motion_update_23ab0(
        &mut motion,
        &mut stack,
        0x449a_5000,
        [0x3f80_0000, 0xc000_0000, 0x4040_0000],
    );
    assert_eq!(stack.status, 0x3820);
    assert_eq!(stack.tags, 0x3fff);
    assert_eq!(stack.st[0], [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0x3f]);
    assert_eq!(motion.time_origin, 0x3f9e_0419);
}

const EVALUATION: CameraMotion = CameraMotion {
    time_origin: 0x3f80_0000,
    power: 0x4040_0000,
    frequency: 0x4040_0000,
    transition_seconds: 0x4020_0000,
    target: [0x3e4c_cccd, 0x3ecc_cccd, 0x3f19_999a],
    offset: [0x3dcc_cccd, 0x3e4c_cccd, 0x3e99_999a],
    previous: [0x3f00_0000, 0x3f19_999a, 0x3f33_3333],
    transitioning: 0,
};

fn check_offset(
    motion: &mut CameraMotion,
    stack: &mut X87Stack,
    clock: u32,
    expected_offset: [u32; 3],
    status: u16,
) {
    let expected = CameraMotion {
        offset: expected_offset,
        ..*motion
    };
    camera_motion_offset_234c0(motion, stack, clock, true).unwrap();
    assert_eq!(*motion, expected, "clock {clock:#010x}");
    assert_eq!(stack.status, status, "clock {clock:#010x}");
    assert_eq!(stack.tags, X87Stack::EMPTY.tags, "clock {clock:#010x}");
}

#[test]
fn evaluation_offset_matches_native_pre_cpt() {
    for (mut motion, clock, offset, status) in [
        (
            EVALUATION,
            0x448c_a000,
            [0x3def_3173, 0x3e6f_3173, 0x3eb3_6517],
            0x0020,
        ),
        (
            CameraMotion {
                power: 0x3f80_0000,
                ..EVALUATION
            },
            0x448c_a000,
            [0x3e17_5d4b, 0x3e97_5d4b, 0x3ee3_0bf1],
            0x0020,
        ),
        (
            CameraMotion {
                target: [0x7fc1_2345, 0x3ecc_cccd, 0x3f19_999a],
                ..EVALUATION
            },
            0x448c_a000,
            [0x7fc1_2345, 0x3e6f_3173, 0x3eb3_6517],
            0x0020,
        ),
        (EVALUATION, 0, [0x7f80_0000; 3], 0x0024),
        (
            CameraMotion {
                time_origin: 0x4040_0000,
                ..EVALUATION
            },
            0,
            [0x3075_d76a, 0x30f5_d76a, 0x3138_6190],
            0x0020,
        ),
        (
            CameraMotion {
                target: [0; 3],
                offset: [0; 3],
                previous: [0; 3],
                ..EVALUATION
            },
            0x447a_0000,
            [0; 3],
            0x0020,
        ),
    ] {
        let mut stack = X87Stack::EMPTY;
        check_offset(&mut motion, &mut stack, clock, offset, status);
    }
    let mut motion = CameraMotion {
        transitioning: 1,
        ..EVALUATION
    };
    let mut stack = X87Stack::EMPTY;
    for (clock, offset) in [
        (0x447a_0000, EVALUATION.previous),
        (0x448b_0000, [0x3ef9_1e64, 0x3f17_4e66, 0x3f32_0d99]),
        (0x4499_0000, [0x3ef2_3cc9, 0x3f15_0333, 0x3f30_e800]),
        (0x459c_4000, [0x3ca3_d710, 0x3e8f_5c2a, 0x3f0a_3d71]),
    ] {
        check_offset(&mut motion, &mut stack, clock, offset, 0x0020);
    }
}

#[test]
fn evaluation_linked_setter_and_offset_match_native_pre_cpt() {
    let mut motion = CameraMotion {
        target: [0; 3],
        offset: [0; 3],
        previous: [0; 3],
        ..EVALUATION
    };
    let mut stack = X87Stack::EMPTY;
    camera_motion_update_23ab0(
        &mut motion,
        &mut stack,
        0x42e0_0000,
        [0x3f80_0000, 0xc000_0000, 0x4040_0000],
    );
    check_offset(&mut motion, &mut stack, 0x42e0_0000, [0; 3], 0x0020);
    check_offset(
        &mut motion,
        &mut stack,
        0x4360_0000,
        [0x3cb7_8035, 0xbd37_8035, 0x3d89_a028],
        0x0020,
    );
    camera_motion_update_23ab0(&mut motion, &mut stack, 0x43a8_0000, [0, 0, 0x4000_0000]);
    check_offset(
        &mut motion,
        &mut stack,
        0x43a8_0000,
        [0x3cb7_8035, 0xbd37_8035, 0x3d89_a028],
        0x0020,
    );
    check_offset(
        &mut motion,
        &mut stack,
        0x43e0_0000,
        [0x3caf_47ac, 0xbd2f_47ac, 0x3ddf_35dc],
        0x0020,
    );
    camera_motion_update_23ab0(&mut motion, &mut stack, 0x440c_0000, [0; 3]);
    check_offset(
        &mut motion,
        &mut stack,
        0x440c_0000,
        [0x3caf_47ac, 0xbd2f_47ac, 0x3ddf_35dc],
        0x0120,
    );
    // The native CPT suffix between these calls leaves SW=0020.
    // Its full execution will supply this state when the suffix is ported.
    stack.status = 0x0020;
    check_offset(
        &mut motion,
        &mut stack,
        0x44fa_0000,
        [0x3aa9_2d0f, 0xbb29_2d0f, 0x3bd7_6ff3],
        0x0020,
    );
}

#[test]
fn evaluation_gate_and_unsupported_crt_leave_state_unchanged() {
    let mut motion = EVALUATION;
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3fc0_0000);
    let before = stack;
    assert_eq!(
        camera_motion_offset_234c0(&mut motion, &mut stack, 0, false),
        Ok(())
    );
    assert_eq!(motion, EVALUATION);
    assert_eq!(stack, before);
    motion.power = 0x7fc1_2345;
    let before_motion = motion;
    assert_eq!(
        camera_motion_offset_234c0(&mut motion, &mut stack, 0x448c_a000, true),
        Err(CameraMotionError::UnsupportedPower(0x7fc1_2345))
    );
    assert_eq!((motion, stack), (before_motion, before));
    motion.power = 0x4040_0000;
    let before_motion = motion;
    assert!(matches!(
        camera_motion_offset_234c0(&mut motion, &mut stack, 0x7fc1_2345, true),
        Err(CameraMotionError::NonFinitePowerBase(_))
    ));
    assert_eq!((motion, stack), (before_motion, before));
}

#[test]
fn cubic_power_matches_native_bits_and_status() {
    // Control.dll RVA 0x33460, captured before and after the caller's FSTP m32.
    for (base, result, live_status, stored_status) in [
        (0, 0, 0x3820, 0x0020),
        (0x8000_0000, 0x8000_0000, 0x3820, 0x0020),
        (0x3f7f_ffff, 0x3f7f_fffd, 0x3820, 0x0020),
        (0xbf7f_ffff, 0xbf7f_fffd, 0x3820, 0x0020),
        (0x3f80_0000, 0x3f80_0000, 0x3800, 0),
        (0xbf80_0000, 0xbf80_0000, 0x3820, 0x0020),
        (0x3f80_0001, 0x3f80_0003, 0x3820, 0x0020),
        (0x3f90_0000, 0x3fb6_4000, 0x3820, 0x0020),
        (0xbf90_0000, 0xbfb6_4000, 0x3820, 0x0020),
        (1, 0, 0x3822, 0x0032),
        (0x8000_0001, 0x8000_0000, 0x3822, 0x0032),
        (0x7f7f_ffff, 0x7f80_0000, 0x3820, 0x0228),
        (0x3f80_624e, 0x3f81_27cd, 0x3820, 0x0020),
    ] {
        let mut stack = X87Stack::EMPTY;
        cubic_power_33460(&mut stack, base);
        assert_eq!(stack.status, live_status, "base {base:#010x}");
        assert_eq!(stack.fstp_m32(), result, "base {base:#010x}");
        assert_eq!(stack.status, stored_status, "base {base:#010x}");
        assert_eq!(stack.tags, X87Stack::EMPTY.tags, "base {base:#010x}");
    }
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn short(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}

fn motion_from_device(bytes: &[u8]) -> CameraMotion {
    CameraMotion {
        time_origin: word(bytes, 0xa0),
        power: word(bytes, 0xa4),
        frequency: word(bytes, 0xa8),
        transition_seconds: word(bytes, 0xac),
        target: std::array::from_fn(|i| word(bytes, 0xb0 + i * 4)),
        offset: std::array::from_fn(|i| word(bytes, 0xbc + i * 4)),
        previous: std::array::from_fn(|i| word(bytes, 0xc8 + i * 4)),
        transitioning: bytes[0xd4],
    }
}

fn write_motion(bytes: &mut [u8], motion: CameraMotion) {
    for (offset, value) in [
        (0xa0, motion.time_origin),
        (0xa4, motion.power),
        (0xa8, motion.frequency),
        (0xac, motion.transition_seconds),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, vector) in [
        (0xb0, motion.target),
        (0xbc, motion.offset),
        (0xc8, motion.previous),
    ] {
        for (i, value) in vector.into_iter().enumerate() {
            bytes[offset + 4 * i..offset + 4 * i + 4].copy_from_slice(&value.to_le_bytes());
        }
    }
    bytes[0xd4] = motion.transitioning;
}

// Device, owner, vector and the protected-mode FNSAVE register image.
const PACKET: usize = 548;
const OWNER: usize = 0xd8;
const VECTOR: usize = OWNER + 0xe8;
const STATUS: usize = VECTOR + 12;
const TAGS: usize = STATUS + 4;
const ST: usize = TAGS + 4;

fn put_word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(
    motion: CameraMotion,
    clock: u32,
    vector: [u32; 3],
    stack: X87Stack,
    salt: u32,
) -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..PACKET)
        .map(|i| (i as u32).wrapping_mul(37).wrapping_add(salt) as u8)
        .collect();
    put_word(&mut bytes, 0x3c, 0);
    write_motion(&mut bytes[..OWNER], motion);
    put_word(&mut bytes, OWNER + 0xe4, clock);
    for (i, value) in vector.into_iter().enumerate() {
        put_word(&mut bytes, VECTOR + i * 4, value);
    }
    put_word(&mut bytes, STATUS, u32::from(stack.status));
    put_word(&mut bytes, TAGS, u32::from(stack.tags));
    for (i, value) in stack.st.iter().enumerate() {
        bytes[ST + i * 10..ST + (i + 1) * 10].copy_from_slice(value);
    }
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), PACKET);
    let mut motion = motion_from_device(bytes);
    let clock = word(bytes, OWNER + 0xe4);
    let vector = std::array::from_fn(|i| word(bytes, VECTOR + i * 4));
    let mut stack = X87Stack {
        status: short(bytes, STATUS),
        tags: short(bytes, TAGS),
        st: std::array::from_fn(|i| bytes[ST + i * 10..ST + (i + 1) * 10].try_into().unwrap()),
    };
    camera_motion_update_23ab0(&mut motion, &mut stack, clock, vector);
    write_motion(&mut bytes[..OWNER], motion);
    put_word(bytes, STATUS, u32::from(stack.status));
    put_word(bytes, TAGS, u32::from(stack.tags));
    for (i, value) in stack.st.iter().enumerate() {
        bytes[ST + i * 10..ST + (i + 1) * 10].copy_from_slice(value);
    }
    0
}

#[test]
#[ignore = "requires the original 32-bit GOG Control.dll"]
fn camera_motion_matches_original() {
    use crate::oracle::compare_abi;
    let vectors = [
        [0x3f80_0000, 0xc000_0000, 0x4040_0000],
        [0x3f0c_378b, 0, 0],
        [0x3f0c_378c, 0, 0],
        [0x3f0c_378d, 0, 0],
        [0x3ea1_e893, 0x3ea1_e89b, 0x3ea1_e8a3],
        [0x3ea1_e893, 0x3ea1_e89c, 0x3ea1_e8a2],
        [0x8000_0000, 0, 0x8000_0000],
        [1, 0x8000_0001, 0x007f_ffff],
        [0x7fc1_2345, 0, 0],
        [0xffc1_2345, 0, 0],
        [0x7f80_0111, 0, 0],
        [0x4000_0000, 0x8000_0000, 0x8000_0001],
        [0x7f80_0000, 0, 0],
    ];
    let mut inputs = Vec::new();
    for vector in vectors {
        for active in [0, 1, 0x80, 0xff] {
            for clock in [0, 0x8000_0000, 0xc37a_0000, 0x447a_0000] {
                for occupied in [false, true] {
                    let mut stack = X87Stack::EMPTY;
                    if occupied {
                        stack.fld_m32(0x3f80_0000);
                    }
                    inputs.push(packet(
                        CameraMotion {
                            transitioning: active,
                            ..INITIAL
                        },
                        clock,
                        vector,
                        stack,
                        0x5a,
                    ));
                }
            }
        }
    }
    // Binary32 clocks produced by the u32-to-f32 conversion at 0x7830,
    // together with values around the 2^24 boundary.
    for clock in [
        0x4ca9_b6b8,
        0x4d32_f134,
        0x4d56_7f17,
        0x4b7f_ffff,
        0x4b80_0000,
        0x4b80_0001,
    ] {
        for vector in [[0x3f80_0000, 0xc000_0000, 0x4040_0000], [0, 0, 0]] {
            for occupied in [false, true] {
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.fld_m32(0x3fc0_0000);
                }
                inputs.push(packet(
                    CameraMotion {
                        transitioning: 1,
                        ..INITIAL
                    },
                    clock,
                    vector,
                    stack,
                    0xa5,
                ));
            }
        }
    }
    compare_abi(
        "Control.dll",
        0x23ab0,
        0,
        "controlcameramotion",
        &inputs,
        run_packet,
    );
}

#[test]
#[ignore = "requires the original 32-bit GOG Control.dll"]
fn camera_motion_generated_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;

    const SPECIAL: [u32; 16] = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x0080_0000,
        0x3f0c_378b,
        0x3f0c_378c,
        0x3f0c_378d,
        0x3f80_0000,
        0xbf80_0000,
        0x7f7f_ffff,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f80_0111,
    ];
    let word = || {
        prop_oneof![
            3 => any::<u32>(),
            4 => proptest::sample::select(SPECIAL.to_vec()),
            3 => (any::<u32>(), 0x7a_u32..=0x82).prop_map(|(bits, exp)|
                (bits & 0x807f_ffff) | (exp << 23)),
        ]
    };
    let threshold_vectors = vec![
        [0x3f0c_378b, 0, 0],
        [0x3f0c_378c, 0, 0],
        [0x3f0c_378d, 0, 0],
        [0x3ea1_e893, 0x3ea1_e89b, 0x3ea1_e8a3],
        [0x3ea1_e893, 0x3ea1_e89c, 0x3ea1_e8a2],
    ];
    let vector = prop_oneof![
        4 => proptest::array::uniform3(word()),
        4 => (proptest::sample::select(threshold_vectors), 0_u8..8).prop_map(|(mut v, signs)| {
            for (i, component) in v.iter_mut().enumerate() {
                *component ^= u32::from((signs >> i) & 1) << 31;
            }
            v
        }),
    ];
    let active = prop_oneof![
        3 => any::<u8>(),
        4 => proptest::sample::select(vec![0_u8, 1, 0x80, 0xff]),
    ];
    property::compare(
        "Control.dll RVA 0x23ab0",
        property::seed(0x23ab0),
        1024,
        (
            prop_oneof![
                4 => word(),
                2 => proptest::sample::select(vec![
                    0x4ca9_b6b8, 0x4d32_f134, 0x4d56_7f17, 0x4b7f_ffff, 0x4b80_0000, 0x4b80_0001,
                ]),
            ],
            vector,
            any::<u32>(),
            active,
            0_u8..4,
        ),
        |(clock, vector, salt, active, stack_mode)| {
            let mut state = salt;
            let mut next = || {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state
            };
            let motion = CameraMotion {
                time_origin: next(),
                power: next(),
                frequency: next(),
                transition_seconds: next(),
                target: std::array::from_fn(|_| next()),
                offset: std::array::from_fn(|_| next()),
                previous: std::array::from_fn(|_| next()),
                transitioning: active,
            };
            let mut stack = X87Stack::EMPTY;
            if stack_mode & 1 != 0 {
                stack.fld_m32(0x3f00_0000 | (salt & 0x007f_ffff));
            }
            if stack_mode & 2 != 0 {
                stack.status |= 0x0020;
            }
            packet(motion, clock, vector, stack, salt)
        },
        |inputs| oracle::original_results("Control.dll", 0x23ab0, 0, "controlcameramotion", inputs),
        run_packet,
    );
}
