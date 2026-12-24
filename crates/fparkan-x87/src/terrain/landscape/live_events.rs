//! Replay of the camera updates captured from GOG Terrain.dll RVA 0x13530.

use super::events::landscape_event_13530;
use crate::arealmap::scene::scene_event_1f660;
use crate::ngi32::driver::Heap;
use crate::terrain::{
    buffering_camera::query_inner_4d180,
    camera::{query_matrix, query_object_4fe40, Camera},
};
use crate::X87Stack;

fn replay_camera_event(words: &[u32; 531]) {
    let [line, frame, parent, child, area, event, grid, rows, sw_in, sw_out, eax, touched] =
        words[..12].try_into().unwrap();
    let camera_base = child.wrapping_sub(4);
    let initial_rows = &words[127..319];
    let final_rows = &words[319..511];
    let touched = touched as usize;
    assert!(touched < 64, "CDB line {line}, frame {frame}");
    let touched_data = initial_rows[3 * touched];
    let final_data = final_rows[3 * touched];

    let mut heap = Heap::default();
    heap.blocks.insert(parent, vec![0; 0x7bec / 4]);
    heap.set_word(parent.wrapping_add(0x7b5c), grid, 0);
    heap.set_word(parent.wrapping_add(0x7b6c), rows, 0);
    heap.set_word(parent.wrapping_add(0x7be8), area, 0);
    assert!(heap.blocks.insert(grid, words[12..22].to_vec()).is_none());
    assert!(heap
        .blocks
        .insert(camera_base, words[22..127].to_vec())
        .is_none());
    assert!(heap.blocks.insert(rows, initial_rows.to_vec()).is_none());
    for row in initial_rows.chunks_exact(3) {
        let [data, _, cap] = row.try_into().unwrap();
        assert_ne!(data, 0, "CDB line {line}, frame {frame}");
        assert!(heap
            .blocks
            .insert(data, vec![0xabad1dea; cap as usize])
            .is_none());
    }
    // The capture contains all 64 descriptors and only the first ten words at the
    // affected list's store or memmove. Other slots use sentinels to detect writes.
    heap.blocks.get_mut(&touched_data).unwrap()[..10].copy_from_slice(&words[511..521]);
    let mut expected = heap.clone();
    expected
        .blocks
        .get_mut(&rows)
        .unwrap()
        .copy_from_slice(final_rows);
    expected.blocks.get_mut(&final_data).unwrap()[..10].copy_from_slice(&words[521..531]);

    let mut stack = X87Stack {
        status: sw_in as u16,
        ..X87Stack::EMPTY
    };
    let mut errno = 2;
    let mut calls = Vec::new();
    let result = landscape_event_13530(
        &mut heap,
        &mut stack,
        &mut errno,
        parent,
        child,
        event,
        &mut calls,
        |calls, heap, _, actual_area, actual_child, actual_event| {
            assert_eq!(
                (actual_area, actual_child, actual_event),
                (area, child, event),
                "CDB line {line}, frame {frame}"
            );
            calls.push(0x1354e);
            // ArealMap.dll RVA 0x1f660 @0x1f68b. All captured cameras
            // returned class 5. No call to GetQueue or access to the tree.
            let eax = scene_event_1f660(
                heap,
                actual_area,
                actual_child,
                actual_event,
                0,
                calls,
                &mut |_, _, _, site| unreachable!("ArealMap.dll RVA {site:#x}: allocation"),
                &mut |_, _, _, site| unreachable!("ArealMap.dll RVA {site:#x}: release"),
                &mut |calls, _, this| {
                    assert_eq!(this, child, "CDB line {line}, frame {frame}");
                    calls.push(0x1f68b);
                    5
                },
                &mut |_, _, _| unreachable!("ArealMap.dll RVA 0x1f6a8: camera ID"),
                &mut |_, _| unreachable!("ArealMap.dll RVA 0x14581: GetQueue"),
                &mut |_, _, _| unreachable!("ArealMap.dll RVA 0x1458f: landscape"),
                &mut |_, _, _, _, _| unreachable!("ArealMap.dll RVA 0x145af: query"),
                &mut |_, _, rva, _, _| unreachable!("ArealMap.dll RVA {rva:#x}: logging"),
                &mut |_, _, _, _, _| unreachable!("ArealMap.dll RVA 0x1f660: camera event"),
            )
            .unwrap();
            assert_eq!(eax, 5, "CDB line {line}, frame {frame}");
            eax
        },
        |calls, _, _, this| {
            assert_eq!(this, child, "CDB line {line}, frame {frame}");
            calls.push(0x13575);
            5
        },
        |calls, heap, _, this, id| {
            assert_eq!((this, id), (child, 0x18), "CDB line {line}, frame {frame}");
            calls.push(0x13598);
            let camera: &Camera = heap.blocks[&camera_base].as_slice().try_into().unwrap();
            let mut out = 0xabad1dea;
            let result = query_object_4fe40(camera, this, id, &mut out, |inner, id, out| {
                assert_eq!(
                    (inner, id),
                    (camera[0x198 / 4], 0x18),
                    "CDB line {line}, frame {frame}"
                );
                query_inner_4d180(inner, id, out)
            });
            assert_eq!(
                (result, out),
                (0, 0xabad1dea),
                "CDB line {line}, frame {frame}"
            );
            (result, out)
        },
        |calls, heap, _, this, selector| {
            assert_eq!(
                (this, selector),
                (child, 0),
                "CDB line {line}, frame {frame}"
            );
            calls.push(0x135a8);
            let camera: &mut Camera = heap
                .blocks
                .get_mut(&camera_base)
                .unwrap()
                .as_mut_slice()
                .try_into()
                .unwrap();
            let offset = query_matrix(camera, selector).unwrap() as usize / 4;
            camera[offset..offset + 16].try_into().unwrap()
        },
        |_, _, _, _, _, _| unreachable!("Terrain.dll RVA 0x13616: CDB line {line}, frame {frame}"),
        |_, _, _, rva| {
            unreachable!(
                "Terrain.dll RVA {rva:#x}: unexpected allocation, CDB line {line}, frame {frame}"
            )
        },
        |_, _, _, rva| {
            unreachable!(
                "Terrain.dll RVA {rva:#x}: unexpected delete, CDB line {line}, frame {frame}"
            )
        },
    );
    assert_eq!(
        calls,
        [0x1354e, 0x1f68b, 0x13575, 0x13598, 0x135a8],
        "CDB line {line}, frame {frame}"
    );
    assert_eq!(
        (result, stack.status, stack.tags, errno),
        (eax, sw_out as u16, 0xffff, 2),
        "CDB line {line}, frame {frame}"
    );
    assert_eq!(
        heap.blocks[&camera_base],
        words[22..127],
        "CDB line {line}, frame {frame}: camera"
    );
    assert_eq!(heap, expected, "CDB line {line}, frame {frame}: heap");
}

#[test]
#[ignore = "requires the camera event table from the GOG AutoMAP CDB capture"]
fn landscape_event_matches_original_live() {
    let path = std::env::var_os("FPARKAN_S7M27_MOVES").expect("set FPARKAN_S7M27_MOVES");
    let input = std::fs::read_to_string(path).unwrap();
    let (mut count, mut reported) = (0, None);
    let mut first_events = [0; 3];
    for line in input.lines().filter(|line| !line.is_empty()) {
        let mut fields = line.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(reported.is_none(), "extra row after OK");
        if kind == "OK" {
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        assert_eq!(kind, "M");
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let row = std::array::from_fn(|_| words.next().unwrap());
        assert!(
            words.next().is_none(),
            "extra words for CDB line {}",
            row[0]
        );
        if count < 26 {
            first_events[row[5] as usize] += 1;
        }
        replay_camera_event(&row);
        count += 1;
    }
    assert!(count >= 26);
    assert_eq!(reported, Some(count));
    assert_eq!(first_events, [12, 12, 2]);
}
