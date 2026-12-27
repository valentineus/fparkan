use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

const OWNER: u32 = 0x10000;
const SOURCE: u32 = 0x20000;
const LOCAL: u32 = 0x30000;
const ROWS: u32 = 0x50000;
const SCENE: u32 = 1;
const SHIELD: u32 = 2;
const ROW: u32 = 3;
const TYPE: u32 = 4;
const TARGET: u32 = 7;
const OWNER_WORDS: usize = 0x5b4 / 4;
const ROW_WORDS: usize = 4 * 0x2c / 4;
const INPUT: usize = 0x5b4 + 0x48 + 4 * 0x2c + 32 * 4 + 108;
const OUTPUT: usize = 0x5b4 + 2 * 0x48 + 4 * 0x2c + 8 + 48 * 23 * 4 + 108;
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
    source: [u32; 18],
    rows: [u32; ROW_WORDS],
    config: [u32; 32],
}
impl Default for Scenario {
    fn default() -> Self {
        let mut s = Self {
            owner: [0; OWNER_WORDS],
            source: std::array::from_fn(|i| 0x1234_0000 + i as u32),
            rows: [0; ROW_WORDS],
            config: [0; 32],
        };
        s.owner[0x1c / 4] = SCENE;
        s.owner[0x38 / 4] = SHIELD;
        s.owner[0x50 / 4] = 3;
        s.owner[0x55c / 4] = ROW;
        s.owner[0x560 / 4] = 3;
        s.owner[0x598 / 4] = 1;
        s.source[0] = TYPE;
        s.source[3] = 9;
        s.source[4] = 2;
        s.source[5] = 0;
        s.source[6] = 8;
        s.source[7..10].fill(0);
        s.source[13] = 3.0_f32.to_bits();
        s.source[14] = ONE;
        for i in 0..4 {
            s.rows[(i * 0x2c + 0x28) / 4] = [0x10, 0x40, 0x50, 0][i];
        }
        s.config[0] = 3;
        s.config[1] = 9;
        s.config[2] = 3;
        s.config[3..7].copy_from_slice(&[12, 0, 12, 0]);
        s.config[7..11].fill(2);
        s.config[11] = 15;
        s.config[12] = 1;
        s.config[13] = ONE;
        s.config[14] = 0;
        s.config[18] = ONE;
        s.config[25] = 15;
        s
    }
}
impl Scenario {
    fn packet(&self, stack: X87Stack) -> Vec<u8> {
        let mut packet = vec![0; INPUT.max(INPUT + OUTPUT)];
        for (i, value) in self
            .owner
            .iter()
            .chain(&self.source)
            .chain(&self.rows)
            .chain(&self.config)
            .enumerate()
        {
            put(&mut packet, 4 * i, *value);
        }
        put_stack(&mut packet[INPUT - 108..INPUT], &stack);
        packet
    }
}

