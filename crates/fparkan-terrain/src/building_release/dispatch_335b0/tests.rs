use super::*;
use std::cell::RefCell;

const IMAGE: u32 = 0x1000_0000;
const BUILDING: u32 = 0x10000;
const SP: u32 = 0x50080;
const FS: u32 = 0x1122_3344;
const SECONDARY: u32 = 0x20000;
const TABLE: u32 = 0x21000;
const HEADER: u32 = 0x22000;

fn entry(ecx: u32) -> BuildingReleaseEntry {
    BuildingReleaseEntry {
        ecx,
        ebx: 0x1111,
        esi: 0x2222,
        edi: 0x3333,
        esp: SP,
    }
}

fn fixture() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BUILDING, vec![0; 0x118 / 4]);
    heap.blocks.insert(SP - 0x100, vec![0xaaaa_aaaa; 0x110 / 4]);
    heap.set_word(SP, 0x1234_5678, 0);
    heap.blocks.insert(SECONDARY, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0, 0x1111]);
    heap.blocks.insert(SECONDARY + 0x3000, vec![TABLE + 0x3000]);
    heap.blocks.insert(TABLE + 0x3000, vec![0, 0x2222]);
    heap.blocks.insert(HEADER, vec![HEADER, 0, HEADER]);
    heap.blocks.insert(IMAGE + 0x72694, vec![2, 0]);
    for (offset, value) in [
        (0x34, SECONDARY),
        (0xc4, SECONDARY),
        (0xc0, SECONDARY + 0x3000),
        (0x108, HEADER),
    ] {
        heap.set_word(BUILDING + offset, value, 0);
    }
    heap
}

#[test]
fn five_live_slots_reach_the_same_owner_and_use_the_native_frame() {
    for (offset, table, method) in [
        (0, 0x6551c, 0x335b0),
        (4, 0x654fc, 0x37a60),
        (8, 0x654f4, 0x339d0),
        (0xc, 0x654ac, 0x37a80),
        (0x10, 0x6546c, 0x37ae0),
    ] {
        let mut heap = fixture();
        heap.blocks.insert(IMAGE + table, vec![0, IMAGE + method]);
        heap.set_word(BUILDING + offset, IMAGE + table, 0);
        heap.set_word(BUILDING + 0x5c, 0x3456, 0);
        let calls = RefCell::new(Vec::new());
        let mut fs = FS;
        let result = release_building_slot_4(
            &mut heap,
            IMAGE,
            entry(BUILDING + offset),
            0x4444,
            &mut fs,
            |heap, fs, block, site| {
                calls.borrow_mut().push((site, block));
                if site == 0x33461 {
                    // The nested destructor restores this live ESI. The outer
                    // wrapper must pass it to delete even if it changed.
                    heap.set_word(SP - 0x1c, 0x9876, 0);
                }
                if site == 0x335bd || site == 0x339e0 {
                    assert_eq!((*fs, block), (FS, 0x9876));
                    assert_eq!(heap.word(SP - 8, 0), block);
                    assert_eq!(heap.word(SP - 12, 0), IMAGE + site + 5);
                    heap.set_word(SP - 4, 0x5555, 0);
                }
                Ok::<_, ()>(0x6666)
            },
            |heap, fs, receiver, _, _| {
                assert_eq!(*fs, SP - 20);
                let ret = heap.word(SP - 0x24, 0) - IMAGE;
                calls.borrow_mut().push((ret, receiver));
                Ok(0)
            },
        )
        .unwrap();
        assert_eq!(
            result,
            BuildingDispatchOutcome::Returned(BuildingDispatchState {
                eax: 0,
                ebx: 0x1111,
                esi: 0x5555,
                edi: 0x3333,
                esp: SP + 4,
                eip: 0x1234_5678,
            }),
            "slot {offset:#x}"
        );
        assert_eq!(fs, FS);
        assert_eq!(
            calls.borrow().last().copied(),
            Some((if offset == 8 { 0x339e0 } else { 0x335bd }, 0x9876))
        );
    }
}

#[test]
fn null_tests_follow_each_adjustment_and_leave_the_frame_live() {
    for (method, receiver) in [
        (0x335b0, 0),
        (0x339d0, 8),
        (0x37a60, 4),
        (0x37a80, 0xc),
        (0x37ae0, 0x10),
    ] {
        let mut heap = fixture();
        // The virtual receiver can be low even when its adjusted owner is null.
        if receiver != 0 {
            heap.blocks.insert(receiver, vec![0x90000]);
            heap.blocks.insert(0x90000, vec![0, IMAGE + method]);
        }
        let mut fs = FS;
        let result = if receiver == 0 {
            release_building_335b0(
                &mut heap,
                IMAGE,
                entry(0),
                &mut fs,
                |_, _, _, _| -> Result<u32, ()> { panic!("free") },
                |_, _, _, _, _| panic!("invoke"),
            )
            .unwrap()
        } else {
            release_building_slot_4(
                &mut heap,
                IMAGE,
                entry(receiver),
                0x4444,
                &mut fs,
                |_, _, _, _| -> Result<u32, ()> { panic!("free") },
                |_, _, _, _, _| panic!("invoke"),
            )
            .unwrap()
        };
        assert_eq!(
            result,
            BuildingDispatchOutcome::Returned(BuildingDispatchState {
                eax: 0,
                ebx: 0x1111,
                esi: 0x2222,
                edi: 0x3333,
                esp: SP + 4,
                eip: 0x1234_5678,
            })
        );
        assert_eq!(fs, FS);
        assert_eq!(heap.word(SP - 4, 0), 0x2222);
    }
}

