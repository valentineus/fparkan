use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER: u32 = 0x1000_0000;
const PROVIDER: u32 = 0x2000_0000;
const AUX: u32 = 0x2100_0000;
const PROFILE: u32 = 0x2200_0000;
const ROWS: u32 = 0x2300_0000;
const ADJUST: u32 = 0x2400_0000;
const SOURCE: u32 = 0x2500_0000;
const VALUE: u32 = 0x2600_0000;
const OWNER_START: usize = 4;
const ROW_START: usize = OWNER_START + 0x5c4 / 4;
const SOURCE_START: usize = ROW_START + 4 * 11;
const PROFILE_START: usize = SOURCE_START + 4 * 3;
const ADJUST_START: usize = PROFILE_START + 27;
const RECORD_START: usize = ADJUST_START + 4;
const EXTRA_START: usize = RECORD_START + 4 * 7;
const STACK_START: usize = EXTRA_START + 4 * 5;
const COUNT: usize = STACK_START + 22;
const EVENTS: usize = COUNT + 1;
const WORDS: usize = EVENTS + 64 * 10;

struct Host<'a> {
    words: &'a mut [u32; WORDS],
    cursor: usize,
    current: usize,
}

impl Host<'_> {
    fn index(address: u32, offset: u32) -> Option<usize> {
        let address = address.wrapping_add(offset);
        if address & 3 != 0 {
            return None;
        }
        let row = address.wrapping_sub(ROWS) as usize / 4;
        if row < 44 {
            return Some(ROW_START + row);
        }
        let profile = address.wrapping_sub(PROFILE) as usize / 4;
        if profile < 27 {
            return Some(PROFILE_START + profile);
        }
        let adjustment = address.wrapping_sub(ADJUST) as usize / 4;
        if adjustment < 4 {
            return Some(ADJUST_START + adjustment);
        }
        let source = address.wrapping_sub(SOURCE) as usize;
        if source / 0x100 < 4 && source % 0x100 < 12 {
            return Some(SOURCE_START + source / 0x100 * 3 + source % 0x100 / 4);
        }
        let value = address.wrapping_sub(VALUE) as usize;
        if value / 0x100 < 4 && value % 0x100 < 7 * 4 {
            return Some(RECORD_START + value / 0x100 * 7 + value % 0x100 / 4);
        }
        None
    }

    fn event(&mut self, receiver: u32, slot: u32, args: &[u32], output: &[u32], eax: u32) {
        assert!(args.len() <= 3 && output.len() <= 2);
        let count = self.words[COUNT] as usize;
        assert!(count < 64);
        let event = &mut self.words[EVENTS + count * 10..EVENTS + (count + 1) * 10];
        event[0] = receiver;
        event[1] = slot;
        event[2] = args.len() as u32;
        event[3..3 + args.len()].copy_from_slice(args);
        event[6] = output.len() as u32;
        event[7..7 + output.len()].copy_from_slice(output);
        event[9] = eax;
        self.words[COUNT] += 1;
    }
}

impl ControlProfileHost for Host<'_> {
    type Error = &'static str;

    fn read_word(
        &mut self,
        _: &ControlInitImage,
        address: u32,
        offset: u32,
    ) -> Result<u32, Self::Error> {
        Self::index(address, offset)
            .map(|i| self.words[i])
            .ok_or("read")
    }

    fn write_word(
        &mut self,
        _: &mut ControlInitImage,
        address: u32,
        offset: u32,
        value: u32,
    ) -> Result<(), Self::Error> {
        let index = Self::index(address, offset).ok_or("write")?;
        if !(ROW_START..SOURCE_START).contains(&index) {
            return Err("write outside rows");
        }
        self.words[index] = value;
        Ok(())
    }

    fn call(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        slot: u32,
        args: &[u32],
        output: &mut [u32],
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        let mut eax = 0;
        let mut event_output = [0; 2];
        let mut output_count = 0;
        if receiver == PROVIDER {
            match slot {
                0xc => {
                    let selector = args[1];
                    let (index, field) = match selector {
                        0xd => {
                            self.current = self.cursor;
                            self.cursor += 1;
                            if self.current == 0 {
                                let flags = self.words[0];
                                if flags & 0x100 != 0 {
                                    owner[0x560 / 4] = self.words[RECORD_START + 6];
                                }
                                if flags & 0x200 != 0 {
                                    owner[0x55c / 4] = ROWS + 0x2c;
                                }
                                if flags & 0x400 != 0 {
                                    stack.fld_m32(0x3f80_0000);
                                }
                            }
                            (self.current, 0)
                        }
                        0xe => (self.current, 1),
                        0x10 => (args[0] as usize, 2),
                        0xf => (args[0] as usize, 3),
                        _ => return Err("selector"),
                    };
                    if index >= 4 || output.len() != 1 {
                        return Err("provider pointer");
                    }
                    output[0] = VALUE + index as u32 * 0x100 + field * 4;
                    event_output[0] = output[0];
                    output_count = 1;
                }
                0x48 => {
                    if self.current >= 4 {
                        return Err("current");
                    }
                    eax = self.words[RECORD_START + self.current * 7 + 4];
                }
                0x34 => {}
                0x38 => eax = self.words[1],
                0x3c => eax = self.words[2],
                _ => return Err("provider slot"),
            }
        } else if receiver == OWNER + 4 && slot == 0xc {
            if self.current >= 4 || output.len() != 1 {
                return Err("embedded");
            }
            output[0] = self.words[RECORD_START + self.current * 7 + 5];
            event_output[0] = output[0];
            output_count = 1;
        } else if receiver == AUX {
            match slot {
                0xc => eax = self.words[3],
                0x20 => {
                    let index = args[0] as usize;
                    if index >= 4 {
                        return Err("aux index");
                    }
                    eax = self.words[EXTRA_START + index * 5];
                }
                0x18 => {
                    let index = args[0] as usize;
                    if index >= 4 || output.len() != 1 {
                        return Err("aux value");
                    }
                    let (bit, field) = match args[1] {
                        0x200 => (1, 1),
                        0x100 => (2, 2),
                        0xe00 => (4, 3),
                        _ => return Err("aux selector"),
                    };
                    let base = EXTRA_START + index * 5;
                    eax = u32::from(self.words[base + 4] & bit != 0);
                    if eax != 0 {
                        output[0] = self.words[base + field];
                        event_output[0] = output[0];
                        output_count = 1;
                    }
                }
                _ => return Err("aux slot"),
            }
        } else {
            return Err("receiver");
        }
        self.event(receiver, slot, args, &event_output[..output_count], eax);
        Ok(eax)
    }
}

