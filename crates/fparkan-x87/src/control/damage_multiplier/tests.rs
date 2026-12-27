use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER_WORDS: usize = 0x668 / 4;
const ROWS: usize = 3;
const ROW_WORDS: usize = 11;
const REQUEST: usize = 4 + OWNER_WORDS * 4 + ROWS * ROW_WORDS * 4 + 108;
const RESPONSE: usize = REQUEST - 4;
const ONE: u32 = 0x3f80_0000;

struct Host {
    owner: [u32; OWNER_WORDS],
    rows: [[u32; ROW_WORDS]; ROWS],
}

fn owner_offset(word: DamageMultiplierWord) -> usize {
    match word {
        DamageMultiplierWord::Multiplier => 0x660 / 4,
        DamageMultiplierWord::Amount => 0x590 / 4,
        DamageMultiplierWord::Maximum => 0x58c / 4,
        DamageMultiplierWord::Threshold => 0x594 / 4,
    }
}

fn row_offset(word: ProviderAmountWord) -> usize {
    match word {
        ProviderAmountWord::Amount => 2,
        ProviderAmountWord::Processed => 3,
    }
}

impl DamageMultiplierHost for Host {
    type Error = ();

    fn provider_count(&mut self) -> Result<u32, ()> {
        Ok(self.owner[0x560 / 4])
    }

    fn read_owner(&mut self, word: DamageMultiplierWord) -> Result<u32, ()> {
        Ok(self.owner[owner_offset(word)])
    }

    fn write_owner(&mut self, word: DamageMultiplierWord, value: u32) -> Result<(), ()> {
        self.owner[owner_offset(word)] = value;
        Ok(())
    }

    fn read_provider(&mut self, index: u32, word: ProviderAmountWord) -> Result<u32, ()> {
        Ok(self.rows.get(index as usize).ok_or(())?[row_offset(word)])
    }

    fn write_provider(
        &mut self,
        index: u32,
        word: ProviderAmountWord,
        value: u32,
    ) -> Result<(), ()> {
        self.rows.get_mut(index as usize).ok_or(())?[row_offset(word)] = value;
        Ok(())
    }
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_stack(bytes: &mut [u8], stack: &X87Stack) {
    bytes.fill(0);
    bytes[..2].copy_from_slice(&0x007f_u16.to_le_bytes());
    bytes[4..6].copy_from_slice(&stack.status.to_le_bytes());
    bytes[8..10].copy_from_slice(&stack.tags.to_le_bytes());
    bytes[28..108].copy_from_slice(stack.st.as_flattened());
}

fn get_stack(bytes: &[u8]) -> X87Stack {
    let short = |i| u16::from_le_bytes(bytes[i..i + 2].try_into().unwrap());
    assert_eq!(short(0), 0x007f);
    X87Stack {
        status: short(4),
        tags: short(8),
        st: std::array::from_fn(|i| bytes[28 + i * 10..38 + i * 10].try_into().unwrap()),
    }
}

fn packet(argument: u32, count: u32, fields: [u32; 8], seed: u32, stack: X87Stack) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    put(&mut bytes, 0, argument);
    // Nonzero, distinct untouched words make accidental writes visible.
    let mut random = seed;
    for i in 0..OWNER_WORDS + ROWS * ROW_WORDS {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        put(&mut bytes, 4 + 4 * i, random);
    }
    put(&mut bytes, 4 + 0x560, count);
    for (offset, value) in [0x660, 0x58c, 0x590, 0x594].into_iter().zip(fields) {
        put(&mut bytes, 4 + offset, value);
    }
    let row_start = 4 + 4 * OWNER_WORDS;
    for i in 0..ROWS {
        put(
            &mut bytes,
            row_start + (i * ROW_WORDS + 2) * 4,
            fields[4 + i % 2],
        );
        put(
            &mut bytes,
            row_start + (i * ROW_WORDS + 3) * 4,
            fields[6 + i % 2],
        );
    }
    put_stack(&mut bytes[REQUEST - 108..REQUEST], &stack);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let row_start = 4 + 4 * OWNER_WORDS;
    let mut host = Host {
        owner: std::array::from_fn(|i| word(bytes, 4 + 4 * i)),
        rows: std::array::from_fn(|i| {
            std::array::from_fn(|j| word(bytes, row_start + 4 * (i * ROW_WORDS + j)))
        }),
    };
    let mut stack = get_stack(&bytes[REQUEST - 108..REQUEST]);
    update_damage_multiplier_9f90(&mut host, word(bytes, 0), &mut stack).unwrap();
    let out = &mut bytes[REQUEST..];
    for (i, value) in host
        .owner
        .into_iter()
        .chain(host.rows.into_iter().flatten())
        .enumerate()
    {
        put(out, 4 * i, value);
    }
    put_stack(&mut out[RESPONSE - 108..], &stack);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DAMAGE_MULTIPLIER_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-damage-multiplier.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    let mut results = oracle::standalone_results(command, REQUEST, RESPONSE, inputs);
    for (_, packet) in &mut results {
        let stack = get_stack(&packet[REQUEST + RESPONSE - 108..]);
        put_stack(&mut packet[REQUEST + RESPONSE - 108..], &stack);
    }
    results
}

