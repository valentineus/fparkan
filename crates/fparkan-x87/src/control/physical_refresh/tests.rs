use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER: u32 = 0x1000_0000;
const RECORD: u32 = 0x2000_0000;
const SPARE: u32 = 0x2100_0000;
const ROW: u32 = 0x3000_0000;
const KIND: u32 = 0x4000_0000;
const OBJECT: u32 = 0x5000_0000;
const SCENE: u32 = 0x6000_0000;
const QUEUE: u32 = 0x6100_0000;
const TERRAIN: u32 = 0x6200_0000;
const LIST: u32 = 0x7000_0000;
const OWNER_START: usize = 3;
const RECORD_START: usize = OWNER_START + 0x5c4 / 4;
const SPARE_START: usize = RECORD_START + 8 * 18;
const ROW_START: usize = SPARE_START + 8 * 18;
const KIND_START: usize = ROW_START + 8 * 11;
const LIST_START: usize = KIND_START + 8;
const OBJECT_START: usize = LIST_START + 8;
const STACK_START: usize = OBJECT_START + 8 * 2;
const EVENT_COUNT: usize = STACK_START + 22;
const EVENTS: usize = EVENT_COUNT + 1;
const WORDS: usize = EVENTS + 128 * 10;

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
            (RECORD, RECORD_START, 8 * 18),
            (SPARE, SPARE_START, 8 * 18),
            (ROW, ROW_START, 8 * 11),
            (KIND, KIND_START, 8),
        ] {
            let index = address.wrapping_sub(base) as usize / 4;
            if index < length {
                return Some(start + index);
            }
        }
        None
    }

    fn event(&mut self, owner: &ControlInitImage, values: [u32; 8]) -> Result<(), u32> {
        let count = self.words[EVENT_COUNT] as usize;
        if count >= 128 || self.fail == Some(values[0]) {
            return Err(values[0]);
        }
        let event = &mut self.words[EVENTS + count * 10..EVENTS + (count + 1) * 10];
        event[..8].copy_from_slice(&values);
        event[8] = owner[0x580 / 4];
        event[9] = owner[0x560 / 4];
        self.words[EVENT_COUNT] += 1;
        Ok(())
    }

    fn object_index(object: u32) -> Option<usize> {
        let offset = object.wrapping_sub(OBJECT);
        (offset < 8 * 0x100 && offset & 0xff == 0).then_some((offset / 0x100) as usize)
    }
}

