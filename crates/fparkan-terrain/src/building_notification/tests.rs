use super::*;

const IMAGE: u32 = 0x2000_0000;
const BUILDING: u32 = 0x10000;
const AGENT: u32 = 0x20000;
const SOURCE: u32 = 0x30000;
const TABLE: u32 = 0x40000;
const SP: u32 = 0x50000;
const NIL: u32 = 0x60000;
const HEADER: u32 = 0x70000;
const KEY: u32 = 0x80000;
const LEFT: u32 = 0x71000;
const ROOT: u32 = 0x72000;
const RIGHT: u32 = 0x73000;

fn tree_fixture() -> Heap {
    let mut heap = fixture(3);
    for node in [LEFT, ROOT, RIGHT] {
        heap.blocks.insert(node, vec![0; 0x24 / 4]);
    }
    for (address, value) in [
        (BUILDING + 0x110, 3),
        (HEADER, LEFT),
        (HEADER + 4, ROOT),
        (HEADER + 8, RIGHT),
        (LEFT, NIL),
        (LEFT + 4, ROOT),
        (LEFT + 8, NIL),
        (LEFT + 0xc, 0x7fff_ffff),
        (ROOT, LEFT),
        (ROOT + 4, HEADER),
        (ROOT + 8, RIGHT),
        (ROOT + 0xc, 0x8000_0000),
        (RIGHT, NIL),
        (RIGHT + 4, ROOT),
        (RIGHT + 8, NIL),
        (RIGHT + 0xc, u32::MAX),
    ] {
        heap.set_word(address, value, 0);
    }
    heap
}

fn geometry_entry(heap: &mut Heap, key_pointer: u32) -> BuildingNotificationEntry {
    let esp = SP - 0x20;
    heap.set_word(esp, IMAGE + 0x34fea, 0);
    heap.set_word(esp + 4, key_pointer, 0);
    BuildingNotificationEntry {
        ebx: 1,
        ebp: 0,
        esi: BUILDING,
        edi: 3,
        esp,
    }
}

#[test]
fn upper_bound_uses_unsigned_keys_and_skips_the_key_for_empty_trees() {
    use crate::building_release::{tree::upper_bound_37540, BuildingReleaseError};
    let tree = BUILDING + 0x104;
    let sp = SP - 0x20;
    let mut heap = fixture(3);
    heap.set_word(sp, IMAGE + 0x1234, 0);
    heap.set_word(sp + 4, 0, 0);
    assert_eq!(
        upper_bound_37540::<()>(&mut heap, IMAGE, tree, sp, 0x55),
        Ok(HEADER)
    );

    let mut heap = tree_fixture();
    heap.set_word(sp, IMAGE + 0x1234, 0);
    heap.set_word(sp + 4, KEY, 0);
    for (key, expected) in [
        (0, LEFT),
        (0x7fff_ffff, ROOT),
        (0x8000_0000, RIGHT),
        (0xffff_fffe, RIGHT),
        (u32::MAX, HEADER),
    ] {
        heap.set_word(KEY, key, 0);
        assert_eq!(
            upper_bound_37540::<()>(&mut heap, IMAGE, tree, sp, 0x55),
            Ok(expected)
        );
        assert_eq!(heap.word(sp - 4, 0), 0x55);
    }
    heap.set_word(sp + 4, 0, 0);
    assert_eq!(
        upper_bound_37540::<()>(&mut heap, IMAGE, tree, sp, 0x55),
        Err(BuildingReleaseError::Access {
            site: 0x37555,
            address: 0
        })
    );
    assert_eq!(heap.word(sp - 4, 0), 0x55);
}

