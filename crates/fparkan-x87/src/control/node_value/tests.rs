use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 152;
const RESPONSE: usize = 116;

#[derive(Clone, Copy)]
struct Row {
    flags: u32,
    maximum: u32,
    value: u32,
}

struct Source {
    rows: [Row; 2],
    multiplier: u32,
    product: u32,
}

impl NodeValueSource for Source {
    type Error = ();

    fn value(&mut self, ordinal: u32) -> Result<u32, ()> {
        Ok(self.rows.get(ordinal as usize).ok_or(())?.value)
    }

    fn descriptor_flags(&mut self, ordinal: u32) -> Result<u8, ()> {
        Ok(self.rows.get(ordinal as usize).ok_or(())?.flags as u8)
    }

    fn descriptor_maximum(&mut self, ordinal: u32) -> Result<u32, ()> {
        Ok(self.rows.get(ordinal as usize).ok_or(())?.maximum)
    }

    fn damage_multiplier(&mut self) -> Result<u32, ()> {
        Ok(self.multiplier)
    }

    fn scale_product(&mut self) -> Result<u32, ()> {
        Ok(self.product)
    }
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn read_stack(bytes: &[u8], at: usize) -> X87Stack {
    let short = |i| u16::from_le_bytes(bytes[at + i..at + i + 2].try_into().unwrap());
    assert_eq!(short(0), 0x007f);
    X87Stack {
        status: short(4),
        tags: short(8),
        st: std::array::from_fn(|i| {
            bytes[at + 28 + i * 10..at + 38 + i * 10]
                .try_into()
                .unwrap()
        }),
    }
}

fn put_stack(bytes: &mut [u8], at: usize, stack: &X87Stack) {
    bytes[at..at + 108].fill(0);
    bytes[at..at + 2].copy_from_slice(&0x007f_u16.to_le_bytes());
    bytes[at + 4..at + 6].copy_from_slice(&stack.status.to_le_bytes());
    bytes[at + 8..at + 10].copy_from_slice(&stack.tags.to_le_bytes());
    bytes[at + 28..at + 108].copy_from_slice(stack.st.as_flattened());
}

fn packet(ordinal: u32, selector: u32, fields: [u32; 9], stack: X87Stack) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in [ordinal, selector].into_iter().chain(fields).enumerate() {
        put(&mut bytes, i * 4, value);
    }
    put_stack(&mut bytes, 44, &stack);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let mut source = Source {
        multiplier: word(bytes, 8),
        product: word(bytes, 12),
        rows: std::array::from_fn(|i| Row {
            flags: word(bytes, 20 + 12 * i),
            maximum: word(bytes, 24 + 12 * i),
            value: word(bytes, 28 + 12 * i),
        }),
    };
    let mut output = word(bytes, 16);
    let mut stack = read_stack(bytes, 44);
    let result = node_value_dc40(
        &mut source,
        word(bytes, 0),
        word(bytes, 4),
        &mut output,
        &mut stack,
    )
    .unwrap();
    let out = &mut bytes[REQUEST..];
    put(out, 0, u32::from(result));
    put(out, 4, output);
    put_stack(out, 8, &stack);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_NODE_VALUE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-node-value.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    let mut results = oracle::standalone_results(command, REQUEST, RESPONSE, inputs);
    for (_, bytes) in &mut results {
        // FNSAVE includes reserved fields and native instruction addresses.
        // X87Stack retains the status, tags and eight raw register values.
        let at = REQUEST + 8;
        let stack = read_stack(bytes, at);
        put_stack(bytes, at, &stack);
    }
    results
}

#[test]
fn selectors_preserve_output_and_use_both_scales() {
    let fields = [
        2.0_f32.to_bits(),
        3.0_f32.to_bits(),
        0x1234_5678,
        0x70,
        5.0_f32.to_bits(),
        0x7f80_0001,
        0,
        7.0_f32.to_bits(),
        0x8765_4321,
    ];
    for (selector, ordinal, expected_result, expected_output) in [
        (0, 9, 0, 0x1234_5678),
        (1, 0, 1, 0x7f80_0001),
        (2, 0, 1, 0x1234_5678),
        (2, 1, 0, 0x1234_5678),
        (3, 1, 1, 42.0_f32.to_bits()),
        (4, 9, 0, 0x1234_5678),
    ] {
        let mut bytes = packet(ordinal, selector, fields, X87Stack::EMPTY);
        run(&mut bytes);
        assert_eq!(
            (word(&bytes, REQUEST), word(&bytes, REQUEST + 4)),
            (expected_result, expected_output)
        );
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_selectors_and_raw_float_boundaries() {
    let specials = [
        0,
        0x8000_0000,
        1,
        0x007f_ffff,
        0x0080_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x7f7f_ffff,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f80_0001,
    ];
    let mut inputs = Vec::new();
    for (i, &value) in specials.iter().enumerate() {
        for selector in 0..=5 {
            let mut stack = X87Stack::EMPTY;
            if i & 1 != 0 {
                stack.fld_m32(0x3f00_0000);
            }
            inputs.push(packet(
                (i & 1) as u32,
                selector,
                [
                    specials[(i + 1) % specials.len()],
                    specials[(i + 2) % specials.len()],
                    0xdead_beef,
                    i as u32 * 0x10,
                    value,
                    value,
                    0x70 ^ (i as u32 * 0x10),
                    value,
                    !value,
                ],
                stack,
            ));
        }
    }
    for (input, (_, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        run(&mut actual);
        assert_eq!(actual, expected, "input {}", oracle::hex(input));
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_property() {
    let bits = prop_oneof![Just(0), Just(0x8000_0000), Just(0x7f80_0001), any::<u32>()];
    property::compare(
        "Control.dll +dc40",
        property::seed(0xdc40),
        1024,
        (
            0u32..2,
            prop_oneof![0u32..6, any::<u32>()],
            prop::array::uniform9(bits),
        ),
        |(ordinal, selector, fields)| packet(ordinal, selector, fields, X87Stack::EMPTY),
        original,
        run,
    );
}
