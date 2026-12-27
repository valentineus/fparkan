use super::*;
use crate::{
    control::damage_message::{
        amount::{damage_amount_31_e980, DamageAmountHost},
        dispatcher::{
            damage_message_e980, DamageMessageImage, DamageMessageServices, DamageOwnerParts,
        },
    },
    oracle, property,
};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER: u32 = 0x1000_0000;
const ROW_A: u32 = 0x2000_0000;
const ROW_B: u32 = 0x2100_0000;
const OWNER_START: usize = 8;
const ROW_START: usize = OWNER_START + 0x61c / 4;
const MAX_START: usize = ROW_START + 2 * 8 * 11;
const STACK_START: usize = MAX_START + 8;
const EVENT_COUNT: usize = STACK_START + 22;
const EVENTS: usize = EVENT_COUNT + 1;
const WORDS: usize = EVENTS + 128 * 6;

fn byte(owner: &ControlInitImage, offset: usize) -> u8 {
    (owner[offset / 4] >> ((offset & 3) * 8)) as u8
}

fn set_byte(owner: &mut ControlInitImage, offset: usize, value: u8) {
    let shift = (offset & 3) * 8;
    let word = &mut owner[offset / 4];
    *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
}

struct Host<'a> {
    words: &'a mut [u32; WORDS],
}

impl Host<'_> {
    fn index(address: u32) -> Option<usize> {
        for (base, start) in [(ROW_A, ROW_START), (ROW_B, ROW_START + 88)] {
            let offset = address.wrapping_sub(base) as usize;
            if offset & 3 == 0 && offset < 88 * 4 {
                return Some(start + offset / 4);
            }
        }
        None
    }

    fn event(&mut self, owner: &ControlInitImage, kind: u32, ordinal: u32, value: u32, extra: u32) {
        let count = self.words[EVENT_COUNT] as usize;
        assert!(count < 128);
        self.words[EVENTS + count * 6..EVENTS + (count + 1) * 6].copy_from_slice(&[
            kind,
            ordinal,
            value,
            extra,
            owner[0x590 / 4],
            u32::from(byte(owner, 0x598)),
        ]);
        self.words[EVENT_COUNT] += 1;
    }

    fn row(owner: &ControlInitImage, ordinal: u32) -> u32 {
        owner[0x55c / 4].wrapping_add(ordinal.wrapping_mul(0x2c))
    }

    fn write(&mut self, address: u32, value: u32) -> Result<(), u32> {
        let index = Self::index(address).ok_or(address)?;
        self.words[index] = value;
        Ok(())
    }

    // The fixture runs the separately verified +0x10f30 on the native side.
    // These test owners use class 3, so its depletion path has no scene calls.
    fn apply_10f30(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), u32> {
        stack.fld_m32(delta);
        if stack.fcomp_m32(ZERO) & C3 != 0 {
            return Ok(());
        }
        let row = Self::row(owner, ordinal);
        let previous = self.read_word(owner, row.wrapping_add(8))?;
        stack.fld_m32(delta);
        stack.fadd_m32(previous);
        self.write(row.wrapping_add(8), stack.fstp_m32())?;
        let maximum = self.maximum(owner, ordinal, stack, errno)?;
        stack.fld_m32(ZERO);
        let amount = self.read_word(owner, row.wrapping_add(8))?;
        let candidate = if stack.fcomp_m32(amount) & (C0 | C3) != 0 {
            amount
        } else {
            ZERO
        };
        stack.fld_m32(maximum);
        let amount = if stack.fcomp_m32(candidate) & C0 != 0 {
            maximum
        } else {
            candidate
        };
        stack.fld_m32(previous);
        let same = stack.fcomp_m32(amount) & C3 != 0;
        self.write(row.wrapping_add(8), amount)?;
        if same {
            return Ok(());
        }
        if accumulate as u8 != 0 {
            stack.fld_m32(amount);
            stack.fsub_m32(previous);
            stack.fadd_m32(self.read_word(owner, row.wrapping_add(0x10))?);
            self.write(row.wrapping_add(0x10), stack.fstp_m32())?;
            if self.words[OWNER_START + 0x618 / 4] as u8 != 0 {
                self.write(row.wrapping_add(8), previous)?;
                return Ok(());
            }
        }
        stack.fld_m32(amount);
        stack.fsub_m32(previous);
        stack.fadd_m32(owner[0x590 / 4]);
        let aggregate = stack.fstp_m32();
        stack.fld_m32(ZERO);
        let aggregate = if stack.fcomp_m32(aggregate) & (C0 | C3) != 0 {
            aggregate
        } else {
            ZERO
        };
        set_byte(owner, 0x598, 1);
        owner[0x590 / 4] = aggregate;
        stack.fld_m32(amount);
        stack.fdiv_m32(maximum);
        let ratio = stack.fst_m32();
        self.write(row.wrapping_add(0x14), stack.fstp_m32())?;
        self.event(owner, 0x34, ordinal, ratio, 0x200);
        let amount = self.read_word(owner, row.wrapping_add(8))?;
        stack.fld_m32(amount);
        let flags = self.read_word(owner, row.wrapping_add(0x28))?;
        if stack.fcomp_m32(ZERO) & C3 == 0 {
            self.write(row.wrapping_add(0x28), flags & !0x10)?;
        } else {
            self.write(row.wrapping_add(0x28), flags | 0x10)?;
            if (ordinal == 0 || flags & 1 != 0) && owner[0x550 / 4] != 0xfffe {
                owner[0x550 / 4] = 0xfffe;
                assert_eq!(owner[0x50 / 4], 3);
            }
        }
        Ok(())
    }
}

