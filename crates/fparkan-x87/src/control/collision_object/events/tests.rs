use super::*;
use crate::{
    control::collision_object::{creation::create_coll_object_32600, query::query_collision_1f4e0},
    oracle, property,
};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const BASE: u32 = 0x2100_0000;
const BANKS: usize = 7;
const WORDS: usize = 0x68 / 4;
const MAX_EVENTS: usize = 12;
const REQUEST: usize = 6 * 4;
const RESPONSE: usize = (5 + MAX_EVENTS * 8 + BANKS * WORDS) * 4;
const QUERY: u32 = 0x7000_0000;
const NEXT: u32 = 0x7000_000c;
const ATTACH: u32 = 0x7000_0014;
const NOTIFY: u32 = 0x7000_0018;

fn bank(index: usize) -> u32 {
    BASE + index as u32 * 0x1000
}
fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

struct Services {
    mutation: u32,
    mask: u32,
    events: Vec<[u32; 8]>,
}
impl Services {
    fn event(&mut self, heap: &Heap, kind: u32, site: u32, receiver: u32, a: u32, b: u32) {
        assert!(self.events.len() < MAX_EVENTS);
        self.events.push([
            kind,
            site,
            receiver,
            a,
            b,
            heap.word(bank(0) + 0x1c, 0),
            heap.word(bank(0) + 0x24, 0),
            heap.word(bank(0) + 0x64, 0),
        ]);
    }
}
impl CollisionLifetimeServices for Services {
    fn delete(&mut self, _: &mut Heap, _: u32, _: u32) -> Result<u32, CollisionLifetimeFault> {
        panic!("unexpected delete")
    }
    fn release_holder(
        &mut self,
        _: &mut Heap,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, CollisionLifetimeFault> {
        panic!("unexpected release")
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
        assert_eq!((table, target), (bank(7), NOTIFY));
        self.event(heap, 3, site, receiver, argument, 0);
        if self.mutation & 1 != 0 {
            heap.set_word(bank(0) + 0x1c, bank(6), 0);
            heap.set_word(bank(0) + 0x24, argument ^ 0x55aa_55aa, 0);
        }
        Ok(0xc001_0000)
    }
}
impl CollisionEventServices for Services {
    fn event_call(
        &mut self,
        heap: &mut Heap,
        call: CollisionEventCall,
    ) -> Result<u32, CollisionLifetimeFault> {
        match call {
            CollisionEventCall::Next {
                receiver,
                table,
                target,
                site,
            } => {
                assert_eq!((table, target), (bank(7), NEXT));
                self.event(heap, 1, site, receiver, 0, 0);
                Ok(if receiver == bank(2) {
                    bank(3)
                } else if receiver == bank(3) {
                    bank(4)
                } else {
                    assert_eq!(receiver, bank(4));
                    0
                })
            }
            CollisionEventCall::Query {
                receiver,
                table,
                target,
                iid,
                output,
                site,
            } => {
                assert_eq!(
                    (table, target, iid, output),
                    (bank(7), QUERY, 0x203, bank(0) + 0x1c)
                );
                self.event(heap, 2, site, receiver, iid, output);
                let bit = if receiver == bank(3) {
                    1
                } else {
                    assert_eq!(receiver, bank(4));
                    2
                };
                if self.mutation & 2 != 0 {
                    heap.set_word(bank(0) + 0x0c, bank(6), 0);
                }
                if self.mutation & 16 != 0 {
                    heap.set_word(bank(0) + 0x64, bank(3), 0);
                }
                if self.mask & bit == 0 {
                    return Ok(0);
                }
                heap.set_word(output, if self.mutation & 4 != 0 { 0 } else { bank(5) }, 0);
                Ok(if self.mutation & 32 != 0 {
                    0xdead_beef
                } else {
                    1
                })
            }
            CollisionEventCall::Attach {
                receiver,
                table,
                target,
                kind,
                holder,
                site,
            } => {
                assert_eq!((table, target), (bank(7), ATTACH));
                self.event(heap, 4, site, receiver, kind, holder);
                if self.mutation & 8 != 0 {
                    heap.set_word(bank(0) + 0x1c, bank(6), 0);
                }
                Ok(0xc004_0000)
            }
        }
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let [kind, initial_handler, mask, mutation, root_present, seed] =
        std::array::from_fn(|i| word(bytes, i * 4));
    let mut heap = Heap::default();
    for b in 0..BANKS {
        let words = (0..WORDS)
            .map(|w| seed.wrapping_add(((b * WORDS + w) as u32).wrapping_mul(0x9e37_79b9)))
            .collect();
        heap.blocks.insert(bank(b), words);
    }
    let mut table = vec![0; 8];
    table[0] = QUERY;
    table[3] = NEXT;
    table[5] = ATTACH;
    table[6] = NOTIFY;
    heap.blocks.insert(bank(7), table);
    let secondary = create_coll_object_32600(&mut heap, 0, 0, IMAGE, &mut |_, size, site| {
        assert_eq!((size, site), (0x68, 0x32602));
        bank(0)
    })
    .unwrap();
    let mut primary = 0;
    assert_eq!(
        query_collision_1f4e0(secondary, 0x28, |p| {
            primary = p;
            Ok::<_, ()>(())
        }),
        Ok(1)
    );
    assert_eq!(primary, bank(0));
    for (offset, value) in [
        (0x0c, if root_present != 0 { bank(2) } else { 0 }),
        (0x1c, if initial_handler != 0 { bank(5) } else { 0 }),
        (0x20, 0x1234_5678),
        (0x24, seed),
        (0x64, bank(6)),
    ] {
        heap.set_word(primary + offset, value, 0);
    }
    for b in 2..=6 {
        heap.set_word(bank(b), bank(7), 0);
    }
    heap.set_word(bank(1), kind, 0);
    let mut services = Services {
        mutation,
        mask,
        events: Vec::new(),
    };
    let result = collision_event_15_1f530(&mut heap, primary, bank(1), &mut services);
    match result {
        Ok(eax) => put(bytes, REQUEST, eax),
        Err(fault) => {
            put(bytes, REQUEST + 4, fault.rva);
            put(bytes, REQUEST + 8, fault.address);
            put(bytes, REQUEST + 12, u32::from(fault.write));
        }
    }
    put(bytes, REQUEST + 16, services.events.len() as u32);
    for (i, event) in services.events.iter().enumerate() {
        for (j, value) in event.iter().enumerate() {
            put(bytes, REQUEST + 20 + (i * 8 + j) * 4, *value);
        }
    }
    let start = REQUEST + (5 + MAX_EVENTS * 8) * 4;
    for b in 0..BANKS {
        for (w, value) in heap.blocks[&bank(b)].iter().enumerate() {
            put(bytes, start + (b * WORDS + w) * 4, *value);
        }
    }
    0
}

fn packet(fields: [u32; 6]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in fields.into_iter().enumerate() {
        put(&mut bytes, i * 4, value);
    }
    bytes
}
fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_COLLISION_EVENT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-collision-event.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn event_15_handles_detach_and_other_kinds() {
    for kind in [0, 5, 6, 7, 8, u32::MAX] {
        let mut input = packet([kind, 0, 0, 0, 1, 123]);
        run(&mut input);
        let expected = match kind {
            6 | 7 => 0,
            _ => kind.wrapping_sub(7),
        };
        assert_eq!(word(&input, REQUEST), expected);
        assert_eq!(word(&input, REQUEST + 4), 0);
    }
    let mut fault = packet([6, 0, 0, 0, 0, 123]);
    run(&mut fault);
    assert_eq!(
        (word(&fault, REQUEST + 4), word(&fault, REQUEST + 8)),
        (0x1fe49, 0)
    );
}

#[test]
#[ignore = "requires the SHA-checked x86 Control.dll collision event oracle"]
fn native_event_15_full_object_and_callbacks() {
    let mut inputs = Vec::new();
    for kind in [0, 1, 5, 6, 7, 8, 0x8000_0000, u32::MAX] {
        for handler in 0..2 {
            for mask in 0..4 {
                for mutation in [
                    0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 36, 48, 60, 63,
                ] {
                    for root in 0..2 {
                        inputs.push(packet([kind, handler, mask, mutation, root, 0x1234_5678]));
                    }
                }
            }
        }
    }
    for (input, (_, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), 0);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 Control.dll collision event oracle"]
fn native_event_15_correlated() {
    let strategy = (
        prop_oneof![4 => proptest::sample::select(vec![0, 5, 6, 7, 8, u32::MAX]), 6 => any::<u32>()],
        any::<bool>(),
        0_u32..4,
        0_u32..64,
        any::<bool>(),
        any::<u32>(),
    );
    property::compare(
        "Control.dll +1f530 selector 0x15",
        property::seed(0x1f530_15),
        1024,
        strategy,
        |(k, h, m, u, r, s)| packet([k, h as u32, m, u, r as u32, s]),
        original,
        run,
    );
}
