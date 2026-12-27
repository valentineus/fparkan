use super::*;
use std::cell::RefCell;
use std::sync::Arc;

const IMAGE: u32 = 0x1000_0000;
const BUILDING: u32 = 0x10000;
const SP: u32 = 0x50080;
const FIELDS: [(u32, u32, u32, u32, u32); 8] = [
    (0xdc, 0x333da, 0x333e4, 0x333e5, 0x333ea),
    (0xd0, 0x333ed, 0x333f7, 0x333f8, 0x333fd),
    (0x98, 0x33400, 0x3340a, 0x3340b, 0x33410),
    (0x8c, 0x33413, 0x3341d, 0x3341e, 0x33423),
    (0x80, 0x33426, 0x33430, 0x33431, 0x33436),
    (0x74, 0x33439, 0x33440, 0x33441, 0x33446),
    (0x68, 0x33449, 0x33450, 0x33451, 0x33456),
    (0x5c, 0x33459, 0x33460, 0x33461, 0x33466),
];

fn allocation(index: usize) -> u32 {
    0x200000 + index as u32 * 0x1000
}

fn fixture(mask: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BUILDING, vec![0; 0x118 / 4]);
    heap.blocks.insert(SP - 0x80, vec![0xaaaa_aaaa; 0x90 / 4]);
    heap.set_word(SP - 4, 0xabcd_ef07, 0);
    for (index, &(offset, _, _, _, _)) in FIELDS.iter().enumerate() {
        if mask & (1 << index) != 0 {
            heap.set_word(BUILDING + offset, allocation(index), 0);
        }
    }
    heap
}

fn returned(site: u32) -> u32 {
    0xf000_0000 | site
}

#[test]
fn all_optional_release_combinations_preserve_registers_and_stack() {
    for mask in 0..=255 {
        let mut heap = fixture(mask);
        let mut expected = heap.clone();
        let mut expected_eax = 0x1234_5678;
        let mut expected_calls = Vec::new();
        for (index, &(_, _, _, call, ret)) in FIELDS.iter().enumerate() {
            let present = mask & (1 << index) != 0;
            if index < 7 {
                expected_eax = if present { allocation(index) } else { 0 };
            }
            if present {
                expected_calls.push((allocation(index), call));
                expected.set_word(SP - 0x1c, allocation(index), 0);
                expected.set_word(SP - 0x20, IMAGE + ret, 0);
                expected_eax = returned(call);
            }
        }
        let mut calls = Vec::new();
        let registers = continue_building_allocations_333da(
            &mut heap,
            IMAGE,
            BUILDING,
            SP,
            0x1234_5678,
            |heap, block, site| {
                calls.push((block, site));
                let ret = FIELDS.iter().find(|field| field.3 == site).unwrap().4;
                assert_eq!(heap.word(SP - 0x1c, 0), block);
                assert_eq!(heap.word(SP - 0x20, 0), IMAGE + ret);
                assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef07);
                Ok::<_, ()>(returned(site))
            },
        )
        .unwrap();
        assert_eq!(calls, expected_calls, "mask {mask:#x}");
        assert_eq!(
            registers,
            BuildingTailRegisters {
                eax: expected_eax,
                esi: if mask & 0x80 != 0 { allocation(7) } else { 0 },
            },
            "mask {mask:#x}"
        );
        assert_eq!(heap, expected, "mask {mask:#x}");
    }
}

#[test]
fn callbacks_change_later_fields_and_preserve_the_final_esi() {
    let mut heap = fixture(1);
    let mut calls = Vec::new();
    let registers = continue_building_allocations_333da(
        &mut heap,
        IMAGE,
        BUILDING,
        SP,
        77,
        |heap, block, site| {
            calls.push((block, site));
            match site {
                0x333e5 => {
                    heap.set_word(BUILDING + 0xd0, 0x222, 0);
                    heap.set_word(BUILDING + 0x68, 0x666, 0);
                    heap.set_word(BUILDING + 0x5c, 0x888, 0);
                }
                0x333f8 => {
                    heap.set_word(BUILDING + 0x98, 0x333, 0);
                    heap.set_word(BUILDING + 0xdc, 0x999, 0);
                }
                0x33461 => heap.set_word(BUILDING + 0x5c, 0, 0),
                _ => {}
            }
            Ok::<_, ()>(returned(site))
        },
    )
    .unwrap();
    assert_eq!(
        calls,
        [
            (allocation(0), 0x333e5),
            (0x222, 0x333f8),
            (0x333, 0x3340b),
            (0x666, 0x33451),
            (0x888, 0x33461)
        ]
    );
    assert_eq!(
        registers,
        BuildingTailRegisters {
            eax: returned(0x33461),
            esi: 0x888
        }
    );
    assert_eq!(heap.word(BUILDING + 0x5c, 0), 0);
}

#[test]
fn skipped_final_esi_load_preserves_the_previous_eax() {
    let mut heap = fixture(1 << 6);
    let registers = continue_building_allocations_333da(
        &mut heap,
        IMAGE,
        BUILDING,
        SP,
        0x5555,
        |_, _, site| Ok::<_, ()>(returned(site)),
    )
    .unwrap();
    assert_eq!(
        registers,
        BuildingTailRegisters {
            eax: returned(0x33451),
            esi: 0
        }
    );
    assert_eq!(heap.word(SP - 0x20, 0), IMAGE + 0x33456);
}

