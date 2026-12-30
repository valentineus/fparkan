use super::{DeviceModeFields, PairModeFields, WeaponModeFields};
use crate::{oracle, property, ControlResourceAccessError};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const ROW_BYTES: usize = 0x184 + 16;
const ROWS_BYTES: usize = ROW_BYTES * 2;
const MAX_STEPS: usize = 6;
const STACK_OFFSET: usize = ROWS_BYTES + 4 + MAX_STEPS * 8;
const REQUEST_BYTES: usize = STACK_OFFSET + 108;
const STEP_BYTES: usize = ROWS_BYTES + 4 + 96;
const REPLY_BYTES: usize = MAX_STEPS * STEP_BYTES;
const VTABLE: [u32; 2] = [0x3cbd8, 0x3c448];
const DESCRIPTOR: [u32; 2] = [0x1111_0000, 0x2222_0000];

#[derive(Clone, Debug)]
struct RowInit {
    mode: u32,
    flags: u32,
    phase: u32,
    step: u32,
    prime: u32,
    coefficient: u32,
}

#[derive(Clone, Debug)]
struct Scenario {
    pattern: u32,
    rows: [RowInit; 2],
    requests: Vec<(u32, u32)>,
    stack: Vec<u32>,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn store(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn encode(scenario: Scenario) -> Vec<u8> {
    assert!((1..=MAX_STEPS).contains(&scenario.requests.len()));
    let mut packet = vec![0; REQUEST_BYTES + REPLY_BYTES];
    for (index, byte) in packet[..ROWS_BYTES].iter_mut().enumerate() {
        *byte = scenario
            .pattern
            .wrapping_add((index as u32).wrapping_mul(0x9e37_79b9))
            .rotate_left((index % 32) as u32) as u8;
    }
    for (index, row) in scenario.rows.iter().enumerate() {
        let image = &mut packet[index * ROW_BYTES..(index + 1) * ROW_BYTES];
        store(image, 0, VTABLE[index]);
        store(image, 4, [12, 8][index]);
        store(image, 0x34, row.flags);
        store(image, 0x48, DESCRIPTOR[index]);
        store(image, 0x50, row.mode);
        if index == 0 {
            store(image, 0x78, row.coefficient);
            store(image, 0x11c, row.phase);
            store(image, 0x170, row.prime);
            store(image, 0x17c, row.step);
        } else {
            store(image, 0x9c, row.phase);
            store(image, 0xa0, row.step);
        }
    }
    store(&mut packet, ROWS_BYTES, scenario.requests.len() as u32);
    for (index, (row, request)) in scenario.requests.into_iter().enumerate() {
        store(&mut packet, ROWS_BYTES + 4 + index * 8, row);
        store(&mut packet, ROWS_BYTES + 8 + index * 8, request);
    }
    let mut stack = X87Stack::EMPTY;
    for bits in scenario.stack {
        stack.fld_m32(bits);
    }
    store(&mut packet, STACK_OFFSET, 0x007f);
    store(&mut packet, STACK_OFFSET + 4, u32::from(stack.status));
    store(&mut packet, STACK_OFFSET + 8, u32::from(stack.tags));
    for (index, register) in stack.st.iter().enumerate() {
        let offset = STACK_OFFSET + 28 + index * 10;
        packet[offset..offset + 10].copy_from_slice(register);
    }
    packet
}

fn abridged_tags(tags: u16) -> u32 {
    (0..8).fold(0, |mask, physical| {
        mask | (u32::from((tags >> (physical * 2)) & 3 != 3) << physical)
    })
}

fn execute(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(REQUEST_BYTES);
    let mut rows = input[..ROWS_BYTES].to_vec();
    let count = word(input, ROWS_BYTES) as usize;
    assert!((1..=MAX_STEPS).contains(&count));
    assert_eq!(word(input, STACK_OFFSET), 0x007f);
    let mut stack = X87Stack {
        status: word(input, STACK_OFFSET + 4) as u16,
        tags: word(input, STACK_OFFSET + 8) as u16,
        ..X87Stack::EMPTY
    };
    for (index, register) in stack.st.iter_mut().enumerate() {
        let offset = STACK_OFFSET + 28 + index * 10;
        register.copy_from_slice(&input[offset..offset + 10]);
    }
    let mut fields = [
        DeviceModeFields::Weapon(WeaponModeFields {
            flags: word(&rows, 0x34),
            activation_state: word(&rows, 0x11c),
            prime_value_bits: word(&rows, 0x170),
            step_word: word(&rows, 0x17c),
        }),
        DeviceModeFields::Pair(PairModeFields {
            flags: word(&rows, ROW_BYTES + 0x34),
            activation_state: word(&rows, ROW_BYTES + 0x9c),
            step_word: word(&rows, ROW_BYTES + 0xa0),
        }),
    ];
    let mut modes = [Some(word(&rows, 0x50)), Some(word(&rows, ROW_BYTES + 0x50))];
    let coefficients = std::array::from_fn(|index| word(&rows, 0x54 + index * 4));
    output.fill(0);
    for index in 0..count {
        let row = word(input, ROWS_BYTES + 4 + index * 8) as usize;
        let request = word(input, ROWS_BYTES + 8 + index * 8);
        assert!(row < 2);
        let eax = fields[row]
            .set_mode_600(
                [2, 24][row],
                [12, 8][row],
                (row == 0).then_some(&coefficients),
                &mut modes[row],
                request,
                &mut stack,
            )
            .unwrap();
        let image = &mut rows[row * ROW_BYTES..(row + 1) * ROW_BYTES];
        store(image, 0x50, modes[row].unwrap());
        match fields[row] {
            DeviceModeFields::Camera(_) | DeviceModeFields::Turret(_) => {
                unreachable!("this packet holds weapon and pair rows")
            }
            DeviceModeFields::Weapon(value) => {
                store(image, 0x34, value.flags);
                store(image, 0x11c, value.activation_state);
                store(image, 0x170, value.prime_value_bits);
                store(image, 0x17c, value.step_word);
            }
            DeviceModeFields::Pair(value) => {
                store(image, 0x34, value.flags);
                store(image, 0x9c, value.activation_state);
                store(image, 0xa0, value.step_word);
            }
        }
        let offset = index * STEP_BYTES;
        output[offset..offset + ROWS_BYTES].copy_from_slice(&rows);
        let fp = offset + ROWS_BYTES;
        store(output, fp, eax);
        store(output, fp + 4, 0x007f);
        store(output, fp + 8, u32::from(stack.status));
        store(output, fp + 12, u32::from(stack.tags));
        store(output, fp + 16, abridged_tags(stack.tags));
        for (index, register) in stack.st.iter().enumerate() {
            let start = fp + 20 + index * 10;
            output[start..start + 10].copy_from_slice(register);
        }
    }
    0
}

fn oracle_results(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DEVICE_MODE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_device_mode.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll).arg("--batch");
    oracle::standalone_results(command, REQUEST_BYTES, REPLY_BYTES, inputs)
}

fn mode() -> impl Strategy<Value = u32> {
    prop_oneof![
        3 => prop::sample::select(vec![0, 1, 2, 0x21, 0x100, 0x200, 0x1000, 0x8000_0000, u32::MAX]),
        1 => any::<u32>(),
    ]
}

fn float_bits() -> impl Strategy<Value = u32> {
    prop_oneof![
        3 => prop::sample::select(vec![
            0, 0x8000_0000, 1, 0x007f_ffff, 0x3f80_0000, 0xbf00_0000,
            0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_1234, 0xff80_1234,
        ]),
        1 => any::<u32>(),
    ]
}

fn row_init() -> impl Strategy<Value = RowInit> {
    (
        mode(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        float_bits(),
    )
        .prop_map(|(mode, flags, phase, step, prime, coefficient)| RowInit {
            mode,
            flags,
            phase,
            step,
            prime,
            coefficient,
        })
}

#[test]
fn factory_defaults_and_invalid_inputs_preserve_state() {
    assert_eq!(
        DeviceModeFields::for_factory(2),
        Some(DeviceModeFields::Weapon(WeaponModeFields {
            flags: 0,
            activation_state: 2,
            prime_value_bits: 0,
            step_word: 0,
        }))
    );
    assert_eq!(
        DeviceModeFields::for_factory(24),
        Some(DeviceModeFields::Pair(PairModeFields {
            flags: 0,
            activation_state: 3,
            step_word: 0,
        }))
    );
    assert_eq!(DeviceModeFields::for_factory(19), None);
    let mut fields = DeviceModeFields::for_factory(2).unwrap();
    let original = fields;
    let mut mode = None;
    let mut stack = X87Stack::EMPTY;
    let before = stack;
    for (factory, request, error) in [
        (
            24,
            1,
            ControlResourceAccessError::UnsupportedField {
                factory_tag: 24,
                field: "device mode state",
            },
        ),
        (
            19,
            1,
            ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 19 },
        ),
        (
            2,
            1,
            ControlResourceAccessError::UnsupportedField {
                factory_tag: 2,
                field: "weapon mode +0x50",
            },
        ),
        (
            2,
            0x1000,
            ControlResourceAccessError::UnsupportedField {
                factory_tag: 2,
                field: "coefficient table",
            },
        ),
    ] {
        assert_eq!(
            fields.set_mode_600(factory, 12, None, &mut mode, request, &mut stack),
            Err(error)
        );
        assert_eq!(fields, original);
        assert_eq!(mode, None);
        assert_eq!(stack, before);
    }
    let mut coefficients = [0; 16];
    coefficients[9] = 0x8000_0000;
    assert_eq!(
        fields.set_mode_600(2, 12, Some(&coefficients), &mut mode, 0x1000, &mut stack),
        Ok(1)
    );
    assert_eq!(mode, None);
    let DeviceModeFields::Weapon(fields) = fields else {
        unreachable!()
    };
    assert_eq!(fields.prime_value_bits, 0x8000_0000);
}

#[test]
#[ignore = "requires target/oracle/control_device_mode.exe and the original 32-bit GOG Control.dll"]
fn native_mixed_mode_branch_vectors() {
    let rows = [
        RowInit {
            mode: 1,
            flags: 0x8020_0084,
            phase: 0x1357_9bdf,
            step: 0x2468_ace0,
            prime: 0x1122_3344,
            coefficient: 0x8000_0000,
        },
        RowInit {
            mode: 1,
            flags: 0x8020_0085,
            phase: 0x1357_9bdf,
            step: 0x2468_ace0,
            prime: 0,
            coefficient: 0,
        },
    ];
    let sequences = [
        (
            0x3f80_0000,
            vec![(0, 1), (0, 0x100), (0, 0x100), (0, 0x200), (0, 0), (1, 2)],
        ),
        (
            0x8000_0000,
            vec![(0, 0x1000), (0, 0x1000), (1, 0x1000), (1, 0x21)],
        ),
        (
            0x7f80_1234,
            vec![(0, 0x1000), (1, 0x21), (0, 0x8000_0000), (1, u32::MAX)],
        ),
        (0x7fc0_1234, vec![(1, 0), (0, 0), (1, 0x1000), (0, 0x1000)]),
        (1, vec![(0, 0x1000), (0, 1), (1, 2), (1, 0)]),
    ];
    let inputs: Vec<_> = sequences
        .into_iter()
        .enumerate()
        .map(|(index, (coefficient, requests))| {
            let mut rows = rows.clone();
            rows[0].coefficient = coefficient;
            encode(Scenario {
                pattern: index as u32 ^ 0x8123_4567,
                rows,
                requests,
                stack: [vec![], vec![0x3f80_0000], vec![0x3f80_0000, 0x8000_0000]][index % 3]
                    .clone(),
            })
        })
        .collect();
    for (input, (eax, expected)) in inputs.iter().zip(oracle_results(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(execute(&mut actual), eax);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires target/oracle/control_device_mode.exe and the original 32-bit GOG Control.dll"]
fn native_mixed_mode_matches_rows_and_x87() {
    let strategy = (
        any::<u32>(),
        row_init(),
        row_init(),
        prop::collection::vec((0u32..2, mode()), 1..=MAX_STEPS),
        prop::collection::vec(float_bits(), 0..=3),
        any::<bool>(),
    )
        .prop_map(|(pattern, weapon, pair, mut requests, stack, repeat)| {
            if repeat && requests.len() > 1 {
                requests[1] = requests[0];
            }
            Scenario {
                pattern,
                rows: [weapon, pair],
                requests,
                stack,
            }
        });
    property::compare(
        "Control.dll RVA 0x2ed30 / 0x2c2b0 selector 0x600",
        property::seed(0x2ed30),
        512,
        strategy,
        encode,
        oracle_results,
        execute,
    );
}
