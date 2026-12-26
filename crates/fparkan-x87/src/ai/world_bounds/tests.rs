use super::*;
use crate::terrain::world::copy_world_data_11240;
use std::cell::RefCell;

const IMAGE: u32 = 0x1000_0000;
const QUEUE: u32 = 0x10000;
const QUEUE_TABLE: u32 = 0x11000;
const SCENE: u32 = 0x12000;
const SCENE_TABLE: u32 = 0x13000;
const INTERFACE: u32 = 0x14000;
const INTERFACE_TABLE: u32 = 0x15000;
const SCRATCH: u32 = 0x16008;
const POINTS: u32 = SCRATCH + 4;
const SOURCE: u32 = INTERFACE + 0x7a48;
const FIRST: u32 = 0x1234_0001;
const QUERY: u32 = 0x1234_0002;
const COPY: u32 = 0x1234_0003;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(QUEUE, vec![QUEUE_TABLE]);
    heap.blocks.insert(QUEUE_TABLE, vec![0; 0x34 / 4]);
    heap.blocks.insert(SCENE, vec![SCENE_TABLE]);
    heap.blocks.insert(SCENE_TABLE, vec![QUERY]);
    heap.blocks.insert(INTERFACE, vec![INTERFACE_TABLE]);
    heap.blocks.insert(INTERFACE_TABLE, vec![0; 0x2c / 4]);
    heap.blocks.insert(SCRATCH - 8, vec![0xaaaa_5555; 0x78 / 4]);
    heap.blocks
        .insert(IMAGE + 0x55378, vec![0x5555_aaaa; 0x1d4 / 4]);
    heap.blocks.insert(SOURCE, vec![0; 24]);
    heap.set_word(QUEUE_TABLE + 0x30, FIRST, 0);
    heap.set_word(INTERFACE_TABLE + 0x28, COPY, 0);
    for i in 0..8 {
        for (axis, value) in [i as f32 * 3.0, i as f32 * 7.0, i as f32 * 11.0]
            .into_iter()
            .enumerate()
        {
            heap.set_word(SOURCE + i * 12 + axis as u32 * 4, value.to_bits(), 0);
        }
    }
    heap
}

#[test]
fn points_identity_and_address_arithmetic_do_not_read_memory() {
    assert_eq!(construct_points_10050(0), 0);
    assert_eq!(construct_points_10050(u32::MAX), u32::MAX);
    assert_eq!(point_10070(0xffff_fff8, 1), 4);
    assert_eq!(point_10070(0x1234, u32::MAX), 0x1228);
}

#[test]
fn calls_real_terrain_copy_in_order_and_preserves_full_stack_and_memory() {
    let mut heap = fixture();
    let mut expected = heap.clone();
    expected.set_word(SCRATCH, INTERFACE, 0);
    for i in 0..24 {
        expected.set_word(POINTS + i * 4, expected.word(SOURCE + i * 4, 0), 0);
    }
    expected.set_word(IMAGE + 0x5537c, 9.0_f32.to_bits(), 0);
    expected.set_word(IMAGE + 0x55544, 14.0_f32.to_bits(), 0);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(1.5_f32.to_bits());
    let mut expected_stack = stack;
    expected_stack.fld_m32(21.0_f32.to_bits());
    expected_stack.fsub_m32(12.0_f32.to_bits());
    assert_eq!(expected_stack.fstp_m32(), 9.0_f32.to_bits());
    expected_stack.fld_m32(49.0_f32.to_bits());
    expected_stack.fsub_m32(35.0_f32.to_bits());
    assert_eq!(expected_stack.fstp_m32(), 14.0_f32.to_bits());
    let calls = RefCell::new(Vec::new());
    let result = world_bounds_f9d0(
        &mut heap,
        &mut stack,
        IMAGE,
        SCRATCH,
        |_| {
            calls.borrow_mut().push(0);
            QUEUE
        },
        |_, slot, queue| {
            calls.borrow_mut().push(1);
            assert_eq!((slot, queue), (FIRST, QUEUE));
            Ok(SCENE)
        },
        |heap, slot, scene, id, out| {
            calls.borrow_mut().push(2);
            assert_eq!((slot, scene, id, out), (QUERY, SCENE, 0x18, SCRATCH));
            heap.set_word(out, INTERFACE, 0);
            Ok(1)
        },
        |heap, slot, interface, selector, out| {
            calls.borrow_mut().push(3);
            assert_eq!(
                (slot, interface, selector, out),
                (COPY, INTERFACE, 2, POINTS)
            );
            Ok(copy_world_data_11240(heap, interface, selector, out))
        },
    );
    assert_eq!(result, Ok(POINTS + 5 * 12));
    assert_eq!(*calls.borrow(), [0, 1, 2, 3]);
    assert_eq!(heap, expected);
    assert_eq!(stack, expected_stack);
}

