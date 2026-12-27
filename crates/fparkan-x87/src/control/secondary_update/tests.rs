use super::*;
use crate::control::timeline::{TimelineBinding, TimelineClock, TimelineTrack};
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const MEM: usize = 0x2800;
const DEVICE: u32 = 0x100;
const DESC0: u32 = 0x300;
const DESC1: u32 = 0x380;
const OWNER: u32 = 0x500;
const BINDINGS: u32 = 0x1000;
const HEADER: u32 = 0x1800;
const ROW_TABLE: u32 = 0x1900;
const PROFILE: u32 = 0x1c00;
const KEYS: u32 = 0x2000;
const ROWS: u32 = 0x2400;
const MAX_EVENTS: usize = 8;
const REQUEST: usize = 100 + MEM;
const RESPONSE: usize = 892 + MEM;

fn get(memory: &[u8], address: u32) -> u32 {
    let start = address as usize;
    u32::from_le_bytes(memory[start..start + 4].try_into().unwrap())
}

fn put(memory: &mut [u8], address: u32, value: u32) {
    let start = address as usize;
    memory[start..start + 4].copy_from_slice(&value.to_le_bytes());
}

#[derive(Clone, Debug)]
struct Scenario {
    gate: u32,
    mutation: u32,
    argument: u32,
    active: u8,
    flags: u32,
    count: u32,
    key_count: u32,
    key_shift: u32,
    wrap: u8,
    binding_flags: u8,
    clock_alias: bool,
    occupied: u8,
    descriptors: [u32; 2],
    position: u32,
    values: [u32; 32],
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            gate: 0,
            mutation: 0,
            argument: 0,
            active: 1,
            flags: 1,
            count: 3,
            key_count: 3,
            key_shift: 0,
            wrap: 5,
            binding_flags: 0xa,
            clock_alias: false,
            occupied: 0,
            descriptors: [0x0000_0000, 0x000e_0d01],
            position: 0x3f00_0000,
            values: std::array::from_fn(|i| (i as f32 * 0.125 + 0.25).to_bits()),
        }
    }
}

