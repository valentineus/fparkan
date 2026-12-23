use super::*;

const ONE: u32 = 0x3f800000;
const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

#[test]
fn camera_global_initialization_matches_native_vectors() {
    // s7j6-cam-init.txt INIT & REG.
    for fill in [0, 0xcdcdcdcd, 0xffffffff] {
        let mut globals = [fill; 28];
        let mut registered = Vec::new();
        assert_eq!(
            init_4e560(&mut globals, |handler| {
                registered.push(handler);
                0
            }),
            0
        );
        assert_eq!(registered, [0x1004e690]);
        let mut expected = [
            0x10073470, fill, fill, fill, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE,
            ONE, ONE, ONE, ONE, ONE, ONE, 0x00010000, fill,
        ];
        assert_eq!(globals, expected);
        assert_eq!(init_4e6c0(&mut globals), 0xfff);
        expected[27] = 0xfff;
        assert_eq!(globals, expected);
    }
    for eax in [0, 0xffffffff, 0x12345678] {
        let mut globals = [0xcdcdcdcd; 28];
        let mut registered = Vec::new();
        assert_eq!(
            init_4e560(&mut globals, |handler| {
                registered.push(handler);
                eax
            }),
            eax
        );
        assert_eq!(registered, [0x1004e690]);
        assert_eq!(globals[27], 0xcdcdcdcd);
        assert_eq!(
            &globals[..4],
            &[0x10073470, 0xcdcdcdcd, 0xcdcdcdcd, 0xcdcdcdcd]
        );
        assert_eq!(&globals[4..20], &IDENTITY);
        assert_eq!(
            &globals[20..27],
            &[ONE, ONE, ONE, ONE, ONE, ONE, 0x00010000]
        );
    }
}

const EDGE: [u32; 16] = [
    0x7f812345, 0x7fc12345, 0xbf812345, 0xffffffff, 0x80000000, 0x00000001, 0xff800000, 0x7f800000,
    0x7f7fffff, 0x80000001, 0x00800000, 0xdeadbeef, 0x01234567, 0x89abcdef, 0xaaaa5555, 0x43123456,
];

const MATRIX_RESULTS: [[u32; 16]; 4] = [
    IDENTITY,
    [
        0x80000000, 0xbf124578, 0x3fa367ab, 0x3f3489de, 0x80000000, 0xbf56ce44, 0x3fe7f077,
        0x3f7912aa, 0x80000000, 0xbf9b5710, 0x402c7943, 0x3fbd9b76, 0x3fcebda9, 0x3fdfdfdc,
        0x3ff1020f, 0x40022442,
    ],
    [
        0x7fc12345, 0x7fc12345, 0x3fc1b4e8, 0xffffffff, 0x80000000, 0x00000000, 0x7f800000,
        0x7f800000, 0x7f800000, 0x80000000, 0x80c00000, 0xdeadbeef, 0x01234567, 0x89abcdef,
        0xaaaa5555, 0x43123456,
    ],
    [
        0x7fc44444, 0x7fc77777, 0xffc99999, 0xffffffff, 0x7fc44444, 0x7fc77777, 0xffc99999,
        0x7f800000, 0x7fc44444, 0x7fc77777, 0xffc99999, 0xdeadbeef, 0x01234567, 0x89abcdef,
        0xaaaa5555, 0x43123456,
    ],
];

const ST7: [[u8; 10]; 4] = [
    [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f],
    [0, 0, 0, 0, 0, 0x43, 0x79, 0xac, 0, 0x40],
    [0, 0, 0, 0, 0, 0, 0, 0xc0, 0x81, 0xbf],
    [0, 0, 0, 0, 0, 0x99, 0x99, 0xc9, 0xff, 0xff],
];

fn camera_globals() -> [u32; 28] {
    let mut globals = [0; 28];
    assert_eq!(
        init_4e560(&mut globals, |handler| {
            assert_eq!(handler, 0x1004e690);
            0
        }),
        0
    );
    assert_eq!(init_4e6c0(&mut globals), 0xfff);
    globals
}

fn expected_camera(
    mut expected: BufferingCamera,
    owner: u32,
    aligned: u32,
    ready_word: u32,
    mask: u32,
    matrix: [u32; 16],
) -> BufferingCamera {
    // All checked fields in s7j6-cam-init.cpp::checkobj; other words remain original.
    expected[..4].copy_from_slice(&[0x10066344, 0x10066334, 0x1006632c, owner]);
    for offset in [
        0x10, 0x14, 0x20, 0x218, 0x21c, 0x220, 0x228, 0x22c, 0x230, 0x238, 0x23c, 0x280, 0x284,
    ] {
        expected[offset / 4] = 0;
    }
    expected[0x18 / 4] = 320;
    expected[0x1c / 4] = 200;
    expected[0x214 / 4] = aligned;
    expected[0x224 / 4] = 1;
    expected[0x234 / 4] = ONE;
    expected[0x288 / 4] = ready_word;
    expected[0x2a0 / 4] = mask;
    expected[0x2a4 / 4] = mask;
    expected[0x2a8 / 4] = 0x48a;
    expected[0x240 / 4..0x280 / 4].copy_from_slice(&matrix);
    expected
}

