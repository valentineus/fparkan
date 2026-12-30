use super::*;

// s7i-pass.txt and s7i-expected.json, the first two original instrument passes.
// s7i-single01-vectors.txt, the right instrument after the sky layer in Single.01.
// Lines: input words, ordered device commands (tag, words), post-small and
// post-main R18/basis, clip matrix.
const VECTORS: [&str; 3] = [
    r"00003f09 00000000 00000000 00000000 3fa78d36 00000275 0000018a 00000315 0000022a 3fa66666 00000000 00000000 00000320 00000258 00000000 00000000 00000008 00000001 00000000 00000000 00000320 00000258 00000320 00000258 00000000 3f800000 3d4ccccd 41200000 00000000 00000000 00000000 00000000 3f800000 3fa66666 3dcccccd bf47c9a3 3f200761 384d70a0 43d772e9 bf2002cb bf47cf5e 382489b1 443cf754 38839b48 00000000 3f7ff607 401cdf36 00000000 00000000 00000000 3f800000 bf47d065 3f200834 00000000 43d8e97a bf200834 bf47d065 00000000 443d8d53 00000000 00000000 3f7fffe8 3fafa501 00000000 00000000 00000000 3f800000 bf47c9a3 3f200761 384d70a0 43d772e9 bf2002cb bf47cf5e 382489b1 443cf754 38839b48 00000000 3f7ff607 401cdf36 00000000 00000000 00000000 3f800000
0 00000275 0000018a 000000a0 000000a0 00000000 3f800000
3 3f4b1934 00000000 00000000 00000000 00000000 3f4b1934 00000000 00000000 00000000 00000000 3f1cf6cf 3f1bd7ca 00000000 00000000 c0443483 00000000
2 bf200834 00000000 bf47d065 00000000 3f47d065 00000000 bf200834 00000000 80000000 3f7fffe8 00000000 00000000 c3a04d72 bfafa4f1 444b2570 3f800000
0 00000275 0000018a 000000a0 000000a0 3dcccccd 3f7d70a4
3 3f4b1934 00000000 00000000 00000000 00000000 3f4b1934 00000000 00000000 00000000 00000000 3f1bf44f 3f1bd7ca 00000000 00000000 be9bf44f 00000000
0 00000275 0000018a 000000a0 000000a0 00000000 3f800000
0 00000000 00000000 00000320 00000258 00000000 3f800000
3 3f4bcc26 00000000 00000000 00000000 00000000 3f87dd6f 00000000 00000000 00000000 00000000 3f1c0ad4 3f1aed7f 00000000 00000000 c0430d89 00000000
2 bf200761 384d70a0 bf47c9a3 00000000 3f47cf5e 382489b1 bf2002cb 00000000 80000000 3f7ff607 38839b48 00000000 c3a04ca1 c02018b6 444a2ea5 3f800000
00000275 0000018a 00000315 0000022a 00000320 00000258 00000000 3f800000 3f000000 442f0000 00000000 00000000 00000000 00000000 3f800000 3fa78d36 3abb3ee7 bf47d065 3f200834 00000000 43d8e97a bf200834 bf47d065 00000000 443d8d53 00000000 00000000 3f7fffe8 3fafa501 00000000 00000000 00000000 3f800000
00000000 00000000 00000320 00000258 00000320 00000258 00000000 3f800000 40a00000 442f0000 00000000 00000000 00000000 00000000 3f800000 3fa66666 3abb3ee7 bf47c9a3 3f200761 384d70a0 43d772e9 bf2002cb bf47cf5e 382489b1 443cf754 38839b48 00000000 3f7ff607 401cdf36 00000000 00000000 00000000 3f800000
befdec85 00000000 bef373bb bef34736 3f1e85ec 00000000 bec2fb61 bec2d7b9 00000000 bf4b1921 00000000 00000000 c37e5a63 3f8b5916 43f75c15 43f755cf",
    r"00006b38 00000000 00000000 00000000 3fa78d36 0000000b 0000018a 000000ab 0000022a 3fa66666 00000000 00000000 00000320 00000258 00000000 00000000 00000008 00000001 00000000 00000000 00000320 00000258 00000320 00000258 00000000 3f800000 3d4ccccd 41200000 00000000 00000000 00000000 00000000 3f800000 3fa66666 3dcccccd 3ef2827f bf617577 bc042848 43df2bbe 3f6160a6 3ef298b8 bc7812c0 443e3db9 3c8c8776 389370b4 3f7ff182 402387e8 00000000 00000000 00000000 3f800000 3f6b588e 3ec3effb bdbb793b 43f44711 bec2fc40 3f6c7ebd 3d1b52a6 4439d899 3dcaef79 80000000 3f7eb961 40c16a88 00000000 00000000 00000000 3f800000 3ef2827f bf617577 bc042848 43df2bbe 3f6160a6 3ef298b8 bc7812c0 443e3db9 3c8c8776 389370b4 3f7ff182 402387e8 00000000 00000000 00000000 3f800000
0 0000000b 0000018a 000000a0 000000a0 00000000 3f800000
3 3f4b1934 00000000 00000000 00000000 00000000 3f4b1934 00000000 00000000 00000000 00000000 3f1cf6cf 3f1bd7ca 00000000 00000000 c0443483 00000000
2 bec3effb bdbb793b 3f6b588e 00000000 bf6c7ebd 3d1b52a6 bec2fc40 00000000 00000000 3f7eb961 3dcaef79 00000000 445a6d77 41284be8 c326a244 3f800000
0 0000000b 0000018a 000000a0 000000a0 3dcccccd 3f7d70a4
3 3f4b1934 00000000 00000000 00000000 00000000 3f4b1934 00000000 00000000 00000000 00000000 3f1bf44f 3f1bd7ca 00000000 00000000 be9bf44f 00000000
0 0000000b 0000018a 000000a0 000000a0 00000000 3f800000
0 00000000 00000000 00000320 00000258 00000000 3f800000
3 3f4bcc26 00000000 00000000 00000000 00000000 3f87dd6f 00000000 00000000 00000000 00000000 3f1c0ad4 3f1aed7f 00000000 00000000 c0430d89 00000000
2 3f617577 bc042848 3ef2827f 00000000 bef298b8 bc7812c0 3f6160a6 00000000 b89370b4 3f7ff182 3c8c8776 00000000 c2021fe8 414914e6 c45c5928 3f800000
0000000b 0000018a 000000ab 0000022a 00000320 00000258 00000000 3f800000 3f000000 442f0000 00000000 00000000 00000000 00000000 3f800000 3fa78d36 3abb3ee7 3f6b588e 3ec3effb bdbb793b 43f44711 bec2fc40 3f6c7ebd 3d1b52a6 4439d899 3dcaef79 80000000 3f7eb961 40c16a88 00000000 00000000 00000000 3f800000
00000000 00000000 00000320 00000258 00000320 00000258 00000000 3f800000 40a00000 442f0000 00000000 00000000 00000000 00000000 3f800000 3fa66666 3abb3ee7 3ef2827f bf617577 bc042848 43df2bbe 3f6160a6 3ef298b8 bc7812c0 443e3db9 3c8c8776 389370b4 3f7ff182 402387e8 00000000 00000000 00000000 3f800000
be9b7296 3d94bb97 3f0f5f37 3f0f44ff bf3b9fc8 bcf673a9 be6d919f be6d662d 00000000 bf4a1614 3d774152 3d77141b 442d4a4e c10584c3 c2cba27f c2cae16a",
    r"00000a0f 00000000 00000000 00000000 3fa78d36 000003ee 000002a0 000004ee 000003b1 3f851eb8 00000000 00000000 00000500 00000400 00000000 00000000 00000008 00000001 00000000 00000000 00000500 00000400 00000500 00000400 00000000 3f800000 442f0000 47435000 00000000 00000000 00000000 00000000 3f800000 3f851eb8 37a7c5ac b31dfa16 bf800000 b2cadf23 44240fc6 3f576aa4 b33bbd2e 3f0a5141 447d6d8f bf0a5141 00000000 3f576aa4 43108b92 00000000 00000000 00000000 3f800000 00000000 bf7ff800 00000000 442b3026 3f800000 00000000 80000000 447be2bd 00000000 00000000 3f7ff800 4291c262 00000000 00000000 00000000 3f800000 b31dfa16 bf800000 b2cadf23 44240fc6 3f576aa4 b33bbd2e 3f0a5141 447d6d8f bf0a5141 00000000 3f576aa4 43108b92 00000000 00000000 00000000 3f800000
0 000003ee 000002a0 00000100 00000111 00000000 3f800000
3 3f4b1934 00000000 00000000 00000000 00000000 3f3e7388 00000000 00000000 00000000 00000000 3f1cf6cf 3f1bd7ca 00000000 00000000 c0443483 00000000
2 3f7ff800 00000000 00000000 00000000 80000000 80000000 3f800000 00000000 80000000 3f7ff800 00000000 00000000 c42b2acc c291bdd4 c47be2bd 3f800000
0 000003ee 000002a0 00000100 00000111 3dcccccd 3f7d70a4
3 3f4b1934 00000000 00000000 00000000 00000000 3f3e7388 00000000 00000000 00000000 00000000 3f1bf44f 3f1bd7ca 00000000 00000000 be9bf44f 00000000
0 000003ee 000002a0 00000100 00000111 00000000 3f800000
0 00000000 00000000 00000500 00000400 00000000 3f800000
3 3f5e2966 00000000 00000000 00000000 00000000 3f8ad9e0 00000000 00000000 00000000 00000000 3f001dce 3efe6712 00000000 00000000 c0202542 00000000
2 3f800000 b2cadf23 b31dfa16 00000000 333bbd2e 3f0a5141 3f576aa4 00000000 80000000 3f576aa4 bf0a5141 00000000 c4240fc7 c42755da c441ba4d 3f800000
000003ee 000002a0 000004ee 000003b1 00000500 00000400 00000000 3f800000 3f000000 442f0000 00000000 00000000 00000000 00000000 3f800000 3fa78d36 3abb3ee7 00000000 bf7ff800 00000000 442b3026 3f800000 00000000 80000000 447be2bd 00000000 00000000 3f7ff800 4291c262 00000000 00000000 00000000 3f800000
00000000 00000000 00000500 00000400 00000500 00000400 00000000 3f800000 40a00000 442f0000 00000000 00000000 00000000 00000000 3f800000 3f851eb8 3abb3ee7 b31dfa16 bf800000 b2cadf23 44240fc6 3f576aa4 b33bbd2e 3f0a5141 447d6d8f bf0a5141 00000000 3f576aa4 43108b92 00000000 00000000 00000000 3f800000
3f4b12db 00000000 00000000 00000000 00000000 00000000 3f1bf44f 3f1bd7ca 00000000 bf3e6d94 00000000 00000000 c407cbca 4258d952 c4198629 c419569b",
];