fn fixed_inputs() -> Vec<Vec<u8>> {
    let cases = [
        (ONE, ONE),
        (0x4000_0000, ONE),
        (ONE, 0x4000_0000),
        (0, 0),
        (0x8000_0000, 0),
        (ONE, 0),
        (0x7f80_0000, 0x7f80_0000),
        (0x7fc1_2345, ONE),
        (ONE, 0x7f80_0001),
        (0x0000_0001, 0x0080_0000),
        (0xbf80_0000, ONE),
        (0x3f80_0001, ONE),
    ];
    let mut inputs = Vec::new();
    for (i, (argument, multiplier)) in cases.into_iter().enumerate() {
        for count in 0..=ROWS as u32 {
            let mut stack = X87Stack::EMPTY;
            if i & 1 != 0 {
                stack.fld_m32(0x3f00_0000);
            }
            inputs.push(packet(
                argument,
                count,
                [
                    multiplier,
                    0x4080_0000,
                    0x4040_0000,
                    0x3f40_0000,
                    ONE,
                    0xbf80_0000,
                    0x4000_0000,
                    0,
                ],
                i as u32,
                stack,
            ));
        }
    }
    inputs
}

#[test]
fn scales_only_the_native_fields() {
    let input = packet(
        0x4000_0000,
        2,
        [ONE, ONE, ONE, ONE, ONE, ONE, ONE, ONE],
        1,
        X87Stack::EMPTY,
    );
    let mut actual = input.clone();
    run(&mut actual);
    let out = &actual[REQUEST..];
    for offset in [0x660, 0x58c, 0x590, 0x594] {
        assert_eq!(word(out, offset), 0x4000_0000);
    }
    let row_start = 4 * OWNER_WORDS;
    for i in 0..ROWS {
        for j in 0..ROW_WORDS {
            let expected = if i < 2 && (j == 2 || j == 3) {
                0x4000_0000
            } else {
                word(&input, 4 + row_start + 4 * (i * ROW_WORDS + j))
            };
            assert_eq!(word(out, row_start + 4 * (i * ROW_WORDS + j)), expected);
        }
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_branches_and_complete_memory() {
    let inputs = fixed_inputs();
    for (input, (_, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        run(&mut actual);
        assert_eq!(actual, expected, "input {}", oracle::hex(input));
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_property() {
    let bits = prop_oneof![
        Just(0),
        Just(0x8000_0000),
        Just(ONE),
        Just(0x7f80_0001),
        any::<u32>()
    ];
    property::compare(
        "Control.dll +9f90",
        property::seed(0x9f90),
        1024,
        (
            0u32..=ROWS as u32,
            prop::array::uniform8(bits),
            any::<u32>(),
        ),
        |(count, fields, seed)| packet(fields[7], count, fields, seed, X87Stack::EMPTY),
        original,
        run,
    );
}