impl Scenario {
    fn packet(&self) -> Vec<u8> {
        let mut memory = vec![0; MEM];
        for (offset, value) in [
            (0x1c, BINDINGS),
            (0x20, self.count),
            (0x28, HEADER),
            (0x3c, OWNER),
            (0x48, DESC0),
            (0x50, self.flags),
            (0x0c, self.values[30]),
            (0x10, self.values[31]),
            (0x94, self.position),
            (0x9c, 0x1234_5678),
            (0xa0, 0x8765_4321),
        ] {
            put(&mut memory, DEVICE + offset, value);
        }
        memory[(DEVICE + 0x98) as usize] = 0x7e;
        memory[(DEVICE + 0x99) as usize] = self.active;
        for (i, descriptor) in [DESC0, DESC1].into_iter().enumerate() {
            put(&mut memory, descriptor + 8, self.descriptors[i]);
            put(&mut memory, descriptor + 0x10, 0x20 + i as u32);
            put(&mut memory, descriptor + 0x14, 0x30 + i as u32);
            put(&mut memory, descriptor + 0x24, self.values[2 * i]);
            put(&mut memory, descriptor + 0x28, self.values[2 * i + 1]);
        }
        put(&mut memory, OWNER + 0x38c, self.key_count);
        put(&mut memory, OWNER + 0x46c, PROFILE);
        put(&mut memory, OWNER + 0xc4, KEYS);
        for (i, base) in [0x1d4, 0x1c8, 0x254].into_iter().enumerate() {
            for axis in 0..3 {
                put(
                    &mut memory,
                    OWNER + base + axis as u32 * 4,
                    self.values[4 + 3 * i + axis],
                );
            }
        }
        for (i, base) in [0x18, 0x3c].into_iter().enumerate() {
            for axis in 0..3 {
                put(
                    &mut memory,
                    PROFILE + base + axis as u32 * 4,
                    self.values[13 + 3 * i + axis],
                );
            }
        }
        put(&mut memory, HEADER + 4, ROW_TABLE);
        for i in 0..4u32 {
            let binding = BINDINGS + 20 * i;
            put(&mut memory, binding, (i + self.key_shift) % 4);
            put(&mut memory, binding + 4, self.values[19 + i as usize]);
            put(&mut memory, binding + 8, self.values[20 + i as usize]);
            put(&mut memory, binding + 0x0c, self.values[21 + i as usize]);
            memory[(binding + 0x10) as usize] = (self.wrap >> i) & 1;
            let row = ROWS + 0x40 * i;
            put(&mut memory, ROW_TABLE + 20 * i, row);
            put(&mut memory, ROW_TABLE + 20 * i + 8, 0x100 + i);
            memory[(ROW_TABLE + 20 * i + 0x10) as usize] = (self.binding_flags >> i) & 1;
            put(&mut memory, row + 0x0c, self.values[23 + i as usize]);
            put(&mut memory, row + 0x18, self.values[24 + i as usize]);
            put(&mut memory, row + 0x1c, self.values[25 + i as usize]);
            let key = KEYS + 0x5c * i;
            put(&mut memory, key + 0x24, 0x100 + ((i + self.key_shift) % 5));
            put(&mut memory, key + 0x54, self.values[27 + i as usize]);
        }
        if self.clock_alias {
            assert!(self.count <= 1 && self.mutation == 0);
            put(&mut memory, DEVICE + 0x1c, DEVICE + 4);
            put(&mut memory, DEVICE + 4, 0);
            put(&mut memory, DEVICE + 8, 0x447a_0000);
            put(&mut memory, DEVICE + 0x0c, 0x3f80_0000);
            put(&mut memory, DEVICE + 0x10, 0x4000_0000);
            put(&mut memory, DEVICE + 0x14, 0);
        }
        let mut stack = X87Stack::EMPTY;
        for i in 0..self.occupied {
            stack.fld_m32(0x3f80_0000 + (u32::from(i) << 20));
        }
        let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
        for word in [
            self.gate,
            self.mutation,
            self.argument,
            u32::from(stack.status),
            u32::from(stack.tags),
        ] {
            packet.extend(word.to_le_bytes());
        }
        for register in stack.st {
            packet.extend(register);
        }
        packet.extend(memory);
        assert_eq!(packet.len(), REQUEST);
        packet.resize(REQUEST + RESPONSE, 0);
        packet
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Event {
    kind: u32,
    arg0: u32,
    arg1: u32,
    stack: X87Stack,
}

struct Memory {
    bytes: Vec<u8>,
    gate: u32,
    mutation: u32,
    compose: bool,
    events: Vec<Event>,
    fail_event: Option<u32>,
}

impl Memory {
    fn event(&mut self, kind: u32, arg0: u32, arg1: u32, stack: &X87Stack) -> Result<(), u32> {
        if self.events.len() == MAX_EVENTS {
            return Err(0xffff_0000);
        }
        self.events.push(Event {
            kind,
            arg0,
            arg1,
            stack: *stack,
        });
        if self.fail_event == Some(kind) {
            return Err(0xffff_0000 | kind);
        }
        match (kind, self.mutation) {
            (1, 1) => {
                put(&mut self.bytes, DEVICE + 0x48, DESC1);
                put(&mut self.bytes, DEVICE + 0x50, 0);
                self.bytes[(DEVICE + 0x99) as usize] = 0x5a;
            }
            (2, 2 | 3) => {
                put(&mut self.bytes, DEVICE + 0x48, DESC1);
                put(
                    &mut self.bytes,
                    DEVICE + 0x20,
                    if self.mutation == 2 { 0 } else { 3 },
                );
                self.bytes[(DEVICE + 0x99) as usize] = 0xa5;
            }
            (3, 4 | 5) if arg0 == 0 => {
                put(
                    &mut self.bytes,
                    DEVICE + 0x20,
                    if self.mutation == 4 { 1 } else { 4 },
                );
                put(&mut self.bytes, DEVICE + 0x48, DESC1);
                put(
                    &mut self.bytes,
                    DEVICE + 0x94,
                    if self.mutation == 4 {
                        0xbf00_0000
                    } else {
                        0x3f40_0000
                    },
                );
            }
            (1, 6) => {
                put(&mut self.bytes, DEVICE + 0x48, DESC1);
                put(&mut self.bytes, DEVICE + 0x20, 3);
                put(&mut self.bytes, DEVICE + 0x50, 9);
                self.bytes[(DEVICE + 0x99) as usize] = 0;
            }
            _ => {}
        }
        Ok(())
    }
}

impl SecondaryUpdateHost for Memory {
    type Error = u32;

    fn read_u8(&mut self, address: u32) -> Result<u8, u32> {
        self.bytes.get(address as usize).copied().ok_or(address)
    }
    fn read_u32(&mut self, address: u32) -> Result<u32, u32> {
        let start = address as usize;
        let bytes = self
            .bytes
            .get(start..start.checked_add(4).ok_or(address)?)
            .ok_or(address)?;
        Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
    }
    fn write_u8(&mut self, address: u32, value: u8) -> Result<(), u32> {
        *self.bytes.get_mut(address as usize).ok_or(address)? = value;
        Ok(())
    }
    fn write_u32(&mut self, address: u32, value: u32) -> Result<(), u32> {
        let start = address as usize;
        self.bytes
            .get_mut(start..start.checked_add(4).ok_or(address)?)
            .ok_or(address)?
            .copy_from_slice(&value.to_le_bytes());
        Ok(())
    }
    fn virtual_8(&mut self, device: u32, stack: &mut X87Stack) -> Result<u32, u32> {
        assert_eq!(device, DEVICE);
        self.event(1, 0, 0, stack)?;
        Ok(self.gate)
    }
    fn effect_221e0(&mut self, device: u32, group: u32, stack: &mut X87Stack) -> Result<(), u32> {
        assert_eq!(device, DEVICE);
        self.event(2, group, 0, stack)
    }
    fn extend_22120(
        &mut self,
        device: u32,
        row: u32,
        multiplier: u32,
        stack: &mut X87Stack,
    ) -> Result<(), u32> {
        assert_eq!(device, DEVICE);
        self.event(3, row, multiplier, stack)?;
        if self.compose {
            let binding = self
                .read_u32(DEVICE + 0x1c)?
                .wrapping_add(row.wrapping_mul(20));
            let index = self.read_u32(binding)?;
            let header = self.read_u32(DEVICE + 0x28)?;
            let entries = self.read_u32(header + 4)?;
            let entry = entries.wrapping_add(index.wrapping_mul(20));
            let authored = self.read_u32(entry)?;
            let binding_flags = u32::from(self.read_u8(entry + 0x10)?);
            let rate = self.read_u32(authored + 0x18)?;
            let track = TimelineTrack {
                binding: 0,
                current: self.read_u32(binding + 4)?,
                previous: self.read_u32(binding + 8)?,
                target: self.read_u32(binding + 0x0c)?,
                wrap: self.read_u8(binding + 0x10)?,
            };
            let authored = TimelineBinding {
                node: 0,
                binding_flags,
                authored_flags: 0,
                initial: 0,
                rate,
            };
            let mut clock = TimelineClock {
                start_ms: self.read_u32(DEVICE + 0x0c)?,
                end_ms: self.read_u32(DEVICE + 0x10)?,
                inverse_ms: 0,
            };
            let previous = clock.end_ms;
            clock
                .extend_end_22120(&[authored], &[track], 0, multiplier, stack)
                .unwrap();
            if clock.end_ms != previous {
                self.write_u32(DEVICE + 0x10, clock.end_ms)?;
            }
        }
        Ok(())
    }
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn execute(bytes: &mut [u8]) -> u32 {
    let (input, output) = bytes.split_at_mut(REQUEST);
    let mut stack = X87Stack::EMPTY;
    stack.status = word(input, 12) as u16;
    stack.tags = word(input, 16) as u16;
    for (register, source) in stack.st.iter_mut().zip(input[20..100].chunks_exact(10)) {
        register.copy_from_slice(source);
    }
    let mut host = Memory {
        bytes: input[100..].to_vec(),
        gate: word(input, 0),
        mutation: word(input, 4),
        compose: word(input, 8) & 0x8000_0000 != 0,
        events: Vec::new(),
        fail_event: None,
    };
    secondary_update_20900(&mut host, DEVICE, word(input, 8), &mut stack).unwrap();
    output[..4].copy_from_slice(&u32::from(stack.status).to_le_bytes());
    output[4..8].copy_from_slice(&u32::from(stack.tags).to_le_bytes());
    output[8..12].copy_from_slice(&(host.events.len() as u32).to_le_bytes());
    for (target, register) in output[12..92].chunks_exact_mut(10).zip(stack.st) {
        target.copy_from_slice(&register);
    }
    for (slot, event) in output[92..92 + 100 * MAX_EVENTS]
        .chunks_exact_mut(100)
        .zip(host.events)
    {
        for (i, value) in [
            event.kind,
            event.arg0,
            event.arg1,
            u32::from(event.stack.status),
            u32::from(event.stack.tags),
        ]
        .into_iter()
        .enumerate()
        {
            slot[4 * i..4 * i + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (target, register) in slot[20..].chunks_exact_mut(10).zip(event.stack.st) {
            target.copy_from_slice(&register);
        }
    }
    output[892..].copy_from_slice(&host.bytes);
    0
}

fn real(bytes: &mut [u8], offset: usize, register: usize, value: [u8; 10]) {
    let start = offset + register * 10;
    bytes[start..start + 10].copy_from_slice(&value);
}

fn event_vector(
    output: &mut [u8],
    index: usize,
    kind: u32,
    arg0: u32,
    arg1: u32,
    status: u16,
    tags: u16,
    registers: &[(usize, [u8; 10])],
) {
    let start = 92 + index * 100;
    for (word, value) in [kind, arg0, arg1, u32::from(status), u32::from(tags)]
        .into_iter()
        .enumerate()
    {
        put(output, (start + word * 4) as u32, value);
    }
    for (index, value) in registers {
        real(output, start + 20, *index, *value);
    }
}

#[test]
fn secondary_update_preserves_native_clamp_and_row_stride_vectors() {
    let cases = [
        (
            Scenario {
                flags: 0x10,
                position: 0xc000_0000,
                ..Scenario::default()
            },
            0x0100u16,
            vec![
                (DEVICE + 0x10, 0x42d0_0000),
                (DEVICE + 0x50, 0),
                (DEVICE + 0x94, 0),
                (DEVICE + 0x98, 0x100),
                (DEVICE + 0x9c, 0),
                (DEVICE + 0xa0, 0),
                (BINDINGS + 8, 0x4028_0000),
                (BINDINGS + 0x0c, 0),
                (BINDINGS + 0x1c, 0x4030_0000),
                (BINDINGS + 0x20, 0),
                (BINDINGS + 0x30, 0x4038_0000),
                (BINDINGS + 0x34, 0),
            ],
        ),
        (
            Scenario {
                flags: 1,
                key_count: 4,
                descriptors: [0x000f_0001, 0x000f_0000],
                ..Scenario::default()
            },
            0x0120,
            vec![
                (DEVICE + 0x10, 0x42d0_0000),
                (DEVICE + 0x9c, 1),
                (BINDINGS + 8, 0x4028_0000),
                (BINDINGS + 0x0c, 0x404c_bda0),
                (BINDINGS + 0x1c, 0x4030_0000),
                (BINDINGS + 0x20, 0x3f80_0000),
                (BINDINGS + 0x30, 0x4038_0000),
                (BINDINGS + 0x34, 0x405c_69ee),
            ],
        ),
    ];
    for (index, (case, status, writes)) in cases.into_iter().enumerate() {
        let mut expected = case.packet();
        let initial_memory = expected[100..REQUEST].to_vec();
        expected.truncate(REQUEST);
        expected.resize(REQUEST + RESPONSE, 0);
        let output = &mut expected[REQUEST..];
        output[892..].copy_from_slice(&initial_memory);
        put(output, 0, u32::from(status));
        put(output, 4, 0xffff);
        put(output, 8, 4);
        let result_regs = if index == 0 {
            &[(7, [0, 0, 0, 0, 0, 0, 0, 0xd0, 5, 0x40])][..]
        } else {
            &[
                (6, [0, 0, 0, 0, 0, 0xdd, 0xd3, 0x88, 0xff, 0x3f]),
                (7, [0, 0, 0, 0, 0, 0, 0, 0xd0, 5, 0x40]),
            ][..]
        };
        for (register, value) in result_regs {
            real(output, 12, *register, *value);
        }
        let empty = &[][..];
        event_vector(output, 0, 1, 0, 0, 0, 0xffff, empty);
        for row in 0..3 {
            let top = (7, [0, 0, 0, 0, 0, 0, 0, 0x80, 0xfd, 0x3f]);
            if index == 0 {
                event_vector(
                    output,
                    row + 1,
                    3,
                    row as u32,
                    0x3e80_0000,
                    0,
                    0xffff,
                    &[top],
                );
            } else {
                let lower = [
                    [0, 0, 0, 0, 0, 0x42, 0x7b, 0x89, 0xff, 0x3f],
                    [0, 0, 0, 0, 0, 0x92, 0x24, 0x89, 0xff, 0x3f],
                    [0, 0, 0, 0, 0, 0xdd, 0xd3, 0x88, 0xff, 0x3f],
                ];
                event_vector(
                    output,
                    row + 1,
                    3,
                    row as u32,
                    0x3e80_0000,
                    0x20,
                    0xffff,
                    &[(6, lower[row]), top],
                );
            }
        }
        for (address, value) in writes {
            put(&mut output[892..], address, value);
        }
        let mut actual = expected.clone();
        assert_eq!(execute(&mut actual), 0);
        if actual != expected {
            let offset = actual
                .iter()
                .zip(&expected)
                .position(|(a, b)| a != b)
                .unwrap();
            panic!("ordinary native vector {index}, first difference at {offset:#x}");
        }
    }
}

fn oracle_command() -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_SECONDARY_UPDATE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_secondary_tick.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll);
    command
}

#[test]
#[ignore = "requires target/oracle/control_secondary_tick.exe and GOG Control.dll"]
fn secondary_update_native_branches() {
    let mut cases = Vec::new();
    let push = |cases: &mut Vec<Vec<u8>>, mut case: Scenario| {
        cases.push(case.packet());
        case.argument |= 0x8000_0000;
        cases.push(case.packet());
    };
    let positions = [
        0xc000_0000,
        0xbf80_0000,
        0x8000_0000,
        0,
        0x3e80_0000,
        0x3f80_0000,
        0x3fc0_0000,
        0x4000_0000,
        0x7fc0_1234,
    ];
    for flags in 0..16 {
        for position in positions {
            let case = Scenario {
                flags: 0x10 | flags,
                position,
                ..Scenario::default()
            };
            push(&mut cases, case);
        }
    }
    for mode in [0, 1, 2, 14, 15, 255] {
        for selector in 0..=15 {
            for sign in [0, 0x8000_0000] {
                let descriptor = sign | mode | (selector << 8) | ((15 - selector) << 16);
                let case = Scenario {
                    descriptors: [descriptor, descriptor ^ 0x8000_0001],
                    key_count: 4,
                    key_shift: selector % 5,
                    occupied: (selector % 3) as u8,
                    ..Scenario::default()
                };
                push(&mut cases, case);
            }
        }
    }
    for gate in [0, 1, 2, u32::MAX] {
        for mutation in 0..=6 {
            for active in [0, 1, 0xa5] {
                for count in [0, 1, 4] {
                    let case = Scenario {
                        gate,
                        mutation,
                        active,
                        count,
                        flags: 9,
                        descriptors: [0x0002_0300, 0x8005_0801],
                        ..Scenario::default()
                    };
                    push(&mut cases, case);
                }
            }
        }
    }
    for mode in [0, 1, 2, 255] {
        for binding_flags in [0, 1, 15] {
            for position in [0x3e80_0000, 0x3fc0_0000, 0xbf00_0000] {
                let case = Scenario {
                    count: 1,
                    clock_alias: true,
                    binding_flags,
                    position,
                    descriptors: [mode, 0],
                    ..Scenario::default()
                };
                push(&mut cases, case);
            }
        }
    }
    let expected = oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, &cases);
    for (index, (mut input, (status, expected))) in cases.into_iter().zip(expected).enumerate() {
        assert_eq!(execute(&mut input), status, "case {index}");
        if input != expected {
            let offset = input
                .iter()
                .zip(&expected)
                .position(|(a, b)| a != b)
                .unwrap();
            panic!(
                "case {index}, offset {offset:#x}: original {:#04x}, Rust {:#04x}, header {:?}",
                expected[offset],
                input[offset],
                &input[..20]
            );
        }
    }
}

fn float_bits() -> impl Strategy<Value = u32> {
    prop_oneof![
        5 => (-64i16..=64).prop_map(|n| (f32::from(n) * 0.125).to_bits()),
        2 => proptest::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001, 0x3f80_0000,
            0xbf80_0000, 0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_1234]),
        1 => any::<u32>(),
    ]
}

