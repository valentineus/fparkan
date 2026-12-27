use super::*;

const IMAGE: u32 = 0x2000_0000;
const BUILDING: u32 = 0x10000;
const AGENT: u32 = 0x20000;
const SOURCE: u32 = 0x30000;
const TABLE: u32 = 0x40000;
const SP: u32 = 0x50000;

fn fixture(kind: u32) -> Heap {
    let mut heap = Heap::default();
    for (address, size) in [(BUILDING, 0x120), (AGENT, 4), (SOURCE, 4), (TABLE, 0x60)] {
        heap.blocks.insert(address, vec![0; size / 4]);
    }
    heap.blocks.insert(SP - 0x100, vec![0xcccc_cccc; 0x120 / 4]);
    for (address, value) in [
        (SP, 0x1234_5678),
        (SP + 4, BUILDING),
        (SP + 8, SOURCE),
        (SP + 12, kind),
        (BUILDING + 0x30, AGENT),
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
                site: if kind == 3 { 0x36a00 } else { 0x36b30 }
            })
        );
        assert_eq!(sites, [0x34f27, 0x34f66, 0x34f86, 0x34fbe]);
        let frame = SP - 0xb8;
        if kind == 3 {
            assert_eq!(heap.word(frame - 8, 0), IMAGE + 0x34fea);
            assert_eq!(heap.word(frame - 4, 0), frame + 0xc0);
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
