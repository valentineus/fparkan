use crate::{
    ngi32::projection::{project, world_matrix},
    oracle::compare_abi,
    X87Stack,
};

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
const WORLD_MATRIX: u32 = 0x8660;
const PROJECT: u32 = 0x10820;
const CANARY: u32 = 0xa5a5_a5a5;
const CASES: usize = 31;
const VERTICES: usize = 640;
const POINTS: usize = 768;
const INDICES: usize = 832;
const PIXELS: usize = 488;

type DrawPacket = [u8; 864];
type MatrixPacket = [u8; 0x898];

fn read_word(packet: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(packet[i * 4..][..4].try_into().unwrap())
}

fn read_words<const N: usize>(packet: &[u8], start: usize) -> [u32; N] {
    std::array::from_fn(|i| read_word(packet, start + i))
}

fn put_words(packet: &mut [u8], start: usize, words: &[u32]) {
    for (dst, word) in packet[start * 4..].chunks_exact_mut(4).zip(words) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
}

fn draw_packet(case: usize) -> DrawPacket {
    let mut words = [CANARY; 216];
    let mut vertices: [[f32; 3]; 4] = [
        [-0.5, -0.5, 0.0],
        [0.125, -0.5, 0.0],
        [-0.5, 0.5, 0.0],
        [0.125, 0.5, 0.0],
    ];
    let mut matrix: [f32; 16] = std::array::from_fn(|i| if i % 5 == 0 { 1.0 } else { 0.0 });
    let mut world = matrix;
    world[3] = 0.25;
    world[7] = 0.25;
    words[..8].copy_from_slice(&[3, 3, 0xafbc_deff, 16, 0, 0x1f80, 0, 424]);
    words[10..32].fill(0);
    words[11] = 0xffff;
    for (i, value) in [
        (11, 64),
        (13, 1),
        (22, 4),
        (24, POINTS as u32),
        (25, 264),
        (26, 8),
        (27, PIXELS as u32),
        (28, 4),
        (29, 28),
        (30, 8),
        (31, 4),
        (32, 2),
        (33, 0x1234_5600),
    ] {
        words[32 + i] = value;
    }
    for span in words[66..90].chunks_exact_mut(3) {
        span.copy_from_slice(&[0x7fff_ffff, 0x8000_0000, 0xdead]);
    }
    let mut indices = [0_u16, 1, 2, 1, 3, 2];
    if matches!(case, 7..=11 | 15 | 20 | 22) {
        words[6] = 1;
    }
    match case {
        0 => words[45] = 0,
        1 => {
            words[59] = 0;
            words[45] = 0xabcd;
        }
        2 => words[..2].fill(0),
        3 => words[1] = 0,
        5 | 9 => indices[..3].copy_from_slice(&[0, 2, 1]),
        6 | 10 => indices[2] = 1,
        8 => words[7] = 0,
        11 => words[1] = 1,
        12 => {
            // The original accumulates X, Z, Y and projects X to 16.
            matrix[1] = 1.0;
            matrix[2] = 1.0;
            vertices[0] = [16_777_216.0, -16_777_216.0, 1.0];
            words[62] = 32;
            words[1] = 0;
        }
        13 => {
            words[56] = 0;
            words[58] = 0;
        }
        14 => words[58] = 1,
        15 => {
            words[..2].copy_from_slice(&[4, 6]);
            words[58] = 4;
        }
        16 => {
            words[..2].copy_from_slice(&[4, 4]);
            words[3] = 12;
        }
        17 => words[3] = 0,
        18 => {
            words[3] = (-16_i32) as u32;
            words[4] = 32;
            indices[..3].copy_from_slice(&[2, 1, 0]);
        }
        19 => {
            words[1] = 2;
            words[2] = 0xff00_0000;
            words[10] = 0x5520;
        }
        20 => {
            words[5] = 0x9f80;
            words[6] = 0x100;
            matrix[0] = 0.12345678;
            world[0] = 1.3333333;
            world[5] = 0.66666666;
        }
        21 => {
            for row in words[66..90].chunks_exact_mut(6) {
                row[..3].copy_from_slice(&[1, 6, 0x5678]);
            }
            words[60] = 88;
            words[61] = (-28_i32) as u32;
        }
        22 => {
            words[1] = 0;
            words[62] = u32::MAX;
            words[63] = 0x8000_0101;
        }
        23 => {
            words[1] = 0;
            words[3] = 13;
            words[4] = 1;
            matrix[0] = f32::INFINITY;
        }
        24 => {
            words[..2].copy_from_slice(&[4, 6]);
            indices[..3].copy_from_slice(&[0, 2, 1]);
            words[56] = 0;
            words[58] = 0;
        }
        25 => {
            words[2] = 0;
            words[3] = 17;
            words[4] = 3;
        }
        26 => {
            words[1] = 0;
            words[2] = u32::MAX;
            vertices[0] = [1.5, 0.0, 0.0];
            matrix[..3].copy_from_slice(&[f32::MAX, 1.0, 1.0]);
        }
        27 => {
            words[10] = 0x3800;
            words[58] = 3;
        }
        28 => matrix[0] = f32::from_bits(0x7fc0_0000),
        29 => {
            words[..2].copy_from_slice(&[4, 6]);
            words[3] = 12;
            words[6] = 0x8000_0000;
            matrix[0] = 0.5;
            matrix[3] = -0.125;
            matrix[5] = 0.875;
            matrix[7] = 0.25;
            world[3] = -0.125;
            world[7] = -0.125;
        }
        30 => {
            // AutoDemo tick 2, Terrain+0x30f60. Isolate the four recorded
            // vertices of r_l_01.msh batch 31 before the first index read.
            words[..4].copy_from_slice(&[4, 0, 0xff000000, 12]);
            words[6] = 1;
            words[62..64].fill(64);
            matrix = [
                0xba4f185b, 0xbd41a613, 0xbe328aff, 0x42190f79, 0x3e38f74d, 0xbb45cf3c, 0xaeb90485,
                0xc2a84bd4, 0xbc7f1785, 0xbf6e8773, 0x3e816422, 0x443b276a, 0, 0, 0, 0x3f800000,
            ]
            .map(f32::from_bits);
            world = [
                0xbf76a77e, 0x3e891446, 0, 0x43ef8fde, 0xbe891446, 0xbf76a77e, 0, 0x4446fd04, 0, 0,
                0x3f800000, 0x3fcfb9c3, 0, 0, 0, 0x3f800000,
            ]
            .map(f32::from_bits);
            vertices = [
                [0x3e2b0156, 0x3de88de2, 0xbd4df627],
                [0x3e2b0157, 0x3e90c70d, 0x3bf7fdf0],
                [0x3e6eb826, 0xbe430c49, 0x3bf83cf3],
                [0x3e6eb826, 0xbe430c49, 0x3bf83cf3],
            ]
            .map(|p| p.map(f32::from_bits));
        }
        _ => {}
    }
    words[90..106].copy_from_slice(&matrix.map(f32::to_bits));
    words[106..122].copy_from_slice(&world.map(f32::to_bits));
    let mut packet = [0; 864];
    put_words(&mut packet, 0, &words);
    let [count, _, _, stride, start, ..] = words;
    for (i, vertex) in vertices.into_iter().take(count as usize).enumerate() {
        let offset = VERTICES + start.wrapping_add((i as u32).wrapping_mul(stride)) as usize;
        put_words(&mut packet[offset..], 0, &vertex.map(f32::to_bits));
    }
    for (dst, index) in packet[INDICES..].chunks_exact_mut(2).zip(indices) {
        dst.copy_from_slice(&index.to_le_bytes());
    }
    packet
}