impl PhysicalDistributionHost for Host<'_> {
    type Error = u32;

    fn read_byte(&mut self, _: &ControlInitImage, address: u32) -> Result<u8, u32> {
        if address == OWNER + 0x618 {
            return Ok(self.words[OWNER_START + 0x618 / 4] as u8);
        }
        let aligned = address & !3;
        let index = Self::index(aligned).ok_or(address)?;
        Ok((self.words[index] >> ((address & 3) * 8)) as u8)
    }

    fn read_word(&mut self, _: &ControlInitImage, address: u32) -> Result<u32, u32> {
        Self::index(address)
            .map(|index| self.words[index])
            .ok_or(address)
    }

    fn maximum(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<u32, u32> {
        if ordinal >= 8 {
            return Err(ordinal);
        }
        self.event(owner, 0xc, ordinal, 0, 0);
        let maximum = self.words[MAX_START + ordinal as usize];
        let behavior = self.words[3];
        if behavior & 1 != 0 {
            self.write(Self::row(owner, ordinal).wrapping_add(8), self.words[6])?;
        }
        if behavior & 2 != 0 {
            owner[0x560 / 4] = self.words[5];
        }
        if behavior & 4 != 0 {
            owner[0x55c / 4] = ROW_B;
        }
        Ok(maximum)
    }

    fn apply_delta(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), u32> {
        if ordinal >= 8 {
            return Err(ordinal);
        }
        self.event(owner, 0x10f30, ordinal, delta, accumulate);
        self.apply_10f30(owner, ordinal, delta, accumulate, stack, errno)?;
        if self.words[3] & 8 != 0 {
            owner[0x560 / 4] = self.words[5];
            owner[0x55c / 4] = ROW_B;
            *errno = self.words[7];
        }
        Ok(())
    }

    fn cascade(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        effects: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), u32> {
        self.event(owner, 0x11130, ordinal, effects, 0);
        Ok(())
    }
}

impl DamageAmountHost for Host<'_> {
    fn read_amount_input(&mut self, owner: &ControlInitImage) -> Result<u32, u32> {
        match self.words[2] {
            0 => Ok(self.words[0]),
            1 => Ok(owner[0x58c / 4]),
            2 => Ok(owner[0x590 / 4]),
            3 => self.read_word(owner, Self::row(owner, 0).wrapping_add(8)),
            4 => self.read_word(owner, Self::row(owner, 1).wrapping_add(0xc)),
            kind => Err(kind),
        }
    }
}

// Reuse the same external calls and event recording for the full dispatcher.
struct DispatchHost<'a, 'b>(&'a mut Host<'b>);

