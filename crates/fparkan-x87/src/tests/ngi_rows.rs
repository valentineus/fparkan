use crate::{
    ngi32::{blur, polygon, rows},
    oracle::compare_abi,
    X87Stack,
};

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
type Packet = [u32; 160];

const FILL: u32 = 0x1d640;
const FINISH: u32 = 0x24bb0;
const FLUSH: u32 = 0x10740;
const LOCK: u32 = 0x107b0;
const CLEAR: u32 = 0x10a40;
const UNLOCK: u32 = 0x10b30;
const SELECT: u32 = 0x10b80;
const POLYGON: u32 = 0x103f0;
const BLUR: u32 = 0x25d70;
const BLUR_SURFACE: u32 = 0x10ae0;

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

enum BlurPixels {
    Gradient,
    Alpha,
    Ramp,
    White,
}

fn blur_packet(
    width: u32,
    height: u32,
    direction: u32,
    edits: &[(usize, i32)],
    pattern: BlurPixels,
) -> Packet {
    let mut p = packet(&[(33, 0x1234_5600)]);
    p[4] = direction;
    p[62] = width;
    p[63] = height;
    for &(i, word) in edits {
        p[32 + i] = word as u32;
    }
    let pixels: [u16; 64] = std::array::from_fn(|i| match pattern {
        BlurPixels::Gradient => 0xe739_u16.wrapping_add(0x9bd7_u16.wrapping_mul(i as u16)),
        BlurPixels::Alpha => (((i / 32 * 3 + i % 32 * 7) % 16) as u16) << 12,
        BlurPixels::Ramp => ((i % 16) as u16) << 12,
        BlurPixels::White => u16::MAX,
    });
    for (dst, pair) in p[122..154].iter_mut().zip(pixels.chunks_exact(2)) {
        *dst = u32::from(pair[0]) | (u32::from(pair[1]) << 16);
    }
    p
}

