use super::*;
use std::cell::RefCell;
use std::sync::Arc;

const IMAGE: u32 = 0x1000_0000;
const BUILDING: u32 = 0x10000;
const SP: u32 = 0x50080;
const HEADER1: u32 = 0x20000;
const HEADER2: u32 = 0x21000;
const NIL: u32 = 0x22000;
const IFACE1: u32 = 0x30000;
const IFACE2: u32 = 0x31000;
const TABLE1: u32 = 0x32000;
const TABLE2: u32 = 0x33000;
const COUNT: u32 = IMAGE + 0x72694;
const NIL_SLOT: u32 = IMAGE + 0x72698;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BUILDING, vec![0xfeed_1234; 0x118 / 4]);
    heap.blocks.insert(SP - 0x80, vec![0xaaaa_aaaa; 0x90 / 4]);
    heap.blocks.insert(COUNT, vec![1, NIL]);
    for header in [HEADER1, HEADER2] {
        let mut words = vec![0xfeed_1234; 10];
        words[0] = header;
        words[1] = NIL;
        words[2] = header;
        words[8] = 0;
        heap.blocks.insert(header, words);
    }
    heap.blocks.insert(NIL, vec![0; 10]);
    heap.blocks.insert(IFACE1, vec![TABLE1]);
    heap.blocks.insert(IFACE2, vec![TABLE2]);
    heap.blocks.insert(TABLE1, vec![0, 0x1111]);
    heap.blocks.insert(TABLE2, vec![0, 0x2222]);
    heap.set_word(BUILDING + 0xa4, 0x41000, 0);
    heap.set_word(BUILDING + 0xa8, 0x42000, 0);
    heap.set_word(BUILDING + 0xc4, IFACE1, 0);
    heap.set_word(BUILDING + 0xc0, IFACE2, 0);
    heap.set_word(BUILDING + 0x108, HEADER1, 0);
    heap.set_word(BUILDING + 0x110, 0, 0);
    heap.set_word(SP - 4, 0xabcd_ef08, 0);
    heap
}

#[test]
fn second_release_changes_the_live_tree_before_state_and_call() {
    let mut heap = fixture();
    let calls = RefCell::new(Vec::new());
    let result = release_building_resources_tree_33399(
        &mut heap,
        IMAGE,
        BUILDING,
        SP,
        |heap, block, site| {
            calls.borrow_mut().push((site, block));
            match site {
                0x333a0 => {
                    assert_eq!(heap.word(SP - 0x1c, 0), 0x41000);
                    assert_eq!(heap.word(SP - 0x20, 0), IMAGE + 0x333a5);
                }
                0x333ac => {
                    assert_eq!(heap.word(SP - 0x20, 0), 0x42000);
                    assert_eq!(heap.word(SP - 0x24, 0), IMAGE + 0x333b1);
                }
                _ => {}
            }
            if site == 0x369c1 {
                assert_eq!(block, HEADER2);
                assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef07);
                assert_eq!(heap.word(SP - 0x1c, 0), IMAGE + 0x333da);
                assert_eq!(heap.word(SP - 0x24, 0), HEADER2);
            }
            if site == 0x369ec {
                assert_eq!(heap.word(COUNT, 0), 0);
                assert_eq!(heap.word(NIL_SLOT, 0), 0);
            }
            Ok::<_, ()>(0xcafe_babe)
        },
        |heap, receiver, table, method| {
            calls.borrow_mut().push((method, receiver));
            assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef08);
            assert_eq!(
                heap.word(SP - 0x1c, 0),
                IMAGE + if receiver == IFACE2 { 0x333ca } else { 0x333bf }
            );
            assert_eq!(heap.word(SP - 0x20, 0), 0x42000);
            assert_eq!(heap.word(SP - 0x24, 0), IMAGE + 0x333b1);
            if receiver == IFACE2 {
                assert_eq!((table, method), (TABLE2, 0x2222));
                heap.set_word(BUILDING + 0x108, HEADER2, 0);
                heap.set_byte(SP - 4, 0x99, 0);
            } else {
                assert_eq!((receiver, table, method), (IFACE1, TABLE1, 0x1111));
            }
            Ok(0x5555)
        },
    );
    assert_eq!(result, Ok(0xcafe_babe));
    assert_eq!(
        calls.into_inner(),
        [
            (0x333a0, 0x41000),
            (0x333ac, 0x42000),
            (0x1111, IFACE1),
            (0x2222, IFACE2),
            (0x369c1, HEADER2),
            (0x369ec, NIL)
        ]
    );
    assert_eq!(heap.word(BUILDING + 0x108, 0), 0);
    assert_eq!(heap.word(BUILDING + 0x110, 0), 0);
    assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef07);
    assert!(heap.mapped(HEADER1));
}

#[test]
fn failures_before_and_inside_the_tree_preserve_the_exception_state() {
    let mut heap = fixture();
    assert_eq!(
        release_building_resources_tree_33399(
            &mut heap,
            IMAGE,
            BUILDING,
            SP,
            |_, _, _| Ok(0),
            |_, receiver, _, _| if receiver == IFACE2 { Err(19) } else { Ok(0) },
        ),
        Err(BuildingReleaseError::Call {
            site: 0x333c7,
            error: 19
        })
    );
    assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef08);
    assert_eq!(heap.word(SP - 0x1c, 0), IMAGE + 0x333ca);

    let mut heap = fixture();
    assert_eq!(
        release_building_resources_tree_33399(
            &mut heap,
            IMAGE,
            BUILDING,
            SP,
            |heap, block, site| {
                if site == 0x369c1 {
                    assert_eq!(block, HEADER1);
                    assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef07);
                    assert_eq!(heap.word(SP - 0x1c, 0), IMAGE + 0x333da);
                    Err(23)
                } else {
                    Ok(0)
                }
            },
            |_, _, _, _| Ok(0),
        ),
        Err(BuildingReleaseError::Call {
            site: 0x369c1,
            error: 23
        })
    );
    assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef07);
    assert_eq!(heap.word(SP - 0x1c, 0), IMAGE + 0x333da);
    assert_eq!(heap.word(BUILDING + 0x108, 0), HEADER1);
    assert_eq!(heap.word(COUNT, 0), 1);
}

