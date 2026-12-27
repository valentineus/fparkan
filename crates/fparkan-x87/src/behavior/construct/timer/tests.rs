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

#[test]
fn second_argument_is_read_after_the_first_store_and_conversion() {
    const IMAGE: u32 = 0x1000_0000;
    const DESTINATION: u32 = 0x3000;
    const SCRATCH: u32 = IMAGE + 0x5d0e0;
    let mut initial = Heap::default();
    initial
        .blocks
        .insert(DESTINATION, vec![0x3f80_0000, 0xfeed_face]);
    initial
        .blocks
        .insert(SCRATCH, vec![0x4000_0000, 0xdead_beef]);
    initial.blocks.insert(IMAGE + 0x59670, vec![0x447a_0000]);
    for (second_slot, expected_second) in [(DESTINATION, 0), (SCRATCH, 1000)] {
        let mut actual = initial.clone();
        let mut expected = initial.clone();
        let mut actual_stack = X87Stack::EMPTY;
        actual_stack.fld_m32(0x3f80_0000);
        let mut expected_stack = actual_stack;
        assert_eq!(
            configure_df60_from_slots(
                &mut actual,
                &mut actual_stack,
                DESTINATION,
                DESTINATION,
                second_slot,
                IMAGE
            ),
            DESTINATION
        );
        configure_df60(
            &mut expected,
            &mut expected_stack,
            DESTINATION,
            0x3f80_0000,
            expected_second,
            IMAGE,
        );
        assert_eq!(actual, expected);
        assert_eq!(actual_stack, expected_stack);
    }
}

#[test]
fn invalid_second_slot_faults_after_the_first_conversion() {
    const IMAGE: u32 = 0x1000_0000;
    let mut heap = Heap::default();
    heap.blocks.insert(0x3000, vec![0x3f80_0000, 0xfeed_face]);
    heap.blocks.insert(IMAGE + 0x5d0e0, vec![0, 0]);
    heap.blocks.insert(IMAGE + 0x59670, vec![0x447a_0000]);
    let mut stack = X87Stack::EMPTY;
    let fault = catch_unwind(AssertUnwindSafe(|| {
        configure_df60_from_slots(&mut heap, &mut stack, 0x3000, 0x3000, 0x4000, IMAGE);
    }));
    assert!(fault.is_err());
    assert_eq!(heap.word(0x3000, 0), 0);
    assert_eq!(heap.word(IMAGE + 0x5d0e0, 0), 1000);
}
