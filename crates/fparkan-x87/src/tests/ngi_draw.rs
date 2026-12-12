use std::cell::Cell;

use crate::{ngi32::draw::draw, oracle::compare_abi, X87Stack};

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
const DRAW: u32 = 0x75e0;
const CASES: usize = 43;
const CANARY: u32 = 0xa5a5_a5a5;
const DRAW_ERROR: u32 = 0x8876_01c2;
const VERTEX_OFFSET: usize = 608;
const INDEX_OFFSET: usize = 736;
type Packet = [u32; 404];

fn draw_packet(case: usize) -> Packet {
    let mut words = [CANARY; 404];
    let flags = match case {
        0..32 => case as u32,
        41 => u32::MAX,
        _ => 8,
    };
    words[..9].copy_from_slice(&[
        u32::from(case != 0),
        4,
        flags,
        3,
        if case % 2 == 0 { 0 } else { 3 },
        0x8000_4005,
        if case % 3 == 0 { DRAW_ERROR } else { 0 },
        0x0065_4321,
        0,
    ]);
    words[32..54].fill(0);
    words[33] = 0xffff;
    words[96] = 0;
    words[105] = 480;
    words[106] = 3;
    words[108] = (case as i32 % 4 - 1) as u32;
    words[119] = 0xf300_01ff;
    let records = [
        [0, 0x3f80_0000, 0, 0x3f80_0000],
        [0x3e80_0000, 0x3f00_0000, 0x3e00_0000, 0x3e80_0000],
        [0x3dcc_cccd, 0x3eaa_aaab, 0xbf80_0000, 0x3f80_0001],
        [0x3f40_0000, 0x3e80_0000, 0x3f00_0000, 0x3f00_0000],
    ];
    let uv = [
        [0x3f80_0000, 0x3f7f_ffff],
        [0xbe80_0000, 0x4000_0000],
        [0x3eaa_aaab, 0x8000_0000],
        [0x7f80_0000, 0xff80_0000],
    ];
    for (i, (record, coordinates)) in records.into_iter().zip(uv).enumerate() {
        words[124 + 8 * i..128 + 8 * i].copy_from_slice(&record);
        words[158 + 8 * i..160 + 8 * i].copy_from_slice(&coordinates);
    }
    words[184..186].copy_from_slice(&[0x0001_0000, 0x0002_0002]);
    words[218] = 384;
    words[400] = if case & 2 != 0 {
        (case as u32 >> 4) & 1
    } else {
        u32::MAX
    };
    words[285] = if case & 1 != 0 {
        if case & 4 != 0 {
            1
        } else {
            2
        }
    } else {
        u32::MAX
    };
    words[399] = if case & 4 != 0 {
        1 - (case as u32 & 1)
    } else {
        u32::MAX
    };
    match case {
        32 => words[218] = 0,
        33 => words[119] = 0xf300_00ff,
        34 => {
            words[105] = 16;
            words[108] = (-2_i32) as u32;
        }
        35 => words[3] = 0,
        36 => words[3] = u32::MAX,
        37 => {
            words[3] = 1;
            words[32] = 0x3800;
        }
        38 => words[3] = 4,
        39 => {
            words[158..160].copy_from_slice(&[1, 0x7f81_2345]);
            words[3] = 1;
        }
        40 => {
            words[158..160].copy_from_slice(&[0x7f7f_ffff, 0xff7f_ffff]);
            words[125] = 0x4000_0000;
            words[127] = 0x4000_0000;
            words[3] = 1;
        }
        41 => {
            words[4] = u32::MAX;
            words[119] = 0x0000_8000;
            words[1] = 6;
        }
        42 => {
            words[218] = 0;
            words[2] = 0;
        }
        _ => {}
    }
    words
}

fn read_words<const N: usize>(packet: &[u8], start: usize) -> [u32; N] {
    std::array::from_fn(|i| u32::from_le_bytes(packet[(start + i) * 4..][..4].try_into().unwrap()))
}

