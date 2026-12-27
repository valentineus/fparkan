use super::*;

const BUILDING: u32 = 0x10000;
const SECONDARY: u32 = 0x20000;
const TABLE: u32 = 0x30000;
const IMAGE: u32 = 0x1000_0000;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BUILDING, vec![0xaaaa_aaaa; 0x118 / 4]);
    heap.blocks.insert(SECONDARY, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0x1111, 0x1000_1300]);
    heap.set_word(BUILDING + 0x34, SECONDARY, 0);
    heap
}

#[test]
fn installs_tables_before_dispatching_the_stored_secondary() {
    let mut heap = fixture();
    let eax = release_building_agent_33280(
        &mut heap,
        BUILDING,
        IMAGE,
        |heap, receiver, table, method| {
            assert_eq!((receiver, table, method), (SECONDARY, TABLE, 0x1000_1300));
            for (offset, rva) in [
                (0, 0x6551c),
                (4, 0x654fc),
                (8, 0x654f4),
                (0xc, 0x654ac),
                (0x10, 0x6546c),
            ] {
                assert_eq!(heap.word(BUILDING + offset, 0), IMAGE + rva);
            }
            assert_eq!(heap.word(BUILDING + 0x34, 0), SECONDARY);
            heap.set_word(BUILDING + 0x44, 0x1234, 0);
            Ok::<_, ()>(0x5678)
        },
    )
    .unwrap();
    assert_eq!(eax, 0x5678);
    assert_eq!(heap.word(BUILDING + 0x44, 0), 0x1234);
}

#[test]
fn dispatch_errors_preserve_the_stores_and_call_site() {
    let mut heap = fixture();
    let result = release_building_agent_33280(&mut heap, BUILDING, IMAGE, |_, _, _, _| Err(17));
    assert_eq!(
        result,
        Err(BuildingReleaseError::Call {
            site: 0x332cd,
            error: 17
        })
    );
    assert_eq!(heap.word(BUILDING + 0x10, 0), IMAGE + 0x6546c);
    assert_eq!(heap.word(BUILDING + 0x34, 0), SECONDARY);
}

#[test]
fn faults_at_the_first_missing_word_after_completed_stores() {
    let mut heap = fixture();
    heap.set_word(BUILDING + 0x34, 0, 0);
    let result = release_building_agent_33280(
        &mut heap,
        BUILDING,
        IMAGE,
        |_, _, _, _| -> Result<u32, ()> { panic!("null secondary must fault before dispatch") },
    );
    assert_eq!(
        result,
        Err(BuildingReleaseError::Access {
            site: 0x332cb,
            address: 0
        })
    );
    assert_eq!(heap.word(BUILDING, 0), IMAGE + 0x6551c);

    let mut heap = fixture();
    heap.set_word(SECONDARY, 0, 0);
    let result = release_building_agent_33280(
        &mut heap,
        BUILDING,
        IMAGE,
        |_, _, _, _| -> Result<u32, ()> { panic!("null table must fault before dispatch") },
    );
    assert_eq!(
        result,
        Err(BuildingReleaseError::Access {
            site: 0x332cd,
            address: 4
        })
    );

    let mut short = Heap::default();
    short.blocks.insert(BUILDING, vec![0; 2]);
    let result = release_building_agent_33280(
        &mut short,
        BUILDING,
        IMAGE,
        |_, _, _, _| -> Result<u32, ()> { panic!("incomplete building must fault") },
    );
    assert_eq!(
        result,
        Err(BuildingReleaseError::Access {
            site: 0x332ab,
            address: BUILDING + 8
        })
    );
    assert_eq!(short.word(BUILDING, 0), IMAGE + 0x6551c);
    assert_eq!(short.word(BUILDING + 4, 0), IMAGE + 0x654fc);
}

const FIRST: u32 = 0x40000;
const SECOND: u32 = 0x50000;
const THIRD: u32 = 0x60000;
const FOURTH: u32 = 0x70000;

fn array_fixture(first_count: u32, second_count: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BUILDING, vec![0; 0x118 / 4]);
    heap.blocks.insert(FIRST, vec![0, 0xa001, 0, 0xa002]);
    heap.blocks.insert(SECOND, vec![0, 0xb001, 0, 0xb002]);
    heap.blocks.insert(
        THIRD,
        vec![0, 0xc001, 0xc002, 0xc003, 0, 0xc004, 0xc005, 0xc006],
    );
    heap.blocks.insert(
        FOURTH,
        vec![0, 0xd001, 0xd002, 0xd003, 0, 0xd004, 0xd005, 0xd006],
    );
    for (offset, value) in [
        (0x44, first_count),
        (0x48, second_count),
        (0x4c, FIRST),
        (0x54, SECOND),
        (0x50, THIRD),
        (0x58, FOURTH),
    ] {
        heap.set_word(BUILDING + offset, value, 0);
    }
    heap
}

