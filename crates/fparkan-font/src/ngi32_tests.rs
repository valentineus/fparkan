use std::{cell::RefCell, mem, path::PathBuf, ptr, sync::Arc};

use crate::{decode_tfnt, ngi32::Font, read_u32_le, TfntGlyph};
use fparkan_nres::{decode as decode_nres, EntryId, ReadProfile};
use fparkan_x87::ngi32::font_depth;

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
const VTABLE: u32 = 0x31858;
const FONT_OFFSET: usize = 0x80;
const FONT_SIZE: usize = 0x1060;
const TEXT_OFFSET: usize = FONT_OFFSET + FONT_SIZE;
const QUERY_SENTINEL: u32 = 0xabcd_ef01;
const ARGS: [u32; 4] = [0, 0x104, u32::MAX, 2];
const NEAR: u32 = 0x3f80_0000;
const FAR: u32 = 0x42c8_0000;

fn synthetic_font() -> Font {
    Font {
        vtable: VTABLE,
        texture: 0x0123_4567,
        colors: [0x89ab_cdef; 6],
        secondary: [0x7654_3210; 6],
        glyphs: std::array::from_fn(|index| TfntGlyph {
            word0: 0x3f00_0000 + index as u32,
            word1: 0x3f40_0000 + index as u32,
            word2: 0x3f80_0000 + index as u32,
            advance: index as i32 - 128,
        }),
        fixed_width_floor: 0x1122_3344,
        vertical_extent: 0xaabb_ccdd_u32 as i32,
        spacing: 3,
        renderer: 0,
        span: 0x3f00_0000,
        mode: 0,
        depth: [0xfedc_ba98; 4],
    }
}

fn color_inputs() -> [[u32; 6]; 2] {
    std::array::from_fn(|row| {
        std::array::from_fn(|column| 0x1234_5678 + 0x1_0101 * (6 * row + column) as u32)
    })
}

#[test]
fn font_layout_matches_the_32_bit_object() {
    assert_eq!(mem::size_of::<TfntGlyph>(), 16);
    assert_eq!(mem::offset_of!(TfntGlyph, word0), 0);
    assert_eq!(mem::offset_of!(TfntGlyph, word1), 4);
    assert_eq!(mem::offset_of!(TfntGlyph, word2), 8);
    assert_eq!(mem::offset_of!(TfntGlyph, advance), 12);
    assert_eq!(mem::size_of::<Font>(), FONT_SIZE);
    assert_eq!(mem::offset_of!(Font, vtable), 0);
    assert_eq!(mem::offset_of!(Font, texture), 4);
    assert_eq!(mem::offset_of!(Font, colors), 8);
    assert_eq!(mem::offset_of!(Font, secondary), 0x20);
    assert_eq!(mem::offset_of!(Font, glyphs), 0x38);
    assert_eq!(mem::offset_of!(Font, fixed_width_floor), 0x1038);
    assert_eq!(mem::offset_of!(Font, vertical_extent), 0x103c);
    assert_eq!(mem::offset_of!(Font, spacing), 0x1040);
    assert_eq!(mem::offset_of!(Font, renderer), 0x1044);
    assert_eq!(mem::offset_of!(Font, span), 0x1048);
    assert_eq!(mem::offset_of!(Font, mode), 0x104c);
    assert_eq!(mem::offset_of!(Font, depth), 0x1050);
}

