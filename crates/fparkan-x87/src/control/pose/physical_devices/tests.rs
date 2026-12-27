use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER: u32 = 0x1000_0000;
const ROW_A: u32 = 0x2000_0000;
const ROW_B: u32 = 0x2100_0000;
const DEVICE: u32 = 0x3000_0000;
const IFACE_A: u32 = 0x4000_0000;
const IFACE_B: u32 = 0x4000_0100;
const IFACE_C: u32 = 0x4000_0200;
const OWNER_START: usize = 4;
const ROW_START: usize = OWNER_START + 0x5c4 / 4;
const DEVICE_START: usize = ROW_START + 2 * 8 * 11;
const KIND_START: usize = DEVICE_START + 8;
const STACK_START: usize = KIND_START + 8;
const EVENT_COUNT: usize = STACK_START + 22;
const EVENTS: usize = EVENT_COUNT + 1;
const WORDS: usize = EVENTS + 64 * 12;
const FLOATS: [u32; 16] = [
    0,
    0x8000_0000,
    1,
    0x807f_ffff,
    0x3e00_0000,
    0x3f00_0000,
    0x3f80_0000,
    0x4000_0000,
    0x4120_0000,
    0xbf80_0000,
    0xc120_0000,
    0x7f80_0000,
    0xff80_0000,
    0x7fc1_2345,
    0x7f80_0111,
    0x0080_0000,
];

fn byte(owner: &ControlInitImage, offset: usize) -> u8 {
    (owner[offset / 4] >> ((offset & 3) * 8)) as u8
}

struct Host<'a> {
    words: &'a mut [u32; WORDS],
    fail: Option<u32>,
}

impl Host<'_> {
    fn index(address: u32) -> Option<usize> {
        if address & 3 != 0 {
            return None;
        }
        for (base, start, length) in [
            (ROW_A, ROW_START, 88),
            (ROW_B, ROW_START + 88, 88),
            (DEVICE, DEVICE_START, 8),
        ] {
            let offset = address.wrapping_sub(base) as usize / 4;
            if offset < length {
                return Some(start + offset);
            }
        }
        None
    }

    fn event(
        &mut self,
        owner: &ControlInitImage,
        kind: u32,
        a: u32,
        b: u32,
        c: u32,
        d: u32,
    ) -> Result<(), u32> {
        let count = self.words[EVENT_COUNT] as usize;
        if count >= 64 || self.fail == Some(kind) {
            return Err(kind);
        }
        let event = &mut self.words[EVENTS + count * 12..EVENTS + (count + 1) * 12];
        event.copy_from_slice(&[
            kind,
            a,
            b,
            c,
            d,
            u32::from(byte(owner, 0x598)),
            u32::from(byte(owner, 0x386)),
            owner[0x594 / 4],
            owner[0x590 / 4],
            owner[0x588 / 4],
            owner[0x354 / 4],
            owner[0x358 / 4],
        ]);
        self.words[EVENT_COUNT] += 1;
        Ok(())
    }

    fn perturb(&self, stack: &mut X87Stack) {
        if self.words[0] & 0x80 != 0 {
            stack.fld_m32(ONE);
            stack.fadd_m32(ONE);
            stack.fstp_st0();
        }
    }
}

