use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::*;

const IMAGE: u32 = 0x1000_0000;
const HEAD: u32 = 0x20000;
const NODE: u32 = 0x30000;
const OWNER: u32 = 0x40000;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    Read(u32, u32),
    Write(u32, u32, u32),
    Byte(u32, u8, u32),
    Allocate(u32, u32),
    Free(u32, u32),
}

#[derive(Default)]
struct Memory {
    words: BTreeMap<u32, u32>,
    events: Vec<Event>,
    allocations: VecDeque<(u32, u32)>,
    live: BTreeMap<u32, u32>,
}

impl Memory {
    fn word(&self, address: u32) -> u32 {
        self.words[&address]
    }
}

impl NetworkShutdownHost for Memory {
    fn read_interface_word(&mut self, address: u32, rva: u32) -> Result<u32, u32> {
        self.words.get(&address).copied().ok_or(rva)
    }

    fn service_messages(&mut self, owner: u32, _rva: u32) -> Result<(), u32> {
        service_messages_5a20(self, owner)
    }
}

impl InstanceMemory for Memory {
    fn read_word(&mut self, address: u32, rva: u32) -> u32 {
        self.events.push(Event::Read(address, rva));
        self.word(address)
    }

    fn read_byte(&mut self, address: u32, rva: u32) -> u8 {
        self.events.push(Event::Read(address, rva));
        (self.word(address & !3) >> ((address & 3) * 8)) as u8
    }

    fn write_word(&mut self, address: u32, value: u32, rva: u32) {
        self.events.push(Event::Write(address, value, rva));
        *self.words.get_mut(&address).expect("mapped word") = value;
    }

    fn write_byte(&mut self, address: u32, value: u8, rva: u32) {
        self.events.push(Event::Byte(address, value, rva));
        let word = self.words.get_mut(&(address & !3)).expect("mapped word");
        let shift = (address & 3) * 8;
        *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
    }

    fn allocate(&mut self, size: u32, rva: u32) -> u32 {
        self.events.push(Event::Allocate(size, rva));
        if let Some((expected, base)) = self.allocations.pop_front() {
            assert_eq!(size, expected);
            if base == 0 {
                return 0;
            }
            assert!(self.live.insert(base, size).is_none());
            assert!(self.words.insert(base - 4, 0x1234_5678).is_none());
            for offset in (0..size).step_by(4) {
                assert!(self.words.insert(base + offset, 0xa5a5_a5a5).is_none());
            }
            assert!(self.words.insert(base + size, 0x8765_4321).is_none());
            base
        } else {
            HEAD
        }
    }

    fn free(&mut self, address: u32, rva: u32) {
        self.events.push(Event::Free(address, rva));
        if address == 0 {
            return;
        }
        let size = self.live.remove(&address).expect("live allocation");
        assert_eq!(self.words.remove(&(address - 4)), Some(0x1234_5678));
        for offset in (0..size).step_by(4) {
            assert!(self.words.remove(&(address + offset)).is_some());
        }
        assert_eq!(self.words.remove(&(address + size)), Some(0x8765_4321));
    }
}

#[test]
fn initialize_all_high_bytes_and_store_order() {
    for high in 0..=255u32 {
        let mut memory = Memory::default();
        memory.words = BTreeMap::from([
            (IMAGE + 0x21008, 0xaabb_ccdd),
            (IMAGE + 0x2100c, 0x1111_1111),
            (IMAGE + 0x21010, 0x2222_2222),
            (IMAGE + 0x21014, 0x3333_3333),
            (HEAD, 0x4444_4444),
            (HEAD + 4, 0x5555_5555),
            (HEAD + 8, 0x6666_6666),
            (HEAD + 12, 0x7777_7777),
        ]);
        let incoming = (high << 24) | (0x00ab_cdef ^ high);
        assert_eq!(initialize_48f0(&mut memory, IMAGE, incoming), HEAD);
        assert_eq!(
            memory.events,
            [
                Event::Byte(IMAGE + 0x21008, high as u8, 0x48f7),
                Event::Allocate(0x0c, 0x48fc),
                Event::Write(HEAD, HEAD, 0x4901),
                Event::Write(HEAD + 4, HEAD, 0x4903),
                Event::Write(IMAGE + 0x2100c, HEAD, 0x4906),
                Event::Write(IMAGE + 0x21010, 0, 0x490b),
            ]
        );
        assert_eq!(memory.word(IMAGE + 0x21008), 0xaabb_cc00 | high);
        assert_eq!(memory.word(IMAGE + 0x2100c), HEAD);
        assert_eq!(memory.word(IMAGE + 0x21010), 0);
        assert_eq!(memory.word(IMAGE + 0x21014), 0x3333_3333);
        assert_eq!(memory.word(HEAD), HEAD);
        assert_eq!(memory.word(HEAD + 4), HEAD);
        assert_eq!(memory.word(HEAD + 8), 0x6666_6666);
        assert_eq!(memory.word(HEAD + 12), 0x7777_7777);
    }
}