fn put_words(packet: &mut [u8], start: usize, words: &[u32]) {
    for (dst, word) in packet[start * 4..].chunks_exact_mut(4).zip(words) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
}

fn run_draw(packet: &mut [u8]) -> u32 {
    let [device, primitive, flags, count, index_count, set_reply, draw_reply, mut hresult] =
        read_words(packet, 0);
    let [status, tags] = read_words(packet, 32);
    let mut stack = X87Stack {
        status: status as u16,
        tags: tags as u16,
        st: std::array::from_fn(|i| packet[136 + i * 10..][..10].try_into().unwrap()),
    };
    let texture = read_words(packet, 96);
    let records: [[u32; 8]; 4] = std::array::from_fn(|i| read_words(packet, 120 + i * 8));
    let mut vertices: [[u32; 8]; 4] = std::array::from_fn(|i| read_words(packet, 152 + i * 8));
    let indices: [u16; 16] = std::array::from_fn(|i| {
        u16::from_le_bytes(packet[INDEX_OFFSET + i * 2..][..2].try_into().unwrap())
    });
    let vertices_ptr = vertices.as_ptr();
    let indices_ptr = indices.as_ptr();
    let mut states: [u32; 7] = read_words(packet, 8);
    let draw_output = Cell::new(None);
    let record_draw = |parameters, observed: &[[u32; 8]]| {
        assert_eq!(observed.as_ptr(), vertices_ptr);
        let observed: [[u32; 8]; 4] = observed.try_into().unwrap();
        assert!(draw_output.replace(Some((parameters, observed))).is_none());
        draw_reply
    };
    let mut renderer = read_words(packet, 192);
    let eax = draw(
        &mut renderer,
        device != 0,
        &mut hresult,
        &mut stack,
        &texture,
        &records,
        primitive,
        flags,
        &mut vertices,
        count,
        &indices,
        index_count,
        |state, value| {
            assert!(draw_output.get().is_none());
            let pos = 1 + states[0] as usize * 2;
            states[pos..pos + 2].copy_from_slice(&[state, value]);
            states[0] += 1;
            set_reply
        },
        |primitive, fvf, vertices, count, flags| {
            record_draw(
                [
                    0x64,
                    primitive,
                    fvf,
                    VERTEX_OFFSET as u32,
                    count,
                    0,
                    0,
                    flags,
                ],
                vertices,
            )
        },
        |primitive, fvf, vertices, count, indices, index_count, flags| {
            assert_eq!(indices.as_ptr(), indices_ptr);
            record_draw(
                [
                    0x68,
                    primitive,
                    fvf,
                    VERTEX_OFFSET as u32,
                    count,
                    INDEX_OFFSET as u32,
                    index_count,
                    flags,
                ],
                vertices,
            )
        },
    );
    if let Some((parameters, observed)) = draw_output.get() {
        assert_eq!(observed, vertices);
        put_words(packet, 15, &parameters);
    }
    put_words(packet, 7, &[hresult]);
    put_words(packet, 8, &states);
    put_words(packet, 32, &[stack.status.into(), stack.tags.into()]);
    packet[136..216].copy_from_slice(stack.st.as_flattened());
    put_words(packet, 152, vertices.as_flattened());
    put_words(packet, 192, &renderer);
    eax
}

