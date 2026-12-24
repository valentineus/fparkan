use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

const THIS: u32 = 0xe0000000;
const LIST: u32 = 0x32002000;
const INPUT_EAX: u32 = 0x81f60c91;
const FLAGS: [u32; 5] = [0, 1, 2, 0x100, 0xffffffff];

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// s7m14-scene.cpp/.log. By depth, outgoing SW for the two input flags,
// and outgoing TW after the 0x548b0 matrix stores.
const X87_OUTPUT: [(u16, u16, u16); 9] = [
    (0x0000, 0x453f, 0xffff),
    (0x3800, 0x7d3f, 0x3fff),
    (0x3000, 0x753f, 0x0fff),
    (0x2800, 0x6d3f, 0x03ff),
    (0x2000, 0x653f, 0x00ff),
    (0x1800, 0x5d3f, 0x003f),
    (0x1000, 0x553f, 0x000f),
    (0x0800, 0x4d3f, 0x0003),
    (0x0041, 0x457f, 0xc000),
];

fn input_stack(depth: usize, flags: u16) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    let top = (8 - depth) & 7;
    stack.status = flags | (top as u16) << 11;
    for j in 0..depth {
        stack.tags &= !(3 << ((top + j) * 2));
        stack.st[j][7] = 0x80;
        stack.st[j][8] = 0x31 + j as u8;
        stack.st[j][9] = 0x40;
    }
    stack
}

fn input_node() -> SceneNode {
    std::array::from_fn(|j| 0x77880000 + j as u32)
}

#[test]
fn scene_constructor_and_destructors_match_864_native_pairs() {
    let mut tested = 0;
    for (depth, (sw_clear, sw_set, tw)) in X87_OUTPUT.into_iter().enumerate() {
        for (flags, sw) in [(0, sw_clear), (0x473f, sw_set)] {
            let initial = input_stack(depth, flags);
            let mut expected_stack = initial;
            expected_stack.status = sw;
            expected_stack.tags = tw;
            expected_stack.st[7] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
            for list in [LIST, 0] {
                for arg in [0, 1, 0xdeadbeef, 0x80000000] {
                    for delete_flags in [None].into_iter().chain(FLAGS.map(Some)) {
                        let case = (depth, flags, list, arg, delete_flags);
                        let mut node = input_node();
                        let mut stack = initial;
                        let mut allocations = Vec::new();
                        assert_eq!(
                            construct_548b0(&mut node, THIS, [arg, !arg], &mut stack, |size| {
                                allocations.push(size);
                                list
                            }),
                            THIS,
                            "constructor EAX for {case:x?}"
                        );
                        assert_eq!(allocations, [40], "allocations for {case:x?}");

                        let mut expected = input_node();
                        expected[..7].copy_from_slice(&[0x10066834, arg, 0, u32::MAX, list, 0, 10]);
                        expected[0x11c / 4] = 0;
                        expected[0x128 / 4] = 0;
                        let mut matrix = [0; 16];
                        for word in [0, 5, 10, 15] {
                            matrix[word] = 0x3f800000;
                        }
                        if depth == 8 {
                            matrix[0] = 0xffc00000;
                        }
                        for matrix_words in expected[7..71].chunks_exact_mut(16) {
                            matrix_words.copy_from_slice(&matrix);
                        }
                        assert_eq!(node, expected, "constructor words for {case:x?}");
                        assert_eq!(stack, expected_stack, "constructor x87 for {case:x?}");

                        node[0] = 0xbadc0ffe;
                        let mut deleted = Vec::new();
                        let mut delete = |address| {
                            deleted.push(address);
                            1
                        };
                        let eax = match delete_flags {
                            None => destroy_54960(&mut node, INPUT_EAX, &mut delete),
                            Some(flags) => delete_54940(&mut node, THIS, flags, &mut delete),
                        };
                        let expected_eax = match delete_flags {
                            None if list == 0 => INPUT_EAX,
                            None => 1,
                            Some(_) => THIS,
                        };
                        let expected_deletes: Vec<_> = [list, THIS]
                            .into_iter()
                            .zip([list != 0, delete_flags.is_some_and(|flags| flags & 1 != 0)])
                            .filter_map(|(address, called)| called.then_some(address))
                            .collect();
                        assert_eq!(eax, expected_eax, "destructor EAX for {case:x?}");
                        assert_eq!(deleted, expected_deletes, "deletions for {case:x?}");
                        assert_eq!(node, expected, "destructor words for {case:x?}");
                        tested += 1;
                    }
                }
            }
        }
    }
    assert_eq!(tested, 864);
}

#[test]
fn scene_constructor_writes_base_vtable_before_allocation() {
    let mut node = input_node();
    let mut expected = node;
    expected[0] = 0x100655dc;
    let initial = input_stack(3, 0x473f);
    let mut stack = initial;
    let error = catch_unwind(AssertUnwindSafe(|| {
        construct_548b0(
            &mut node,
            THIS,
            [0xdeadbeef, 0x21524110],
            &mut stack,
            |size| {
                assert_eq!(size, 40);
                panic!("allocation interrupted");
            },
        );
    }))
    .unwrap_err();
    assert_eq!(
        error.downcast_ref::<&str>(),
        Some(&"allocation interrupted")
    );
    assert_eq!(node, expected);
    assert_eq!(stack, initial);
}
