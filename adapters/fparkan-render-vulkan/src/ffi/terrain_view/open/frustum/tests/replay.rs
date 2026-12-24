use super::*;

const PARAMS: [u32; 4] = [0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4];

fn prepare_layers(ngi: &mut Ngi, secondary: [u32; 4]) -> u32 {
    let owner = ngi.terrain_buffers.primitive_buffers[0];
    for ([table, row], params) in [([0, 0], PARAMS), ([1, 6], secondary)] {
        let layer = layer_1e940(&ngi.heap, owner, table, row);
        ngi.heap.blocks.get_mut(&layer).unwrap()[2..6].copy_from_slice(&params);
    }
    owner
}

fn check_words(actual: &[u32], expected: &[u32], line: u32, region: &str) {
    assert_eq!(actual.len(), expected.len());
    for (i, (&actual, &expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(actual, expected, "line {line}, {region}+{:03x}", i * 4);
    }
}

// GOG Terrain.dll af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead,
// Ngi32.dll bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// s7l3-depths.txt, 0x2a070 through 0x2a338, modes 0 and 2.
#[test]
fn terrain_frusta_layer_depths_match_original() {
    for mode in [0, 2u32] {
        let (mut dx7, mut ngi) = started_textures();
        let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
        let owner = prepare_layers(&mut ngi, [0x3d4ccccd, 0x41200000, 0, 0x3dcccccd]);
        let mut pair = ngi.terrain_view.main;
        pair.component[0x220 / 4] = owner;
        pair.component[0x288 / 4] = 0x101;
        pair.component[0x230 / 4] = mode;
        pair.component[0x234 / 4] = 0x3f851eb8;
        pair.component[0x238 / 4] = 0;
        pair.component[0x10 / 4..0x20 / 4].copy_from_slice(&[0, 0, 640, 480]);
        pair.component[0x28c / 4..0x2a0 / 4]
            .copy_from_slice(&[0xbf000000, 0x3f400000, 0xbf800000, 0x40000000, 0x3f200000]);
        let mut matrix = IDENTITY;
        matrix[3] = 0xc1366666;
        matrix[7] = 0x4212cccd;
        matrix[11] = 0x40000000;
        pair.component[0x240 / 4..0x280 / 4].copy_from_slice(&matrix);
        ngi.heap.set_word(shade + 0xbb8, pair.component_address, 0);
        let words = ngi.heap.blocks.get_mut(&shade).unwrap();
        words[0x578 / 4] = (words[0x578 / 4] & 0x00ffffff) | 0xba000000;
        ngi.terrain_view.stack = X87Stack::EMPTY;
        ngi.mxcsr = 0x1f80;
        ngi.write_frusta_2a0e0(shade, &mut pair);
        let expected = &DEPTHS[(mode / 2) as usize];
        let words = &ngi.heap.blocks[&shade];
        assert_eq!(
            ngi.terrain_view.stack.status as u32, expected[0],
            "mode {mode} SW"
        );
        assert_eq!(
            ngi.terrain_view.stack.tags as u32, expected[1],
            "mode {mode} TW"
        );
        assert_eq!(ngi.mxcsr, expected[2], "mode {mode} MXCSR");
        assert_eq!(words[0x578 / 4], expected[3], "mode {mode} flags");
        check_words(&words[0x98 / 4..0xa8 / 4], &expected[4..8], mode, "rect");
        check_words(
            &words[0xf8 / 4..0x140 / 4],
            &expected[8..26],
            mode,
            "points",
        );
        for (field, offset, plane_words) in [
            (0x330, 0x140, &expected[26..50]),
            (0x76c, 0x57c, &expected[26..50]),
            (0x960, 0x770, &expected[26..50]),
            (0xb54, 0x964, &expected[50..74]),
        ] {
            let pointer = (shade + offset + 15) & !15;
            assert_eq!(words[field / 4], pointer, "mode {mode} pointer +{field:x}");
            let index = pointer.wrapping_sub(shade) as usize / 4;
            check_words(&words[index..index + 24], plane_words, mode, "planes");
            if field == 0x330 {
                for (i, &word) in plane_words.iter().enumerate() {
                    assert_eq!(&words[index + 24 + 4 * i..index + 28 + 4 * i], &[word; 4]);
                }
            }
        }
    }
}

fn replay_rows<const N: usize>(file: &str) -> Vec<[u32; N]> {
    let dir = std::env::var_os("FPARKAN_TERRAIN_FRUSTUM_DIR").expect("FPARKAN_TERRAIN_FRUSTUM_DIR");
    std::fs::read_to_string(std::path::Path::new(&dir).join(file))
        .unwrap()
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap_or_else(|words: Vec<u32>| {
                    panic!("{file}: {} words, expected {N}", words.len())
                })
        })
        .collect()
}

