use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 208;
const RESPONSE: usize = 88;

struct Memory {
    vectors: [u32; 9],
    profile: [u32; 18],
}

impl SecondaryMotionHost for Memory {
    type Error = u32;
    type Owner = ();
    type Profile = ();

    fn owner(&mut self) -> Result<(), u32> {
        Ok(())
    }

    fn owner_word(&mut self, _: &(), offset: u32) -> Result<u32, u32> {
        for (i, base) in [0x1d4, 0x1c8, 0x254].into_iter().enumerate() {
            if let Some(delta) = offset.checked_sub(base) {
                if delta < 12 && delta % 4 == 0 {
                    return Ok(self.vectors[i * 3 + (delta / 4) as usize]);
                }
            }
        }
        Err(offset)
    }

    fn profile(&mut self, _: &()) -> Result<(), u32> {
        Ok(())
    }

    fn profile_word(&mut self, _: &(), offset: u32) -> Result<u32, u32> {
        if offset % 4 != 0 {
            return Err(offset);
        }
        self.profile
            .get((offset / 4) as usize)
            .copied()
            .ok_or(offset)
    }
}

fn put_word(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend(value.to_le_bytes());
}

fn packet(route: u32, first: u32, second: u32, values: Vec<u32>, occupied: u8) -> Vec<u8> {
    assert_eq!(values.len(), 27);
    let mut stack = X87Stack::EMPTY;
    for i in 0..occupied {
        stack.fld_m32(0x3f80_0000 + (u32::from(i) << 20));
    }
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for value in [route, first, second].into_iter().chain(values) {
        put_word(&mut bytes, value);
    }
    put_word(&mut bytes, u32::from(stack.status));
    put_word(&mut bytes, u32::from(stack.tags));
    for register in stack.st {
        bytes.extend(register);
    }
    assert_eq!(bytes.len(), REQUEST);
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn execute(bytes: &mut [u8]) -> u32 {
    let (input, output) = bytes.split_at_mut(REQUEST);
    let word = |i: usize| u32::from_le_bytes(input[4 * i..4 * i + 4].try_into().unwrap());
    let mut memory = Memory {
        vectors: std::array::from_fn(|i| word(i + 3)),
        profile: std::array::from_fn(|i| word(i + 12)),
    };
    let mut stack = X87Stack::EMPTY;
    stack.status = word(30) as u16;
    stack.tags = word(31) as u16;
    for (register, bytes) in stack.st.iter_mut().zip(input[128..].chunks_exact(10)) {
        register.copy_from_slice(bytes);
    }
    if word(0) == 0 {
        secondary_motion_20ea0(&mut memory, &mut stack, word(1), word(2)).unwrap();
    } else {
        secondary_motion_20d90(&mut memory, &mut stack, word(1), word(2)).unwrap();
    }
    output[..4].copy_from_slice(&u32::from(stack.status).to_le_bytes());
    output[4..8].copy_from_slice(&u32::from(stack.tags).to_le_bytes());
    for (bytes, register) in output[8..].chunks_exact_mut(10).zip(stack.st) {
        bytes.copy_from_slice(&register);
    }
    0
}

fn oracle_command() -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_SECONDARY_MOTION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_secondary_motion.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll);
    command
}

#[test]
#[ignore = "requires target/oracle/control_secondary_motion.exe and GOG Control.dll"]
fn secondary_motion_native_branches() {
    let patterns = [
        0x3f80_0000,
        0xbf00_0000,
        0x0000_0000,
        0x8000_0000,
        0x0000_0001,
        0x7f80_0000,
        0xff80_0000,
        0x7fc0_1234,
        0x7f80_1234,
    ];
    let mut inputs = Vec::new();
    for shift in 0..patterns.len() {
        let values: Vec<_> = (0..27)
            .map(|i| patterns[(i + shift) % patterns.len()])
            .collect();
        for kind in [0, 1, 2, 3, 4, u32::MAX] {
            for axis in [0, 1, 2, 0x4000_0000, 0x8000_0001, 0xc000_0002, u32::MAX] {
                inputs.push(packet(0, kind, axis, values.clone(), (shift % 3) as u8));
            }
        }
        for selector in 0..=255 {
            inputs.push(packet(
                1,
                0xabcd_0000 | selector,
                patterns[shift],
                values.clone(),
                (shift % 3) as u8,
            ));
        }
    }
    let expected = oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, &inputs);
    for (i, (mut input, (status, expected))) in inputs.into_iter().zip(expected).enumerate() {
        assert_eq!(execute(&mut input), status, "case {i}");
        assert_eq!(input, expected, "case {i}");
    }
}