const STATE_CALLS: [[u32; 4]; 9] = [
    [9, 1, 0, 0],
    [2, 25, 8, 0],
    [2, 15, 0, 0],
    [2, 7, 1, 0],
    [2, 14, 1, 0],
    [2, 23, 4, 0],
    [2, 7, 0, 0],
    [2, 14, 0, 0],
    [2, 23, 8, 0],
];

pub(super) fn parse_words(line: &str) -> Vec<u32> {
    line.split_whitespace()
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect()
}

pub(super) fn compare_input(ngi: &Ngi, line: u32, mode: u32, state: &[u32], matrix: &[u32]) {
    compare_row(line, "mode", &[renderer(ngi)[0x118 / 4] & 0xff], &[mode]);
    compare_row(line, "R18", &renderer(ngi)[0x18 / 4..=0x58 / 4], state);
    compare_row(line, "basis", basis(ngi), matrix);
}

fn prepare_main(
    ngi: &mut Ngi,
    dx7: &mut Dx7,
    matrix: &[u32; 16],
    fov: u32,
    rect: [u32; 4],
    input_state: &[u32],
    line: u32,
) {
    // Client dimensions supplied by GetClientRect during renderer construction.
    renderer_mut(&mut ngi.heap, ngi.world_renderer)[0x28 / 4..0x30 / 4]
        .copy_from_slice(&[rect[2].wrapping_sub(rect[0]), rect[3].wrapping_sub(rect[1])]);
    ngi.terrain_camera(dx7, Some(matrix), fov, rect, None);
    match input_state[8..10] {
        [0x3d4ccccd, 0x41200000] => {
            ngi.begin_terrain_layer(dx7, layer_va(ngi, 13));
            ngi.end_terrain_layer(dx7, layer_va(ngi, 13));
        }
        [0x442f0000, 0x47435000] => {
            ngi.begin_terrain_layer(dx7, layer_va(ngi, 4));
            ngi.end_terrain_layer(dx7, layer_va(ngi, 4));
        }
        [0x40a00000, 0x442f0000] => {}
        _ => panic!("capture line {line} unexpected principal camera layer"),
    }
    compare_input(ngi, line, 1, input_state, matrix);
    dx7.view_log.clear();
}