fn vectors(rva: u32) -> Vec<Packet> {
    use BlurPixels::{Alpha, Gradient, Ramp, White};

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
        LOCK => {
            let input = |index, dirty, edits: &[(usize, i32)], (pointer, pitch, hr)| {
                let mut p = packet(&[(12, index), (27, 0), (33, 0x1234_5600 + dirty)]);
                for &(word, value) in edits {
                    p[32 + word] = value as u32;
                }
                p[..2].copy_from_slice(&[pointer, pitch as u32]);
                p[5] = hr;
                p
            };
            let success = (488, 512, 0);
            vec![
                input(-1, 0, &[], success),
                input(0, 0, &[], success),
                input(1, 1, &[(27, 488)], success),
                input(0, 1, &[(13, 0)], success),
                input(1, 1, &[(27, 488), (13, 0)], success),
                input(0, 1, &[], (0, 0, 0x8000_4005)),
                input(1, 0, &[], (488, -512, 0x8000_4005)),
                input(0, 1, &[(29, 77)], (488, 28, REPLY)),
                input(-2, 1, &[(10, -3)], success),
                input(-2, 0, &[], success),
                input(1, 0, &[(27, 488)], success),
                input(0, 0, &[], (0, 42, 0)),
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
        BLUR => [
            blur_packet(1, 4, 1, &[], Gradient),
            blur_packet(6, 1, 0, &[], Gradient),
        ]
        .into_iter()
        .chain((2..=10).flat_map(|width| {
            [0, 1].map(move |direction| blur_packet(width, 4, direction, &[], Gradient))
        }))
        .chain([
            blur_packet(8, 4, u32::MAX, &[(28, 91), (29, -28)], Gradient),
            blur_packet(6, 3, 1, &[(28, 1), (29, 17)], Gradient),
            blur_packet(9, 4, 1, &[], White),
            blur_packet(32, 2, 0, &[(28, 0), (29, 64)], Alpha),
            blur_packet(32, 2, 1, &[(28, 0), (29, 64)], Alpha),
            blur_packet(4, 4, 0, &[(28, 0), (29, 8)], Ramp),
            blur_packet(4, 4, 1, &[(28, 0), (29, 8)], Ramp),
        ])
        .collect(),
        BLUR_SURFACE => vec![
            blur_packet(8, 4, 1, &[(27, 0)], Gradient),
            blur_packet(8, 4, 1, &[(13, 0)], Gradient),
            blur_packet(8, 4, 1, &[], Gradient),
            blur_packet(8, 4, 1, &[(33, 0x1234_5601)], Gradient),
            blur_packet(8, 4, 0, &[(33, 0x1234_5601)], Gradient),
            blur_packet(1, 4, 1, &[], Gradient),
            blur_packet(5, 1, 1, &[], Gradient),
            blur_packet(1, 4, 1, &[(33, 0x1234_5601)], Gradient),
            blur_packet(
                8,
                4,
                0x8000_0000,
                &[(28, 88), (29, -28), (33, 0x1234_5601)],
                Gradient,
            ),
        ],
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
        LOCK => {
            let records: [[u32; 8]; 4] =
                std::array::from_fn(|i| p[90 + i * 8..98 + i * 8].try_into().unwrap());
            let mut last = p[6];
            let eax = rows::lock(
                &mut obj,
                SELF_VA,
                &mut row_data,
                &mut pixels,
                &mut stack,
                &records,
                RECORDS_BASE,
                &mut last,
                |receiver, rect, desc, flags, event| {
                    let mut initial_desc = [0; 31];
                    initial_desc[0] = 124;
                    assert_eq!(*desc, initial_desc);
                    assert_eq!((rect, event), (0, 0));
                    p[7] += 1;
                    p[8] = receiver;
                    p[9] = flags;
                    desc[9] = p[0];
                    desc[4] = p[1];
                    p[5]
                },
            );
            p[6] = last;
            eax
        }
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
        BLUR => blur::blur(
            &mut pixels,
            obj[28],
            obj[29],
            obj[30],
            obj[31],
            p[4],
            p[3],
            &mut stack,
        ),
        BLUR_SURFACE => rows::blur_surface(&mut obj, &mut row_data, &mut pixels, p[4], &mut stack),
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
    for rva in [
        FILL,
        FINISH,
        FLUSH,
        LOCK,
        CLEAR,
        UNLOCK,
        SELECT,
        POLYGON,
        BLUR,
        BLUR_SURFACE,
    ] {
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
fn lock_matches_captured_callback_and_selection() {
    // Observed surface offset, width and height after the selection call.
    const SELECTED: [(u32, i32, i32); 12] = [
        (0x1406, 1, -7),
        (0x2614, -7, -21),
        (0x332, -15, -35),
        (0x228, -7, -21),
        (0x332, -15, -35),
        (0x14, -7, -21),
        (0xffff_c822, -15, -35),
        (0x228, -7, -21),
        (0x4, 7, 4),
        (0x1f8, 9, 7),
        (0x332, -15, -35),
        (0x332, -7, -21),
    ];
    for (i, input) in vectors(LOCK).into_iter().enumerate() {
        let mut expected = input;
        if matches!(i, 2 | 7) {
            expect_default_flush(&mut expected);
        }
        if !matches!(i, 2 | 3 | 4 | 10) {
            expected[6..10].copy_from_slice(&[input[5], 1, 616, 0x821]);
            expected[59] = input[0];
            expected[61] = input[1];
        }
        let (offset, width, height) = SELECTED[i];
        expected[60] = offset;
        expected[62] = width as u32;
        expected[63] = height as u32;
        assert_captured(LOCK, i, input, 0xec, expected);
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

type PixelSpans = &'static [(usize, &'static [u16])];

// The three forward rows from the width-10 gradient vector. The
// narrower forward captures match shorter prefixes of these rows.
#[rustfmt::skip]
const FORWARD_GRADIENT: [[u16; 9]; 3] = [
    [0x67a7, 0x8786, 0xa759, 0x7738, 0x5a47, 0x7aa6, 0x96b5, 0xa688, 0x8a67],
    [0x7575, 0x8544, 0xa857, 0x8876, 0x5889, 0x78a8, 0x9877, 0x7856, 0x4765],
    [0x7737, 0x9646, 0xa6a5, 0x8ab4, 0x6a87, 0x8666, 0x9639, 0x7958, 0x59a7],
];

// Byte offsets and captured ARGB4444 values that differ after the reverse pass.

#[rustfmt::skip]
const REVERSE_GRADIENT: [PixelSpans; 9] = [
    // Width 2
    &[
        (36, &[0x8786]),
        (64, &[0x8544]),
        (92, &[0x9646]),
    ],
    // Width 3
    &[
        (36, &[0x8765, 0xa759]),
        (64, &[0x9636, 0xa857]),
        (92, &[0x8647, 0xa6a5]),
    ],
    // Width 4
    &[
        (34, &[0x7675, 0x9656, 0xa64a]),
        (62, &[0x7545, 0x9655, 0xa886]),
        (90, &[0x7627, 0x9766, 0xb7c4]),
    ],
    // Width 5
    &[
        (36, &[0x8656, 0x8757, 0x6835]),
        (64, &[0x9645, 0x9885, 0x6775]),
        (92, &[0x8755, 0xa6b5, 0x69a5]),
    ],
    // Width 6
    &[
        (36, &[0x9656, 0x8747, 0x6857, 0x5a69]),
        (64, &[0x9655, 0x9775, 0x6986, 0x699a]),
        (92, &[0x9766, 0xa7b6, 0x5995, 0x5a77]),
    ],
    // Width 7
    &[
        (34, &[0x7675, 0x9656, 0x8757, 0x6857, 0x6987, 0x78b4]),
        (62, &[0x7545, 0x9655, 0x9885, 0x6986, 0x6887, 0x8685]),
        (90, &[0x7627, 0x9766, 0xa6b5, 0x5995, 0x6a75, 0x9654]),
    ],
    // Width 8
    &[
        (36, &[0x8656, 0x8757, 0x6857, 0x6987, 0x8896, 0x9597]),
        (64, &[0x9645, 0x9885, 0x6986, 0x6887, 0x8767, 0x9859]),
        (92, &[0x8755, 0xa6b5, 0x5995, 0x6a75, 0x8745, 0x872a]),
    ],
    // Width 9
    &[
        (36, &[0x9656, 0x8747, 0x6857, 0x6987, 0x8896, 0x8776, 0xa777]),
        (64, &[0x9655, 0x9775, 0x6986, 0x6887, 0x8767, 0x8757, 0x5744]),
        (92, &[0x9766, 0xa7b6, 0x5995, 0x6a75, 0x8745, 0x9629, 0x7857]),
    ],
    // Width 10
    &[
        (34, &[0x7675, 0x9656, 0x8757, 0x6857, 0x6987, 0x8896, 0x8776, 0x7766, 0x5a56]),
        (62, &[0x7545, 0x9655, 0x9885, 0x6986, 0x6887, 0x8767, 0x8757, 0x5866, 0x5887]),
        (90, &[0x7627, 0x9766, 0xa6b5, 0x5995, 0x6a75, 0x8745, 0x9629, 0x8878, 0x69c8]),
    ],
];

#[rustfmt::skip]
const BLUR_LAYOUT_PIXELS: [PixelSpans; 7] = [
    // Negative pitch, unaligned offset
    &[
        (11, &[0x4876, 0x4688, 0x955b, 0xb577, 0x8994, 0x6995]),
        (35, &[0x5987, 0x38a7, 0x5797, 0x8768, 0x9669, 0x7688, 0x6687, 0x7766]),
        (63, &[0x5785, 0x76a8, 0x8598, 0x8769, 0x6768, 0x5787, 0x6687, 0xa85a]),
        (91, &[0xa596, 0xb4a6, 0x878a, 0x666a, 0x3986, 0x5896, 0xa779]),
    ],
    // Odd pitch and offset
    &[
        (1, &[0x95a8, 0xca69, 0x885a, 0x7558, 0x7795]),
        (18, &[0x7898, 0x6a9a, 0x8869, 0x7648, 0x8568, 0x67b7]),
        (39, &[0x3989, 0x5647, 0xa659, 0x879b]),
    ],
    // All channels saturated
    &[],
    // Width 32, forward pass
    &[
        (0, &[
            0x5000, 0x8000, 0x7000, 0xa000, 0x9000, 0x8000, 0x7000, 0x6000,
            0x9000, 0x8000, 0x7000, 0x6000, 0x9000, 0x8000, 0x7000, 0x6000,
            0x5000, 0x8000, 0x7000, 0xa000, 0x9000, 0x8000, 0x7000, 0x6000,
            0x9000, 0x8000, 0x7000, 0x6000, 0x9000, 0x8000, 0x7000,
        ]),
    ],
    // Width 32, both passes
    &[
        (68, &[
            0x7000, 0x6000, 0xa000, 0x9000, 0x8000, 0x7000, 0x7000, 0x7000,
            0x6000, 0x5000, 0x5000, 0x9000, 0x8000, 0x7000, 0x6000, 0x6000,
            0x6000, 0x6000, 0xa000, 0x9000, 0x8000, 0x7000, 0x7000, 0x7000,
            0x6000, 0x5000, 0x5000, 0x9000, 0x8000, 0x8000,
        ]),
    ],
    // Packed rows, forward pass
    &[
        (0, &[0x2000, 0x3000, 0x4000]),
        (8, &[0x6000, 0x7000, 0x8000]),
        (16, &[0xa000, 0xb000, 0xc000]),
    ],
    // Packed rows, both passes
    &[
        (10, &[0x4000, 0x5000, 0x5000]),
        (18, &[0x8000, 0x9000, 0x9000]),
        (26, &[0xb000, 0xc000, 0xd000]),
    ],
];

#[rustfmt::skip]
const DIRTY_BLUR_PIXELS: [PixelSpans; 3] = [
    // Flushed rows, both passes
    &[
        (4, &[0x7484, 0xb331, 0xc515, 0x9304, 0xa434, 0xa794, 0x96b5]),
        (32, &[0x7575, 0x8544, 0xa423, 0x9635, 0x8545, 0x8676, 0x8796, 0x9597]),
        (60, &[0xb424, 0xc214, 0xa434, 0xa654, 0x9666, 0x8567, 0x9556, 0xa758]),
        (92, &[0xd113, 0xd223, 0xd223, 0xc124, 0xd114, 0xc415]),
    ],
    // Flushed rows, forward pass
    &[
        (4, &[0x7484, 0xb331, 0xc515, 0x9304, 0xa434, 0xa794, 0x96b5]),
        (32, &[0x7575, 0x8544, 0xa857, 0x8876, 0x5889, 0x78a8, 0x9877]),
        (60, &[0xb424, 0xc214, 0xc343, 0xd563, 0xa356, 0xb146, 0xc325]),
    ],
    // Flushed rows, negative pitch
    &[
        (8, &[0xc213, 0xc204, 0xc104, 0xc224, 0xd223, 0xe235]),
        (32, &[0xb143, 0xb333, 0x9534, 0x9636, 0x8546, 0x8666, 0x9666, 0xa858]),
        (60, &[0x7575, 0x8544, 0xa332, 0xa654, 0x9665, 0x7567, 0x8667, 0x973a]),
        (88, &[0xa436, 0xc212, 0xc342, 0xd561, 0xa355, 0x9346, 0x9639]),
    ],
];

#[rustfmt::skip]
const FORWARD_GRADIENT_MMX: [[u64; 5]; 3] = [
    [0xfdf0_a6a5_9646_7737, 0x5060_a0a0_9040_7030, 0x1002_0914_1206_0a18, 0x171a_140e_1004_0d08, 0xfdf0_0000_0000_0000], // 4
    [0xd175_8666_6a87_8ab4, 0x4020_8060_6080_80b0, 0x080c_100e_1810_1002, 0x120a_0e0f_0a14_171a, 0xd175_0000_0000_0000], // 7
    [0xa4fa_59a7_7958_9639, 0x3060_50a0_7050_9030, 0x0e16_1708_101a_080c, 0x0c1a_0810_1504_120a, 0xa4fa_0000_0000_0000], // 10
];

#[rustfmt::skip]
const REVERSE_GRADIENT_MMX: [[u64; 5]; 6] = [
    [0xa64a_9656_7675_7575, 0xa040_9050_7070_3040, 0x0a1a_0f10_0c0a_0c0c, 0x1608_140a_100c_0d11, 0x0000_0000_0000_7575], // 4
    [0x6835_8757_9656_8544, 0x6030_8050_9050_4030, 0x1208_0f0e_0f10_0c0a, 0x0904_0f0a_140a_100c, 0x0000_0000_0000_8544], // 5
    [0x5a69_6857_8757_a857, 0x5060_6050_8050_5020, 0x1916_1210_0f0e_0f10, 0x0c0e_0a0c_0f0a_140a, 0x0000_0000_0000_a857], // 6
    [0x8757_9656_7675_7575, 0x8050_9050_7070_3040, 0x0f0e_0f10_0c0a_0c0c, 0x0f0a_140a_100c_0d11, 0x0000_0000_0000_7575], // 7
    [0x6857_8757_9656_8544, 0x6050_8050_9050_4030, 0x1210_0f0e_0f10_0c0a, 0x0a0c_0f0a_140a_100c, 0x0000_0000_0000_8544], // 8
    [0x6987_6857_8757_a857, 0x6080_6050_8050_5020, 0x120e_1210_0f0e_0f10, 0x0e14_0a0c_0f0a_140a, 0x0000_0000_0000_a857], // 9
];

#[rustfmt::skip]
const BLUR_LAYOUT_MMX: [[u64; 5]; 7] = [
    [0x6768_8769_8698_76a8, 0x6060_8060_8090_4050, 0x100e_0e12_1012_0a0e, 0x0a0f_100b_1010_1214, 0x0000_0000_0000_76a8], // Negative pitch, unaligned offset
    [0x67b7_8568_7648_6747, 0x60b0_8060_7040_3020, 0x0f0d_0d0f_0a11_0f11, 0x0a1e_1010_1109_0e09, 0x0000_0000_0000_6747], // Odd pitch and offset
    [0xffff_ffff_ffff_ffff, 0xf0f0_f0f0_f0f0_7070, 0x1e1e_1e1e_1e1e_1e1e, 0x1e1e_1e1e_1e1e_1e1e, 0x0000_0000_0000_ffff], // All channels saturated
    [0x2000_8000_9000_6000, 0x1000_8000_9000_6000, 0x0000_0000_0000_0000, 0x0700_1900_0b00_0d00, 0x2000_0000_0000_0000], // Width 32, forward pass
    [0xa000_6000_6000_a000, 0xa000_6000_6000_4000, 0x0000_0000_0000_0000, 0x1800_1200_0800_1200, 0x0000_0000_0000_a000], // Width 32, both passes
    [0xb000_c000_b000_a000, 0x6000_c000_b000_a000, 0x0000_0000_0000_0000, 0x1a00_1800_1600_1400, 0xb000_0000_0000_0000], // Packed rows, forward pass
    [0x5000_5000_4000_6000, 0x5000_5000_4000_2000, 0x0000_0000_0000_0000, 0x0a00_0c00_0a00_0800, 0x0000_0000_0000_6000], // Packed rows, both passes
];

#[rustfmt::skip]
const DIRTY_BLUR_MMX: [[u64; 5]; 3] = [
    [0x8545_9635_a534_8544, 0x8040_9030_a030_4010, 0x0c0d_0b0a_0d0c_0805, 0x0f0b_1107_1606_1307, 0x0000_0000_0000_8544], // Both passes
    [0xd175_b146_a356_d563, 0x7010_b040_a050_d060, 0x0108_0511_090a_0d03, 0x1c07_1209_180c_1e0f, 0xd175_0000_0000_0000], // Forward pass
    [0x9665_a654_a433_8544, 0x9060_a050_a030_5010, 0x0b0e_0d07_0b09_0706, 0x0f0d_150d_1609_1405, 0x0000_0000_0000_8544], // Negative pitch
];

fn expect_blur_spans(p: &mut Packet, spans: &[(usize, &[u16])]) {
    let mut pixels = get_pixels(p);
    for &(offset, words) in spans {
        for (dst, word) in pixels[offset..offset + words.len() * 2]
            .chunks_exact_mut(2)
            .zip(words)
        {
            dst.copy_from_slice(&word.to_le_bytes());
        }
    }
    put_pixels(p, &pixels);
}

fn expect_blur_stack(p: &mut Packet, tags: u16, mm0_to_mm4: &[u64]) {
    let mut stack = get_stack(p);
    stack.st.rotate_right(usize::from((stack.status >> 11) & 7));
    stack.status = 0x4520;
    stack.tags = tags;
    let mm5 = if p[4] != 0 && tags == 0xffff {
        0xffff_ffff_ffff_0000
    } else {
        0x0000_ffff_ffff_ffff
    };
    let mm6 = if p[62] == 1 {
        0x0f0f_0f0f_0f0f_0f0f
    } else {
        0xf0f0_f0f0_f0f0_f0f0
    };
    stack.st[5] = register(mm5, 0xffff);
    stack.st[6] = register(mm6, 0xffff);
    stack.st[7] = register(0x0f0f_0f0f_0f0f_0f0f, 0xffff);
    for (slot, &mm) in stack.st.iter_mut().zip(mm0_to_mm4) {
        *slot = register(mm, 0xffff);
    }
    put_stack(p, stack);
}

fn expect_blur_gradient(p: &mut Packet, width: usize) {
    let offsets = [4, 32, 60];
    let spans =
        std::array::from_fn::<_, 3, _>(|row| (offsets[row], &FORWARD_GRADIENT[row][..width - 1]));
    expect_blur_spans(p, &spans);

    let reverse = p[4] != 0;
    if reverse {
        expect_blur_spans(p, REVERSE_GRADIENT[width - 2]);
    }
    let mm0_to_mm4: &[u64] = match (width, reverse) {
        (2 | 3, _) => &[],
        // The width-ten capture ends with the same registers as width seven.
        (10, true) => &REVERSE_GRADIENT_MMX[3],
        (_, true) => &REVERSE_GRADIENT_MMX[width - 4],
        (_, false) => &FORWARD_GRADIENT_MMX[(width - 4) / 3],
    };
    expect_blur_stack(p, 0xffff, mm0_to_mm4);
}

#[test]
fn blur_matches_captured_pixels_and_mmx_state() {
    for (i, input) in vectors(BLUR).into_iter().enumerate() {
        let mut expected = input;
        match i {
            // The width-one and height-one paths retain the packed register tags.
            0 | 1 => expect_blur_stack(&mut expected, 0xa800, &[]),
            2..=19 => expect_blur_gradient(&mut expected, input[62] as usize),
            _ => {
                let layout = i - 20;
                // The two-pass alpha and ramp captures share the forward changes.
                if matches!(layout, 4 | 6) {
                    expect_blur_spans(&mut expected, BLUR_LAYOUT_PIXELS[layout - 1]);
                }
                expect_blur_spans(&mut expected, BLUR_LAYOUT_PIXELS[layout]);
                expect_blur_stack(&mut expected, 0xffff, &BLUR_LAYOUT_MMX[layout]);
            }
        }
        let eax = if i == 0 { SEED } else { 0 };
        assert_captured(BLUR, i, input, eax, expected);
    }
}

#[test]
fn blur_surface_matches_captured_guards_and_flush_order() {
    for (i, input) in vectors(BLUR_SURFACE).into_iter().enumerate() {
        let mut expected = input;
        match i {
            0 | 1 => {}
            2 => expect_blur_gradient(&mut expected, 8),
            3 | 4 | 8 => {
                let dirty = if i == 8 {
                    expect_flush(
                        &mut expected,
                        &[0, 3],
                        &[(90, 5, 0xf000), (4, 8, 0xf003)],
                        Some(0xf003),
                    );
                    2
                } else {
                    expect_default_flush(&mut expected);
                    i - 3
                };
                expect_blur_spans(&mut expected, DIRTY_BLUR_PIXELS[dirty]);
                expect_blur_stack(&mut expected, 0xffff, &DIRTY_BLUR_MMX[dirty]);
            }
            5 | 6 => expect_blur_stack(&mut expected, 0xa800, &[]),
            7 => {
                expect_default_flush(&mut expected);
                expect_blur_stack(&mut expected, 0xa802, &[]);
            }
            _ => unreachable!(),
        }
        let eax = if matches!(i, 5 | 7) { input[59] } else { 0 };
        assert_captured(BLUR_SURFACE, i, input, eax, expected);
    }
}
