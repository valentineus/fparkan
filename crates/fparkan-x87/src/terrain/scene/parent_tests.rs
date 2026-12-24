use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::str::SplitWhitespace;

use super::*;

const PARENT: u32 = 0x3a860004;
const CHILD: u32 = 0x3a860800;
const CHILD_VTABLE: u32 = 0x3a865000;
const OUT: u32 = 0x3a866000;
const OUT_INITIAL: u32 = 0x66884422;

fn number(words: &mut SplitWhitespace<'_>) -> u32 {
    u32::from_str_radix(words.next().unwrap(), 16).unwrap()
}

fn event_words(words: &mut SplitWhitespace<'_>) -> Vec<u32> {
    let count = number(words) as usize;
    let events: Vec<_> = words
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect();
    assert_eq!(events.len(), count);
    events
}

fn child_node() -> SceneNode {
    let mut node = [0; 0x130 / 4];
    node[0] = CHILD_VTABLE;
    node[0x8 / 4] = 0x31800412;
    node[0xc / 4] = 0x77123456;
    node[0x128 / 4] = 0x66774422;
    node[0x12c / 4] = 0x8899aabb;
    node
}

fn check_parent(words: &mut SplitWhitespace<'_>, row: &str) {
    let [mode, eax, parent, joint, eax_after, parent_after, joint_after, query_after, out_after, returned_parent] =
        std::array::from_fn(|_| number(words));
    let expected_events = event_words(words);
    let mut node = child_node();
    let mut expected = node;
    expected[0x8 / 4] = parent_after;
    expected[0xc / 4] = joint_after;
    expected[0x128 / 4] = query_after;
    expected[0x12c / 4] = out_after;
    let out_word = std::ptr::addr_of!(node[0x12c / 4]);
    let initial_joint = node[0xc / 4];
    let initial_query = node[0x128 / 4];
    let events = RefCell::new(Vec::new());
    let result = set_parent_549f0(
        &mut node,
        eax,
        parent,
        joint,
        |address, id, out| {
            assert_eq!((address, id), (PARENT, 0xb), "{row}");
            assert!(std::ptr::eq(out, out_word), "{row}");
            events
                .borrow_mut()
                .extend([id, address, initial_joint, initial_query, *out]);
            if mode & 2 != 0 {
                *out = 0x31415926;
            }
            if mode & 1 == 0 {
                0
            } else {
                0x80000001
            }
        },
        |rva| {
            events.borrow_mut().extend([0xf, rva]);
            0x68000000 | rva
        },
    );
    assert_eq!(
        (result, parent_54a50(&node)),
        (eax_after, returned_parent),
        "{row}"
    );
    assert_eq!(node, expected, "{row}");
    assert_eq!(events.into_inner(), expected_events, "{row}");
}

fn check_children(words: &mut SplitWhitespace<'_>, row: &str) {
    let [count, list, option, eax, ip, address, write, out_after, list_after, count_after] =
        std::array::from_fn(|_| number(words));
    let expected_events = event_words(words);
    let mut node = [0; 0x130 / 4];
    node[0] = 0x3a864000;
    node[0x10 / 4] = list;
    node[0x14 / 4] = count;
    let mut heap = Heap::default();
    heap.blocks.insert(PARENT, node.to_vec());
    heap.blocks.insert(OUT, vec![OUT_INITIAL]);
    let out = match option {
        0 => 0,
        1 => OUT,
        2 => PARENT + 0x14,
        3 => PARENT + 0x10,
        4..=6 => PARENT + 0x10 + option - 3,
        _ => panic!("unexpected output option {option}"),
    };
    let mut events = Vec::new();
    let mut read = || {
        children_54c40(&mut heap, PARENT, out, |rva| {
            events.extend([0xf, rva]);
            0x68000000 | rva
        })
    };
    if ip != 0 {
        let failure =
            catch_unwind(AssertUnwindSafe(read)).expect_err("expected unavailable output");
        assert!(
            failure.downcast_ref::<String>().unwrap().contains(&format!(
                "Terrain.dll RVA {ip:#x}: access to unavailable write address {address:#x}"
            )),
            "{row}"
        );
        assert_eq!((eax, write), (0xfceccccc, 1), "{row}");
    } else {
        assert_eq!((read(), address, write), (eax, 0, 0), "{row}");
    }
    let mut expected = Heap::default();
    node[0x10 / 4] = list_after;
    node[0x14 / 4] = count_after;
    expected.blocks.insert(PARENT, node.to_vec());
    expected.blocks.insert(OUT, vec![out_after]);
    assert_eq!(heap, expected, "{row}");
    assert_eq!(events, expected_events, "{row}");
}

