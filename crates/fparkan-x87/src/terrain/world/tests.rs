use super::*;
use std::cell::RefCell;

mod native;

const IMAGE: u32 = 0x1000_0000;
const SLOT: u32 = IMAGE + 0x71a80;
const FLAG: u32 = SLOT + 4;
const OWNER: u32 = 0x20008;
const STORAGE: u32 = 0x30008;
const OLD: u32 = 0x1234_5678;
const QUEUE: u32 = 0x8765_4321;

#[test]
fn scalar_slots_preserve_addresses_and_aliases() {
    const IO: u32 = 0x40000;
    for target in [IO, OWNER + 0x10, OWNER + 0xc] {
        let mut heap = guarded();
        heap.blocks.insert(IO, vec![0xdead_beef; 3]);
        let mut expected = heap.clone();
        expected.set_word(target, OWNER + 0xc, 0);
        assert_eq!(
            world_scalar_address_17ac0(&mut heap, OWNER, target),
            OWNER + 0xc
        );
        assert_eq!(heap, expected);

        let value = expected.word(target, 0);
        expected.set_word(OWNER + 0xc, value, 0);
        assert_eq!(set_world_scalar_17ad0(&mut heap, OWNER, target), target);
        assert_eq!(heap, expected);
    }
}

#[test]
fn scalar_slots_allow_unaligned_input_and_output() {
    const IO: u32 = 0x40000;
    let mut heap = guarded();
    heap.blocks
        .insert(IO, vec![0x1234_5678, 0x90ab_cdef, 0x1122_3344]);
    assert_eq!(
        world_scalar_address_17ac0(&mut heap, OWNER, IO + 1),
        OWNER + 0xc
    );
    assert_eq!(&heap.bytes(IO, 0)[1..5], &(OWNER + 0xc).to_le_bytes());
    let expected = u32::from_le_bytes(heap.bytes(IO, 0)[2..6].try_into().unwrap());
    assert_eq!(set_world_scalar_17ad0(&mut heap, OWNER, IO + 2), IO + 2);
    assert_eq!(heap.word(OWNER + 0xc, 0), expected);
}

fn guarded() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(SLOT - 8, vec![0xa55a_c33c; 8]);
    heap.blocks.insert(OWNER - 8, vec![0xa55a_c33c; 0xa0 / 4]);
    heap.blocks.insert(STORAGE - 8, vec![0x5555_aaaa; 0xd0 / 4]);
    heap.set_word(SLOT, OLD, 0);
    heap.set_word(FLAG, 0, 0);
    heap
}

fn expect_records(heap: &mut Heap) {
    heap.set_word(OWNER, IMAGE + 0x6465c, 0);
    for index in 0..3 {
        let entry = OWNER + 0x1c + index * 0x14;
        for (offset, value) in [
            (0, 0),
            (4, 0xffff_fffe),
            (8, u32::MAX),
            (0xc, u32::MAX),
            (0x10, u32::MAX),
        ] {
            heap.set_word(entry + offset, value, 0);
        }
    }
}

fn expect_before_queue(heap: &mut Heap, storage: u32) {
    expect_records(heap);
    heap.set_word(OWNER + 0x88, storage, 0);
    heap.set_word(OWNER + 0x90, 0x32, 0);
    heap.set_word(OWNER + 0x8c, 0, 0);
    heap.set_word(OWNER, IMAGE + 0x64628, 0);
    heap.set_word(OWNER + 4, 0, 0);
}

#[test]
fn copy_follows_forward_dword_overlap_and_preserves_guards() {
    const BASE: u32 = 0x40000;
    const INTERFACE: u32 = BASE + 8;
    let source = INTERFACE + 0x7a48;
    for delta in [-7, -4, -1, 0, 1, 4, 7, 0x100] {
        for selector in [0, 1, u32::MAX] {
            let mut heap = Heap::default();
            let words: Vec<u32> = (0..0x7c00 / 4)
                .map(|i| (i as u32).wrapping_mul(0x9e37_79b9) ^ 0xa55a_c33c)
                .collect();
            let mut bytes: Vec<u8> = words.iter().flat_map(|v| v.to_le_bytes()).collect();
            heap.blocks.insert(BASE, words);
            let destination = (i64::from(source) + i64::from(delta)) as u32;
            let from = (source - BASE) as usize;
            let to = (destination - BASE) as usize;
            for i in 0..24 {
                bytes.copy_within(from + i * 4..from + i * 4 + 4, to + i * 4);
            }
            let mut expected = heap.clone();
            for (word, chunk) in expected
                .blocks
                .get_mut(&BASE)
                .unwrap()
                .iter_mut()
                .zip(bytes.chunks_exact(4))
            {
                *word = u32::from_le_bytes(chunk.try_into().unwrap());
            }
            assert_eq!(
                copy_world_data_11240(&mut heap, INTERFACE, selector, destination),
                INTERFACE
            );
            assert_eq!(heap, expected);
        }
    }
}

