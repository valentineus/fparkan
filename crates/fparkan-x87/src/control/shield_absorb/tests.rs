use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const OWNER_WORDS: usize = 0x564 / 4;
const RECORD_WORDS: usize = 0x3c / 4;
const REQUEST: usize = 0x564 + 0x3c + 10 * 4 + 108;
const RESPONSE: usize = 0x564 + 0x3c + 4 + 5 * 20 + 108;
const OWNER: u32 = 0x10000;
const RECORD: u32 = 0x20000;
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
    shield: u32,
    record_id: u32,
    scene_id: u32,
    ordinal: u32,
    count: u32,
    direct_sector: u32,
    sector: u32,
    position: [u32; 4],
    point: [u32; 3],
    remaining: u32,
    radius: u32,
    capacity: u64,
    mutation: u32,
    mutation_value: u32,
    noise: u32,
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            shield: 1,
            record_id: 7,
            scene_id: 7,
            ordinal: 2,
            count: 2,
            direct_sector: 4,
            sector: 5,
            position: [0, 0, 0, ONE],
            point: [0x4000_0000, 0, 0],
            remaining: 0x4040_0000,
            radius: 0x4000_0000,
            capacity: 2.0_f64.to_bits(),
            mutation: 0,
            mutation_value: 0,
            noise: 0x1234_5678,
        }
    }
}

impl Scenario {
    fn packet(&self, stack: X87Stack) -> Vec<u8> {
        let mut packet = vec![0; REQUEST + RESPONSE];
        let mut noise = self.noise;
        for i in 0..OWNER_WORDS + RECORD_WORDS {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            put(&mut packet, 4 * i, noise);
        }
        let record = 0x564;
        for (offset, value) in [(0x1c, 3), (0x38, self.shield), (0x560, self.count)] {
            put(&mut packet, offset, value);
        }
        for (offset, value) in [
            (0x0c, self.record_id),
            (0x10, self.ordinal),
            (0x14, self.direct_sector),
            (0x1c, self.point[0]),
            (0x20, self.point[1]),
            (0x24, self.point[2]),
            (0x34, self.remaining),
            (0x38, self.radius),
        ] {
            put(&mut packet, record + offset, value);
        }
        let config = record + 0x3c;
        for (i, value) in [
            self.scene_id,
            self.position[0],
            self.position[1],
            self.position[2],
            self.position[3],
            self.sector,
            self.capacity as u32,
            (self.capacity >> 32) as u32,
            self.mutation,
            self.mutation_value,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut packet, config + i * 4, value);
        }
        put_stack(&mut packet[REQUEST - 108..REQUEST], &stack);
        packet
    }
}

struct Host {
    owner: [u32; OWNER_WORDS],
    record: [u32; RECORD_WORDS],
    config: [u32; 10],
    events: Vec<[u32; 5]>,
}

impl Host {
    fn event(&mut self, kind: u32, receiver: u32, argument: u32, extra: u32) {
        assert!(self.events.len() < 5);
        self.events
            .push([kind, receiver, argument, extra, self.record[0x34 / 4]]);
    }

    fn switch(&mut self) {
        let shield = &mut self.owner[0x38 / 4];
        assert!(matches!(*shield, 1 | 2));
        *shield = 3 - *shield;
    }
}

impl ShieldAbsorbHost for Host {
    type Error = ();

    fn read_word(&mut self, address: u32) -> Result<u32, ()> {
        let (base, words): (u32, &[u32]) = if address >= RECORD {
            (RECORD, &self.record)
        } else {
            (OWNER, &self.owner)
        };
        let offset = address.checked_sub(base).ok_or(())? as usize;
        if offset % 4 != 0 {
            return Err(());
        }
        words.get(offset / 4).copied().ok_or(())
    }

    fn write_word(&mut self, address: u32, value: u32) -> Result<(), ()> {
        let offset = address.checked_sub(RECORD).ok_or(())? as usize;
        if offset % 4 != 0 {
            return Err(());
        }
        *self.record.get_mut(offset / 4).ok_or(())? = value;
        Ok(())
    }

    fn scene_id(&mut self, receiver: u32, _: &mut X87Stack) -> Result<u32, ()> {
        assert_eq!(receiver, 3);
        self.event(1, receiver, 0, 0);
        if self.config[8] & 1 != 0 {
            self.switch();
        }
        if self.config[8] & 16 != 0 {
            self.record[0x0c / 4] = self.config[9];
        }
        if self.config[8] & 32 != 0 {
            self.owner[0x560 / 4] = self.config[9];
        }
        Ok(self.config[0])
    }