#[test]
#[ignore = "requires target/oracle/control_secondary_motion.exe and GOG Control.dll"]
fn secondary_motion_native() {
    let bits = prop_oneof![
        any::<u32>(),
        proptest::sample::select(vec![
            0,
            0x8000_0000,
            1,
            0x3f80_0000,
            0xbf80_0000,
            0x7f80_0000,
            0xff80_0000,
            0x7fc0_1234,
            0x7f80_1234
        ])
    ];
    let routes = prop_oneof![
        (0u32..6, prop_oneof![0u32..3, Just(u32::MAX)]).prop_map(|(kind, axis)| (0, kind, axis)),
        (any::<u32>(), bits.clone()).prop_map(|(selector, fallback)| (1, selector, fallback)),
        (0u32..256, bits.clone()).prop_map(|(selector, fallback)| (1, selector, fallback)),
    ];
    property::compare(
        "Control.dll 0x20d90 / 0x20ea0",
        property::seed(0x20ea0),
        1024,
        (routes, proptest::collection::vec(bits, 27), 0u8..=2),
        |((route, first, second), values, occupied)| packet(route, first, second, values, occupied),
        |inputs| oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs),
        execute,
    );
}

#[test]
fn secondary_motion_routes_and_preserves_partial_stack_on_missing_profile() {
    let mut memory = Memory {
        vectors: [0x3f80_0000; 9],
        profile: [0x3f80_0000; 18],
    };
    for selector in 2..=14 {
        let mut stack = X87Stack::EMPTY;
        secondary_motion_20d90(&mut memory, &mut stack, selector, 0).unwrap();
        assert_eq!(
            stack.fstp_m32(),
            if (5..=7).contains(&selector) {
                0xbf80_0000
            } else {
                0x3f80_0000
            }
        );
    }
    struct MissingProfile(Memory);
    impl SecondaryMotionHost for MissingProfile {
        type Error = u32;
        type Owner = ();
        type Profile = ();
        fn owner(&mut self) -> Result<(), u32> {
            self.0.owner()
        }
        fn owner_word(&mut self, owner: &(), offset: u32) -> Result<u32, u32> {
            self.0.owner_word(owner, offset)
        }
        fn profile(&mut self, _: &()) -> Result<(), u32> {
            Ok(())
        }
        fn profile_word(&mut self, _: &(), offset: u32) -> Result<u32, u32> {
            Err(offset)
        }
    }
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        secondary_motion_20ea0(&mut MissingProfile(memory), &mut stack, 2, 0),
        Err(0x3c)
    );
    assert_ne!(stack.tags, X87Stack::EMPTY.tags);
}

#[test]
fn secondary_motion_resolves_profile_at_the_original_instruction_boundary() {
    struct MissingProfilePointer(Memory);
    impl SecondaryMotionHost for MissingProfilePointer {
        type Error = u32;
        type Owner = ();
        type Profile = ();
        fn owner(&mut self) -> Result<(), u32> {
            self.0.owner()
        }
        fn owner_word(&mut self, owner: &(), offset: u32) -> Result<u32, u32> {
            self.0.owner_word(owner, offset)
        }
        fn profile(&mut self, _: &()) -> Result<(), u32> {
            Err(0x46c)
        }
        fn profile_word(&mut self, _: &(), _: u32) -> Result<u32, u32> {
            unreachable!()
        }
    }
    let mut host = MissingProfilePointer(Memory {
        vectors: [0x3f80_0000; 9],
        profile: [0x3f80_0000; 18],
    });
    for kind in [2, 3] {
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            secondary_motion_20ea0(&mut host, &mut stack, kind, 0),
            Err(0x46c)
        );
        assert_eq!(stack, X87Stack::EMPTY);
        assert_eq!(
            secondary_motion_20ea0(&mut host, &mut stack, kind, u32::MAX),
            Err(0x46c)
        );
        assert_ne!(stack.tags, X87Stack::EMPTY.tags);
    }
}
