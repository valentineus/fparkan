use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;
use crate::ngi32::sound::lifetime::SOUND_VTABLE;

const BASE: u32 = 0x3e100000;
const DEVICE: u32 = BASE + 0x200;
const LISTENER: u32 = BASE + 0x1000;
const HEAD: u32 = DEVICE + 0x6c;
const SELECTED: u32 = DEVICE + 0x58;

fn new_heap() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, vec![0; 0x10000 / 4]);
    heap.set_word(DEVICE, SOUND_VTABLE, 0);
    heap.set_word(DEVICE + 0x50, 0x12345678, 0);
    heap
}

fn fill_listener(heap: &mut Heap, first: u32) {
    for i in 0..32 {
        heap.set_word(LISTENER + i * 4, first + i, 0);
    }
}

fn check_create(words: &[u32], row: &str) {
    let [direct, a, b, initial_head, expected, head, listener @ ..] = words else {
        panic!("short create row: {row}");
    };
    assert_eq!(listener.len(), 30, "{row}");
    let mut heap = new_heap();
    heap.set_word(HEAD, *initial_head, 0);
    fill_listener(&mut heap, 0x99220901);
    let mut allocations = 0;
    let (eax, sentinel) = if *direct == 1 {
        (construct_d0e0(&mut heap, LISTENER, *a, *b), 0x99220901)
    } else {
        let eax = create_listener_c8c0(&mut heap, DEVICE, *a, *b, |heap, size, rva| {
            assert_eq!((size, rva), (0x78, 0xc8c2), "{row}");
            allocations += 1;
            fill_listener(heap, 0x66220109);
            LISTENER
        });
        (eax, 0x66220109)
    };
    assert_eq!((eax, heap.word(HEAD, 0)), (*expected, *head), "{row}");
    assert_eq!(allocations, 1 - direct, "{row}");
    assert_eq!(heap.word(DEVICE + 0x50, 0), 0x12345678, "{row}");
    for (i, expected) in listener.iter().enumerate() {
        assert_eq!(
            heap.word(LISTENER + i as u32 * 4, 0),
            *expected,
            "word {i}: {row}"
        );
    }
    assert_eq!(heap.word(LISTENER + 0x78, 0), sentinel + 30, "{row}");
    assert_eq!(heap.word(LISTENER + 0x7c, 0), sentinel + 31, "{row}");
}

