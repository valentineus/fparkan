use super::*;

#[test]
fn native_has_camera_vectors() {
    // s7j-select.txt HAS: count, input camera, returned EAX.
    let vectors = [
        [0, 0x00000000, 0xffffff00],
        [1, 0xa5000000, 0x00000001],
        [1, 0x00000000, 0xffffff00],
        [2, 0x00000000, 0x00000001],
        [2, 0xa5000002, 0xffffff00],
        [3, 0xa5000002, 0x00000001],
        [4, 0xffffffff, 0x00000001],
        [5, 0xa5000002, 0x00000001],
        [306, 0xa5000008, 0x00000001],
        [306, 0xa5000131, 0x00000101],
        [306, 0xa5000100, 0x00000101],
        [305, 0xa5000131, 0xffffff00],
        [0, 0xffffffff, 0xffffff00],
        [306, 0x12345678, 0xffffff00],
    ];
    let mut words: Vec<_> = (0..306).map(|index| 0xa5000000 + index).collect();
    words[1] = 0;
    words[3] = u32::MAX;
    words[4] = words[2];
    words[296] = words[8];
    for [count, camera, eax] in vectors {
        let model = ModelCameras {
            cameras: if count == 0 {
                Vec::new()
            } else {
                words.clone()
            },
            count,
            capacity: count + 2,
        };
        let before = model.clone();
        assert_eq!(
            model.has_camera_5f60(camera),
            eax,
            "count {count}, camera {camera:08x}"
        );
        assert_eq!(model, before);
    }
}

#[test]
fn native_camera_array_steps() {
    // s7j-select.txt STEP: slot, camera, allocation failure, EAX, count,
    // capacity, allocation attempts, frees, array through max(count, capacity).
    const VECTORS: &str = r"8c 00000000 0 00000000 0 0 0 0
84 0af5f018 0 00000000 1 2 1 0 0af5f018 cdcdcdcd
84 00000000 0 00000001 2 3 2 1 0af5f018 00000000 cdcdcdcd
84 0af5f018 0 00000002 3 4 3 2 0af5f018 00000000 0af5f018 cdcdcdcd
84 ffffffff 0 00000003 4 5 4 3 0af5f018 00000000 0af5f018 ffffffff cdcdcdcd
84 12345678 0 00000004 5 6 5 4 0af5f018 00000000 0af5f018 ffffffff 12345678 cdcdcdcd
8c 0af5f018 0 00000005 4 6 5 4 00000000 0af5f018 ffffffff 12345678 12345678 cdcdcdcd
8c 0000cafe 0 00000004 4 6 5 4 00000000 0af5f018 ffffffff 12345678 12345678 cdcdcdcd
8c ffffffff 0 00000004 3 6 5 4 00000000 0af5f018 12345678 12345678 12345678 cdcdcdcd
8c 12345678 0 00000003 2 6 5 4 00000000 0af5f018 12345678 12345678 12345678 cdcdcdcd
8c 00000000 0 00000002 1 6 5 4 0af5f018 0af5f018 12345678 12345678 12345678 cdcdcdcd
8c 0af5f018 0 00000001 0 6 5 4 0af5f018 0af5f018 12345678 12345678 12345678 cdcdcdcd
84 00000001 0 00000000 1 6 5 4 00000001 0af5f018 12345678 12345678 12345678 cdcdcdcd
84 00000002 0 00000001 2 6 5 4 00000001 00000002 12345678 12345678 12345678 cdcdcdcd
84 00000003 1 00000002 3 2 6 4 00000001 00000002 00000003
8c 00000002 1 00000000 2 2 7 4 00000001 00000003
8c 00000003 0 00000002 1 2 8 5 00000001 00000003";
    let mut model = ModelCameras::default();
    let mut attempts = 0;
    let mut frees = 0;
    for (step, row) in VECTORS.lines().enumerate() {
        let words: Vec<_> = row.split_whitespace().collect();
        let hex = |index| u32::from_str_radix(words[index], 16).unwrap();
        let decimal = |index: usize| words[index].parse::<u32>().unwrap();
        let slot = hex(0);
        let camera = hex(1);
        let fail = decimal(2) != 0;
        let expected_count = decimal(4);
        let expected_capacity = decimal(5);
        if step == 14 {
            model.capacity = 2;
        } else if step == 16 {
            model.capacity = 1;
        }
        let before = model.cameras.clone();
        let address = model.cameras.as_ptr();
        let reserve = |want| {
            attempts += 1;
            assert_eq!(want, expected_count.wrapping_add(1), "step {step}");
            if fail {
                None
            } else {
                Some(vec![0xcdcdcdcd; want as usize])
            }
        };
        let result = match slot {
            0x84 => model.add_camera_5ec0_with(camera, reserve),
            0x8c => model.remove_camera_5fa0_with(camera, reserve),
            _ => unreachable!(),
        }
        .unwrap();
        if model.cameras.as_ptr() != address && !before.is_empty() {
            frees += 1;
        }
        assert_eq!(
            (result, model.count(), model.capacity(), attempts, frees),
            (
                hex(3),
                expected_count,
                expected_capacity,
                decimal(6),
                decimal(7)
            ),
            "step {step}"
        );
        let expected_words: Vec<_> = (8..words.len()).map(hex).collect();
        let observed = expected_count.max(expected_capacity) as usize;
        assert_eq!(expected_words.len(), observed);
        assert_eq!(&model.cameras[..observed], &expected_words, "step {step}");
        if model.cameras.as_ptr() == address {
            assert_eq!(
                &model.cameras[observed..],
                &before[observed..],
                "step {step}, remaining physical cells"
            );
        }
    }
}