fn active(phase: u32) -> &'static [u32] {
    match phase {
        0 | 5 => &[],
        1 | 4 => &[0],
        2 => &[0, 1, 2],
        3 => &[0, 2],
        6 => &[1, 2],
        7 => &[0, 1],
        _ => panic!("invalid phase"),
    }
}

fn ring(phase: u32) -> Memory {
    let active = active(phase);
    let mut memory = Memory::default();
    memory.words.insert(IMAGE + 0x21008, 0xaabb_ccdd);
    memory.words.insert(IMAGE + 0x2100c, HEAD);
    memory.words.insert(IMAGE + 0x21010, active.len() as u32);
    memory
        .words
        .insert(HEAD, active.first().map_or(HEAD, |i| NODE + i * 0x100));
    memory
        .words
        .insert(HEAD + 4, active.last().map_or(HEAD, |i| NODE + i * 0x100));
    memory.words.insert(HEAD + 8, 0xdead_beef);
    for (position, &index) in active.iter().enumerate() {
        let node = NODE + index * 0x100;
        let owner = OWNER + index * 0x100;
        let next = active.get(position + 1).map_or(HEAD, |i| NODE + i * 0x100);
        let previous = position
            .checked_sub(1)
            .map_or(HEAD, |i| NODE + active[i] * 0x100);
        for (address, value) in [
            (node, next),
            (node + 4, previous),
            (node + 8, owner),
            (owner, 0x1000_e6d8),
            (owner + 4, index),
            (owner + 8, 0x1234_5678),
        ] {
            memory.words.insert(address, value);
        }
    }
    memory
}

fn expected_reads(phase: u32, index: u32) -> Vec<Event> {
    let mut events = vec![
        Event::Read(IMAGE + 0x2100c, 0x78c0),
        Event::Read(HEAD, 0x78c7),
    ];
    for &item in active(phase) {
        let node = NODE + item * 0x100;
        let owner = OWNER + item * 0x100;
        events.push(Event::Read(node + 8, 0x78d1));
        events.push(Event::Read(owner + 4, 0x78d4));
        if item == index {
            events.push(Event::Read(node + 8, 0x78e5));
            break;
        }
        events.push(Event::Read(node, 0x78d9));
    }
    events
}

#[test]
fn lookup_reads_forward_and_reloads_the_matching_owner() {
    for phase in 0..8 {
        for index in 0..4 {
            let mut memory = ring(phase);
            let before = memory.words.clone();
            let result = get_network_interface_78c0(&mut memory, IMAGE, index);
            let expected = if active(phase).contains(&index) {
                OWNER + index * 0x100
            } else {
                0
            };
            assert_eq!(result, expected, "phase {phase}, index {index}");
            assert_eq!(memory.events, expected_reads(phase, index));
            assert_eq!(memory.words, before);
        }
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), 24);
    let phase = u32::from_le_bytes(bytes[..4].try_into().unwrap());
    let index = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    assert!(phase < 8 && index < 4);
    let mut memory = ring(phase);
    let result = get_network_interface_78c0(&mut memory, IMAGE, index);
    let output = [
        result,
        memory.word(IMAGE + 0x21010),
        memory.word(HEAD),
        memory.word(HEAD + 4),
    ];
    for (i, word) in output.into_iter().enumerate() {
        bytes[8 + i * 4..12 + i * 4].copy_from_slice(&word.to_le_bytes());
    }
    0
}