fn check_id(words: &mut SplitWhitespace<'_>, row: &str) {
    let [vtable, scene, old, id, get_before, set_ret, get_after] =
        std::array::from_fn(|_| number(words));
    assert!(words.next().is_none());
    let mut node = match scene {
        CHILD => child_node(),
        PARENT => [0; 0x130 / 4],
        _ => panic!("unexpected ID scene {scene:#x}"),
    };
    node[0] = 0x10000000 + vtable;
    node[0x11c / 4] = 0x11223344;
    node[0x120 / 4] = old;
    node[0x124 / 4] = 0x44332211;
    let mut expected = node;
    assert_eq!(object_id_55240(&node), get_before, "{row}");
    assert_eq!(node, expected, "{row}");
    assert_eq!(set_object_id_55250(&mut node, scene, id), set_ret, "{row}");
    expected[0x120 / 4] = get_after;
    assert_eq!(node, expected, "{row}");
    assert_eq!(object_id_55240(&node), get_after, "{row}");
    assert_eq!(node, expected, "{row}");
}

fn replay(input: &str) -> ([usize; 3], Option<usize>) {
    let mut counts = [0; 3];
    let mut reported = None;
    for row in input.lines().filter(|row| !row.is_empty()) {
        let mut words = row.split_whitespace();
        assert!(reported.is_none());
        match words.next().unwrap() {
            "P" => {
                check_parent(&mut words, row);
                counts[0] += 1;
            }
            "G" => {
                check_children(&mut words, row);
                counts[1] += 1;
            }
            "I" => {
                check_id(&mut words, row);
                counts[2] += 1;
            }
            "OK" => {
                reported = Some(words.next().unwrap().parse().unwrap());
                assert!(words.next().is_none());
            }
            _ => panic!("unknown row {row}"),
        }
    }
    (counts, reported)
}

#[test]
fn parent_and_id_match_original() {
    assert_eq!(replay(PARENT_VECTORS), ([22, 17, 0], None));
    assert_eq!(replay(ID_VECTORS), ([0, 0, 18], None));
}

#[test]
#[ignore = "requires the native s7m24-parent.log and s7m24-id.log tables"]
fn parent_and_id_match_original_full() {
    let parent = std::env::var_os("FPARKAN_S7M24_PARENT").expect("set FPARKAN_S7M24_PARENT");
    let id = std::env::var_os("FPARKAN_S7M24_ID").expect("set FPARKAN_S7M24_ID");
    assert_eq!(
        replay(&std::fs::read_to_string(parent).unwrap()),
        ([120, 105, 0], Some(225))
    );
    assert_eq!(
        replay(&std::fs::read_to_string(id).unwrap()),
        ([0, 0, 168], Some(168))
    );
}