    fn position(
        &mut self,
        receiver: u32,
        selector: u32,
        output: &mut [u32; 4],
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert!(matches!(receiver, 1 | 2));
        assert_eq!(selector, 2);
        assert_eq!(*output, [0; 4]);
        self.event(2, receiver, selector, 0);
        if self.config[8] & 2 != 0 {
            self.switch();
        }
        if self.config[8] & 64 != 0 {
            self.record[0x1c / 4] = self.config[9];
        }
        output.copy_from_slice(&self.config[1..5]);
        Ok(())
    }

    fn sector(&mut self, receiver: u32, selector: u32, _: &mut X87Stack) -> Result<u32, ()> {
        assert!(matches!(receiver, 1 | 2));
        assert_eq!(selector, 0);
        self.event(3, receiver, selector, 0);
        if self.config[8] & 4 != 0 {
            self.switch();
        }
        Ok(self.config[5])
    }

    fn capacity(&mut self, receiver: u32, sector: u32, stack: &mut X87Stack) -> Result<(), ()> {
        assert!(matches!(receiver, 1 | 2));
        self.event(4, receiver, sector, 0);
        if self.config[8] & 8 != 0 {
            self.switch();
        }
        if self.config[8] & 128 != 0 {
            self.record[0x34 / 4] = self.config[9];
        }
        stack.fld_m64(u64::from(self.config[6]) | (u64::from(self.config[7]) << 32));
        Ok(())
    }

    fn adjust(
        &mut self,
        receiver: u32,
        sector: u32,
        unused: u32,
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert!(matches!(receiver, 1 | 2));
        self.event(5, receiver, sector, unused);
        Ok(())
    }
}