struct Host {
    owner: [u32; OWNER_WORDS],
    source: [u32; 18],
    rows: [u32; ROW_WORDS],
    config: [u32; 32],
    local: Option<[u32; 18]>,
    last_local: [u32; 18],
    copies: u32,
    events: Vec<[u32; 23]>,
    mutated: bool,
}
impl Host {
    fn mutate(&mut self, event: u32) {
        if self.mutated || self.config[20] != event {
            return;
        }
        self.mutated = true;
        let value = self.config[22];
        match self.config[21] {
            0 => {}
            1 => {
                assert!(value <= 4);
                self.owner[0x560 / 4] = value;
            }
            2 => {
                let index = self.config[23] as usize;
                assert!(index < 4);
                let word = &mut self.rows[(index * 0x2c + 0x28) / 4];
                *word = (*word & !255) | (value & 255);
            }
            3 => self.source[6] = value,
            4 => {
                if let Some(local) = &mut self.local {
                    local[13] = value;
                }
            }
            _ => panic!("invalid mutation"),
        }
    }
    fn event(&mut self, kind: u32, receiver: u32, arg: u32, extra: u32, record: u32) {
        assert!(self.events.len() < 48);
        let mut event = [0; 23];
        event[..4].copy_from_slice(&[kind, receiver, arg, extra]);
        match record {
            0 => {}
            SOURCE => {
                event[4] = 1;
                event[5..].copy_from_slice(&self.source);
            }
            LOCAL => {
                event[4] = 2;
                event[5..].copy_from_slice(self.local.as_ref().unwrap());
            }
            _ => panic!("invalid record"),
        }
        self.events.push(event);
        self.mutate(kind);
    }
}
impl ShieldAbsorbHost for Host {
    type Error = ();
    fn read_word(&mut self, address: u32) -> Result<u32, ()> {
        if address == TYPE {
            return Ok(self.config[0]);
        }
        let (base, words): (u32, &[u32]) = if (OWNER..OWNER + 0x5b4).contains(&address) {
            (OWNER, &self.owner)
        } else if (SOURCE..SOURCE + 0x48).contains(&address) {
            (SOURCE, &self.source)
        } else if (LOCAL..LOCAL + 0x48).contains(&address) {
            (LOCAL, self.local.as_ref().ok_or(())?)
        } else if (ROWS..ROWS + 4 * 0x2c).contains(&address) {
            (ROWS, &self.rows)
        } else {
            return Err(());
        };
        let offset = (address - base) as usize;
        if offset % 4 != 0 {
            return Err(());
        }
        words.get(offset / 4).copied().ok_or(())
    }
    fn write_word(&mut self, address: u32, value: u32) -> Result<(), ()> {
        let offset = address.checked_sub(LOCAL).ok_or(())? as usize;
        if offset % 4 != 0 {
            return Err(());
        }
        *self
            .local
            .as_mut()
            .ok_or(())?
            .get_mut(offset / 4)
            .ok_or(())? = value;
        Ok(())
    }
    fn scene_id(&mut self, receiver: u32, _: &mut X87Stack) -> Result<u32, ()> {
        assert_eq!(receiver, SCENE);
        self.event(7, SCENE, 0, 0, 0);
        Ok(self.config[1])
    }
    fn position(
        &mut self,
        receiver: u32,
        selector: u32,
        out: &mut [u32; 4],
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert_eq!((receiver, selector), (SHIELD, 2));
        self.event(8, SHIELD, selector, 0, 0);
        out.copy_from_slice(&self.config[15..19]);
        Ok(())
    }
    fn sector(&mut self, receiver: u32, selector: u32, _: &mut X87Stack) -> Result<u32, ()> {
        assert_eq!((receiver, selector), (SHIELD, 0));
        self.event(9, SHIELD, selector, 0, 0);
        Ok(self.config[14])
    }
    fn capacity(&mut self, receiver: u32, sector: u32, stack: &mut X87Stack) -> Result<(), ()> {
        assert_eq!(receiver, SHIELD);
        self.event(10, SHIELD, sector, 0, 0);
        stack.fld_m32(self.config[13]);
        Ok(())
    }
    fn adjust(
        &mut self,
        receiver: u32,
        sector: u32,
        unused: u32,
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert_eq!(receiver, SHIELD);
        self.event(11, SHIELD, sector, unused, 0);
        Ok(())
    }
}
impl DamageIngressHost for Host {
    fn read_byte(&mut self, address: u32) -> Result<u8, ()> {
        let shift = (address & 3) * 8;
        Ok((self.read_word(address & !3)? >> shift) as u8)
    }
    fn reverse_scratch(&mut self) -> u32 {
        self.config[24]
    }
    fn open_record(&mut self, words: [u32; 18]) -> Result<u32, ()> {
        assert!(self.local.replace(words).is_none());
        self.copies += 1;
        Ok(LOCAL)
    }
    fn close_record(&mut self, address: u32) {
        assert_eq!(address, LOCAL);
        self.last_local = self.local.take().unwrap();
    }
    fn notify_scene(
        &mut self,
        scene: u32,
        first: u32,
        second: u32,
        id: u32,
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert_eq!((scene, first, second), (SCENE, 0x10, 0x19));
        self.event(1, SCENE, id, second, 0);
        Ok(())
    }
    fn reverse_count(&mut self, shield: u32, _: &mut X87Stack) -> Result<u32, ()> {
        assert_eq!(shield, SHIELD);
        self.event(2, SHIELD, 0, 0, 0);
        Ok(self.config[2])
    }
    fn reverse_kind(&mut self, shield: u32, index: u32, _: &mut X87Stack) -> Result<u32, ()> {
        assert_eq!(shield, SHIELD);
        self.event(3, SHIELD, index, 0, 0);
        Ok(self.config[3 + index as usize])
    }
    fn reverse_query(
        &mut self,
        shield: u32,
        index: u32,
        selector: u32,
        value: &mut u32,
        _: &mut X87Stack,
    ) -> Result<u8, ()> {
        assert_eq!((shield, selector), (SHIELD, 0x200));
        self.event(4, SHIELD, index, *value, 0);
        if self.config[25] & (1 << index) != 0 {
            *value = self.config[7 + index as usize];
        }
        Ok(((self.config[11] >> index) & 1) as u8)
    }
    fn query_owner(
        &mut self,
        owner: u32,
        iid: u32,
        value: &mut u32,
        _: &mut X87Stack,
    ) -> Result<u32, ()> {
        assert_eq!((owner, iid, *value), (OWNER, 0x17, 0));
        self.event(5, 6, iid, 0, 0);
        if self.config[12] != 0 {
            *value = TARGET;
        }
        Ok(self.config[12])
    }
    fn reverse_commit(&mut self, receiver: u32, index: u32, _: &mut X87Stack) -> Result<(), ()> {
        assert_eq!(receiver, TARGET);
        self.event(6, TARGET, index, 0, 0);
        Ok(())
    }
    fn prepare_recipient(
        &mut self,
        owner: u32,
        index: u32,
        record: u32,
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert_eq!(owner, OWNER);
        self.event(12, 6, index, 0, record);
        Ok(())
    }
    fn dispatch_recipient(
        &mut self,
        owner: u32,
        index: u32,
        record: u32,
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert_eq!(owner, OWNER);
        self.event(13, 6, index, 0, record);
        Ok(())
    }
    fn enable_recipient(
        &mut self,
        owner: u32,
        index: u32,
        flag: u32,
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert_eq!(owner, OWNER);
        self.event(14, 6, index, flag, 0);
        Ok(())
    }
    fn reset_recipient(
        &mut self,
        owner: u32,
        index: u32,
        flag: u32,
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert_eq!(owner, OWNER);
        self.event(15, 6, index, flag, 0);
        Ok(())
    }
}