fn run_draw(packet: &mut [u8]) -> u32 {
    let [count, index_count, color, stride, start, mut mxcsr, flag, world_va] =
        read_words(packet, 0);
    let mut stack = X87Stack {
        status: read_word(packet, 10) as u16,
        tags: read_word(packet, 11) as u16,
        st: std::array::from_fn(|i| packet[48 + i * 10..][..10].try_into().unwrap()),
    };
    let mut obj = read_words(packet, 32);
    let mut rows: [[u32; 6]; 4] = std::array::from_fn(|i| read_words(packet, 66 + i * 6));
    let matrix = read_words(packet, 90).map(f32::from_bits);
    let world = read_words(packet, 106).map(f32::from_bits);
    let mut pixels: [u8; 128] = packet[PIXELS..][..128].try_into().unwrap();
    let mut points: Vec<[f32; 2]> = (0..obj[26] as usize)
        .map(|i| read_words(packet, POINTS / 4 + i * 2).map(f32::from_bits))
        .collect();
    let indices: [u16; 16] = std::array::from_fn(|i| {
        u16::from_le_bytes(packet[INDICES + i * 2..][..2].try_into().unwrap())
    });
    let eax = project(
        &mut obj,
        &mut rows,
        &mut pixels,
        &mut stack,
        &mut points,
        POINTS as u32,
        color,
        &matrix,
        flag,
        world_va,
        &world,
        &mut mxcsr,
        |offset| {
            let offset = VERTICES + start.wrapping_add(offset) as usize;
            read_words(&packet[offset..], 0).map(f32::from_bits)
        },
        stride,
        count,
        &indices,
        index_count,
    );
    put_words(packet, 5, &[mxcsr]);
    put_words(packet, 10, &[stack.status.into(), stack.tags.into()]);
    packet[48..128].copy_from_slice(stack.st.as_flattened());
    put_words(packet, 32, &obj);
    put_words(packet, 66, rows.as_flattened());
    packet[PIXELS..][..128].copy_from_slice(&pixels);
    for (i, point) in points.into_iter().enumerate() {
        put_words(packet, POINTS / 4 + i * 2, &point.map(f32::to_bits));
    }
    eax
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn projection_matches_original() {
    let inputs: Vec<_> = (0..CASES).map(|case| draw_packet(case).to_vec()).collect();
    compare_abi(
        "Ngi32.dll",
        PROJECT,
        0x3a0b4,
        "ngiproject",
        &inputs,
        run_draw,
    );
}

// Captured coordinates grouped by identical output. The tail of the points
// allocation retains its original bytes when the vertex count is smaller.
fn captured_points(case: usize) -> &'static [u32] {
    const IDENTITY: [u32; 8] = [0, 0, 0x40a00000, 0, 0, 0x40800000, 0x40a00000, 0x40800000];
    const TRANSLATED: [u32; 8] = [
        0x40000000, 0x3f800000, 0x40e00000, 0x3f800000, 0x40000000, 0x40a00000, 0x40e00000,
        0x40a00000,
    ];
    match case {
        0..=2 => &[],
        7 | 9..=11 => &TRANSLATED[..6],
        12 => &[
            0x41800000, 0xcc800000, 0x40800000, 0, 0x41800000, 0x40800000,
        ],
        15 => &TRANSLATED,
        16 | 24 => &IDENTITY,
        17 => &[0, 0x40800000, 0, 0x40800000, 0, 0x40800000],
        20 => &[
            0x4065a99d, 0x3fd55555, 0x408d2b31, 0x3fd55555, 0x4065a99d, 0x408aaaab,
        ],
        22 => &[
            0x4e800000, 0x4e000001, 0x4f600000, 0x4e000001, 0x4e800000, 0x4f200001,
        ],
        23 => &[0xff800000, 0, 0x7f800000, 0, 0xff800000, 0x40800000],
        26 => &[
            0x7f800000, 0x40000000, 0x7f7fffff, 0, 0xff800000, 0x40800000,
        ],
        28 => &[0x7fc00000, 0, 0x7fc00000, 0, 0x7fc00000, 0x40800000],
        29 => &[
            0x3f000000, 0x3f500000, 0x40400000, 0x3f500000, 0x3f000000, 0x408a0000, 0x40400000,
            0x408a0000,
        ],
        30 => &[
            0x41fa6ab2, 0x41f11c52, 0x41f92e35, 0x41f58d71, 0x41eea5ef, 0x41e343d4, 0x41eea5ef,
            0x41e343d4,
        ],
        _ => &IDENTITY[..6],
    }
}