impl PhysicalDeviceHost for Host<'_> {
    type Error = u32;

    fn read_byte(&mut self, _: &ControlInitImage, address: u32) -> Result<u8, u32> {
        let index = Self::index(address).ok_or(address)?;
        Ok(self.words[index] as u8)
    }

    fn read_word(&mut self, _: &ControlInitImage, address: u32) -> Result<u32, u32> {
        Self::index(address)
            .map(|index| self.words[index])
            .ok_or(address)
    }

    fn owner_call(
        &mut self,
        owner: &mut ControlInitImage,
        call: PhysicalDeviceCall,
        stack: &mut X87Stack,
    ) -> Result<(), u32> {
        let mode = self.words[0];
        match call {
            PhysicalDeviceCall::Distribute {
                delta,
                mode: distribution,
                accumulate,
            } => {
                self.event(owner, 0x10ba0, delta, distribution, accumulate, 0)?;
                if distribution == 0 && mode & 1 != 0 {
                    set_byte(owner, 0x598, 1);
                }
                if distribution == 1 && mode & 2 != 0 {
                    set_byte(owner, 0x598, 1);
                }
                if distribution == 1 && mode & 8 != 0 {
                    owner[0x55c / 4] = ROW_B;
                    owner[0x560 / 4] = self.words[3];
                    owner[0x590 / 4] = owner[0x500 / 4];
                    if owner[0x38 / 4] != 0 {
                        owner[0x38 / 4] = IFACE_B;
                    }
                }
            }
            PhysicalDeviceCall::Clear { selector } => {
                self.event(owner, 0x2800, selector, 0, 0, 0)?;
                if mode & 4 != 0 {
                    owner[0x590 / 4] = owner[0x500 / 4];
                }
            }
            PhysicalDeviceCall::Cascade { ordinal, effects } => {
                self.event(owner, 0x11130, ordinal, effects, 0, 0)?;
                if mode & 0x10 != 0 {
                    set_byte(owner, 0x598, 0);
                }
            }
            PhysicalDeviceCall::Recalculate => self.event(owner, 0xfca0, 0, 0, 0, 0)?,
        }
        self.perturb(stack);
        Ok(())
    }

    fn interface_count(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, u32> {
        if !matches!(receiver, IFACE_A | IFACE_B | IFACE_C) {
            return Err(receiver);
        }
        self.event(owner, 0xc, receiver, 0, 0, 0)?;
        if self.words[0] & 0x20 != 0 {
            owner[0x38 / 4] = IFACE_B;
        }
        self.perturb(stack);
        Ok(self.words[2])
    }

    fn interface_kind(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        index: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, u32> {
        if !matches!(receiver, IFACE_A | IFACE_B | IFACE_C) || index >= 8 {
            return Err(index);
        }
        let kind = self.words[KIND_START + index as usize];
        self.event(owner, 0x20, receiver, index, kind, 0)?;
        if self.words[0] & 0x40 != 0 && kind == 15 {
            owner[0x38 / 4] = IFACE_C;
        }
        self.perturb(stack);
        Ok(kind)
    }

    fn interface_notify(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        index: u32,
        selector: u32,
        output: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<(), u32> {
        if !matches!(receiver, IFACE_A | IFACE_B | IFACE_C) {
            return Err(receiver);
        }
        self.event(owner, 0x1c, receiver, index, selector, *output)?;
        *output = 0xdead_beef;
        self.perturb(stack);
        Ok(())
    }
}

fn unpack_stack(words: &[u32; WORDS]) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    stack.status = words[STACK_START] as u16;
    stack.tags = words[STACK_START + 1] as u16;
    for (i, byte) in stack.st.iter_mut().flatten().enumerate() {
        *byte = (words[STACK_START + 2 + i / 4] >> (8 * (i % 4))) as u8;
    }
    stack
}

fn pack_stack(words: &mut [u32; WORDS], stack: X87Stack) {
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
        std::array::from_fn(|i| u32::from_le_bytes(packet[4 * i..4 * i + 4].try_into().unwrap()));
    let mut owner: ControlInitImage = words[OWNER_START..ROW_START].try_into().unwrap();
    let mut stack = unpack_stack(&words);
    words[EVENT_COUNT..].fill(0);
    let seconds = words[1];
    update_physical_devices_12a40(
        &mut owner,
        NonZeroU32::new(OWNER).unwrap(),
        seconds,
        &mut Host {
            words: &mut words,
            fail: None,
        },
        &mut stack,
    )
    .unwrap();
    words[OWNER_START..ROW_START].copy_from_slice(&owner);
    pack_stack(&mut words, stack);
    for (slot, value) in packet.chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn encode(
    seed: u32,
    mode: u32,
    count: u32,
    alternate: u32,
    pattern: u32,
    occupied: u32,
) -> Vec<u8> {
    let mut random = seed | 1;
    let mut next = || {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random
    };
    let mut words: [u32; WORDS] = std::array::from_fn(|_| next());
    words[0] = mode;
    words[1] = FLOATS[(next() as usize) % FLOATS.len()];
    words[2] = next() % 9;
    words[3] = alternate;
    let owner: &mut ControlInitImage = (&mut words[OWNER_START..ROW_START]).try_into().unwrap();
    owner[0x50 / 4] = if pattern & 1 == 0 { 4 } else { next() % 12 };
    owner[0x1a4 / 4] = FLOATS[(next() as usize) % FLOATS.len()];
    owner[0x38 / 4] = match next() % 4 {
        0 => 0,
        1 => IFACE_A,
        2 => IFACE_B,
        _ => IFACE_C,
    };
    owner[0x55c / 4] = if pattern == 5 { ROW_B } else { ROW_A };
    owner[0x560 / 4] = count;
    for offset in [0x58c, 0x590, 0x594, 0x500] {
        owner[offset / 4] = FLOATS[(next() as usize) % FLOATS.len()];
    }
    set_byte(owner, 0x5b0, u8::from(mode & 0x100 != 0));
    set_byte(owner, 0x598, u8::from(mode & 0x200 != 0));
    set_byte(owner, 0x386, u8::from(mode & 0x400 != 0));
    for i in 0..8 {
        let flags = match pattern {
            0 => 0,
            1 => 0x20,
            2 => 0x40,
            3 => 0x60,
            4 => 0x10,
            _ => next() & 0x70,
        };
        words[DEVICE_START + i] = (next() & !0x70) | flags;
        words[KIND_START + i] = if next() & 1 == 0 { 15 } else { next() % 20 };
        for bank in 0..2 {
            let row = ROW_START + bank * 88 + i * 11;
            words[row] = DEVICE + (next() % 8) * 4;
            words[row + 5] = FLOATS[(next() as usize) % FLOATS.len()];
        }
    }
    let mut stack = X87Stack::EMPTY;
    for _ in 0..occupied {
        stack.fld_m32(FLOATS[(next() as usize) % 11]);
    }
    stack.status |= (next() & 0x473f) as u16;
    pack_stack(&mut words, stack);
    words[EVENT_COUNT..].fill(0);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/control-physical-devices.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, WORDS * 4, WORDS * 4, inputs)
}

// Two selected rows have sum 0.5 and threshold 2 * 0.5 - 1. The old
// subtraction of zero took the alarm path instead of clearing it.
fn threshold_vector() -> Vec<u8> {
    let mut words = [0; WORDS];
    words[1] = ONE;
    let owner: &mut ControlInitImage = (&mut words[OWNER_START..ROW_START]).try_into().unwrap();
    owner[0x55c / 4] = ROW_A;
    owner[0x560 / 4] = 2;
    owner[0x590 / 4] = 0x4120_0000;
    owner[0x58c / 4] = 0x4120_0000;
    owner[0x4f8 / 4] = 0x55;
    owner[0x358 / 4] = ONE;
    set_byte(owner, 0x598, 1);
    set_byte(owner, 0x386, 1);
    words[DEVICE_START] = 0x20;
    words[DEVICE_START + 1] = 0x20;
    words[ROW_START + 5] = 0x3e80_0000;
    words[ROW_START + 11 + 5] = 0x3e80_0000;
    words[STACK_START + 1] = 0xffff;
    for bank in 0..2 {
        for i in 0..8 {
            words[ROW_START + bank * 88 + i * 11] = DEVICE + i as u32 * 4;
        }
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

#[test]
fn two_rows_use_half_count_minus_one() {
    let mut packet = threshold_vector();
    run(&mut packet);
    let word =
        |index: usize| u32::from_le_bytes(packet[index * 4..index * 4 + 4].try_into().unwrap());
    assert_eq!(word(OWNER_START + 0x386 / 4) & 0x00ff_0000, 0);
    assert_eq!(word(OWNER_START + 0x588 / 4), ONE);
    assert_eq!(word(OWNER_START + 0x354 / 4), 0x3e80_0000);
    assert_eq!(word(OWNER_START + 0x358 / 4), ONE);
    assert_eq!(word(STACK_START), 0x4000);
    assert_eq!(word(STACK_START + 1), 0xffff);
    assert_eq!(word(EVENT_COUNT), 2);
    assert_eq!(word(EVENTS), 0x2800);
    assert_eq!(word(EVENTS + 1), 0x55);
    assert_eq!(word(EVENTS + 12), 0xfca0);
}

#[test]
fn failed_clear_preserves_prior_writes() {
    let packet = threshold_vector();
    let mut words: [u32; WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut owner: ControlInitImage = words[OWNER_START..ROW_START].try_into().unwrap();
    let mut stack = unpack_stack(&words);
    let result = update_physical_devices_12a40(
        &mut owner,
        NonZeroU32::new(OWNER).unwrap(),
        words[1],
        &mut Host {
            words: &mut words,
            fail: Some(0x2800),
        },
        &mut stack,
    );
    assert_eq!(result, Err(0x2800));
    assert_eq!(byte(&owner, 0x598), 0);
    assert_eq!(byte(&owner, 0x386), 1);
    assert_eq!(owner[0x594 / 4], 0);
    assert_eq!(words[EVENT_COUNT], 0);
}

// A single selected row skips the sum threshold and compares the owner values.
fn one_row_vector() -> Vec<u8> {
    let mut packet = threshold_vector();
    let mut put = |index: usize, value: u32| {
        packet[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
    };
    put(OWNER_START + 0x560 / 4, 1);
    put(OWNER_START + 0x590 / 4, 0x7f80_0000);
    put(OWNER_START + 0x594 / 4, 0x807f_ffff);
    put(ROW_START + 5, ONE);
    packet
}

#[test]
fn one_row_compares_the_owner_values() {
    let mut packet = one_row_vector();
    run(&mut packet);
    let word =
        |index: usize| u32::from_le_bytes(packet[index * 4..index * 4 + 4].try_into().unwrap());
    assert_eq!(word(OWNER_START + 0x386 / 4) & 0x00ff_0000, 0);
    assert_eq!(word(OWNER_START + 0x588 / 4), 0x7f80_0000);
    assert_eq!(word(OWNER_START + 0x354 / 4), ONE);
    assert_eq!(word(STACK_START), 0x4002);
    assert_eq!(word(STACK_START + 1), 0xffff);
    assert_eq!(word(EVENT_COUNT), 2);
    assert_eq!(word(EVENTS), 0x2800);
    assert_eq!(word(EVENTS + 12), 0xfca0);
}

fn scenario(
    rows: &[(u32, u32)],
    aggregate: u32,
    baseline: u32,
    active: u8,
    mode: u32,
    interface: u32,
) -> Vec<u8> {
    let mut packet = threshold_vector();
    let mut put = |index: usize, value: u32| {
        packet[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
    };
    put(0, mode);
    put(2, 3);
    put(3, 2);
    put(OWNER_START + 0x38 / 4, interface);
    put(OWNER_START + 0x560 / 4, rows.len() as u32);
    put(OWNER_START + 0x590 / 4, aggregate);
    put(OWNER_START + 0x594 / 4, baseline);
    put(OWNER_START + 0x384 / 4, u32::from(active) << 16);
    put(OWNER_START + 0x4f4 / 4, 0x44);
    put(OWNER_START + 0x500 / 4, 0x4000_0000);
    for (i, &(flags, value)) in rows.iter().enumerate() {
        put(DEVICE_START + i, flags);
        put(ROW_START + i * 11 + 5, value);
    }
    for (i, kind) in [15, 2, 15].into_iter().enumerate() {
        put(KIND_START + i, kind);
    }
    packet
}

fn scenarios() -> Vec<Vec<u8>> {
    let quarter = 0x3e80_0000;
    let two = 0x4000_0000;
    let ten = 0x4120_0000;
    let negative_one = 0xbf80_0000;
    vec![
        scenario(&[], ten, 0, 0, 0, 0),
        scenario(&[], 0, ten, 0, 0x7e, IFACE_A),
        scenario(&[(0x10, 0)], 0, ten, 1, 0, IFACE_A),
        scenario(&[(0x20, quarter), (0x40, quarter)], ten, 0, 1, 0, IFACE_A),
        scenario(&[(0x20, negative_one), (0x40, 0)], ten, 0, 0, 0xfe, IFACE_A),
        scenario(
            &[(0x60, two), (0x20, quarter), (0x40, ONE)],
            ten,
            0,
            1,
            0x80,
            0,
        ),
        scenario(&[(0x10, 0), (0, ONE)], 0x7fc1_2345, ten, 0, 0, IFACE_A),
        scenario(&[(0x60, 0x7f80_0111)], ten, 0, 0, 0, IFACE_A),
        scenario(
            &[(0x20, 0x8000_0000), (0x40, 1)],
            0x7f80_0000,
            0x807f_ffff,
            1,
            0,
            0,
        ),
    ]
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 control-physical-devices.exe fixture"]
fn fixed_matches_original() {
    let mut inputs = vec![threshold_vector(), one_row_vector()];
    inputs.extend(scenarios());
    for mode in [0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x201, 0x402, 0x7ff] {
        for count in [0, 1, 3, 8] {
            for pattern in 0..6 {
                inputs.push(encode(
                    0x1234 + count * 17 + pattern,
                    mode,
                    count,
                    8 - count,
                    pattern,
                    0,
                ));
            }
        }
    }
    for batch in inputs.chunks(64) {
        for (case, (input, (_, expected))) in batch.iter().zip(original(batch)).enumerate() {
            let mut actual = input.clone();
            run(&mut actual);
            let difference = actual.iter().zip(&expected).position(|(a, b)| a != b);
            assert!(
                difference.is_none(),
                "fixed case {case}, byte {:?}: original {:#04x}, Rust {:#04x}",
                difference,
                difference.map_or(0, |i| expected[i]),
                difference.map_or(0, |i| actual[i])
            );
        }
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 control-physical-devices.exe fixture"]
fn generated_matches_original() {
    property::compare(
        "Control.dll RVA 0x12a40",
        property::seed(0x12a40),
        1024,
        (
            any::<u32>(),
            0u32..0x800,
            0u32..=8,
            0u32..=8,
            0u32..6,
            0u32..=3,
        ),
        |(seed, mode, count, alternate, pattern, occupied)| {
            encode(seed, mode, count, alternate, pattern, occupied)
        },
        original,
        run,
    );
}
