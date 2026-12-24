use super::{camera, notify_listener_4fb4a, Heap, LISTENER_VTABLE};

const SCENE: u32 = 0x3a870004;
const LISTENER: u32 = 0x3a879000;
const SPY_VTABLE: u32 = 0x3a87a000;

fn replay_camera_messages(input: &str) -> (usize, usize, Option<usize>) {
    let (mut count, mut live, mut reported) = (0, 0, None);
    for row in input.lines().filter(|row| !row.is_empty()) {
        let mut fields = row.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        assert_eq!(kind, "T");
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let [line, mode, seed, a, b, x, result, expected, _ecx_out, _edx_out, spy_count, spy_eax, spy_ecx, spy_edx, spy_arg, spy_return_site] =
            std::array::from_fn(|_| words.next().unwrap());
        assert!(words.next().is_none(), "{row}");
        live += usize::from(line != 0);

        let listener = match mode {
            0 => 0,
            1 | 2 => LISTENER,
            3 => 1,
            _ => panic!("invalid listener profile: {row}"),
        };
        let mut camera: camera::Camera = std::array::from_fn(|i| 0x9a000000 + 4 * i as u32);
        camera[0] = 0x100665b4;
        camera[1] = 0x10066558;
        camera[0x194 / 4] = listener;
        let initial_camera = camera;

        let mut heap = Heap::default();
        if matches!(mode, 1 | 2) {
            heap.blocks.insert(
                LISTENER,
                (0..0x80 / 4).map(|i| 0x7a000000 + 4 * i).collect(),
            );
            let vtable = if mode == 1 {
                SPY_VTABLE
            } else {
                LISTENER_VTABLE
            };
            heap.set_word(LISTENER, vtable, 0);
            heap.set_word(LISTENER + 0xc, SCENE, 0);
        }
        let initial_heap = heap.clone();
        let mut calls = 0;
        let eax = camera::message_4fb20(&camera, SCENE, seed, [a, b, x], |pointer, id, arg| {
            calls += 1;
            match mode {
                1 => {
                    let vtable = heap.word(pointer, 0x4fb42);
                    assert_eq!(
                        [vtable, pointer, id, arg, 0x4fb4d],
                        [spy_eax, spy_ecx, spy_edx, spy_arg, spy_return_site],
                        "{row}"
                    );
                    result
                }
                2 => {
                    assert_eq!((pointer, id, arg), (LISTENER, 1, x), "{row}");
                    notify_listener_4fb4a(&heap, pointer, id, arg)
                }
                _ => panic!("unexpected listener access: {row}"),
            }
        });
        if mode == 2 {
            assert_eq!(calls, u32::from(a == 6 && b == 1), "{row}");
            assert_eq!(spy_count, 0, "{row}");
        } else {
            assert_eq!(calls, spy_count, "{row}");
        }
        if spy_count == 0 {
            assert_eq!(
                [spy_eax, spy_ecx, spy_edx, spy_arg, spy_return_site],
                [0; 5],
                "{row}"
            );
        }
        assert_eq!(eax, expected, "{row}");
        assert_eq!(camera, initial_camera, "{row}");
        assert_eq!(heap, initial_heap, "{row}");
        count += 1;
    }
    (count, live, reported)
}

#[test]
fn camera_message_matches_original_vectors() {
    assert_eq!(replay_camera_messages(MESSAGE_VECTORS), (28, 7, None));
}

#[test]
#[ignore = "requires the native s7m28-message.log table"]
fn camera_message_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M28_MESSAGE").expect("set FPARKAN_S7M28_MESSAGE");
    assert_eq!(
        replay_camera_messages(&std::fs::read_to_string(path).unwrap()),
        (1301, 224, Some(1301))
    );
}

// Rows from s7m28-message.log for GOG Terrain.dll RVA 0x4fb20.
const MESSAGE_VECTORS: &str = r#"T 0 0 12340001 6 1 0 e0101001 3a870004 0 1 0 0 0 0 0 0
T 0 1 12340001 6 1 0 e0101001 e0101001 3a879000 1 1 3a87a000 3a879000 1 0 4fb4d
T 0 2 12340001 6 1 0 e0101001 10031728 3a879000 1 0 0 0 0 0 0
T 0 2 12340000 6 1 1 e0101002 10031728 3a879000 1 0 0 0 0 0 0
T 0 1 92340001 6 1 80000000 60101001 60101001 3a879000 1 1 3a87a000 3a879000 1 80000000 4fb4d
T 0 2 12340000 6 0 0 e0101001 0 ac1d000c 1 0 0 0 0 0 0
T 0 0 174e36e 6 7 1340e369 d9d2ba3a 7 ac1d000c 1 0 0 0 0 0 0
T 0 2 174e365 6 c 1340e369 d9d2ba3a c ac1d000c 1 0 0 0 0 0 0
T 0 0 174e375 6 1c 1340e369 d9d2ba3a 1c ac1d000c 1 0 0 0 0 0 0
T 0 0 174e362 6 b 1340e369 d9d2ba3a b ac1d000c 1 0 0 0 0 0 0
T 0 3 12340100 6 101 1 e0101002 101 ac1d000c 1 0 0 0 0 0 0
T 0 1 92340000 6 80000001 1 e0101002 80000001 ac1d000c 1 0 0 0 0 0 0
T 0 0 6dcbffff 6 ffffffff 80000000 60101001 ffffffff ac1d000c 1 0 0 0 0 0 0
T 0 0 12340000 7 1 1 e0101002 12340000 ac1d000c ac1d000d 0 0 0 0 0 0
T 0 3 12340000 0 1 1 e0101002 12340000 ac1d000c ac1d000d 0 0 0 0 0 0
T 0 3 12340000 80000006 1 1 e0101002 12340000 ac1d000c ac1d000d 0 0 0 0 0 0
T 0 3 12340000 106 1 1 e0101002 12340000 ac1d000c ac1d000d 0 0 0 0 0 0
T 0 3 12340000 ffffffff 1 1 e0101002 12340000 ac1d000c ac1d000d 0 0 0 0 0 0
T 0 3 12340000 ffffffff ffffffff ffffffff 1fefeffc 12340000 ac1d000c ac1d000d 0 0 0 0 0 0
T 0 1 0 6 1 0 0 0 3a879000 1 1 3a87a000 3a879000 1 0 4fb4d
T 0 1 ffffffff 6 1 ffffffff ffffffff ffffffff 3a879000 1 1 3a87a000 3a879000 1 ffffffff 4fb4d
T 1533 2 0 6 7 0 0 7 ac1d000c 1 0 0 0 0 0 0
T 2b45 2 27c6558 6 7 0 0 7 ac1d000c 1 0 0 0 0 0 0
T 2be8 2 27c6558 6 c 0 0 c ac1d000c 1 0 0 0 0 0 0
T 3174 2 b096d4c 6 1 1340e369 0 10031728 3a879000 1 0 0 0 0 0 0
T 3175 2 b08e4dc 6 1 1340e369 0 10031728 3a879000 1 0 0 0 0 0 0
T 317e 2 b096d4c 6 1c 1340e369 0 1c ac1d000c 1 0 0 0 0 0 0
T 221ba 2 b08e4dc 6 1c 1352bedf 0 1c ac1d000c 1 0 0 0 0 0 0
"#;
