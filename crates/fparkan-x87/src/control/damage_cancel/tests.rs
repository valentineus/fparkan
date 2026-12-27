use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER_WORDS: usize = 0x5b4 / 4;
const INPUT: usize = 0x5b4 + 7 * 4 + 108;
const OUTPUT: usize = 0x5b4 + 4 + 2 * 32 + 4 + 108;
const ONE: u32 = 0x3f80_0000;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn put_stack(bytes: &mut [u8], stack: &X87Stack) {
    bytes.fill(0);
    bytes[..2].copy_from_slice(&0x007f_u16.to_le_bytes());
    bytes[4..6].copy_from_slice(&stack.status.to_le_bytes());
    bytes[8..10].copy_from_slice(&stack.tags.to_le_bytes());
    bytes[28..].copy_from_slice(stack.st.as_flattened());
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

#[derive(Clone, Debug)]
struct Scenario {
    owner: [u32; OWNER_WORDS],
    config: [u32; 7],
}
impl Scenario {
    fn new(amount: u32, blocked: u8, dirty: u8, flags: u32) -> Self {
        let mut owner = std::array::from_fn(|i| 0xa5a5_0000 ^ i as u32);
        owner[0x590 / 4] = amount;
        set_byte(&mut owner, 0x598, dirty);
        set_byte(&mut owner, 0x5b0, blocked);
        Self {
            owner,
            config: [flags, 1, 0x4000_0000, 0, 0x1234_5678, ONE, 0x8765_4321],
        }
    }
    fn packet(&self, stack: X87Stack) -> Vec<u8> {
        let mut bytes = vec![0; INPUT + OUTPUT];
        for (i, value) in self.owner.iter().chain(&self.config).enumerate() {
            put(&mut bytes, i * 4, *value);
        }
        put_stack(&mut bytes[INPUT - 108..INPUT], &stack);
        bytes
    }
}
fn byte(owner: &[u32; OWNER_WORDS], offset: usize) -> u8 {
    (owner[offset / 4] >> ((offset & 3) * 8)) as u8
}
fn set_byte(owner: &mut [u32; OWNER_WORDS], offset: usize, value: u8) {
    let shift = (offset & 3) * 8;
    owner[offset / 4] = (owner[offset / 4] & !(0xff << shift)) | (u32::from(value) << shift);
}
struct Host {
    owner: [u32; OWNER_WORDS],
    config: [u32; 7],
    events: Vec<[u32; 8]>,
}
impl Host {
    fn event(&mut self, kind: u32, ordinal: u32, value: u32, flag: u32, errno: u32) {
        assert!(self.events.len() < 2);
        self.events.push([
            kind,
            ordinal,
            value,
            flag,
            self.owner[0x590 / 4],
            u32::from(byte(&self.owner, 0x598)),
            u32::from(byte(&self.owner, 0x5b0)),
            errno,
        ]);
    }
    fn touch_stack(&self, stack: &mut X87Stack) {
        if self.config[0] & 16 != 0 {
            stack.fld_m32(self.config[5]);
            stack.fchs();
            stack.fstp_m32();
        }
    }
}
impl DamageCancelHost for Host {
    type Error = ();
    fn damage_blocked(&mut self) -> Result<u8, ()> {
        Ok(byte(&self.owner, 0x5b0))
    }
    fn node_amount(&mut self) -> Result<u32, ()> {
        Ok(self.owner[0x590 / 4])
    }
    fn apply_node_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), ()> {
        self.event(1, ordinal, delta, accumulate, *errno);
        let flags = self.config[0];
        if flags & 1 != 0 {
            set_byte(&mut self.owner, 0x598, self.config[1] as u8);
        }
        if flags & 2 != 0 {
            self.owner[0x590 / 4] = self.config[2];
        }
        if flags & 4 != 0 {
            set_byte(&mut self.owner, 0x5b0, self.config[3] as u8);
        }
        if flags & 8 != 0 {
            *errno = self.config[4];
        }
        self.touch_stack(stack);
        Ok(())
    }
    fn stage_requested(&mut self) -> Result<u8, ()> {
        Ok(byte(&self.owner, 0x598))
    }
    fn update_node_stage(
        &mut self,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), ()> {
        self.event(2, ordinal, 0, effects, *errno);
        if self.config[0] & 32 != 0 {
            *errno = !self.config[4];
        }
        self.touch_stack(stack);
        Ok(())
    }
}
fn run(packet: &mut [u8]) -> u32 {
    let mut host = Host {
        owner: std::array::from_fn(|i| word(packet, i * 4)),
        config: std::array::from_fn(|i| word(packet, 0x5b4 + i * 4)),
        events: Vec::new(),
    };
    let mut errno = host.config[6];
    let mut stack = get_stack(&packet[INPUT - 108..INPUT]);
    cancel_damage_eb70(&mut host, &mut stack, &mut errno).unwrap();
    let out = &mut packet[INPUT..];
    out.fill(0);
    for (i, value) in host.owner.into_iter().enumerate() {
        put(out, i * 4, value);
    }
    put(out, 0x5b4, host.events.len() as u32);
    for (i, event) in host.events.into_iter().enumerate() {
        for (j, value) in event.into_iter().enumerate() {
            put(out, 0x5b8 + i * 32 + j * 4, value);
        }
    }
    put(out, 0x5b4 + 4 + 64, errno);
    put_stack(&mut out[OUTPUT - 108..], &stack);
    0
}
fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DAMAGE_CANCEL_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-damage-cancel.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll")).arg("--stdio");
    oracle::standalone_results(command, INPUT, OUTPUT, inputs)
}
fn check_cases(inputs: Vec<Vec<u8>>) {
    let expected = original(&inputs);
    for (i, (mut input, (status, native))) in inputs.into_iter().zip(expected).enumerate() {
        assert_eq!(status, run(&mut input), "case {i}");
        if let Some(offset) = input.iter().zip(&native).position(|(a, b)| a != b) {
            panic!(
                "case {i}, byte {offset:#x}: Rust {:#04x}, native {:#04x}",
                input[offset], native[offset]
            );
        }
    }
}

