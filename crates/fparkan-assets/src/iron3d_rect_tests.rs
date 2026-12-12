use crate::iron3d::rect_contains;

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

const SAVED_VECTORS: [([i32; 4], [i32; 2], bool); 17] = [
    ([457, 65, 637, 86], [456, 65], false),
    ([457, 65, 637, 86], [457, 65], true),
    ([457, 65, 637, 86], [636, 85], true),
    ([457, 65, 637, 86], [637, 65], false),
    ([457, 65, 637, 86], [457, 64], false),
    ([457, 65, 637, 86], [457, 86], false),
    ([457, 65, 637, 86], [457, 87], false),
    ([457, 88, 637, 109], [457, 88], true),
    ([-2, -3, 1, 2], [-1, 0], true),
    ([-2, -3, 1, 2], [0, -3], true),
    ([0, 0, 0, 1], [0, 0], false),
    ([0, 0, 1, 0], [0, 0], false),
    ([1, 0, -1, 2], [0, 1], false),
    (
        [i32::MIN, i32::MIN, i32::MAX, i32::MAX],
        [i32::MIN, i32::MIN],
        true,
    ),
    (
        [i32::MIN, i32::MIN, i32::MAX, i32::MAX],
        [i32::MAX, 0],
        false,
    ),
    ([16_777_217, 0, 16_777_219, 1], [16_777_216, 0], false),
    ([16_777_217, 0, 16_777_219, 1], [16_777_217, 0], true),
];

fn rect_object([left, top, right, bottom]: [i32; 4]) -> [i32; 7] {
    [
        0x1122_3344,
        0x5566_7788,
        left,
        top,
        0x1357_9bdf,
        right,
        bottom,
    ]
}

fn packet(bounds: [i32; 4], point: [i32; 2]) -> Vec<u8> {
    rect_object(bounds)
        .into_iter()
        .chain(point)
        .flat_map(i32::to_le_bytes)
        .collect()
}

#[test]
fn rect_contains_matches_saved_original_vectors() {
    for (bounds, [x, y], expected) in SAVED_VECTORS {
        assert_eq!(
            rect_contains(&rect_object(bounds), &x, &y),
            expected,
            "iron3d.dll RVA 0x35d50, bounds {bounds:?}, point ({x}, {y})"
        );
    }
}

#[test]
#[ignore = "requires the original GOG iron3d.dll"]
fn rect_contains_matches_original_dll() {
    let mut inputs: Vec<_> = SAVED_VECTORS
        .into_iter()
        .map(|(bounds, point, _)| packet(bounds, point))
        .collect();
    for left in [0, 457] {
        for row in 0..6 {
            let top = 65 + 23 * row;
            let right = left + 180;
            let bottom = top + 21;
            for x in [left - 1, left, right - 1, right] {
                for y in [top - 1, top, bottom - 1, bottom] {
                    inputs.push(packet([left, top, right, bottom], [x, y]));
                }
            }
        }
    }

    oracle::compare_abi("iron3d.dll", 0x35d50, 0, "uirect", &inputs, |bytes| {
        let (words, remainder) = bytes.as_chunks::<4>();
        assert!(remainder.is_empty());
        let words: [[u8; 4]; 9] = words.try_into().unwrap();
        let words = words.map(i32::from_le_bytes);
        let (object, point) = words.split_at(7);
        u32::from(rect_contains(
            object.try_into().unwrap(),
            &point[0],
            &point[1],
        ))
    });
}
