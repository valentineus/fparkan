use std::cell::Cell;

use crate::{ngi32::texture, oracle::compare_abi};

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
type Packet = [u32; 176];

const CANARY: u32 = 0xa5a5_a5a5;
const SELF_VA: u32 = 0x40;
const CALLBACK_VA: u32 = 0x164;
const RECORDS_VA: u32 = 0x1c0;

const EDGE_VALUES: [i32; 6] = [-1, 0, 1, i32::MAX, i32::MIN, 2];
const RECORD_INDICES: [(i32, i32); 17] = [
    (3, -1),
    (3, -2),
    (3, 0),
    (3, 2),
    (3, 3),
    (3, 4),
    (3, i32::MAX),
    (3, i32::MIN),
    (0, -1),
    (0, 0),
    (-1, -2),
    (-1, -1),
    (-3, -2),
    (i32::MIN, i32::MIN),
    (i32::MAX, i32::MAX - 1),
    (i32::MAX, 0x0800_0000),
    (1, 0),
];

// Width, height and renderer capabilities, ordered by format index.
const DIMENSIONS: [(i32, i32, u32); 9] = [
    (128, 128, 32),
    (640, 480, 0),
    (1920, 1080, 32),
    (8, 32, 32),
    (-4, 1, 32),
    (1, -1, 32),
    (0, 0, 0),
    (128, 64, 0x40),
    (512, 512, 0x20),
];

// Width, height, minimum width, minimum height, maximum level and raster caps.
const MIPMAPS: [(i32, i32, i32, i32, i32, u32); 12] = [
    (64, 64, 0, 0, 5, 0),
    (8, 64, 0, 1, 1, 0),
    (256, 8, 8, 8, 5, 0),
    (64, 64, 8, 8, 0, 0),
    (16, 16, 8, 8, 5, 0),
    (64, 48, 10, 12, 1, 0),
    (8192, 8192, 16, 16, 14, 0),
    (8192, 8192, 8, 8, 14, 4096),
    (i32::MAX, i32::MAX, 8, 8, i32::MAX, 4096),
    (i32::MIN, 0, -1, -1, -1, 0),
    (128, 128, 8, 8, 3, 4096),
    (2048, 2048, 8, 8, 5, 0),
];

// Shift, signed source count, width, height and old allocation.
const RECORD_SOURCES: [(i32, i32, i32, i32, u32); 8] = [
    (0, 3, 640, 480, 0),
    (1, 1, 63, 35, 0x120),
    (31, 7, 7, 4, 0x120),
    (32, 0, 640, 480, 0),
    (-1, 3, 3, 17, 0),
    (2, -1, 640, 480, 0x120),
    (3, 7, 0, -63, 0),
    (8, 2, 63, 35, 0x120),
];

const SOURCE_ROWS: [[i16; 4]; 7] = [
    [2, 7, 4, 9],
    [-5, 13, -1, 123],
    [i16::MAX, i16::MIN, i16::MIN, i16::MAX],
    [0, 0, 0, 0],
    [63, 1, 17, 32],
    [-2, -3, 4, -5],
    [8, 16, 24, 32],
];

#[rustfmt::skip]
fn packet(changes: &[(usize, u32)]) -> Packet {
    let mut p = [CANARY; 176];
    // Arguments, callback observations, heap observations and guard.
    p[..16].copy_from_slice(&[
        0, 0, 16, 16, 0, 0xbad0_4567, 0xf00d_fe00, 0,
        CANARY, CANARY, 0x4545_4545, 0, 0, 0, 0, CANARY,
    ]);
    // Texture object at +0x40, followed by untouched output space.
    p[16..40].copy_from_slice(&[
        0x1003_17dc, 1, 0, 3, 0, 0xdead_beef, 0, 0,
        0, 0x1234_f980, 3, 0, u32::MAX, 0, 0, 640,
        480, 4, 0x1111_1111, 0x2222_2222, 0x3333_3333, 0x4444_4444, 2, 0x1357_9b00,
    ]);
    for (i, word) in p[72..89].iter_mut().enumerate() {
        *word = 0x3200_aa00 + 0x0101_0101 * i as u32;
    }
    p[96] = 0xccbb_0088;
    p[97] = 3;
    let packed = p[98..112].chunks_exact_mut(2);
    for (dst, [x, width, y, height]) in packed.zip(SOURCE_ROWS) {
        dst[0] = u32::from(x as u16) | (u32::from(width as u16) << 16);
        dst[1] = u32::from(y as u16) | (u32::from(height as u16) << 16);
    }
    for &(index, word) in changes {
        p[index] = word;
    }
    p
}

