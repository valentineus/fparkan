use super::*;

const IMAGE: u32 = 0x1000_0000;
const NIL: u32 = 0x20000;
const HEADER: u32 = 0x30000;
const TREE: u32 = 0x40000;
const SLOT: u32 = 0x50004;
const OUT: u32 = 0x60004;
const NIL_SLOT: u32 = IMAGE + 0x72698;
const BLACK: u32 = 1;
const RED: u32 = 0;
const H: u32 = 99;
type Row = (u32, u32, u32, u32, u32);

fn address(id: u32) -> u32 {
    match id {
        0 => NIL,
        H => HEADER,
        _ => 0x100000 + id * 0x100,
    }
}

fn node_words(left: u32, parent: u32, right: u32, color: u32) -> Vec<u32> {
    let mut words = vec![0xfeed_1234; 11];
    words[0] = address(left);
    words[1] = address(parent);
    words[2] = address(right);
    words[8] = color;
    words
}

fn fixture(rows: &[Row], root: u32, z: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(NIL_SLOT, vec![NIL, 0x1234_5678]);
    heap.blocks.insert(NIL, node_words(0, 0, 0, BLACK));
    let min = rows.iter().map(|r| r.0).min().unwrap_or(H);
    let max = rows.iter().map(|r| r.0).max().unwrap_or(H);
    heap.blocks.insert(HEADER, node_words(min, root, max, RED));
    heap.blocks.insert(
        TREE,
        vec![
            0xfeed_1234,
            HEADER,
            0xfeed_1234,
            rows.len() as u32,
            0xfeed_1234,
        ],
    );
    heap.blocks
        .insert(SLOT - 4, vec![0xfeed_1234, address(z), 0xfeed_1234]);
    heap.blocks
        .insert(OUT - 4, vec![0xfeed_1234, 0xface_cafe, 0xfeed_1234]);
    for &(id, left, parent, right, color) in rows {
        heap.blocks
            .insert(address(id), node_words(left, parent, right, color));
    }
    heap
}

fn set_node(heap: &mut Heap, row: Row) {
    let (id, left, parent, right, color) = row;
    let node = address(id);
    heap.set_word(node, address(left), 0);
    heap.set_word(node + 4, address(parent), 0);
    heap.set_word(node + 8, address(right), 0);
    heap.set_word(node + 0x20, color, 0);
}

fn check_case(
    before: &[Row],
    root: u32,
    z: u32,
    after: &[Row],
    new_root: u32,
    nil_parent: u32,
    next: u32,
) {
    let mut heap = fixture(before, root, z);
    let mut expected = heap.clone();
    expected.blocks.remove(&address(z)).unwrap();
    for &row in after {
        set_node(&mut expected, row);
    }
    let min = after.iter().map(|r| r.0).min().unwrap_or(H);
    let max = after.iter().map(|r| r.0).max().unwrap_or(H);
    set_node(&mut expected, (H, min, new_root, max, RED));
    expected.set_word(NIL + 4, address(nil_parent), 0);
    expected.set_word(TREE + 0xc, after.len() as u32, 0);
    expected.set_word(SLOT, address(next), 0);
    expected.set_word(OUT, address(next), 0);
    let mut calls = Vec::new();
    assert_eq!(
        erase_tree_36d70(&mut heap, IMAGE, TREE, OUT, SLOT, |heap, node, site| {
            calls.push((node, site));
            assert_eq!(heap.word(TREE + 0xc, 0), before.len() as u32);
            heap.blocks.remove(&node).unwrap();
            Ok::<_, ()>(())
        }),
        Ok(OUT)
    );
    assert_eq!(calls, [(address(z), 0x3711e)]);
    assert_eq!(heap, expected);
}