fn stack_from_words(words: &[u32; WORDS]) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    stack.status = words[STACK_START] as u16;
    stack.tags = words[STACK_START + 1] as u16;
    for (i, byte) in stack.st.iter_mut().flatten().enumerate() {
        *byte = (words[STACK_START + 2 + i / 4] >> (8 * (i % 4))) as u8;
    }
    stack
}

fn store_stack(words: &mut [u32; WORDS], stack: X87Stack) {
    words[STACK_START] = u32::from(stack.status);
    words[STACK_START + 1] = u32::from(stack.tags);
    for (i, byte) in stack.st.iter().flatten().enumerate() {
        let index = STACK_START + 2 + i / 4;
        let shift = 8 * (i % 4);
        words[index] = (words[index] & !(0xff << shift)) | (u32::from(*byte) << shift);
    }
}

fn run(packet: &mut [u8]) -> u32 {
    let mut words: [u32; WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut owner: ControlInitImage = words[OWNER_START..ROW_START].try_into().unwrap();
    let mut stack = stack_from_words(&words);
    words[COUNT..].fill(0);
    let mode = words[0] & 3;
    let mut host = Host {
        words: &mut words,
        cursor: 0,
        current: 0,
    };
    if mode == 0 || mode == 3 {
        initialize_rows_f940(&mut owner, OWNER, &mut host, &mut stack).unwrap();
    }
    if mode == 1 || mode == 3 {
        distribute_rows_fac0(&mut owner, &mut host, &mut stack).unwrap();
    }
    if mode == 2 || mode == 3 {
        scale_profile_fca0(&mut owner, &mut host, &mut stack).unwrap();
    }
    words[OWNER_START..ROW_START].copy_from_slice(&owner);
    store_stack(&mut words, stack);
    for (slot, word) in packet.chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn encode(mode: u32, count: u32, extras: u32, flags: u32, class: u32, seed: u32) -> Vec<u8> {
    let mut state = seed;
    let mut words: [u32; WORDS] = std::array::from_fn(|_| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    });
    words[0] = mode;
    words[1] = (flags >> 3) % 6;
    words[2] = (flags >> 6) % 6;
    words[3] = extras;
    let o = OWNER_START;
    words[o + 0x20 / 4] = if flags & 1 != 0 || ((mode == 0 || mode == 3) && count != 0) {
        PROVIDER
    } else {
        0
    };
    words[o + 0x38 / 4] = if flags & 2 != 0 { AUX } else { 0 };
    words[o + 0x50 / 4] = class;
    words[o + 0x46c / 4] = PROFILE;
    words[o + 0x55c / 4] = ROWS;
    words[o + 0x560 / 4] = count;
    words[o + 0x5b4 / 4] = if flags & 4 != 0 { ADJUST } else { 0 };
    for i in 0..4 {
        words[ROW_START + i * 11] = SOURCE + i as u32 * 0x100;
        words[EXTRA_START + i * 5] = [5, 3, 5, 0][i];
        words[EXTRA_START + i * 5 + 1] = i as u32;
        words[EXTRA_START + i * 5 + 4] &= 7;
    }
    words[STACK_START..COUNT].fill(0);
    words[STACK_START + 1] = 0xffff;
    words[COUNT..].fill(0);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/control-owner-profile.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, WORDS * 4, WORDS * 4, inputs)
}

