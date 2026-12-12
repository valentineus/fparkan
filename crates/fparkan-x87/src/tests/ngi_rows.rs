use crate::{
    ngi32::{polygon, rows},
    oracle::compare_abi,
    X87Stack,
};

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
type Packet = [u32; 160];

const FILL: u32 = 0x1d640;
const FINISH: u32 = 0x24bb0;
const FLUSH: u32 = 0x10740;
const CLEAR: u32 = 0x10a40;
const UNLOCK: u32 = 0x10b30;
const SELECT: u32 = 0x10b80;
const POLYGON: u32 = 0x103f0;

const CANARY: u32 = 0xa5a5_a5a5;
const SELF_VA: u32 = 128;
const RECORDS_BASE: u32 = 360;
const SEED: u32 = 0x8765_4321;
const REPLY: u32 = 0x8876_0001;
const COUNTS: [u32; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 12];
const COLORS: [u32; 3] = [0xabcd_1234, 0, u32::MAX];
const STATUSES: [u16; 3] = [0, 0x5520, 0x3800];
const TAGS: [u16; 3] = [0, 0xffff, 0x0fff];
const CLEAR_WIDTHS: [u32; 4] = [1, 4, 7, 8];
const EMPTY_SPAN: [u32; 3] = [i32::MAX as u32, i32::MIN as u32, 0xdead];
const POLYGON_COLOR: u32 = 0xf000;
const RECT: [[f32; 2]; 4] = [[3.0, 0.0], [6.0, 0.0], [6.0, 4.0], [3.0, 4.0]];

const POLYGONS: [&[[f32; 2]]; 15] = [
    &[],
    &[[1.0, 2.0]],
    &[[2.0, 1.0], [2.0, 4.0]],
    &RECT,
    &[[3.0, 4.0], [6.0, 4.0], [6.0, 0.0], [3.0, 0.0]],
    &[[3.0, 0.0], [8.0, 4.0], [0.0, 4.0]],
    &[[6.0, 4.0], [2.0, -2.0], [10.0, 4.0]],
    &[[-3.0, -2.0], [15.0, 2.0], [5.0, 6.0]],
    &[[2.5, 0.5], [7.5, 0.5], [7.5, 3.5], [2.5, 3.5]],
    &[[2.0, 5.0], [7.0, 5.0], [5.0, 9.0]],
    &[[2.0, -5.0], [7.0, -5.0], [5.0, -2.0]],
    &[[1.0, 1.0], [7.0, 1.0], [3.0, 1.0]],
    &[[4.0, 0.0], [8.0, 2.0], [5.0, 4.0], [1.0, 3.0], [0.0, 1.0]],
    &[[0.0, 0.0], [1e-36, 1e-36], [2.0, 4.0]],
    &[[0.4, 0.7], [6.5, 1.5], [3.8, 3.6]],
];

const EXISTING_SPANS: [[u32; 3]; 13] = [
    [7, 10, POLYGON_COLOR],
    [6, 8, POLYGON_COLOR],
    [5, 5, POLYGON_COLOR],
    [4, 8, POLYGON_COLOR],
    [2, 4, POLYGON_COLOR],
    [2, 2, POLYGON_COLOR],
    [0, 1, POLYGON_COLOR],
    [1, 3, POLYGON_COLOR],
    [3, 6, POLYGON_COLOR],
    [2, 8, POLYGON_COLOR],
    [4, 6, 123],
    [1, 1, 123],
    [0, 7, 123],
];

fn register(mantissa: u64, exponent: u16) -> [u8; 10] {
    let mut bytes = [0; 10];
    bytes[..8].copy_from_slice(&mantissa.to_le_bytes());
    bytes[8..].copy_from_slice(&exponent.to_le_bytes());
    bytes
}

fn get_stack(p: &Packet) -> X87Stack {
    let bytes: Vec<_> = p[12..32]
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    X87Stack {
        status: p[10] as u16,
        tags: p[11] as u16,
        st: std::array::from_fn(|i| bytes[i * 10..(i + 1) * 10].try_into().unwrap()),
    }
}