fn run(packet: &mut [u8]) -> u32 {
    let source = 0x5b4;
    let rows = source + 0x48;
    let config = rows + 4 * 0x2c;
    let mut host = Host {
        owner: std::array::from_fn(|i| word(packet, 4 * i)),
        source: std::array::from_fn(|i| word(packet, source + 4 * i)),
        rows: std::array::from_fn(|i| word(packet, rows + 4 * i)),
        config: std::array::from_fn(|i| word(packet, config + 4 * i)),
        local: None,
        last_local: [0; 18],
        copies: 0,
        events: Vec::new(),
        mutated: false,
    };
    host.owner[0x55c / 4] = ROWS;
    let mut stack = get_stack(&packet[INPUT - 108..INPUT]);
    damage_ingress_ebc0(&mut host, OWNER + 4, SOURCE, &mut stack).unwrap();
    let out = &mut packet[INPUT..];
    out.fill(0);
    let mut at = 0;
    host.owner[0x55c / 4] = ROW;
    for value in host
        .owner
        .into_iter()
        .chain(host.source)
        .chain(host.last_local)
        .chain(host.rows)
    {
        put(out, at, value);
        at += 4;
    }
    put(out, at, host.copies);
    put(out, at + 4, host.events.len() as u32);
    at += 8;
    for event in host.events {
        for value in event {
            put(out, at, value);
            at += 4;
        }
    }
    put_stack(&mut out[OUTPUT - 108..], &stack);
    0
}
fn oracle_command() -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_DAMAGE_INGRESS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-damage-ingress.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll")).arg("--stdio");
    command
}
fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(oracle_command(), INPUT, OUTPUT, inputs)
}

