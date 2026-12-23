use super::instrument::{compare_input, parse_words, trace_calls};
use super::*;

#[test]
fn terrain_table_views_match_native_orders() {
    // s7j5-orders.cpp/.txt, both reflection settings, empty, full, mixed and single-row masks.
    for use_reflections in [0, 0x100] {
        for mask in [0, 0x3f95, 0x3ffff]
            .into_iter()
            .chain((0..18).map(|i| 1u32 << i))
        {
            let (mut dx7, mut ngi) = started_layers();
            ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, [0, 0, 800, 600], None);
            dx7.view_log.clear();
            let mut pending = std::array::from_fn(|i| {
                if mask & (1 << i) != 0 {
                    i as u32 + 1
                } else {
                    0
                }
            });

            let mut expected_calls = Vec::new();
            let mut expected_clears = Vec::new();
            let mut last_projection = CAMERA_P;
            let expected_views: [Option<WorldView>; 18] = std::array::from_fn(|i| {
                if i == 16 && use_reflections != 0 {
                    expected_clears.push(expected_calls.len());
                }
                if mask & (1 << i) == 0 || (i == 16 && use_reflections == 0) {
                    return None;
                }
                let mut request = LAYER_VP;
                let mut projection = LAYER_P;
                match i {
                    4 => {
                        request[4..].copy_from_slice(&[0x3f800000, 0x3f800000]);
                        projection[10] = 0x3f0101e6;
                        projection[14] = 0xc3b06098;
                    }
                    11 => {
                        projection[10] = 0x3efe79ae;
                        projection[14] = 0xbdcb948b;
                    }
                    13 | 14 => {
                        request[4..].copy_from_slice(&[0, 0x3dcccccd]);
                        projection[10] = 0x3effae57;
                        projection[14] = 0xbccc8b79;
                    }
                    _ => {}
                }
                expected_calls.push((0, request.to_vec()));
                if projection != last_projection {
                    expected_calls.push((3, projection.to_vec()));
                    last_projection = projection;
                }
                expected_calls.push((0, CAMERA_VP.to_vec()));
                let mut viewport = request;
                if i == 4 {
                    viewport[4] = 0x3f7fbe77;
                }
                Some(WorldView {
                    viewport,
                    view: VIEW,
                    projection,
                })
            });

            let mut clears = Vec::new();
            let owner = ngi.terrain_view.main.component[0x220 / 4];
            let views = ngi.terrain_layer_views(
                &mut dx7,
                |dx7| dx7,
                |dx7, _, rect| {
                    assert_eq!(rect, None);
                    assert_eq!(dx7.viewport(), Some(CAMERA_VP));
                    clears.push(dx7.view_log.len());
                },
                owner,
                use_reflections,
                &mut pending,
            );
            assert_eq!(pending, [0; 18]);
            assert_eq!(
                views, expected_views,
                "option {use_reflections:08x}, mask {mask:05x}"
            );
            assert_eq!(
                clears, expected_clears,
                "option {use_reflections:08x}, mask {mask:05x}"
            );
            assert_eq!(
                dx7.view_log, expected_calls,
                "option {use_reflections:08x}, mask {mask:05x}"
            );
            assert_eq!(dx7.viewport(), Some(CAMERA_VP));
            assert_eq!(dx7.transform(3), Some(last_projection));
            if mask == 0x3ffff {
                assert_eq!(
                    dx7.view_log.iter().filter(|(tag, _)| *tag == 0).count(),
                    if use_reflections == 0 { 34 } else { 36 }
                );
                assert_eq!(dx7.view_log.iter().filter(|(tag, _)| *tag == 3).count(), 7);
            }
        }
    }
}