fn prepare_states(ngi: &mut Ngi, dx7: &mut Dx7, values: [u32; 3]) {
    let renderer = renderer_mut(&mut ngi.heap, ngi.world_renderer);
    for (state, value) in
        [7, 14, 23]
            .into_iter()
            .zip(values)
            .chain([(19, 2), (20, 1), (25, 8), (15, 0), (27, 0)])
    {
        renderer[71 + state as usize] = value;
        dx7.device_set_render_state(ngi.globals.device, state, value);
    }
    assert_eq!(renderer[46], 1);
    dx7.state_log.clear();
}

#[test]
fn instrument_view_preserves_initial_render_states() {
    // s7i-pass.py, native row 16137 with the three initial RS variants.
    let input = parse_words(VECTORS[0].lines().next().unwrap());
    let cases: [([u32; 3], &[[u32; 4]], &[[u32; 4]]); 3] = [
        ([1, 1, 4], &[], &[]),
        (
            [1, 0, 3],
            &[[2, 14, 1, 0], [2, 23, 4, 0]],
            &[[2, 14, 0, 0], [2, 23, 3, 0]],
        ),
        (
            [0, 1, 5],
            &[[2, 7, 1, 0], [2, 23, 4, 0]],
            &[[2, 7, 0, 0], [2, 23, 5, 0]],
        ),
    ];
    let assert_states = |ngi: &Ngi, dx7: &mut Dx7, values| {
        let log_len = dx7.state_log.len();
        for (state, expected) in [7, 14, 23].into_iter().zip(values) {
            assert_eq!(renderer(ngi)[71 + state as usize], expected);
            let mut actual = 0;
            assert_eq!(
                dx7.device_get_render_state(ngi.globals.device, state, &mut actual),
                0
            );
            assert_eq!(actual, expected);
        }
        // Exclude the test's observation calls from the original call sequence.
        dx7.state_log.truncate(log_len);
    };
    for (initial, before, after) in cases {
        let (mut dx7, mut ngi) = started_layers();
        prepare_main(
            &mut ngi,
            &mut dx7,
            input[67..83].try_into().unwrap(),
            input[9],
            input[10..14].try_into().unwrap(),
            &input[18..35],
            input[0],
        );
        prepare_states(&mut ngi, &mut dx7, initial);
        let expected_before = [STATE_CALLS[..3].as_ref(), before].concat();
        let expected_after = [expected_before.as_slice(), after].concat();
        let mut clears = 0;
        let rect: [u32; 4] = input[5..9].try_into().unwrap();
        let world = ngi.instrument_view(
            &mut dx7,
            |dx7| dx7,
            |dx7, ngi, rectangle| {
                if clears == 0 {
                    assert_eq!(rectangle, Some(rect.map(|word| word as i32)));
                    assert!(dx7.state_log.is_empty());
                    assert_states(ngi, dx7, initial);
                } else {
                    assert_eq!(clears, 1);
                    assert_eq!(rectangle, None);
                    assert_eq!(dx7.state_log, expected_before);
                    assert_states(ngi, dx7, [1, 1, 4]);
                }
                clears += 1;
            },
            1,
            input[51..67].try_into().unwrap(),
            input[4],
            rect,
            true,
            1,
        );
        assert!(world.is_some());
        assert_eq!(clears, 2);
        assert_eq!(dx7.state_log, expected_after);
        assert_states(&ngi, &mut dx7, initial);
    }
}