#[test]
fn geometry_range_advances_the_same_iterator_before_erase() {
    let tree = BUILDING + 0x104;
    for (key, lower, advanced) in [
        (0x7fff_ffff, LEFT, ROOT),
        (0x8000_0000, ROOT, RIGHT),
        (u32::MAX, RIGHT, HEADER),
    ] {
        let mut heap = tree_fixture();
        heap.set_word(KEY, key, 0);
        let entry = geometry_entry(&mut heap, KEY);
        let frame = entry.esp - 24;
        assert_eq!(
            geometry_36a00::run::<()>(&mut heap, IMAGE, tree, entry),
            Err(BuildingNotificationError::Unported { site: 0x36d70 })
        );
        assert_eq!(heap.word(frame + 0x1c, 0), 1);
        assert_eq!(heap.word(frame + 0x10, 0), advanced);
        assert_eq!(heap.word(frame - 4, 0), lower);
        assert_eq!(heap.word(frame - 8, 0), frame + 0x14);
        assert_eq!(heap.word(frame - 12, 0), IMAGE + 0x36b02);
    }
    let mut heap = tree_fixture();
    heap.set_word(KEY, 0x8000_0001, 0);
    let entry = geometry_entry(&mut heap, KEY);
    let result = geometry_36a00::run::<()>(&mut heap, IMAGE, tree, entry).unwrap();
    assert_eq!(
        (result.eax, result.eip, result.saved.esp),
        (0, IMAGE + 0x34fea, entry.esp + 8)
    );
    assert_eq!(
        result.saved,
        BuildingNotificationEntry {
            esp: entry.esp + 8,
            ..entry
        }
    );
}

#[test]
fn leftmost_reads_after_saving_esi_on_the_live_stack() {
    use crate::building_release::{tree::leftmost_374a0, BuildingReleaseError};
    let mut heap = tree_fixture();
    let sp = SP - 0x20;
    heap.set_word(sp, IMAGE + 0x36a54, 0);
    assert_eq!(
        leftmost_374a0::<()>(&mut heap, IMAGE, ROOT, sp, 0x55),
        Ok(LEFT)
    );
    assert_eq!(heap.word(sp - 4, 0), 0x55);
    assert_eq!(
        leftmost_374a0::<()>(&mut heap, IMAGE, RIGHT, sp, NIL),
        Ok(RIGHT)
    );
    assert_eq!(
        leftmost_374a0::<()>(&mut heap, IMAGE, sp - 4, sp, NIL),
        Ok(sp - 4)
    );
    assert_eq!(heap.word(sp - 4, 0), NIL);
    assert_eq!(
        leftmost_374a0::<()>(&mut heap, IMAGE, 0, sp, 0x66),
        Err(BuildingReleaseError::Access {
            site: 0x374a9,
            address: 0
        })
    );
    assert_eq!(heap.word(sp - 4, 0), 0x66);
}

#[test]
fn advance_iterator_can_alias_saved_esi_or_return_word() {
    use crate::building_release::tree::{advance_tree_37180_in_frame, TreeAdvanceReturn};

    let sp = SP - 0x20;
    for (iterator, expected_esi, expected_eip) in
        [(sp - 4, RIGHT, IMAGE + 0x1234), (sp, 0x55, RIGHT)]
    {
        let mut heap = tree_fixture();
        heap.set_word(sp, IMAGE + 0x1234, 0);
        heap.set_word(iterator, ROOT, 0);
        assert_eq!(
            advance_tree_37180_in_frame::<()>(&mut heap, IMAGE, iterator, sp, 0x55),
            Ok(TreeAdvanceReturn {
                eax: NIL,
                esi: expected_esi,
                esp: sp + 4,
                eip: expected_eip,
            })
        );
        assert_eq!(heap.word(iterator, 0), RIGHT);
    }
}

#[test]
fn geometry_empty_root_with_nonzero_count_clears_header() {
    let mut heap = fixture(3);
    heap.set_word(BUILDING + 0x110, 1, 0);
    let entry = geometry_entry(&mut heap, 0);
    let result = geometry_36a00::run::<()>(&mut heap, IMAGE, BUILDING + 0x104, entry).unwrap();
    assert_eq!(result.eax, 0);
    assert_eq!(heap.word(BUILDING + 0x110, 0), 0);
    assert_eq!(
        (
            heap.word(HEADER, 0),
            heap.word(HEADER + 4, 0),
            heap.word(HEADER + 8, 0)
        ),
        (HEADER, NIL, HEADER)
    );
}

