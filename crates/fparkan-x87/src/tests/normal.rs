use crate::arealmap::normal::{xy, xy_copy, xyz, Inverse, Normalize};
use crate::ngi32::normal::*;
use crate::oracle::compare_abi;
use crate::terrain::packet_distance;

mod refined;

// Ngi32.dll RVA 0x39df8 after the loop at 0x2ec0. Entry 64 is overwritten with 255.
pub(super) const TABLE: [u32; 128] = [
    106, 103, 100, 98, 95, 92, 90, 87, 85, 83, 80, 78, 76, 74, 72, 70, 68, 66, 64, 62, 60, 58, 56,
    54, 52, 51, 49, 47, 46, 44, 42, 41, 39, 38, 36, 35, 33, 32, 31, 29, 28, 26, 25, 24, 22, 21, 20,
    19, 17, 16, 15, 14, 13, 12, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 255, 252, 248, 244, 240, 237, 233,
    230, 226, 223, 220, 217, 214, 211, 208, 205, 202, 199, 196, 193, 191, 188, 185, 183, 180, 178,
    176, 173, 171, 168, 166, 164, 162, 160, 158, 155, 153, 151, 149, 147, 145, 143, 142, 140, 138,
    136, 134, 133, 131, 129, 127, 126, 124, 122, 121, 119, 118, 116, 115, 113, 112, 110, 109, 107,
];
pub(super) const INVERSE: [(u32, Inverse); 2] = [(0x24660, rsqrt_24660), (0x1d6d0, rsqrt_1d6d0)];
const NORMAL: [(u32, Normalize); 4] = [
    (0x246b0, normalize_246b0),
    (0x1fdd0, normalize_1fdd0),
    (0x1d7b0, normalize_1d7b0),
    (0x1d7f0, normalize_1d7f0),
];
pub(super) const VECTORS: &[[u32; 3]] = &[
    [0x00000000, 0x00000000, 0x00000000],
    [0x80000000, 0x80000000, 0x80000000],
    [0x40400000, 0x40800000, 0x41400000],
    [0xbf800000, 0xc0000000, 0xc0400000],
    [0x3f800000, 0x00000000, 0x00000000],
    [0x358637bc, 0x358637bc, 0x358637bc],
    [0x358637bd, 0x00000000, 0x00000000],
    [0x00000000, 0x358637bd, 0x00000000],
    [0x00000000, 0x00000000, 0x358637bd],
    [0x3a83126e, 0x00000000, 0x00000000],
    [0x3a83126f, 0x00000000, 0x00000000],
    [0x3a831270, 0x00000000, 0x00000000],
    [0x00000001, 0x80000001, 0x007fffff],
    [0x00800000, 0x00000000, 0x00000000],
    [0x7f7fffff, 0x7f7fffff, 0xff7fffff],
    [0x7f800000, 0x00000000, 0x00000000],
    [0xff800000, 0x00000000, 0x00000000],
    [0x7fc01234, 0x40400000, 0x00000000],
    [0x00000000, 0x7f807777, 0x00000000],
    [0x00000000, 0x00000000, 0xffc05432],
    [0x7f800123, 0xffc0ffff, 0x7fc08888],
    [0x4028dabc, 0x41124567, 0xbcc0abcd],
    [0x3f7fffff, 0x00000001, 0x80000001],
    [0x80000001, 0x00000000, 0x3f800000],
    [0xc0000000, 0x00000001, 0x3f800000],
    [0x3fe00000, 0xbf000000, 0x40100000],
    [0x3a83126e, 0x34b504f3, 0x41100000], // x² + y² rounds to the threshold.
    [0x40000000, 0x00000000, 0x00000000],
    [0x3f000000, 0x3f000000, 0x3f000000],
    [0x41000000, 0x40400000, 0x3f800000],
    [0x3f800000, 0x00000000, 0x80800000],
    [0x007fffff, 0x00000000, 0x00000000],
];

fn packet(target: u32, input: usize, mode: u32) -> Vec<u8> {
    let mut bytes = vec![0xa5; 564];
    for (field, word) in bytes
        .chunks_exact_mut(4)
        .zip([target, mode, 0x12345678].into_iter().chain(VECTORS[input]))
    {
        field.copy_from_slice(&word.to_le_bytes());
    }
    bytes[52..].fill(0);
    bytes
}