fn check_release(words: &[u32], row: &str) {
    let [count, target, refs, flags, current, eax, freed, vt, refs_after, head_after, active_after, head_at_delete, active_at_delete, effect_calls, hresult, next @ ..] =
        words
    else {
        panic!("short release row: {row}");
    };
    assert_eq!(next.len(), *count as usize, "{row}");
    let this = LISTENER + 0x100 * target;
    let mut heap = new_heap();
    heap.set_word(HEAD, LISTENER, 0);
    heap.set_word(SELECTED, if *current == 0 { 0 } else { this }, 0);
    heap.set_word(DEVICE + 0x7c, 1, 0);
    let group = LISTENER + 0x700;
    let buffer = LISTENER + 0x800;
    let interface = LISTENER + 0x900;
    heap.set_word(DEVICE + 0x70, group, 0);
    heap.set_word(group + 0xc, 1, 0);
    heap.set_word(group + 0x14, buffer, 0);
    heap.set_word(group + 0x1c, 0, 0);
    heap.set_word(buffer, interface, 0);
    heap.set_word(interface, LISTENER + 0xa00, 0);
    for j in 0..*count {
        let address = LISTENER + 0x100 * j;
        heap.set_word(address, 0xaae13344, 0);
        heap.set_word(
            address + 0x4,
            if j == *target { *refs } else { 0xfffffffe },
            0,
        );
        heap.set_word(address + 0x8, if j == *target { *flags } else { 0x17 }, 0);
        heap.set_word(
            address + 0x74,
            if j + 1 < *count { address + 0x100 } else { 0 },
            0,
        );
    }
    let mut sound = Sound {
        singleton_3a580: DEVICE,
        ..Sound::default()
    };
    let mut globals = Globals {
        hresult: 0xabcd8113,
        driver_ptr: 0,
        draw: 0,
        device: 0,
        window: 0,
    };
    let mut commands = 0;
    let mut delete_calls = 0;
    let mut deleted_head = 0x55556666;
    let mut deleted_selected = 0x55556666;
    let result = release_d220(
        &mut heap,
        &mut sound,
        this,
        |heap, sound, device, selected| {
            assert_eq!((device, selected), (DEVICE, 0), "{row}");
            select_listener_ccd0(
                heap,
                sound,
                &mut globals,
                device,
                selected,
                |heap, _, object, level| {
                    assert_eq!(heap.word(this, 0), 0x10031728, "{row}");
                    assert_eq!(heap.word(SELECTED, 0), 0, "{row}");
                    assert_eq!(heap.word(HEAD, 0), LISTENER, "{row}");
                    assert_eq!((object, level), (interface, 0xffffd8f0), "{row}");
                    commands += 1;
                    0x81234456
                },
                |_, _, _, _, _| panic!("unexpected minimum-distance command: {row}"),
                |_, _, _| panic!("unexpected commit command: {row}"),
            )
        },
        |heap, address, rva| {
            assert_eq!(address, this, "{row}");
            assert_eq!(rva, if *target == 0 { 0xd25d } else { 0xd281 }, "{row}");
            assert_eq!(delete_calls, 0, "{row}");
            delete_calls += 1;
            assert_eq!(heap.word(this, 0), 0x10031728, "{row}");
            assert!(heap.word(this + 4, 0) as i32 <= 0, "{row}");
            deleted_head = heap.word(HEAD, 0);
            deleted_selected = heap.word(SELECTED, 0);
            let mut item = deleted_head;
            for _ in 0..*count {
                if item == 0 {
                    break;
                }
                assert_ne!(item, this, "{row}");
                item = heap.word(item + 0x74, 0);
            }
            assert_eq!(item, 0, "{row}");
        },
    );
    assert_eq!(heap.word(DEVICE + 0x50, 0), 0x12345678, "{row}");
    assert_eq!(heap.word(this + 0x8, 0), *flags, "{row}");
    assert_eq!(
        [
            result,
            delete_calls,
            heap.word(this, 0),
            heap.word(this + 0x4, 0),
            heap.word(HEAD, 0),
            heap.word(SELECTED, 0),
            deleted_head,
            deleted_selected,
            commands,
            globals.hresult
        ],
        [
            *eax,
            *freed,
            *vt,
            *refs_after,
            *head_after,
            *active_after,
            *head_at_delete,
            *active_at_delete,
            *effect_calls,
            *hresult
        ],
        "{row}"
    );
    for (j, expected) in next.iter().enumerate() {
        assert_eq!(
            heap.word(LISTENER + j as u32 * 0x100 + 0x74, 0),
            *expected,
            "next {j}: {row}"
        );
    }
}

fn check_fault(words: &[u32], row: &str) {
    let &[which, ip, access, address, allocations, head, vt] = words else {
        panic!("bad fault row: {row}");
    };
    assert_eq!(access, u32::from(which == 0), "{row}");
    let mut heap = new_heap();
    let other = LISTENER + 0x100;
    heap.set_word(HEAD, if which == 1 { 0 } else { other }, 0);
    heap.set_word(other + 0x74, 0, 0);
    heap.set_word(LISTENER + 4, 1, 0);
    heap.set_word(LISTENER + 8, 0, 0);
    let mut sound = Sound {
        singleton_3a580: if which == 3 { 0 } else { DEVICE },
        ..Sound::default()
    };
    let mut actual_allocations = 0;
    let panic = catch_unwind(AssertUnwindSafe(|| {
        if which == 0 {
            create_listener_c8c0(&mut heap, DEVICE, 2, 4, |heap, size, rva| {
                assert_eq!((size, rva), (0x78, 0xc8c2), "{row}");
                actual_allocations += 1;
                fill_listener(heap, 0x66220109);
                0
            })
        } else {
            release_d220(
                &mut heap,
                &mut sound,
                LISTENER,
                |_, _, _, _| panic!("unexpected select: {row}"),
                |_, _, _| panic!("unexpected delete: {row}"),
            )
        }
    }))
    .expect_err(row);
    assert_eq!(
        panic.downcast_ref::<String>().unwrap(),
        &format!("Ngi32.dll RVA {ip:#x}: access to unmapped address {address:#x}"),
        "{row}"
    );
    assert_eq!(
        (
            actual_allocations,
            heap.word(HEAD, 0),
            heap.word(LISTENER, 0)
        ),
        (allocations, head, vt),
        "{row}"
    );
}