fn run(packet: &mut [u8]) -> u32 {
    let record = 0x564;
    let config = record + 0x3c;
    let mut host = Host {
        owner: std::array::from_fn(|i| word(packet, 4 * i)),
        record: std::array::from_fn(|i| word(packet, record + 4 * i)),
        config: std::array::from_fn(|i| word(packet, config + 4 * i)),
        events: Vec::new(),
    };
    let mut stack = get_stack(&packet[REQUEST - 108..REQUEST]);
    absorb_shield_damage_ff00(&mut host, OWNER, RECORD, &mut stack).unwrap();
    let out = &mut packet[REQUEST..];
    out.fill(0);
    for (i, value) in host.owner.into_iter().chain(host.record).enumerate() {
        put(out, 4 * i, value);
    }
    let at = 0x564 + 0x3c;
    put(out, at, host.events.len() as u32);
    for (i, event) in host.events.iter().enumerate() {
        for (j, value) in event.iter().enumerate() {
            put(out, at + 4 + i * 20 + j * 4, *value);
        }
    }
    put_stack(&mut out[RESPONSE - 108..], &stack);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_SHIELD_ABSORB_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-shield-absorb.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn cases() -> Vec<Vec<u8>> {
    let base = Scenario::default();
    let mut scenarios = vec![
        Scenario {
            shield: 0,
            ..base.clone()
        },
        base.clone(),
        Scenario {
            ordinal: 1,
            ..base.clone()
        },
        Scenario {
            record_id: 8,
            ..base.clone()
        },
        Scenario {
            direct_sector: u32::MAX,
            ..base.clone()
        },
        Scenario {
            sector: u32::MAX,
            record_id: 8,
            ..base.clone()
        },
    ];
    for point in [
        [0, 0, 0],
        [ONE, 0, 0],
        [0x4000_0000, 0, 0],
        [0x4040_0000, 0, 0],
        [0x4080_0000, 0, 0],
        [0x7fc1_2345, 0, 0],
    ] {
        scenarios.push(Scenario {
            record_id: 8,
            point,
            ..base.clone()
        });
    }
    for remaining in [0, 0x8000_0000, ONE, 0x4040_0000, 0x7fc1_2345] {
        for capacity in [
            0.0_f64.to_bits(),
            2.00000001_f64.to_bits(),
            4.0_f64.to_bits(),
            f64::NAN.to_bits(),
        ] {
            scenarios.push(Scenario {
                remaining,
                capacity,
                ..base.clone()
            });
        }
    }
    for mutation in [1, 2, 4, 8, 16, 32, 64, 128, 255] {
        scenarios.push(Scenario {
            record_id: 8,
            mutation,
            mutation_value: 0x4080_0000,
            ..base.clone()
        });
    }
    scenarios
        .into_iter()
        .enumerate()
        .map(|(index, scenario)| {
            let mut stack = X87Stack::EMPTY;
            if index & 1 != 0 {
                stack.fld_m32(0xc020_0000);
            }
            scenario.packet(stack)
        })
        .collect()
}

#[test]
fn direct_absorption_updates_remaining_and_notifies() {
    let mut packet = Scenario::default().packet(X87Stack::EMPTY);
    run(&mut packet);
    let out = &packet[REQUEST..];
    assert_eq!(word(out, 0x564 + 0x34), ONE);
    assert_eq!(word(out, 0x564 + 0x3c), 3);
    assert_eq!(word(out, 0x564 + 0x3c + 4), 1);
    assert_eq!(word(out, 0x564 + 0x3c + 4 + 20), 4);
    assert_eq!(word(out, 0x564 + 0x3c + 4 + 20 + 8), 4);
    assert_eq!(word(out, 0x564 + 0x3c + 4 + 40), 5);
    assert_eq!(word(out, 0x564 + 0x3c + 4 + 40 + 8), 4);
}

#[test]
fn discovered_sector_is_forwarded_to_adjust() {
    let mut packet = Scenario {
        record_id: 8,
        ..Scenario::default()
    }
    .packet(X87Stack::EMPTY);
    run(&mut packet);
    let out = &packet[REQUEST..];
    let events = 0x564 + 0x3c + 4;
    assert_eq!(word(out, events + 3 * 20), 4);
    assert_eq!(word(out, events + 3 * 20 + 8), 5);
    assert_eq!(word(out, events + 4 * 20), 5);
    assert_eq!(word(out, events + 4 * 20 + 8), 5);
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_branches_and_complete_memory() {
    let inputs = cases();
    for (index, (input, (_, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run(&mut actual);
        if actual != expected {
            let offset = actual
                .iter()
                .zip(&expected)
                .position(|(a, b)| a != b)
                .unwrap();
            panic!(
                "case {index}, offset {offset:#x}: Rust {:02x}, native {:02x}; input {}",
                actual[offset],
                expected[offset],
                oracle::hex(input)
            );
        }
    }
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
        "Control.dll RVA 0xff00",
        property::seed(0xff00),
        1024,
        (
            0u32..=2,
            any::<bool>(),
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
            0u32..=255,
            prop::array::uniform8(bits),
            any::<u32>(),
            any::<u64>(),
        ),
        |(shield, direct, ordinal, count, sector, mutation, fields, noise, capacity)| {
            let s = Scenario {
                shield,
                record_id: if direct { 7 } else { 8 },
                ordinal,
                count,
                direct_sector: sector,
                sector,
                position: fields[..4].try_into().unwrap(),
                point: fields[4..7].try_into().unwrap(),
                remaining: fields[7],
                radius: fields[3],
                capacity,
                mutation,
                mutation_value: fields[6],
                noise,
                ..Scenario::default()
            };
            s.packet(X87Stack::EMPTY)
        },
        original,
        run,
    );
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn native_geometric_scenarios() {
    let scenarios = (
        1u32..33,
        1u32..17,
        0u32..5,
        -64i32..65,
        0u32..=255,
        0u32..=255,
        any::<u32>(),
        any::<bool>(),
    )
        .prop_map(
            |(inner, outer, location, center, mutation, capacity, noise, skip)| {
                let inner = inner as f32 * 0.25;
                let outer = outer as f32 * 0.25;
                let center = center as f32 * 0.25;
                let distance = match location {
                    0 => inner - 0.25,
                    1 => inner,
                    2 => inner + outer * 0.5,
                    3 => inner + outer,
                    _ => inner + outer + 0.25,
                };
                Scenario {
                    record_id: 8,
                    position: [center.to_bits(), 0, 0, inner.to_bits()],
                    point: [(center + distance).to_bits(), 0, 0],
                    radius: outer.to_bits(),
                    sector: if skip { u32::MAX } else { 5 },
                    capacity: (f64::from(capacity) * 0.125 + 2.0_f64.powi(-35)).to_bits(),
                    mutation,
                    mutation_value: 0x3f80_0000,
                    noise,
                    ..Scenario::default()
                }
            },
        );
    property::compare(
        "Control.dll RVA 0xff00 geometric scenarios",
        property::seed(0xff01),
        1024,
        scenarios,
        |scenario| scenario.packet(X87Stack::EMPTY),
        original,
        run,
    );
}
