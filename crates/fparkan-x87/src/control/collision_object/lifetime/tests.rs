use super::*;
use crate::{
    control::collision_manager::lifetime::release_1cdf0,
    control::collision_object::{creation::create_coll_object_32600, query::query_collision_1f4e0},
    oracle, property,
};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command, sync::OnceLock};

const IMAGE: u32 = 0x1000_0000;
const BANK: u32 = 0x2100_0000;
const BANK_WORDS: usize = 0x68 / 4;
const BANK_COUNT: usize = 12;
const MAX_EVENTS: usize = 10;
const HANDLER_TARGET: u32 = 0x7000_0018;
const REQUEST: usize = 15 * 4;
const EVENT_WORDS: usize = 6 + BANK_COUNT * BANK_WORDS;
const RESPONSE: usize = (6 + MAX_EVENTS * EVENT_WORDS + BANK_COUNT * BANK_WORDS) * 4;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn bank(index: usize) -> u32 {
    BANK + index as u32 * 0x1000
}

fn command() -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_COLLISION_RELEASE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-collision-release.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    command
}

fn globals() -> [u32; 8] {
    static GLOBALS: OnceLock<[u32; 8]> = OnceLock::new();
    *GLOBALS.get_or_init(|| {
        let output = command()
            .arg("--globals")
            .output()
            .expect("run globals probe");
        assert!(output.status.success());
        assert_eq!(output.stdout.len(), 32);
        std::array::from_fn(|i| word(&output.stdout, i * 4))
    })
}

fn packet(fields: [u32; 7], globals: [u32; 8]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in fields.into_iter().chain(globals).enumerate() {
        put(&mut bytes, i * 4, value);
    }
    bytes
}

fn snapshot(heap: &Heap, out: &mut [u8]) {
    for b in 0..BANK_COUNT {
        for (w, value) in heap.blocks[&bank(b)].iter().enumerate() {
            put(out, (b * BANK_WORDS + w) * 4, *value);
        }
    }
}

struct Services {
    mutation: u32,
    events: Vec<[u32; EVENT_WORDS]>,
}

impl Services {
    fn event(&mut self, heap: &Heap, header: [u32; 6]) {
        assert!(self.events.len() < MAX_EVENTS);
        let mut event = [0; EVENT_WORDS];
        event[..6].copy_from_slice(&header);
        for b in 0..BANK_COUNT {
            event[6 + b * BANK_WORDS..6 + (b + 1) * BANK_WORDS]
                .copy_from_slice(&heap.blocks[&bank(b)]);
        }
        self.events.push(event);
    }

    fn mutate(&self, heap: &mut Heap, site: u32) {
        match (self.mutation, site) {
            (1, 0x1feb1) => {
                let arg = heap.word(bank(0) + 0x24, 0) ^ 0x55aa_55aa;
                heap.set_word(bank(0) + 0x1c, bank(7), 0);
                heap.set_word(bank(0) + 0x24, arg, 0);
                heap.set_word(bank(0) + 0x54, bank(8), 0);
            }
            (2, 0x1f48d) | (3, 0x1f4a4) | (6, 0x1f4cd) => {
                heap.set_word(bank(0) + 0x64, bank(6), 0);
            }
            (4, 0x1f4a4) | (5, 0x1f4b7) | (9, 0x1f4d3) | (10, 0x1f4cd) => {
                heap.set_word(bank(0) + 0x64, 0, 0);
            }
            (7, 0x1f6c1) => heap.set_word(bank(9) + 4, bank(11), 0),
            (8, 0x1f4a4) => {
                let holder = heap.word(bank(0) + 0x64, 0);
                if holder != 0 {
                    heap.set_word(holder + 8, bank(11), 0);
                }
            }
            _ => {}
        }
    }
}

impl CollisionLifetimeServices for Services {
    fn delete(
        &mut self,
        heap: &mut Heap,
        address: u32,
        site: u32,
    ) -> Result<u32, CollisionLifetimeFault> {
        self.event(heap, [2, site, address, 0, 0, 0]);
        self.mutate(heap, site);
        Ok(0xd000_0000 | site)
    }