impl PhysicalRefreshHost for Host<'_> {
    type Error = u32;

    fn read_word(&mut self, _: &ControlInitImage, address: u32) -> Result<u32, u32> {
        if address & 3 == 0 && (LIST..LIST + 32).contains(&address) {
            return Ok(OBJECT + self.words[LIST_START + ((address - LIST) / 4) as usize] * 0x100);
        }
        Self::index(address)
            .map(|index| self.words[index])
            .ok_or(address)
    }

    fn write_word(
        &mut self,
        _: &mut ControlInitImage,
        address: u32,
        value: u32,
    ) -> Result<(), u32> {
        let index = Self::index(address).ok_or(address)?;
        if !(RECORD_START..KIND_START).contains(&index) {
            return Err(address);
        }
        self.words[index] = value;
        Ok(())
    }

    fn collect(
        &mut self,
        owner: &mut ControlInitImage,
        terrain: u32,
        sphere: &mut [u32; 4],
        mask: &mut u32,
        _: &mut X87Stack,
    ) -> Result<(u32, u32), u32> {
        if terrain != TERRAIN {
            return Err(terrain);
        }
        self.event(
            owner,
            [
                0x0c, sphere[0], sphere[1], sphere[2], sphere[3], *mask, 0, 0,
            ],
        )?;
        Ok((self.words[2], LIST))
    }

    fn find(
        &mut self,
        owner: &mut ControlInitImage,
        queue: u32,
        key: u32,
        _: &mut X87Stack,
    ) -> Result<u32, u32> {
        if queue != QUEUE {
            return Err(queue);
        }
        self.event(owner, [0x2c, key, 0, 0, 0, 0, 0, 0])?;
        Ok(if key < 8 { OBJECT + key * 0x100 } else { 0 })
    }

    fn identity(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        _: &mut X87Stack,
    ) -> Result<u32, u32> {
        let id = if receiver == SCENE {
            self.words[1]
        } else {
            let index = Self::object_index(receiver).ok_or(receiver)?;
            self.words[OBJECT_START + index * 2]
        };
        self.event(owner, [0x24, receiver, id, 0, 0, 0, 0, 0])?;
        Ok(id)
    }

    fn query_action(
        &mut self,
        owner: &mut ControlInitImage,
        object: u32,
        _: &mut X87Stack,
    ) -> Result<Option<u32>, u32> {
        let index = Self::object_index(object).ok_or(object)?;
        let success = u32::from(self.words[OBJECT_START + index * 2 + 1] != 0);
        self.event(owner, [0, object, 0x16, success, 0, 0, 0, 0])?;
        Ok((success != 0).then_some(object))
    }

    fn apply_action(
        &mut self,
        owner: &mut ControlInitImage,
        object: u32,
        record: u32,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        self.event(owner, [0x20, object, record, 0, 0, 0, 0, 0])
    }

    fn owner_call(
        &mut self,
        owner: &mut ControlInitImage,
        call: PhysicalOwnerCall,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        match call {
            PhysicalOwnerCall::ApplyDelta { ordinal, delta } => {
                self.event(owner, [0x10f30, ordinal, delta, 0, 0, 0, 0, 0])
            }
            PhysicalOwnerCall::ApplyRecord { ordinal, record } => {
                self.event(owner, [0x10030, ordinal, record, 0, 0, 0, 0, 0])?;
                if self.words[0] & 0x100 != 0 && owner[0x560 / 4] != 0 {
                    self.words[ROW_START + 10] ^= 0x10;
                }
                Ok(())
            }
            PhysicalOwnerCall::Cascade { ordinal } => {
                self.event(owner, [0x11130, ordinal, 1, 0, 0, 0, 0, 0])
            }
        }
    }

    fn update_provider(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        record: u32,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        self.event(owner, [0x64, ordinal, record, 0, 0, 0, 0, 0])
    }

    fn allocate(
        &mut self,
        owner: &ControlInitImage,
        bytes: u32,
        _: &mut X87Stack,
    ) -> Result<u32, u32> {
        self.event(owner, [0x32ded, bytes, 0, 0, 0, 0, 0, 0])?;
        if bytes > 8 * RECORD_BYTES {
            return Err(bytes);
        }
        Ok(if self.words[0] & 0x200 != 0 { 0 } else { SPARE })
    }

    fn release(
        &mut self,
        owner: &ControlInitImage,
        address: u32,
        _: &mut X87Stack,
    ) -> Result<(), u32> {
        self.event(owner, [0x32de2, address, 0, 0, 0, 0, 0, 0])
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
    let mut owner: ControlInitImage = words[OWNER_START..RECORD_START].try_into().unwrap();
    let mut stack = unpack_stack(&words);
    words[EVENT_COUNT..].fill(0);
    let mut host = Host {
        words: &mut words,
        fail: None,
    };
    update_physical_12ce0(
        &mut owner,
        NonZeroU32::new(OWNER).unwrap(),
        &mut host,
        &mut stack,
    )
    .unwrap();
    words[OWNER_START..RECORD_START].copy_from_slice(&owner);
    pack_stack(&mut words, stack);
    for (slot, value) in packet.chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn encode(
    mode: u32,
    count: u32,
    capacity: u32,
    providers: u32,
    list_count: u32,
    seed: u32,
) -> Vec<u8> {
    let mut random = seed;
    let mut words: [u32; WORDS] = std::array::from_fn(|_| {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random
    });
    words[0] = mode;
    words[1] = seed % 5;
    words[2] = list_count;
    let owner = OWNER_START;
    words[owner + 0x1c / 4] = SCENE;
    words[owner + 0x40 / 4] = QUEUE;
    words[owner + 0x44 / 4] = TERRAIN;
    words[owner + 0x55c / 4] = ROW;
    words[owner + 0x560 / 4] = providers;
    words[owner + 0x57c / 4] = RECORD;
    words[owner + 0x580 / 4] = count;
    words[owner + 0x584 / 4] = capacity;
    words[owner + 0x598 / 4] = (words[owner + 0x598 / 4] & !0xff) | (mode & 1);
    let floats = [
        0,
        0x8000_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x4120_0000,
        0x7fc1_2345,
        0x7f80_0000,
    ];
    for i in 0..8 {
        let r = RECORD_START + i * 18;
        words[r] = KIND + i as u32 * 4;
        words[r + 2] = (seed.wrapping_add(i as u32 * 3)) % 6;
        words[r + 3] = (seed.wrapping_add(i as u32)) % 10;
        for offset in [7, 8, 9, 13] {
            words[r + offset] = floats[(random as usize + i + offset) % floats.len()];
        }
        words[SPARE_START + i * 18] = 0;
        words[KIND_START + i] = (seed.wrapping_add(i as u32)) % 7;
        words[LIST_START + i] = (seed.wrapping_add(i as u32 * 3)) % 8;
        words[OBJECT_START + i * 2] = i as u32;
        words[OBJECT_START + i * 2 + 1] = (seed >> i) & 1;
        let row = ROW_START + i * 11;
        words[row + 1] = (seed.wrapping_add(i as u32 * 2)) % 6;
        words[row + 2] = floats[(seed as usize + i) % floats.len()];
        words[row + 10] = if (seed >> i) & 1 != 0 { 0x10 } else { 0 };
    }
    words[STACK_START..].fill(0);
    words[STACK_START + 1] = 0xffff;
    if mode & 0x400 != 0 {
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0xbfa0_0000);
        stack.fld_m32(0x3f40_0000);
        pack_stack(&mut words, stack);
    }
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/control-physical-refresh.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, WORDS * 4, WORDS * 4, inputs)
}

