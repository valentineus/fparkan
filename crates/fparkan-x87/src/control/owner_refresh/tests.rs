use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER: u32 = 0x1000_0000;
const SCENE: u32 = 0x2000_0000;
const MATRIX: u32 = 0x2100_0000;
const BACKING_A: u32 = 0x2200_0000;
const BACKING_B: u32 = 0x2300_0000;
const RECORDS: u32 = 0x2400_0000;
const OWNER_START: usize = 2;
const MATRIX_START: usize = OWNER_START + 0x5c4 / 4;
const A_START: usize = MATRIX_START + 16;
const B_START: usize = A_START + 16;
const RECORD_START: usize = B_START + 16;
const STACK_START: usize = RECORD_START + 3 * 40;
const COUNT: usize = STACK_START + 22;
const EVENTS: usize = COUNT + 1;
const WORDS: usize = EVENTS + 24 * 6;

struct Host<'a> {
    words: &'a mut [u32; WORDS],
    fail_at: Option<u32>,
}

impl Host<'_> {
    fn index(address: u32) -> Option<usize> {
        if address & 3 != 0 {
            return None;
        }
        for (base, start, len) in [
            (MATRIX, MATRIX_START, 16),
            (BACKING_A, A_START, 16),
            (BACKING_B, B_START, 16),
            (RECORDS, RECORD_START, 120),
        ] {
            let word = address.wrapping_sub(base) as usize / 4;
            if word < len {
                return Some(start + word);
            }
        }
        None
    }

    fn record(&mut self, owner: &ControlInitImage, kind: u32, argument: u32) -> Result<(), u32> {
        let count = self.words[COUNT] as usize;
        if count >= 24 {
            return Err(0xffff_ffff);
        }
        self.words[EVENTS + count * 6..EVENTS + (count + 1) * 6].copy_from_slice(&[
            kind,
            argument,
            owner[0xe4 / 4],
            owner[0xdc / 4],
            owner[0xfc / 4],
            owner[0x370 / 4],
        ]);
        self.words[COUNT] += 1;
        if self.fail_at == Some(kind) {
            Err(kind)
        } else {
            Ok(())
        }
    }
}

impl ControlRefreshHost for Host<'_> {
    type Error = u32;

    fn read_word(&mut self, _: &ControlInitImage, address: u32) -> Result<u32, u32> {
        Self::index(address)
            .map(|i| self.words[i])
            .ok_or(0xffff_0001)
    }

    fn write_word(
        &mut self,
        _: &mut ControlInitImage,
        address: u32,
        value: u32,
    ) -> Result<(), u32> {
        let i = Self::index(address).ok_or(0xffff_0002_u32)?;
        if !(A_START..RECORD_START).contains(&i) {
            return Err(0xffff_0003);
        }
        self.words[i] = value;
        Ok(())
    }

    fn scene_matrix(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        _: &mut X87Stack,
    ) -> Result<u32, u32> {
        if receiver != SCENE {
            return Err(0xffff_0004);
        }
        self.record(owner, 0x7a45, 2)?;
        Ok(if self.words[0] & 1 != 0 {
            OWNER + 0x2a0
        } else {
            MATRIX
        })
    }

    fn call_owner(
        &mut self,
        owner: &mut ControlInitImage,
        rva: u32,
        argument: Option<u32>,
        stack: &mut X87Stack,
    ) -> Result<(), u32> {
        self.record(owner, rva, argument.unwrap_or(0))?;
        if rva == 0x2dc20 && self.words[0] & 0x10 != 0 {
            stack.fld_m32(0x3f80_0000);
        }
        if rva == 0x9ee0 && self.words[0] & 4 != 0 {
            owner[0xfc / 4] = owner[0xfc / 4].wrapping_add(1) % 4;
        }
        if rva == 0x19df0 && self.words[0] & 8 != 0 {
            owner[0x34 / 4] = if owner[0x34 / 4] == 0 { 1 } else { 0 };
        }
        Ok(())
    }

    fn allocate(
        &mut self,
        owner: &ControlInitImage,
        bytes: u32,
        _: &mut X87Stack,
    ) -> Result<u32, u32> {
        self.record(owner, 0x32ded, bytes)?;
        Ok(if self.words[0] & 2 != 0 || bytes > 64 {
            0
        } else {
            BACKING_B
        })
    }

    fn release(
        &mut self,
        owner: &ControlInitImage,
        address: u32,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        if address != BACKING_A && address != BACKING_B {
            return Err(0xffff_0005);
        }
        self.record(owner, 0x32de2, address)
    }

    fn notify_flags(
        &mut self,
        owner: &mut ControlInitImage,
        _: u32,
        flags: u32,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        self.record(owner, 0x7bd0, flags)
    }
}