fn captured_uv(case: usize, expected: &mut Packet) {
    const BASE: [u32; 6] = [
        0x3f80_0000,
        0x3f7f_ffff,
        0xbe80_0000,
        0x4000_0000,
        0x3eaa_aaab,
        0,
    ];
    const FIRST: [u32; 6] = [
        0x3f40_0000,
        0x3ec0_0000,
        0x3e00_0000,
        0x3f20_0000,
        0x3ed5_5556,
        0x3e00_0000,
    ];
    const SECOND: [u32; 6] = [
        0x3edd_ddde,
        0,
        0x3c88_8888,
        0x3f80_0002,
        0x3e58_2d84,
        0xbf80_0000,
    ];
    const THIRD: [u32; 6] = [
        0x3f80_0000,
        0x3f80_0000,
        0x3f30_0000,
        0x3fc0_0000,
        0x3f55_5555,
        0x3f00_0000,
    ];
    const REMAPPED: [(u32, u32, &[u32]); 4] = [
        (0, 0, &BASE),
        (0x20, 0x3ffc_8000, &FIRST),
        (0x20, 0xbfff_8000, &SECOND),
        (0x20, 0x3ffe_8000, &THIRD),
    ];
    // Final x87 status, tail of the saved registers and transformed coordinates.
    let (status, st_tail, uv) = match case {
        1..=31 => REMAPPED[case % 4],
        37 => (0x3820, 0x3ffd_c000, &FIRST[..2]),
        38 => (0x20, 0xffff_8000, &SECOND[..]),
        39 => {
            expected[52] = 0x4500_0000;
            (0x23, 0x7fff_c123, &[0x3f40_0000, 0x7fc1_2345][..])
        }
        40 => {
            expected[52] = 0xff00_0000;
            (0x0228, 0xc07f_ffff, &[0x7f80_0000, 0xff80_0000][..])
        }
        41 => REMAPPED[1],
        _ => return,
    };
    expected[32] = status;
    expected[53] = st_tail;
    for (i, pair) in uv.chunks_exact(2).enumerate() {
        expected[158 + i * 8..160 + i * 8].copy_from_slice(pair);
    }
}

fn captured_output(case: usize, expected: &mut Packet) -> u32 {
    if case == 0 {
        return 0;
    }
    // Each pair of bits corresponds to one state in call order. Zero means
    // no callback. Nonzero entries are one greater than the recorded value.
    #[rustfmt::skip]
    const STATES: [u8; CASES] = [
        0x00, 0x11, 0x2c, 0x10, 0x09, 0x01, 0x08, 0x00,
        0x2d, 0x11, 0x2c, 0x10, 0x09, 0x01, 0x08, 0x00,
        0x2e, 0x12, 0x2c, 0x10, 0x0a, 0x02, 0x08, 0x00,
        0x2e, 0x12, 0x2c, 0x10, 0x0a, 0x02, 0x08, 0x00,
        0x2d, 0x21, 0x2c, 0x20, 0x0d, 0x2d, 0x0c, 0x2c,
        0x2d, 0x1a, 0x2c,
    ];
    let mut calls = 0;
    for (i, (state, word)) in [(0x89, 400), (0x16, 285), (0x88, 399)]
        .into_iter()
        .enumerate()
    {
        let field = u32::from((STATES[case] >> (2 * i)) & 3);
        if field != 0 {
            let value = field - 1;
            expected[9 + calls * 2..11 + calls * 2].copy_from_slice(&[state, value]);
            expected[word] = value;
            calls += 1;
        }
    }
    expected[8] = calls as u32;

    let (slot, indices, index_count) = match case {
        41 => (0x68, 736, u32::MAX),
        _ if case % 2 == 0 => (0x64, 0, 0),
        _ => (0x68, 736, 3),
    };
    let primitive = if case == 41 { 6 } else { 4 };
    let fvf = match case {
        1..=7 | 42 => 0x1e2,
        16..=23 => 0x112,
        _ => 0x1c4,
    };
    let count = match case {
        35 => 0,
        36 => u32::MAX,
        37 | 39 | 40 => 1,
        38 => 4,
        _ => 3,
    };
    expected[15..23].copy_from_slice(&[slot, primitive, fvf, 608, count, indices, index_count, 0]);
    captured_uv(case, expected);
    let eax = if case % 3 == 0 { DRAW_ERROR } else { 0 };
    expected[7] = eax;
    eax
}