#[test]
fn releases_entries_then_roots_in_native_order() {
    const CHILDREN: [u32; 16] = [
        0x80000, 0x80010, 0x80020, 0x80030, 0x80040, 0x80050, 0x80060, 0x80070, 0x80080, 0x80090,
        0x800a0, 0x800b0, 0x800c0, 0x800d0, 0x800e0, 0,
    ];
    const GUARD: u32 = 0x90000;
    let mut heap = array_fixture(2, 2);
    let entries = [
        FIRST + 4,
        SECOND + 4,
        FIRST + 12,
        SECOND + 12,
        THIRD + 4,
        THIRD + 8,
        THIRD + 12,
        FOURTH + 4,
        FOURTH + 8,
        FOURTH + 12,
        THIRD + 20,
        THIRD + 24,
        THIRD + 28,
        FOURTH + 20,
        FOURTH + 24,
        FOURTH + 28,
    ];
    for (slot, child) in entries.into_iter().zip(CHILDREN) {
        heap.set_word(slot, child, 0);
        if child != 0 {
            heap.blocks.insert(child, vec![child ^ 0x5555_5555]);
        }
    }
    heap.blocks.insert(GUARD, vec![0xfeed_beef]);
    let mut expected = heap.clone();
    for address in CHILDREN.into_iter().chain([FIRST, SECOND, THIRD, FOURTH]) {
        if address != 0 {
            assert!(expected.blocks.remove(&address).is_some());
        }
    }
    let mut calls = Vec::new();
    release_building_arrays_332d0(&mut heap, BUILDING, |heap, address, site| {
        calls.push((site, address));
        if address != 0 {
            assert!(heap.blocks.remove(&address).is_some());
        }
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(heap, expected);
    assert_eq!(heap.word(BUILDING + 0x4c, 0), FIRST);
    assert_eq!(heap.word(BUILDING + 0x58, 0), FOURTH);
    assert_eq!(heap.word(GUARD, 0), 0xfeed_beef);
    assert_eq!(
        calls,
        [
            (0x332e5, CHILDREN[0]),
            (0x332f2, CHILDREN[1]),
            (0x332e5, CHILDREN[2]),
            (0x332f2, CHILDREN[3]),
            (0x33306, FIRST),
            (0x3330f, SECOND),
            (0x3332f, CHILDREN[4]),
            (0x3333c, CHILDREN[5]),
            (0x33349, CHILDREN[6]),
            (0x33356, CHILDREN[7]),
            (0x33363, CHILDREN[8]),
            (0x33370, CHILDREN[9]),
            (0x3332f, CHILDREN[10]),
            (0x3333c, CHILDREN[11]),
            (0x33349, CHILDREN[12]),
            (0x33356, CHILDREN[13]),
            (0x33363, CHILDREN[14]),
            (0x33370, CHILDREN[15]),
            (0x33387, THIRD),
            (0x33390, FOURTH),
        ]
    );
}

#[test]
fn zero_skips_roots_and_negative_counts_release_only_roots() {
    for (a, b, expected) in [
        (0, 0, vec![]),
        (u32::MAX, 0, vec![(0x33306, 0), (0x3330f, 0)]),
        (0, 0x8000_0000, vec![(0x33387, 0), (0x33390, 0)]),
        (
            u32::MAX,
            u32::MAX,
            vec![(0x33306, 0), (0x3330f, 0), (0x33387, 0), (0x33390, 0)],
        ),
    ] {
        let mut heap = array_fixture(a, b);
        for offset in [0x4c, 0x54, 0x50, 0x58] {
            heap.set_word(BUILDING + offset, 0, 0);
        }
        let mut calls = Vec::new();
        release_building_arrays_332d0(&mut heap, BUILDING, |_, address, site| {
            calls.push((site, address));
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(calls, expected);
    }
}

#[test]
fn each_base_and_count_is_reread_after_the_previous_free() {
    const B2: u32 = 0x80000;
    const C2: u32 = 0x90000;
    const C3: u32 = 0xa0000;
    const D2: u32 = 0xb0000;
    const D3: u32 = 0xc0000;
    let mut heap = array_fixture(2, 2);
    heap.blocks.insert(B2, vec![0, 0xb101]);
    heap.blocks.insert(C2, vec![0, 0xc101]);
    heap.blocks.insert(C3, vec![0, 0, 0xc202, 0xc203]);
    heap.blocks.insert(D2, vec![0, 0xd101]);
    heap.blocks.insert(D3, vec![0, 0, 0xd202, 0xd203]);
    let mut calls = Vec::new();
    release_building_arrays_332d0(&mut heap, BUILDING, |heap, address, site| {
        calls.push((site, address));
        match site {
            0x332e5 => heap.set_word(BUILDING + 0x54, B2, 0),
            0x332f2 => heap.set_word(BUILDING + 0x44, 1, 0),
            0x33306 => heap.set_word(BUILDING + 0x54, 0, 0),
            0x3330f => heap.set_word(BUILDING + 0x50, C2, 0),
            0x3332f => heap.set_word(BUILDING + 0x50, C3, 0),
            0x33349 => heap.set_word(BUILDING + 0x58, D2, 0),
            0x33356 => heap.set_word(BUILDING + 0x58, D3, 0),
            0x33370 => heap.set_word(BUILDING + 0x48, 1, 0),
            0x33387 => heap.set_word(BUILDING + 0x58, 0, 0),
            _ => {}
        }
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(
        calls,
        [
            (0x332e5, 0xa001),
            (0x332f2, 0xb101),
            (0x33306, FIRST),
            (0x3330f, 0),
            (0x3332f, 0xc101),
            (0x3333c, 0xc202),
            (0x33349, 0xc203),
            (0x33356, 0xd101),
            (0x33363, 0xd202),
            (0x33370, 0xd203),
            (0x33387, C3),
            (0x33390, 0),
        ]
    );
}

#[test]
fn counts_can_grow_after_a_row_is_released() {
    let mut heap = array_fixture(1, 1);
    let mut calls = Vec::new();
    release_building_arrays_332d0(&mut heap, BUILDING, |heap, address, site| {
        calls.push((site, address));
        if site == 0x332f2 && address == 0xb001 {
            heap.set_word(BUILDING + 0x44, 2, 0);
        }
        if site == 0x33370 && address == 0xd003 {
            heap.set_word(BUILDING + 0x48, 2, 0);
        }
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(calls.len(), 20);
    assert_eq!(&calls[2..4], &[(0x332e5, 0xa002), (0x332f2, 0xb002)]);
    assert_eq!(
        &calls[12..18],
        &[
            (0x3332f, 0xc004),
            (0x3333c, 0xc005),
            (0x33349, 0xc006),
            (0x33356, 0xd004),
            (0x33363, 0xd005),
            (0x33370, 0xd006),
        ]
    );
}

#[test]
fn free_failure_and_invalid_entries_stop_at_the_current_site() {
    let mut heap = array_fixture(1, 1);
    let mut calls = Vec::new();
    let result = release_building_arrays_332d0(&mut heap, BUILDING, |_, address, site| {
        calls.push((site, address));
        if site == 0x3333c {
            Err(19)
        } else {
            Ok(())
        }
    });
    assert_eq!(
        result,
        Err(BuildingReleaseError::Call {
            site: 0x3333c,
            error: 19
        })
    );
    assert_eq!(calls.last(), Some(&(0x3333c, 0xc002)));

    let mut heap = array_fixture(1, 1);
    heap.set_word(BUILDING + 0x4c, 0, 0);
    let result = release_building_arrays_332d0(&mut heap, BUILDING, |_, _, _| -> Result<(), ()> {
        panic!("invalid entry must fault before free")
    });
    assert_eq!(
        result,
        Err(BuildingReleaseError::Access {
            site: 0x332e0,
            address: 4
        })
    );
}

#[test]
fn array_cleanup_reads_state_after_the_agent_callback() {
    let mut heap = array_fixture(0, 0);
    heap.blocks.insert(SECONDARY, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0x1111, 0x1000_1300]);
    heap.set_word(BUILDING + 0x34, SECONDARY, 0);
    release_building_agent_33280(&mut heap, BUILDING, IMAGE, |heap, _, _, _| {
        heap.set_word(BUILDING + 0x44, 1, 0);
        Ok::<_, ()>(0)
    })
    .unwrap();
    let mut calls = Vec::new();
    release_building_arrays_332d0(&mut heap, BUILDING, |_, address, site| {
        calls.push((site, address));
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(
        calls,
        [
            (0x332e5, 0xa001),
            (0x332f2, 0xb001),
            (0x33306, FIRST),
            (0x3330f, SECOND),
        ]
    );
}

const IFACE1: u32 = 0x110000;
const IFACE2: u32 = 0x120000;
const IFACE3: u32 = 0x130000;
const VT1: u32 = 0x140000;
const VT2: u32 = 0x150000;
const VT3: u32 = 0x160000;

fn resource_fixture() -> Heap {
    let mut heap = array_fixture(0, 0);
    for (offset, value) in [(0xa4, 0), (0xa8, 0x170000), (0xc4, IFACE1), (0xc0, IFACE2)] {
        heap.set_word(BUILDING + offset, value, 0);
    }
    for (interface, table, method) in [
        (IFACE1, VT1, 0x1111),
        (IFACE2, VT2, 0x2222),
        (IFACE3, VT3, 0x3333),
    ] {
        heap.blocks.insert(interface, vec![table]);
        heap.blocks.insert(table, vec![0, method]);
    }
    heap.blocks.insert(0x170000, vec![0xabcdef]);
    heap
}

#[test]
fn resources_follow_arrays_and_reread_the_second_interface() {
    use std::cell::RefCell;

    let mut heap = resource_fixture();
    heap.set_word(BUILDING + 0x44, u32::MAX, 0);
    heap.set_word(BUILDING + 0xc4, IFACE2, 0);
    let calls = RefCell::new(Vec::new());
    release_building_arrays_332d0(&mut heap, BUILDING, |heap, address, site| {
        calls.borrow_mut().push((site, address, 0));
        if site == 0x3330f {
            heap.set_word(BUILDING + 0xa4, 0x180000, 0);
        }
        Ok::<_, ()>(())
    })
    .unwrap();
    let eax = release_building_resources_33399(
        &mut heap,
        BUILDING,
        |heap, address, site| {
            calls.borrow_mut().push((site, address, 0));
            if site == 0x333a0 {
                heap.set_word(BUILDING + 0xa8, 0, 0);
                heap.set_word(BUILDING + 0xc4, IFACE1, 0);
            }
            Ok::<_, ()>(())
        },
        |heap, receiver, table, method| {
            calls.borrow_mut().push((receiver, table, method));
            if receiver == IFACE1 {
                heap.set_word(BUILDING + 0xc0, IFACE3, 0);
                heap.set_word(IFACE3, VT2, 0);
                Ok(0xaaaa)
            } else {
                Ok(0xbbbb)
            }
        },
    )
    .unwrap();
    assert_eq!(eax, 0xbbbb);
    assert_eq!(
        *calls.borrow(),
        [
            (0x33306, FIRST, 0),
            (0x3330f, SECOND, 0),
            (0x333a0, 0x180000, 0),
            (0x333ac, 0, 0),
            (IFACE1, VT1, 0x1111),
            (IFACE3, VT2, 0x2222),
        ]
    );
}

#[test]
fn resource_failures_stop_at_the_current_call_or_read() {
    for site in [0x333a0, 0x333ac] {
        let mut heap = resource_fixture();
        let result = release_building_resources_33399(
            &mut heap,
            BUILDING,
            |_, _, at| {
                if at == site {
                    Err(9)
                } else {
                    Ok(())
                }
            },
            |_, _, _, _| -> Result<u32, i32> { panic!("release after failed free") },
        );
        assert_eq!(result, Err(BuildingReleaseError::Call { site, error: 9 }));
    }
    for (offset, site) in [(0xc4, 0x333ba), (0xc0, 0x333c5)] {
        let mut heap = resource_fixture();
        heap.set_word(BUILDING + offset, 0, 0);
        let mut count = 0;
        let result = release_building_resources_33399(
            &mut heap,
            BUILDING,
            |_, _, _| Ok::<_, ()>(()),
            |_, _, _, _| {
                count += 1;
                Ok(77)
            },
        );
        assert_eq!(
            result,
            Err(BuildingReleaseError::Access { site, address: 0 })
        );
        assert_eq!(count, if offset == 0xc4 { 0 } else { 1 });
    }
    for (receiver, site) in [(IFACE1, 0x333bc), (IFACE2, 0x333c7)] {
        let mut heap = resource_fixture();
        let result = release_building_resources_33399(
            &mut heap,
            BUILDING,
            |_, _, _| Ok(()),
            |_, actual, _, _| {
                if actual == receiver {
                    Err(11)
                } else {
                    Ok(77)
                }
            },
        );
        assert_eq!(result, Err(BuildingReleaseError::Call { site, error: 11 }));
    }
    let mut heap = resource_fixture();
    heap.set_word(IFACE2, 0, 0);
    let result = release_building_resources_33399(
        &mut heap,
        BUILDING,
        |_, _, _| Ok::<_, ()>(()),
        |_, _, _, _| Ok(77),
    );
    assert_eq!(
        result,
        Err(BuildingReleaseError::Access {
            site: 0x333c7,
            address: 4
        })
    );
}