#[test]
fn missing_fields_and_failed_callbacks_stop_at_the_current_site() {
    for (index, &(offset, load, _, call, ret)) in FIELDS.iter().enumerate() {
        let mut heap = fixture(0);
        let building = heap.blocks.remove(&BUILDING).unwrap();
        for (j, &(field, _, _, _, _)) in FIELDS.iter().enumerate() {
            if j != index {
                heap.blocks.insert(BUILDING + field, vec![allocation(j)]);
            }
        }
        assert_eq!(building[offset as usize / 4], 0);
        let mut calls = 0;
        assert_eq!(
            continue_building_allocations_333da(&mut heap, IMAGE, BUILDING, SP, 99, |_, _, _| {
                calls += 1;
                Ok::<_, u32>(0)
            }),
            Err(BuildingReleaseError::Access {
                site: load,
                address: BUILDING + offset
            })
        );
        assert_eq!(calls, index);

        let mut heap = fixture(255);
        let mut calls = 0;
        assert_eq!(
            continue_building_allocations_333da(
                &mut heap,
                IMAGE,
                BUILDING,
                SP,
                99,
                |_, block, site| {
                    calls += 1;
                    assert_eq!(block, allocation(calls - 1));
                    if site == call {
                        Err(41)
                    } else {
                        Ok(0)
                    }
                }
            ),
            Err(BuildingReleaseError::Call {
                site: call,
                error: 41
            })
        );
        assert_eq!(calls, index + 1);
        assert_eq!(heap.word(SP - 0x1c, 0), allocation(index));
        assert_eq!(heap.word(SP - 0x20, 0), IMAGE + ret);
        assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef07);
    }
}

fn protect_word(heap: &mut Heap, address: u32) {
    let word = heap.blocks.remove(&address).unwrap();
    assert_eq!(word.len(), 1);
    heap.views.insert(address, Arc::from(word[0].to_le_bytes()));
}

#[test]
fn each_optional_push_and_call_can_fault_before_free() {
    for (index, &(_, _, push, call, _)) in FIELDS.iter().enumerate() {
        for (site, offset) in [(push, 0x1c), (call, 0x20)] {
            let mut heap = fixture(255);
            heap.blocks.remove(&(SP - 0x80));
            for delta in [0x1c, 0x20, 4] {
                heap.blocks.insert(SP - delta, vec![0xabcd_ef07]);
            }
            if index == 0 {
                protect_word(&mut heap, SP - offset);
            }
            let mut calls = 0;
            let result = continue_building_allocations_333da(
                &mut heap,
                IMAGE,
                BUILDING,
                SP,
                99,
                |heap, _, _| {
                    calls += 1;
                    if calls == index {
                        protect_word(heap, SP - offset);
                    }
                    Ok::<_, ()>(0)
                },
            );
            assert_eq!(
                result,
                Err(BuildingReleaseError::Access {
                    site,
                    address: SP - offset
                })
            );
            assert_eq!(calls, index);
        }
    }
}

#[test]
fn full_tail_uses_the_same_frame_and_live_building() {
    const HEADER: u32 = 0x30000;
    const NIL: u32 = 0x31000;
    const IFACE1: u32 = 0x32000;
    const IFACE2: u32 = 0x33000;
    const TABLE: u32 = 0x34000;
    let mut heap = fixture(0);
    heap.blocks.insert(IMAGE + 0x72694, vec![2, NIL]);
    heap.blocks.insert(HEADER, vec![HEADER, NIL, HEADER]);
    heap.blocks.insert(IFACE1, vec![TABLE]);
    heap.blocks.insert(IFACE2, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0, 0x123]);
    for (offset, value) in [
        (0xa4, 1),
        (0xa8, 2),
        (0xc4, IFACE1),
        (0xc0, IFACE2),
        (0x108, HEADER),
        (0x110, 0),
    ] {
        heap.set_word(BUILDING + offset, value, 0);
    }
    let calls = RefCell::new(Vec::new());
    let registers = release_building_tail_33399(
        &mut heap,
        IMAGE,
        BUILDING,
        SP,
        |heap, block, site| {
            calls.borrow_mut().push((site, block));
            if site == 0x369c1 {
                assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef07);
                assert_eq!(heap.word(SP - 0x1c, 0), IMAGE + 0x333da);
                heap.set_word(BUILDING + 0xdc, 0x444, 0);
            }
            if site == 0x333e5 {
                heap.set_word(BUILDING + 0xd0, 0x555, 0);
            }
            if site == 0x333f8 {
                heap.set_word(BUILDING + 0x5c, 0x777, 0);
            }
            Ok::<_, ()>(returned(site))
        },
        |_, receiver, table, method| {
            assert_eq!((table, method), (TABLE, 0x123));
            calls
                .borrow_mut()
                .push((if receiver == IFACE1 { 0x333bc } else { 0x333c7 }, receiver));
            Ok(0)
        },
    )
    .unwrap();
    assert_eq!(
        *calls.borrow(),
        [
            (0x333a0, 1),
            (0x333ac, 2),
            (0x333bc, IFACE1),
            (0x333c7, IFACE2),
            (0x369c1, HEADER),
            (0x333e5, 0x444),
            (0x333f8, 0x555),
            (0x33461, 0x777)
        ]
    );
    assert_eq!(
        registers,
        BuildingTailRegisters {
            eax: returned(0x33461),
            esi: 0x777
        }
    );
    assert_eq!(heap.word(SP - 4, 0), 0xabcd_ef07);
    assert_eq!(heap.word(SP - 0x1c, 0), 0x777);
    assert_eq!(heap.word(SP - 0x20, 0), IMAGE + 0x33466);
}