#[test]
fn instrument_views_match_native_passes() {
    let (mut dx7, mut ngi) = started_layers();
    let refs = renderer(&ngi)[1];
    let maps = ngi.heap.modules.clone();
    let blocks = ngi.heap.blocks.len();
    let identity = [
        0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000,
    ];
    for pair in &ngi.terrain_view.instruments {
        assert_eq!(&pair.owner[0x20 / 4..0x60 / 4], &identity);
        assert_eq!(&pair.owner[0x60 / 4..0xa0 / 4], &identity);
        assert_eq!(
            pair.wrapper[1..],
            [pair.owner_address, pair.owner_address + 4]
        );
    }
    for (side, vector) in [1, 0, 1].into_iter().zip(VECTORS) {
        let rows: Vec<_> = vector.lines().map(parse_words).collect();
        let input = &rows[0];
        let expected_calls: Vec<_> = rows[1..10]
            .iter()
            .map(|row| (row[0], row[1..].to_vec()))
            .collect();
        let post_small = &rows[10];
        let post_main = &rows[11];
        let clip = &rows[12];
        let line = input[0];
        let matrix: &[u32; 16] = input[51..67].try_into().unwrap();
        let main_matrix: &[u32; 16] = input[67..83].try_into().unwrap();
        let rect: [u32; 4] = input[5..9].try_into().unwrap();
        let fov = input[4];
        assert_eq!(input[14..18], [0, 0, 8, 1]);
        assert_eq!(&input[35..51], main_matrix);

        // Empty passes still submit both cameras and, with reflections enabled,
        // perform both clears. With reflections disabled only the explicit one remains.
        // The repeated nonempty pass exercises the equal cached matrix path.
        for (nonempty, use_reflections) in [(true, 1), (true, 1), (false, 1), (true, 0), (false, 0)]
        {
            prepare_main(
                &mut ngi,
                &mut dx7,
                main_matrix,
                input[9],
                input[10..14].try_into().unwrap(),
                &input[18..35],
                line,
            );
            prepare_states(&mut ngi, &mut dx7, input[14..17].try_into().unwrap());
            let other = ngi.terrain_view.instruments[1 - side];
            let main = ngi.terrain_view.main;
            let current = ngi.terrain_view.instruments[side];
            let mut expected_owner = current.owner;
            expected_owner[0x20 / 4..0x60 / 4].copy_from_slice(matrix);
            expected_owner[0x60 / 4..0xa0 / 4].copy_from_slice(matrix);
            expected_owner[0x120 / 4] = 0;
            let mut expected_component = current.component;
            expected_component[0x10 / 4..0x20 / 4].copy_from_slice(&rect);
            expected_component[0x234 / 4] = fov;
            let layer_before = (layer_desc(&ngi, 0), layer_saved(&ngi, 0));
            let mut clears = 0;
            let view = ngi.instrument_view(
                &mut dx7,
                |dx7| dx7,
                |dx7, ngi, clear_rect| {
                    assert_eq!(renderer(ngi)[1], refs);
                    assert_eq!(ngi.heap.modules, maps);
                    if clears == 0 {
                        assert_eq!(clear_rect, Some(rect.map(|word| word as i32)));
                        assert!(dx7.view_log.is_empty());
                        assert!(dx7.state_log.is_empty());
                        compare_input(ngi, line, input[17], &input[18..35], &input[35..51]);
                    } else {
                        assert_eq!(use_reflections, 1);
                        assert_eq!(clears, 1);
                        assert_eq!(clear_rect, None);
                        assert_eq!(dx7.viewport().unwrap().as_slice(), expected_calls[0].1);
                        let count = if nonempty { 6 } else { 3 };
                        assert_eq!(dx7.view_log, expected_calls[..count]);
                        assert_eq!(dx7.state_log, STATE_CALLS[..6]);
                        let mut state = post_small[..17].to_vec();
                        if !nonempty {
                            state[8] = 0x40a00000;
                        }
                        compare_input(ngi, line, 1, &state, &post_small[17..]);
                    }
                    clears += 1;
                },
                side,
                matrix,
                fov,
                rect,
                nonempty,
                use_reflections,
            );
            assert_eq!(clears, 1 + use_reflections);
            assert_eq!(dx7.state_log, STATE_CALLS);
            if nonempty {
                assert_eq!(dx7.view_log, expected_calls);
                let world = view.unwrap();
                compare_row(
                    line,
                    "world viewport",
                    &world.viewport,
                    &expected_calls[3].1,
                );
                compare_row(
                    line,
                    "world projection",
                    &world.projection,
                    &expected_calls[4].1,
                );
                compare_row(line, "world view", &world.view, &expected_calls[2].1);
                compare_row(
                    line,
                    "clip",
                    &world
                        .vulkan_camera()
                        .unwrap()
                        .clip_from_world
                        .map(f32::to_bits),
                    clip,
                );
            } else {
                assert!(view.is_none());
                assert_eq!(
                    dx7.view_log,
                    [expected_calls[..3].to_vec(), expected_calls[6..].to_vec()].concat()
                );
                assert_eq!(layer_desc(&ngi, 0), layer_before.0);
                assert_eq!(layer_saved(&ngi, 0), layer_before.1);
            }
            compare_input(&ngi, line, 1, &post_main[..17], &post_main[17..]);
            for (state, value) in [7, 14, 23].into_iter().zip(&input[14..17]) {
                assert_eq!(renderer(&ngi)[71 + state], *value);
                let mut device_value = 0;
                assert_eq!(
                    dx7.device_get_render_state(
                        ngi.globals.device,
                        state as u32,
                        &mut device_value
                    ),
                    0
                );
                assert_eq!(device_value, *value);
            }
            assert_eq!(renderer(&ngi)[1], refs);
            assert_eq!(ngi.heap.modules, maps);
            assert_eq!(ngi.heap.blocks.len(), blocks);
            assert_eq!(ngi.terrain_view.main.owner, main.owner);
            assert_eq!(ngi.terrain_view.main.component, main.component);
            assert_eq!(ngi.terrain_view.instruments[side].owner, expected_owner);
            assert_eq!(
                ngi.terrain_view.instruments[side].component,
                expected_component
            );
            assert_eq!(ngi.terrain_view.instruments[1 - side].owner, other.owner);
            assert_eq!(
                ngi.terrain_view.instruments[1 - side].component,
                other.component
            );
            assert_eq!(ngi.terrain_view.owner_7355c, current.owner_address);
            assert_eq!(ngi.terrain_view.guard_73994, 1);
            assert_eq!(ngi.terrain_view.atexit, 0x10055100);
        }
    }
}