fn put_stack(p: &mut Packet, stack: X87Stack) {
    p[10] = stack.status.into();
    p[11] = stack.tags.into();
    for (dst, bytes) in p[12..32]
        .iter_mut()
        .zip(stack.st.as_flattened().chunks_exact(4))
    {
        *dst = u32::from_le_bytes(bytes.try_into().unwrap());
    }
}

fn put_rows(p: &mut Packet, limits: &[(i32, i32)]) {
    for (i, &(left, right)) in limits.iter().enumerate() {
        let row = 66 + i * 6;
        p[row..row + 3].copy_from_slice(&[left as u32, right as u32, 0xbeef_f000 + i as u32]);
    }
}

fn packet(object_edits: &[(usize, i32)]) -> Packet {
    let mut p = [CANARY; 160];
    p[..10].copy_from_slice(&[
        0,
        7,
        COLORS[0],
        SEED,
        0,
        REPLY,
        0xaaaa_aaaa,
        0,
        0xbbbb_bbbb,
        0xcccc_cccc,
    ]);
    put_stack(
        &mut p,
        X87Stack {
            status: STATUSES[1],
            tags: 0xffff,
            st: std::array::from_fn(|i| {
                register(0x8000_0000_0000_0000 + i as u64, 0x3fff + i as u16)
            }),
        },
    );
    for (i, word) in [
        (9, RECORDS_BASE + 32),
        (10, 1),
        (13, 616),
        (22, 4),
        (25, 264),
        (27, 488),
        (28, 4),
        (29, 28),
        (30, 7),
        (31, 4),
        (32, 2),
        (33, 0x1234_5601),
    ] {
        p[32 + i] = word;
    }
    for &(i, word) in object_edits {
        p[32 + i] = word as u32;
    }
    put_rows(&mut p, &[(1, 5), (2, 2), (6, 1), (0, 7)]);
    for i in 0..4_i32 {
        let record = 90 + i as usize * 8;
        p[record..record + 4]
            .copy_from_slice(&[i * 7 - 4, i * 9 + 1, 5 - i, 8 - i * 5].map(|v| v as u32));
    }
    p
}

fn polygon_packet(points: &[[f32; 2]], old_span: [u32; 3], height: i32) -> Packet {
    let mut p = packet(&[(30, 12), (31, height), (33, 0x1234_5600)]);
    p[..10].fill(CANARY);
    p[1] = points.len() as u32;
    p[2] = POLYGON_COLOR;
    put_stack(
        &mut p,
        X87Stack {
            status: 0,
            tags: 0xffff,
            st: [[0; 10]; 8],
        },
    );
    for row in p[66..90].chunks_exact_mut(6) {
        row[..3].copy_from_slice(&old_span);
        row[3..].copy_from_slice(&EMPTY_SPAN);
    }
    p[90..122].fill(CANARY);
    for (dst, point) in p[90..122].chunks_exact_mut(2).zip(points) {
        dst.copy_from_slice(&point.map(f32::to_bits));
    }
    p
}

