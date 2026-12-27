use super::*;

const IMAGE: u32 = 0x1000_0000;
const NIL: u32 = 0x20000;
const HEADER: u32 = 0x30000;
const N1: u32 = 0x40000;
const N2: u32 = 0x50000;
const N3: u32 = 0x60000;
const N4: u32 = 0x70000;
const EXTRA: u32 = 0x80000;
const ITER: u32 = 0x90000;
const NIL_SLOT: u32 = IMAGE + 0x72698;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(NIL_SLOT, vec![NIL]);
    for (address, words) in [
        (NIL, vec![NIL, NIL, NIL]),
        (HEADER, vec![N1, N2, N3]),
        (N1, vec![NIL, N2, NIL]),
        (N2, vec![N1, HEADER, N3]),
        (N3, vec![N4, N2, NIL]),
        (N4, vec![NIL, N3, NIL]),
        (EXTRA, vec![NIL, N2, NIL]),
        (ITER, vec![N1]),
    ] {
        heap.blocks.insert(address, words);
    }
    heap
}

#[test]
fn advance_descends_and_ascends_using_the_live_iterator() {
    let mut heap = fixture();
    for (expected_eax, expected_iterator) in [(N2, N2), (NIL, N4), (N3, N3), (HEADER, HEADER)] {
        assert_eq!(
            advance_tree_37180::<()>(&mut heap, IMAGE, ITER),
            Ok(expected_eax)
        );
        assert_eq!(heap.word(ITER, 0), expected_iterator);
    }
}

#[test]
fn advance_can_leave_the_iterator_unchanged_or_partly_updated_on_fault() {
    let mut heap = fixture();
    heap.set_word(ITER, N1, 0);
    heap.set_word(N1 + 4, NIL, 0);
    assert_eq!(advance_tree_37180::<()>(&mut heap, IMAGE, ITER), Ok(NIL));
    assert_eq!(heap.word(ITER, 0), N1);

    let mut heap = fixture();
    heap.set_word(ITER, N3, 0);
    heap.set_word(N2 + 4, 0xdead_0000, 0);
    assert_eq!(
        advance_tree_37180::<()>(&mut heap, IMAGE, ITER),
        Err(BuildingReleaseError::Access {
            site: 0x371b3,
            address: 0xdead_0008
        })
    );
    assert_eq!(heap.word(ITER, 0), N2);
}

#[test]
fn release_removes_the_right_subtree_then_the_left_chain() {
    let mut heap = fixture();
    let mut expected = heap.clone();
    for node in [N1, N2, N3, N4] {
        expected.blocks.remove(&node).unwrap();
    }
    let mut calls = Vec::new();
    let eax = release_tree_37140(&mut heap, IMAGE, N2, &mut |heap, node, site| {
        calls.push((node, site));
        heap.blocks.remove(&node).unwrap();
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(eax, NIL);
    assert_eq!(
        calls,
        [(N3, 0x37162), (N4, 0x37162), (N2, 0x37162), (N1, 0x37162)]
    );
    assert_eq!(heap, expected);
}

#[test]
fn release_rereads_left_and_nil_after_callbacks() {
    const NEW_NIL: u32 = 0xa0000;
    let mut heap = fixture();
    heap.blocks.insert(NEW_NIL, vec![NEW_NIL; 3]);
    heap.set_word(EXTRA, NEW_NIL, 0);
    heap.set_word(EXTRA + 8, NEW_NIL, 0);
    let mut calls = Vec::new();
    let eax = release_tree_37140(&mut heap, IMAGE, N2, &mut |heap, node, _| {
        calls.push(node);
        if node == N3 {
            heap.set_word(N2, EXTRA, 0);
        }
        if node == N2 {
            heap.set_word(NIL_SLOT, NEW_NIL, 0);
        }
        heap.blocks.remove(&node).unwrap();
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(calls, [N3, N4, N2, EXTRA]);
    assert_eq!(eax, NEW_NIL);
    assert!(heap.mapped(N1));
}

#[test]
fn faults_preserve_sites_and_do_not_free_past_the_error() {
    let mut heap = fixture();
    assert_eq!(
        release_tree_37140(&mut heap, IMAGE, NIL, &mut |_, _, _| -> Result<(), ()> {
            panic!("nil must not be freed")
        }),
        Ok(NIL)
    );
    assert_eq!(
        release_tree_37140(&mut heap, IMAGE, 0, &mut |_, _, _| Ok::<_, ()>(())),
        Err(BuildingReleaseError::Access {
            site: 0x37154,
            address: 8
        })
    );
    let mut calls = Vec::new();
    assert_eq!(
        release_tree_37140(&mut heap, IMAGE, N2, &mut |_, node, _| {
            calls.push(node);
            Err(17)
        }),
        Err(BuildingReleaseError::Call {
            site: 0x37162,
            error: 17
        })
    );
    assert_eq!(calls, [N3]);
    assert_eq!(
        release_tree_37140(&mut heap, IMAGE, N3, &mut |heap, _, _| {
            heap.blocks.remove(&NIL_SLOT).unwrap();
            Ok::<_, ()>(())
        }),
        Err(BuildingReleaseError::Access {
            site: 0x37167,
            address: NIL_SLOT
        })
    );

    let mut heap = Heap::default();
    assert_eq!(
        advance_tree_37180::<()>(&mut heap, IMAGE, 0),
        Err(BuildingReleaseError::Access {
            site: 0x37180,
            address: 0
        })
    );
    heap.blocks.insert(ITER, vec![N1]);
    assert_eq!(
        advance_tree_37180::<()>(&mut heap, IMAGE, ITER),
        Err(BuildingReleaseError::Access {
            site: 0x37183,
            address: NIL_SLOT
        })
    );
}