fn check_list(input: &str, full: bool) {
    let mut counts = [0; 5];
    let mut total = None;
    for row in input.lines().filter(|row| !row.is_empty()) {
        let mut fields = row.split_whitespace();
        let kind = fields.next().unwrap();
        if kind == "OK" {
            total = Some(fields.next().unwrap().parse::<usize>().unwrap());
            assert_eq!(fields.next(), None);
            continue;
        }
        if kind == "Q" || kind == "U" {
            counts[if kind == "Q" { 3 } else { 4 }] += 1;
            continue;
        }
        let words: Vec<_> = fields
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        match kind {
            "C" => {
                counts[0] += 1;
                check_create(&words, row);
            }
            "L" => {
                counts[1] += 1;
                check_release(&words, row);
            }
            "F" => {
                counts[2] += 1;
                check_fault(&words, row);
            }
            _ => panic!("unknown list row: {row}"),
        }
    }
    if full {
        assert_eq!(counts, [96, 924, 4, 88, 64]);
        assert_eq!(total, Some(1176));
    } else {
        assert_eq!(counts, [8, 31, 4, 0, 0]);
    }
}

#[test]
fn listener_list_matches_original() {
    check_list(LIST_VECTORS, false);
}

#[test]
#[ignore = "requires the native s7m19-list.log table"]
fn listener_matches_original_full_list() {
    let path = std::env::var_os("FPARKAN_S7M19_LIST").expect("set FPARKAN_S7M19_LIST");
    check_list(&std::fs::read_to_string(path).unwrap(), true);
}

