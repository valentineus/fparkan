use super::*;
use crate::ffi::dx7_tests::{open_terrain_shade_for_test, started_textures};

const FIELDS: [usize; 4] = [0xc / 4, 0x10 / 4, 0xbb8 / 4, 0xbcc / 4];

fn shade_fields(heap: &Heap, shade: u32) -> [u32; 4] {
    FIELDS.map(|i| heap.word(shade + 4 * i as u32, 0))
}

#[test]
fn terrain_start_of_frame_matches_native_selection_vectors() {
    // s7j6c-open.txt SEL: every query outcome and every initialization byte.
    let (_, mut ngi) = started_textures();
    let shade = 0x30000000;
    let mut pair = ngi.terrain_view.main;
    pair.component[0x220 / 4] = 0x12341234;
    pair.component[0x280 / 4] = 0x87654321;
    for result in [0, 1, 0x100, 0x80000000] {
        for out in [0, 1, 0x87654321] {
            for ready in [0, 1, 0x100, 0xffffffff] {
                pair.component[0x288 / 4] = ready;
                let mut expected = vec![0xcdcdcdcd; 0x1950 / 4];
                expected[0] = 0x10065108;
                ngi.heap.blocks.insert(shade, expected.clone());
                let mut ctx = (&mut ngi.heap, Vec::new());
                start_of_frame_2a070(
                    &mut ctx,
                    |ctx| &mut *ctx.0,
                    shade,
                    &pair,
                    |(_, calls), current, this, id, slot| {
                        assert_eq!(this, pair.component_address);
                        assert_eq!(current.component, pair.component);
                        assert_eq!(id, 8);
                        calls.push((id, [0; 3]));
                        *slot = out;
                        result
                    },
                    |(_, calls), method, args| calls.push((method, args)),
                );
                let mut calls = vec![(8, [0; 3])];
                if result == 0 {
                    calls.push((0x2a0a4, [0x6a3fc, 0x6c144, 0x6c15c]));
                }
                if ready == 0 || ready == 0x100 {
                    calls.push((0x4e470, [0x6a3fc, 0x6dc98, 0x6dcac]));
                    calls.push((0x4d8a0, [0x6a3fc, 0x6dc98, 0x6dcac]));
                }
                assert_eq!(ctx.1, calls);
                for (i, word) in
                    FIELDS
                        .into_iter()
                        .zip([out, 0x12341234, pair.component_address, 0x87654321])
                {
                    expected[i] = word;
                }
                assert_eq!(ctx.0.blocks[&shade], expected);
            }
        }
    }
}

#[test]
fn terrain_start_of_frame_keeps_the_selected_primitive_buffer() {
    // s7j5-active.txt S: successful real owner query, alternating buffers.
    let (mut dx7, mut ngi) = started_textures();
    let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let buffers = ngi.terrain_buffers.primitive_buffers;
    let mut pair = ngi.terrain_view.main;
    for j in [0, 1, 0] {
        for ready in [0, 1, 0x100, 0xffffffff] {
            for reflection in [0, 1, 0x80000000, 0xffffffff] {
                pair.component[0x220 / 4] = buffers[j];
                pair.component[0x288 / 4] = ready;
                pair.component[0x280 / 4] = reflection;
                let mut expected = ngi.heap.blocks[&shade].clone();
                let mut ctx = (&mut ngi.heap, Vec::new());
                start_of_frame_2a070(
                    &mut ctx,
                    |ctx| &mut *ctx.0,
                    shade,
                    &pair,
                    |(_, calls), pair, this, id, out| {
                        calls.push((id, [0; 3]));
                        buffering_camera::query_4d140(
                            &pair.component,
                            this,
                            id,
                            out,
                            |this, id, out| pair.query_owner(this, id, out),
                        )
                    },
                    |(_, calls), method, args| calls.push((method, args)),
                );
                let mut calls = vec![(8, [0; 3])];
                if ready == 0 || ready == 0x100 {
                    calls.push((0x4e470, [0x6a3fc, 0x6dc98, 0x6dcac]));
                    calls.push((0x4d8a0, [0x6a3fc, 0x6dc98, 0x6dcac]));
                }
                assert_eq!(ctx.1, calls);
                let selected = [
                    pair.owner_address,
                    buffers[j],
                    pair.component_address,
                    reflection,
                ];
                for (i, word) in FIELDS.into_iter().zip(selected) {
                    expected[i] = word;
                }
                assert_eq!(ctx.0.blocks[&shade], expected);
                pair.component[0x220 / 4] = buffers[1 - j];
                assert_eq!(shade_fields(ctx.0, shade), selected);
            }
        }
    }
}