impl DamageMessageServices for DispatchHost<'_, '_> {
    type Error = u32;

    fn read_byte(&mut self, address: u32) -> Result<u8, u32> {
        let index = Host::index(address & !3).ok_or(address)?;
        Ok((self.0.words[index] >> ((address & 3) * 8)) as u8)
    }

    fn read_word(&mut self, address: u32) -> Result<u32, u32> {
        if address == 0x3000_0000 {
            return Ok(self.0.words[0]);
        }
        Host::index(address)
            .map(|index| self.0.words[index])
            .ok_or(address)
    }

    fn write_word(&mut self, address: u32, value: u32) -> Result<(), u32> {
        self.0.write(address, value)
    }

    fn notify_multiplier(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        _: u32,
        _: u32,
        _: &mut u32,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        Err(u32::MAX)
    }

    fn notify_target(
        &mut self,
        _: &mut DamageOwnerParts<'_>,
        _: u32,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        Err(u32::MAX)
    }

    fn maximum(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        ordinal: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<u32, u32> {
        self.0.maximum(owner.head, ordinal, stack, errno)
    }

    fn apply_delta(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), u32> {
        self.0
            .apply_delta(owner.head, ordinal, delta, accumulate, stack, errno)
    }

    fn cascade(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), u32> {
        self.0.cascade(owner.head, ordinal, effects, stack, errno)
    }
}

fn run_impl(packet: &mut [u8], message_31: bool, dispatch: bool) -> u32 {
    let mut words: [u32; WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(packet[4 * i..4 * i + 4].try_into().unwrap()));
    let mut owner: ControlInitImage = words[OWNER_START..OWNER_START + 0x5c4 / 4]
        .try_into()
        .unwrap();
    let mut stack = X87Stack::EMPTY;
    stack.status = words[STACK_START] as u16;
    stack.tags = words[STACK_START + 1] as u16;
    for (i, byte) in stack.st.iter_mut().flatten().enumerate() {
        *byte = (words[STACK_START + 2 + i / 4] >> (8 * (i % 4))) as u8;
    }
    let (delta, mode, revive, mut errno) = (words[0], words[1], words[2], words[4]);
    words[EVENT_COUNT..].fill(0);
    let base = NonZeroU32::new(OWNER).unwrap();
    if dispatch {
        let mut image: DamageMessageImage = [0; 0x668 / 4];
        image[..0x61c / 4].copy_from_slice(&words[OWNER_START..OWNER_START + 0x61c / 4]);
        let input = match words[2] {
            0 => 0x3000_0000,
            1 => OWNER + 0x58c,
            2 => OWNER + 0x590,
            3 => owner[0x55c / 4] + 8,
            4 => owner[0x55c / 4] + 0x2c + 0xc,
            alias => panic!("invalid input alias {alias}"),
        };
        words[0] = damage_message_e980(
            &mut image,
            base,
            0x31,
            input,
            &mut DispatchHost(&mut Host { words: &mut words }),
            &mut stack,
            &mut errno,
        )
        .unwrap();
        owner.copy_from_slice(&image[..0x5c4 / 4]);
        words[OWNER_START + 0x5c4 / 4..OWNER_START + 0x61c / 4]
            .copy_from_slice(&image[0x5c4 / 4..0x61c / 4]);
    } else if message_31 {
        words[0] = damage_amount_31_e980(
            &mut owner,
            base,
            &mut Host { words: &mut words },
            &mut stack,
            &mut errno,
        )
        .unwrap();
    } else {
        distribute_physical_amount_10ba0(
            &mut owner,
            base,
            delta,
            mode,
            revive,
            &mut Host { words: &mut words },
            &mut stack,
            &mut errno,
        )
        .unwrap();
    }
    words[4] = errno;
    words[OWNER_START..OWNER_START + 0x5c4 / 4].copy_from_slice(&owner);
    words[STACK_START] = u32::from(stack.status);
    words[STACK_START + 1] = u32::from(stack.tags);
    for (i, &byte) in stack.st.iter().flatten().enumerate() {
        let index = STACK_START + 2 + i / 4;
        let shift = 8 * (i % 4);
        words[index] = (words[index] & !(0xff << shift)) | (u32::from(byte) << shift);
    }
    for (slot, word) in packet.chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn run(packet: &mut [u8]) -> u32 {
    run_impl(packet, false, false)
}

fn run_message_31(packet: &mut [u8]) -> u32 {
    run_impl(packet, true, false)
}

fn run_dispatch_31(packet: &mut [u8]) -> u32 {
    run_impl(packet, true, true)
}

fn run_both_31(packet: &mut [u8]) -> u32 {
    let (direct, dispatched) = packet.split_at_mut(packet.len() / 2);
    let direct_result = run_message_31(direct);
    let dispatch_result = run_dispatch_31(dispatched);
    direct_result | dispatch_result
}

fn original_impl(inputs: &[Vec<u8>], message_31: bool) -> Vec<(u32, Vec<u8>)> {
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/control-physical-distribution.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    if message_31 {
        command.arg("--message-31");
    }
    oracle::standalone_results(command, WORDS * 4, WORDS * 4, inputs)
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    original_impl(inputs, false)
}

fn original_message_31(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    original_impl(inputs, true)
}

fn original_both_31(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let single: Vec<_> = inputs
        .iter()
        .map(|packet| {
            let (direct, dispatched) = packet.split_at(packet.len() / 2);
            assert_eq!(direct, dispatched);
            direct.to_vec()
        })
        .collect();
    original_message_31(&single)
        .into_iter()
        .map(|(result, mut packet)| {
            packet.extend_from_within(..);
            (result, packet)
        })
        .collect()
}

fn encode(
    seed: u32,
    mode: u32,
    revive: u32,
    behavior: u32,
    count: u32,
    delta: u32,
    suspended: bool,
) -> Vec<u8> {
    let mut random = seed | 1;
    let mut next = || {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random
    };
    let mut words = [0_u32; WORDS];
    words[0] = delta;
    words[1] = mode;
    words[2] = revive;
    words[3] = behavior;
    words[4] = next();
    words[5] = next() % 9;
    words[6] = ((next() % 33) as f32 * 0.25).to_bits();
    words[7] = next();
    let owner = &mut words[OWNER_START..OWNER_START + 0x61c / 4];
    owner[0x50 / 4] = 3;
    owner[0x550 / 4] = u32::MAX;
    owner[0x55c / 4] = if seed & 2 != 0 { ROW_B } else { ROW_A };
    owner[0x560 / 4] = count;
    owner[0x598 / 4] = next() & 1;
    owner[0x618 / 4] = u32::from(suspended);
    let mut total = 0.0_f32;
    let mut maximum_total = 0.0_f32;
    for i in 0..8 {
        let maximum = ((next() % 32 + 1) as f32) * 0.5;
        let amount = maximum * ((next() % 5) as f32 * 0.25);
        words[MAX_START + i] = maximum.to_bits();
        for bank in 0..2 {
            let row = ROW_START + bank * 88 + i * 11;
            words[row + 2] = if bank == 0 {
                amount.to_bits()
            } else {
                (maximum * 0.5).to_bits()
            };
            words[row + 3] = words[row + 2];
            words[row + 4] = (next() as f32 * 0.000001).to_bits();
            words[row + 5] = if bank == 0 {
                (amount / maximum).to_bits()
            } else {
                0.5_f32.to_bits()
            };
            words[row + 10] = if next() & 1 == 0 { 2 } else { 0x12 };
        }
        if i < count as usize {
            total += amount;
            maximum_total += maximum;
        }
    }
    words[OWNER_START + 0x590 / 4] = total.to_bits();
    words[OWNER_START + 0x58c / 4] = maximum_total.to_bits();
    let mut stack = X87Stack::EMPTY;
    for _ in 0..(next() % 3) {
        stack.fld_m32((next() as f32 * 0.125).to_bits());
    }
    stack.status |= (next() & 0x473f) as u16;
    words[STACK_START] = u32::from(stack.status);
    words[STACK_START + 1] = u32::from(stack.tags);
    for (i, &byte) in stack.st.iter().flatten().enumerate() {
        words[STACK_START + 2 + i / 4] |= u32::from(byte) << (8 * (i % 4));
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn message_packet(seed: u32, alias: u32, count: u32, input: u32, suspended: bool) -> Vec<u8> {
    encode(seed, 1, alias, 0, count, input, suspended)
}

fn set_packet_word(packet: &mut [u8], index: usize, value: u32) {
    packet[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn message_rounding_packet() -> Vec<u8> {
    let mut packet = message_packet(1, 0, 1, 0x3380_0000, false);
    set_packet_word(&mut packet, OWNER_START + 0x58c / 4, 0x0080_0000);
    set_packet_word(&mut packet, OWNER_START + 0x590 / 4, 0x8000_0001);
    set_packet_word(&mut packet, ROW_START + 2, ONE_BITS);
    set_packet_word(&mut packet, MAX_START, 0x4000_0000);
    packet
}

#[test]
fn message_keeps_the_product_in_x87_until_subtraction() {
    // The product is 2^-150. A single store after subtraction rounds
    // 3 * 2^-150 to 0x00000002, while an early product store gives 0x00000001.
    let mut packet = message_rounding_packet();
    run_message_31(&mut packet);
    let word =
        |index: usize| u32::from_le_bytes(packet[index * 4..index * 4 + 4].try_into().unwrap());
    let apply = (0..word(EVENT_COUNT) as usize)
        .map(|i| EVENTS + i * 6)
        .find(|&i| word(i) == 0x10f30)
        .expect("distribution applied the delta");
    assert_eq!(word(apply + 2), 2);
    let rounded_product = (f32::from_bits(0x0080_0000) * f32::from_bits(0x3380_0000)).to_bits();
    assert_eq!(rounded_product, 0);
    assert_eq!(
        (f32::from_bits(rounded_product) - f32::from_bits(0x8000_0001)).to_bits(),
        1
    );
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 physical distribution fixture"]
fn message_31_matches_original_with_live_distribution() {
    let mut inputs = Vec::new();
    inputs.push(message_rounding_packet());
    for input in [
        0,
        0x8000_0000,
        1,
        0x3f00_0000,
        ONE_BITS,
        0x4000_0000,
        0xbf80_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f80_0001,
    ] {
        for alias in 0..=4 {
            for count in [0, 1, 3, 8] {
                for suspended in [false, true] {
                    inputs.push(message_packet(
                        0x1237 + count,
                        alias,
                        count,
                        input,
                        suspended,
                    ));
                }
            }
        }
    }
    for batch in inputs.chunks(16) {
        for (case, (input, (_, expected))) in
            batch.iter().zip(original_message_31(batch)).enumerate()
        {
            let mut actual = input.clone();
            run_message_31(&mut actual);
            if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
                panic!(
                    "message case {case}, byte {i:#x}: original {:#04x}, Rust {:#04x}",
                    expected[i], actual[i]
                );
            }
            let mut dispatched = input.clone();
            run_dispatch_31(&mut dispatched);
            if let Some(i) = dispatched.iter().zip(&expected).position(|(a, b)| a != b) {
                panic!(
                    "dispatcher case {case}, byte {i:#x}: original {:#04x}, Rust {:#04x}",
                    expected[i], dispatched[i]
                );
            }
        }
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 physical distribution fixture"]
fn message_31_property() {
    let input = prop_oneof![
        (0u32..=128).prop_map(|n| (n as f32 * 0.03125).to_bits()),
        prop::sample::select(vec![
            0,
            0x8000_0000,
            1,
            0xbf80_0000,
            0x7fc1_2345,
            0x7f80_0001
        ]),
    ];
    property::compare(
        "Control.dll +e980 selector 0x31 / direct leaf and dispatcher",
        property::seed(0xe98031),
        1024,
        (
            any::<u32>(),
            0u32..=4,
            0u32..=8,
            input,
            any::<bool>(),
            0u32..16,
        ),
        |(seed, alias, count, input, suspended, behavior)| {
            let mut packet = message_packet(seed, alias, count, input, suspended);
            set_packet_word(&mut packet, 3, behavior);
            packet.extend_from_within(..);
            packet
        },
        original_both_31,
        run_both_31,
    );
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 physical distribution fixture"]
fn boundaries_match_original() {
    let mut inputs = Vec::new();
    for delta in [
        0,
        0x8000_0000,
        1,
        0x3e80_0000,
        0x4120_0000,
        0x3f80_0000,
        0xbf80_0000,
        0xc220_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f80_0111,
    ] {
        for mode in [0, 1, 0x100, 0x101] {
            for revive in [0, 1] {
                for count in [0, 1, 3, 8] {
                    inputs.push(encode(0x1234 + count, mode, revive, 0, count, delta, false));
                }
            }
        }
    }
    for behavior in 1..16 {
        for mode in [0, 1] {
            inputs.push(encode(
                0x8731,
                mode,
                0,
                behavior,
                5,
                2.0_f32.to_bits(),
                false,
            ));
            inputs.push(encode(
                0x8731,
                mode,
                1,
                behavior,
                5,
                (-2.0_f32).to_bits(),
                false,
            ));
        }
    }
    inputs.push(encode(1, 1, 1, 0, 4, ONE_BITS, true));
    for batch in inputs.chunks(32) {
        for (case, (input, (_, expected))) in batch.iter().zip(original(batch)).enumerate() {
            let mut actual = input.clone();
            run(&mut actual);
            if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
                panic!(
                    "fixed case {case}, byte {i:#x}: original {:#04x}, Rust {:#04x}",
                    expected[i], actual[i]
                );
            }
        }
    }
}

const ONE_BITS: u32 = 0x3f80_0000;

#[test]
fn sequential_keeps_the_unspent_request() {
    // GOG Control.dll +0x10ba0, CW 0x007f. Two exhausted rows precede the
    // third row, which accepts 5 of the requested 10 units.
    let mut packet = encode(0x1237, 1, 0, 0, 3, 10.0_f32.to_bits(), false);
    run(&mut packet);
    let word =
        |index: usize| u32::from_le_bytes(packet[index * 4..index * 4 + 4].try_into().unwrap());
    assert_eq!(word(OWNER_START + 0x590 / 4), 0x41a6_0000);
    assert_eq!(word(EVENT_COUNT), 6);
    let st7 = STACK_START * 4 + 8 + 7 * 10;
    assert_eq!(
        &packet[st7..st7 + 10],
        &[0, 0, 0, 0, 0, 0, 0, 0xa0, 1, 0x40]
    );
}

#[test]
fn sequential_preserves_the_residual_after_a_single_row() {
    // Reduced seed 68512, case 1, checked against Control.dll +0x10ba0.
    let mut packet = encode(26_779_546, 1, 0, 0, 1, 0x3f20_0000, false);
    run(&mut packet);
    let word =
        |index: usize| u32::from_le_bytes(packet[index * 4..index * 4 + 4].try_into().unwrap());
    assert_eq!(word(OWNER_START + 0x590 / 4), 0x3f40_0000);
    assert_eq!(word(STACK_START), 0x3819);
    assert_eq!(word(EVENT_COUNT), 6);
    let st7 = STACK_START * 4 + 8 + 7 * 10;
    assert_eq!(
        &packet[st7..st7 + 10],
        &[0, 0, 0, 0, 0, 0, 0, 0x80, 0xfc, 0x3f]
    );
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 physical distribution fixture"]
fn properties_match_original() {
    let deltas = prop_oneof![
        any::<u32>()
            .prop_map(|x| (x as i32 % 200) as f32 * 0.125)
            .prop_map(f32::to_bits),
        prop::sample::select(vec![
            0,
            0x8000_0000,
            1,
            0x7f80_0000,
            0xff80_0000,
            0x7fc1_2345,
            0x7f80_0111
        ]),
    ];
    property::compare(
        "Control.dll RVA 0x10ba0",
        property::seed(0x10ba0),
        1024,
        (
            any::<u32>(),
            0_u32..4,
            0_u32..2,
            0_u32..16,
            0_u32..=8,
            deltas,
            any::<bool>(),
        ),
        |(seed, mode, revive, behavior, count, delta, suspended)| {
            encode(seed, mode, revive, behavior, count, delta, suspended)
        },
        original,
        run,
    );
}