fn descriptor() -> impl Strategy<Value = u32> {
    let mode = proptest::sample::select(vec![0u32, 1, 2, 3, 8, 14, 15, 255]);
    let selector = || prop_oneof![0u32..=15, Just(255u32)];
    (mode, selector(), selector(), any::<bool>())
        .prop_map(|(mode, a, b, sign)| mode | (a << 8) | (b << 16) | (u32::from(sign) << 31))
}

fn scenario() -> impl Strategy<Value = Scenario> {
    let control = (
        proptest::sample::select(vec![0u32, 1, 2, u32::MAX]),
        0u32..=6,
        any::<u32>(),
        proptest::sample::select(vec![0u8, 1, 0xa5]),
        prop_oneof![Just(0u32), (0u32..16).prop_map(|n| n | 0x10), any::<u32>()],
        0u32..=4,
        0u32..=4,
        0u32..=4,
        0u8..16,
        0u8..=2,
    );
    (
        control,
        0u8..16,
        descriptor(),
        descriptor(),
        float_bits(),
        proptest::collection::vec(float_bits(), 32),
    )
        .prop_map(
            |(
                (
                    gate,
                    mutation,
                    argument,
                    active,
                    flags,
                    count,
                    key_count,
                    key_shift,
                    wrap,
                    occupied,
                ),
                binding_flags,
                a,
                b,
                position,
                values,
            )| Scenario {
                gate,
                mutation,
                argument,
                active,
                flags,
                count,
                key_count,
                key_shift,
                wrap,
                occupied,
                binding_flags,
                clock_alias: false,
                descriptors: [a, b],
                position,
                values: values.try_into().unwrap(),
            },
        )
}