fn cases() -> Vec<Scenario> {
    let base = Scenario::default();
    let mut result = Vec::new();
    for kind in [0, 1, 2, 3, 4, 5, u32::MAX] {
        for variant in 0..12 {
            let mut s = base.clone();
            s.config[0] = kind;
            match variant {
                0 => {}
                1 => s.owner[0x38 / 4] = 0,
                2 => s.owner[0x50 / 4] = 0,
                3 => s.source[3] = 0,
                4 => s.source[4] = u32::MAX - 1,
                5 => s.source[5] = u32::MAX,
                6 => s.source[6] = s.config[1],
                7 => s.owner[0x5b0 / 4] = 1,
                8 => s.owner[0x598 / 4] = 0,
                9 => s.owner[0x560 / 4] = 0,
                10 => {
                    s.owner[0x560 / 4] = 2;
                    s.source[3] = s.config[1];
                    s.source[4] = 2;
                }
                11 => {
                    s.config[12] = 0;
                    s.config[11] = 1;
                    s.config[7..11].fill(77);
                    s.config[24] = s.source[4];
                    s.config[25] = 0;
                }
                _ => unreachable!(),
            }
            result.push(s);
        }
    }
    for (event, mutation, value) in [
        (1, 3, 9),
        (3, 3, 9),
        (7, 3, 9),
        (10, 4, 0),
        (10, 4, 0x8000_0000),
        (10, 4, 0x7fc1_2345),
        (12, 1, 1),
        (12, 1, 4),
        (12, 2, 0x50),
        (13, 1, 1),
        (13, 2, 0x40),
    ] {
        for kind in [2, 3, 4] {
            let mut s = base.clone();
            s.config[0] = kind;
            s.config[20] = event;
            s.config[21] = mutation;
            s.config[22] = value;
            s.config[23] = 2;
            result.push(s);
        }
    }
    for remaining in [
        0,
        0x8000_0000,
        ONE,
        (-1.0_f32).to_bits(),
        f32::INFINITY.to_bits(),
        0x7fc1_2345,
        0x7f80_0001,
    ] {
        let mut s = base.clone();
        s.owner[0x38 / 4] = 0;
        s.source[13] = remaining;
        result.push(s);
    }
    result
}

fn executed(scenario: &Scenario) -> Vec<u8> {
    let mut packet = scenario.packet(X87Stack::EMPTY);
    assert_eq!(run(&mut packet), 0);
    packet[INPUT..].to_vec()
}
fn event_kinds(output: &[u8]) -> Vec<u32> {
    let count_at = 0x5b4 + 2 * 0x48 + 4 * 0x2c + 4;
    let count = word(output, count_at) as usize;
    (0..count)
        .map(|i| word(output, count_at + 4 + i * 23 * 4))
        .collect()
}

#[test]
fn dispatch_and_copy_boundaries() {
    let mut s = Scenario::default();
    s.owner[0x38 / 4] = 0;
    s.config[0] = 2;
    let out = executed(&s);
    assert_eq!(event_kinds(&out), [1, 7, 12, 13, 14]);
    let copies_at = 0x5b4 + 2 * 0x48 + 4 * 0x2c;
    assert_eq!(word(&out, copies_at), 0);
    s.source[3] = 0;
    let out = executed(&s);
    assert_eq!(event_kinds(&out), [1]);
    assert_eq!(word(&out, copies_at), 1);
    s.config[0] = 3;
    s.source[3] = 1;
    let out = executed(&s);
    assert_eq!(event_kinds(&out), [1, 7, 12, 12, 12, 13, 13, 14]);
    assert_eq!(word(&out, copies_at), 1);
    s.source[13] = 0;
    assert_eq!(event_kinds(&executed(&s)), [1]);
    s.source[13] = (-1.0_f32).to_bits();
    assert_eq!(event_kinds(&executed(&s)), [1, 7, 12, 12, 12, 13, 13, 14]);
    s.source[13] = 0x7fc1_2345;
    assert_eq!(event_kinds(&executed(&s)), [1]);
}

