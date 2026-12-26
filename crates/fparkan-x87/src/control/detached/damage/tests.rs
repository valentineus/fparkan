use super::*;
use proptest::prelude::*;
use std::path::Path;
use std::process::Command;

const REQUEST: usize = 96;
const RESPONSE: usize = 76;
const BYTES: usize = 0x48;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn packet(header: [u32; 6], row: [u8; BYTES]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for value in header {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&row);
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let [operation, first, second, scalar0, scalar1, count] =
        std::array::from_fn(|i| word(bytes, 4 * i));
    let mut row: [u8; BYTES] = bytes[24..REQUEST].try_into().unwrap();
    let result = match operation {
        0 => {
            let entries: [u32; BYTES / 4] = std::array::from_fn(|i| word(&row, 4 * i));
            lookup_effect_a200(&entries, count, first).unwrap()
        }
        1 => {
            let start = row.as_ptr();
            assert_eq!(
                initialize_damage_record_129f0(&mut row, scalar0).as_ptr(),
                start
            );
            0
        }
        2 => {
            let at = first as usize;
            let target: &mut [u8; 8] = (&mut row[at..at + 8]).try_into().unwrap();
            let start = target.as_ptr();
            assert_eq!(
                set_scene_node_125f0(target, scalar0, scalar1).as_ptr(),
                start
            );
            first
        }
        3 => copy_scene_node_12610(&mut row, first, second).unwrap(),
        4 => copy_vector_12630(&mut row, first, second).unwrap(),
        _ => panic!("invalid operation {operation}"),
    };
    bytes[REQUEST..REQUEST + 4].copy_from_slice(&result.to_le_bytes());
    bytes[REQUEST + 4..].copy_from_slice(&row);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_STAGE_EFFECT_ORACLE")
        .expect("set FPARKAN_CONTROL_STAGE_EFFECT_ORACLE");
    let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("set FPARKAN_CONTROL_DLL");
    let mut command = Command::new(exe);
    command.arg(Path::new(&dll));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn pattern() -> [u8; BYTES] {
    std::array::from_fn(|i| i as u8)
}

#[test]
fn native_fixed_snapshots() {
    for (index, count, expected) in [
        (0, 1, 0x0302_0100),
        (1, 2, 0x0706_0504),
        (2, 2, 0),
        (0x4000_0000, 0x8000_0000, 0x0302_0100),
        (u32::MAX, u32::MAX, 0),
    ] {
        let mut bytes = packet([0, index, 0, 0, 0, count], pattern());
        assert_eq!(run(&mut bytes), 0);
        assert_eq!(word(&bytes, REQUEST), expected);
        assert_eq!(&bytes[REQUEST + 4..], &pattern());
    }
    let mut bytes = packet([1, 0, 0, 0x1234_5678, 0, 0], pattern());
    run(&mut bytes);
    let mut expected = pattern();
    expected[..0x18].copy_from_slice(&[
        0x78, 0x56, 0x34, 0x12, 0, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0xfe, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0xff,
    ]);
    expected[0x1c..0x44].fill(0);
    expected[0x44..].fill(0xff);
    assert_eq!(word(&bytes, REQUEST), 0);
    assert_eq!(&bytes[REQUEST + 4..], &expected);

    let mut bytes = packet([2, 3, 0, 0x1234_5678, 0x8765_4321, 0], pattern());
    run(&mut bytes);
    let mut expected = pattern();
    expected[3..11].copy_from_slice(&[0x78, 0x56, 0x34, 0x12, 0x21, 0x43, 0x65, 0x87]);
    assert_eq!(word(&bytes, REQUEST), 3);
    assert_eq!(&bytes[REQUEST + 4..], &expected);

    // Native snapshots of one-byte overlapping copies in both directions.
    for (operation, dst, src, prefix) in [
        (3, 1, 0, [0, 0, 1, 2, 3, 3, 5, 6, 7, 9, 10, 11, 12]),
        (4, 1, 0, [0, 0, 1, 2, 3, 3, 5, 6, 7, 7, 9, 10, 11]),
        (3, 0, 1, [1, 2, 3, 4, 5, 6, 7, 8, 8, 9, 10, 11, 12]),
        (4, 0, 1, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 12]),
    ] {
        let mut bytes = packet([operation, dst, src, 0, 0, 0], pattern());
        run(&mut bytes);
        let mut expected = pattern();
        expected[..prefix.len()].copy_from_slice(&prefix);
        assert_eq!(word(&bytes, REQUEST), dst);
        assert_eq!(&bytes[REQUEST + 4..], &expected);
    }
}

