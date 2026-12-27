use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[test]
fn word_store_checks_both_bytes_before_writing() {
    let mut heap = Heap::default();
    heap.blocks.insert(0x1000, vec![0x1234_5678]);
    let fault = catch_unwind(AssertUnwindSafe(|| {
        write_word(&mut heap, 0x1003, 0xabcd, 0xdf85);
    }));
    assert!(fault.is_err());
    assert_eq!(heap.blocks[&0x1000], [0x1234_5678]);

    heap.blocks.insert(0x1004, vec![0x8765_4321]);
    write_word(&mut heap, 0x1003, 0xabcd, 0xdf85);
    assert_eq!(heap.blocks[&0x1000], [0xcd34_5678]);
    assert_eq!(heap.blocks[&0x1004], [0x8765_43ab]);
}

#[test]
fn fistp_checks_the_whole_destination_before_popping() {
    let mut heap = Heap::default();
    heap.blocks.insert(0x1000, vec![0x1234_5678]);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f80_0000);
    let before = stack;
    let fault = catch_unwind(AssertUnwindSafe(|| {
        convert_top(&mut heap, &mut stack, 0x1000);
    }));
    assert!(fault.is_err());
    assert_eq!(stack, before);
    assert_eq!(heap.blocks[&0x1000], [0x1234_5678]);
}