fn dimension_packet(i: usize) -> Packet {
    let (width, height, caps) = DIMENSIONS[i];
    let i = i as u32;
    packet(&[
        (1, caps),
        (20, i % 3),
        (21, (i % 2) << 21),
        (31, width as u32),
        (32, height as u32),
        (38, i),
        (39, 0xa5a5_ff00 | ((i & 1) * 0x80)),
    ])
}

fn skip_vectors() -> Vec<Packet> {
    let mut inputs = Vec::new();
    for mask in 0..16 {
        let flags = ((mask & 7) << 28) | ((mask & 8) << 22) | 0x8d55_aa55;
        for levels in [-1_i32, 1, 2, 3, 15] {
            for (w, h) in [
                (127, 127),
                (128, 32),
                (1, 128),
                (129, 127),
                (129, 128),
                (129, 129),
                (255, 256),
                (256, 255),
                (-1_i32, -1_i32),
            ] {
                inputs.push(packet(&[
                    (21, flags),
                    (31, w as u32),
                    (32, h as u32),
                    (33, levels as u32),
                ]));
            }
        }
    }
    inputs
}

// AutoDemo tick 2. Terrain.dll returns to 0x1d4d0 after selecting and 0x20167
// after reading. Unique (record base, count, previous, selected, UV address).
const AUTODEMO_PAGES: [(u32, u32, i32, i32, u32); 5] = [
    (0x0c3e_8c78, 0, -1, -1, 0x0c3e_8c88),
    (0x0c3e_a5b0, 12, -1, 0, 0x0c3e_a5e0),
    (0x0c3e_a5b0, 12, 0, 0, 0x0c3e_a5e0),
    (0x0c3e_f960, 0, -1, -1, 0x0c3e_f970),
    (0x0c3e_f9f0, 0, -1, -1, 0x0c3e_fa00),
];

fn vectors(rva: u32) -> Vec<Packet> {
    match rva {
        0xf580 => skip_vectors(),
        0x100f0 => EDGE_VALUES
            .map(|n| packet(&[(0, n as u32), (21, !n as u32)]))
            .into(),
        0x10120 | 0x10180 => EDGE_VALUES.map(|n| packet(&[(17, n as u32)])).into(),
        0x10190 => EDGE_VALUES.map(|n| packet(&[(26, n as u32)])).into(),
        0x101a0 | 0x10bf0 | 0x101c0 | 0x101d0 => {
            RECORD_INDICES
                .map(|(count, index)| {
                    let base = if count == 1 { 0xffff_fff0 } else { 0x1234_f980 };
                    let selected = if rva == 0x101c0 { index as u32 } else { 73 };
                    packet(&[
                        (0, index as u32),
                        (25, base),
                        (26, count as u32),
                        (28, selected),
                    ])
                })
                .into_iter()
                .chain(AUTODEMO_PAGES.into_iter().filter_map(
                    |(base, count, previous, selected, _)| {
                        let old = match rva {
                            0x101c0 => selected,
                            0x101d0 => previous,
                            _ => return None,
                        };
                        Some(packet(&[
                            (0, selected as u32),
                            (25, base),
                            (26, count),
                            (28, old as u32),
                        ]))
                    },
                ))
                .collect()
        }
        0x10140 => [0, CALLBACK_VA]
            .into_iter()
            .flat_map(|parent| {
                [0, 0x102, 0x100, u32::MAX].map(|id| packet(&[(0, id), (27, parent)]))
            })
            .chain([packet(&[(0, 9), (5, 0), (6, 0), (27, CALLBACK_VA)])])
            .collect(),
        0x10100 => vec![
            packet(&[]),
            packet(&[(29, CALLBACK_VA)]),
            packet(&[(5, 0), (29, CALLBACK_VA)]),
        ],
        0x10090 | 0x101f0 => (0..DIMENSIONS.len()).map(dimension_packet).collect(),
        0x10290 => MIPMAPS
            .map(
                |(width, height, min_width, min_height, max_level, raster)| {
                    packet(&[
                        (2, min_width as u32),
                        (3, min_height as u32),
                        (4, raster),
                        (31, width as u32),
                        (32, height as u32),
                        (33, max_level as u32),
                    ])
                },
            )
            .into(),
        0xff60 => RECORD_SOURCES
            .map(|(shift, count, width, height, old)| {
                packet(&[
                    (0, shift as u32),
                    (11, 0x180),
                    (25, old),
                    (31, width as u32),
                    (32, height as u32),
                    (97, count as u32),
                ])
            })
            .into_iter()
            .chain([packet(&[(25, 0), (26, 0)]), packet(&[(25, 0x120)])])
            .chain([packet(&[
                (11, 0x180),
                (25, 0),
                (97, 1),
                (98, 0x0007_0009),
                (99, 0x0009_0003),
            ])])
            .collect(),
        _ => unreachable!("Ngi32.dll RVA {rva:#x}"),
    }
}

