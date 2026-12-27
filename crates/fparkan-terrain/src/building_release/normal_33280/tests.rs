use super::*;
use std::cell::RefCell;

const IMAGE: u32 = 0x1000_0000;
const BUILDING: u32 = 0x10000;
const SP: u32 = 0x50080;
const SECONDARY: u32 = 0x20000;
const TABLE: u32 = 0x21000;
const HEADER: u32 = 0x22000;
const COUNT: u32 = IMAGE + 0x72694;
const FS: u32 = 0x1234_5678;
const ENTRY: BuildingReleaseEntry = BuildingReleaseEntry {
    ecx: BUILDING,
    ebx: 0xb0b0_b0b0,
    esi: 0x5151_5151,
    edi: 0xd1d1_d1d1,
    esp: SP,
};

fn fixture() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BUILDING, vec![0; 0x118 / 4]);
    heap.blocks.insert(SP - 0x80, vec![0xaaaa_aaaa; 0x90 / 4]);
    heap.blocks.insert(SECONDARY, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0, 0x1111]);
    heap.blocks.insert(SECONDARY + 0x3000, vec![TABLE + 0x3000]);
    heap.blocks.insert(TABLE + 0x3000, vec![0, 0x2222]);
    heap.blocks.insert(HEADER, vec![HEADER, 0, HEADER]);
    heap.blocks.insert(COUNT, vec![2, 0]);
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
fn full_frame_keeps_live_stack_slots_and_restores_the_current_words() {
    let mut heap = fixture();
    for (offset, value) in [
        (0x44, 1),
        (0x48, 1),
        (0x4c, 0x60000),
        (0x54, 0x61000),
        (0x50, 0x62000),
        (0x58, 0x63000),
        (0x5c, 0x64000),
    ] {
        heap.set_word(BUILDING + offset, value, 0);
    }
    heap.blocks.insert(0x60000, vec![0, 0xa1]);
    heap.blocks.insert(0x61000, vec![0, 0xb1]);
    heap.blocks.insert(0x62000, vec![0, 0xc1, 0xc2, 0xc3]);
    heap.blocks.insert(0x63000, vec![0, 0xd1, 0xd2, 0xd3]);
    let calls = RefCell::new(Vec::new());
    let mut fs = FS;
    let result = release_building_33280(
        &mut heap,
        IMAGE,
        ENTRY,
        &mut fs,
        |heap, fs, block, site| {
            calls.borrow_mut().push((site, block));
            assert_eq!(*fs, SP - 12);
            assert_eq!(heap.word(SP - 4, 0), if site >= 0x333da { 7 } else { 8 });
            let depth = match site {
                0x332e5 | 0x33306 | 0x333a0 | 0x333ec => 0x1c,
                0x332f2 | 0x3330f | 0x333ac => 0x20,
                0x3332f | 0x33387 => 0x20,
                0x3333c | 0x33390 => 0x24,
                0x33349 => 0x28,
                0x33356 => 0x2c,
                0x33363 => 0x30,
                0x33370 => 0x34,
                0x33461 => 0x1c,
                0x369c1 => return Ok(0x7777),
                _ => panic!("unexpected free site {site:#x}"),
            };
            assert_eq!(heap.word(SP - depth, 0), block);
            assert_eq!(heap.word(SP - depth - 4, 0), IMAGE + site + 5);
            if site == 0x33390 {
                assert_eq!(heap.word(SP - 0x1c, 0), ENTRY.ebx);
                heap.set_word(SP - 0x1c, 0xfeed_b0b0, 0);
            }
            if site == 0x33461 {
                heap.set_word(SP - 12, 0x1111_2222, 0);
                heap.set_word(SP - 20, 0x3333_4444, 0);
                heap.set_word(SP - 24, 0x5555_6666, 0);
                heap.set_word(SP, 0x7777_8888, 0);
                *fs = 0x9999_aaaa;
            }
            Ok::<_, ()>(0xf000_0000 | site)
        },
        |heap, fs, receiver, table, method| {
            assert_eq!(*fs, SP - 12);
            let ret = heap.word(SP - 0x1c, 0) - IMAGE;
            assert_eq!(heap.word(SP - 4, 0), 8);
            assert_eq!(heap.word(SP - 8, 0), IMAGE + 0x63225);
            assert_eq!(heap.word(SP - 12, 0), FS);
            assert_eq!(heap.word(SP - 16, 0), BUILDING);
            assert_eq!(heap.word(SP - 20, 0), ENTRY.esi);
            assert_eq!(heap.word(SP - 24, 0), ENTRY.edi);
            match ret {
                0x332d0 | 0x333bf => {
                    assert_eq!((receiver, table, method), (SECONDARY, TABLE, 0x1111))
                }
                0x333ca => assert_eq!(
                    (receiver, table, method),
                    (SECONDARY + 0x3000, TABLE + 0x3000, 0x2222)
                ),
                _ => panic!("unexpected return {ret:#x}"),
            }
            calls.borrow_mut().push((ret, receiver));
            Ok(0x1234)
        },
    )
    .unwrap();
    assert_eq!(
        result,
        BuildingReleaseReturn {
            eax: 0xf000_0000 | 0x33461,
            ebx: 0xfeed_b0b0,
            ecx: 0x1111_2222,
            esi: 0x3333_4444,
            edi: 0x5555_6666,
            esp: SP + 4,
            eip: 0x7777_8888,
        }
    );
    assert_eq!(fs, 0x1111_2222);
    assert_eq!(
        calls.into_inner(),
        [
            (0x332d0, SECONDARY),
            (0x332e5, 0xa1),
            (0x332f2, 0xb1),
            (0x33306, 0x60000),
            (0x3330f, 0x61000),
            (0x3332f, 0xc1),
            (0x3333c, 0xc2),
            (0x33349, 0xc3),
            (0x33356, 0xd1),
            (0x33363, 0xd2),
            (0x33370, 0xd3),
            (0x33387, 0x62000),
            (0x33390, 0x63000),
            (0x333a0, 0),
            (0x333ac, 0),
            (0x333bf, SECONDARY),
            (0x333ca, SECONDARY + 0x3000),
            (0x369c1, HEADER),
            (0x33461, 0x64000),
        ]
    );
}

#[test]
fn errors_leave_the_installed_frame_and_state_in_place() {
    let mut heap = fixture();
    let mut fs = FS;
    let result = release_building_33280(
        &mut heap,
        IMAGE,
        ENTRY,
        &mut fs,
        |_, _, _, _| Ok::<_, u32>(0),
        |_, _, _, _, _| Err(17),
    );
    assert_eq!(
        result,
        Err(BuildingReleaseError::Call {
            site: 0x332cd,
            error: 17
        })
    );
    assert_eq!(fs, SP - 12);
    assert_eq!(heap.word(SP - 4, 0), 8);
    assert_eq!(heap.word(SP - 0x1c, 0), IMAGE + 0x332d0);

    // Check the state publication instruction independently of the prologue.
    let mut heap = fixture();
    let result =
        release_building_agent_core(&mut heap, BUILDING, IMAGE, Some(0x90000), |_, _, _, _| {
            Ok::<_, u32>(0)
        });
    assert_eq!(
        result,
        Err(BuildingReleaseError::Access {
            site: 0x332c3,
            address: 0x8fffc
        })
    );
    assert_eq!(heap.word(BUILDING + 0x10, 0), IMAGE + 0x6546c);
}
