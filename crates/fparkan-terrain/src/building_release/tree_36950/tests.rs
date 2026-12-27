use super::*;
use crate::building_prefix::{construct_prefix_324d0, BuildingMemory};

const IMAGE: u32 = 0x1000_0000;
const NIL: u32 = 0x20000;
const HEADER: u32 = 0x30000;
const TREE: u32 = 0x40000;
const SP: u32 = 0x50040;
const N1: u32 = 0x60000;
const N2: u32 = 0x70000;
const N3: u32 = 0x80000;
const N4: u32 = 0x90000;
const COUNT: u32 = IMAGE + 0x72694;
const NIL_SLOT: u32 = IMAGE + 0x72698;

fn node(left: u32, parent: u32, right: u32, color: u32) -> Vec<u32> {
    let mut words = vec![0xfeed_1234; 10];
    words[0] = left;
    words[1] = parent;
    words[2] = right;
    words[8] = color;
    words
}

fn fixture(count: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(COUNT, vec![1, NIL, 0xfeed_1234]);
    heap.blocks.insert(
        TREE,
        vec![0xfeed_1234, HEADER, 0xfeed_1234, count, 0xfeed_1234],
    );
    heap.blocks.insert(SP - 0x40, vec![0xfeed_1234; 0x50 / 4]);
    heap.blocks.insert(NIL, node(NIL, NIL, NIL, 1));
    heap.blocks.insert(HEADER, node(N1, N2, N3, 0));
    heap.blocks.insert(N1, node(NIL, N2, NIL, 0));
    heap.blocks.insert(N2, node(N1, HEADER, N3, 1));
    heap.blocks.insert(N3, node(NIL, N2, NIL, 0));
    heap
}

#[test]
fn release_subtree_rereads_children_header_and_shared_globals() {
    const HEADER2: u32 = 0xa0000;
    const NIL2: u32 = 0xb0000;
    let mut heap = fixture(3);
    heap.blocks.insert(N4, node(NIL, N2, NIL, 0));
    heap.blocks.insert(HEADER2, node(N4, N2, N4, 0));
    heap.blocks.insert(NIL2, node(NIL2, NIL2, NIL2, 1));
    let mut calls = Vec::new();
    let result = destroy_tree_36950(&mut heap, IMAGE, TREE, SP, |heap, block, site| {
        calls.push((block, site));
        match block {
            N3 => heap.set_word(N2, N4, 0),
            N2 => heap.set_word(TREE + 4, HEADER2, 0),
            HEADER2 => {
                assert_eq!(heap.word(HEADER2, 0), HEADER2);
                assert_eq!(heap.word(HEADER2 + 4, 0), NIL);
                assert_eq!(heap.word(HEADER2 + 8, 0), HEADER2);
                heap.set_word(COUNT, 1, 0);
                heap.set_word(NIL_SLOT, NIL2, 0);
            }
            NIL2 => {
                assert_eq!(heap.word(COUNT, 0), 0);
                assert_eq!(heap.word(NIL_SLOT, 0), 0);
            }
            _ => {}
        }
        heap.blocks.remove(&block).unwrap();
        Ok::<_, ()>(0xabcd_0000 | site)
    });
    assert_eq!(result, Ok(0xabcd_0000 | 0x369ec));
    assert_eq!(
        calls,
        [
            (N3, 0x37162),
            (N2, 0x37162),
            (N4, 0x37162),
            (HEADER2, 0x369c1),
            (NIL2, 0x369ec)
        ]
    );
    assert_eq!(heap.word(TREE + 4, 0), 0);
    assert_eq!(heap.word(TREE + 0xc, 0), 0);
    assert!(heap.mapped(N1));
    assert!(heap.mapped(HEADER));
}

#[test]
fn zero_count_with_nonempty_header_advances_both_iterators() {
    let mut heap = fixture(0);
    let mut calls = Vec::new();
    let result = destroy_tree_36950(&mut heap, IMAGE, TREE, SP, |heap, block, site| {
        calls.push((block, site, heap.word(TREE + 0xc, 0)));
        heap.blocks.remove(&block).unwrap();
        Ok::<_, ()>(0x1234)
    });
    assert_eq!(result, Ok(0x1234));
    assert_eq!(
        calls,
        [
            (N1, 0x3711e, 0),
            (N2, 0x3711e, u32::MAX),
            (N3, 0x3711e, u32::MAX - 1),
            (HEADER, 0x369c1, u32::MAX - 2),
            (NIL, 0x369ec, 0)
        ]
    );
    for slot in [SP - 8, SP - 4, SP - 28] {
        assert_eq!(heap.word(slot, 0), HEADER);
    }
    assert_eq!(heap.word(COUNT, 0), 0);
    assert_eq!(heap.word(NIL_SLOT, 0), 0);
}

#[test]
fn caller_uses_its_next_slot_after_erase_returns() {
    let mut heap = fixture(0);
    let mut calls = Vec::new();
    assert_eq!(
        destroy_tree_36950(&mut heap, IMAGE, TREE, SP, |heap, block, site| {
            calls.push((block, site));
            if block == N1 {
                assert_eq!(heap.word(SP - 8, 0), N2);
                assert_eq!(heap.word(SP - 28, 0), N2);
                heap.set_word(SP - 8, HEADER, 0);
                heap.set_word(SP - 28, 0xdead_beef, 0);
            }
            heap.blocks.remove(&block).unwrap();
            Ok::<_, ()>(7)
        }),
        Ok(7)
    );
    assert_eq!(calls, [(N1, 0x3711e), (HEADER, 0x369c1), (NIL, 0x369ec)]);
    assert_eq!(heap.word(SP - 4, 0), 0xdead_beef);
    assert_eq!(heap.word(SP - 8, 0), HEADER);
    assert!(heap.mapped(N2) && heap.mapped(N3));
}