fn vectors(rva: u32) -> Vec<Packet> {
    match rva {
        FILL => (0..4)
            .flat_map(|offset| {
                COUNTS.into_iter().flat_map(move |count| {
                    COLORS.map(|color| {
                        let mut p = packet(&[]);
                        p[..3].copy_from_slice(&[offset, count, color]);
                        p
                    })
                })
            })
            .collect(),
        FINISH => STATUSES
            .into_iter()
            .flat_map(|status| {
                TAGS.map(|tags| {
                    let mut p = packet(&[]);
                    p[10..12].copy_from_slice(&[status.into(), tags.into()]);
                    p
                })
            })
            .collect(),
        FLUSH => {
            let mut rejected = packet(&[]);
            put_rows(
                &mut rejected,
                &[(0, 0), (-1, -1), (2, -1), (i32::MAX, i32::MIN)],
            );
            let mut backwards = packet(&[(28, 90), (29, -28)]);
            put_rows(&mut backwards, &[(-2, 5), (0, 3), (1, 7), (1, 2)]);
            let mut two_pixels = packet(&[(31, 1)]);
            two_pixels[66..90].fill(CANARY);
            put_rows(&mut two_pixels, &[(0, 1)]);
            vec![
                packet(&[]),
                packet(&[(31, 0)]),
                packet(&[(31, -1)]),
                packet(&[(31, 1)]),
                packet(&[(31, 3)]),
                rejected,
                backwards,
                packet(&[(28, 1)]),
                two_pixels,
            ]
        }
        CLEAR => [
            packet(&[(27, 0)]),
            packet(&[(13, 0)]),
            packet(&[(31, 0)]),
            packet(&[(31, -2)]),
        ]
        .into_iter()
        .chain([4, 7, 2].into_iter().flat_map(|format| {
            CLEAR_WIDTHS
                .map(|width| packet(&[(22, format), (30, width as i32), (29, -28), (28, 92)]))
        }))
        .collect(),
        UNLOCK => vec![
            packet(&[(27, 0)]),
            packet(&[(13, 0)]),
            packet(&[(33, 0x1234_5600)]),
            packet(&[]),
            packet(&[(31, 0)]),
        ],
        SELECT => [
            (-1, 0),
            (0, 1),
            (1, 1),
            (1, 0),
            (-2, 1),
            (-2, -2),
            (-2, -3),
            (i32::MAX, 0),
            (i32::MIN, 1),
        ]
        .map(|(index, count)| {
            let mut p = packet(&[(10, count)]);
            p[4] = index as u32;
            p
        })
        .into_iter()
        .chain([
            packet(&[(27, 0)]),
            packet(&[(13, 0)]),
            packet(&[(33, 0x1234_5600)]),
            packet(&[(29, i32::MAX), (32, i32::MIN + 1), (33, 0)]),
        ])
        .collect(),
        POLYGON => POLYGONS
            .map(|points| polygon_packet(points, EMPTY_SPAN, 4))
            .into_iter()
            .chain(EXISTING_SPANS.map(|span| polygon_packet(&RECT, span, 4)))
            .chain([polygon_packet(&RECT, EMPTY_SPAN, 0)])
            .collect(),
        _ => unreachable!("Ngi32.dll RVA {rva:#x}"),
    }
}

fn get_pixels(p: &Packet) -> [u8; 128] {
    std::array::from_fn(|i| p[122 + i / 4].to_le_bytes()[i % 4])
}

fn put_pixels(p: &mut Packet, pixels: &[u8; 128]) {
    for (dst, bytes) in p[122..154].iter_mut().zip(pixels.chunks_exact(4)) {
        *dst = u32::from_le_bytes(bytes.try_into().unwrap());
    }
}

fn run(rva: u32, p: &mut Packet) -> u32 {
    let mut stack = get_stack(p);
    let mut obj = p[32..66].try_into().unwrap();
    let mut row_data: [[u32; 6]; 4] =
        std::array::from_fn(|i| p[66 + i * 6..72 + i * 6].try_into().unwrap());
    let mut pixels = get_pixels(p);
    let eax = match rva {
        FILL => rows::fill(&mut pixels, p[0], p[1], p[2], &mut stack),
        FINISH => rows::finish(&mut stack, p[3]),
        FLUSH => rows::flush(&mut obj, &mut row_data, &mut pixels, &mut stack),
        CLEAR => rows::clear(&obj, SELF_VA, &mut pixels, p[2], &mut stack),
        UNLOCK => {
            let mut last = p[6];
            let eax = rows::unlock(
                &mut obj,
                &mut row_data,
                &mut pixels,
                &mut stack,
                &mut last,
                |receiver, arg, _pixels| {
                    p[7] += 1;
                    p[8] = receiver;
                    p[9] = arg;
                    p[5]
                },
            );
            p[6] = last;
            eax
        }
        SELECT => {
            let records: [[u32; 8]; 4] =
                std::array::from_fn(|i| p[90 + i * 8..98 + i * 8].try_into().unwrap());
            rows::select(
                &mut obj,
                &mut row_data,
                &mut pixels,
                &mut stack,
                &records,
                RECORDS_BASE,
                p[4],
                p[3],
            )
        }
        POLYGON => {
            let count = p[1] as usize;
            let points: [[f32; 2]; 16] =
                std::array::from_fn(|i| [p[90 + i * 2], p[91 + i * 2]].map(f32::from_bits));
            polygon::polygon(
                &mut obj,
                &mut row_data,
                &mut pixels,
                &mut stack,
                p[2],
                &points[..count],
            )
        }
        _ => unreachable!("Ngi32.dll RVA {rva:#x}"),
    };
    put_stack(p, stack);
    put_pixels(p, &pixels);
    p[32..66].copy_from_slice(&obj);
    for (dst, row) in p[66..90].chunks_exact_mut(6).zip(row_data) {
        dst.copy_from_slice(&row);
    }
    eax
}

