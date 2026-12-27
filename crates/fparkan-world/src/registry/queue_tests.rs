use super::{class_objects_7a00, first_landscape_79d0, get_queue_5230, QueuePlayer, GROUP_WORDS};

// GOG World3D.dll SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
// RVAs 0x5230, 0x7a00, 0x79d0. s7m10-queue.cpp/.log.
const SMALL: &str = "G 00000000 abcdef01 00000000
G 00000001 ffffffff ffffffff
G ffffffff 00000001 00000000
G 7fffffff ffffffff ffffffff
G 80000000 ffffffff 00000000
G 00010000 80000000 80000000
Q 00000000 00000000 0003a75c 00000000 00348903
Q c000000e 00000000 000637d4 00000000 043539b1
Q 40000001 00000001 0003d640 00000001 007dcb45
Q c000000e 00000bb8 000637d4 00000bb8 04fd38e9
F 00000000 007dba34 00000000
F 00000001 007dcb45 007dcb45
F 00000bb7 00000000 00000000
F 7fffffff 807da923 807da923
F 80000000 807dba34 807dba34
F ffffffff 007da923 007da923";

fn check_vectors(text: &str) -> ([usize; 3], Option<usize>) {
    let mut totals = [0; 3];
    let mut reported = None;
    for line in text.lines().filter(|line| !line.is_empty()) {
        let mut fields = line.split_whitespace();
        let method = fields.next().unwrap();
        if method == "OK" {
            assert!(reported.is_none());
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        assert!(reported.is_none());
        let words: Vec<u32> = fields
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        match (method, words.as_slice()) {
            ("G", &[count, queue, eax]) => {
                assert_eq!(get_queue_5230(count, queue), eax, "{line}");
                totals[0] += 1;
            }
            ("Q", &[kind, source_count, pointer_rva, out_count, first]) => {
                let mut classes: Vec<u32> = (0..15 * 0xbb9).map(|i| 0xa5a50000 ^ i).collect();
                let index = ((pointer_rva - 0x3a758) / 4) as usize;
                classes[index - 1] = source_count;
                classes[index] = first;
                let mut count = 0x11223344;
                let pointer = class_objects_7a00(&classes, kind, &mut count);
                assert_eq!(pointer, 0x10000000 + pointer_rva, "{line}");
                assert_eq!(count, out_count, "{line}");
                assert_eq!(
                    classes[((pointer - 0x1003a758) / 4) as usize],
                    first,
                    "{line}"
                );
                totals[1] += 1;
            }
            ("F", &[source_count, first, eax]) => {
                let mut classes: Vec<u32> = (0..15 * 0xbb9).map(|i| 0x5a5a0000 ^ i).collect();
                classes[(0x3d63c - 0x3a758) / 4] = source_count;
                classes[(0x3d640 - 0x3a758) / 4] = first;
                let this = 0x01234567;
                let mut queried = false;
                let mut read = false;
                let result = first_landscape_79d0(
                    this,
                    |owner, kind, count| {
                        queried = true;
                        assert_eq!(owner, this, "{line}");
                        assert_eq!(kind, 1, "{line}");
                        assert_eq!(*count, this, "{line}");
                        let pointer = class_objects_7a00(&classes, kind, count);
                        assert_eq!(pointer, 0x1003d640, "{line}");
                        assert_eq!(*count, source_count, "{line}");
                        pointer
                    },
                    |pointer| {
                        read = true;
                        assert_eq!(pointer, 0x1003d640, "{line}");
                        classes[((pointer - 0x1003a758) / 4) as usize]
                    },
                );
                assert!(queried, "{line}");
                assert_eq!(read, source_count != 0, "{line}");
                assert_eq!(result, eax, "{line}");
                totals[2] += 1;
            }
            _ => panic!("unexpected vector: {line}"),
        }
    }
    (totals, reported)
}

#[test]
fn queue_matches_original_vectors() {
    assert_eq!(check_vectors(SMALL), ([6, 4, 6], None));
}

#[test]
#[ignore = "requires the original GOG World3D queue vector table"]
fn queue_matches_original_full() {
    let path =
        std::env::var_os("FPARKAN_WORLD3D_QUEUE_VECTORS").expect("FPARKAN_WORLD3D_QUEUE_VECTORS");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(check_vectors(&text), ([40, 480, 8], Some(528)));
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x7a1a")]
fn queue_class_count_outside_slice() {
    let _ = class_objects_7a00(&[0x11223344], 1, &mut 0);
}

#[test]
fn player_number_and_selected_group_match_world3d() {
    let mut player = QueuePlayer::default();
    for value in [0, 7, 0xff, 0x8000_0181, u32::MAX] {
        player.number_a5940 = value;
        assert_eq!(player.get_net_player_num_9110(), value);
    }
    let mut groups = vec![0xdead_beef; 8 * GROUP_WORDS];
    let mut expected = groups.clone();
    player.number_a5940 = 0x4000_0003;
    expected[3 * GROUP_WORDS + (0x161be8 - 0x1554a8) / 4] = 1;
    expected[3 * GROUP_WORDS + (0x161be4 - 0x1554a8) / 4] = 0;
    player.activate_group_54cb(&mut groups);
    assert_eq!(groups, expected);
}

#[test]
#[ignore = "requires the x86 world_queue_player.exe GOG oracle"]
fn player_number_matches_native_constructor() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_WORLD_QUEUE_PLAYER_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world_queue_player.exe")
        });
    let output = std::process::Command::new(oracle)
        .arg(root.join("Net.dll"))
        .arg(root.join("World3D.dll"))
        .output()
        .expect("build tools/oracle/world_queue_player.cpp with MSVC x86");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "getter=5 raw values; constructor=reset; groups=8; reuse=preserved; recreate=reset; wrapped=2"
    );
}