pub(super) fn trace_calls(row: &[u32]) -> Vec<(u32, Vec<u32>)> {
    let mut offset = 79;
    let mut calls = Vec::new();
    for _ in 0..row[78] {
        let tag = row[offset];
        offset += 1;
        let length = if tag == 0 { 6 } else { 16 };
        calls.push((tag, row[offset..offset + length].to_vec()));
        offset += length;
    }
    assert_eq!(offset, row.len());
    calls
}

#[test]
#[ignore]
fn instrument_view_trace_matches_original() {
    let trace = std::env::var("FPARKAN_VIEW_TRACE").expect("FPARKAN_VIEW_TRACE");
    let text = std::fs::read_to_string(trace).unwrap();
    let rows: Vec<_> = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(parse_words)
        .collect();
    assert!(matches!(rows.len(), 507 | 33));
    let (mut dx7, mut ngi) = started_layers();
    let refs = renderer(&ngi)[1];
    let maps = ngi.heap.modules.clone();
    let mut groups = 0;
    for (index, group) in rows.windows(4).enumerate() {
        let [first, begin, end, main] = group else {
            unreachable!()
        };
        if [first[2], begin[2], end[2], main[2]] != [11, 9, 8, 11]
            || begin[0] != 0
            || end[0] != 0
            || first[54] >= main[54]
        {
            continue;
        }
        let line = first[1];
        let d = &first[37..62];
        let m = &main[37..62];
        let rect = [
            d[15],
            d[16],
            d[15].wrapping_add(d[17]),
            d[16].wrapping_add(d[18]),
        ];
        let main_rect = [
            m[15],
            m[16],
            m[15].wrapping_add(m[17]),
            m[16].wrapping_add(m[18]),
        ];
        let side = usize::from(rect[0] >= (main_rect[2] - main_rect[0]) / 2);
        assert_ne!(d[5], 0);
        assert_ne!(m[5], 0);
        prepare_main(
            &mut ngi,
            &mut dx7,
            main[62..78].try_into().unwrap(),
            m[3],
            main_rect,
            &first[4..21],
            line,
        );
        compare_input(&ngi, line, first[3], &first[4..21], &first[21..37]);
        prepare_states(&mut ngi, &mut dx7, [0, 0, 8]);
        let expected: Vec<_> = group.iter().flat_map(|row| trace_calls(row)).collect();
        assert_eq!(expected.len(), 9);
        let view = ngi
            .instrument_view(
                &mut dx7,
                |dx7| dx7,
                |dx7, ngi, clear| {
                    if let Some(rectangle) = clear {
                        assert_eq!(rectangle, rect.map(|word| word as i32));
                        assert!(dx7.view_log.is_empty());
                        compare_input(ngi, line, first[3], &first[4..21], &first[21..37]);
                    } else {
                        assert_eq!(dx7.view_log, expected[..6]);
                        compare_input(ngi, main[1], main[3], &main[4..21], &main[21..37]);
                    }
                },
                side,
                first[62..78].try_into().unwrap(),
                d[3],
                rect,
                true,
                1,
            )
            .unwrap();
        assert_eq!(dx7.view_log, expected, "trace line {line}");
        assert_eq!(dx7.state_log, STATE_CALLS, "trace line {line}");
        compare_row(line, "world viewport", &view.viewport, &expected[3].1);
        compare_row(line, "world projection", &view.projection, &expected[4].1);
        compare_row(line, "world view", &view.view, &expected[2].1);
        if let Some(next) = rows.get(index + 4) {
            compare_input(&ngi, next[1], next[3], &next[4..21], &next[21..37]);
        }
        assert_eq!(renderer(&ngi)[1], refs);
        assert_eq!(ngi.heap.modules, maps);
        groups += 1;
    }
    assert_eq!(groups, if rows.len() == 507 { 19 } else { 1 });
    eprintln!(
        "matched {groups} instrument groups ({} ordered device commands)",
        groups * 9
    );
}

