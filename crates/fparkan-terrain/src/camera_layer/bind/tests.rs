use super::*;

const LAYER: u32 = 0x30000000;
const MATRIX: u32 = 0x30002000;
const SECOND: u32 = 0x30004000;

fn layer_words(vt: u32) -> Vec<u32> {
    let mut words: Vec<_> = (0..0xd0 / 4).map(|j| 0xa5bf0000 + j).collect();
    words[0] = vt;
    words
}

#[test]
fn camera_layer_simple_pairs_from_original() {
    // s7j7a-pairs.txt, P (75 rows).
    let values = [0, 1, 0x100, 0x80000000, 0xffffffff];
    for vt in [0x10064cd4, 0x10064d64, 0x10064ca4] {
        for first in values {
            for second in values {
                let mut heap = Heap::default();
                let mut expected = layer_words(vt);
                heap.blocks.insert(LAYER, expected.clone());
                expected[0x90 / 4] = first;
                expected[0x94 / 4] = second;
                assert_eq!(set_camera_1e300(&mut heap, LAYER, first, second), first);
                assert_eq!(heap.blocks[&LAYER], expected);
            }
        }
    }
}

#[test]
fn camera_layer_sorted_pairs_from_original() {
    // s7j7a-pairs.txt, E (216 rows).
    let vectors = [
        (
            [0x43fa2492, 0x443bf497, 0x423d0506],
            [0x43fa2492, 0x443bf497, 0x423d0506],
            0,
            0x41,
        ),
        (
            [0, 0x80000000, 0x7f7fffff],
            [0, 0x80000000, 0x7f7fffff],
            0,
            0x41,
        ),
        (
            [1, 0x807fffff, 0x80000001],
            [1, 0x807fffff, 0x80000001],
            2,
            0x43,
        ),
        (
            [0x7f800000, 0xff800000, 0xffc12345],
            [0x7f800000, 0xff800000, 0xffc12345],
            0,
            0x41,
        ),
        (
            [0x7f812345, 0xff812345, 0x7f800001],
            [0x7fc12345, 0xffc12345, 0x7fc00001],
            1,
            0x41,
        ),
        (
            [0x00800000, 0x3f800000, 0x7fc12345],
            [0x00800000, 0x3f800000, 0x7fc12345],
            0,
            0x41,
        ),
        (
            [0xffc12121, 0x7f800200, 0x80000001],
            [0xffc12121, 0x7fc00200, 0x80000001],
            3,
            0x43,
        ),
        (
            [0x007fffff, 0x7f800002, 0xff812345],
            [0x007fffff, 0x7fc00002, 0xffc12345],
            3,
            0x41,
        ),
        (
            [0xc1422715, 0x45923456, 0x01000000],
            [0xc1422715, 0x45923456, 0x01000000],
            0,
            0x41,
        ),
    ];
    for vt in [0x10064d04, 0x10064d34] {
        for mode in 0..3 {
            for depth in [0, 1, 7, 8] {
                for (i, (input, mut output, sw0, sw8)) in vectors.into_iter().enumerate() {
                    let location = (vt, mode, depth, i);
                    let mut heap = Heap::default();
                    let mut expected = layer_words(vt);
                    heap.blocks.insert(LAYER, expected.clone());
                    let mut matrix = vec![0xcccccccc; 16];
                    for (offset, value) in [3, 7, 11].into_iter().zip(input) {
                        matrix[offset] = value;
                    }
                    heap.blocks.insert(MATRIX, matrix.clone());
                    let mut stack = X87Stack::EMPTY;
                    for _ in 0..depth {
                        stack.fld_m32(0x3f800000);
                    }
                    let first = if mode == 2 { MATRIX } else { 0xabcd4422 };
                    expected[0x90 / 4] = first;
                    expected[0x94 / 4] = SECOND;
                    let mut context = (heap, Vec::new());
                    let eax = set_sorted_camera_1e4b0(
                        &mut stack,
                        &mut context,
                        |ctx| &mut ctx.0,
                        LAYER,
                        first,
                        SECOND,
                        |(heap, calls), this, selector, out| {
                            assert_eq!((this, selector, *out), (SECOND, 2, first));
                            assert_eq!(heap.blocks[&LAYER], expected);
                            calls.push((this, selector));
                            if mode != 2 {
                                *out = MATRIX;
                            }
                            if mode == 0 {
                                0x87654321u32
                            } else {
                                0
                            }
                        },
                        |(heap, calls), address, rva| {
                            calls.push((address, rva));
                            heap.word(address, rva)
                        },
                    );
                    if depth == 8 {
                        output[0] = 0xffc00000;
                    }
                    expected[0xc4 / 4..0xd0 / 4].copy_from_slice(&output);
                    let status = match depth {
                        0 => sw0,
                        1 => sw0 | 0x3800,
                        7 => sw0 | 0x0800,
                        8 => sw8,
                        _ => unreachable!(),
                    };
                    assert_eq!(eax, output[0], "{location:?} EAX");
                    assert_eq!(stack.status, status, "{location:?} x87");
                    assert_eq!(context.0.blocks[&LAYER], expected, "{location:?} layer");
                    assert_eq!(context.0.blocks[&MATRIX], matrix, "{location:?} matrix");
                    assert_eq!(
                        context.1,
                        [
                            (SECOND, 2),
                            (MATRIX + 0xc, 0x1e4e3),
                            (MATRIX + 0x1c, 0x1e4ea),
                            (MATRIX + 0x2c, 0x1e4f1)
                        ],
                        "{location:?} calls"
                    );
                }
            }
        }
    }
}