fn run(entry: u32, bytes: &mut [u8]) -> u32 {
    let mut header = [0u32; 9];
    for (word, field) in header.iter_mut().zip(bytes.chunks_exact(4)) {
        *word = u32::from_le_bytes(field.try_into().unwrap());
    }
    let [target, mut mode, mut scratch, x, y, z, a, b, c] = header;
    let mut v = [x, y, z];
    let mut out = [a, b, c];
    let inverse = || INVERSE.iter().find(|f| f.0 == target).unwrap().1;
    let normal = || NORMAL.iter().find(|f| f.0 == target).unwrap().1;
    let mut result = 0;
    let status = match entry {
        0x17760 => {
            // Cross-check the live caller of +0x2c against the in-place XY
            // calculation on a separate copy. Both clear short vectors.
            out = v;
            result = 24;
            xy(&mut out, inverse(), &mut scratch, &TABLE, &mut mode)
        }
        0x177d0 => {
            let destination = out.as_ptr();
            let (returned, sw) = xy_copy(&mut out, &v, inverse(), &mut scratch, &TABLE, &mut mode);
            assert_eq!(returned.as_ptr(), destination);
            result = 24;
            sw
        }
        0x17840 => xy(&mut v, inverse(), &mut scratch, &TABLE, &mut mode),
        0x178a0 => xyz(&mut v, normal(), &mut scratch, &TABLE, &mut mode),
        0x246a0 => {
            let (value, sw) = packet_distance(
                v.map(f32::from_bits),
                out.map(f32::from_bits),
                &mut scratch,
                &mut mode,
            );
            bytes[38..48].copy_from_slice(&value);
            sw
        }
        0x1d690 => {
            let (value, sw) = rsqrt_1d690(x, &mut scratch, &mut mode);
            bytes[38..48].copy_from_slice(&value);
            sw
        }
        0x24660 | 0x1d6d0 => {
            let (value, sw) = inverse()(x, &mut scratch, &TABLE, &mut mode);
            bytes[38..48].copy_from_slice(&value);
            sw
        }
        _ => normal()(&mut v, &mut scratch, &TABLE, &mut mode),
    };
    let words = [mode, scratch].into_iter().chain(v).chain(out);
    for (field, word) in bytes[4..36].chunks_exact_mut(4).zip(words) {
        field.copy_from_slice(&word.to_le_bytes());
    }
    bytes[36..38].copy_from_slice(&status.to_le_bytes());
    for (field, word) in bytes[52..].chunks_exact_mut(4).zip(TABLE) {
        field.copy_from_slice(&word.to_le_bytes());
    }
    result
}