fn prepare_provider(pair: &mut CameraPair, owner: u32, fov: u32, rect: &[u32], matrix: &[u32]) {
    pair.component[0x220 / 4] = owner;
    pair.component[0x288 / 4] = 0x101;
    pair.component[0x230 / 4] = 0;
    pair.component[0x234 / 4] = fov;
    pair.component[0x238 / 4] = pair.owner_address.wrapping_add(4);
    pair.component[0x10 / 4..0x20 / 4].copy_from_slice(rect);
    pair.owner[0x60 / 4..0xa0 / 4].copy_from_slice(matrix);
    pair.matrix_present = true;
}

#[test]
#[ignore]
fn terrain_frustum_get_live_matches_original() {
    let rows = replay_rows::<1412>("s7l3-get-live.hex");
    assert_eq!(rows.len(), 210);
    let (mut dx7, mut ngi) = started_textures();
    open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let owner = prepare_layers(&mut ngi, PARAMS);
    for row in &rows {
        let [line, base, destination, table, selection, fov, sw_before, sw_after]: [u32; 8] =
            row[..8].try_into().unwrap();
        let mut pair = ngi.terrain_view.main;
        prepare_provider(&mut pair, owner, fov, &row[8..12], &row[12..28]);
        let mut stack = X87Stack {
            status: sw_before as u16,
            ..X87Stack::EMPTY
        };
        let mut m: [u32; 346] = row[28..374].try_into().unwrap();
        let mut dst: [u32; 346] = row[374..720].try_into().unwrap();
        let component = pair.component_address;
        let result = get_frustum_4d9c0(
            &ngi.heap,
            &mut pair,
            component,
            &mut stack,
            &mut dst,
            destination,
            &mut m,
            base,
            [table, selection],
            |method, args| panic!("line {line}: unexpected report {method:#x} {args:x?}"),
        );
        assert_eq!(result, destination, "line {line} EAX");
        assert_eq!(stack.status as u32, sw_after, "line {line} SW");
        assert_eq!(stack.tags, 0xffff, "line {line} TW");
        check_words(&m, &row[720..1066], line, "m");
        check_words(&dst, &row[1066..1412], line, "dst");
    }
    eprintln!(
        "matched {} live GetFrustum calls, both 346-word blocks each",
        rows.len()
    );
}

#[test]
#[ignore]
fn terrain_frustum_copy_live_matches_original() {
    let rows = replay_rows::<1041>("s7l3-copy-live.hex");
    assert_eq!(rows.len(), 62);
    for row in &rows {
        let [line, base, source]: [u32; 3] = row[..3].try_into().unwrap();
        let mut dst: [u32; 346] = row[3..349].try_into().unwrap();
        assign_2a172(&mut dst, base, &row[349..695], source);
        check_words(&dst, &row[695..1041], line, "assignment");
    }
    eprintln!(
        "matched {} live frustum assignments, 346 words each",
        rows.len()
    );
}

