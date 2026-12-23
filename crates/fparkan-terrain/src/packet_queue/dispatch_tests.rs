//! GOG Terrain.dll SHA-256
//! af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.

use super::*;
use fparkan_x87::fld32;

#[test]
fn effect_layer_select_matches_native_28280() {
    // s7j-select.txt MODE rows, including a poisoned third DWORD.
    let mut layer = EffectLayer {
        table: 0xdeadbeef,
        row: 0xdeadbeef,
        test_off: 0x7bcafd81,
    };
    for (selector, row, test_off) in [
        (0, 6, 0x7bcafd00),
        (1, 7, 0x7bcafd01),
        (2, 7, 0x7bcafd00),
        (0xffffffff, 7, 0x7bcafd00),
        (0x100, 7, 0x7bcafd00),
        (0x101, 7, 0x7bcafd00),
        (0x80000000, 7, 0x7bcafd00),
        (0x80000001, 7, 0x7bcafd00),
        (0x7fffffff, 7, 0x7bcafd00),
        (0xa55a0001, 7, 0x7bcafd00),
    ] {
        assert_eq!(layer.select_28280(selector), row);
        assert_eq!(
            layer,
            EffectLayer {
                table: 1,
                row,
                test_off
            },
            "selector={selector:08x}"
        );
    }
}

#[test]
fn packet_dispatch_matches_native_24c60_24c70_and_1eb70() {
    // s7j3-rows.txt groups of 25 records for every table/row pair.
    const TABLES: [u32; 5] = [0, 1, 2, 0x80000000, 0xffffffff];
    const ROWS: [u32; 6] = [0, 1, 3, 6, 7, 0xd];
    const VERTICES: [u32; 5] = [0, 1, 4, 0x80000000, 0xffffffff];
    const INDICES: [u32; 5] = [0, 1, 6, 0x80000000, 0xffffffff];
    const LABELS: [[u32; 6]; 5] = [
        [0x20, 0x21, 0x23, 0x26, 0x27, 0x2d],
        [0x70, 0x71, 0x73, 0x76, 0x77, 0x7d],
        [0x70, 0x71, 0x73, 0x76, 0x77, 0x7d],
        [0x70, 0x71, 0x73, 0x76, 0x77, 0x7d],
        [0x70, 0x71, 0x73, 0x76, 0x77, 0x7d],
    ];
    // Rows are vertices and columns are indices. The recorded sequence is
    // 1 = slot +8, 12 = slots +8,+c, 123 = slots +8,+c and layer slot 0.
    const CALLS: [[u32; 5]; 5] = [
        [1, 12, 12, 12, 12],
        [1, 123, 123, 123, 123],
        [1, 123, 123, 123, 123],
        [1, 123, 123, 123, 123],
        [1, 123, 123, 123, 123],
    ];
    for (table, labels) in TABLES.into_iter().zip(LABELS) {
        for (row, label) in ROWS.into_iter().zip(labels) {
            for (vertices, vertex_calls) in VERTICES.into_iter().zip(CALLS) {
                for (indices, calls) in INDICES.into_iter().zip(vertex_calls) {
                    let counts = PacketCounts { vertices, indices };
                    assert_eq!(counts.index_count_24c60(), indices);
                    assert_eq!(counts.vertex_count_24c70(), vertices);
                    if calls == 123 {
                        let mut world =
                            std::array::from_fn::<_, 14, _>(|index| 0x20 + index as u32);
                        let mut scene =
                            std::array::from_fn::<_, 14, _>(|index| 0x70 + index as u32);
                        let mut seen = None;
                        let eax = counts
                            .dispatch_1eb70(table, row, &mut world, &mut scene, |layer| {
                                assert!(seen.replace(*layer).is_none());
                                Ok(0xaa00eb00 | *layer)
                            })
                            .unwrap();
                        assert_eq!(seen, Some(label), "{table:08x} {row:08x} {counts:?}");
                        assert_eq!(eax, 0xaa00eb00 | label);
                    } else {
                        // Neither skipped path may even access a table.
                        let eax = counts
                            .dispatch_1eb70::<u32>(table, row, &mut [], &mut [], |_| {
                                panic!("unexpected layer call for {table:08x} {row:08x} {counts:?}")
                            })
                            .unwrap();
                        assert_eq!(eax, 0);
                    }
                }
            }
        }
    }
    let counts = PacketCounts {
        vertices: 4,
        indices: 6,
    };
    let error = counts
        .dispatch_1eb70(0xffffffff, 0x80000000, &mut [0], &mut [0], |_| {
            unreachable!("out-of-range layer row")
        })
        .unwrap_err();
    assert!(error.contains("Terrain.dll RVA 0x1eb70"));
}

#[test]
fn packet_dispatch_routes_effects_to_the_native_sorted_queues() {
    // s7j3-route.txt, Terrain.dll 0x28280 -> 0x18910 -> 0x1eb70 -> 0x25b40.
    let mut scene: [SortedPackets; 8] = std::array::from_fn(|_| SortedPackets::new_1f8b0());
    let counts = PacketCounts {
        vertices: 4,
        indices: 6,
    };
    let key = 0x4162cfe0;
    let mut layer = EffectLayer {
        table: 1,
        row: 6,
        test_off: 0,
    };
    for (selector, expected) in [
        (0, [1, 0]),
        (1, [0, 1]),
        (2, [0, 1]),
        (0x101, [0, 1]),
        (0xffffffff, [0, 1]),
    ] {
        scene[6].clear_1e4a0();
        scene[7].clear_1e4a0();
        layer.select_28280(selector);
        let eax = counts
            .dispatch_1eb70(layer.table, layer.row, &mut [], &mut scene, |queue| {
                queue
                    .submit_25b40(0, 0x3f800000, || fld32(f32::from_bits(key)))
                    .map(u32::from)
            })
            .unwrap();
        assert_eq!(eax, 0);
        assert_eq!([scene[6].count_1e470(), scene[7].count_1e470()], expected);
        assert_eq!(
            scene[6]
                .entries()
                .iter()
                .chain(scene[7].entries())
                .copied()
                .collect::<Vec<_>>(),
            [[0, key]]
        );
    }
    layer.select_28280(1);
    for (alpha, count) in [
        (0, 0),
        (0x80000000, 0),
        (0x7fc00001, 0),
        (0x3f800000, 1),
        (1, 1),
        (0xffffffff, 0),
    ] {
        scene[6].clear_1e4a0();
        scene[7].clear_1e4a0();
        let mut calls = 0;
        let eax = counts
            .dispatch_1eb70(layer.table, layer.row, &mut [], &mut scene, |queue| {
                calls += 1;
                queue
                    .submit_25b40(0, alpha, || fld32(f32::from_bits(key)))
                    .map(u32::from)
            })
            .unwrap();
        assert_eq!(eax, 0);
        assert_eq!(calls, 1);
        assert_eq!([scene[6].count_1e470(), scene[7].count_1e470()], [0, count]);
        if count != 0 {
            assert_eq!(scene[7].entries(), [[0, key]]);
        }
    }
}