// Rows from s7m19-list.log, captured from the GOG Ngi32.dll.
const LIST_VECTORS: &str = r#"C 0 0 0 0 3e101000 3e101000 10031728 1 0 0 0 40 0 0 0 0 0 0 0 0 0 0 0 0 3f800000 3f800000 3f800000 0 0 3f000000 3fbf1aa0 3f000000 0 0 0 0
C 0 0 3e103000 ca78d40 3e101000 3e101000 10031728 1 0 3e103000 0 40 0 0 0 0 0 0 0 0 0 0 0 0 3f800000 3f800000 3f800000 0 0 3f000000 3fbf1aa0 3f000000 0 0 0 ca78d40
C 0 0 ffffffff 11111111 3e101000 3e101000 10031728 1 0 ffffffff 0 40 0 0 0 0 0 0 0 0 0 0 0 0 3f800000 3f800000 3f800000 0 0 3f000000 3fbf1aa0 3f000000 0 0 0 11111111
C 0 ffffffff a285d64 ca78d40 3e101000 3e101000 10031728 1 0 a285d64 ffffffff 40 0 0 0 0 0 0 0 0 0 0 0 0 3f800000 3f800000 3f800000 0 0 3f000000 3fbf1aa0 3f000000 0 0 0 ca78d40
C 0 1234aaaa ffffffff 11111111 3e101000 3e101000 10031728 1 0 ffffffff 1234aaaa 40 0 0 0 0 0 0 0 0 0 0 0 0 3f800000 3f800000 3f800000 0 0 3f000000 3fbf1aa0 3f000000 0 0 0 11111111
C 1 0 0 0 3e101000 0 10031728 1 0 0 0 40 0 0 0 0 0 0 0 0 0 0 0 0 3f800000 3f800000 3f800000 0 0 3f000000 3fbf1aa0 3f000000 0 0 0 0
C 1 1 3e103000 ca78d40 3e101000 ca78d40 10031728 1 0 3e103000 1 40 0 0 0 0 0 0 0 0 0 0 0 0 3f800000 3f800000 3f800000 0 0 3f000000 3fbf1aa0 3f000000 0 0 0 0
C 1 1234aaaa ffffffff 11111111 3e101000 11111111 10031728 1 0 ffffffff 1234aaaa 40 0 0 0 0 0 0 0 0 0 0 0 0 3f800000 3f800000 3f800000 0 0 3f000000 3fbf1aa0 3f000000 0 0 0 0
L 1 0 0 0 0 ffffffff 1 10031728 ffffffff 0 0 0 0 0 abcd8113 0
L 1 0 0 0 1 ffffffff 1 10031728 ffffffff 0 3e101000 0 3e101000 0 abcd8113 0
L 1 0 0 1 1 ffffffff 1 10031728 ffffffff 0 0 0 0 1 81234456 0
L 1 0 1 0 0 0 1 10031728 0 0 0 0 0 0 abcd8113 0
L 1 0 1 1 0 0 1 10031728 0 0 0 0 0 0 abcd8113 0
L 1 0 1 ffffffff 1 0 1 10031728 0 0 0 0 0 1 81234456 0
L 1 0 2 0 0 1 0 aae13344 1 3e101000 0 55556666 55556666 0 abcd8113 0
L 1 0 2 0 1 1 0 aae13344 1 3e101000 3e101000 55556666 55556666 0 abcd8113 0
L 1 0 ffffffff 0 1 fffffffe 1 10031728 fffffffe 0 3e101000 0 3e101000 0 abcd8113 0
L 2 0 1 1 1 0 1 10031728 0 3e101100 0 3e101100 0 1 81234456 3e101100 0
L 2 0 2 1 1 1 0 aae13344 1 3e101000 3e101000 55556666 55556666 0 abcd8113 3e101100 0
L 2 0 80000000 80000000 1 7fffffff 0 aae13344 7fffffff 3e101000 3e101000 55556666 55556666 0 abcd8113 3e101100 0
L 2 0 ffffffff 80000000 0 fffffffe 1 10031728 fffffffe 3e101100 0 3e101100 0 0 abcd8113 3e101100 0
L 2 1 0 100 1 ffffffff 1 10031728 ffffffff 3e101000 3e101100 3e101000 3e101100 0 abcd8113 0 0
L 2 1 1 1 1 0 1 10031728 0 3e101000 0 3e101000 0 1 81234456 0 0
L 2 1 7fffffff 2 1 7ffffffe 0 aae13344 7ffffffe 3e101000 3e101100 55556666 55556666 0 abcd8113 3e101100 0
L 3 0 2 80000000 0 1 0 aae13344 1 3e101000 0 55556666 55556666 0 abcd8113 3e101100 3e101200 0
L 3 1 0 0 1 ffffffff 1 10031728 ffffffff 3e101000 3e101100 3e101000 3e101100 0 abcd8113 3e101200 3e101200 0
L 3 1 80000001 0 0 80000000 1 10031728 80000000 3e101000 0 3e101000 0 0 abcd8113 3e101200 3e101200 0
L 3 2 2 100 1 1 0 aae13344 1 3e101000 3e101200 55556666 55556666 0 abcd8113 3e101100 3e101200 0
L 3 2 ffffffff 80000000 1 fffffffe 1 10031728 fffffffe 3e101000 3e101200 3e101000 3e101200 0 abcd8113 3e101100 0 0
L 5 1 2 100 1 1 0 aae13344 1 3e101000 3e101100 55556666 55556666 0 abcd8113 3e101100 3e101200 3e101300 3e101400 0
L 5 2 0 0 0 ffffffff 1 10031728 ffffffff 3e101000 0 3e101000 0 0 abcd8113 3e101100 3e101300 3e101300 3e101400 0
L 5 2 7fffffff 2 0 7ffffffe 0 aae13344 7ffffffe 3e101000 0 55556666 55556666 0 abcd8113 3e101100 3e101200 3e101300 3e101400 0
L 5 2 ffffffff 2 1 fffffffe 1 10031728 fffffffe 3e101000 3e101200 3e101000 3e101200 0 abcd8113 3e101100 3e101300 3e101300 3e101400 0
L 5 3 2 2 1 1 0 aae13344 1 3e101000 3e101300 55556666 55556666 0 abcd8113 3e101100 3e101200 3e101300 3e101400 0
L 5 3 7fffffff 2 0 7ffffffe 0 aae13344 7ffffffe 3e101000 0 55556666 55556666 0 abcd8113 3e101100 3e101200 3e101300 3e101400 0
L 5 3 ffffffff 1 1 fffffffe 1 10031728 fffffffe 3e101000 0 3e101000 0 1 81234456 3e101100 3e101200 3e101400 3e101400 0
L 5 4 1 0 0 0 1 10031728 0 3e101000 0 3e101000 0 0 abcd8113 3e101100 3e101200 3e101300 0 0
L 5 4 7fffffff 2 0 7ffffffe 0 aae13344 7ffffffe 3e101000 0 55556666 55556666 0 abcd8113 3e101100 3e101200 3e101300 3e101400 0
L 5 4 ffffffff ffffffff 1 fffffffe 1 10031728 fffffffe 3e101000 0 3e101000 0 1 81234456 3e101100 3e101200 3e101300 0 0
F 0 c8f8 1 74 1 3e101100 66220109
F 1 d26a 0 74 0 0 10031728
F 2 d273 0 74 0 3e101100 10031728
F 3 d24f 0 6c 0 3e101100 10031728
"#;