#[test]
fn reverse_query_retains_the_previous_scratch_word() {
    let mut s = Scenario::default();
    s.config[7..11].copy_from_slice(&[2, 1, 1, 0]);
    s.config[25] = 1 << 2;
    s.config[11] = 1;
    s.config[9] = 2;
    let out = executed(&s);
    let kinds = event_kinds(&out);
    assert_eq!(&kinds[..9], [1, 2, 3, 4, 3, 3, 4, 5, 6]);
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_branches() {
    let inputs: Vec<_> = cases().iter().map(|s| s.packet(X87Stack::EMPTY)).collect();
    let expected = original(&inputs);
    for (i, (mut packet, (status, out))) in inputs.into_iter().zip(expected).enumerate() {
        assert_eq!(status, run(&mut packet), "scenario {i}");
        let actual = &packet[INPUT..];
        let out = &out[INPUT..];
        if let Some(offset) = actual.iter().zip(out).position(|(a, b)| a != b) {
            panic!(
                "scenario {i}, word {:#x}: actual {:#010x}, native {:#010x}, events {:?} / {:?}",
                offset & !3,
                word(actual, offset & !3),
                word(&out, offset & !3),
                event_kinds(actual),
                event_kinds(&out)
            );
        }
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_live_stack() {
    let mut stack = X87Stack::EMPTY;
    for (mantissa, exponent) in [
        (0x8123_4567_89ab_cdef_u64, 0x3fff_u16),
        (0xfedc_ba98_7654_3210, 0xc001),
    ] {
        let mut value = [0; 10];
        value[..8].copy_from_slice(&mantissa.to_le_bytes());
        value[8..].copy_from_slice(&exponent.to_le_bytes());
        stack.fld_m80(value);
    }
    assert_ne!(stack.status & 0x3800, 0);
    let mut scenarios = Vec::new();
    for kind in [2, 3, 4] {
        for direct in [false, true] {
            let mut s = Scenario::default();
            s.config[0] = kind;
            s.source[3] = if direct { s.config[1] } else { 10 };
            s.owner[0x560 / 4] = 2;
            s.source[4] = 2;
            scenarios.push(s.packet(stack));
        }
    }
    let expected = original(&scenarios);
    for (i, (mut packet, (status, out))) in scenarios.into_iter().zip(expected).enumerate() {
        assert_eq!(status, run(&mut packet), "scenario {i}");
        if let Some(offset) = packet.iter().zip(&out).position(|(a, b)| a != b) {
            panic!(
                "live stack scenario {i}, byte {offset:#x}: actual {:#04x}, native {:#04x}",
                packet[offset], out[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_rejects_invalid_packets() {
    let mut cases = Vec::new();
    let base = Scenario::default();
    let mut s = base.clone();
    s.owner[0x38 / 4] = SCENE;
    cases.push(s);
    let mut s = base.clone();
    s.owner[0x560 / 4] = 5;
    cases.push(s);
    let mut s = base.clone();
    s.config[0] = 2;
    s.source[4] = 4;
    cases.push(s);
    let mut s = base.clone();
    s.config[2] = 5;
    cases.push(s);
    let mut s = base.clone();
    s.config[20] = 16;
    cases.push(s);
    let mut s = base.clone();
    s.config[21] = 5;
    cases.push(s);
    let mut s = base.clone();
    s.config[21] = 1;
    s.config[22] = 5;
    cases.push(s);
    let mut s = base;
    s.config[21] = 2;
    s.config[23] = 4;
    cases.push(s);
    for (i, scenario) in cases.into_iter().enumerate() {
        let mut child = oracle_command()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&scenario.packet(X87Stack::EMPTY)[..INPUT])
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(4), "invalid packet {i}");
        assert!(
            result.stdout.is_empty(),
            "invalid packet {i} produced output"
        );
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_property() {
    let special = prop_oneof![
        Just(0),
        Just(0x8000_0000),
        Just(ONE),
        Just((-1.0_f32).to_bits()),
        Just(0x7fc1_2345),
        Just(0x7f80_0001),
        any::<u32>(),
    ];
    let scenarios = (
        0u32..=6,
        0u32..=4,
        0u32..=4,
        0u32..=7,
        0u32..=15,
        0u32..=15,
        0u32..=15,
        0u32..=4,
        0u32..=4,
        special.clone(),
        special,
        any::<u32>(),
    )
        .prop_map(
            |(
                kind,
                count,
                reverse,
                flags,
                queries,
                writes,
                event,
                mutation,
                value,
                remaining,
                capacity,
                noise,
            )| {
                let mut s = Scenario::default();
                s.config[0] = kind;
                s.owner[0x560 / 4] = count;
                s.config[2] = reverse;
                s.config[11] = queries;
                s.config[25] = writes;
                s.config[13] = capacity;
                s.config[20] = event;
                s.config[21] = mutation;
                s.config[22] = if mutation == 1 { value } else { noise };
                s.config[23] = noise & 3;
                s.config[24] = noise;
                s.source[13] = remaining;
                s.source[4] = noise & 3;
                s.source[3] = if flags & 1 != 0 { s.config[1] } else { 0 };
                s.source[6] = if flags & 2 != 0 { s.config[1] } else { noise };
                s.owner[0x38 / 4] = if flags & 4 != 0 { SHIELD } else { 0 };
                s.owner[0x5b0 / 4] = (flags >> 3) & 1;
                s.owner[0x598 / 4] = noise & 1;
                for i in 0..4 {
                    s.rows[(i * 0x2c + 0x28) / 4] = (noise >> (i * 4)) & 0x70;
                }
                s
            },
        );
    property::compare(
        "Control.dll RVA 0xebc0",
        property::seed(0xebc0),
        1024,
        scenarios,
        |scenario| scenario.packet(X87Stack::EMPTY),
        original,
        run,
    );
}