fn fixture(kind: u32) -> Heap {
    let mut heap = Heap::default();
    for (address, size) in [
        (BUILDING, 0x120),
        (AGENT, 4),
        (SOURCE, 4),
        (TABLE, 0x60),
        (NIL, 0x24),
        (HEADER, 0x24),
        (KEY, 4),
    ] {
        heap.blocks.insert(address, vec![0; size / 4]);
    }
    heap.blocks.insert(IMAGE + 0x72698, vec![NIL]);
    heap.blocks.insert(SP - 0x100, vec![0xcccc_cccc; 0x120 / 4]);
    for (address, value) in [
        (SP, 0x1234_5678),
        (SP + 4, BUILDING),
        (SP + 8, SOURCE),
        (SP + 12, kind),
        (BUILDING + 0x30, AGENT),
        (BUILDING + 0x108, HEADER),
        (HEADER, HEADER),
        (HEADER + 4, NIL),
        (HEADER + 8, HEADER),
        (NIL, NIL),
        (NIL + 4, NIL),
        (NIL + 8, NIL),
        (AGENT, TABLE),
        (SOURCE, TABLE),
        (TABLE, 0x1122_3344),
        (TABLE + 0x50, 0x5566_7788),
    ] {
        heap.set_word(address, value, 0);
    }
    heap
}

fn entry() -> BuildingNotificationEntry {
    BuildingNotificationEntry {
        ebx: 1,
        ebp: 2,
        esi: 3,
        edi: 4,
        esp: SP,
    }
}

#[test]
fn empty_records_return_after_live_agent_notification() {
    let mut heap = fixture(3);
    let mut calls = Vec::new();
    let result = notify_building_34f00(&mut heap, IMAGE, entry(), |heap, call| {
        calls.push(call);
        assert_eq!(
            (call.site, call.receiver, call.table, call.method),
            (0x34f27, AGENT, TABLE, 0x5566_7788)
        );
        assert_eq!((call.eax, call.ecx, call.edx), (AGENT, TABLE, SOURCE));
        assert_eq!(call.esp, SP - 0xc8);
        assert_eq!(heap.word(call.esp, 0), IMAGE + 0x34f2a);
        assert_eq!(heap.word(call.esp + 4, 0), AGENT);
        assert_eq!(heap.word(call.esp + 8, 0), SOURCE);
        assert_eq!(heap.word(call.esp + 12, 0), 3);
        Ok::<_, ()>(0x8765_4321)
    })
    .unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        result,
        BuildingNotificationOutcome::Returned(BuildingNotificationState {
            eax: 0,
            saved: BuildingNotificationEntry {
                esp: SP + 16,
                ..entry()
            },
            eip: 0x1234_5678,
        })
    );
}

#[test]
fn query_branches_read_live_source_and_preserve_output() {
    for failed in [0x18, 0x16] {
        let mut heap = fixture(2);
        heap.set_word(BUILDING + 0x60, 1, 0);
        let mut sites = Vec::new();
        let result = notify_building_34f00(&mut heap, IMAGE, entry(), |heap, call| {
            sites.push(call.site);
            if call.site == 0x34f27 {
                return Ok::<_, ()>(9);
            }
            let iid = call.edx;
            assert_eq!((call.ecx, call.eax), (SOURCE, TABLE));
            let out = heap.word(call.esp + 4, 0);
            assert_eq!(out, SP - 0xb8 + if iid == 0x18 { 0x6c } else { 0xa8 });
            heap.set_word(out, 0xfeed_0000 | iid, 0);
            Ok(u32::from(iid != failed))
        })
        .unwrap();
        assert!(matches!(result, BuildingNotificationOutcome::Returned(s) if s.eax == 0));
        let expected = if failed == 0x18 {
            vec![0x34f27, 0x34f66]
        } else {
            vec![0x34f27, 0x34f66, 0x34f86]
        };
        assert_eq!(sites, expected);
        assert_eq!(heap.word(SP - 0xb8 + 0x6c, 0), 0xfeed_0018);
    }
}

