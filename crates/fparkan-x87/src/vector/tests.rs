use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::Path, process::Command};

const REQUEST: usize = 164;
const RESPONSE: usize = 156;
const MEMORY: usize = 64;
const REGISTERS: usize = 80;
const LEFT: usize = 4;
const RIGHT: usize = 8;
const STATUS: usize = 12;
const TAGS: usize = 16;
const ST: usize = 20;
const INPUT_MEMORY: usize = ST + REGISTERS;

struct Case {
    offsets: [usize; 3],
    stack: X87Stack,
    memory: [u8; MEMORY],
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn store(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

impl Case {
    fn packet(&self) -> Vec<u8> {
        let mut bytes = vec![0; REQUEST + RESPONSE];
        for (i, offset) in self.offsets.into_iter().enumerate() {
            store(&mut bytes, i * 4, offset as u32);
        }
        store(&mut bytes, STATUS, self.stack.status.into());
        store(&mut bytes, TAGS, self.stack.tags.into());
        for (target, register) in bytes[ST..INPUT_MEMORY]
            .chunks_exact_mut(10)
            .zip(self.stack.st)
        {
            target.copy_from_slice(&register);
        }
        bytes[INPUT_MEMORY..REQUEST].copy_from_slice(&self.memory);
        bytes
    }
}

fn run(packet: &mut [u8]) -> u32 {
    let (input, result) = packet.split_at_mut(REQUEST);
    let destination = word(input, 0) as usize;
    let left = word(input, LEFT) as usize;
    let right = word(input, RIGHT) as usize;
    let mut memory: [u8; MEMORY] = input[INPUT_MEMORY..].try_into().unwrap();
    let mut stack = X87Stack {
        status: word(input, STATUS) as u16,
        tags: word(input, TAGS) as u16,
        st: std::array::from_fn(|i| input[ST + i * 10..ST + (i + 1) * 10].try_into().unwrap()),
    };
    let left = std::array::from_fn(|i| word(&memory, left + 4 * i));
    let right = std::array::from_fn(|i| word(&memory, right + 4 * i));
    for (i, value) in subtract_vector_m32(left, right, &mut stack)
        .into_iter()
        .enumerate()
    {
        store(&mut memory, destination + 4 * i, value);
    }
    store(result, 0, destination as u32);
    store(result, 4, stack.status.into());
    store(result, 8, stack.tags.into());
    for (target, register) in result[12..12 + REGISTERS]
        .chunks_exact_mut(10)
        .zip(stack.st)
    {
        target.copy_from_slice(&register);
    }
    result[12 + REGISTERS..].copy_from_slice(&memory);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_VECTOR_SUBTRACT_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/x87_vector_subtract.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("AniMesh.dll"))
        .arg("--vectors");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn fixed_case() -> Case {
    let mut case = Case {
        offsets: [2, 0, 16],
        stack: X87Stack {
            status: 0x6d20,
            tags: 0xf3ff,
            ..X87Stack::EMPTY
        },
        memory: [0xa5; MEMORY],
    };
    case.stack.st[0] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
    for (offset, values) in [
        (0, [0x3f80_0000, 0x4b80_0000, 0x8000_0000]),
        (16, [0x3f00_0000, 0x3f80_0000, 0]),
    ] {
        for (i, value) in values.into_iter().enumerate() {
            store(&mut case.memory, offset + i * 4, value);
        }
    }
    case
}

#[test]
fn native_overlap_preserves_flags_and_non_destination_bytes() {
    let case = fixed_case();
    let mut packet = case.packet();
    run(&mut packet);
    let result = &packet[REQUEST..];
    let mut memory = case.memory;
    for (i, value) in [0x3f00_0000, 0x4b7f_ffff, 0x8000_0000]
        .into_iter()
        .enumerate()
    {
        store(&mut memory, 2 + i * 4, value);
    }
    assert_eq!(
        [word(result, 0), word(result, 4), word(result, 8)],
        [2, 0x6d20, 0xf3ff]
    );
    assert_eq!(result[12 + REGISTERS..], memory);
    assert_eq!(
        result[12..12 + REGISTERS],
        [
            case.stack.st[0],
            [0; 10],
            [0; 10],
            [0; 10],
            [0; 10],
            [0, 0, 0, 0, 0, 0, 0, 0x80, 0xfe, 0x3f],
            [0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0x16, 0x40],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80],
        ]
        .concat()
    );
}

#[test]
#[ignore = "requires four SHA-checked GOG DLLs and the x86 vector fixture"]
fn fixed_aliases_match_all_originals() {
    let mut case = fixed_case();
    let inputs = [[2, 0, 16], [16, 0, 16], [0, 0, 16], [52, 0, 4], [0, 0, 0]].map(|offsets| {
        case.offsets = offsets;
        case.packet()
    });
    let originals = original(&inputs);
    assert_eq!(originals.len(), inputs.len());
    for (mut input, expected) in inputs.into_iter().zip(originals) {
        let eax = run(&mut input);
        assert_eq!((eax, input), expected);
    }
}

fn scalar() -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => any::<u32>(),
        1 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x7f7f_ffff, 0xff7f_ffff,
            0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0x7f81_2345, 0xffc5_4321,
        ]),
    ]
}

#[test]
#[ignore = "requires four SHA-checked GOG DLLs and the x86 vector fixture"]
fn generated_x87_states_match_all_originals() {
    property::compare(
        "Control+5bb0 / Effect+1ed0 / AniMesh+12c80 / Terrain+12bd0",
        property::seed(0x1ed0),
        4096,
        (
            (0_usize..=52, 0_usize..=52, 0_usize..=52, 0_u8..5),
            (0_usize..8, 0_usize..=5, any::<u16>(), any::<u64>()),
            proptest::array::uniform6(scalar()),
            proptest::array::uniform16(any::<u32>()),
        ),
        |((destination, left, right, alias), (top, depth, flags, significand), values, prefill)| {
            let destination = match alias {
                0 => left,
                1 => right,
                2 => (left + 1).min(52),
                3 => right.saturating_sub(4),
                _ => destination,
            };
            let mut stack = X87Stack {
                status: ((top as u16) << 11) | (flags & 0x473f),
                ..X87Stack::EMPTY
            };
            for i in 0..depth {
                stack.tags &= !(3 << (((top + i) & 7) * 2));
            }
            for (i, register) in stack.st.iter_mut().enumerate() {
                let fraction = significand.rotate_left(i as u32) | 0x8000_0000_0000_0000;
                register[..8].copy_from_slice(&fraction.to_le_bytes());
                register[8..].copy_from_slice(&(0x3ffe_u16 + i as u16).to_le_bytes());
            }
            let mut case = Case {
                offsets: [destination, left, right],
                stack,
                memory: [0; MEMORY],
            };
            for (i, value) in prefill.into_iter().enumerate() {
                store(&mut case.memory, i * 4, value);
            }
            for (at, input) in [(left, &values[..3]), (right, &values[3..])] {
                for (i, &value) in input.iter().enumerate() {
                    store(&mut case.memory, at + i * 4, value);
                }
            }
            case.packet()
        },
        original,
        run,
    );
}