#[test]
fn shared_count_wraps_and_a_null_head_is_not_freed() {
    for (count, head, expected) in [(0, NIL, u32::MAX), (1, 0, 0)] {
        let mut heap = fixture(0);
        heap.set_word(HEADER, HEADER, 0);
        heap.set_word(COUNT, count, 0);
        heap.set_word(NIL_SLOT, head, 0);
        let mut calls = Vec::new();
        assert_eq!(
            destroy_tree_36950(&mut heap, IMAGE, TREE, SP, |heap, block, site| {
                calls.push((block, site));
                heap.blocks.remove(&block).unwrap();
                Ok::<_, ()>(0x1234)
            }),
            Ok(expected)
        );
        assert_eq!(calls, [(HEADER, 0x369c1)]);
        assert_eq!(heap.word(COUNT, 0), expected);
        assert_eq!(heap.word(NIL_SLOT, 0), head);
    }
}

#[test]
fn errors_keep_the_stores_before_the_failed_delete() {
    let mut heap = fixture(3);
    assert_eq!(
        destroy_tree_36950(&mut heap, IMAGE, TREE, SP, |_, block, site| {
            assert_eq!((block, site), (N3, 0x37162));
            Err(23)
        }),
        Err(BuildingReleaseError::Call {
            site: 0x37162,
            error: 23
        })
    );
    assert_eq!(heap.word(TREE + 4, 0), HEADER);
    assert_eq!(heap.word(TREE + 0xc, 0), 3);
    assert_eq!(heap.word(COUNT, 0), 1);

    let mut heap = fixture(0);
    heap.set_word(HEADER, HEADER, 0);
    assert_eq!(
        destroy_tree_36950(&mut heap, IMAGE, TREE, SP, |heap, block, site| {
            if site == 0x369ec {
                assert_eq!(block, NIL);
                assert_eq!(heap.word(NIL_SLOT, 0), 0);
                Err(24)
            } else {
                Ok(0)
            }
        }),
        Err(BuildingReleaseError::Call {
            site: 0x369ec,
            error: 24
        })
    );
    assert_eq!(heap.word(TREE + 4, 0), 0);
    assert_eq!(heap.word(COUNT, 0), 0);
}

struct Memory {
    next: u32,
    deleted: Vec<u32>,
}

impl BuildingMemory for Memory {
    type Error = ();

    fn allocate(&mut self, heap: &mut Heap, size: u32, _: u32) -> Result<u32, ()> {
        let block = 0x200000 + self.next * 0x1000;
        self.next += 1;
        assert!(heap
            .blocks
            .insert(block, vec![0xbaad_f00d; (size / 4) as usize])
            .is_none());
        Ok(block)
    }

    fn delete(&mut self, heap: &mut Heap, block: u32, _: u32) {
        self.deleted.push(block);
        if block != 0 {
            heap.blocks.remove(&block).expect("live allocation");
        }
    }
}

#[test]
fn constructed_trees_release_the_same_image_head_and_count() {
    const OWNER1: u32 = 0x10000;
    const OWNER2: u32 = 0x11000;
    let mut heap = Heap::default();
    heap.blocks.insert(COUNT, vec![0, 0]);
    heap.blocks.insert(OWNER1, vec![0xcccc_cccc; 0x118 / 4]);
    heap.blocks.insert(OWNER2, vec![0xcccc_cccc; 0x118 / 4]);
    heap.blocks.insert(SP - 0x40, vec![0; 0x50 / 4]);
    let mut memory = Memory {
        next: 0,
        deleted: Vec::new(),
    };
    construct_prefix_324d0(&mut heap, &mut memory, OWNER1, IMAGE, 0, 0).unwrap();
    let head = heap.word(NIL_SLOT, 0);
    assert_eq!(heap.word(COUNT, 0), 1);
    construct_prefix_324d0(&mut heap, &mut memory, OWNER2, IMAGE, 0, 0).unwrap();
    assert_eq!(heap.word(COUNT, 0), 2);
    assert_eq!(heap.word(NIL_SLOT, 0), head);
    for owner in [OWNER1, OWNER2] {
        let list = heap.word(owner + 0x108, 0);
        assert_eq!(heap.word(list + 4, 0), head);
    }
    let list1 = heap.word(OWNER1 + 0x108, 0);
    let list2 = heap.word(OWNER2 + 0x108, 0);
    let mut free = |heap: &mut Heap, block, site| {
        if site == 0x369ec {
            assert_eq!(heap.word(NIL_SLOT, 0), 0);
            assert_eq!(heap.word(COUNT, 0), 0);
        }
        memory.delete(heap, block, site);
        Ok::<_, ()>(0x1234)
    };
    assert_eq!(
        destroy_tree_36950(&mut heap, IMAGE, OWNER1 + 0x104, SP, &mut free),
        Ok(1)
    );
    assert_eq!(heap.word(COUNT, 0), 1);
    assert_eq!(heap.word(NIL_SLOT, 0), head);
    assert!(heap.mapped(head));
    assert_eq!(
        destroy_tree_36950(&mut heap, IMAGE, OWNER2 + 0x104, SP, &mut free),
        Ok(0x1234)
    );
    assert_eq!(heap.word(COUNT, 0), 0);
    assert_eq!(heap.word(NIL_SLOT, 0), 0);
    assert!(!heap.mapped(head));
    assert_eq!(
        &memory.deleted[memory.deleted.len() - 3..],
        &[list1, list2, head]
    );
}