// GOG Terrain.dll SHA-256 AF87D1B2E728A0BE73C52BE3B44CC196AB46DA7799F25A15D40F8C9B0B425EAD.
// Rows from s7m24-parent.log for 0x549f0, 0x54a50 and 0x54c40.
const PARENT_VECTORS: &str = r#"P 0 0 0 0 6806e770 0 0 0 8899aabb 0 2 f 6e770
P 0 0 0 1 6806e770 0 1 0 8899aabb 0 2 f 6e770
P 0 0 0 ffffffff 0 0 ffffffff 0 8899aabb 0 0
P 1 0 0 ffffffff 0 0 ffffffff 0 8899aabb 0 0
P 0 0 3a860004 0 6806e770 3a860004 0 0 8899aabb 3a860004 7 b 3a860004 77123456 66774422 8899aabb f 6e770
P 1 0 3a860004 0 80000001 3a860004 0 80000001 8899aabb 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 2 0 3a860004 0 6806e770 3a860004 0 0 31415926 3a860004 7 b 3a860004 77123456 66774422 8899aabb f 6e770
P 3 0 3a860004 0 80000001 3a860004 0 80000001 31415926 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 0 0 3a860004 ffffffff 0 3a860004 ffffffff 0 8899aabb 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 1 0 3a860004 ffffffff 80000001 3a860004 ffffffff 80000001 8899aabb 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 2 0 3a860004 ffffffff 0 3a860004 ffffffff 0 31415926 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 3 0 3a860004 ffffffff 80000001 3a860004 ffffffff 80000001 31415926 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 0 1234fedc 0 0 6806e770 0 0 0 8899aabb 0 2 f 6e770
P 0 1234fedc 0 ffffffff 1234fedc 0 ffffffff 0 8899aabb 0 0
P 3 1234fedc 0 ffffffff 1234fedc 0 ffffffff 0 8899aabb 0 0
P 1 1234fedc 3a860004 0 80000001 3a860004 0 80000001 8899aabb 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 3 1234fedc 3a860004 1 80000001 3a860004 1 80000001 31415926 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 2 1234fedc 3a860004 7fffffff 6806e770 3a860004 7fffffff 0 31415926 3a860004 7 b 3a860004 77123456 66774422 8899aabb f 6e770
P 1 1234fedc 3a860004 ffffffff 80000001 3a860004 ffffffff 80000001 8899aabb 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 3 1234fedc 3a860004 ffffffff 80000001 3a860004 ffffffff 80000001 31415926 3a860004 5 b 3a860004 77123456 66774422 8899aabb
P 0 ffffffff 0 ffffffff ffffffff 0 ffffffff 0 8899aabb 0 0
P 3 ffffffff 3a860004 ffffffff 80000001 3a860004 ffffffff 80000001 31415926 3a860004 5 b 3a860004 77123456 66774422 8899aabb
G 0 0 0 fceccccc 54c5a 0 1 66884422 0 0 2 f 6e8ec
G 0 0 1 0 0 0 0 0 0 0 0
G 0 3a861000 0 fceccccc 54c5a 0 1 66884422 3a861000 0 2 f 6e8ec
G 0 3a861000 1 0 0 0 0 3a861000 3a861000 0 0
G 0 3a861000 2 3a861000 0 0 0 66884422 3a861000 3a861000 0
G 0 3a861000 3 0 0 0 0 66884422 3a861000 0 0
G 0 3a861000 4 3a 0 0 0 66884422 86100000 3a 0
G 0 3a861000 5 3a86 0 0 0 66884422 10001000 3a86 0
G 0 3a861000 6 3a8610 0 0 0 66884422 861000 3a8610 0
G 1 0 0 fceccccc 54c5a 0 1 66884422 0 1 2 f 6e8ec
G 1 0 2 0 0 0 0 66884422 0 0 0
G 1 3a861000 3 1 0 0 0 66884422 3a861000 1 0
G a 0 1 a 0 0 0 0 0 a 0
G a 3a861000 2 3a861000 0 0 0 66884422 3a861000 3a861000 0
G 80000000 80907060 2 80907060 0 0 0 66884422 80907060 80907060 0
G ffffffff 80907060 2 80907060 0 0 0 66884422 80907060 80907060 0
G ffffffff 80907060 3 ffffffff 0 0 0 66884422 80907060 ffffffff 0
"#;

// Rows from s7m24-id.log for 0x55240 and 0x55250.
const ID_VECTORS: &str = r#"I 64474 3a860800 0 0 0 3a860800 0
I 64474 3a860800 0 1500000c 0 3a860800 1500000c
I 64474 3a860800 1 1 1 3a860800 1
I 64474 3a860800 ffffffff 7fffffff ffffffff 3a860800 7fffffff
I 64474 3a860004 0 7fffffff 0 3a860004 7fffffff
I 64474 3a860004 ffffffff ffffffff ffffffff 3a860004 ffffffff
I 66558 3a860800 0 0 0 3a860800 0
I 66558 3a860800 0 1500000d 0 3a860800 1500000d
I 66558 3a860800 1 ffffffff 1 3a860800 ffffffff
I 66558 3a860800 ffffffff 7fffffff ffffffff 3a860800 7fffffff
I 66558 3a860004 0 0 0 3a860004 0
I 66558 3a860004 ffffffff 1500000c ffffffff 3a860004 1500000c
I 66834 3a860800 0 0 0 3a860800 0
I 66834 3a860800 0 1500000c 0 3a860800 1500000c
I 66834 3a860800 ffffffff ffffffff ffffffff 3a860800 ffffffff
I 66834 3a860004 0 0 0 3a860004 0
I 66834 3a860004 1 7fffffff 1 3a860004 7fffffff
I 66834 3a860004 ffffffff ffffffff ffffffff 3a860004 ffffffff
"#;