#[test]
fn missing_words_report_the_instruction_after_committed_prefix() {
    assert_eq!(
        lookup_effect_a200(&[], 1, 0),
        Err(EffectInputError::Read {
            rva: 0xa20e,
            address: 0
        })
    );
    assert_eq!(lookup_effect_a200(&[], 0, 0), Ok(0));
    let mut read = [0, 1, 2, 3, 4, 5, 6, 7, 8];
    assert_eq!(
        copy_scene_node_12610(&mut read, 0, 2),
        Err(EffectInputError::Read {
            rva: 0x1261a,
            address: 6
        })
    );
    assert_eq!(read, [2, 3, 4, 5, 4, 5, 6, 7, 8]);
    let mut write = [0, 1, 2, 3, 4, 5, 6, 7, 8];
    assert_eq!(
        copy_scene_node_12610(&mut write, 2, 0),
        Err(EffectInputError::Write {
            rva: 0x1261d,
            address: 6
        })
    );
    assert_eq!(write, [0, 1, 0, 1, 2, 3, 6, 7, 8]);
    let mut triple = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
    assert_eq!(
        copy_vector_12630(&mut triple, 0, 0),
        Err(EffectInputError::Read {
            rva: 0x12640,
            address: 8
        })
    );
    assert_eq!(triple, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
}

#[test]
fn each_copy_access_reports_its_rva() {
    type Copy = fn(&mut [u8], u32, u32) -> Result<u32, EffectInputError>;
    let pair = copy_scene_node_12610 as Copy;
    let triple = copy_vector_12630 as Copy;
    let initial: [u8; 12] = std::array::from_fn(|i| i as u8);
    for (copy, len, dst, src, error, expected) in [
        (
            pair,
            8,
            0,
            9,
            EffectInputError::Read {
                rva: 0x12616,
                address: 9,
            },
            initial,
        ),
        (
            pair,
            8,
            9,
            0,
            EffectInputError::Write {
                rva: 0x12618,
                address: 9,
            },
            initial,
        ),
        (
            triple,
            8,
            0,
            4,
            EffectInputError::Read {
                rva: 0x1263a,
                address: 8,
            },
            [4, 5, 6, 7, 4, 5, 6, 7, 8, 9, 10, 11],
        ),
        (
            triple,
            8,
            4,
            0,
            EffectInputError::Write {
                rva: 0x1263d,
                address: 8,
            },
            [0, 1, 2, 3, 0, 1, 2, 3, 8, 9, 10, 11],
        ),
        (
            triple,
            12,
            4,
            0,
            EffectInputError::Write {
                rva: 0x12643,
                address: 12,
            },
            [0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3],
        ),
    ] {
        let mut memory = initial;
        assert_eq!(copy(&mut memory[..len], dst, src), Err(error));
        assert_eq!(memory, expected);
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 Control effect-input oracle"]
fn all_byte_aliases_match_original() {
    let mut inputs = Vec::new();
    for (operation, last) in [(3, 64), (4, 60)] {
        for dst in 0..=last {
            for src in 0..=last {
                inputs.push(packet([operation, dst, src, 0, 0, 0], pattern()));
            }
        }
    }
    for (i, (mut actual, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut actual), eax, "case {i} EAX");
        assert_eq!(actual, expected, "case {i} bytes");
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 Control effect-input oracle"]
fn generated_effect_inputs_match_original() {
    for (operation, rva) in [
        (0, 0xa200_u32),
        (1, 0x129f0),
        (2, 0x125f0),
        (3, 0x12610),
        (4, 0x12630),
    ] {
        crate::property::compare(
            &format!("Control.dll RVA {rva:#x}"),
            crate::property::seed(u64::from(rva)),
            1024,
            (
                any::<[u32; BYTES / 4]>(),
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
                0_u32..6,
            ),
            |(words, a, b, scalar0, scalar1, mode)| {
                let mut row = [0; BYTES];
                for (chunk, value) in row.chunks_exact_mut(4).zip(words) {
                    chunk.copy_from_slice(&value.to_le_bytes());
                }
                let (first, second, count) = match operation {
                    0 => match mode {
                        0 => {
                            let count = a % 19;
                            (b % (count + 2), 0, count)
                        }
                        1 => ((a % 2) * 0x4000_0000 + b % 18, 0, 0x8000_0000),
                        2 => (a, 0, a),
                        3 => (0xc000_0000 + b % 18, 0, u32::MAX),
                        4 => (0x4000_0000, 0, 0x4000_0001),
                        _ => (b, 0, 0),
                    },
                    2 => (a % 65, 0, 0),
                    3 | 4 => {
                        let limit = if operation == 3 { 65 } else { 61 };
                        let dst = a % limit;
                        let src = match mode {
                            0 => dst,
                            1 => (dst + 1) % limit,
                            2 => (dst + limit - 1) % limit,
                            _ => b % limit,
                        };
                        (dst, src, 0)
                    }
                    _ => (0, 0, 0),
                };
                packet([operation, first, second, scalar0, scalar1, count], row)
            },
            original,
            run,
        );
    }
}