#[test]
fn stops_before_the_next_building_field() {
    let mut heap = fixture();
    let building = heap.blocks.remove(&BUILDING).unwrap();
    heap.blocks
        .insert(BUILDING + 0xa4, building[0xa4 / 4..=0xa8 / 4].to_vec());
    heap.blocks
        .insert(BUILDING + 0xc0, building[0xc0 / 4..=0xc4 / 4].to_vec());
    heap.blocks
        .insert(BUILDING + 0x104, building[0x104 / 4..=0x110 / 4].to_vec());
    assert!(!heap.mapped(BUILDING + 0xdc));
    assert_eq!(
        release_building_resources_tree_33399(
            &mut heap,
            IMAGE,
            BUILDING,
            SP,
            |_, _, site| match site {
                0x333a0 | 0x333ac | 0x369c1 => Ok(0),
                0x369ec => Ok(0x1234),
                _ => panic!("unexpected call {site:#x}"),
            },
            |_, _, _, _| Ok::<_, ()>(0),
        ),
        Ok(0x1234)
    );
}

#[test]
fn stack_store_faults_follow_the_state_store() {
    for have_state in [false, true] {
        let mut heap = fixture();
        let result = release_building_resources_tree_33399(
            &mut heap,
            IMAGE,
            BUILDING,
            SP,
            |_, _, _| Ok(0),
            |heap, receiver, _, _| {
                if receiver == IFACE2 {
                    heap.blocks.remove(&(SP - 0x80));
                    if have_state {
                        heap.blocks.insert(SP - 4, vec![0xabcd_ef08]);
                    }
                }
                Ok::<_, ()>(0)
            },
        );
        assert_eq!(
            result,
            Err(BuildingReleaseError::Access {
                site: if have_state { 0x333d5 } else { 0x333d0 },
                address: if have_state { SP - 0x1c } else { SP - 4 },
            })
        );
        if have_state {
            assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef07);
        }
    }
}

fn protect_word(heap: &mut Heap, address: u32) {
    let word = heap.blocks.remove(&address).unwrap();
    assert_eq!(word.len(), 1);
    heap.views.insert(address, Arc::from(word[0].to_le_bytes()));
}

#[test]
fn each_push_and_call_faults_before_its_callback() {
    for (site, offset, expected_calls) in [
        (0x3339f, 0x1c, 0),
        (0x333a0, 0x20, 0),
        (0x333ab, 0x20, 1),
        (0x333ac, 0x24, 1),
        (0x333bc, 0x1c, 2),
        (0x333c7, 0x1c, 3),
    ] {
        let mut heap = fixture();
        heap.blocks.remove(&(SP - 0x80));
        for delta in [0x1c, 0x20, 0x24, 4] {
            heap.blocks.insert(SP - delta, vec![0xaaaa_aaaa]);
        }
        heap.set_word(SP - 4, 0xabcd_ef08, 0);
        let initial_fault = matches!(site, 0x3339f | 0x333a0 | 0x333ac);
        if initial_fault {
            protect_word(&mut heap, SP - offset);
        }
        let calls = RefCell::new(Vec::new());
        let result = release_building_resources_tree_33399(
            &mut heap,
            IMAGE,
            BUILDING,
            SP,
            |heap, _, at| {
                calls.borrow_mut().push(at);
                if (site == 0x333ab && at == 0x333a0) || (site == 0x333bc && at == 0x333ac) {
                    protect_word(heap, SP - offset);
                }
                Ok(0)
            },
            |heap, receiver, _, _| {
                calls
                    .borrow_mut()
                    .push(if receiver == IFACE1 { 0x333bc } else { 0x333c7 });
                if site == 0x333c7 && receiver == IFACE1 {
                    protect_word(heap, SP - offset);
                }
                Ok::<_, ()>(0)
            },
        );
        assert_eq!(
            result,
            Err(BuildingReleaseError::Access {
                site,
                address: SP - offset,
            }),
            "site {site:#x}"
        );
        assert_eq!(calls.borrow().len(), expected_calls, "site {site:#x}");
        assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef08);
    }
}

#[test]
fn resource_callback_errors_leave_the_old_state() {
    for fail in [0x333a0, 0x333ac, 0x333bc, 0x333c7] {
        let mut heap = fixture();
        let result = release_building_resources_tree_33399(
            &mut heap,
            IMAGE,
            BUILDING,
            SP,
            |_, _, site| if site == fail { Err(31) } else { Ok(0) },
            |_, receiver, _, _| {
                let site = if receiver == IFACE1 { 0x333bc } else { 0x333c7 };
                if site == fail {
                    Err(31)
                } else {
                    Ok(0)
                }
            },
        );
        assert_eq!(
            result,
            Err(BuildingReleaseError::Call {
                site: fail,
                error: 31
            })
        );
        assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef08);
        assert_eq!(heap.word(BUILDING + 0x108, 0), HEADER1);
    }
}