#[test]
fn erase_left_and_right_single_rotations() {
    check_case(
        &[
            (1, 0, 2, 0, BLACK),
            (2, 1, H, 3, BLACK),
            (3, 0, 2, 4, BLACK),
            (4, 0, 3, 0, RED),
        ],
        2,
        1,
        &[
            (2, 0, 3, 0, BLACK),
            (3, 2, H, 4, BLACK),
            (4, 0, 3, 0, BLACK),
        ],
        3,
        2,
        2,
    );
    check_case(
        &[
            (1, 0, 2, 0, RED),
            (2, 1, 3, 0, BLACK),
            (3, 2, H, 4, BLACK),
            (4, 0, 3, 0, BLACK),
        ],
        3,
        4,
        &[
            (1, 0, 2, 0, BLACK),
            (2, 1, H, 3, BLACK),
            (3, 0, 2, 0, BLACK),
        ],
        2,
        3,
        H,
    );
}

#[test]
fn erase_left_and_right_double_rotations() {
    check_case(
        &[
            (1, 0, 2, 0, BLACK),
            (2, 1, H, 4, BLACK),
            (3, 0, 4, 0, RED),
            (4, 3, 2, 0, BLACK),
        ],
        2,
        1,
        &[
            (2, 0, 3, 0, BLACK),
            (3, 2, H, 4, BLACK),
            (4, 0, 3, 0, BLACK),
        ],
        3,
        2,
        2,
    );
    check_case(
        &[
            (1, 0, 3, 2, BLACK),
            (2, 0, 1, 0, RED),
            (3, 1, H, 4, BLACK),
            (4, 0, 3, 0, BLACK),
        ],
        3,
        4,
        &[
            (1, 0, 2, 0, BLACK),
            (2, 1, H, 3, BLACK),
            (3, 0, 2, 0, BLACK),
        ],
        2,
        3,
        H,
    );
}

#[test]
fn erase_red_siblings_and_black_height_propagation() {
    check_case(
        &[
            (1, 0, 2, 0, BLACK),
            (2, 1, H, 4, BLACK),
            (3, 0, 4, 0, BLACK),
            (4, 3, 2, 5, RED),
            (5, 0, 4, 0, BLACK),
        ],
        2,
        1,
        &[
            (2, 0, 4, 3, BLACK),
            (3, 0, 2, 0, RED),
            (4, 2, H, 5, BLACK),
            (5, 0, 4, 0, BLACK),
        ],
        4,
        2,
        2,
    );
    check_case(
        &[
            (1, 0, 2, 0, BLACK),
            (2, 1, 4, 3, RED),
            (3, 0, 2, 0, BLACK),
            (4, 2, H, 5, BLACK),
            (5, 0, 4, 0, BLACK),
        ],
        4,
        5,
        &[
            (1, 0, 2, 0, BLACK),
            (2, 1, H, 4, BLACK),
            (3, 0, 4, 0, RED),
            (4, 3, 2, 0, BLACK),
        ],
        2,
        4,
        H,
    );
    check_case(
        &[
            (1, 0, 2, 0, BLACK),
            (2, 1, H, 3, BLACK),
            (3, 0, 2, 0, BLACK),
        ],
        2,
        1,
        &[(2, 0, H, 3, BLACK), (3, 0, 2, 0, RED)],
        2,
        2,
        2,
    );
    check_case(
        &[
            (1, 0, 2, 0, BLACK),
            (2, 1, H, 3, BLACK),
            (3, 0, 2, 0, BLACK),
        ],
        2,
        3,
        &[(1, 0, 2, 0, RED), (2, 1, H, 0, BLACK)],
        2,
        2,
        H,
    );
}

#[test]
fn erase_root_with_direct_and_deep_successor() {
    check_case(
        &[(1, 0, 2, 0, RED), (2, 1, H, 3, BLACK), (3, 0, 2, 0, RED)],
        2,
        2,
        &[(1, 0, 3, 0, RED), (3, 1, H, 0, BLACK)],
        3,
        3,
        3,
    );
    check_case(
        &[
            (1, 0, 2, 0, RED),
            (2, 1, 4, 3, BLACK),
            (3, 0, 2, 0, RED),
            (4, 2, H, 6, BLACK),
            (5, 0, 6, 0, RED),
            (6, 5, 4, 7, BLACK),
            (7, 0, 6, 0, RED),
        ],
        4,
        4,
        &[
            (1, 0, 2, 0, RED),
            (2, 1, 5, 3, BLACK),
            (3, 0, 2, 0, RED),
            (5, 2, H, 6, BLACK),
            (6, 0, 5, 7, BLACK),
            (7, 0, 6, 0, RED),
        ],
        5,
        6,
        5,
    );
}