fn captured_rows(case: usize, expected: &mut DrawPacket) {
    const FULL: [Option<[u32; 2]>; 4] = [Some([0, 4]), Some([0, 3]), Some([0, 2]), Some([0, 1])];
    let bounds = match case {
        4 | 8 | 13 | 14 | 19 | 21 | 25 | 27 => FULL,
        7 | 11 => [None, Some([2, 6]), Some([2, 5]), Some([2, 4])],
        15 => [None, Some([2, 7]), Some([2, 7]), Some([2, 7])],
        16 => [Some([0, 5]); 4],
        20 => [None, None, Some([4, 4]), Some([4, 4])],
        24 => [Some([4, 5]), Some([3, 5]), Some([2, 5]), Some([1, 5])],
        28 => [Some([0, 0]); 4],
        29 => [None, Some([0, 3]), Some([0, 3]), Some([0, 3])],
        _ => return,
    };
    let color = match case {
        19 => 0xf000,
        25 => 0,
        _ => 0xabdf,
    };
    if case != 21 {
        put_words(expected, 65, &[0x1234_5601]);
    }
    for (i, bound) in bounds.into_iter().enumerate() {
        if let Some([left, right]) = bound {
            put_words(expected, 66 + i * 6, &[left, right, color]);
        }
    }
    if case == 21 {
        for row in 0..4 {
            // The new triangle flushes the six old pixels in each row, even
            // though its own span is smaller. This vector uses negative pitch.
            let offset = PIXELS + 6 + row * 28;
            for pixel in expected[offset..][..12].chunks_exact_mut(2) {
                pixel.copy_from_slice(&0x5678_u16.to_le_bytes());
            }
            put_words(expected, 71 + row * 6, &[0x5678]);
        }
    }
}