#[test]
fn buffering_camera_constructor_matches_all_native_vectors() {
    // s7j6-cam-init.txt CTOR, 192 cases including the full and nonempty x87 stack.
    for (k, (scale, mask, extra_status)) in [
        ([ONE; 3], 0xfff, 0),
        ([0x80000000, 0xbf800000, 0x40000000], 0xffffffff, 0),
        ([0x3f800001, 0x3eaaaaab, 0xbfc00000], 0, 0x003b),
        ([0x7fc44444, 0x7f877777, 0xffc99999], 0x80000000, 0x0001),
    ]
    .into_iter()
    .enumerate()
    {
        let mut globals = camera_globals();
        let input_matrix = match k {
            0 => IDENTITY,
            1 => std::array::from_fn(|i| 0x3f012345 + 0x00112233 * i as u32),
            _ => EDGE,
        };
        globals[4..20].copy_from_slice(&input_matrix);
        globals[20..23].copy_from_slice(&scale);
        globals[27] = mask;
        let initial_globals = globals;
        for (n, status, tags) in [
            (0, 0x0000, 0xffff),
            (1, 0x3800, 0x3fff),
            (7, 0x0800, 0x0003),
            (8, 0x0041, 0xc000),
        ] {
            for (a, aligned_offset, ready_word) in [
                (0, 0x30, 0xcdaba600),
                (4, 0x2c, 0xcdaba700),
                (8, 0x28, 0xcdaba800),
                (12, 0x24, 0xcdaba900),
            ] {
                for owner in [0, 0x76543210, 0xffffffff] {
                    let this = 0x33000000 + a;
                    let mut camera: BufferingCamera =
                        std::array::from_fn(|i| 0xcdab0000 + (4 + a / 4 + i as u32) * 0x101);
                    let mut matrix = MATRIX_RESULTS[k];
                    if n == 8 {
                        matrix[0] = 0xffc00000;
                    }
                    let expected = expected_camera(
                        camera,
                        owner,
                        this + aligned_offset,
                        ready_word,
                        mask,
                        matrix,
                    );
                    let mut stack = X87Stack::EMPTY;
                    for _ in 0..n {
                        stack.fld_m32(ONE);
                    }
                    let initial_stack = stack;
                    let context = (k, n, a, owner);
                    assert_eq!(
                        construct_4cf70(
                            &mut camera,
                            this,
                            [0xaaaa0001, 0x44444444, owner, 0xdeadbeef],
                            &globals,
                            &mut stack
                        ),
                        this,
                        "{context:?}"
                    );
                    assert_eq!(camera, expected, "{context:?}");
                    assert_eq!(globals, initial_globals, "{context:?}");
                    assert_eq!(stack.st[..7], initial_stack.st[..7], "{context:?}");
                    assert_eq!(stack.st[7], ST7[k], "{context:?}");
                    assert_eq!(stack.tags, tags, "{context:?}");
                    let expected_status = if n == 8 && k == 2 {
                        0x007b
                    } else if n == 8 {
                        0x0041
                    } else {
                        status | extra_status
                    };
                    assert_eq!(stack.status, expected_status, "{context:?}");
                }
            }
        }
    }
}

#[test]
fn buffering_camera_factory_matches_native_vectors() {
    // s7j6-cam-init.txt NEW and ALT.
    let globals = camera_globals();
    let this = 0x33000000;
    for owner in [0, 0xffffffff, 0x5fff0000] {
        for fail in [false, true] {
            let args = [0x34567890, 0x34343434, owner, 0xfffffffe];
            let initial = [0xcdcdcdcd; 0x2ac / 4];
            let mut camera = initial;
            let mut stack = X87Stack::EMPTY;
            let mut allocations = 0;
            let mut constructs = 0;
            let returned = create_4cef0(
                args,
                |bytes| {
                    assert_eq!(bytes, 0x2ac);
                    allocations += 1;
                    if fail {
                        0
                    } else {
                        this
                    }
                },
                |ptr, actual_args| {
                    constructs += 1;
                    assert_eq!(ptr, this);
                    assert_eq!(actual_args, args);
                    construct_4cf70(&mut camera, ptr, actual_args, &globals, &mut stack)
                },
            );
            assert_eq!(allocations, 1);
            assert_eq!(constructs, usize::from(!fail));
            if fail {
                assert_eq!(returned, 0);
                assert_eq!(camera, initial);
                assert_eq!(stack, X87Stack::EMPTY);
            } else {
                assert_eq!(returned, this + 8);
                assert_eq!(camera[2], 0x1006632c);
                assert_eq!(camera[3], owner);
                assert_eq!(
                    camera,
                    expected_camera(initial, owner, this + 0x30, 0xcdcdcd00, 0xfff, IDENTITY)
                );
            }
        }
    }
    for (eax, expected) in [(0, 0), (0xfffffffc, 4), (0x01020304, 0x0102030c)] {
        let args = [0x01020304, 0xabcdef01, 0x87654321, 0x44332211];
        let mut calls = 0;
        assert_eq!(
            create_4cef0(
                args,
                |bytes| {
                    assert_eq!(bytes, 0x2ac);
                    this
                },
                |ptr, actual_args| {
                    assert_eq!(ptr, this);
                    assert_eq!(actual_args, args);
                    calls += 1;
                    eax
                }
            ),
            expected
        );
        assert_eq!(calls, 1);
    }
}