    fn notify(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        target: u32,
        argument: u32,
        site: u32,
    ) -> Result<u32, CollisionLifetimeFault> {
        assert_eq!((table, target), (bank(5), HANDLER_TARGET));
        self.event(heap, [1, site, receiver, table, target, argument]);
        self.mutate(heap, site);
        Ok(0xc001_0000)
    }

    fn release_holder(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        target: u32,
        flags: u32,
        site: u32,
    ) -> Result<u32, CollisionLifetimeFault> {
        assert_eq!((table, target), (IMAGE + 0x3c2f0, IMAGE + 0x1f6b0));
        self.event(heap, [3, site, receiver, table, target, flags]);
        let result = destroy_collision_holder_1f6b0(heap, receiver, flags, IMAGE, self)?;
        self.mutate(heap, site);
        Ok(result)
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let [mode, kind, flags, layout, mutation, scene, seed] =
        std::array::from_fn(|i| word(bytes, i * 4));
    let mut heap = Heap::default();
    for b in 0..BANK_COUNT {
        let words = (0..BANK_WORDS)
            .map(|w| seed.wrapping_add(((b * BANK_WORDS + w) as u32).wrapping_mul(0x9e37_79b9)))
            .collect();
        heap.blocks.insert(bank(b), words);
    }
    for (rva, first, count) in [(0x46c18, 0, 5), (0x46d08, 5, 3)] {
        let data: Vec<_> = (first..first + count)
            .flat_map(|i| word(bytes, (7 + i) * 4).to_le_bytes())
            .collect();
        heap.map_module(IMAGE + rva, data.into());
    }
    heap.map_module(
        IMAGE + 0x3c2f0,
        (IMAGE + 0x1f6b0u32).to_le_bytes().to_vec().into(),
    );
    let mut allocations = 0;
    let secondary = create_coll_object_32600(&mut heap, scene, kind, IMAGE, &mut |_, size, _| {
        assert!(allocations < 4 && size <= 0x68);
        let result = bank(allocations);
        allocations += 1;
        result
    })
    .unwrap();
    assert_eq!(secondary, bank(0) + 4);
    let mut primary = 0;
    assert_eq!(
        query_collision_1f4e0(secondary, 0x28, |out| {
            primary = out;
            Ok::<_, ()>(())
        }),
        Ok(1)
    );
    assert_eq!(primary, bank(0));
    heap.set_word(primary + 0x1c, if layout & 1 != 0 { bank(4) } else { 0 }, 0);
    heap.set_word(primary + 0x24, scene, 0);
    heap.set_word(bank(4), bank(5), 0);
    heap.set_word(bank(5) + 0x18, HANDLER_TARGET, 0);
    heap.set_word(bank(6), 0, 0);
    heap.set_word(bank(6) + 4, if layout & 4 != 0 { bank(7) } else { 0 }, 0);
    heap.set_word(bank(6) + 8, if layout & 8 != 0 { bank(8) } else { 0 }, 0);
    heap.set_word(bank(6) + 12, if layout & 16 != 0 { bank(9) } else { 0 }, 0);
    heap.set_word(bank(9), IMAGE + 0x3c2f0, 0);
    heap.set_word(bank(9) + 4, if layout & 32 != 0 { bank(10) } else { 0 }, 0);
    if layout & 2 != 0 {
        heap.set_word(primary + 0x64, bank(6), 0);
    }
    let mut services = Services {
        mutation,
        events: Vec::new(),
    };
    let result = match mode {
        0 | 5 => {
            let mut dispatched = Ok(0);
            let eax = release_1cdf0(
                &mut heap,
                if mode == 0 { primary } else { 0 },
                |heap, this, table, flags, site| {
                    assert_eq!((table, flags, site), (IMAGE + 0x3c2fc, 1, 0x1cdf8));
                    dispatched = delete_collision_1f450(heap, this, flags, IMAGE, &mut services);
                },
            );
            dispatched.map(|_| eax)
        }
        1 => delete_collision_1f450(&mut heap, primary, flags, IMAGE, &mut services),
        2 => destroy_collision_1f470(&mut heap, primary, IMAGE, &mut services),
        3 => detach_collision_handler_1fea0(&mut heap, primary, &mut services),
        4 => destroy_collision_holder_1f6b0(&mut heap, bank(9), flags, IMAGE, &mut services),
        _ => unreachable!(),
    };
    match result {
        Ok(eax) => put(bytes, REQUEST, eax),
        Err(fault) => {
            put(bytes, REQUEST + 4, fault.rva);
            put(bytes, REQUEST + 8, fault.address);
            put(bytes, REQUEST + 12, u32::from(fault.write));
        }
    }
    put(bytes, REQUEST + 16, services.events.len() as u32);
    put(bytes, REQUEST + 20, 1);
    for (n, event) in services.events.iter().enumerate() {
        for (i, value) in event.iter().enumerate() {
            put(bytes, REQUEST + (6 + n * EVENT_WORDS + i) * 4, *value);
        }
    }
    let offset = REQUEST + (6 + MAX_EVENTS * EVENT_WORDS) * 4;
    snapshot(&heap, &mut bytes[offset..]);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(command(), REQUEST, RESPONSE, inputs)
}

#[test]
fn release_reloads_holder_and_preserves_faults() {
    for (mutation, rva, address) in [(4, 0x1f4af, 8), (5, 0x1f4c2, 12)] {
        let mut bytes = packet([0, 0, 1, 63, mutation, 0x1234, 0xa5a5_a5a5], [0; 8]);
        run(&mut bytes);
        assert_eq!(word(&bytes, REQUEST), 0);
        assert_eq!(word(&bytes, REQUEST + 4), rva);
        assert_eq!(word(&bytes, REQUEST + 8), address);
        assert_eq!(word(&bytes, REQUEST + 12), 0);
    }
    let mut bytes = packet([0, 0, 1, 63, 10, 0x1234, 0xa5a5_a5a5], [0; 8]);
    run(&mut bytes);
    let count = word(&bytes, REQUEST + 16) as usize;
    assert!((0..count).any(|n| {
        let at = REQUEST + (6 + n * EVENT_WORDS) * 4;
        word(&bytes, at) == 2 && word(&bytes, at + 4) == 0x1f4d3 && word(&bytes, at + 8) == 0
    }));
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn release_fixed_matches_original() {
    let globals = globals();
    let mut cases = Vec::new();
    for mode in 0..=5 {
        for kind in [0, 3, 4, 9] {
            for layout in 0..64 {
                for mutation in 0..=10 {
                    cases.push([mode, kind, 1, layout, mutation, 0x1234_5678, 0xa5a5_a5a5]);
                }
            }
        }
    }
    for mode in [1, 4] {
        for flags in [0, 2, 3, u32::MAX] {
            for mutation in 0..=10 {
                cases.push([mode, 9, flags, 63, mutation, 0, u32::MAX]);
            }
        }
    }
    for batch in cases.chunks(128) {
        let inputs: Vec<_> = batch
            .iter()
            .map(|fields| packet(*fields, globals))
            .collect();
        for (input, (_, expected)) in inputs.iter().zip(original(&inputs)) {
            let mut actual = input.clone();
            run(&mut actual);
            assert_eq!(actual, expected, "input {}", oracle::hex(&input[..REQUEST]));
        }
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn release_property_matches_original() {
    let globals = globals();
    property::compare(
        "Control.dll +1cdf0 / +1f450 / +1f470 / +1fea0 / +1f6b0",
        property::seed(0x1f470),
        1024,
        (
            0u32..=5,
            prop_oneof![Just(0), Just(3), Just(4), Just(9)],
            prop_oneof![
                Just(0),
                Just(1),
                Just(2),
                Just(3),
                Just(u32::MAX),
                any::<u32>()
            ],
            0u32..64,
            0u32..=10,
            any::<u32>(),
            any::<u32>(),
        ),
        |(mode, kind, flags, layout, mutation, scene, seed)| {
            packet([mode, kind, flags, layout, mutation, scene, seed], globals)
        },
        original,
        run,
    );
}