fn captured_stack(case: usize, expected: &mut DrawPacket) {
    // Nonzero DWORDs of the saved 80-bit registers, relative to ST(0).
    const PROJECTED: &[(usize, u32)] = &[(16, 0x80000000), (17, 0x3ffe), (19, 0x40018000)];
    const TRIANGLE: &[(usize, u32)] = &[(14, 0x40018000), (16, 0xa0000000), (17, 0xbffe)];
    const DEGENERATE: &[(usize, u32)] = &[
        (14, 0x4001a000),
        (16, 0x80000000),
        (17, 0x3f8a),
        (19, 0xc075a000),
    ];
    const SECOND_TRIANGLE: &[(usize, u32)] = &[
        (14, 0x40018000),
        (16, 0x80000000),
        (17, 0x3f8a),
        (19, 0x4075a000),
    ];
    #[rustfmt::skip]
    let (status, registers): (u32, &[(usize, u32)]) = match case {
        0 | 1 => (0, &[]),
        2 => (0, &[(19, 0x40018000)]),
        3 | 23 => (0, PROJECTED),
        4 | 8 | 13 | 14 | 21 | 25 => (0x0122, TRIANGLE),
        5 | 9 => (0, &[(14, 0x4001a000), (16, 0xa0000000), (17, 0x4003)]),
        6 | 10 => (0x4022, DEGENERATE),
        7 | 11 => (0x0122, &[(14, 0x40018000), (16, 0xa8000000), (17, 0x4000), (19, 0x40008000)]),
        12 => (0x0020, PROJECTED),
        15 => (0x0122, &[(14, 0x40018000), (16, 0x80000000), (17, 0x3f8a), (19, 0xc075a000)]),
        16 | 24 => (0x0122, SECOND_TRIANGLE),
        17 => (0x4002, &[(16, 0x80000000), (17, 0x3f8a)]),
        18 => (0, &[(17, 0x8000), (19, 0xc003a000)]),
        19 => (0x1122, TRIANGLE),
        20 => (0x0122, &[(13, 0xac000000), (14, 0x4000aaaa), (16, 0xe25ed000), (17, 0x4000),
                          (18, 0x9d000000), (19, 0x4000e5a9)]),
        22 => (0x0020, &[(16, 0x80000000), (17, 0x3ffe), (18, 0x01000000), (19, 0x401ea000)]),
        26 => (0x0028, PROJECTED),
        27 => (0x3922, TRIANGLE),
        28 => (0x0123, &[(14, 0x40018000), (16, 0xc0000000), (17, 0x7fff), (19, 0x7fffc000)]),
        29 => (0x0122, &[(14, 0x4000e000), (16, 0x80000000), (17, 0x3f8a), (19, 0x4072f000)]),
        30 => (0x0020, &[(16, 0x9fff9e00), (17, 0xbff8), (18, 0xd4000000), (19, 0x4003e343)]),
        _ => unreachable!(),
    };
    put_words(expected, 10, &[status, 0xffff]);
    for &(i, word) in registers {
        put_words(expected, 12 + i, &[word]);
    }
    if case == 21 {
        put_words(expected, 12, &[0x5678_5678, 0x5678_5678, 0xffff]);
    }
}

