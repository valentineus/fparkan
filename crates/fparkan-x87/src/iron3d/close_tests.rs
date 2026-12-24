use super::{instrument::release_camera_36c20, release_landscape_a1956};

fn replay_teardown(input: &str) -> (usize, usize, Option<usize>) {
    let (mut tested, mut terrain_rows, mut reported) = (0, 0, None);
    for (index, line) in input.lines().filter(|line| !line.is_empty()).enumerate() {
        let mut fields = line.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        if kind == "D" {
            terrain_rows += 1;
            continue;
        }
        assert_eq!(kind, "W");
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let [stage, mode, value, saved, called, arg, flag, ret, marker, w1, w2, scene, adjacent] =
            std::array::from_fn(|_| words.next().unwrap());
        assert!(words.next().is_none());

        let mut wrapper = [0x11000001u32, saved, value];
        let mut landscape = [value, 0x88776655];
        let mut call = [0; 3];
        let mut external_delete = |address, flag| {
            assert_eq!(call[0], 0, "teardown row {index}");
            call = [1, address, flag];
            if mode & 2 != 0 {
                0x80000318
            } else {
                0x11335577
            }
        };
        let result = if stage == 0 {
            release_camera_36c20(&mut wrapper, |wrapper, address, flag| {
                assert_eq!(wrapper[2], address, "teardown row {index}");
                let ret = external_delete(address, flag);
                if mode & 1 != 0 {
                    wrapper[2] = 0xfedcba10;
                    wrapper[1] = 0x10203040;
                    wrapper[0] = wrapper[0].wrapping_add(0x10000);
                }
                ret
            })
        } else {
            release_landscape_a1956(&mut landscape[0], |scene, address, flag| {
                assert_eq!(*scene, address, "teardown row {index}");
                let ret = external_delete(address, flag);
                if mode & 1 != 0 {
                    *scene = 0xddeaef04;
                    wrapper[0] = wrapper[0].wrapping_add(0x10000);
                }
                ret
            })
        };
        assert_eq!(call, [called, arg, flag], "teardown row {index} call");
        assert_eq!(result, ret, "teardown row {index} EAX");
        assert_eq!(wrapper, [marker, w1, w2], "teardown row {index} wrapper");
        assert_eq!(
            landscape,
            [scene, adjacent],
            "teardown row {index} landscape"
        );
        tested += 1;
    }
    (tested, terrain_rows, reported)
}

#[test]
fn teardown_matches_original_vectors() {
    assert_eq!(replay_teardown(TEARDOWN_VECTORS), (31, 0, None));
}

#[test]
#[ignore = "requires the native s7m22-teardown.log table"]
fn teardown_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M22_TEARDOWN").expect("set FPARKAN_S7M22_TEARDOWN");
    assert_eq!(
        replay_teardown(&std::fs::read_to_string(path).unwrap()),
        (168, 11, Some(179))
    );
}

// Rows for iron3d.dll RVAs 0x36c20 and 0xa1956 from s7m22-teardown.log.
const TEARDOWN_VECTORS: &str = r#"W 0 0 0 0 0 0 0 0 11000001 0 0 0 88776655
W 0 0 0 ffffffff 0 0 0 0 11000001 0 0 0 88776655
W 0 0 4 0 1 4 1 11335577 11000001 0 0 4 88776655
W 0 0 5ffedfa4 0 1 5ffedfa4 1 11335577 11000001 0 0 5ffedfa4 88776655
W 0 0 5ffeffa4 ffffffff 1 5ffeffa4 1 11335577 11000001 0 0 5ffeffa4 88776655
W 0 1 0 0 0 0 0 0 11000001 0 0 0 88776655
W 0 1 4 3b01abc 1 4 1 11335577 11010001 0 0 4 88776655
W 0 1 3a840004 0 1 3a840004 1 11335577 11010001 0 0 3a840004 88776655
W 0 1 ffffffff 0 1 ffffffff 1 11335577 11010001 0 0 ffffffff 88776655
W 0 2 0 0 0 0 0 0 11000001 0 0 0 88776655
W 0 2 4 ffffffff 1 4 1 80000318 11000001 0 0 4 88776655
W 0 2 5ffebfa4 0 1 5ffebfa4 1 80000318 11000001 0 0 5ffebfa4 88776655
W 0 2 3a840004 ffffffff 1 3a840004 1 80000318 11000001 0 0 3a840004 88776655
W 0 3 0 0 0 0 0 0 11000001 0 0 0 88776655
W 0 3 5ffedfa4 3b01abc 1 5ffedfa4 1 80000318 11010001 0 0 5ffedfa4 88776655
W 0 3 3a840004 3b01abc 1 3a840004 1 80000318 11010001 0 0 3a840004 88776655
W 0 3 ffffffff ffffffff 1 ffffffff 1 80000318 11010001 0 0 ffffffff 88776655
W 1 0 0 0 0 0 0 0 11000001 0 0 0 88776655
W 1 0 4 3b01abc 1 4 1 11335577 11000001 3b01abc 4 0 88776655
W 1 0 5ffebfa4 0 1 5ffebfa4 1 11335577 11000001 0 5ffebfa4 0 88776655
W 1 0 3a840004 ffffffff 1 3a840004 1 11335577 11000001 ffffffff 3a840004 0 88776655
W 1 1 5ffedfa4 3b01abc 1 5ffedfa4 1 11335577 11010001 3b01abc 5ffedfa4 0 88776655
W 1 1 5ffebfa4 3b01abc 1 5ffebfa4 1 11335577 11010001 3b01abc 5ffebfa4 0 88776655
W 1 1 ffffffff ffffffff 1 ffffffff 1 11335577 11010001 ffffffff ffffffff 0 88776655
W 1 2 0 ffffffff 0 0 0 0 11000001 ffffffff 0 0 88776655
W 1 2 5ffebfa4 ffffffff 1 5ffebfa4 1 80000318 11000001 ffffffff 5ffebfa4 0 88776655
W 1 2 3a840004 ffffffff 1 3a840004 1 80000318 11000001 ffffffff 3a840004 0 88776655
W 1 3 4 0 1 4 1 80000318 11010001 0 4 0 88776655
W 1 3 5ffedfa4 3b01abc 1 5ffedfa4 1 80000318 11010001 3b01abc 5ffedfa4 0 88776655
W 1 3 3a840004 3b01abc 1 3a840004 1 80000318 11010001 3b01abc 3a840004 0 88776655
W 1 3 ffffffff ffffffff 1 ffffffff 1 80000318 11010001 ffffffff ffffffff 0 88776655
"#;
