use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;

fn replay_children(input: &str) -> (usize, usize, Option<usize>) {
    const SCENE: u32 = 0x3a840004;
    const ORIGINAL: u32 = 0x3a848200;
    const REPLACEMENT: u32 = 0x3a848300;
    const LIST_ADDRESS: u32 = SCENE + 0x10;
    const COUNT_ADDRESS: u32 = SCENE + 0x14;

    let (mut tested, mut renderer_rows, mut reported) = (0, 0, None);
    for (index, line) in input.lines().filter(|line| !line.is_empty()).enumerate() {
        let mut fields = line.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        if kind == "R" {
            renderer_rows += 1;
            continue;
        }
        assert_eq!(kind, "C");
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let [count, mode, eax_in, eax, ip, address, list_after, count_after, old0, new0, calls] =
            std::array::from_fn(|_| words.next().unwrap());
        let trace: Vec<_> = words.collect();
        assert_eq!(trace.len(), 4 * calls as usize, "child row {index}");

        let mut heap = Heap::default();
        heap.blocks.insert(SCENE, vec![0; 76]);
        heap.set_word(SCENE, 0x10064474, 0);
        heap.set_word(LIST_ADDRESS, if mode & 0x20 == 0 { ORIGINAL } else { 0 }, 0);
        heap.set_word(COUNT_ADDRESS, count, 0);
        heap.set_word(SCENE + 0x18, 10, 0);
        heap.blocks.insert(
            ORIGINAL,
            (0..10)
                .map(|j| if j == 1 { 0 } else { 0x18000000 + j })
                .collect(),
        );
        heap.blocks
            .insert(REPLACEMENT, (0..10).map(|j| 0x15000000 + 3 * j).collect());
        let mut events = Vec::new();
        let mut invoke = || {
            delete_children_54980(&mut heap, SCENE, eax_in, |heap, child, flag| {
                events.extend([
                    child,
                    flag,
                    heap.word(LIST_ADDRESS, 0),
                    heap.word(COUNT_ADDRESS, 0),
                ]);
                let call = events.len() as u32 / 4;
                if call == 1 {
                    if mode & 1 != 0 {
                        heap.set_word(LIST_ADDRESS, REPLACEMENT, 0);
                    }
                    if mode & 2 != 0 {
                        heap.set_word(COUNT_ADDRESS, 0, 0);
                    }
                    if mode & 4 != 0 {
                        let list = heap.word(LIST_ADDRESS, 0);
                        heap.set_word(list, 0xe4000042, 0);
                    }
                    if mode & 8 != 0 {
                        heap.set_word(LIST_ADDRESS, 0, 0);
                    }
                }
                let base = if mode & 0x10 == 0 {
                    0x70180200
                } else {
                    0x80180200
                };
                base + call
            })
        };
        if ip == 0 {
            assert_eq!((invoke(), address), (eax, 0), "child row {index}");
        } else {
            let fault =
                catch_unwind(AssertUnwindSafe(invoke)).expect_err("expected unmapped child read");
            assert_eq!(
                fault.downcast_ref::<String>().unwrap(),
                &format!("Terrain.dll RVA {ip:#x}: access to unmapped address {address:#x}"),
                "child row {index}"
            );
            assert_eq!(eax, 0xcccccccc, "child row {index} unwound EAX");
        }
        assert_eq!(heap.word(SCENE + 0x18, 0), 10, "child row {index} capacity");
        assert_eq!(
            [
                heap.word(LIST_ADDRESS, 0),
                heap.word(COUNT_ADDRESS, 0),
                heap.word(ORIGINAL, 0),
                heap.word(REPLACEMENT, 0)
            ],
            [list_after, count_after, old0, new0],
            "child row {index} scene and lists"
        );
        assert_eq!(events, trace, "child row {index} calls");
        tested += 1;
    }
    (tested, renderer_rows, reported)
}

#[test]
fn children_matches_original_vectors() {
    assert_eq!(replay_children(CHILDREN_VECTORS), (40, 0, None));
}

#[test]
#[ignore = "requires the native s7m22-scene.log table"]
fn children_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M22_SCENE").expect("set FPARKAN_S7M22_SCENE");
    assert_eq!(
        replay_children(&std::fs::read_to_string(path).unwrap()),
        (556, 60, Some(616))
    );
}