fn inputs(target: u32) -> impl Iterator<Item = Vec<u8>> {
    [0x1f80, 0x9f80]
        .into_iter()
        .flat_map(move |mode| (0..VECTORS.len()).map(move |i| packet(target, i, mode)))
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the Windows x86 oracle"]
fn ngi_originals() {
    for entry in INVERSE.map(|f| f.0).into_iter().chain(NORMAL.map(|f| f.0)) {
        compare_abi(
            "Ngi32.dll",
            entry,
            0x3a058,
            "normal",
            &inputs(entry).collect::<Vec<_>>(),
            |bytes| run(entry, bytes),
        );
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll, Ngi32.dll and the Windows x86 oracle"]
fn areal_originals() {
    for entry in [0x17760, 0x177d0, 0x17840, 0x178a0] {
        let packets: Vec<_> = if entry == 0x178a0 {
            NORMAL.iter().flat_map(|f| inputs(f.0)).collect()
        } else {
            INVERSE.iter().flat_map(|f| inputs(f.0)).collect()
        };
        compare_abi(
            "ArealMap.dll",
            entry,
            0x390e8,
            "normal",
            &packets,
            |bytes| run(entry, bytes),
        );
    }
}

fn distance_packet(vertex: [u32; 3], camera: [f32; 3], mode: u32) -> Vec<u8> {
    let mut bytes = packet(0x1d6d0, 0, mode);
    for (field, word) in bytes[12..36]
        .chunks_exact_mut(4)
        .zip(vertex.into_iter().chain(camera.map(f32::to_bits)))
    {
        field.copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

#[test]
#[ignore = "requires GOG Terrain.dll, Ngi32.dll and the Windows x86 oracle"]
fn terrain_distance_original() {
    let mut packets = Vec::new();
    for mode in [0x1f80, 0x9f80] {
        for &vertex in VECTORS {
            for camera in [[0.0; 3], [904.0, 9.0, -4.0]] {
                packets.push(distance_packet(vertex, camera, mode));
            }
        }
        for (vertex, camera) in [
            ([5000.0_f32, 10.0, -3.0], [904.0, 9.0, -4.0]),
            ([0.0, -0.55, 0.0], [0.0, -0.55, -3.0]),
        ] {
            packets.push(distance_packet(vertex.map(f32::to_bits), camera, mode));
        }
    }
    compare_abi(
        "Terrain.dll",
        0x246a0,
        0x640f8,
        "normal",
        &packets,
        |bytes| run(0x246a0, bytes),
    );
}

#[test]
fn terrain_distance_register_and_scratch() {
    // World vertex, camera, Ngi32 shared word, x87 status, ST(0).
    #[rustfmt::skip]
    let vectors = [
        ([0.0; 3], [0.0; 3], 0x7f800000, 0x3801, 0xffffc000000000000000_u128),
        ([5000.0, 10.0, -3.0], [904.0, 9.0, -4.0], 0x397ff800, 0x3a20, 0x400afff8020000000000),
        ([0.0, -0.55, 0.0], [0.0, -0.55, -3.0], 0x3eaaa800, 0x3800, 0x4000bffd000000000000),
        ([3.0, 4.0, 12.0], [0.0; 3], 0x3d9d8800, 0x3800, 0x4002cffd900000000000),
        ([f32::MAX, 0.0, 0.0], [0.0; 3], 0x00000000, 0x3829, 0xffffc000000000000000),
    ];
    for mode in [0x1f80, 0x9f80] {
        for (vertex, camera, scratch, sw, real) in vectors {
            let mut bytes = distance_packet(vertex.map(f32::to_bits), camera, mode);
            assert_eq!(run(0x246a0, &mut bytes), 0);
            assert_eq!(
                bytes[4..8],
                u32::to_le_bytes(mode),
                "{vertex:?}, {camera:?}"
            );
            assert_eq!(
                bytes[8..12],
                u32::to_le_bytes(scratch),
                "{vertex:?}, {camera:?}"
            );
            assert_eq!(
                bytes[36..38],
                u16::to_le_bytes(sw),
                "{vertex:?}, {camera:?}"
            );
            assert_eq!(
                bytes[38..48],
                real.to_le_bytes()[..10],
                "{vertex:?}, {camera:?}"
            );
        }
    }
}

#[test]
fn inverse_register_and_scratch() {
    for (entry, index, scratch, sw, real) in [
        (0x1d6d0, 2, 0x3f13c800, 0x3800, 0x3ffe93c8000000000000u128),
        (0x1d6d0, 0, 0x7f800000, 0x3800, 0x7fff8000000000000000u128),
        (0x1d6d0, 17, 0x7fc01234, 0x3800, 0x7fffc012340000000000u128),
        (0x1d6d0, 12, 0x7f800000, 0x3800, 0x7fff8000000000000000u128),
        (0x24660, 0, 0x5f350000, 0x3800, 0x403f87c0000000000000u128),
        (0x24660, 2, 0x3f138000, 0x3a20, 0x3ffe93ccfe0000000000u128),
        (0x24660, 3, 0x3f7f8000, 0x3a20, 0x3fffff40300000000000u128),
        (0x24660, 17, 0x1f510000, 0x3800, 0x7fffc012340000000000u128),
        (0x24660, 12, 0x5f350000, 0x3822, 0x403f87bfff0000000000u128),
    ] {
        let mut bytes = packet(entry, index, 0x1f80);
        run(entry, &mut bytes);
        assert_eq!(bytes[8..12], u32::to_le_bytes(scratch));
        assert_eq!(bytes[36..38], u16::to_le_bytes(sw));
        assert_eq!(bytes[38..48], real.to_le_bytes()[..10]);
    }
}

#[test]
fn vector_and_flags() {
    // Entry, dispatch target, input index, final MXCSR, shared word, x87 status, XYZ.
    #[rustfmt::skip]
    let vectors = [
        (0x177d0, 0x24660, 0, 0x00001f80, 0x12345678, 0x0100, [0x3f800000, 0x00000000, 0x00000000]),
        (0x177d0, 0x24660, 2, 0x00001f80, 0x3e4c8000, 0x0020, [0x3f19997a, 0x3f4ccca2, 0x00000000]),
        (0x177d0, 0x24660, 9, 0x00001f80, 0x12345678, 0x0120, [0x3f800000, 0x00000000, 0x00000000]),
        (0x177d0, 0x24660, 10, 0x00001f80, 0x447a0000, 0x0020, [0x3f800000, 0x00000000, 0x00000000]),
        (0x177d0, 0x24660, 17, 0x00001f80, 0x12345678, 0x4501, [0x3f800000, 0x00000000, 0x00000000]),
        (0x177d0, 0x24660, 26, 0x00001f80, 0x12345678, 0x4020, [0x3f800000, 0x00000000, 0x00000000]),
        (0x177d0, 0x1d6d0, 2, 0x00001f80, 0x3e4cc800, 0x0000, [0x3f199600, 0x3f4cc800, 0x00000000]),
        (0x177d0, 0x1d6d0, 26, 0x00001f80, 0x12345678, 0x4020, [0x3f800000, 0x00000000, 0x00000000]),
        (0x17840, 0x24660, 0, 0x00001f80, 0x12345678, 0x0100, [0x00000000, 0x00000000, 0x00000000]),
        (0x17840, 0x24660, 2, 0x00001f80, 0x3e4c8000, 0x0020, [0x3f19997a, 0x3f4ccca2, 0x00000000]),
        (0x17840, 0x24660, 17, 0x00001f80, 0x12345678, 0x4501, [0x00000000, 0x00000000, 0x00000000]),
        (0x17840, 0x24660, 26, 0x00001f80, 0x12345678, 0x4020, [0x00000000, 0x00000000, 0x00000000]),
        (0x17840, 0x1d6d0, 2, 0x00001f80, 0x3e4cc800, 0x0000, [0x3f199600, 0x3f4cc800, 0x00000000]),
        (0x178a0, 0x246b0, 0, 0x00001f80, 0x12345678, 0x0100, [0x3f800000, 0x00000000, 0x00000000]),
        (0x178a0, 0x246b0, 2, 0x00001f80, 0x3d9e0000, 0x0020, [0x3e6c4dfe, 0x3e9d8954, 0x3f6c4dfe]),
        (0x178a0, 0x246b0, 3, 0x00001f80, 0x12345678, 0x0100, [0x3f800000, 0x00000000, 0x00000000]),
        (0x178a0, 0x246b0, 5, 0x00001f80, 0x12345678, 0x0100, [0x3f800000, 0x00000000, 0x00000000]),
        (0x178a0, 0x246b0, 6, 0x00001f80, 0x49748000, 0x4020, [0x3f7fffc9, 0x00000000, 0x00000000]),
        (0x178a0, 0x246b0, 7, 0x00001f80, 0x49748000, 0x4020, [0x00000000, 0x3f7fffc9, 0x00000000]),
        (0x178a0, 0x246b0, 8, 0x00001f80, 0x49748000, 0x4020, [0x00000000, 0x00000000, 0x3f7fffc9]),
        (0x178a0, 0x246b0, 17, 0x00001f80, 0x1f510000, 0x4501, [0x7fc01234, 0x7fc01234, 0x7fc01234]),
        (0x178a0, 0x246b0, 18, 0x00001f80, 0x1f510000, 0x4501, [0x7fc07777, 0x7fc07777, 0x7fc07777]),
        (0x178a0, 0x246b0, 19, 0x00001f80, 0x1f510000, 0x4501, [0xffc05432, 0xffc05432, 0xffc05432]),
        (0x178a0, 0x1fdd0, 2, 0x00001f80, 0x3d9e0000, 0x0020, [0x3e6c4dfe, 0x3e9d8954, 0x3f6c4dfe]),
        (0x178a0, 0x1d7b0, 2, 0x00001f80, 0x12345678, 0x0000, [0x3e6c4c00, 0x3e9d8800, 0x3f6c4c00]),
        (0x178a0, 0x1d7f0, 2, 0x00001f80, 0x12345678, 0x0000, [0x3e6c4c00, 0x3e9d8800, 0x3f6c4c00]),
        (0x1d7b0, 0x1d7b0, 0, 0x00001f80, 0x12345678, 0x0000, [0x00000000, 0x00000000, 0x00000000]),
        (0x1d7b0, 0x1d7b0, 2, 0x00001f80, 0x12345678, 0x0000, [0x3e6c4c00, 0x3e9d8800, 0x3f6c4c00]),
        (0x1d7b0, 0x1d7b0, 14, 0x00001fa8, 0x12345678, 0x0000, [0x00000000, 0x00000000, 0x80000000]),
        (0x1d7b0, 0x1d7b0, 17, 0x00001f81, 0x12345678, 0x0000, [0x7fc01234, 0x5ef2dc00, 0x00000000]),
        (0x1d7b0, 0x1d7b0, 22, 0x00001fb2, 0x12345678, 0x0000, [0x3f7fffff, 0x00000001, 0x80000001]),
        (0x1d7b0, 0x1d7b0, 22, 0x00009fb2, 0x12345678, 0x0000, [0x3f7fffff, 0x00000000, 0x80000000]),
        (0x1d7f0, 0x1d7f0, 0, 0x00001f80, 0x12345678, 0x0000, [0x00000000, 0x00000000, 0x00000000]),
        (0x1d7f0, 0x1d7f0, 2, 0x00001f80, 0x12345678, 0x0000, [0x3e6c4c00, 0x3e9d8800, 0x3f6c4c00]),
        (0x1d7f0, 0x1d7f0, 14, 0x00001fa8, 0x12345678, 0x0000, [0x00000000, 0x00000000, 0x80000000]),
        (0x1d7f0, 0x1d7f0, 17, 0x00001f81, 0x12345678, 0x0000, [0x7fc01234, 0x5ef2dc00, 0x00000000]),
        (0x1d7f0, 0x1d7f0, 22, 0x00001fb2, 0x12345678, 0x0000, [0x3f7fffff, 0x00000001, 0x80000001]),
        (0x1d7f0, 0x1d7f0, 22, 0x00009fb2, 0x12345678, 0x0000, [0x3f7fffff, 0x00000000, 0x80000000]),
        (0x1fdd0, 0x1fdd0, 0, 0x00001f80, 0x3f7f8000, 0x0020, [0x00000000, 0x00000000, 0x00000000]),
        (0x1fdd0, 0x1fdd0, 2, 0x00001f80, 0x3d9e0000, 0x0020, [0x3e6c4dfe, 0x3e9d8954, 0x3f6c4dfe]),
        (0x1fdd0, 0x1fdd0, 14, 0x00001f80, 0x1f7f8000, 0x0028, [0xff800000, 0xff800000, 0x7f800000]),
        (0x1fdd0, 0x1fdd0, 17, 0x00001f80, 0x3f7f8000, 0x0021, [0x7fc01234, 0x403fffb8, 0x00000000]),
        (0x1fdd0, 0x1fdd0, 22, 0x00001f80, 0x3f808000, 0x0032, [0x3f7ffe80, 0x00000001, 0x80000001]),
        (0x1fdd0, 0x1fdd0, 22, 0x00009f80, 0x3f808000, 0x0032, [0x3f7ffe80, 0x00000001, 0x80000001]),
        (0x246b0, 0x246b0, 0, 0x00001f80, 0x5f350000, 0x0000, [0x00000000, 0x00000000, 0x00000000]),
        (0x246b0, 0x246b0, 2, 0x00001f80, 0x3d9e0000, 0x0020, [0x3e6c4dfe, 0x3e9d8954, 0x3f6c4dfe]),
        (0x246b0, 0x246b0, 14, 0x00001f80, 0x1f7f8000, 0x0228, [0xff800000, 0xff800000, 0x7f800000]),
        (0x246b0, 0x246b0, 17, 0x00001f80, 0x1f510000, 0x0000, [0x7fc01234, 0x7fc01234, 0x7fc01234]),
        (0x246b0, 0x246b0, 22, 0x00001f80, 0x3f808000, 0x0232, [0x3f7ffe80, 0x00000001, 0x80000001]),
        (0x246b0, 0x246b0, 22, 0x00009f80, 0x3f808000, 0x0232, [0x3f7ffe80, 0x00000001, 0x80000001]),
    ];
    for (entry, target, index, mode, scratch, sw, output) in vectors {
        let mut bytes = packet(target, index, mode & !0x3f);
        let offset = if entry == 0x177d0 { 24 } else { 12 };
        let result = run(entry, &mut bytes);
        assert_eq!(result, if offset == 24 { 24 } else { 0 });
        assert_eq!(bytes[4..8], mode.to_le_bytes());
        assert_eq!(bytes[8..12], u32::to_le_bytes(scratch));
        assert_eq!(bytes[36..38], u16::to_le_bytes(sw));
        for (field, word) in bytes[offset..].chunks_exact(4).zip(output) {
            assert_eq!(
                field,
                u32::to_le_bytes(word),
                "{entry:#x}, {target:#x}, vector {index}"
            );
        }
    }
}