#[test]
fn blocked_and_stage_flag_are_read_at_their_boundaries() {
    for (blocked, dirty, flags, count) in [(1, 1, 0, 0), (0, 0, 0, 1), (0, 0, 1, 2), (0, 1, 1, 1)] {
        let mut scenario = Scenario::new(ONE, blocked, dirty, flags);
        if dirty != 0 {
            scenario.config[1] = 0;
        }
        let mut packet = scenario.packet(X87Stack::EMPTY);
        run(&mut packet);
        assert_eq!(word(&packet, INPUT + 0x5b4), count);
        if count != 0 {
            assert_eq!(word(&packet, INPUT + 0x5b8 + 8), 0xbf80_0000);
        }
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_branches() {
    let mut cases = Vec::new();
    for amount in [
        0,
        0x8000_0000,
        1,
        0x807f_ffff,
        ONE,
        0xbf80_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f80_0001,
    ] {
        for blocked in [0, 1, 0xff] {
            for dirty in [0, 1] {
                cases.push(Scenario::new(amount, blocked, dirty, 0).packet(X87Stack::EMPTY));
            }
        }
    }
    for flags in 0..64 {
        for next_dirty in [0, 1] {
            let mut scenario = Scenario::new(0x4040_0000, 0, 1 - next_dirty, flags);
            scenario.config[1] = next_dirty as u32;
            scenario.config[5] = 0x7f80_0001;
            let mut stack = X87Stack::EMPTY;
            let mut value = [0; 10];
            value[..8].copy_from_slice(&0x8123_4567_89ab_cdef_u64.to_le_bytes());
            value[8..].copy_from_slice(&0x3fff_u16.to_le_bytes());
            stack.fld_m80(value);
            cases.push(scenario.packet(stack));
        }
    }
    check_cases(cases);
}
#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_property() {
    let bits = prop_oneof![
        Just(0),
        Just(0x8000_0000),
        Just(ONE),
        Just(0x7fc1_2345),
        Just(0x7f80_0001),
        any::<u32>()
    ];
    property::compare(
        "Control.dll RVA 0xeb70",
        property::seed(0xeb70),
        1024,
        (
            bits.clone(),
            any::<u8>(),
            any::<u8>(),
            0u32..64,
            any::<u32>(),
            bits.clone(),
            bits,
        ),
        |(amount, blocked, dirty, flags, noise, next, operand)| {
            let mut scenario = Scenario::new(amount, blocked & 1, dirty & 1, flags);
            scenario.config[1] = noise & 1;
            scenario.config[2] = next;
            scenario.config[3] = noise & 255;
            scenario.config[4] = noise;
            scenario.config[5] = operand;
            scenario.config[6] = !noise;
            scenario.packet(X87Stack::EMPTY)
        },
        original,
        run,
    );
}
