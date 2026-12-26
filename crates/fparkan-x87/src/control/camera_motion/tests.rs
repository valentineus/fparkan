use super::{camera_motion_update_23ab0, CameraMotion};
use crate::X87Stack;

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