#[test]
#[ignore = "requires GOG Net.dll and the standalone x86 fixture"]
fn lookup_matches_original_full() {
    let inputs: Vec<_> = (0..8)
        .flat_map(|phase| {
            (0..4).map(move |index| {
                let mut bytes = vec![0; 24];
                bytes[..4].copy_from_slice(&u32::to_le_bytes(phase));
                bytes[4..8].copy_from_slice(&u32::to_le_bytes(index));
                bytes
            })
        })
        .collect();
    let exe = std::env::var_os("FPARKAN_NET_OFFLINE_OWNER_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(
                "../../target/oracle/layer1/render-vtable/s7m34-registration/net-offline-owner.exe",
            )
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command.arg(Path::new(&root).join("Net.dll")).arg("--stdio");
    for (i, (mut input, (eax, expected))) in inputs
        .iter()
        .cloned()
        .zip(crate::oracle::standalone_results(command, 8, 16, &inputs))
        .enumerate()
    {
        assert_eq!(run(&mut input), eax, "case {i} return");
        assert_eq!(input, expected, "case {i} memory");
    }
}

mod owner {
    use super::*;

    const OWNER_BLOCK: u32 = 0x100000;
    const NESTED_BLOCK: u32 = 0x200000;
    const NODE_BLOCK: u32 = 0x300000;
    const NESTED: u32 = 0x60000;

    fn owner_address(index: u32) -> u32 {
        OWNER_BLOCK + index * 0x10000
    }
    fn nested_address(index: u32) -> u32 {
        NESTED_BLOCK + index * 0x1000
    }
    fn node_address(index: u32) -> u32 {
        NODE_BLOCK + index * 0x100
    }

    fn create(memory: &mut Memory, index: u32) -> u32 {
        memory.allocations.extend([
            (0x3a44, owner_address(index)),
            (0x118, nested_address(index)),
            (0x0c, node_address(index)),
        ]);
        let result = create_network_instance_7820(memory, IMAGE, 0, index).unwrap();
        assert_eq!(result, owner_address(index));
        assert!(memory.allocations.is_empty());
        verify(memory, index);
        result
    }

    fn fresh() -> Memory {
        let mut memory = Memory::default();
        for (offset, value) in [
            (0x21008, 0xaabb_ccdd),
            (0x2100c, 0),
            (0x21010, 0),
            (0xe6d8 + 0x54, IMAGE + 0x4eb0),
            (0xe6d8 + 0x68, IMAGE + 0x6d20),
            (0xe6d8 + 0x70, IMAGE + 0x5a20),
        ] {
            memory.words.insert(IMAGE + offset, value);
        }
        for offset in [0xe7f8, 0xe7fc, 0xe800, 0xe804] {
            memory.words.insert(IMAGE + offset, 0);
        }
        memory.allocations.push_back((0xc, HEAD));
        assert_eq!(initialize_48f0(&mut memory, IMAGE, 0x1100_0000), HEAD);
        memory
    }

    fn configure(memory: &mut Memory, index: u32) -> u32 {
        let owner = create(memory, index);
        assert_eq!(setup_network_4ad0(memory, owner, [0; 4], 0), owner + 0x10);
        let mut object = [0u8; 0x3a44];
        for (i, word) in object.chunks_exact_mut(4).enumerate() {
            word.copy_from_slice(&memory.word(owner + i as u32 * 4).to_le_bytes());
        }
        crate::net::session_mode(&object)
    }

    fn count(memory: &Memory) -> u32 {
        memory.word(IMAGE + 0x21010)
    }

    fn normalize(memory: &Memory, node: u32) -> u32 {
        if node == HEAD {
            return HEAD;
        }
        for index in 0..3 {
            if node == node_address(index) {
                assert!(memory.live.contains_key(&node));
                return NODE + index * 0x100;
            }
        }
        panic!("unknown node {node:#x}");
    }

    fn release(memory: &mut Memory, index: u32) -> u32 {
        release_network_4d90(memory, IMAGE, owner_address(index)).unwrap()
    }