#[test]
fn row_initialization_keeps_indices_and_shared_totals() {
    let input = encode(0, 2, 0, 0, 10, 1);
    let mut words: [u32; WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(input[4 * i..4 * i + 4].try_into().unwrap()));
    words[RECORD_START + 5] = 0x3f80_0000;
    words[RECORD_START + 7 + 5] = 0x4000_0000;
    let mut packet: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    assert_eq!(run(&mut packet), 0);
    let at = |i: usize| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap());
    assert_eq!(at(ROW_START + 2), 0x3f80_0000);
    assert_eq!(at(ROW_START + 3), 0x3f80_0000);
    assert_eq!(at(ROW_START + 11 + 2), 0x4000_0000);
    assert_eq!(at(OWNER_START + 0x590 / 4), 0x4040_0000);
    assert_eq!(at(OWNER_START + 0x594 / 4), 0x3f66_6667);
    assert_eq!(at(EVENTS + 5 * 10 + 3), 1);
}

#[test]
#[ignore = "requires the SHA-checked GOG Control.dll and x86 control-owner-profile.exe fixture"]
fn special_values_match_original() {
    let specials = [
        0,
        0x8000_0000,
        1,
        0x807f_ffff,
        0x0080_0000,
        0x7f7f_ffff,
        0x3f80_0000,
        0xbf80_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0xffc5_4321,
        0x7f81_2345,
    ];
    let mut inputs = Vec::new();
    for mode in 0..4 {
        for &special in &specials {
            for class in [9, 10] {
                let input = encode(mode, 4, 4, 0x1c7, class, 0x1234_5678);
                let mut words: [u32; WORDS] = std::array::from_fn(|i| {
                    u32::from_le_bytes(input[4 * i..4 * i + 4].try_into().unwrap())
                });
                for index in [0x1a8, 0x354, 0x358, 0x4d8] {
                    words[OWNER_START + index / 4] = special;
                }
                for i in 0..27 {
                    words[PROFILE_START + i] = if i % 2 == 0 { special } else { 0x3f80_0000 };
                }
                for i in 0..4 {
                    words[SOURCE_START + i * 3 + 2] = special;
                    for field in [2, 3, 5] {
                        words[RECORD_START + i * 7 + field] = special;
                    }
                    for field in [2, 3] {
                        words[EXTRA_START + i * 5 + field] = special;
                    }
                    words[EXTRA_START + i * 5] = 5;
                    words[EXTRA_START + i * 5 + 4] = 7;
                }
                words[ADJUST_START + 3] = special;
                let mut stack = X87Stack::EMPTY;
                stack.fld_m32(0x3f80_0000);
                stack.fld_m32(special);
                store_stack(&mut words, stack);
                inputs.push(
                    words
                        .into_iter()
                        .flat_map(u32::to_le_bytes)
                        .collect::<Vec<_>>(),
                );
            }
        }
    }
    for (index, (input, (_, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), 0);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "special case {index}, byte {offset:#x}: original {:02x}, Rust {:02x}",
                expected[offset], actual[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires the SHA-checked GOG Control.dll and x86 control-owner-profile.exe fixture"]
fn callbacks_change_live_owner_and_stack() {
    let mut inputs = Vec::new();
    for mode in [0, 3] {
        for flags in [0x100, 0x200, 0x400, 0x700, 0x300] {
            let input = encode(mode, 2, 0, 7, 10, 0x45af_12c7);
            let mut words: [u32; WORDS] = std::array::from_fn(|i| {
                u32::from_le_bytes(input[4 * i..4 * i + 4].try_into().unwrap())
            });
            words[0] |= flags;
            words[RECORD_START + 6] = if flags == 0x300 { 3 } else { 1 };
            inputs.push(
                words
                    .into_iter()
                    .flat_map(u32::to_le_bytes)
                    .collect::<Vec<_>>(),
            );
        }
    }
    for (index, (input, (_, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), 0);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "callback case {index}, byte {offset:#x}: original {:02x}, Rust {:02x}",
                expected[offset], actual[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires the SHA-checked GOG Control.dll and x86 control-owner-profile.exe fixture"]
fn profiles_match_original() {
    for mode in 0..4 {
        for seed in [property::seed(0xf940 + u64::from(mode)), 1, u64::MAX] {
            property::compare(
                "Control.dll RVA 0xf940/0xfac0/0xfca0",
                seed,
                256,
                (
                    0u32..5,
                    0u32..5,
                    0u32..512,
                    prop_oneof![Just(9u32), Just(10), Just(0)],
                    any::<u32>(),
                ),
                |(count, extras, flags, class, seed)| {
                    encode(mode, count, extras, flags, class, seed)
                },
                original,
                run,
            );
        }
    }
}