#[test]
fn secondary_null_input_adjusts_to_a_nonzero_address() {
    let mut heap = fixture();
    let mut fs = FS;
    let result = release_building_339d0(
        &mut heap,
        IMAGE,
        entry(0),
        &mut fs,
        |_, _, _, _| -> Result<u32, ()> { panic!("free") },
        |_, _, _, _, _| panic!("invoke"),
    );
    assert_eq!(
        result,
        Err(BuildingReleaseError::Access {
            site: 0x3329e,
            address: 0xffff_fff8,
        })
    );
    assert_eq!(fs, SP - 20);
    assert_eq!(heap.word(SP - 8, 0), IMAGE + 0x339df);
}

#[test]
fn a_changed_nested_return_does_not_free_the_building() {
    let mut heap = fixture();
    let mut fs = FS;
    let result = release_building_339d0(
        &mut heap,
        IMAGE,
        entry(BUILDING + 8),
        &mut fs,
        |heap, _, _, site| {
            assert_ne!(site, 0x339e0);
            if site == 0x369c1 {
                heap.set_word(SP - 8, 0xfeed_beef, 0);
            }
            Ok::<_, ()>(0)
        },
        |_, _, _, _, _| Ok(0),
    )
    .unwrap();
    assert!(
        matches!(result, BuildingDispatchOutcome::Transferred(BuildingDispatchState {
        eip: 0xfeed_beef, esp, esi: BUILDING, ..
    }) if esp == SP - 4)
    );
    assert_eq!(fs, FS);

    // A callback can unmap the return slot. Its read belongs to the RET
    // inside +579c0, while a callback error belongs to the wrapper's CALL.
    let mut heap = fixture();
    let result = release_building_339d0(
        &mut heap,
        IMAGE,
        entry(BUILDING + 8),
        &mut fs,
        |heap, _, _, site| {
            if site == 0x339e0 {
                heap.blocks.remove(&(SP - 0x100));
            }
            Ok::<_, ()>(0)
        },
        |_, _, _, _, _| Ok(0),
    );
    assert_eq!(
        result,
        Err(BuildingReleaseError::Access {
            site: 0x579ca,
            address: SP - 12,
        })
    );

    let mut heap = fixture();
    let result = release_building_339d0(
        &mut heap,
        IMAGE,
        entry(BUILDING + 8),
        &mut fs,
        |_, _, _, site| if site == 0x339e0 { Err(17) } else { Ok(0) },
        |_, _, _, _, _| Ok(0),
    );
    assert_eq!(
        result,
        Err(BuildingReleaseError::Call {
            site: 0x339e0,
            error: 17,
        })
    );
}

#[test]
fn a_changed_delete_return_transfers_before_the_wrapper_epilogue() {
    let mut heap = fixture();
    let mut fs = FS;
    let result = release_building_339d0(
        &mut heap,
        IMAGE,
        entry(BUILDING + 8),
        &mut fs,
        |heap, _, _, site| {
            if site == 0x339e0 {
                heap.set_word(SP - 12, 0xdead_beef, 0);
                heap.set_word(SP - 4, 0x9999, 0);
            }
            Ok::<_, ()>(0x7777)
        },
        |_, _, _, _, _| Ok(0),
    )
    .unwrap();
    assert_eq!(
        result,
        BuildingDispatchOutcome::Transferred(BuildingDispatchState {
            eax: 0x7777,
            ebx: 0x1111,
            esi: BUILDING,
            edi: 0x3333,
            esp: SP - 8,
            eip: 0xdead_beef,
        })
    );
    assert_eq!(fs, FS);
}

#[test]
fn unknown_slots_and_faults_are_reported() {
    let mut heap = fixture();
    let mut fs = FS;
    heap.set_word(BUILDING, TABLE, 0);
    let result = release_building_slot_4(
        &mut heap,
        IMAGE,
        entry(BUILDING),
        0x4444,
        &mut fs,
        |_, _, _, _| Ok::<_, ()>(0),
        |_, _, _, _, _| Ok(0),
    );
    assert_eq!(
        result,
        Err(BuildingSlotError::UnknownMethod {
            site: 0x4444,
            receiver: BUILDING,
            table: TABLE,
            method: 0x1111,
        })
    );
    let result = release_building_slot_4(
        &mut heap,
        IMAGE,
        entry(0),
        0x4444,
        &mut fs,
        |_, _, _, _| Ok::<_, ()>(0),
        |_, _, _, _, _| Ok(0),
    );
    assert_eq!(
        result,
        Err(BuildingSlotError::Release(BuildingReleaseError::Access {
            site: 0x4444,
            address: 0,
        }))
    );
}