#[test]
#[ignore = "requires target/oracle/control_secondary_tick.exe and GOG Control.dll"]
fn secondary_update_native_property() {
    property::compare(
        "Control.dll RVA 0x20900",
        property::seed(0x20900),
        1024,
        scenario(),
        |case| case.packet(),
        |inputs| oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs),
        execute,
    );
}

fn host_for(case: &Scenario) -> Memory {
    let packet = case.packet();
    Memory {
        bytes: packet[100..REQUEST].to_vec(),
        gate: case.gate,
        mutation: case.mutation,
        compose: case.argument & 0x8000_0000 != 0,
        events: Vec::new(),
        fail_event: None,
    }
}

#[test]
fn secondary_update_callback_failures_keep_prior_effects() {
    let mut host = host_for(&Scenario {
        active: 1,
        gate: 1,
        ..Scenario::default()
    });
    host.fail_event = Some(2);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        secondary_update_20900(&mut host, DEVICE, 0, &mut stack),
        Err(0xffff_0002)
    );
    assert_eq!(host.bytes[(DEVICE + 0x99) as usize], 1);
    assert_eq!(
        host.events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [1, 2]
    );

    let mut host = host_for(&Scenario {
        active: 0,
        ..Scenario::default()
    });
    host.fail_event = Some(2);
    assert_eq!(
        secondary_update_20900(&mut host, DEVICE, 0, &mut stack),
        Err(0xffff_0002)
    );
    assert_eq!(host.bytes[(DEVICE + 0x99) as usize], 0);
    assert_eq!(get(&host.bytes, DEVICE + 0x9c), 0x1234_5678);

    let mut host = host_for(&Scenario::default());
    host.fail_event = Some(3);
    let prior = get(&host.bytes, BINDINGS + 0x0c);
    assert_eq!(
        secondary_update_20900(&mut host, DEVICE, 0, &mut stack),
        Err(0xffff_0003)
    );
    assert_ne!(get(&host.bytes, BINDINGS + 0x0c), prior);
    assert_eq!(host.events.last().unwrap().kind, 3);
}