#[test]
fn font_getters_and_setters() {
    let source = synthetic_font();
    let mut font = synthetic_font();
    let address = &font as *const Font;
    assert_eq!(font.height() as u32, 0xaabb_ccdd);
    assert_eq!(font.width_floor(), 0x1122_3344);
    for (id, expected) in ARGS.into_iter().zip([1, 1, 0, 0]) {
        let mut out = Some(&source);
        assert_eq!(font.query(id, &mut out), expected);
        let object = if expected == 1 { &font } else { &source };
        assert!(ptr::eq(out.expect("query output"), object));
    }
    for arg in ARGS {
        assert!(ptr::eq(address, font.set_spacing(arg as i32)));
        assert_eq!(font.spacing, arg as i32);
        assert!(ptr::eq(address, font.set_mode(arg)));
        assert_eq!(font.mode, arg);
    }
    let [first, second] = color_inputs();
    for (mask, expected_colors, expected_secondary) in [
        (0, source.colors, source.secondary),
        (1, first.map(|word| word | 0xff00_0000), source.secondary),
        (2, source.colors, second),
        (3, first.map(|word| word | 0xff00_0000), second),
    ] {
        let mut font = synthetic_font();
        let address = &font as *const Font;
        let result = font.set_colors(
            (mask & 1 != 0).then_some(&first),
            (mask & 2 != 0).then_some(&second),
        );
        assert!(ptr::eq(address, result));
        assert_eq!(font.colors, expected_colors, "color mask {mask}");
        assert_eq!(font.secondary, expected_secondary, "color mask {mask}");
    }
}

#[derive(Debug)]
struct MeasureCase {
    mode: u32,
    spacing: i32,
    count: i32,
    text: [u8; 3],
    expected: i32,
}

fn measure_cases() -> impl Iterator<Item = MeasureCase> {
    let counts = [
        (0, 3, 0, -60),
        (1, 3, 3, -167),
        (2, 3, 3, -103),
        (0, 3, -2, -6),
        (0, 3, i32::MIN, i32::MIN),
        (0, i32::MAX, 3, 0x7fff_ff8d),
    ];
    let bytes = (0..=1).flat_map(|mode| {
        (0..=u8::MAX).map(move |byte| {
            let glyph = match (mode, byte) {
                (1, 0xa8) => 0xf0,
                (1, 0xb8) => 0xf1,
                (1, 0xc0..=0xef) => byte - 0x40,
                (1, 0xf0..=0xff) => byte - 0x10,
                _ => byte,
            };
            MeasureCase {
                mode,
                spacing: 3,
                count: 1,
                text: [byte, 0, 0],
                expected: i32::from(glyph) - 125,
            }
        })
    });
    counts
        .into_iter()
        .map(|(mode, spacing, count, expected)| MeasureCase {
            mode,
            spacing,
            count,
            text: *b"A\0\xcf",
            expected,
        })
        .chain([
            MeasureCase {
                mode: 1,
                spacing: 3,
                count: 0,
                text: *b"\0A\xcf",
                expected: 0,
            },
            MeasureCase {
                mode: 0,
                spacing: i32::MAX,
                count: 1,
                text: *b"\xcf\0A",
                expected: 0x8000_004e_u32 as i32,
            },
        ])
        .chain(bytes)
}

#[test]
fn measures_count_and_mode_vectors() {
    for case in measure_cases() {
        let mut font = synthetic_font();
        font.mode = case.mode;
        font.spacing = case.spacing;
        let text = if case.count < 0 { &[][..] } else { &case.text };
        assert_eq!(font.measure(text, case.count), case.expected, "{case:?}");
    }
}

// RVA 0x11320. Near, far, argument, EAX, stored far, depth[3].
#[rustfmt::skip]
const DEPTH_CASES: [[u32; 6]; 8] = [
    [NEAR,        FAR,         0x3f00_0000, 0x3f00_2900, FAR,         0x3f01_47ae],
    [0,           FAR,         0xbf80_0000, 0xbf80_6800, FAR,         0x3f80_0000],
    [0x8000_0000, FAR,         0xc000_0000, 0xc000_6800, FAR,         0x3f80_0000],
    [0xc000_0000, FAR,         0xbf80_0000, 0xbf80_2800, FAR,         0xbf81_47ae],
    [0x7fc1_2345, FAR,         0x3f80_0000, 0x3f80_6d01, FAR,         0x7fc1_2345],
    [NEAR,        0x7f81_2345, 0x4012_3456, 0x4012_6d01, 0x7fc1_2345, 0x7fc1_2345],
    [1,           FAR,         0x4000_0000, 0x4000_2902, FAR,         0xff80_0000],
    [0x4040_0000, 0x40e0_0000, 0x4000_0000, 0x4000_2900, 0x40e0_0000, 0xbd43_0c31],
];