#[test]
fn children_matches_live_landscape_teardown_order() {
    let (scene, list, count, capacity, eax_in) = (0x0b0c66b4, 0x1642cd20, 0x1d, 0x28, 0x0b0e0dd0);
    let mut heap = Heap::default();
    heap.blocks.insert(scene, vec![0; 76]);
    heap.set_word(scene + 0x10, list, 0);
    heap.set_word(scene + 0x14, count, 0);
    heap.set_word(scene + 0x18, capacity, 0);
    let mut entries = vec![0; capacity as usize];
    entries[..LIVE_CHILDREN.len()].copy_from_slice(&LIVE_CHILDREN);
    heap.blocks.insert(list, entries);
    let mut expected_count = count;
    let mut calls = 0;
    let eax = delete_children_54980(&mut heap, scene, eax_in, |heap, child, flag| {
        assert_eq!(heap.word(scene + 0x10, 0), list);
        assert_eq!(heap.word(scene + 0x14, 0), expected_count);
        assert_eq!(heap.word(scene + 0x18, 0), capacity);
        expected_count -= 1;
        assert_eq!((child, flag), (LIVE_CHILDREN[expected_count as usize], 1));
        heap.set_word(scene + 0x14, expected_count, 0);
        calls += 1;
        0
    });
    assert_eq!((calls, eax), (29, 0));
    assert_eq!(heap.word(scene + 0x10, 0), list);
    assert_eq!(heap.word(scene + 0x14, 0), 0);
}

