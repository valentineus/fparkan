use super::*;

mod native;

const BASE: u32 = 0x10000;
const OBJECT: u32 = BASE + 8;
const IMAGE: u32 = 0x1000_0000;

fn guarded() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, vec![0xaaaa_5555; 0x40 / 4]);
    heap
}

#[test]
fn constructor_preserves_all_unwritten_bytes() {
    let mut heap = guarded();
    let mut expected = heap.clone();
    expected.set_word(OBJECT, IMAGE + 0x34684, 0);
    for offset in [4, 0xc, 0x10, 0x18, 0x1c, 0x20, 0x28] {
        expected.set_word(OBJECT + offset, 0, 0);
    }
    for offset in [0x14, 0x24, 0x25] {
        expected.set_byte(OBJECT + offset, 0, 0);
    }
    assert_eq!(construct_research_10480(&mut heap, OBJECT, IMAGE), OBJECT);
    assert_eq!(heap, expected);
    assert_eq!(heap.word(OBJECT + 8, 0), 0xaaaa_5555);
    assert_eq!(
        set_research_parent_10e30(&mut heap, OBJECT, 0x8765_4321),
        0x8765_4321
    );
    expected.set_word(OBJECT + 0x28, 0x8765_4321, 0);
    assert_eq!(heap, expected);

    let super_ai = 0x20000;
    heap.blocks.insert(super_ai, vec![0x7777_7777; 0x440 / 4]);
    heap.set_word(super_ai + 0x42c, 0x1234_5678, 0);
    let before = heap.clone();
    assert_eq!(get_research_01f90(&heap, super_ai), 0x1234_5678);
    assert_eq!(heap, before);
}

#[test]
fn release_uses_only_the_flag_and_preserves_memory() {
    for flag in [0, 1, 0x80, 0xff] {
        for owned in [0, 0x1234_5678] {
            let mut heap = guarded();
            heap.set_byte(OBJECT + 0x24, flag, 0);
            heap.set_word(OBJECT + 8, owned, 0);
            heap.set_word(OBJECT + 0x20, 0x8765_4321, 0);
            let before = heap.clone();
            let mut called = false;
            let eax =
                release_research_buffer_10c10(&mut heap, OBJECT, 0xaabb_ccdd, |_, address, rva| {
                    assert_ne!(flag, 0);
                    assert_eq!((address, rva), (owned, 0x10c1b));
                    called = true;
                    0xdead_beef
                });
            assert_eq!(called, flag != 0);
            assert_eq!(eax, if flag == 0 { 0xaabb_cc00 } else { 0xdead_beef });
            assert_eq!(heap, before);
        }
    }
}

#[test]
fn destruction_covers_owned_and_borrowed_fields() {
    for flag in [0, 1, 0x80, 0xff] {
        for owned in [0, 0x1111_1111] {
            for allocation in [0, 0x2222_2222] {
                for borrowed in [0, 0x3333_3333] {
                    let mut heap = guarded();
                    heap.set_word(OBJECT + 8, owned, 0);
                    heap.set_word(OBJECT + 0x1c, allocation, 0);
                    heap.set_word(OBJECT + 0x20, borrowed, 0);
                    heap.set_byte(OBJECT + 0x24, flag, 0);
                    let mut expected = heap.clone();
                    expected.set_word(OBJECT, IMAGE + 0x34684, 0);
                    expected.set_word(OBJECT + 0x20, 0, 0);
                    if allocation != 0 {
                        expected.set_word(OBJECT + 0x1c, 0, 0);
                    }
                    let mut calls = Vec::new();
                    let eax = destroy_research_104b0(
                        &mut heap,
                        OBJECT,
                        IMAGE,
                        0xaabb_ccdd,
                        |heap, address, rva| {
                            assert_eq!(heap.word(OBJECT, 0), IMAGE + 0x34684);
                            if rva == 0x10c1b {
                                assert_eq!(heap.word(OBJECT + 0x20, 0), borrowed);
                            } else {
                                assert_eq!(rva, 0x104cd);
                                assert_eq!(heap.word(OBJECT + 0x20, 0), 0);
                                assert_eq!(heap.word(OBJECT + 0x1c, 0), allocation);
                            }
                            calls.push((address, rva));
                            0xdead_beef
                        },
                    );
                    let mut expected_calls = Vec::new();
                    if flag != 0 {
                        expected_calls.push((owned, 0x10c1b));
                    }
                    if allocation != 0 {
                        expected_calls.push((allocation, 0x104cd));
                    }
                    assert_eq!(calls, expected_calls);
                    assert_eq!(eax, if allocation == 0 { 0 } else { 0xdead_beef });
                    assert_eq!(heap, expected);
                }
            }
        }
    }
}

#[test]
fn destruction_reloads_allocation_after_the_first_delete() {
    let mut heap = guarded();
    heap.set_byte(OBJECT + 0x24, 1, 0);
    heap.set_word(OBJECT + 8, 0x1111, 0);
    heap.set_word(OBJECT + 0x1c, 0x2222, 0);
    heap.set_word(OBJECT + 0x20, 0x3333, 0);
    let mut calls = Vec::new();
    let eax = destroy_research_104b0(&mut heap, OBJECT, IMAGE, 0, |heap, address, rva| {
        calls.push((address, rva));
        if rva == 0x10c1b {
            heap.set_word(OBJECT + 0x1c, 0x4444, 0);
        }
        0x5555
    });
    assert_eq!(calls, [(0x1111, 0x10c1b), (0x4444, 0x104cd)]);
    assert_eq!(eax, 0x5555);
    assert_eq!(heap.word(OBJECT + 0x1c, 0), 0);
    assert_eq!(heap.word(OBJECT + 0x20, 0), 0);
}