#[test]
fn copy_from_the_land_owner_handoff() {
    const LAND: u32 = 0x40008;
    const OUTPUT: u32 = 0x50008;
    let mut heap = Heap::default();
    heap.blocks.insert(LAND - 8, vec![0x1111_1111; 0x7c00 / 4]);
    heap.blocks.insert(OUTPUT - 8, vec![0xaaaa_5555; 0x70 / 4]);
    for i in 0..24 {
        heap.set_word(LAND + 0x7b80 + i * 4, 0xdead_0000 + i, 0);
    }
    let mut expected = heap.clone();
    for i in 0..24 {
        expected.set_word(OUTPUT + i * 4, 0xdead_0000 + i, 0);
    }
    let interface = LAND + 0x138;
    assert_eq!(
        copy_world_data_11240(&mut heap, interface, 0x1234, OUTPUT),
        interface
    );
    assert_eq!(heap, expected);
}

#[test]
fn get_world_initializes_and_publishes_in_call_order() {
    for storage in [0, STORAGE] {
        let mut heap = guarded();
        let initial = heap.clone();
        let mut records = initial.clone();
        expect_records(&mut records);
        let mut before_queue = initial.clone();
        expect_before_queue(&mut before_queue, storage);
        let mut expected = before_queue.clone();
        expected.set_word(OWNER + 8, QUEUE, 0);
        expected.set_word(OWNER + 0xc, 0x4120_0000, 0);
        expected.set_word(SLOT, OWNER, 0);
        expected.set_word(FLAG, 1, 0);
        let events = RefCell::new(Vec::new());
        let result = get_world_166a0(
            &mut heap,
            IMAGE,
            |heap, size, rva| {
                events.borrow_mut().push((size, rva));
                match size {
                    0x94 => {
                        assert_eq!(heap, &initial);
                        OWNER
                    }
                    0xc8 => {
                        assert_eq!(heap, &records);
                        storage
                    }
                    _ => panic!("unexpected allocation"),
                }
            },
            |heap| {
                events.borrow_mut().push((0, 0x16728));
                assert_eq!(heap, &before_queue);
                QUEUE
            },
        );
        assert_eq!(result, OWNER);
        assert_eq!(
            *events.borrow(),
            [(0x94, 0x166b5), (0xc8, 0x166f9), (0, 0x16728)]
        );
        assert_eq!(heap, expected);
        let published = heap.clone();
        assert_eq!(
            get_world_166a0(
                &mut heap,
                IMAGE,
                |_, _, _| panic!("cached allocation"),
                |_| panic!("cached queue")
            ),
            OWNER
        );
        assert_eq!(heap, published);
    }
}

#[test]
fn failed_and_cached_null_worlds_do_not_retry() {
    let mut heap = guarded();
    let mut expected = heap.clone();
    expected.set_word(FLAG, 1, 0);
    expected.set_word(SLOT, 0, 0);
    let mut calls = 0;
    assert_eq!(
        get_world_166a0(
            &mut heap,
            IMAGE,
            |_, size, rva| {
                assert_eq!((size, rva), (0x94, 0x166b5));
                calls += 1;
                0
            },
            |_| panic!("failed queue")
        ),
        0
    );
    assert_eq!(calls, 1);
    assert_eq!(heap, expected);
    assert_eq!(
        get_world_166a0(
            &mut heap,
            IMAGE,
            |_, _, _| panic!("cached allocation"),
            |_| panic!("cached queue")
        ),
        0
    );
    assert_eq!(heap, expected);
    heap.set_word(FLAG, 0x8000_0000, 0);
    heap.set_word(SLOT, OLD, 0);
    let before = heap.clone();
    assert_eq!(
        get_world_166a0(
            &mut heap,
            IMAGE,
            |_, _, _| panic!("cached allocation"),
            |_| panic!("cached queue")
        ),
        OLD
    );
    assert_eq!(heap, before);
}

