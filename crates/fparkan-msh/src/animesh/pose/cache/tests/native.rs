use super::*;
use crate::animesh::pose::sample::{NodeSampleAuthor, NodeSampleKey, NodeSampleSource};

const ROOT_WORLD: [u32; 16] = [
    0, ONE, 0, 0x41880000, 0xbf800000, 0, 0, 0x41200000, 0, 0, ONE, 0x3e000000, 0, 0, 0, ONE,
];
const UNIT: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];
const QUATERNIONS: [u32; 8] = [
    0x3f7ee1d2, 0xbdb92a62, 0x3cbbc228, 0, 0x3f7f72ef, 0xbd81f48e, 0x3c83c667, 0,
];

#[test]
fn empty_order_preserves_dirty_state_and_skips_notifications() {
    let mut pose = PoseInterpolation {
        phase_words: [[0; 2]; 2],
        alpha: 0,
        weight: 0,
        dirty: 1,
    };
    let mut world_dirty = 2;
    let mut stack = X87Stack::EMPTY;
    let mut root_world = UNIT;
    refresh_node_matrices_8b30(
        &mut PoseMatrixMesh {
            matrices: &mut [],
            properties: &mut [],
            phases: &mut [],
            caches: &mut [],
            visible: &mut VisibleNodeTable::default(),
            interpolation: &mut pose,
            world_dirty: &mut world_dirty,
            root_world: &mut root_world,
            scale: None,
        },
        &[],
        0,
        &mut [],
        &mut stack,
        &mut 0,
        &mut 0x1f80,
        |_, _, _, _, _, _| panic!("empty order cannot notify"),
    )
    .unwrap();
    assert_eq!((pose.dirty, world_dirty, stack), (1, 2, X87Stack::EMPTY));
}

#[test]
#[ignore = "set FPARKAN_ANIMESH_POSE_CACHE_ORACLE to animesh_pose_cache.cpp output"]
fn world_refresh_replays_native_calls_and_notification_rebind() {
    let path = std::env::var_os("FPARKAN_ANIMESH_POSE_CACHE_ORACLE").unwrap();
    let replay = std::fs::read_to_string(path).unwrap();
    let mut lines = replay.lines();
    let parse = |word| u32::from_str_radix(word, 16).unwrap();
    for (label, dirty, rebind, scaled) in [
        ("warm", 0, false, false),
        ("forced", 0x100, false, false),
        ("selective", 1, false, false),
        ("rebound", 1, true, false),
        ("scaled_sample", 1, false, true),
    ] {
        let mut header = lines.next().unwrap().split_ascii_whitespace();
        assert_eq!(header.next(), Some(label));
        let expected: Vec<_> = header.map(parse).collect();
        assert_eq!(expected.len(), 9, "{label}");
        let mut rows: [[u32; WORDS]; 3] = std::array::from_fn(|id| {
            let mut row = [0; WORDS];
            row[0x18 / 4] = if id == 1 { u32::MAX } else { 1 };
            row[0x110 / 4] = (if id == 2 { 0 } else { 0x0100_0000 }) | if id == 0 { 0 } else { 2 };
            for at in [0x20, 0x60, 0xa0] {
                let mut matrix = UNIT;
                let delta = id as u32 * 0x0040_0000 + at as u32;
                [matrix[3], matrix[7], matrix[11]] = [
                    0x4000_0000 + delta,
                    0xc000_0000 + delta,
                    0x3e00_0000 + delta,
                ];
                row[at / 4..at / 4 + 16].copy_from_slice(&matrix);
            }
            row[0xe0 / 4..0x100 / 4].copy_from_slice(&QUATERNIONS);
            row
        });
        let scale = scaled.then_some([0x3f000000, 0x40200000, 0xbf800000]);
        let source = NodeSampleSource {
            authors: &[NodeSampleAuthor {
                map_start: 0,
                last_key: 0,
            }],
            frame_map: &[0],
            keys: &[NodeSampleKey {
                position: [0x3fa80000, 0xc00a0022, 0x80000000],
                frame: 0,
                rotation: [32767, 0, 0, 0],
            }],
            frame_count: 1,
        };
        if scaled {
            rows[0][0x11c / 4] = ONE;
            rows[0][0x12c / 4] = 0x1000;
        }
        let mut matrices = rows.each_ref().map(matrix_node);
        let mut properties = rows.each_ref().map(node_properties);
        let mut caches = rows.each_ref().map(cache_state);
        let mut phases = rows.each_ref().map(phase_state);
        let mut visible = VisibleNodeTable::from_recorded_storage(vec![1, 2, 0], 3);
        let mut new_order = Some(VisibleNodeTable::from_recorded_storage(vec![1, 0, 2], 1));
        let mut root_world = ROOT_WORLD;
        let mut pose = PoseInterpolation {
            phase_words: [[0; 2]; 2],
            alpha: 0x3f18ead5,
            weight: ONE,
            dirty: dirty as u8,
        };
        let mut world_dirty = (dirty >> 8) as u8;
        let mut stack = X87Stack::EMPTY;
        let mut cell = 0x4104_0000;
        let mut mxcsr = 0x1f80;
        let mut queries = 0;
        let mut events = [0, 0];
        refresh_node_matrices_8b30(
            &mut PoseMatrixMesh {
                matrices: &mut matrices,
                properties: &mut properties,
                phases: &mut phases,
                caches: &mut caches,
                visible: &mut visible,
                interpolation: &mut pose,
                world_dirty: &mut world_dirty,
                root_world: &mut root_world,
                scale,
            },
            &[scaled.then_some(source.into())],
            0x3800_0100,
            &mut [0; 3],
            &mut stack,
            &mut cell,
            &mut mxcsr,
            |mesh, event, changed, stack, cell, mxcsr| {
                assert_eq!(event, 4 + queries);
                queries += 1;
                for id in [0, 2] {
                    if changed.contains(&id) {
                        events[event as usize - 4] |= 1 << id;
                    }
                }
                if rebind && event == 4 && events[0] != 0 {
                    *mesh.visible = new_order.take().unwrap();
                    *mesh.world_dirty = 1;
                    *mxcsr |= 2;
                }
                if rebind && event == 5 && events[1] != 0 {
                    stack.fld_m32(ONE);
                    stack.fstp_st0();
                    *cell = 0x1234_5678;
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            [
                u32::from(pose.dirty) | u32::from(world_dirty) << 8,
                visible.active().len() as u32,
                queries,
                events[0],
                events[1],
                cell,
                mxcsr,
                u32::from(stack.status),
                u32::from(stack.tags)
            ],
            expected.as_slice(),
            "{label} summary",
        );
        for (id, row) in rows.iter_mut().enumerate() {
            store(row, &matrices[id], properties[id], caches[id], phases[id]);
            let expected: Vec<_> = lines
                .next()
                .unwrap()
                .split_ascii_whitespace()
                .map(parse)
                .collect();
            assert_eq!(expected.len(), WORDS, "{label} node {id}");
            if let Some((index, (got, want))) = row
                .iter()
                .zip(expected)
                .enumerate()
                .find(|(_, (word, expected))| **word != *expected)
            {
                panic!(
                    "{label} node {id} +{:03x}: {got:08x} != {want:08x}",
                    index * 4
                );
            }
        }
        let actual = stack
            .st
            .iter()
            .flatten()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert_eq!(actual, lines.next().unwrap(), "{label} x87 registers");
    }
    assert!(lines.next().is_none());
}