#[test]
#[ignore]
fn terrain_table_replay_matches_original() {
    let trace = std::env::var("FPARKAN_VIEW_TRACE").expect("FPARKAN_VIEW_TRACE");
    let text = std::fs::read_to_string(trace).unwrap();
    let rows: Vec<_> = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(parse_words)
        .collect();
    assert!(matches!(rows.len(), 507 | 33));
    let (mut dx7, mut ngi) = started_layers();
    assert_eq!(basis(&ngi), DEBUG_BASIS);
    assert_eq!(&rows[0][21..37], CAPTURE_BASIS);
    // The input basis of the original renderer is supplied once at startup.
    let index = basis_index(&ngi);
    renderer_mut(&mut ngi.heap, ngi.world_renderer)[index..index + 16]
        .copy_from_slice(&rows[0][21..37]);
    let maps = ngi.heap.modules.clone();
    let refs = renderer(&ngi)[1];
    let mut groups = 0;
    let mut tables = 0;
    let mut main_tables = 0;
    let mut instrument_tables = 0;
    let mut pairs = 0;
    let mut starts: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| (row[2] == 0xb).then_some(i))
        .collect();
    assert_eq!(starts[0], 0);
    starts.push(rows.len());
    for bounds in starts.windows(2) {
        let group = &rows[bounds[0]..bounds[1]];
        let camera = &group[0];
        let line = camera[1];
        assert_eq!(camera[0], u32::MAX);
        compare_input(&ngi, line, camera[3], &camera[4..21], &camera[21..37]);
        dx7.view_log.clear();
        let d = &camera[37..62];
        let matrix = (d[5] != 0).then(|| camera[62..78].try_into().unwrap());
        let rect = [
            d[15],
            d[16],
            d[15].wrapping_add(d[17]),
            d[16].wrapping_add(d[18]),
        ];
        ngi.terrain_camera(&mut dx7, matrix.as_ref(), d[3], rect, None);

        let expected: Vec<_> = group.iter().flat_map(|row| trace_calls(row)).collect();
        let layer_rows = &group[1..];
        if let Some(first) = layer_rows.first() {
            compare_input(&ngi, first[1], first[3], &first[4..21], &first[21..37]);
            assert_eq!(layer_rows.len() % 2, 0, "capture line {line}");
            let mut pending = [0; 18];
            for pair in layer_rows.chunks_exact(2) {
                let [begin, end] = pair else { unreachable!() };
                assert_eq!([begin[2], end[2]], [9, 8], "capture line {line}");
                assert_eq!(begin[0], end[0], "capture line {line}");
                let index = begin[0] as usize;
                assert!(index < 16, "capture line {line} layer {index}");
                assert_eq!(
                    pending[index], 0,
                    "capture line {line} repeated layer {index}"
                );
                pending[index] = 1;
                pairs += 1;
            }
            let occupied = pending;
            let mut clears = 0;
            let owner = ngi.terrain_view.main.component[0x220 / 4];
            let views = ngi.terrain_layer_views(
                &mut dx7,
                |dx7| dx7,
                |dx7, _, rect| {
                    assert_eq!(rect, None, "capture line {line}");
                    assert_eq!(dx7.view_log, expected, "capture line {line} clear order");
                    clears += 1;
                },
                owner,
                1,
                &mut pending,
            );
            assert_eq!(clears, 1, "capture line {line}");
            assert_eq!(pending, [0; 18], "capture line {line}");
            assert_eq!(
                views.each_ref().map(|view| u32::from(view.is_some())),
                occupied,
                "capture line {line}"
            );
            tables += 1;
            match camera[54] {
                800 => main_tables += 1,
                160 => instrument_tables += 1,
                width => panic!("capture line {line} unexpected camera width {width}"),
            }
        }
        assert_eq!(
            dx7.view_log, expected,
            "capture line {line} ordered view calls"
        );
        assert_eq!(ngi.heap.modules, maps, "capture line {line} leaked map");
        assert_eq!(
            renderer(&ngi)[1],
            refs,
            "capture line {line} reference count"
        );
        groups += 1;
    }
    assert_eq!(
        (groups, tables, main_tables, instrument_tables, pairs),
        if rows.len() == 507 {
            (97, 49, 30, 19, 205)
        } else {
            (5, 3, 2, 1, 14)
        }
    );
    eprintln!("matched {groups} cameras, {tables} table passes and {pairs} layer pairs");
}