#[test]
fn terrain_set_current_camera_matches_native_set_vectors() {
    // s7j6c-open.txt SET and SETNULL, with the native initial owner slot.
    let owner = 0x11110000;
    let other = 0x22220000;
    for old in [0, 1, 0x100, 0x80000000, 0xffffffff] {
        for mode in 0..3 {
            for r in [0, 1, 0x100, 0x80000001] {
                let mut ctx = (old, Vec::new());
                let eax = set_current_camera_4fd40(
                    &mut ctx,
                    old,
                    owner,
                    |(_, calls), this, id, slot| {
                        assert_eq!(this, owner);
                        assert_eq!(id, 0x12);
                        assert_eq!(*slot, owner);
                        calls.push(0x12);
                        if mode != 2 {
                            *slot = other;
                        }
                        if mode == 0 {
                            0x100
                        } else {
                            0
                        }
                    },
                    |(_, calls), args| {
                        assert_eq!(args, [0x6a3fc, 0x6e144, 0x6c124]);
                        calls.push(0xe);
                    },
                    |(current, calls), slot| {
                        assert_eq!(slot, if mode == 2 { owner } else { other });
                        calls.push(if slot == other { 1 } else { 2 });
                        *current = 0xbeefcafe;
                        Some(r)
                    },
                );
                let expected = if old == 0 {
                    vec![]
                } else {
                    match mode {
                        0 => vec![0x12, 1],
                        1 => vec![0x12, 0xe, 1],
                        2 => vec![0x12, 0xe, 2],
                        _ => unreachable!(),
                    }
                };
                assert_eq!(ctx.1, expected);
                assert_eq!(ctx.0, if old == 0 { 0 } else { 0xbeefcafe });
                assert_eq!(eax, Some(if old == 0 { 0 } else { r }));
            }
        }
    }
    assert_eq!(
        set_current_camera_4fd40(
            &mut (),
            0,
            0,
            |_, _, _, _| unreachable!(),
            |_, _| unreachable!(),
            |_, _| unreachable!()
        ),
        Some(0)
    );
}

#[test]
#[ignore]
fn terrain_open_trace_matches_original() {
    replay_camera_open(None);
}

#[test]
#[ignore]
fn terrain_layer_bind_matches_original() {
    let trace = std::env::var("FPARKAN_LAYER_BIND").expect("FPARKAN_LAYER_BIND");
    let rows: Vec<[u32; 68]> = std::fs::read_to_string(trace)
        .unwrap()
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .expect("68 layer-bind trace words")
        })
        .collect();
    assert_eq!(rows.len(), 132);
    replay_camera_open(Some(&rows));
}