#[test]
fn draw_matches_captured_state() {
    for case in 0..CASES {
        let mut expected = draw_packet(case);
        let mut actual = expected.map(u32::to_le_bytes);
        let eax = captured_output(case, &mut expected);
        assert_eq!(run_draw(actual.as_flattened_mut()), eax, "case {case}, EAX");
        for (i, (actual, expected)) in actual
            .map(u32::from_le_bytes)
            .into_iter()
            .zip(expected)
            .enumerate()
        {
            assert_eq!(actual, expected, "case {case}, packet DWORD {i}");
        }
    }
}

// iron3d.dll +0x3f64b -> +0x8fc73, first unlit frame from page6.
// The UI atlas has no Page chunk. One control case enables a second UV transform.
fn indicator_frame(case: usize) -> Packet {
    let mut p = [0; 404];
    p[..5].copy_from_slice(&[1, 5, 0x0c, 4, 0]);
    p[33] = 0xffff;
    p[105] = 480;
    p[108] = if case == 2 { 0 } else { u32::MAX };
    p[119] = if case == 2 { 0x100 } else { 0 };
    p[132..136].copy_from_slice(&[0x3e80_0000, 0x3f00_0000, 0x3e00_0000, 0x3e80_0000]);
    p[218] = 384;
    p[285] = if case == 1 { 1 } else { 2 };
    p[399] = u32::from(case == 1);
    p[400] = u32::from(case != 1);
    // services.dll +0x4610 produces scale Y 0x3fa00001 at 800x600.
    let (x, y) = if case == 4 {
        // First strip submitted by FParkan at 1280x1024, with an empty HUD cache.
        p[132..136].fill(0);
        p[285] = u32::MAX;
        p[399] = u32::MAX;
        p[400] = u32::MAX;
        ([0x43de_0000, 0x43f0_0000], [0x4474_ccce, 0x4481_1112])
    } else if case == 3 {
        ([0x435e_0000, 0x4370_0000], [0x43e5_8000, 0x43f2_0000])
    } else {
        ([0x438a_c000, 0x4396_0000], [0x440f_7001, 0x4417_4001])
    };
    for (i, v) in p[152..184].chunks_exact_mut(8).enumerate() {
        v.copy_from_slice(&[
            x[i / 2],
            y[i % 2],
            0,
            0x3f80_0000,
            u32::MAX,
            0xff00_0000,
            [0x3f4a_8000, 0x3f5b_0000][i / 2],
            [0x3f1a_8000, 0x3f2e_0000][i % 2],
        ]);
    }
    p
}

#[test]
fn indicator_strip_matches_captured_draws() {
    for case in 0..5 {
        let mut expected = indicator_frame(case);
        let mut bytes = expected.map(u32::to_le_bytes);
        if case != 1 {
            expected[8..15].copy_from_slice(&[3, 0x89, 0, 0x16, 1, 0x88, 1]);
            expected[285] = 1;
            expected[399] = 1;
            expected[400] = 0;
        }
        expected[15..23].copy_from_slice(&[0x64, 5, 0x1c4, 608, 4, 0, 0, 0]);
        if case == 2 {
            expected[53] = 0x3ffd_9700;
            for (i, v) in expected[152..184].chunks_exact_mut(8).enumerate() {
                v[6] = [0x3f25_4000, 0x3f2d_8000][i / 2];
                v[7] = [0x3e8d_4000, 0x3e97_0000][i % 2];
            }
        }
        assert_eq!(run_draw(bytes.as_flattened_mut()), 0);
        assert_eq!(bytes.map(u32::from_le_bytes), expected, "indicator {case}");
    }
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn draw_matches_original() {
    let inputs: Vec<_> = (0..CASES)
        .map(draw_packet)
        .chain((0..5).map(indicator_frame))
        .map(|packet| packet.map(u32::to_le_bytes).as_flattened().to_vec())
        .collect();
    compare_abi("Ngi32.dll", DRAW, 0x3a464, "ngidraw", &inputs, run_draw);
}
