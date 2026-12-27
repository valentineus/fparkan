use super::*;
use crate::{control::damage_multiplier::*, oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER_WORDS: usize = 0x668 / 4;
const ROWS: usize = 3;
const ROW_WORDS: usize = 11;
const REQUEST: usize = 16 + OWNER_WORDS * 4 + ROWS * ROW_WORDS * 4 + 108;
const RESPONSE: usize = 32 + OWNER_WORDS * 4 + ROWS * ROW_WORDS * 4 + 108;
const ONE: u32 = 0x3f80_0000;

struct Host {
    kind: u32,
    external: u32,
    notify: bool,
    touch: bool,
    event: [u32; 6],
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

impl DamageMessageHost for Host {
    fn read_input(&mut self) -> Result<u32, ()> {
        Ok(match self.kind {
            0 => self.external,
            1 => self.owner[0x660 / 4],
            2 => self.owner[0x590 / 4],
            3 => self.rows[0][2],
            4 => self.rows[1][3],
            5 => self.owner[0x58c / 4],
            6 => self.owner[0x594 / 4],
            _ => return Err(()),
        })
    }

    fn notification_present(&mut self) -> Result<bool, ()> {
        Ok(self.notify)
    }

    fn notify(&mut self, selector: u32, value: &mut u32, stack: &mut X87Stack) -> Result<(), ()> {
        self.event[0] += 1;
        self.event[1] = selector;
        self.event[2] = *value;
        self.event[3] = self.owner[0x660 / 4];
        self.event[4] = self.owner[0x590 / 4];
        if self.touch {
            stack.fld_m32(*value);
            self.event[5] = stack.fstp_m32();
        }
        *value ^= 0xa5a5_a5a5;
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

fn packet(
    kind: u32,
    input: u32,
    notify: bool,
    touch: bool,
    count: u32,
    multiplier: u32,
    seed: u32,
    stack: X87Stack,
) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in [kind, input, u32::from(notify), u32::from(touch)]
        .into_iter()
        .enumerate()
    {
        put(&mut bytes, i * 4, value);
    }
    let mut random = seed;
    for i in 0..OWNER_WORDS + ROWS * ROW_WORDS {
        random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        put(&mut bytes, 16 + 4 * i, random);
    }
    for (offset, value) in [
        (0x560, count),
        (0x660, multiplier),
        (0x590, 0x4080_0000),
        (0x58c, 0x4100_0000),
        (0x594, 0x4000_0000),
    ] {
        put(&mut bytes, 16 + offset, value);
    }
    let row_start = 16 + OWNER_WORDS * 4;
    for i in 0..ROWS {
        put(&mut bytes, row_start + (i * ROW_WORDS + 2) * 4, ONE);
        put(&mut bytes, row_start + (i * ROW_WORDS + 3) * 4, 0x3f00_0000);
    }
    let alias = match kind {
        0 => None,
        1 => Some(16 + 0x660),
        2 => Some(16 + 0x590),
        3 => Some(row_start + 2 * 4),
        4 => Some(row_start + (ROW_WORDS + 3) * 4),
        5 => Some(16 + 0x58c),
        6 => Some(16 + 0x594),
        _ => panic!("invalid input alias"),
    };
    if let Some(offset) = alias {
        put(&mut bytes, offset, input);
    }
    put_stack(&mut bytes[REQUEST - 108..REQUEST], &stack);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let row_start = 16 + OWNER_WORDS * 4;
    let mut host = Host {
        kind: word(bytes, 0),
        external: word(bytes, 4),
        notify: word(bytes, 8) != 0,
        touch: word(bytes, 12) != 0,
        event: [0; 6],
        owner: std::array::from_fn(|i| word(bytes, 16 + 4 * i)),
        rows: std::array::from_fn(|i| {
            std::array::from_fn(|j| word(bytes, row_start + 4 * (i * ROW_WORDS + j)))
        }),
    };
    let mut stack = get_stack(&bytes[REQUEST - 108..REQUEST]);
    let result = damage_multiplier_b4_e980(&mut host, &mut stack).unwrap();
    let out = &mut bytes[REQUEST..];
    put(out, 0, result);
    put(out, 4, host.external);
    for (i, value) in host
        .event
        .into_iter()
        .chain(host.owner)
        .chain(host.rows.into_iter().flatten())
        .enumerate()
    {
        put(out, 8 + 4 * i, value);
    }
    put_stack(&mut out[RESPONSE - 108..], &stack);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DAMAGE_MESSAGE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-damage-message.exe")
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

#[test]
fn aliases_are_reread_after_scaling() {
    let mut bytes = packet(2, 0x4000_0000, true, true, 1, ONE, 0, X87Stack::EMPTY);
    run(&mut bytes);
    let out = &bytes[REQUEST..];
    assert_eq!(word(out, 0), 1);
    assert_eq!((word(out, 8), word(out, 12)), (1, 0x11));
    assert_eq!(word(out, 16), 0x4080_0000); // +0x590 scaled by 2/1.
    assert_eq!(word(out, 20), 0x4000_0000);
    assert_eq!(word(out, 24), 0x4080_0000);
    assert_eq!(word(out, 32 + 0x590), 0x4080_0000);
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_branches_aliases_and_callback() {
    let mut inputs = Vec::new();
    let values = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        ONE,
        0x4000_0000,
        0xbf80_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f80_0001,
    ];
    for (i, input) in values.into_iter().enumerate() {
        for kind in 0..=6 {
            for notify in [false, true] {
                for touch in [false, true] {
                    let mut stack = X87Stack::EMPTY;
                    if i & 1 != 0 {
                        stack.fld_m32(0x3f00_0000);
                    }
                    inputs.push(packet(
                        kind,
                        input,
                        notify,
                        touch,
                        (i % 4) as u32,
                        ONE,
                        i as u32,
                        stack,
                    ));
                }
            }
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
    let bits = prop_oneof![
        Just(0),
        Just(0x8000_0000),
        Just(ONE),
        Just(0x7f80_0001),
        any::<u32>()
    ];
    property::compare(
        "Control.dll +e980 selector b4",
        property::seed(0xe980b4),
        1024,
        (
            0u32..=6,
            0u32..=3,
            any::<bool>(),
            any::<bool>(),
            bits.clone(),
            bits,
            any::<u32>(),
        ),
        |(kind, count, notify, touch, input, multiplier, seed)| {
            packet(
                kind,
                input,
                notify,
                touch,
                count,
                multiplier,
                seed,
                X87Stack::EMPTY,
            )
        },
        original,
        run,
    );
}