    fn cleanup(phase: u32, index: u32) -> [u32; 16] {
        assert!(phase < 4 && index < 3);
        let mut reply = [0; 16];
        for cycle in 0..2 {
            let mut memory = fresh();
            for i in 0..phase {
                assert_eq!(configure(&mut memory, i), u32::MAX);
            }
            let mut present = [false; 3];
            present[..phase as usize].fill(true);
            if index < phase {
                let result = release(&mut memory, index);
                assert_eq!(result, 0);
                present[index as usize] = false;
                if cycle == 0 {
                    reply[0] = 1;
                    reply[1] = result;
                }
            }
            let remaining = present.iter().filter(|&&value| value).count() as u32;
            assert_eq!(count(&memory), remaining);
            if cycle == 0 {
                reply[2] = remaining;
                reply[3] = normalize(&memory, memory.word(HEAD));
                reply[4] = normalize(&memory, memory.word(HEAD + 4));
                reply[5] = present
                    .iter()
                    .enumerate()
                    .fold(0, |mask, (i, &on)| mask | (u32::from(on) << i));
                reply[6] = if phase == 0 { 0 } else { u32::MAX };
            }
            for i in 0..3 {
                if present[i as usize] {
                    assert_eq!(release(&mut memory, i), 0);
                }
            }
            if cycle == 0 {
                assert_eq!(count(&memory), 0);
                reply[7] = count(&memory);
                reply[8] = normalize(&memory, memory.word(HEAD));
                reply[9] = normalize(&memory, memory.word(HEAD + 4));
                reply[10] = configure(&mut memory, index);
                reply[11] = release(&mut memory, index);
                reply[12] = count(&memory);
                reply[13] = normalize(&memory, memory.word(HEAD));
                reply[14] = normalize(&memory, memory.word(HEAD + 4));
            }
            destroy_network_globals_4930(&mut memory, IMAGE);
            assert_eq!(memory.word(IMAGE + 0x2100c), 0);
            assert_eq!(count(&memory), 0);
            assert!(memory.live.is_empty());
        }
        reply[15] = 1;
        reply
    }

    #[test]
    fn cleanup_lifecycle_reuses_and_detaches_the_list() {
        for phase in 0..4 {
            for index in 0..3 {
                let reply = cleanup(phase, index);
                assert_eq!(reply[0], u32::from(index < phase));
                assert_eq!(reply[2], phase - u32::from(index < phase));
                assert_eq!(&reply[7..10], &[0, HEAD, HEAD]);
                assert_eq!(&reply[10..16], &[u32::MAX, 0, 0, HEAD, HEAD, 1]);
            }
        }
    }

    #[test]
    fn release_unlinks_and_frees_in_native_order() {
        let mut memory = fresh();
        for index in 0..3 {
            assert_eq!(configure(&mut memory, index), u32::MAX);
        }
        let owner = owner_address(1);
        let head = nested_address(1);
        let first = 0x500000;
        let second = 0x501000;
        memory.allocations.extend([(0xc, first), (0xc, second)]);
        assert_eq!(memory.allocate(0xc, 0), first);
        assert_eq!(memory.allocate(0xc, 0), second);
        for (address, value) in [
            (head, first),
            (head + 4, second),
            (first, second),
            (first + 4, head),
            (second, head),
            (second + 4, first),
            (owner + 0x3850, 2),
        ] {
            memory.words.insert(address, value);
        }
        memory.events.clear();
        assert_eq!(release(&mut memory, 1), 0);
        let mutations: Vec<_> = memory
            .events
            .iter()
            .filter(|event| matches!(event, Event::Write(..) | Event::Byte(..) | Event::Free(..)))
            .cloned()
            .collect();
        assert_eq!(
            mutations,
            [
                Event::Write(head, second, 0x4f86),
                Event::Write(second + 4, head, 0x4f8d),
                Event::Free(first, 0x4f90),
                Event::Write(owner + 0x3850, 1, 0x4fa1),
                Event::Write(head, head, 0x4f86),
                Event::Write(head + 4, head, 0x4f8d),
                Event::Free(second, 0x4f90),
                Event::Write(owner + 0x3850, 0, 0x4fa1),
                Event::Write(owner + 0x3854, 0, 0x4fab),
                Event::Byte(owner + 0x3844, 0, 0x720a),
                Event::Write(owner + 0x383c, 0, 0x7210),
                Event::Write(owner + 0x3840, u32::MAX, 0x7216),
                Event::Byte(owner + 0x21, 0, 0x4dcc),
                Event::Write(node_address(0), node_address(2), 0x4e01),
                Event::Write(node_address(2) + 4, node_address(0), 0x4e08),
                Event::Free(node_address(1), 0x4e0b),
                Event::Write(IMAGE + 0x21010, 2, 0x4e19),
                Event::Write(owner, IMAGE + 0xe6d8, 0x4e45),
                Event::Free(head, 0x4e8b),
                Event::Write(owner + 0x384c, 0, 0x4e95),
                Event::Write(owner + 0x3850, 0, 0x4e9b),
                Event::Free(owner, 0x4e26),
            ]
        );
        assert_eq!(count(&memory), 2);
        assert!(!memory.live.contains_key(&owner));
        assert!(!memory.live.contains_key(&head));
        assert_eq!(memory.word(node_address(0)), node_address(2));
        assert_eq!(memory.word(node_address(2) + 4), node_address(0));
        assert_eq!(release(&mut memory, 0), 0);
        assert_eq!(release(&mut memory, 2), 0);
        destroy_network_globals_4930(&mut memory, IMAGE);
        assert!(memory.live.is_empty());
    }