fn compare_original(rva: u32) {
    let inputs: Vec<_> = vectors(rva)
        .into_iter()
        .map(|p| p.into_iter().flat_map(u32::to_le_bytes).collect())
        .collect();
    compare_abi("Ngi32.dll", rva, 0x3a19c, "ngirows", &inputs, |bytes| {
        let mut p = std::array::from_fn(|i| {
            u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let eax = run(rva, &mut p);
        for (dst, word) in bytes.chunks_exact_mut(4).zip(p) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
        eax
    });
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn rows_match_original() {
    for rva in [FILL, FINISH, FLUSH, CLEAR, UNLOCK, SELECT, POLYGON] {
        compare_original(rva);
    }
}

fn assert_captured(rva: u32, index: usize, mut input: Packet, eax: u32, expected: Packet) {
    assert_eq!(
        run(rva, &mut input),
        eax,
        "RVA {rva:#x}, vector {index}, EAX"
    );
    for (i, (actual, expected)) in input.into_iter().zip(expected).enumerate() {
        assert_eq!(actual, expected, "RVA {rva:#x}, vector {index}, word {i}");
    }
}

fn expect_pixels(p: &mut Packet, spans: &[(usize, usize, u16)]) {
    let mut pixels = get_pixels(p);
    for &(start, count, color) in spans {
        for pixel in pixels[start..start + 2 * count].chunks_exact_mut(2) {
            pixel.copy_from_slice(&color.to_le_bytes());
        }
    }
    put_pixels(p, &pixels);
}

// Captured with input TOP=2. FINISH alone and the packed writes leave
// the same logical ordering, except for the MM0 destination register.
fn expect_top_zero(p: &mut Packet, tags: u16, mm0: Option<u16>) {
    let mut stack = get_stack(p);
    stack.status = 0x4520;
    stack.tags = tags;
    stack.st.rotate_right(2);
    if let Some(color) = mm0 {
        stack.st[0] = register(u64::from(color) * 0x0001_0001_0001_0001, 0xffff);
    }
    put_stack(p, stack);
}

#[test]
fn fill_matches_captured_alignment_and_tail_results() {
    #[derive(Clone, Copy)]
    enum Return {
        Color,
        Zero,
        Duplicated,
    }
    use Return::{Color, Duplicated, Zero};

    // Captured EAX forms, indexed by destination offset and then by COUNTS.
    #[rustfmt::skip]
    const RETURNS: [[Return; 10]; 4] = [
        [Color, Color, Color, Zero, Duplicated, Duplicated, Duplicated, Zero, Duplicated, Zero],
        [Color; 10],
        [Color, Color, Color, Color, Zero, Duplicated, Duplicated, Duplicated, Zero, Duplicated],
        [Color; 10],
    ];
    for (i, input) in vectors(FILL).into_iter().enumerate() {
        let [offset, count, color] = input[..3].try_into().unwrap();
        let color16 = color as u16;
        let mut expected = input;
        expect_pixels(&mut expected, &[(offset as usize, count as usize, color16)]);
        let result = RETURNS[offset as usize][i / COLORS.len() % COUNTS.len()];
        if !matches!(result, Color) {
            expect_top_zero(&mut expected, 2, Some(color16));
        }
        let eax = match result {
            Color => color,
            Zero => 0,
            Duplicated => u32::from(color16) * 0x0001_0001,
        };
        assert_captured(FILL, i, input, eax, expected);
    }
}

#[test]
fn finish_matches_captured_top_and_tags() {
    for (i, input) in vectors(FINISH).into_iter().enumerate() {
        let mut expected = input;
        let mut stack = get_stack(&input);
        let rotation = [0, 2, 7][i / TAGS.len()];
        stack.status = [0, 0x4520, 0][i / TAGS.len()];
        stack.tags = 0xffff;
        stack.st.rotate_right(rotation);
        put_stack(&mut expected, stack);
        assert_captured(FINISH, i, input, SEED, expected);
    }
}

fn expect_flush(p: &mut Packet, resets: &[usize], spans: &[(usize, usize, u16)], mm0: Option<u16>) {
    p[65] = 0x1234_5600;
    for &row in resets {
        let start = 66 + row * 6;
        p[start..start + 2].copy_from_slice(&[i32::MAX as u32, i32::MIN as u32]);
    }
    if !spans.is_empty() {
        expect_pixels(p, spans);
        expect_top_zero(p, 0xffff, mm0);
    }
}

fn expect_default_flush(p: &mut Packet) {
    expect_flush(p, &[0, 3], &[(6, 5, 0xf000), (88, 8, 0xf003)], Some(0xf003));
}

#[test]
fn flush_matches_captured_ranges_and_object_state() {
    let returns = [
        0,
        0,
        u32::MAX,
        0,
        6,
        i32::MAX as u32,
        0xbeef_f003,
        0xbeef_f003,
        0xbeef_f000,
    ];
    for (i, input) in vectors(FLUSH).into_iter().enumerate() {
        let mut expected = input;
        match i {
            0 => expect_default_flush(&mut expected),
            1 | 2 | 5 => expect_flush(&mut expected, &[], &[], None),
            3 | 4 => expect_flush(&mut expected, &[0], &[(6, 5, 0xf000)], Some(0xf000)),
            6 => expect_flush(
                &mut expected,
                &[0, 1, 2, 3],
                &[
                    (86, 8, 0xf000),
                    (62, 4, 0xf001),
                    (36, 7, 0xf002),
                    (8, 2, 0xf003),
                ],
                Some(0xf002),
            ),
            7 => expect_flush(
                &mut expected,
                &[0, 3],
                &[(3, 5, 0xf000), (85, 8, 0xf003)],
                None,
            ),
            8 => expect_flush(&mut expected, &[0], &[(4, 2, 0xf000)], None),
            _ => unreachable!(),
        }
        assert_captured(FLUSH, i, input, returns[i], expected);
    }
}

#[test]
fn clear_matches_captured_formats_and_pitch() {
    const FORMATS: [(u16, [u32; 4]); 3] = [
        (0xac13, [0xac13, 0, 0xac13_ac13, 0]),
        (0x1234, [0x1234, 0, 0x1234_1234, 0]),
        (0x1234, [0xabcd_1234, 0, 0x1234_1234, 0]),
    ];
    for (i, input) in vectors(CLEAR).into_iter().enumerate() {
        let mut expected = input;
        let eax = match i {
            0 | 1 => SELF_VA,
            2 | 3 => {
                expect_top_zero(&mut expected, 0xffff, None);
                SELF_VA
            }
            _ => {
                let (color, returns) = FORMATS[(i - 4) / CLEAR_WIDTHS.len()];
                let case = (i - 4) % CLEAR_WIDTHS.len();
                let width = CLEAR_WIDTHS[case] as usize;
                expect_pixels(
                    &mut expected,
                    &[92, 64, 36, 8].map(|offset| (offset, width, color)),
                );
                expect_top_zero(&mut expected, 0xffff, (case != 0).then_some(color));
                returns[case]
            }
        };
        assert_captured(CLEAR, i, input, eax, expected);
    }
}

#[test]
fn unlock_matches_captured_callback_and_flush() {
    let returns = [0, 0, REPLY, REPLY, REPLY];
    for (i, input) in vectors(UNLOCK).into_iter().enumerate() {
        let mut expected = input;
        if i == 3 {
            expect_default_flush(&mut expected);
        }
        if i == 4 {
            expect_flush(&mut expected, &[], &[], None);
        }
        if i >= 2 {
            expected[6..10].copy_from_slice(&[REPLY, 1, 616, 0]);
        }
        if i != 0 {
            expected[59] = 0;
        }
        assert_captured(UNLOCK, i, input, returns[i], expected);
    }
}

#[test]
fn select_matches_captured_indices_and_dimensions() {
    // Observed offset, width and height for each accepted index.
    const SELECTED: [(u32, i32, i32); 13] = [
        (0x11e, 1, -7),
        (0x228, -7, -21),
        (0x332, -15, -35),
        (0x332, -15, -35),
        (0x14, 9, 7),
        (SEED, 0, 0),
        (SEED, 0, 0),
        (0x11e, 1, -7),
        (0x228, -7, -21),
        (0x228, -7, -21),
        (0x228, -7, -21),
        (0x228, -7, -21),
        (0x7fff_fff7, -7, -21),
    ];
    for (i, input) in vectors(SELECT).into_iter().enumerate() {
        let mut expected = input;
        let (eax, width, height) = SELECTED[i];
        if matches!(i, 0..=4 | 7 | 8) {
            expect_default_flush(&mut expected);
        }
        if !matches!(i, 5 | 6) {
            expected[44] = input[4];
            expected[60] = eax;
            expected[62] = width as u32;
            expected[63] = height as u32;
        }
        assert_captured(SELECT, i, input, eax, expected);
    }
}

#[test]
fn polygon_matches_captured_edges_and_x87_state() {
    // High mantissa word and exponent of the three touched stack slots.
    // The low mantissa words and the other slots were zero in these captures.
    type RegisterWords = (u32, u16);
    const EMPTY: RegisterWords = (0, 0);
    const RECIPROCAL_GUARD: RegisterWords = (0x8000_0000, 0x3f8a);
    const RECT_STACK: [RegisterWords; 3] = [
        (0x8000_0000, 0x4001),
        RECIPROCAL_GUARD,
        (0xc000_0000, 0x4074),
    ];
    #[rustfmt::skip]
    const EDGE_STACKS: [(u16, [RegisterWords; 3]); 15] = [
        (0x0001, [EMPTY, EMPTY, (0xffff_ff00, 0x407e)]),
        (0x0002, [EMPTY, RECIPROCAL_GUARD, (0x8000_0000, 0x3fff)]),
        (0x0122, [(0xc000_0000, 0x4000), (0x8000_0000, 0x4000), (0x8000_0000, 0x4000)]),
        (0x0122, RECT_STACK),
        (0x4022, [(0x8000_0000, 0x4001), RECIPROCAL_GUARD, (0xc000_0000, 0xc074)]),
        (0x0122, [(0x8000_0000, 0x4001), RECIPROCAL_GUARD, (0x8000_0000, 0x4076)]),
        (0x0122, [(0xc000_0000, 0x4001), RECIPROCAL_GUARD, (0x8000_0000, 0x4075)]),
        (0x0122, [(0x8000_0000, 0x4001), (0x8c00_0000, 0x4002), (0xe000_0000, 0x4000)]),
        (0x0122, [(0xc000_0000, 0x4000), RECIPROCAL_GUARD, (0xa000_0000, 0x4076)]),
        (0x0122, [EMPTY, RECIPROCAL_GUARD, (0xa000_0000, 0xc075)]),
        (0x0122, [EMPTY, RECIPROCAL_GUARD, (0xdc00_0000, 0xc078)]),
        (0x4022, [EMPTY, RECIPROCAL_GUARD, (0xc000_0000, 0xc075)]),
        (0x0122, [(0x8000_0000, 0x4000), (0x8800_0000, 0x4001), (0xe000_0000, 0x4001)]),
        (0x0122, [(0x8000_0000, 0x4001), (0x9000_0000, 0x4000), (0x9000_0000, 0x4000)]),
        (0x0122, [(0x8666_6600, 0x4000), (0xa924_9200, 0x4000), (0x9b5d_9300, 0x4001)]),
    ];

    // New left and right bounds by row for polygons on an empty surface.
    const BOUNDS: [&[(usize, [u32; 2])]; 15] = [
        &[],
        &[],
        &[(1, [2, 2]), (2, [2, 2]), (3, [2, 2])],
        &[(0, [3, 6]), (1, [3, 6]), (2, [3, 6]), (3, [3, 6])],
        &[],
        &[(0, [3, 4]), (1, [2, 5]), (2, [1, 6]), (3, [0, 7])],
        &[(0, [4, 5]), (1, [4, 7]), (2, [5, 8]), (3, [6, 9])],
        &[(0, [0, 8]), (1, [0, 11]), (2, [2, 11]), (3, [2, 11])],
        &[(0, [2, 8]), (1, [2, 8]), (2, [2, 8]), (3, [2, 8])],
        &[],
        &[],
        &[],
        &[(0, [2, 5]), (1, [0, 7]), (2, [1, 7]), (3, [3, 6])],
        &[(0, [0, 0]), (1, [1, 1]), (2, [1, 1]), (3, [2, 2])],
        &[(1, [1, 6]), (2, [3, 5]), (3, [4, 4])],
    ];

    // Left and right bounds retained in the primary span on every row.
    const PRIMARY: [[u32; 2]; 13] = [
        [3, 6],
        [3, 8],
        [3, 6],
        [3, 8],
        [2, 6],
        [3, 6],
        [3, 6],
        [1, 6],
        [3, 6],
        [2, 8],
        [3, 6],
        [3, 6],
        [3, 6],
    ];
    const SECONDARY: [[u32; 3]; 13] = [
        [EMPTY_SPAN[0], EMPTY_SPAN[1], POLYGON_COLOR],
        EMPTY_SPAN,
        EMPTY_SPAN,
        EMPTY_SPAN,
        EMPTY_SPAN,
        [2, 2, POLYGON_COLOR],
        [EMPTY_SPAN[0], EMPTY_SPAN[1], POLYGON_COLOR],
        EMPTY_SPAN,
        EMPTY_SPAN,
        EMPTY_SPAN,
        [EMPTY_SPAN[0], EMPTY_SPAN[1], 123],
        [1, 1, 123],
        [EMPTY_SPAN[0], EMPTY_SPAN[1], 123],
    ];

    for (i, input) in vectors(POLYGON).into_iter().enumerate() {
        let mut expected = input;
        let mut stack = get_stack(&input);
        let (status, registers) = match i {
            0..=14 => EDGE_STACKS[i],
            28 => (0x0122, [EMPTY, RECIPROCAL_GUARD, (0xc000_0000, 0xc074)]),
            _ => (0x0122, RECT_STACK),
        };
        stack.status = status;
        for (dst, (mantissa, exponent)) in stack.st[5..].iter_mut().zip(registers) {
            *dst = register(u64::from(mantissa) << 32, exponent);
        }
        if i == 27 {
            stack.st[0] = register(0x007b_007b_007b_007b, 0xffff);
        }
        put_stack(&mut expected, stack);

        if i < BOUNDS.len() {
            if !BOUNDS[i].is_empty() {
                expected[65] = 0x1234_5601;
            }
            for &(row, [left, right]) in BOUNDS[i] {
                let start = 66 + row * 6;
                expected[start..start + 3].copy_from_slice(&[left, right, POLYGON_COLOR]);
            }
        } else if (15..=27).contains(&i) {
            let case = i - 15;
            let [left, right] = PRIMARY[case];
            for row in expected[66..90].chunks_exact_mut(6) {
                row[..3].copy_from_slice(&[left, right, POLYGON_COLOR]);
                row[3..].copy_from_slice(&SECONDARY[case]);
            }
        }

        let painted = match i {
            15 => Some((18, 4, POLYGON_COLOR as u16)),
            21 => Some((4, 2, POLYGON_COLOR as u16)),
            25 => Some((12, 3, 123)),
            27 => Some((4, 8, 123)),
            _ => None,
        };
        if let Some((first, count, color)) = painted {
            expect_pixels(
                &mut expected,
                &[0, 28, 56, 84].map(|off| (first + off, count, color)),
            );
        }
        let eax = match i {
            0 => u32::MAX,
            15 | 21 => POLYGON_COLOR,
            20 => 2,
            25 => 123,
            26 => 1,
            _ => 0,
        };
        assert_captured(POLYGON, i, input, eax, expected);
    }
}