#[test]
fn notification_mutation_controls_branch_and_return_address() {
    let mut heap = fixture(7);
    let result = notify_building_34f00(&mut heap, IMAGE, entry(), |heap, call| {
        heap.set_word(BUILDING + 0x60, 0x8000_0001, 0);
        assert_eq!(call.site, 0x34f27);
        Ok::<_, ()>(1)
    })
    .unwrap();
    assert!(matches!(result, BuildingNotificationOutcome::Returned(s) if s.eax == 0x8000_0001));

    let mut heap = fixture(3);
    let result = notify_building_34f00(&mut heap, IMAGE, entry(), |heap, call| {
        heap.set_word(call.esp, 0xdead_beef, 0);
        Ok::<_, ()>(42)
    })
    .unwrap();
    assert!(matches!(result, BuildingNotificationOutcome::Transferred(s)
        if s.eax == 42 && s.eip == 0xdead_beef && s.saved.esp == SP - 0xb8));
}

#[test]
fn successful_queries_do_not_skip_unported_geometry() {
    for kind in [1, 2, 3] {
        let mut heap = fixture(kind);
        heap.set_word(BUILDING + 0x78, 1, 0);
        heap.set_word(TABLE + 0x24, 0x1234, 0);
        let mut sites = Vec::new();
        let result = notify_building_34f00(&mut heap, IMAGE, entry(), |heap, call| {
            sites.push(call.site);
            match call.site {
                0x34f66 => heap.set_word(heap.word(call.esp + 4, 0), SOURCE, 0),
                0x34fbe => {
                    assert_eq!((call.receiver, call.method), (SOURCE, 0x1234));
                    assert_eq!(heap.word(call.esp + 8, 0), 2);
                    let out = heap.word(call.esp + 12, 0);
                    assert_eq!(out, SP - 0xb8 + 0x14);
                    for i in 0..4 {
                        assert_eq!(heap.word(out + i * 4, 0), 0);
                    }
                }
                _ => {}
            }
            Ok::<_, ()>(1)
        });
        assert_eq!(
            result,
            Err(BuildingNotificationError::Unported {
                site: if kind == 3 { 0x3508c } else { 0x36b30 }
            })
        );
        assert_eq!(sites, [0x34f27, 0x34f66, 0x34f86, 0x34fbe]);
        let frame = SP - 0xb8;
        if kind == 3 {
            assert_eq!(heap.word(frame - 8, 0), IMAGE + 0x34fea);
            assert_eq!(heap.word(frame - 4, 0), 0);
            assert_eq!(heap.word(frame - 16, 0), HEADER);
        } else {
            assert_eq!(heap.word(frame - 12, 0), IMAGE + 0x35052);
            assert_eq!(heap.word(frame + 0x70, 0), SOURCE);
            assert_eq!(heap.word(frame + 0x80, 0), 0);
        }
    }
}

#[test]
fn null_sphere_receiver_faults_after_clearing_output_before_pushes() {
    let mut heap = fixture(3);
    heap.set_word(BUILDING + 0x60, 1, 0);
    let frame = SP - 0xb8;
    let mut sites = Vec::new();
    let result = notify_building_34f00(&mut heap, IMAGE, entry(), |heap, call| {
        sites.push(call.site);
        match call.site {
            0x34f27 => {}
            0x34f66 => heap.set_word(heap.word(call.esp + 4, 0), 0, 0),
            0x34f86 => heap.set_word(heap.word(call.esp + 4, 0), SOURCE, 0),
            _ => panic!("unexpected call at {:#x}", call.site),
        }
        Ok::<_, ()>(1)
    });
    assert_eq!(
        result,
        Err(BuildingNotificationError::Access {
            site: 0x34fb8,
            address: 0,
        })
    );
    assert_eq!(sites, [0x34f27, 0x34f66, 0x34f86]);
    for offset in [0x14, 0x18, 0x1c, 0x20] {
        assert_eq!(heap.word(frame + offset, 0), 0);
    }
    assert_eq!(heap.word(frame - 4, 0), frame + 0xa8);
    assert_eq!(heap.word(frame - 8, 0), IMAGE + 0x34f88);
}

#[test]
fn virtual_return_fault_is_distinct_from_the_building_return() {
    let mut heap = fixture(3);
    let result = notify_building_34f00(&mut heap, IMAGE, entry(), |heap, _| {
        heap.blocks.remove(&(SP - 0x100));
        Ok::<_, ()>(0)
    });
    assert_eq!(
        result,
        Err(BuildingNotificationError::VirtualReturnAccess {
            call_site: 0x34f27,
            address: SP - 0xc8,
        })
    );
}