// This test exercises only SetTransform through the captured Dx7 device.
// All other COM calls indicate an unexpected change to the test path.
struct InstrumentWorldCom<'a>(&'a mut Dx7);

macro_rules! unexpected_instrument_com {
    ($($name:ident($($arg:ty),*) -> $ret:ty;)*) => {
        $(fn $name(&mut self, $(_: $arg),*) -> $ret {
            panic!(concat!("unexpected instrument COM call: ", stringify!($name)))
        })*
    };
}

impl fparkan_x87::ngi32::render::Com for InstrumentWorldCom<'_> {
    fn device_set_transform(&mut self, device: u32, kind: u32, matrix: &[u32; 16]) -> u32 {
        CtorCom::device_set_transform(self.0, device, kind, matrix)
    }

    unexpected_instrument_com! {
        draw_flip_to_gdi(u32) -> u32;
        draw_restore_all(u32) -> u32;
        surface_blt(u32, Option<[i32; 4]>, u32, Option<[i32; 4]>, u32, u32) -> u32;
        surface_blt_fast(u32, u32, u32, u32, Option<[i32; 4]>, u32) -> u32;
        surface_flip(u32, u32, u32) -> u32;
        surface_flip_status(u32, u32) -> u32;
        surface_is_lost(u32) -> u32;
        device_begin_scene(u32) -> u32;
        device_end_scene(u32) -> u32;
        device_clear(u32, u32, Option<[i32; 4]>, u32, u32, u32, u32) -> u32;
        device_set_material(u32, Option<&[u32; 17]>) -> u32;
        device_get_material(u32, Option<&mut [u32; 17]>) -> u32;
        device_set_light(u32, u32, Option<&[u32; 26]>) -> u32;
        device_get_light(u32, u32, Option<&mut [u32; 26]>) -> u32;
        device_light_enable(u32, u32, u32) -> u32;
        device_get_light_enable(u32, u32, &mut u32) -> u32;
        device_set_clip_plane(u32, u32, Option<&[u32; 4]>) -> u32;
        device_get_clip_plane(u32, u32, Option<&mut [u32; 4]>) -> u32;
        sleep(u32) -> ();
        get_client_rect(u32, &mut [i32; 4]) -> u32;
        client_to_screen(u32, &mut [i32; 2]) -> u32;
    }
}