fn run_build_records(obj: &mut texture::Texture, p: &mut Packet) -> u32 {
    let source_rows = std::array::from_fn::<_, 7, _>(|i| {
        let x_width = p[98 + i * 2];
        let y_height = p[99 + i * 2];
        [
            x_width as i16,
            (x_width >> 16) as i16,
            y_height as i16,
            (y_height >> 16) as i16,
        ]
        .map(Some)
    });
    let source = (p[11] != 0).then_some((p[97] as i32, source_rows.as_slice()));
    let mut output: [[u32; 8]; 8] =
        std::array::from_fn(|i| p[112 + i * 8..120 + i * 8].try_into().unwrap());
    let mut freed = p[12];
    let mut requested = p[13];
    let order = Cell::new(p[14]);
    let eax = texture::build_records(
        obj,
        source,
        p[0],
        &mut { crate::X87Stack::EMPTY },
        |old| {
            if old != 0 {
                freed = old;
                order.set(order.get() * 10 + 1);
            }
        },
        |bytes| {
            requested = bytes.max(1).next_multiple_of(16);
            order.set(order.get() * 10 + 2);
            (RECORDS_VA, &mut output)
        },
    );
    p[12..15].copy_from_slice(&[freed, requested, order.get()]);
    for (dst, record) in p[112..].chunks_exact_mut(8).zip(output) {
        dst.copy_from_slice(&record);
    }
    eax
}

fn run(rva: u32, p: &mut Packet) -> u32 {
    let mut obj = p[16..40].try_into().unwrap();
    let arg = p[0];
    let eax = match rva {
        0xf580 => texture::mip_skip(&obj),
        0x100f0 => texture::exchange_flags(&mut obj, arg),
        0x10100 => texture::release_surface(&mut obj, |receiver| {
            p[7] += 1;
            p[8] = receiver;
            p[5]
        }),
        0x10120 => texture::release(&mut obj, SELF_VA, |receiver, destroy_flag| {
            p[7] += 1;
            p[8] = receiver;
            p[9] = destroy_flag;
            p[5]
        }),
        0x10140 => {
            let mut out = p[10];
            let eax = texture::query(&obj, SELF_VA, arg, &mut out, |receiver, id, out| {
                p[7] += 1;
                p[8] = receiver;
                p[9] = id;
                *out = p[6];
                p[5]
            });
            p[10] = out;
            eax
        }
        0x10180 => texture::add_ref(&mut obj),
        0x10190 => texture::record_count(&obj),
        0x101a0 => texture::record_uv(&obj, arg as i32),
        0x10bf0 => texture::surface_record_uv(&obj, arg as i32),
        0x101c0 => texture::current_uv(&obj),
        0x101d0 => texture::select_record(&mut obj, arg as i32),
        0x10090 | 0x101f0 => {
            // The packet row starts at .data 0x3447c, one word after the
            // table row of 0x34478.
            let mut table = [[0; 17]; 9];
            table[obj[22] as usize][1..].copy_from_slice(&p[72..88]);
            if rva == 0x10090 {
                texture::describe(&obj, p[1], &table, (&mut p[40..46]).try_into().unwrap())
            } else {
                texture::surface_description(
                    &mut obj,
                    p[1],
                    &table,
                    (&mut p[40..71]).try_into().unwrap(),
                )
            }
        }
        0x10290 => texture::mip_levels(&mut obj, p[4], p[2] as i32, p[3] as i32),
        0xff60 => run_build_records(&mut obj, p),
        _ => unreachable!("Ngi32.dll RVA {rva:#x}"),
    };
    p[16..40].copy_from_slice(&obj);
    eax
}