fn set_word(packet: &mut [u8], index: usize, value: u32) {
    packet[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn get_word(packet: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(packet[index * 4..index * 4 + 4].try_into().unwrap())
}

fn sphere_packet(mode: u32) -> Vec<u8> {
    let mut packet = encode(mode, 2, 2, 0, 0, 1);
    for index in 0..2 {
        let record = RECORD_START + index * 18;
        set_word(&mut packet, KIND_START + index, 3 + index as u32);
        set_word(
            &mut packet,
            record + 7,
            if index == 0 { 0 } else { 0x4000_0000 },
        );
        set_word(&mut packet, record + 8, 0);
        set_word(&mut packet, record + 9, 0);
        set_word(&mut packet, record + 13, 0);
        set_word(&mut packet, record + 14, 0x3f80_0000);
    }
    packet
}

#[test]
fn sphere_uses_record_weight_at_38_and_activity_at_34() {
    let mut packet = sphere_packet(0);
    run(&mut packet);
    assert_eq!(get_word(&packet, OWNER_START + 0x580 / 4), 0);
    assert_eq!(get_word(&packet, EVENT_COUNT), 1);
    assert_eq!(
        (0..8)
            .map(|i| get_word(&packet, EVENTS + i))
            .collect::<Vec<_>>(),
        [0x0c, 0x3f80_0000, 0, 0, 0x4000_0000, 0x61c, 0, 0],
    );
}

#[test]
fn callback_errors_preserve_earlier_writes() {
    let input = encode(1, 2, 2, 2, 0, 3);
    let mut words =
        std::array::from_fn(|i| u32::from_le_bytes(input[4 * i..4 * i + 4].try_into().unwrap()));
    let mut owner: ControlInitImage = words[OWNER_START..RECORD_START].try_into().unwrap();
    let mut host = Host {
        words: &mut words,
        fail: Some(0x11130),
    };
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        update_physical_12ce0(
            &mut owner,
            NonZeroU32::new(OWNER).unwrap(),
            &mut host,
            &mut stack
        ),
        Err(0x11130)
    );
    assert_eq!(owner[0x580 / 4], 0);
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 control-physical-refresh.exe fixture"]
fn physical_refresh_boundaries_match_original() {
    let mut inputs = vec![sphere_packet(0), sphere_packet(0x400)];
    for seed in 0..14 {
        for (count, capacity, providers, list_count) in [
            (0, 0, 0, 0),
            (1, 1, 0, 0),
            (2, 0, 2, 2),
            (3, 3, 3, 4),
            (4, 0, 4, 4),
        ] {
            for mode in [0, 1, 0x100, 0x101, 0x200, 0x201, 0x400, 0x401] {
                inputs.push(encode(
                    mode,
                    count,
                    capacity,
                    providers,
                    list_count,
                    seed + 1,
                ));
            }
        }
    }
    for (case, (input, (code, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        assert_eq!(code, 0);
        let mut actual = input.clone();
        run(&mut actual);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "case {case} byte {offset:#x}: original {:02x}, Rust {:02x}",
                expected[offset], actual[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 control-physical-refresh.exe fixture"]
fn physical_refresh_properties_match_original() {
    for seed in [property::seed(0x12ce0), 1, u64::MAX] {
        property::compare(
            "Control.dll RVA 0x12ce0",
            seed,
            1024,
            (
                prop_oneof![
                    Just(0),
                    Just(1),
                    Just(0x100),
                    Just(0x101),
                    Just(0x200),
                    Just(0x201),
                    Just(0x400),
                    Just(0x401)
                ],
                0u32..5,
                0u32..5,
                0u32..5,
                0u32..5,
                any::<u32>(),
            ),
            |(mode, count, capacity, providers, list_count, bits)| {
                encode(mode, count, capacity, providers, list_count, bits)
            },
            original,
            run,
        );
    }
}