    #[test]
    fn empty_detach_and_unregistered_owner_have_distinct_paths() {
        let mut memory = fresh();
        memory.events.clear();
        destroy_network_globals_4930(&mut memory, IMAGE);
        assert_eq!(
            memory.events,
            [
                Event::Read(IMAGE + 0x2100c, 0x4932),
                Event::Read(HEAD, 0x4938),
                Event::Free(HEAD, 0x4972),
                Event::Write(IMAGE + 0x2100c, 0, 0x497c),
                Event::Write(IMAGE + 0x21010, 0, 0x4981),
            ]
        );
        for registered in [false, true] {
            let mut memory = fresh();
            if registered {
                configure(&mut memory, 0);
            }
            memory
                .allocations
                .extend([(0x3a44, owner_address(2)), (0x118, nested_address(2))]);
            let owner = memory.allocate(0x3a44, 0);
            assert_eq!(
                construct_network_4990(&mut memory, IMAGE, owner, 0, 2),
                Ok(owner)
            );
            memory.events.clear();
            assert_eq!(release_network_4d90(&mut memory, IMAGE, owner), Ok(0));
            assert!(memory.events.contains(&Event::Free(
                owner,
                if registered { 0x4def } else { 0x4e26 }
            )));
            assert_eq!(count(&memory), u32::from(registered));
            if registered {
                release(&mut memory, 0);
            }
            destroy_network_globals_4930(&mut memory, IMAGE);
            assert!(memory.live.is_empty());
        }
    }

    #[test]
    fn detach_frees_nodes_but_preserves_their_owners() {
        let mut memory = fresh();
        for index in 0..3 {
            configure(&mut memory, index);
        }
        memory.events.clear();
        destroy_network_globals_4930(&mut memory, IMAGE);
        let frees: Vec<_> = memory
            .events
            .iter()
            .filter_map(|event| match *event {
                Event::Free(address, rva) => Some((address, rva)),
                _ => None,
            })
            .collect();
        assert_eq!(
            frees,
            [
                (node_address(0), 0x4952),
                (node_address(1), 0x4952),
                (node_address(2), 0x4952),
                (HEAD, 0x4972),
            ]
        );
        let counts: Vec<_> = memory
            .events
            .iter()
            .filter_map(|event| match *event {
                Event::Write(address, value, rva) if address == IMAGE + 0x21010 => {
                    Some((value, rva))
                }
                _ => None,
            })
            .collect();
        assert_eq!(counts, [(2, 0x4963), (1, 0x4963), (0, 0x4963), (0, 0x4981)]);
        assert!(memory
            .events
            .contains(&Event::Read(IMAGE + 0x2100c, 0x496b)));
        assert_eq!(memory.live.len(), 6);
        for index in 0..3 {
            assert!(memory.live.contains_key(&owner_address(index)));
            assert!(memory.live.contains_key(&nested_address(index)));
            assert_eq!(
                memory.word(owner_address(index) + 0x384c),
                nested_address(index)
            );
        }
        assert_eq!(memory.word(IMAGE + 0x2100c), 0);
        assert_eq!(count(&memory), 0);
    }