fn compare_original(rva: u32) {
    let inputs: Vec<_> = vectors(rva)
        .into_iter()
        .map(|p| p.into_iter().flat_map(u32::to_le_bytes).collect())
        .collect();
    compare_abi("Ngi32.dll", rva, 0x31110, "ngitexture", &inputs, |bytes| {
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
#[ignore = "requires GOG Ngi32.dll"]
fn texture_vtables_match_original_page_slots() {
    use std::path::PathBuf;

    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let image = std::fs::read(root.join("Ngi32.dll")).unwrap();
    // In the GOG image .rdata has the same RVA and file offset (0x31000).
    // The constructor stores the vptr with C7 45 00 or C7 06 respectively.
    for (operand, table, by_index, select) in [
        (0xf4de, 0x317dc, 0x101a0, 0x101d0),
        (0x10362, 0x31818, 0x10bf0, 0x10b80),
    ] {
        let read_va = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap());
        assert_eq!(read_va(operand), 0x1000_0000 + table);
        for (slot, method) in [
            (0x14, 0x10190),
            (0x18, by_index),
            (0x1c, select),
            (0x34, 0x101c0),
        ] {
            assert_eq!(read_va(table as usize + slot), 0x1000_0000 + method);
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn texture_references_match_original() {
    for rva in [0x100f0, 0x10100, 0x10120, 0x10140, 0x10180] {
        compare_original(rva);
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn texture_indices_match_original() {
    for rva in [0x10190, 0x101a0, 0x10bf0, 0x101c0, 0x101d0] {
        compare_original(rva);
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn texture_descriptions_and_mip_levels_match_original() {
    for rva in [0xf580, 0x10090, 0x101f0, 0x10290] {
        compare_original(rva);
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn texture_build_records_matches_original() {
    compare_original(0xff60);
}

fn assert_captured(rva: u32, index: usize, eax: u32, edits: impl FnOnce(&mut Packet)) {
    let mut actual = vectors(rva)[index];
    let mut expected = actual;
    edits(&mut expected);
    assert_eq!(
        run(rva, &mut actual),
        eax,
        "RVA {rva:#x}, vector {index}, EAX"
    );
    for (i, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(*actual, expected, "RVA {rva:#x}, vector {index}, word {i}");
    }
}

#[test]
fn texture_mip_skip_matches_captured_limits() {
    for (flags, levels, width, height, skip) in [
        (0x4000_0000, 3, 129, 127, 0),
        (0x4000_0000, 3, 129, 128, 1),
        (0x4000_0000, 2, 129, 129, 1),
        (0x4000_0000, 3, 129, 129, 2),
        (0x2000_0000, 3, 255, 256, 1),
        (0x0200_0000, 3, 127, 127, 2),
        (0x1000_0000, 1, 255, 256, 0),
        (0x1000_0000, 2, 127, 127, 1),
        (0x6000_0000, 3, 256, 255, 0),
    ] {
        let mut p = packet(&[
            (21, flags | 0x8d55_aa55),
            (31, width),
            (32, height),
            (33, levels),
        ]);
        let original = p;
        assert_eq!(run(0xf580, &mut p), skip);
        assert_eq!(p, original);
    }
}

#[test]
fn autodemo_selects_and_reads_the_same_texture() {
    for (base, count, previous, selected, address) in AUTODEMO_PAGES {
        let mut p = packet(&[
            (0, selected as u32),
            (25, base),
            (26, count),
            (28, previous as u32),
        ]);
        let mut expected = p;
        expected[28] = selected as u32;
        assert_eq!(run(0x101d0, &mut p), selected as u32);
        assert_eq!(p, expected);
        assert_eq!(run(0x101c0, &mut p), address);
        assert_eq!(p, expected);
    }
}

#[test]
fn texture_indices_match_captured_results() {
    // The plain and surface accessors disagree on the full-image index.
    assert_captured(0x101a0, 0, 0, |_| {});
    assert_captured(0x10bf0, 0, 0x1234_f990, |_| {});
    assert_captured(0x101c0, 5, 0x1234_fa30, |_| {});
    // The original selector accepts both -2 and 4 for a three-record texture.
    assert_captured(0x101d0, 1, 0xffff_fffe, |p| p[28] = 0xffff_fffe);
    assert_captured(0x101d0, 5, 4, |p| p[28] = 4);
    assert_captured(0x101d0, 12, 0xffff_fffe, |_| {});
}

#[test]
fn texture_callbacks_match_captured_results() {
    assert_captured(0x10100, 1, 0xbad0_4567, |p| {
        p[7..9].copy_from_slice(&[1, 0x164]);
        p[29] = 0;
    });
    assert_captured(0x10120, 2, 0, |p| {
        p[7..10].copy_from_slice(&[1, 0x40, 1]);
        p[17] = 0;
    });
    assert_captured(0x10140, 6, 0xbad0_4567, |p| {
        p[7..11].copy_from_slice(&[1, 0x164, 0x100, 0xf00d_fe00]);
    });
}

#[test]
fn texture_descriptions_and_mip_levels_match_captured_results() {
    assert_captured(0x10090, 4, 0, |p| {
        p[40..46].copy_from_slice(&[1, 1, 3, 0x3200_aa00, 0, 0]);
    });
    assert_captured(0x101f0, 3, 1, |p| {
        p[22] = 1;
        p[40..71].fill(0);
        p[40..44].copy_from_slice(&[0x7c, 0x0012_1007, 32, 32]);
        p[46] = 3;
        p[58..68].copy_from_slice(&[
            0x3a08_b208,
            0x3b09_b309,
            0x3c0a_b40a,
            0x3d0b_b50b,
            0x3e0c_b60c,
            0x3f0d_b70d,
            0x400e_b80e,
            0x410f_b90f,
            0x0040_1008,
            0x14,
        ]);
        p[70] = 1;
    });
    assert_captured(0x10290, 6, 5, |p| p[19] = 6);
    assert_captured(0x10290, 7, 10, |p| p[19] = 11);
    assert_captured(0x10290, 9, u32::MAX, |p| p[19] = 1);
}

#[test]
fn texture_build_records_matches_captured_results() {
    assert_captured(0xff60, 7, 0x1c0, |p| {
        p[12..15].copy_from_slice(&[0x120, 0x60, 12]);
        p[25..27].copy_from_slice(&[0x1c0, 2]);
        p[39] = 0x1357_0100;
        p[112..120].copy_from_slice(&[0, 0, 63, 35, 0, 0x3f80_0000, 0, 0x3f80_0000]);
        p[120..128].copy_from_slice(&[
            0x200,
            0x400,
            0x900,
            0xd00,
            0x3902_0821,
            0x39e3_8e3a,
            0x39ea_0ea1,
            0x3a83_a83b,
        ]);
        p[128..136].copy_from_slice(&[
            0xffff_fb00,
            0xffff_ff00,
            0x800,
            0x7a00,
            0xb9a2_8a29,
            0x3a53_4d36,
            0xb8ea_0ea1,
            0x3c60_ea0f,
        ]);
    });
    assert_captured(0xff60, 5, 0x1c0, |p| {
        p[12..15].copy_from_slice(&[0x120, 0x10, 12]);
        p[25..27].copy_from_slice(&[0x1c0, u32::MAX]);
        p[39] = 0x1357_0100;
        p[112..120].copy_from_slice(&[0, 0, 640, 480, 0, 0x3f80_0000, 0, 0x3f80_0000]);
    });
}