fn stack_from(words: &[u32; WORDS]) -> X87Stack {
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
        std::array::from_fn(|i| u32::from_le_bytes(packet[4 * i..4 * i + 4].try_into().unwrap()));
    let mut owner: ControlInitImage = words[OWNER_START..MATRIX_START].try_into().unwrap();
    let mut stack = stack_from(&words);
    words[COUNT..].fill(0);
    let argument = NonZeroU32::new(words[1]).unwrap();
    let mut host = Host {
        words: &mut words,
        fail_at: None,
    };
    refresh_owner_7830_4_nonzero(
        &mut owner,
        NonZeroU32::new(OWNER).unwrap(),
        argument,
        &mut host,
        &mut stack,
    )
    .unwrap();
    words[OWNER_START..MATRIX_START].copy_from_slice(&owner);
    store_stack(&mut words, stack);
    for (slot, value) in packet.chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn encode(
    flags: u32,
    argument: u32,
    clock: u32,
    length: u32,
    capacity: u32,
    index: u32,
    count: u32,
    seed: u32,
) -> Vec<u8> {
    let mut random = seed;
    let mut words: [u32; WORDS] = std::array::from_fn(|_| {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random
    });
    words[0] = flags;
    words[1] = argument;
    let o = OWNER_START;
    words[o + 0x1c / 4] = SCENE;
    words[o + 0x34 / 4] = u32::from(seed & 1 != 0);
    words[o + 0x50 / 4] = if seed & 2 != 0 { 10 } else { 0 };
    words[o + 0xe4 / 4] = clock;
    words[o + 0xfc / 4] = index;
    words[o + 0x36c / 4] = BACKING_A;
    words[o + 0x370 / 4] = length;
    words[o + 0x374 / 4] = capacity;
    words[o + 0x394 / 4] = count;
    words[o + 0x39c / 4] = RECORDS;
    words[STACK_START..COUNT].fill(0);
    words[STACK_START + 1] = 0xffff;
    if flags & 0x10 != 0 {
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0xbf80_0000);
        store_stack(&mut words, stack);
    }
    words[COUNT..].fill(0);
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/control-owner-refresh.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, WORDS * 4, WORDS * 4, inputs)
}

#[test]
fn host_failures_stop_at_the_first_call() {
    let input = encode(0, 100, 0, 0, 0, 0, 1, 1);
    let mut words: [u32; WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(input[4 * i..4 * i + 4].try_into().unwrap()));
    let initial: ControlInitImage = words[OWNER_START..MATRIX_START].try_into().unwrap();
    for kind in [
        0x7a45, 0x2dbd0, 0x2dc20, 0x9ee0, 0x32ded, 0x32de2, 0x19df0, 0x9950, 0x2800,
    ] {
        let mut owner = initial;
        words[COUNT..].fill(0);
        let mut host = Host {
            words: &mut words,
            fail_at: Some(kind),
        };
        let mut stack = X87Stack::EMPTY;
        let result = refresh_owner_7830_4_nonzero(
            &mut owner,
            NonZeroU32::new(OWNER).unwrap(),
            NonZeroU32::new(100).unwrap(),
            &mut host,
            &mut stack,
        );
        assert_eq!(result, Err(kind));
        let n = host.words[COUNT] as usize;
        assert_eq!(host.words[EVENTS + (n - 1) * 6], kind);
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 control-owner-refresh.exe fixture"]
fn refresh_boundaries_match_original() {
    let mut inputs = Vec::new();
    for flags in 0..32 {
        for clock in [0, 0x8000_0000, 0x7fc1_2345, 0x3f80_0000, 0xbf80_0000] {
            for (length, capacity, index, count) in
                [(0, 0, 0, 0), (7, 8, 1, 2), (8, 16, 3, 3), (8, 0, 2, 3)]
            {
                inputs.push(encode(
                    flags,
                    u32::MAX,
                    clock,
                    length,
                    capacity,
                    index,
                    count,
                    flags + 1,
                ));
            }
        }
    }
    for (case, (input, (code, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        assert_eq!(code, 0);
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), 0);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "case {case} byte {offset:#x}: original {:02x}, Rust {:02x}",
                expected[offset], actual[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 control-owner-refresh.exe fixture"]
fn refresh_properties_match_original() {
    for seed in [property::seed(0x7830_4), 1, u64::MAX] {
        property::compare(
            "Control.dll RVA 0x7830 message 4/nonzero",
            seed,
            1024,
            (
                0u32..32,
                1u32..=u32::MAX,
                prop_oneof![
                    Just(0u32),
                    Just(0x8000_0000),
                    Just(0x7fc1_2345),
                    any::<u32>()
                ],
                0u32..9,
                prop_oneof![Just(0u32), Just(8), Just(16)],
                0u32..4,
                0u32..4,
                any::<u32>(),
            ),
            |(flags, argument, clock, length, capacity, index, count, seed)| {
                encode(flags, argument, clock, length, capacity, index, count, seed)
            },
            original,
            run,
        );
    }
}