    #[test]
    fn offline_guards_stop_at_the_native_network_boundary() {
        let owner = owner_address(0);
        for (flags, player, result, changed) in [
            (0, 0, Ok(()), false),
            (0x100, u32::MAX, Ok(()), false),
            (0x10100, 0, Ok(()), false),
            (0x100, 0, Err(0x5a51), true),
        ] {
            let mut memory = Memory::default();
            memory.words.insert(owner + 0x20, flags);
            memory.words.insert(owner + 0x3840, player);
            assert_eq!(service_messages_5a20(&mut memory, owner), result);
            assert_eq!(
                memory.word(owner + 0x20),
                flags | if changed { 0x10000 } else { 0 }
            );
        }
        let mut memory = fresh();
        configure(&mut memory, 0);
        memory.events.clear();
        let mut first = Some(11);
        let mut second = Some(22);
        assert_eq!(
            query_message_queue_6d20(
                &mut memory,
                IMAGE,
                owner,
                1,
                QueueOutputs::Locals {
                    first: &mut first,
                    second: &mut second
                },
                0xaabb_ccdd
            ),
            Ok(0xaabb_cc00)
        );
        assert_eq!((first, second), (Some(11), Some(22)));
        assert_eq!(memory.events, [Event::Read(owner + 0x3858, 0x6d24)]);

        memory.words.insert(owner + 0x3858, 0);
        let mut first = None;
        let mut second = None;
        assert_eq!(
            query_message_queue_6d20(
                &mut memory,
                IMAGE,
                owner,
                1,
                QueueOutputs::Locals {
                    first: &mut first,
                    second: &mut second
                },
                0
            ),
            Err(0x6d58)
        );
        assert_eq!((first, second), (Some(0), Some(0)));
        assert_eq!(stop_network_4eb0(&mut memory, IMAGE, owner), Err(0x6d58));
        memory.words.insert(owner + 0x3858, u32::MAX);
        memory.words.insert(owner + 0x39ec, 1);
        assert_eq!(stop_network_4eb0(&mut memory, IMAGE, owner), Err(0x4ec7));
        memory.words.insert(owner + 0x39ec, 0);
        memory.words.insert(owner + 0x3960, 1);
        memory.words.insert(IMAGE + 0xe6d8 + 0x58, IMAGE + 0x6580);
        assert_eq!(stop_network_4eb0(&mut memory, IMAGE, owner), Err(0x4f1f));
        memory.words.insert(owner + 0x3960, 0);
        memory.words.insert(owner, 0);
        assert_eq!(release_network_4d90(&mut memory, IMAGE, owner), Err(0x4d95));
        memory.words.insert(owner, IMAGE + 0xe6d8);
        memory.words.insert(IMAGE + 0xe6d8 + 0x70, 0);
        assert_eq!(release_network_4d90(&mut memory, IMAGE, owner), Err(0x4eba));
        memory.words.insert(IMAGE + 0xe6d8 + 0x70, IMAGE + 0x5a20);
        memory.words.insert(owner + 0x39e8, 1);
        assert_eq!(release_network_4d90(&mut memory, IMAGE, owner), Err(0x4dbc));
        assert!(memory.live.contains_key(&owner));
    }

    fn cleanup_packet(bytes: &mut [u8]) -> u32 {
        assert_eq!(bytes.len(), 72);
        let phase = u32::from_le_bytes(bytes[..4].try_into().unwrap());
        let index = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        for (i, value) in cleanup(phase, index).into_iter().enumerate() {
            bytes[8 + i * 4..12 + i * 4].copy_from_slice(&value.to_le_bytes());
        }
        0
    }