#[test]
fn erase_last_node_and_root_with_one_child() {
    check_case(&[(1, 0, H, 0, BLACK)], 1, 1, &[], 0, H, H);
    check_case(
        &[(1, 0, 2, 0, RED), (2, 1, H, 0, BLACK)],
        2,
        2,
        &[(1, 0, H, 0, BLACK)],
        1,
        0,
        H,
    );
    check_case(
        &[(1, 0, H, 2, BLACK), (2, 0, 1, 0, RED)],
        1,
        1,
        &[(2, 0, H, 0, BLACK)],
        2,
        0,
        2,
    );
}

#[test]
fn successor_transplant_skips_endpoint_reads_even_with_aliases() {
    let rows = [(1, 0, 2, 0, RED), (2, 1, H, 3, BLACK), (3, 0, 2, 0, RED)];
    let mut heap = fixture(&rows, 2, 2);
    let tree = address(2) + 0x1c;
    // The tree's header slot aliases z's color. The color swap clears it.
    heap.set_word(address(2) + 0x20, HEADER, 0);
    heap.set_word(tree + 0xc, 3, 0);
    assert_eq!(
        erase_tree_36d70(&mut heap, IMAGE, tree, OUT, SLOT, |_, node, _| {
            assert_eq!(node, address(2));
            Ok::<_, ()>(())
        }),
        Ok(OUT)
    );
    assert_eq!(heap.word(tree + 4, 0), 0);
    assert_eq!(heap.word(tree + 0xc, 0), 2);
    assert_eq!(heap.word(OUT, 0), address(3));
}

#[test]
fn free_can_change_count_and_iterator_before_the_final_stores() {
    let mut heap = fixture(&[(1, 0, H, 0, BLACK)], 1, 1);
    let mut expected = heap.clone();
    expected.blocks.remove(&address(1)).unwrap();
    set_node(&mut expected, (H, H, 0, H, RED));
    expected.set_word(NIL + 4, HEADER, 0);
    expected.set_word(TREE + 0xc, u32::MAX, 0);
    expected.set_word(SLOT, 0xdead_beef, 0);
    expected.set_word(OUT, 0xdead_beef, 0);
    assert_eq!(
        erase_tree_36d70(&mut heap, IMAGE, TREE, OUT, SLOT, |heap, node, site| {
            assert_eq!((node, site), (address(1), 0x3711e));
            assert_eq!(heap.word(SLOT, 0), HEADER);
            assert_eq!(heap.word(TREE + 0xc, 0), 1);
            heap.blocks.remove(&node).unwrap();
            heap.set_word(TREE + 0xc, 0, 0);
            heap.set_word(SLOT, 0xdead_beef, 0);
            Ok::<_, ()>(())
        }),
        Ok(OUT)
    );
    assert_eq!(heap, expected);
}

#[test]
fn errors_preserve_prior_unlink_and_store_order() {
    let mut heap = fixture(&[(1, 0, H, 0, BLACK)], 1, 1);
    assert_eq!(
        erase_tree_36d70(&mut heap, IMAGE, TREE, OUT, SLOT, |_, _, _| Err(17)),
        Err(BuildingReleaseError::Call {
            site: 0x3711e,
            error: 17
        })
    );
    assert_eq!(heap.word(TREE + 0xc, 0), 1);
    assert_eq!(heap.word(HEADER + 4, 0), NIL);
    assert_eq!(heap.word(OUT, 0), 0xface_cafe);

    let mut heap = fixture(&[(1, 0, H, 0, BLACK)], 1, 1);
    assert_eq!(
        erase_tree_36d70(&mut heap, IMAGE, TREE, 0, SLOT, |_, _, _| Ok::<_, ()>(())),
        Err(BuildingReleaseError::Access {
            site: 0x37138,
            address: 0
        })
    );
    assert_eq!(heap.word(TREE + 0xc, 0), 0);
}