#[test]
fn font_depth_preserves_original_bits() {
    for [near, far, arg, eax, stored_far, z] in DEPTH_CASES {
        let mut font = synthetic_font();
        let result = font_depth(&[near, far], arg, &mut font.depth);
        assert_eq!(
            result, eax,
            "near={near:#010x} far={far:#010x} arg={arg:#010x}"
        );
        assert_eq!(font.depth, [near, stored_far, arg, z]);
    }
}

fn put_u32(packet: &mut [u8], offset: usize, value: u32) {
    packet[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn serialize_font(font: &Font, packet: &mut [u8]) {
    let mut offset = FONT_OFFSET;
    let mut write = |word| {
        put_u32(packet, offset, word);
        offset += 4;
    };
    write(font.vtable);
    write(font.texture);
    for word in font.colors.into_iter().chain(font.secondary) {
        write(word);
    }
    for glyph in &font.glyphs {
        for word in [glyph.word0, glyph.word1, glyph.word2, glyph.advance as u32] {
            write(word);
        }
    }
    for word in [
        font.fixed_width_floor as u32,
        font.vertical_extent as u32,
        font.spacing as u32,
        font.renderer,
        font.span,
        font.mode,
    ]
    .into_iter()
    .chain(font.depth)
    {
        write(word);
    }
    assert_eq!(offset, TEXT_OFFSET);
}

fn packet(arg: u32, color_mask: u32, planes: [u32; 2], text: &[u8]) -> Vec<u8> {
    let mut packet = vec![0xa5; TEXT_OFFSET + text.len()];
    put_u32(&mut packet, 0, arg);
    put_u32(&mut packet, 4, color_mask);
    put_u32(&mut packet, 8, QUERY_SENTINEL);
    put_u32(&mut packet, 0x38, planes[0]);
    put_u32(&mut packet, 0x3c, planes[1]);
    for (index, word) in color_inputs().into_iter().flatten().enumerate() {
        put_u32(&mut packet, 0x40 + 4 * index, word);
    }
    packet[TEXT_OFFSET..].copy_from_slice(text);
    packet
}

fn compare_font(
    rva: u32,
    vectors: impl IntoIterator<Item = (Font, Vec<u8>)>,
    apply: impl Fn(&mut Font, &mut [u8]) -> u32,
) {
    let (fonts, inputs): (Vec<_>, Vec<_>) = vectors
        .into_iter()
        .map(|(font, mut packet)| {
            serialize_font(&font, &mut packet);
            (font, packet)
        })
        .unzip();
    let fonts = RefCell::new(fonts.into_iter());
    oracle::compare_abi("Ngi32.dll", rva, VTABLE, "tfnt", &inputs, |packet| {
        let mut font = fonts.borrow_mut().next().expect("font for packet");
        let result = apply(&mut font, packet);
        serialize_font(&font, packet);
        result
    });
}

#[test]
#[ignore = "requires original GOG Ngi32.dll and the Windows x86 oracle"]
fn compares_font_getters_and_setters_with_original() {
    let args = |args: &[u32]| {
        args.iter()
            .map(|&arg| (synthetic_font(), packet(arg, 0, [NEAR, FAR], &[])))
            .collect::<Vec<_>>()
    };
    compare_font(0x10d60, args(&ARGS), |font, packet| {
        let mut out = None;
        let result = font.query(read_u32_le(packet, 0), &mut out);
        if let Some(object) = out {
            assert!(ptr::eq(object, font));
            put_u32(packet, 8, FONT_OFFSET as u32);
        }
        result
    });
    compare_font(
        0x10cc0,
        (0..4).map(|mask| (synthetic_font(), packet(0, mask, [NEAR, FAR], &[]))),
        |font, packet| {
            let address = &*font as *const Font;
            let mask = read_u32_le(packet, 4);
            let first = std::array::from_fn(|index| read_u32_le(packet, 0x40 + index * 4));
            let second = std::array::from_fn(|index| read_u32_le(packet, 0x58 + index * 4));
            let result = font.set_colors(
                (mask & 1 != 0).then_some(&first),
                (mask & 2 != 0).then_some(&second),
            );
            assert!(ptr::eq(address, result));
            FONT_OFFSET as u32
        },
    );
    compare_font(0x10d50, args(&[0]), |font, _| font.height() as u32);
    compare_font(0x10dd0, args(&[0]), |font, _| font.width_floor() as u32);
    compare_font(0x10db0, args(&ARGS), |font, packet| {
        let address = &*font as *const Font;
        assert!(ptr::eq(
            address,
            font.set_spacing(read_u32_le(packet, 0) as i32)
        ));
        FONT_OFFSET as u32
    });
    compare_font(0x11380, args(&ARGS), |font, packet| {
        let address = &*font as *const Font;
        assert!(ptr::eq(address, font.set_mode(read_u32_le(packet, 0))));
        FONT_OFFSET as u32
    });
}

#[test]
#[ignore = "requires original GOG Ngi32.dll and the Windows x86 oracle"]
fn compares_font_measurement_and_depth_with_original() {
    let measurements = measure_cases().map(|case| {
        let mut font = synthetic_font();
        font.mode = case.mode;
        font.spacing = case.spacing;
        let text = if case.count < 0 { &[][..] } else { &case.text };
        (font, packet(case.count as u32, 0, [NEAR, FAR], text))
    });
    compare_font(0x10de0, measurements, |font, packet| {
        font.measure(&packet[TEXT_OFFSET..], read_u32_le(packet, 0) as i32) as u32
    });
    let depths = DEPTH_CASES
        .map(|[near, far, arg, ..]| (synthetic_font(), packet(arg, 0, [near, far], &[])));
    compare_font(0x11320, depths, |font, packet| {
        let planes = [read_u32_le(packet, 0x38), read_u32_le(packet, 0x3c)];
        font_depth(&planes, read_u32_le(packet, 0), &mut font.depth)
    });
}

#[test]
#[ignore = "requires GOG ui/font.lib, Ngi32.dll and the Windows x86 oracle"]
fn measures_original_ui_fonts_in_both_modes() {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let bytes = std::fs::read(root.join("ui/font.lib")).expect("read ui/font.lib");
    let fonts = decode_nres(Arc::from(bytes), ReadProfile::Strict).expect("decode ui/font.lib");
    let expected = [
        [20, 18],
        [20, 18],
        [26, 23],
        [16, 14],
        [16, 14],
        [22, 20],
        [14, 12],
        [14, 12],
        [18, 16],
    ];
    assert_eq!(fonts.entry_count(), expected.len());
    let mut vectors = Vec::new();
    for (index, widths) in expected.into_iter().enumerate() {
        let payload = fonts.payload(EntryId(index as u32)).expect("font payload");
        let tfnt = decode_tfnt(Arc::from(payload)).expect("decode Tfnt payload");
        let mut bitmap = crate::BitmapFont::prepare(&tfnt).unwrap();
        assert_eq!(bitmap.line_metrics("AП").unwrap()[0] as i32, widths[1]);
        for (mode, width) in widths.into_iter().enumerate() {
            let mut font = synthetic_font();
            font.glyphs = tfnt.glyphs;
            font.fixed_width_floor = tfnt.header.fixed_width_floor;
            font.vertical_extent = tfnt.header.vertical_extent;
            font.spacing = tfnt.header.character_spacing;
            font.span = tfnt.header.word_0c_bits;
            font.mode = mode as u32;
            bitmap.set_mode(font.mode);
            assert_eq!(bitmap.line_metrics("AП").unwrap()[0] as i32, width);
            assert_eq!(
                font.measure(b"A\xcf", 2),
                width,
                "font entry {index}, mode {mode}"
            );
            vectors.push((font, packet(2, 0, [NEAR, FAR], b"A\xcf")));
        }
    }
    compare_font(0x10de0, vectors, |font, packet| {
        font.measure(&packet[TEXT_OFFSET..], read_u32_le(packet, 0) as i32) as u32
    });
}