#[test]
#[ignore]
fn terrain_frustum_views_live_matches_original() {
    let rows = replay_rows::<751>("s7l3-views-live.hex");
    assert_eq!(rows.len(), 62);
    let (mut dx7, mut ngi) = started_textures();
    let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let owner = prepare_layers(&mut ngi, PARAMS);
    let globals = ngi.terrain_view.camera_globals_73460;
    for row in &rows {
        let [line, _frame, original_shade, camera, component, fov, sw_before, mx_before, sw_after, mx_after]: [u32; 10] =
            row[..10].try_into().unwrap();
        let rect = &row[10..14];
        let matrix = &row[14..30];
        let saved = &row[30..];
        let mut pair = CameraPair::new(
            camera,
            component,
            rect != [0, 0, 800, 600],
            &globals,
            &mut ngi.terrain_view.stack,
            |size| {
                assert_eq!(size, 40);
                camera.wrapping_add(0x1b8)
            },
        );
        prepare_provider(&mut pair, owner, fov, rect, matrix);
        ngi.heap.set_word(shade + 0xbb8, component, 0);
        ngi.terrain_view.stack = X87Stack {
            status: sw_before as u16,
            ..X87Stack::EMPTY
        };
        ngi.mxcsr = mx_before;
        ngi.write_frusta_2a0e0(shade, &mut pair);
        let words = &ngi.heap.blocks[&shade];
        assert_eq!(
            ngi.terrain_view.stack.status as u32, sw_after,
            "line {line} SW"
        );
        assert_eq!(ngi.terrain_view.stack.tags, 0xffff, "line {line} TW");
        assert_eq!(ngi.mxcsr, mx_after, "line {line} MXCSR");
        for (start, end) in [(0x64, 0xb0), (0xf8, 0x140), (0x528, 0x578)] {
            check_words(
                &words[start / 4..end / 4],
                &saved[(start - 0x14) / 4..(end - 0x14) / 4],
                line,
                "CShade",
            );
        }
        assert_eq!(
            words[0x578 / 4] & 0x00ffffff,
            saved[(0x578 - 0x14) / 4] & 0x00ffffff,
            "line {line} flags"
        );
        for (field, offset, count) in [
            (0x14, 0x24, 16),
            (0x330, 0x14f, 120),
            (0x524, 0x343, 0),
            (0x76c, 0x58b, 24),
            (0x960, 0x77f, 24),
            (0xb54, 0x973, 24),
        ] {
            let native_pointer = original_shade.wrapping_add(offset) & !15;
            let pointer = shade.wrapping_add(offset) & !15;
            assert_eq!(
                saved[(field - 0x14) / 4],
                native_pointer,
                "line {line} native +{field:x}"
            );
            assert_eq!(words[field / 4], pointer, "line {line} +{field:x}");
            if count != 0 {
                let index = pointer.wrapping_sub(shade) as usize / 4;
                let original_index =
                    native_pointer.wrapping_sub(original_shade + 0x14) as usize / 4;
                check_words(
                    &words[index..index + count],
                    &saved[original_index..original_index + count],
                    line,
                    "CShade aligned block",
                );
            }
        }
    }
    eprintln!(
        "matched {} live camera opens, three plane groups and computed mask words",
        rows.len()
    );
}
#[rustfmt::skip]
const DEPTHS: [[u32; 74]; 2] = [
    [
        0x00000120, 0x0000ffff, 0x00001fa0, 0xba000101, 0x00000000, 0x00000000,
        0x0000027f, 0x000001df, 0xc1366666, 0x4212cccd, 0x40000000, 0x442c2666,
        0x43dabf24, 0x43974c28, 0x442c2666, 0xc3b56b9e, 0x43974c28, 0x442c2666,
        0xc3b56b9e, 0xc394abd7, 0x442c2666, 0x43dabf24, 0xc394abd7, 0xc12e6666,
        0x4212cccd, 0x40000000, 0x3f7fffff, 0x80000000, 0x80000000, 0x412e6665,
        0x3efe6713, 0xbf5e2966, 0x00000000, 0x42160db8, 0x3eca0644, 0x00000000,
        0xbf6b3a8a, 0x40cabfe6, 0x3efdcd9d, 0x3f5e5544, 0x00000000, 0xc1d1c791,
        0x3ec95025, 0x00000000, 0x3f6b6190, 0x40292e38, 0xbf7fffff, 0x00000000,
        0x00000000, 0x442c2665, 0x3f800000, 0x80000000, 0x80000000, 0x41359999,
        0x3efe6710, 0xbf5e2967, 0x00000000, 0x42160db8, 0x3eca063e, 0x00000000,
        0xbf6b3a8b, 0x40cabfe2, 0x3efdcd9f, 0x3f5e5542, 0x00000000, 0xc1d1c78e,
        0x3ec95022, 0x00000000, 0x3f6b6191, 0x40292e34, 0xbf800000, 0x00000000,
        0x00000000, 0xbfb33330,
    ],
    [
        0x00000020, 0x0000ffff, 0x00001fa0, 0xba010101, 0x00000000, 0x00000000,
        0x0000027f, 0x000001df, 0xc1366666, 0x4212cccd, 0x40000000, 0x442c2666,
        0xc402d333, 0x44528000, 0x442c2666, 0xc4cd699a, 0x44528000, 0x442c2666,
        0xc4cd699a, 0x4540a000, 0x442c2666, 0xc402d333, 0x4540a000, 0xc12e6666,
        0x4212cccd, 0x40000000, 0x3f800000, 0x00000000, 0x80000000, 0x412e6666,
        0xbf1fec04, 0xbf47e705, 0x80000000, 0x41ac4a79, 0xbf44aa25, 0x80000000,
        0x3f23e321, 0xc1209c04, 0x3f6c4ec4, 0x3ec4ec4f, 0x80000000, 0xc065e864,
        0x3f79a24e, 0x80000000, 0xbe62f0a6, 0x4138f4c3, 0xbf800000, 0x80000000,
        0x00000000, 0x442c2666, 0x3f800000, 0x00000000, 0x00000000, 0x41359999,
        0xbf1fec03, 0xbf47e704, 0x80000000, 0x41ac4a78, 0xbf44aa26, 0x80000000,
        0x3f23e31f, 0xc1209c05, 0x3f6c4ec6, 0x3ec4ec4f, 0x80000000, 0xc065e860,
        0x3f79a24e, 0x80000000, 0xbe62f0a4, 0x4138f4c3, 0xbf800000, 0x80000000,
        0x80000000, 0xbfb33330,
    ],
];