#[test]
#[ignore = "requires the complete original GOG s7j5-orders.bin capture"]
fn terrain_table_all_masks_match_original() {
    const RECORD_BYTES: usize = 17 * 4;
    const TRACE_OFFSET: usize = 8 + 64 * RECORD_BYTES;
    let path = std::env::var_os("FPARKAN_TABLE_TRACE").expect("FPARKAN_TABLE_TRACE");
    let bytes = std::fs::read(path).expect("read s7j5-orders.bin");
    assert!(bytes.len() >= TRACE_OFFSET);
    let word = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().unwrap());
    assert_eq!([word(&bytes[..4]), word(&bytes[4..8])], [0x354a3753, 9]);
    let mut dictionary = Vec::new();
    for (index, record) in bytes[8..TRACE_OFFSET]
        .chunks_exact(RECORD_BYTES)
        .enumerate()
    {
        let words: [u32; 17] = std::array::from_fn(|i| word(&record[4 * i..4 * (i + 1)]));
        if index >= 9 {
            assert_eq!(words, [0; 17], "unused dictionary entry {index}");
            continue;
        }
        let length = match words[0] {
            0 => 6,
            3 => 16,
            0xffffffff => 0,
            tag => panic!("unknown dictionary tag {tag:08x} at entry {index}"),
        };
        assert!(words[1 + length..].iter().all(|&value| value == 0));
        dictionary.push((words[0], words[1..1 + length].to_vec()));
    }
    assert_eq!(dictionary.len(), 9);

    let mut groups = &bytes[TRACE_OFFSET..];
    let (mut dx7, mut ngi) = started_layers();
    let owner = ngi.terrain_view.main.component[0x220 / 4];
    let refs = renderer(&ngi)[1];
    for (use_reflections, expected_pairs, expected_clears, expected_projections) in
        [(0, 2228224, 0, 1067526), (0x100, 2359296, 262144, 1094167)]
    {
        let mut pairs = 0;
        let mut clears = 0;
        let mut projections = 0;
        for mask in 0..=0x3ffffu32 {
            let (&count, rest) = groups.split_first().expect("missing trace group");
            assert!(
                count <= 55,
                "option {use_reflections:08x}, mask {mask:05x}: invalid command count"
            );
            let (commands, rest) = rest.split_at(count as usize);
            groups = rest;

            ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, [0, 0, 800, 600], None);
            dx7.view_log.clear();
            let mut pending = std::array::from_fn(|i| {
                if mask & (1 << i) != 0 {
                    i as u32 + 1
                } else {
                    0
                }
            });
            let views = ngi.terrain_layer_views(
                &mut dx7,
                |dx7| dx7,
                |dx7, _, rect| {
                    let context = (use_reflections, mask, dx7.view_log.len());
                    assert_eq!(rect, None, "unexpected Clear rectangle at {context:08x?}");
                    assert_eq!(
                        dx7.viewport(),
                        Some(CAMERA_VP),
                        "Clear viewport at {context:08x?}"
                    );
                    dx7.view_log.push((0xffffffff, Vec::new()));
                },
                owner,
                use_reflections,
                &mut pending,
            );
            for command in 0..commands.len().max(dx7.view_log.len()) {
                let expected = commands.get(command).map(|&index| {
                    dictionary
                        .get(index as usize)
                        .expect("unknown dictionary index in trace group")
                });
                let actual = dx7.view_log.get(command);
                assert_eq!(actual, expected, "option {use_reflections:08x}, mask {mask:05x}, command {command}: actual={actual:08x?}, expected={expected:08x?}");
            }
            assert_eq!(
                pending, [0; 18],
                "option {use_reflections:08x}, mask {mask:05x}"
            );
            let expected_views =
                std::array::from_fn(|i| mask & (1 << i) != 0 && (i != 16 || use_reflections != 0));
            assert_eq!(
                views.each_ref().map(Option::is_some),
                expected_views,
                "option {use_reflections:08x}, mask {mask:05x}"
            );
            assert_eq!(
                renderer(&ngi)[1],
                refs,
                "option {use_reflections:08x}, mask {mask:05x}"
            );

            let mask_pairs = views.iter().filter(|view| view.is_some()).count();
            let viewports = dx7.view_log.iter().filter(|(tag, _)| *tag == 0).count();
            assert_eq!(
                viewports,
                2 * mask_pairs,
                "option {use_reflections:08x}, mask {mask:05x}"
            );
            pairs += mask_pairs;
            clears += dx7
                .view_log
                .iter()
                .filter(|(tag, _)| *tag == 0xffffffff)
                .count();
            projections += dx7.view_log.iter().filter(|(tag, _)| *tag == 3).count();
        }
        assert_eq!(
            (pairs, clears, projections),
            (expected_pairs, expected_clears, expected_projections),
            "option {use_reflections:08x}"
        );
        eprintln!("matched opt={use_reflections:08x} masks=262144 pairs={pairs} clears={clears} projections={projections}");
    }
    assert!(groups.is_empty(), "trailing trace bytes: {}", groups.len());
}