#[test]
fn failed_query_preserves_its_writes_and_leaves_x87_untouched() {
    let mut heap = fixture();
    let mut expected = heap.clone();
    expected.set_word(SCRATCH, 0xdead_beef, 0);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x8000_0000);
    let before = stack;
    assert_eq!(
        world_bounds_f9d0(
            &mut heap,
            &mut stack,
            IMAGE,
            SCRATCH,
            |_| QUEUE,
            |_, _, _| Ok(SCENE),
            |heap, _, _, _, out| {
                heap.set_word(out, 0xdead_beef, 0);
                Ok(0)
            },
            |_, _, _, _, _| panic!("copy after failed query"),
        ),
        Ok(0)
    );
    assert_eq!(heap, expected);
    assert_eq!(stack, before);
}

#[test]
fn null_dispatch_stops_at_the_corresponding_instruction() {
    for stage in 0..7 {
        let mut heap = fixture();
        if stage == 1 {
            heap.set_word(QUEUE_TABLE + 0x30, 0, 0);
        }
        if stage == 3 {
            heap.set_word(SCENE, 0, 0);
        }
        if stage == 5 {
            heap.set_word(INTERFACE, 0, 0);
        }
        if stage == 6 {
            heap.set_word(INTERFACE_TABLE + 0x28, 0, 0);
        }
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3f80_0000);
        let before = stack;
        let calls = RefCell::new(Vec::new());
        let result = world_bounds_f9d0(
            &mut heap,
            &mut stack,
            IMAGE,
            SCRATCH,
            |_| {
                calls.borrow_mut().push(0);
                if stage == 0 {
                    0
                } else {
                    QUEUE
                }
            },
            |_, _, _| {
                calls.borrow_mut().push(1);
                Ok(if stage == 2 { 0 } else { SCENE })
            },
            |heap, _, _, _, out| {
                calls.borrow_mut().push(2);
                heap.set_word(out, if stage == 4 { 0 } else { INTERFACE }, 0);
                Ok(1)
            },
            |_, _, _, _, _| panic!("copy reached at stage {stage}"),
        );
        let (rva, expected_calls) = match stage {
            0 => (0x0f9e2, vec![0]),
            1 => (0x0f9e5, vec![0]),
            2 => (0x0f9e8, vec![0, 1]),
            3 => (0x0f9f6, vec![0, 1]),
            4 => (0x0fa07, vec![0, 1, 2]),
            5 | 6 => (0x0fa0a, vec![0, 1, 2]),
            _ => unreachable!(),
        };
        assert_eq!(result, Err(rva), "stage {stage}");
        assert_eq!(*calls.borrow(), expected_calls, "stage {stage}");
        assert_eq!(stack, before, "stage {stage}");
    }
}

#[test]
fn virtual_errors_propagate_without_running_the_arithmetic() {
    for failure in 0..3 {
        let mut heap = fixture();
        let mut stack = X87Stack::EMPTY;
        let before = stack;
        let result = world_bounds_f9d0(
            &mut heap,
            &mut stack,
            IMAGE,
            SCRATCH,
            |_| QUEUE,
            |_, _, _| if failure == 0 { Err(0x111) } else { Ok(SCENE) },
            |heap, _, _, _, out| {
                if failure == 1 {
                    return Err(0x222);
                }
                heap.set_word(out, INTERFACE, 0);
                Ok(1)
            },
            |_, _, _, _, _| Err(0x333),
        );
        assert_eq!(result, Err([0x111, 0x222, 0x333][failure]));
        assert_eq!(stack, before);
    }
}

#[test]
fn tail_preserves_x87_bits_for_special_values() {
    for (x7, x4, y7, y5) in [
        (0x8000_0000, 0, 0, 0x8000_0000),
        (0x7f80_0000, 0x7f80_0000, 0xff80_0000, 0x3f80_0000),
        (0x7f80_1234, 0x7fc0_5678, 0x0000_0001, 0x8000_0001),
    ] {
        let mut heap = fixture();
        for (at, bits) in [
            (POINTS + 7 * 12, x7),
            (POINTS + 4 * 12, x4),
            (POINTS + 7 * 12 + 4, y7),
            (POINTS + 5 * 12 + 4, y5),
        ] {
            heap.set_word(at, bits, 0);
        }
        let mut expected = heap.clone();
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x8000_0000);
        let mut expected_stack = stack;
        expected_stack.fld_m32(x7);
        expected_stack.fsub_m32(x4);
        expected.set_word(IMAGE + 0x5537c, expected_stack.fstp_m32(), 0);
        expected_stack.fld_m32(y7);
        expected_stack.fsub_m32(y5);
        expected.set_word(IMAGE + 0x55544, expected_stack.fstp_m32(), 0);
        assert_eq!(
            apply_world_bounds_fa0d(&mut heap, &mut stack, IMAGE, POINTS),
            POINTS + 5 * 12
        );
        assert_eq!(heap, expected);
        assert_eq!(stack, expected_stack);
    }
}

mod native;