// Rows for Terrain.dll RVA 0x54980 from s7m22-scene.log.
const CHILDREN_VECTORS: &str = r#"C 0 0 0 0 0 0 3a848200 0 18000000 15000000 0
C 0 0 73504020 73504020 0 0 3a848200 0 18000000 15000000 0
C 0 20 0 0 0 0 0 0 18000000 15000000 0
C 0 20 ffffffff ffffffff 0 0 0 0 18000000 15000000 0
C 1 0 0 70180201 0 0 3a848200 1 18000000 15000000 1 18000000 1 3a848200 1
C 1 1 80000000 70180201 0 0 3a848300 1 18000000 15000000 1 18000000 1 3a848200 1
C 1 7 80000000 70180201 0 0 3a848300 0 18000000 e4000042 1 18000000 1 3a848200 1
C 1 10 80000000 80180201 0 0 3a848200 1 18000000 15000000 1 18000000 1 3a848200 1
C 1 18 0 80180201 0 0 0 1 18000000 15000000 1 18000000 1 3a848200 1
C 1 20 0 cccccccc 5498f 0 0 1 18000000 15000000 0
C 2 0 80000000 70180202 0 0 3a848200 2 18000000 15000000 2 0 1 3a848200 2 18000000 1 3a848200 2
C 2 1 80000000 70180202 0 0 3a848300 2 18000000 15000000 2 0 1 3a848200 2 15000000 1 3a848300 2
C 2 3 80000000 70180202 0 0 3a848300 0 18000000 15000000 2 0 1 3a848200 2 15000000 1 3a848300 0
C 2 4 73504020 70180202 0 0 3a848200 2 e4000042 15000000 2 0 1 3a848200 2 e4000042 1 3a848200 2
C 2 5 ffffffff 70180202 0 0 3a848300 2 18000000 e4000042 2 0 1 3a848200 2 e4000042 1 3a848300 2
C 2 8 0 cccccccc 5498f 0 0 2 18000000 15000000 1 0 1 3a848200 2
C 2 10 80000000 80180202 0 0 3a848200 2 18000000 15000000 2 0 1 3a848200 2 18000000 1 3a848200 2
C 2 20 0 cccccccc 5498f 4 0 2 18000000 15000000 0
C 3 0 80000000 70180203 0 0 3a848200 3 18000000 15000000 3 18000002 1 3a848200 3 0 1 3a848200 3 18000000 1 3a848200 3
C 3 1 80000000 70180203 0 0 3a848300 3 18000000 15000000 3 18000002 1 3a848200 3 15000003 1 3a848300 3 15000000 1 3a848300 3
C 3 2 ffffffff 70180203 0 0 3a848200 0 18000000 15000000 3 18000002 1 3a848200 3 0 1 3a848200 0 18000000 1 3a848200 0
C 3 6 0 70180203 0 0 3a848200 0 e4000042 15000000 3 18000002 1 3a848200 3 0 1 3a848200 0 e4000042 1 3a848200 0
C 3 7 73504020 70180203 0 0 3a848300 0 18000000 e4000042 3 18000002 1 3a848200 3 15000003 1 3a848300 0 e4000042 1 3a848300 0
C 3 e ffffffff cccccccc 5498f 4 0 0 e4000042 15000000 1 18000002 1 3a848200 3
C 3 14 0 80180203 0 0 3a848200 3 e4000042 15000000 3 18000002 1 3a848200 3 0 1 3a848200 3 e4000042 1 3a848200 3
C 3 18 73504020 cccccccc 5498f 4 0 3 18000000 15000000 1 18000002 1 3a848200 3
C 3 20 73504020 cccccccc 5498f 8 0 3 18000000 15000000 0
C a 0 80000000 7018020a 0 0 3a848200 a 18000000 15000000 a 18000009 1 3a848200 a 18000008 1 3a848200 a 18000007 1 3a848200 a 18000006 1 3a848200 a 18000005 1 3a848200 a 18000004 1 3a848200 a 18000003 1 3a848200 a 18000002 1 3a848200 a 0 1 3a848200 a 18000000 1 3a848200 a
C a 1 ffffffff 7018020a 0 0 3a848300 a 18000000 15000000 a 18000009 1 3a848200 a 15000018 1 3a848300 a 15000015 1 3a848300 a 15000012 1 3a848300 a 1500000f 1 3a848300 a 1500000c 1 3a848300 a 15000009 1 3a848300 a 15000006 1 3a848300 a 15000003 1 3a848300 a 15000000 1 3a848300 a
C a 6 73504020 7018020a 0 0 3a848200 0 e4000042 15000000 a 18000009 1 3a848200 a 18000008 1 3a848200 0 18000007 1 3a848200 0 18000006 1 3a848200 0 18000005 1 3a848200 0 18000004 1 3a848200 0 18000003 1 3a848200 0 18000002 1 3a848200 0 0 1 3a848200 0 e4000042 1 3a848200 0
C a 7 0 7018020a 0 0 3a848300 0 18000000 e4000042 a 18000009 1 3a848200 a 15000018 1 3a848300 0 15000015 1 3a848300 0 15000012 1 3a848300 0 1500000f 1 3a848300 0 1500000c 1 3a848300 0 15000009 1 3a848300 0 15000006 1 3a848300 0 15000003 1 3a848300 0 e4000042 1 3a848300 0
C a d 0 cccccccc 5498f 20 0 a 18000000 e4000042 1 18000009 1 3a848200 a
C a 1c 73504020 cccccccc 5498f 20 0 a e4000042 15000000 1 18000009 1 3a848200 a
C a 20 ffffffff cccccccc 5498f 24 0 a 18000000 15000000 0
C ffffffff 0 0 0 0 0 3a848200 ffffffff 18000000 15000000 0
C ffffffff 20 73504020 73504020 0 0 0 ffffffff 18000000 15000000 0
C 80000001 0 0 0 0 0 3a848200 80000001 18000000 15000000 0
C 80000001 20 80000000 80000000 0 0 0 80000001 18000000 15000000 0
C 80000000 20 0 cccccccc 5498f fffffffc 0 80000000 18000000 15000000 0
C 80000000 20 ffffffff cccccccc 5498f fffffffc 0 80000000 18000000 15000000 0
"#;

// s7m22-children.log, from s7m22-origin-20261224-090709/native.log lines 20979–21860.
// SHA-256 3C6E3DB36DEF51C8B642EAF70FAB5C10DD5B8E7F7BBEF0D3054606AF4E96061D.
const LIVE_CHILDREN: [u32; 29] = [
    0x036b54a0, 0x036b5120, 0x0b0e1278, 0x0b0e9f90, 0x0b0ea6f8, 0x0b0edd28, 0x0b0edfd8, 0x0406e6f0,
    0x0c6d0600, 0x0c6d11b0, 0x0c6ddfd0, 0x0c6d9408, 0x0c6da488, 0x0c6ed268, 0x0c6fa618, 0x0c6f2a40,
    0x0c6e4828, 0x0c6e5710, 0x0c6effc8, 0x0c6fd348, 0x0c6e6608, 0x0c6f2000, 0x0c6f4f38, 0x0c6f95d8,
    0x0c6fc2e8, 0x0c6f8238, 0x0c6e1258, 0x0c6fb848, 0x0c6ee690,
];