#[test]
fn instrument_repeats_on_the_started_renderer_inside_camera_callback() {
    // GOG iron3d.dll 0x60de0 → 0x412a0, Ngi32.dll 0x8750, 0x8680,
    // 0x86e0 and 0x8700. s7i-pass.txt records APPLY 1, RS 25/15 and
    // the ordered depth writes and restores for the instrument pass.
    // Keep the renderer and device from startup. No cache or device state
    // is seeded between passes, unlike the isolated instrument vectors.
    let (mut dx7, mut ngi) = started_layers();
    let input = parse_words(VECTORS[0].lines().next().unwrap());
    prepare_main(
        &mut ngi,
        &mut dx7,
        input[67..83].try_into().unwrap(),
        input[9],
        input[10..14].try_into().unwrap(),
        &input[18..35],
        input[0],
    );
    let address = ngi.world_renderer;
    assert_ne!(address, 0);
    assert_eq!(address, ngi.drivers.renderer);
    assert_ne!(ngi.globals.device, 0);
    assert_eq!(renderer(&ngi)[46], 1);
    assert_eq!(
        [19, 20, 27].map(|state| renderer(&ngi)[71 + state]),
        [2, 1, 0]
    );
    let states = [7, 14, 23];
    let initial = states.map(|state| renderer(&ngi)[71 + state]);
    let rect: [u32; 4] = input[5..9].try_into().unwrap();
    let mut slot = 0;

    // The first camera callback toggles the frame flag and returns with
    // debugging disabled. The next one executes the normal scene body.
    ngi.camera_callback_60de0(
        &mut dx7,
        address,
        &mut slot,
        |_, _, _, _| unreachable!(),
        |_, _, _, _, _| unreachable!(),
        |_, _| unreachable!(),
        |_, _| unreachable!(),
    )
    .unwrap();
    assert_eq!(ngi.terrain_view.overlay_toggle_10a618, 1);

    ngi.camera_callback_60de0(
        &mut dx7,
        address,
        &mut slot,
        |dx7, device, state, value| CtorCom::device_set_render_state(dx7, device, state, value),
        |dx7, r, addr, globals, stack| {
            fparkan_x87::ngi32::render::set_world_8090(
                r,
                addr,
                globals,
                &mut InstrumentWorldCom(dx7),
                stack,
                None,
            );
        },
        |_, _| unreachable!(),
        |dx7, ngi| {
            assert_eq!(states.map(|state| renderer(ngi)[71 + state]), [0, 0, 8]);
            for _ in 0..2 {
                dx7.state_log.clear();
                let mut clears = 0;
                let view = ngi.instrument_view(
                    dx7,
                    |dx7| dx7,
                    |dx7, ngi, rectangle| {
                        if clears == 0 {
                            assert_eq!(rectangle, Some(rect.map(|word| word as i32)));
                            assert!(dx7.state_log.is_empty());
                            assert_eq!(states.map(|state| renderer(ngi)[71 + state]), [0, 0, 8]);
                        } else {
                            assert_eq!(clears, 1);
                            assert_eq!(rectangle, None);
                            assert_eq!(dx7.state_log.as_slice(), &STATE_CALLS[..6]);
                            assert_eq!(states.map(|state| renderer(ngi)[71 + state]), [1, 1, 4]);
                        }
                        clears += 1;
                    },
                    1,
                    input[51..67].try_into().unwrap(),
                    input[4],
                    rect,
                    true,
                    1,
                );
                assert!(view.is_some());
                assert_eq!(clears, 2);
                // 0x8750 applies block 1 and restores 25/15 to 7/1, so
                // 0x8680 emits 25=8 and 15=0 even on the repeated pass.
                assert_eq!(dx7.state_log.as_slice(), &STATE_CALLS);
                assert_eq!(states.map(|state| renderer(ngi)[71 + state]), [0, 0, 8]);
                assert_eq!(
                    [19, 20, 25, 15, 27].map(|state| renderer(ngi)[71 + state]),
                    [2, 1, 8, 0, 0]
                );
            }
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(states.map(|state| renderer(&ngi)[71 + state]), initial);
    assert_eq!(slot, 23);
    for (state, expected) in states.into_iter().zip(initial) {
        let mut actual = 0;
        assert_eq!(
            dx7.device_get_render_state(ngi.globals.device, state as u32, &mut actual),
            0
        );
        assert_eq!(actual, expected);
    }
}