fn replay_camera_open(bind_rows: Option<&[[u32; 68]]>) {
    use fparkan_terrain::camera_layer::layer_1e940;
    use std::collections::BTreeSet;

    let trace = std::env::var("FPARKAN_CAMERA_OPEN").expect("FPARKAN_CAMERA_OPEN");
    let previous_live = std::path::Path::new(&trace).with_file_name("s7l3-previous-live.hex");
    let plane_rows: Vec<[u32; 65]> = std::fs::read_to_string(previous_live)
        .unwrap()
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .expect("65 previous-live trace words")
        })
        .collect();
    assert_eq!(plane_rows.len(), 132);
    let mut plane_rows = plane_rows.iter();
    let text = std::fs::read_to_string(trace).unwrap();
    let rows: Vec<[u32; 38]> = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .expect("38 camera-open trace words")
        })
        .collect();
    assert_eq!(rows.len(), 169);
    let (mut dx7, mut ngi) = started_textures();
    let globals = ngi.terrain_view.camera_globals_73460;
    let first = &rows[0];
    assert_eq!(&first[..2], &[1, 1]);
    // Construct the recorded camera identities through the same factory as the game.
    ngi.terrain_view.main = CameraPair::new(
        first[2],
        first[3],
        false,
        &globals,
        &mut ngi.terrain_view.stack,
        |size| {
            assert_eq!(size, 40);
            first[2].wrapping_add(0x1b8)
        },
    );
    for (side, kind) in [2, 3].into_iter().enumerate() {
        let row = rows.iter().find(|row| row[1] == kind).unwrap();
        ngi.terrain_view.instruments[side] = CameraPair::new(
            row[2],
            row[3],
            true,
            &globals,
            &mut ngi.terrain_view.stack,
            |size| {
                assert_eq!(size, 40);
                row[2].wrapping_add(0x1b8)
            },
        );
    }
    let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let renderer = ngi.world_renderer;
    let buffer = ngi.terrain_buffers.primitive_buffers[0];
    let refs = ngi.heap.word(renderer + 4, 0);
    let native_renderer = first[4];
    let native_buffer = first[5];
    let native_shade = first[28];
    let layers: [u32; 18] = std::array::from_fn(|i| {
        if i < 4 {
            layer_1e940(&ngi.heap, buffer, 0, i as u32)
        } else {
            layer_1e940(&ngi.heap, buffer, 1, i as u32 - 4)
        }
    });
    assert_eq!(layers.iter().collect::<BTreeSet<_>>().len(), 18);
    let mut native_layers = None;
    let mut bind_count = 0;
    let mut pair_count = 0;
    let mut eye_count = 0;
    let mut restore_count = 0;
    let translate = |words: &[u32]| {
        assert!(matches!(words[1], 0) || words[1] == native_buffer);
        [
            words[0],
            if words[1] == 0 { 0 } else { buffer },
            words[2],
            words[3],
        ]
    };
    // The first native selection starts with four zero fields. Subsequent
    // inputs are checked against the state left by the preceding event.
    assert_eq!(&first[29..33], &[0; 4]);
    for i in FIELDS {
        ngi.heap.set_word(shade + 4 * i as u32, 0, 0);
    }
    let mut counts = [0; 5];
    let mut last_owner = 0;
    let mut frame = 0;
    let mut previous_kind = 4;
    let mut frame_main = None;
    let mut opened_main = false;
    for row in rows {
        let f = row[0];
        let kind = row[1] as usize;
        let location = (f, kind);
        assert!(kind < 5);
        if f != frame {
            assert_eq!(f, frame + 1);
            assert!(matches!(previous_kind, 1 | 4));
            if frame != 0 {
                assert!(opened_main);
            }
            frame = f;
            frame_main = None;
            opened_main = false;
        }
        assert_eq!(row[4], native_renderer, "{location:?}");
        assert_eq!(row[5], native_buffer, "{location:?}");
        assert_eq!(row[28], native_shade, "{location:?}");
        assert_eq!(row[37], u32::from(matches!(kind, 2 | 3)), "{location:?}");
        assert_eq!(
            shade_fields(&ngi.heap, shade),
            translate(&row[29..33]),
            "{location:?} before"
        );
        assert_eq!(
            ngi.terrain_view.owner_7355c, last_owner,
            "{location:?} current before"
        );
        let mut expected_shade = ngi.heap.blocks[&shade].clone();
        let before_restore = (bind_rows.is_some() && kind == 4)
            .then(|| layers.map(|layer| ngi.heap.blocks[&layer].clone()));
        let matrix: [u32; 16] = row[12..28].try_into().unwrap();
        let fov = row[11];
        let identity = (row[2], row[3], matrix, fov);
        let check_pair = |pair: &CameraPair| {
            assert_eq!(
                (pair.owner_address, pair.component_address),
                (row[2], row[3]),
                "{location:?}"
            );
            assert_eq!(
                [pair.component[0x21c / 4], pair.component[0x220 / 4]],
                [renderer, buffer],
                "{location:?}"
            );
            assert_eq!(
                [
                    pair.component[0x280 / 4],
                    pair.component[0x224 / 4],
                    pair.component[0x228 / 4],
                    pair.component[0x288 / 4],
                    pair.component[0x20 / 4],
                    pair.component[0x234 / 4]
                ],
                [row[6], row[7], row[8], row[9], row[10], fov],
                "{location:?}"
            );
        };
        match kind {
            0 | 1 if kind == 0 || f == 1 => {
                assert!(frame_main.is_none() && !opened_main);
                assert!(kind == 0 && f != 1 || kind == 1 && f == 1);
                frame_main = Some(identity);
                if (
                    ngi.terrain_view.main.owner_address,
                    ngi.terrain_view.main.component_address,
                ) != (row[2], row[3])
                {
                    ngi.terrain_view.main = CameraPair::new(
                        row[2],
                        row[3],
                        false,
                        &globals,
                        &mut ngi.terrain_view.stack,
                        |size| {
                            assert_eq!(size, 40);
                            row[2].wrapping_add(0x1b8)
                        },
                    );
                    ngi.terrain_view.main.owner[0x184 / 4] = renderer;
                    ngi.notify_camera_pair_4fb60(0, 1);
                }
                ngi.prepare_terrain_camera(Some(&matrix), fov, [0, 0, 800, 600], None);
                check_pair(&ngi.terrain_view.main);
                let result = ngi.set_current_main_camera_13be5(&mut dx7);
                if f == 1 {
                    assert_eq!(result, Some(0));
                    assert_eq!(shade_fields(&ngi.heap, shade), translate(&row[29..33]));
                    let mut pair = ngi.terrain_view.main;
                    assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut pair), None);
                    ngi.terrain_view.main = pair;
                    opened_main = true;
                } else {
                    assert_eq!(result, None);
                }
                last_owner = row[2];
            }
            1 => {
                assert_eq!(previous_kind, 0);
                assert!(!opened_main);
                assert_eq!(frame_main, Some(identity));
                check_pair(&ngi.terrain_view.main);
                let mut pair = ngi.terrain_view.main;
                assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut pair), None);
                ngi.terrain_view.main = pair;
                last_owner = row[2];
                opened_main = true;
            }
            2 | 3 => {
                assert!(opened_main && matches!(previous_kind, 1 | 4));
                let side = kind - 2;
                let mut pair = ngi.terrain_view.instruments[side];
                pair.owner[0x60 / 4..0xa0 / 4].copy_from_slice(&matrix);
                buffering_camera::camera_set_rect_4efa0(
                    &mut pair.component,
                    &[0, 0, 800, 600],
                    &mut (),
                    &mut report_uninitialized,
                );
                buffering_camera::set_fov_4d7b0(
                    &mut pair.component,
                    fov,
                    &mut (),
                    &mut report_uninitialized,
                );
                check_pair(&pair);
                assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut pair), None);
                ngi.terrain_view.instruments[side] = pair;
                last_owner = row[2];
            }
            4 => {
                assert!(opened_main && matches!(previous_kind, 2 | 3));
                assert_eq!(frame_main, Some(identity));
                let mut main = ngi.terrain_view.main;
                check_pair(&main);
                ngi.submit_camera_pair(&mut dx7, &mut main);
                ngi.terrain_view.main = main;
            }
            _ => unreachable!(),
        }
        let expected_words = translate(&row[33..37]);
        assert_eq!(
            shade_fields(&ngi.heap, shade),
            expected_words,
            "{location:?} after"
        );
        for (i, word) in FIELDS.into_iter().zip(expected_words) {
            expected_shade[i] = word;
        }
        if kind != 4 {
            // s7l2-drive.cpp, native s7l2-open-test.txt, 800x600 GetFrustum(0,0).
            let matrix_index = expected_shade[0x14 / 4].wrapping_sub(shade) as usize / 4;
            expected_shade[matrix_index..matrix_index + 16].copy_from_slice(&matrix);
            let tan = match fov {
                0x3f851eb8 => 0x3f129369,
                0x3fa66666 => 0x3f429cc1,
                0x3fa78d36 => 0x3f446f8a,
                _ => panic!("Unexpected native fov {fov:08x}"),
            };
            expected_shade[0x64 / 4..0xb0 / 4].copy_from_slice(&[
                0x3f000000, 0x442f0000, fov, 0x3b23d70a, 0x3b23d70a, 0x43c80000, 0x43960000,
                0x3dcccccd, 0x3f7d70a4, 0, 0, 800, 600, 0, 0, 0, 0, 0x3f400000, tan,
            ]);
            // The uninitialized slots retain the incoming temporary frame's
            // zero words. The DLL does not calculate these values.
            expected_shade[0xb0 / 4..0x140 / 4].fill(0);
            let planes = plane_rows.next().expect("missing previous-live planes");
            assert_eq!(&planes[..3], &[f, kind as u32, fov], "{location:?} planes");
            assert_eq!(&planes[3..19], &matrix, "{location:?} planes matrix");
            expected_shade[0x98 / 4..0xa8 / 4].copy_from_slice(&planes[19..23]);
            expected_shade[0xf8 / 4..0x140 / 4].copy_from_slice(&planes[23..41]);
            expected_shade[0x578 / 4] = (expected_shade[0x578 / 4] & 0xff000000) | 0x101;
            let index = expected_shade[0x330 / 4].wrapping_sub(shade) as usize / 4;
            expected_shade[index..index + 24].copy_from_slice(&planes[41..65]);
            for (i, &word) in planes[41..65].iter().enumerate() {
                expected_shade[index + 24 + i * 4..index + 28 + i * 4].fill(word);
            }
            let index = expected_shade[0x524 / 4].wrapping_sub(shade) as usize / 4;
            expected_shade[index..index + 24].fill(0);
            for (field, offset) in [(0x76c, 0x57c), (0x960, 0x770), (0xb54, 0x964)] {
                let pointer = shade.wrapping_add(offset + 15) & !15;
                expected_shade[field / 4] = pointer;
                let index = pointer.wrapping_sub(shade) as usize / 4;
                expected_shade[index..index + 24].copy_from_slice(&planes[41..65]);
            }
        }
        assert_eq!(
            ngi.heap.blocks[&shade], expected_shade,
            "{location:?} CShade"
        );
        assert_eq!(
            ngi.terrain_view.owner_7355c, last_owner,
            "{location:?} current after"
        );
        let words = renderer_ref(&ngi.heap, renderer);
        let basis = (words[0x840 / 4] - renderer) as usize / 4;
        assert_eq!(
            &words[basis..basis + 16],
            &matrix,
            "{location:?} camera matrix"
        );
        assert_eq!(words[0x54 / 4], fov, "{location:?} fov");
        assert_eq!(words[1], refs, "{location:?} renderer refs");
        if let Some(bind_rows) = bind_rows {
            if kind == 4 {
                assert_eq!(
                    layers.map(|layer| ngi.heap.blocks[&layer].clone()),
                    before_restore.unwrap(),
                    "{location:?} restored view without binding layers"
                );
                restore_count += 1;
            } else {
                let bind = &bind_rows[bind_count];
                assert_eq!(&bind[..2], &row[..2], "{location:?} bind identity");
                assert_eq!(
                    &bind[2..9],
                    &[
                        native_shade,
                        row[2],
                        row[3],
                        native_renderer,
                        native_buffer,
                        row[3],
                        row[3].wrapping_add(4)
                    ],
                    "{location:?} bind addresses"
                );
                assert_eq!(
                    bind[10],
                    row[2].wrapping_add(0x60),
                    "{location:?} matrix address"
                );
                let eye = [matrix[3], matrix[7], matrix[11]];
                assert_eq!(&bind[11..14], &eye, "{location:?} native eye");
                let addresses: [u32; 18] = std::array::from_fn(|i| bind[14 + 3 * i]);
                if let Some(expected) = native_layers {
                    assert_eq!(addresses, expected, "{location:?} native layer identities");
                } else {
                    assert_eq!(addresses.iter().collect::<BTreeSet<_>>().len(), 18);
                    native_layers = Some(addresses);
                }
                for (i, layer) in layers.into_iter().enumerate() {
                    let vt = bind[15 + 3 * i].wrapping_add(0x10000000);
                    let kind = bind[16 + 3 * i];
                    let words = &ngi.heap.blocks[&layer];
                    assert_eq!(words[0], vt, "{location:?} layer {i} vtable");
                    assert_eq!(words[1], kind, "{location:?} layer {i} type");
                    assert_eq!(
                        &words[0x90 / 4..=0x94 / 4],
                        &bind[7..9],
                        "{location:?} layer {i} pair"
                    );
                    pair_count += 1;
                    if (9..=11).contains(&i) {
                        assert_eq!(
                            &words[0xc4 / 4..0xd0 / 4],
                            &eye,
                            "{location:?} layer {i} eye"
                        );
                        eye_count += 1;
                    }
                }
                bind_count += 1;
            }
        }
        counts[kind] += 1;
        previous_kind = kind;
    }
    assert_eq!(frame, 48);
    assert!(plane_rows.next().is_none());
    assert!(opened_main && matches!(previous_kind, 1 | 4));
    assert_eq!(counts, [47, 48, 18, 19, 37]);
    eprintln!("matched {frame} frames, camera-open/restore events {counts:?}");
    if bind_rows.is_some() {
        assert_eq!(
            (bind_count, pair_count, eye_count, restore_count),
            (132, 2376, 396, 37)
        );
        eprintln!("matched {bind_count} layer-bind events, {pair_count} pairs, {eye_count} eyes, {restore_count} restores without binding");
    }
}