#[test]
fn projection_matches_captured_state() {
    for case in 0..CASES {
        let mut actual = draw_packet(case);
        let mut expected = actual;
        let eax = if case == 1 { 0xabcd } else { 0 };

        // Growth from zero and one point, plus reuse of equally sized or
        // larger old buffers. Keep the allocation pointer in packet-relative form.
        match case {
            13 | 24 => put_words(
                &mut expected,
                56,
                &[POINTS as u32, 264, read_word(&actual, 0)],
            ),
            14 => put_words(&mut expected, 58, &[3]),
            _ => {}
        }
        if case == 20 {
            put_words(&mut expected, 5, &[0x9fa0]);
        } else if case == 30 {
            put_words(&mut expected, 5, &[0x1fa0]);
        }
        put_words(&mut expected, POINTS / 4, captured_points(case));
        captured_rows(case, &mut expected);
        captured_stack(case, &mut expected);
        assert_eq!(run_draw(&mut actual), eax, "case {case}, EAX");
        for (word, (actual, expected)) in actual
            .chunks_exact(4)
            .zip(expected.chunks_exact(4))
            .enumerate()
        {
            assert_eq!(actual, expected, "case {case}, packet DWORD {word}");
        }
    }
}

fn matrix_vectors() -> impl Iterator<Item = (MatrixPacket, u32)> {
    [0, 1, 0x100, 0x8000_0000, u32::MAX]
        .into_iter()
        .flat_map(|flag| {
            [0, 0x100, 0xfedc_ba98].map(|ptr| {
                let mut packet = [0xa5; 0x898];
                put_words(&mut packet, 0x7f0 / 4, &[ptr]);
                put_words(&mut packet, 0x890 / 4, &[flag]);
                (packet, if flag == 0 { 0 } else { ptr })
            })
        })
}

fn run_matrix(packet: &mut [u8]) -> u32 {
    world_matrix(read_word(packet, 0x890 / 4), read_word(packet, 0x7f0 / 4))
}

#[test]
fn world_matrix_matches_captured_pointer_and_preserves_object() {
    for (case, (packet, eax)) in matrix_vectors().enumerate() {
        let mut actual = packet;
        assert_eq!(run_matrix(&mut actual), eax, "case {case}, EAX");
        assert_eq!(actual, packet, "case {case}, object");
    }
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn world_matrix_matches_original() {
    let inputs: Vec<_> = matrix_vectors()
        .map(|(packet, _)| packet.to_vec())
        .collect();
    compare_abi(
        "Ngi32.dll",
        WORLD_MATRIX,
        0x3a0b4,
        "ngiproject",
        &inputs,
        run_matrix,
    );
}