#[test]
fn callbacks_can_change_memory_before_later_stores() {
    let mut heap = guarded();
    let result = get_world_166a0(
        &mut heap,
        IMAGE,
        |heap, size, _| {
            if size == 0x94 {
                heap.set_word(SLOT, 0x1111, 0);
                OWNER
            } else {
                heap.set_word(OWNER + 0x88, 0x2222, 0);
                STORAGE
            }
        },
        |heap| {
            assert_eq!(heap.word(SLOT, 0), 0x1111);
            assert_eq!(heap.word(OWNER + 0x88, 0), STORAGE);
            heap.set_word(OWNER + 4, 0x3333, 0);
            heap.set_word(FLAG, 0x4444, 0);
            QUEUE
        },
    );
    assert_eq!(result, OWNER);
    assert_eq!(heap.word(OWNER + 4, 0), 0x3333);
    assert_eq!(heap.word(SLOT, 0), OWNER);
    assert_eq!(heap.word(FLAG, 0), 1);
}

#[test]
fn destruction_preserves_owned_field_and_reinitializes() {
    for storage in [0, STORAGE] {
        let mut heap = guarded();
        heap.set_word(OWNER + 0x88, storage, 0);
        heap.set_word(SLOT, OWNER, 0);
        heap.set_word(FLAG, 1, 0);
        let mut expected = heap.clone();
        expected.set_word(OWNER, IMAGE + 0x64628, 0);
        let mut calls = Vec::new();
        let eax = destroy_world_16760(
            &mut heap,
            OWNER,
            IMAGE,
            0x1122_3344,
            |heap, address, rva| {
                assert_eq!(heap.word(OWNER + 0x88, 0), storage);
                calls.push((address, rva));
                0x5566_7788
            },
        );
        assert_eq!(
            eax,
            if storage == 0 {
                0x1122_3344
            } else {
                0x5566_7788
            }
        );
        assert_eq!(
            calls,
            if storage == 0 {
                vec![]
            } else {
                vec![(STORAGE, 0x16771)]
            }
        );
        assert_eq!(heap, expected);
        expected.set_word(FLAG, 0, 0);
        let mut calls = Vec::new();
        assert_eq!(
            release_world_167d0(
                &mut heap,
                OWNER,
                IMAGE,
                0x1122_3344,
                |heap, address, rva| {
                    assert_eq!(heap.word(FLAG, 0), 0);
                    assert_eq!(heap.word(SLOT, 0), OWNER);
                    assert_eq!(heap.word(OWNER + 0x88, 0), storage);
                    calls.push((address, rva));
                    0x5566_7788
                }
            ),
            0
        );
        let mut expected_calls = Vec::new();
        if storage != 0 {
            expected_calls.push((STORAGE, 0x16771));
        }
        expected_calls.push((OWNER, 0x167e7));
        assert_eq!(calls, expected_calls);
        assert_eq!(heap, expected);
        assert_eq!(
            get_world_166a0(
                &mut heap,
                IMAGE,
                |_, size, _| if size == 0x94 { OWNER } else { STORAGE },
                |_| QUEUE
            ),
            OWNER
        );
        assert_eq!(heap.word(FLAG, 0), 1);
        assert_eq!(heap.word(SLOT, 0), OWNER);
        assert_eq!(heap.word(OWNER + 0x88, 0), STORAGE);
    }
}

#[test]
fn null_release_clears_only_the_initialized_flag() {
    let mut heap = guarded();
    heap.set_word(FLAG, 1, 0);
    let mut expected = heap.clone();
    expected.set_word(FLAG, 0, 0);
    assert_eq!(
        release_world_167d0(&mut heap, 0, IMAGE, 0xdead_beef, |_, _, _| panic!(
            "null release"
        )),
        0
    );
    assert_eq!(heap, expected);
}