#[test]
fn native_camera_array_natural_allocation_steps() {
    // s7j-select.txt NATURAL, all four physical words. The safe allocator
    // initializes unused words with zero (the first native STEP emits cdcdcdcd).
    // Slot, camera, fail, EAX, count, capacity, allocation attempts, frees, words.
    let vectors = [
        (
            0x84,
            0xaabbccdd,
            false,
            0,
            1,
            2,
            1,
            0,
            [0xaabbccdd, 0, 0, 0],
        ),
        (
            0x84,
            0xffffffff,
            true,
            1,
            2,
            2,
            2,
            0,
            [0xaabbccdd, 0xffffffff, 0, 0],
        ),
        (
            0x84,
            0x12345678,
            true,
            2,
            3,
            2,
            3,
            0,
            [0xaabbccdd, 0xffffffff, 0x12345678, 0],
        ),
        (
            0x8c,
            0xaabbccdd,
            false,
            3,
            2,
            3,
            4,
            1,
            [0xffffffff, 0x12345678, 0x12345678, 0],
        ),
        (
            0x8c,
            0x12345678,
            false,
            2,
            1,
            3,
            4,
            1,
            [0xffffffff, 0x12345678, 0x12345678, 0],
        ),
        (
            0x8c,
            0xffffffff,
            false,
            1,
            0,
            3,
            4,
            1,
            [0xffffffff, 0x12345678, 0x12345678, 0],
        ),
    ];
    let mut model = ModelCameras::default();
    let mut attempts = 0;
    let mut frees = 0;
    for (
        step,
        (slot, camera, fail, eax, count, capacity, expected_attempts, expected_frees, words),
    ) in vectors.into_iter().enumerate()
    {
        let address = model.cameras.as_ptr();
        let allocated = !model.cameras.is_empty();
        let allocate = |want| {
            attempts += 1;
            assert_eq!(want, count + 1);
            if fail {
                None
            } else {
                reserve(want)
            }
        };
        let result = match slot {
            0x84 => model.add_camera_5ec0_with(camera, allocate),
            0x8c => model.remove_camera_5fa0_with(camera, allocate),
            _ => unreachable!(),
        }
        .unwrap();
        if allocated && model.cameras.as_ptr() != address {
            frees += 1;
        }
        assert_eq!(
            (result, model.count(), model.capacity(), attempts, frees),
            (eax, count, capacity, expected_attempts, expected_frees),
            "NATURAL step {step}"
        );
        assert_eq!(model.cameras, words, "NATURAL step {step}");
    }
}

#[test]
fn camera_allocation_sizes_follow_crt() {
    for (words, physical) in [(0, 4), (1, 4), (2, 4), (4, 4), (5, 8), (0x40000000, 4)] {
        assert_eq!(reserve(words).unwrap().len(), physical);
    }
    assert!(reserve(0x3ffffff9).is_none());
}

#[test]
fn independent_model_camera_changes() {
    // AutoDemo s7j-origin-20261223-180612/native.log, models 034cdd88 and 0c51b9b0.
    let mut first = ModelCameras::default();
    let mut second = ModelCameras::default();
    assert_eq!(first.add_camera_5ec0(0x0af5f018).unwrap(), 0);
    assert_eq!((first.count(), first.capacity()), (1, 2));
    assert_eq!(first.has_camera_5f60(0x0af66d48), 0xffffff00);
    assert_eq!(first.has_camera_5f60(0x0af5f018), 1);
    assert_eq!(second.add_camera_5ec0(0x0af5ea58).unwrap(), 0);
    assert_eq!(second.has_camera_5f60(0x0af5ea58), 1);
    assert_eq!(first.has_camera_5f60(0x0af5ea58), 0xffffff00);
    let second_before = second.clone();
    assert_eq!(first.add_camera_5ec0(0x0af66d48).unwrap(), 1);
    assert_eq!(first.has_camera_5f60(0x0af66d48), 1);
    assert_eq!(first.remove_camera_5fa0(0x0af5f018).unwrap(), 2);
    assert_eq!((first.count(), first.capacity()), (1, 3));
    assert_eq!(first.has_camera_5f60(0x0af5f018), 0xffffff00);
    let first_before = first.clone();
    assert_eq!(first.remove_camera_5fa0(0x0af5f018).unwrap(), 1);
    assert_eq!(first, first_before);
    assert_eq!(second, second_before);
}

#[test]
fn physical_array_write_after_allocation_failure() {
    let mut model = ModelCameras::default();
    let error = model
        .add_camera_5ec0_with(0x12345678, |_| None)
        .unwrap_err();
    assert!(error.to_string().contains("AniMesh.dll RVA 0x5ec0"));
    assert_eq!((model.count(), model.capacity()), (1, 0));
    assert!(model.cameras.is_empty());
}