    #[test]
    #[ignore = "requires GOG Net.dll and the standalone x86 fixture"]
    fn cleanup_matches_original_full() {
        let inputs: Vec<_> = (0..4u32)
            .flat_map(|phase| {
                (0..3u32).map(move |index| {
                    let mut bytes = vec![0; 72];
                    bytes[..4].copy_from_slice(&phase.to_le_bytes());
                    bytes[4..8].copy_from_slice(&index.to_le_bytes());
                    bytes
                })
            })
            .collect();
        let exe = std::env::var_os("FPARKAN_NET_OFFLINE_OWNER_ORACLE").unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/layer1/render-vtable/s7m34-registration/net-offline-owner.exe")
                .into_os_string()
        });
        let root = std::env::var_os("FPARKAN_GOG_ROOT").unwrap_or_else(|| {
            PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string()
        });
        let mut command = Command::new(exe);
        command
            .arg(Path::new(&root).join("Net.dll"))
            .arg("--cleanup-stdio");
        for (i, (mut input, (eax, expected))) in inputs
            .iter()
            .cloned()
            .zip(crate::oracle::standalone_results(command, 8, 64, &inputs))
            .enumerate()
        {
            assert_eq!(cleanup_packet(&mut input), eax, "case {i} return");
            assert_eq!(input, expected, "case {i} memory");
        }
    }

    fn verify(memory: &Memory, index: u32) {
        let owner = owner_address(index);
        let nested = nested_address(index);
        let mut expected = vec![0xa5; 0x3a44];
        let mut set = |offset: usize, value: u32| {
            expected[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        };
        for (offset, value) in [
            (0, IMAGE + 0xe6d8),
            (4, index),
            (8, 0),
            (0x10, 0),
            (0x14, 0),
            (0x18, 0),
            (0x1c, 0),
            (0x383c, 0),
            (0x3840, u32::MAX),
            (0x384c, nested),
            (0x3850, 0),
            (0x3854, 0),
            (0x3858, u32::MAX),
            (0x385c, 8),
            (0x3964, 0),
            (0x39e8, 0),
            (0x39ec, 0),
            (0x39f0, 60000),
        ] {
            set(offset, value);
        }
        for row in 0..10 {
            let start = 0x28 + row * 0x59c;
            for offset in [
                start - 4,
                start,
                start + 4,
                start + 8,
                start + 0xc,
                start + 0x10,
                start + 0x590,
                start + 0x594,
            ] {
                set(offset, 0);
            }
        }
        for offset in [
            0xc, 0x20, 0x21, 0x3844, 0x3848, 0x3860, 0x3960, 0x3968, 0x39a8,
        ] {
            expected[offset] = 0;
        }
        expected[0x22] = 1;
        for (i, bytes) in expected.chunks_exact(4).enumerate() {
            assert_eq!(
                memory.word(owner + i as u32 * 4),
                u32::from_le_bytes(bytes.try_into().unwrap()),
                "owner {index}, offset {:#x}",
                i * 4
            );
        }
        assert_eq!(memory.word(nested), nested);
        assert_eq!(memory.word(nested + 4), nested);
        for offset in (8..0x118).step_by(4) {
            assert_eq!(memory.word(nested + offset), 0xa5a5_a5a5);
        }
        for base in [owner, nested, node_address(index)] {
            assert_eq!(memory.word(base - 4), 0x1234_5678);
        }
        assert_eq!(memory.word(owner + 0x3a44), 0x8765_4321);
        assert_eq!(memory.word(nested + 0x118), 0x8765_4321);
        assert_eq!(memory.word(node_address(index) + 0xc), 0x8765_4321);
    }

    fn normalized_node(node: u32) -> u32 {
        if node == HEAD {
            return HEAD;
        }
        for i in 0..3 {
            if node == node_address(i) {
                return NODE + i * 0x100;
            }
        }
        panic!("unknown node {node:#x}");
    }

    fn run(bytes: &mut [u8]) -> u32 {
        assert_eq!(bytes.len(), 76);
        let phase = u32::from_le_bytes(bytes[..4].try_into().unwrap());
        let index = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        assert!(phase < 4 && index < 3);
        let mut memory = ring(0);
        for rva in [0xe7f8, 0xe7fc, 0xe800, 0xe804] {
            memory.words.insert(IMAGE + rva, 0);
        }
        for i in 0..phase {
            create(&mut memory, i);
        }
        let created = if index < phase {
            0
        } else {
            create(&mut memory, index)
        };
        if index < phase {
            let before = memory.words.clone();
            assert_eq!(
                create_network_instance_7820(&mut memory, IMAGE, 0, index),
                Ok(0)
            );
            assert_eq!(memory.words, before);
        }
        let mut reply = [0u32; 17];
        if created != 0 {
            let first = setup_network_4ad0(&mut memory, created, [0; 4], 0x1234_5678);
            assert_eq!(first, created + 0x10);
            let configured = memory.words.clone();
            let repeated = setup_network_4ad0(
                &mut memory,
                created,
                [0x8877_6655, 0x4433_2211, 0xcafe_f00d, 0x0102_0304],
                0xa5a5_5a5a,
            );
            assert_eq!(memory.words, configured);
            assert_eq!(repeated, 0xa5a5_5a01);
            reply[0] = OWNER + index * 0x100;
            reply[5] = memory.word(created);
            reply[6] = memory.word(created + 4);
            reply[7] = memory.word(created + 8);
            assert_eq!(memory.word(created + 0x384c), nested_address(index));
            reply[8] = NESTED + index * 0x100;
            reply[9] = OWNER + index * 0x100 + (first - created);
            reply[10] = repeated;
            reply[11] = memory.word(created + 0x3858);
            reply[12] = memory.word(created + 0xc) & 0xff;
            for i in 0..4 {
                reply[13 + i] = memory.word(created + 0x10 + i as u32 * 4);
            }
        }
        let before_duplicate = memory.words.clone();
        memory.events.clear();
        reply[1] = create_network_instance_7820(&mut memory, IMAGE, 1, index).unwrap();
        assert_eq!(reply[1], 0);
        assert_eq!(memory.words, before_duplicate);
        assert!(memory
            .events
            .iter()
            .all(|event| matches!(event, Event::Read(..))));
        reply[2] = memory.word(IMAGE + 0x21010);
        reply[3] = normalized_node(memory.word(HEAD));
        reply[4] = normalized_node(memory.word(HEAD + 4));
        for (i, value) in reply.into_iter().enumerate() {
            bytes[8 + i * 4..12 + i * 4].copy_from_slice(&value.to_le_bytes());
        }
        0
    }

    #[test]
    fn construct_create_and_setup_offline() {
        for phase in 0..4u32 {
            for index in 0..3u32 {
                let mut bytes = vec![0; 76];
                bytes[..4].copy_from_slice(&phase.to_le_bytes());
                bytes[4..8].copy_from_slice(&index.to_le_bytes());
                run(&mut bytes);
                let word =
                    |i: usize| u32::from_le_bytes(bytes[8 + i * 4..12 + i * 4].try_into().unwrap());
                assert_eq!(word(1), 0);
                assert_eq!(word(2), phase + u32::from(index >= phase));
                if index >= phase {
                    assert_eq!(word(0), OWNER + index * 0x100);
                    assert_eq!(word(5), IMAGE + 0xe6d8);
                    assert_eq!(word(9), OWNER + index * 0x100 + 0x10);
                    assert_eq!(word(10), 0xa5a5_5a01);
                    assert_eq!(word(11), u32::MAX);
                } else {
                    assert_eq!(word(0), 0);
                }
            }
        }
    }

    #[test]
    #[ignore = "requires GOG Net.dll and the standalone x86 fixture"]
    fn owner_matches_original_full() {
        let inputs: Vec<_> = (0..4u32)
            .flat_map(|phase| {
                (0..3u32).map(move |index| {
                    let mut bytes = vec![0; 76];
                    bytes[..4].copy_from_slice(&phase.to_le_bytes());
                    bytes[4..8].copy_from_slice(&index.to_le_bytes());
                    bytes
                })
            })
            .collect();
        let exe = std::env::var_os("FPARKAN_NET_OFFLINE_OWNER_ORACLE").unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/layer1/render-vtable/s7m34-registration/net-offline-owner.exe")
                .into_os_string()
        });
        let root = std::env::var_os("FPARKAN_GOG_ROOT").unwrap_or_else(|| {
            PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string()
        });
        let mut command = Command::new(exe);
        command
            .arg(Path::new(&root).join("Net.dll"))
            .arg("--owner-stdio");
        for (i, (mut input, (eax, expected))) in inputs
            .iter()
            .cloned()
            .zip(crate::oracle::standalone_results(command, 8, 68, &inputs))
            .enumerate()
        {
            assert_eq!(run(&mut input), eax, "case {i} return");
            assert_eq!(input, expected, "case {i} memory");
        }
    }
}
