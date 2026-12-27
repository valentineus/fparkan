use super::*;

const IMAGE: u32 = 0x1000_0000;
const HALL: u32 = 0x2000_0000;
const ROWS: u32 = 0x2100_0000;
const OTHER_ROWS: u32 = 0x2200_0000;
const TABLE: u32 = 0x2300_0000;
const FRAME: u32 = 0x2400_0000;
const SP: u32 = FRAME + 0x80;
const AUX: u32 = 0x2500_0000;
const FS: u32 = 0x1234_5678;
const GUARD: u32 = 0xcccc_cccc;

#[derive(Default)]
struct Host {
    records: Vec<Vec<u32>>,
    deletes: Vec<(u32, u32, u32)>,
    fault: bool,
    switch_rows: Option<u32>,
    unmap_saved_esi: bool,
}

impl HallwayPrepareHost for Host {
    type Exception = &'static str;

    fn insert_c8c0(
        &mut self,
        heap: &mut Heap,
        fs: &mut u32,
        receiver: u32,
        method: u32,
        record: u32,
        count: u32,
        index: u32,
    ) -> Result<u32, HallwayPrepareError<Self::Exception>> {
        assert_eq!(
            (receiver, method, count, index),
            (HALL + 0x44, IMAGE + 0xc8c0, 1, u32::MAX)
        );
        assert_eq!(*fs, SP - 0xc);
        assert_eq!(heap.word(SP - 4, 0), 0);
        assert_eq!(heap.word(SP - 0x6c, 0), IMAGE + 0x9fb9);
        assert_eq!(heap.word(SP - 0x68, 0), record);
        assert_eq!(heap.word(SP - 0x64, 0), 1);
        assert_eq!(heap.word(SP - 0x60, 0), u32::MAX);
        self.records.push(
            (0..0x38 / 4)
                .map(|i| heap.word(record + i * 4, 0))
                .collect(),
        );
        if let Some(rows) = self.switch_rows {
            heap.set_word(HALL + 0x28, rows, 0);
        }
        if self.unmap_saved_esi {
            let frame = heap.blocks.remove(&FRAME).unwrap();
            heap.blocks.insert(FRAME, frame[..0x30 / 4].to_vec());
            heap.blocks.insert(FRAME + 0x34, frame[0x34 / 4..].to_vec());
        }
        let size = heap.word(receiver + 4, 0);
        heap.set_word(receiver + 4, size + 1, 0);
        heap.blocks.insert(AUX, vec![GUARD; 4]);
        heap.set_word(record + 0x30, AUX, 0);
        if self.fault {
            Err(HallwayPrepareError::Exception("insert"))
        } else {
            Ok(0)
        }
    }

    fn delete_2e1ce(
        &mut self,
        heap: &mut Heap,
        _: &mut u32,
        allocation: u32,
        site: u32,
    ) -> Result<(), HallwayPrepareError<Self::Exception>> {
        let record = SP - 0x44;
        assert_eq!(heap.word(record + 0x24, 0), IMAGE + 0x392a8);
        self.deletes.push((allocation, site, heap.word(SP - 4, 0)));
        assert!(heap.blocks.remove(&allocation).is_some());
        Ok(())
    }
}

fn fixture(count: u32) -> (Heap, HallwayPrepareFrame, u32) {
    let mut heap = Heap::default();
    heap.blocks.insert(HALL, vec![0; 0x58 / 4]);
    heap.blocks.insert(ROWS, vec![GUARD; 3 * 0x5c / 4]);
    heap.blocks.insert(OTHER_ROWS, vec![GUARD; 3 * 0x5c / 4]);
    heap.blocks.insert(TABLE, vec![0; 0x14 / 4]);
    heap.blocks.insert(FRAME, vec![GUARD; 0x90 / 4]);
    heap.set_word(HALL + 0x20, count, 0);
    heap.set_word(HALL + 0x28, ROWS, 0);
    heap.set_word(HALL + 0x44, TABLE, 0);
    heap.set_word(HALL + 0x48, 99, 0);
    heap.set_word(TABLE + 4, IMAGE + 0x2b30, 0);
    heap.set_word(TABLE + 0x10, IMAGE + 0xc8c0, 0);
    heap.set_word(SP, 0xabcdef01, 0);
    let frame = HallwayPrepareFrame {
        image: IMAGE,
        esp: SP,
        ebx: 0x11,
        esi: 0x22,
        edi: 0x33,
        ebp: 0x44,
    };
    (heap, frame, FS)
}

#[test]
fn header_leaves_other_bytes_untouched() {
    let (mut heap, _, _) = fixture(0);
    assert_eq!(construct_record_header_c080(&mut heap, ROWS), ROWS);
    assert_eq!(heap.word(ROWS, 0), 0xffff_fff0);
    assert_eq!(heap.word(ROWS + 4, 0), u32::MAX);
    assert_eq!(heap.word(ROWS + 8, 0), GUARD);
}

#[test]
fn header_stores_cross_adjacent_blocks_without_partial_word_writes() {
    for offset in [1, 3] {
        let mut heap = Heap::default();
        for i in 0..3 {
            heap.blocks.insert(ROWS + i * 4, vec![GUARD]);
        }
        assert_eq!(
            construct_record_header_c080(&mut heap, ROWS + offset),
            ROWS + offset
        );
        let bytes: Vec<_> = (0..12).map(|i| heap.byte(ROWS + i, 0)).collect();
        let mut expected = vec![0xcc; 12];
        expected[offset as usize..offset as usize + 8]
            .copy_from_slice(&[0xf0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        assert_eq!(bytes, expected);
    }

    let mut heap = Heap::default();
    heap.blocks.insert(ROWS, vec![GUARD]);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        construct_record_header_c080(&mut heap, ROWS + 3)
    }));
    assert!(result.is_err());
    assert_eq!(heap.word(ROWS, 0), GUARD);
}

#[test]
fn clears_before_signed_count_and_skips_nonmatching_rows() {
    for count in [0, u32::MAX, 2] {
        let (mut heap, frame, mut fs) = fixture(count);
        heap.set_word(ROWS + 0x10, 0x8000_0000, 0);
        heap.set_word(ROWS + 0x5c + 0x10, 2, 0);
        let mut host = Host::default();
        let returned = prepare_hallway_9ef0(&mut heap, &mut fs, HALL, frame, &mut host).unwrap();
        assert_eq!(
            returned,
            HallwayPrepareReturn {
                eax: 1,
                ebx: 0x11,
                esi: 0x22,
                edi: 0x33,
                ebp: 0x44,
                esp: SP + 4,
                eip: 0xabcdef01,
            }
        );
        assert_eq!(fs, FS);
        assert_eq!(heap.word(HALL + 0x48, 0), 0);
        assert_eq!(
            heap.word(ROWS + 0x58, 0),
            if count == 2 { u32::MAX } else { GUARD }
        );
        assert_eq!(
            heap.word(ROWS + 0x5c + 0x58, 0),
            if count == 2 { u32::MAX } else { GUARD }
        );
        assert!(host.records.is_empty() && host.deletes.is_empty());
    }
}

#[test]
fn matching_rows_build_records_and_release_the_temporary() {
    let (mut heap, frame, mut fs) = fixture(3);
    for (i, flags) in [1, 0x40000, 0x20000].into_iter().enumerate() {
        heap.set_word(ROWS + i as u32 * 0x5c + 0x10, flags, 0);
    }
    let mut host = Host::default();
    prepare_hallway_9ef0(&mut heap, &mut fs, HALL, frame, &mut host).unwrap();
    assert_eq!(host.records.len(), 3);
    for (i, record) in host.records.iter().enumerate() {
        assert_eq!(
            record,
            &[
                i as u32,
                u32::MAX,
                0,
                0xbf80_0000,
                0xbf80_0000,
                0xffff_fff0,
                u32::MAX,
                0,
                0,
                IMAGE + 0x392a8,
                0,
                0,
                0,
                0x10,
            ]
        );
        assert_eq!(heap.word(ROWS + i as u32 * 0x5c + 0x58, 0), i as u32);
    }
    assert_eq!(host.deletes, [(AUX, 0x9fdd, u32::MAX); 3]);
    assert_eq!(heap.word(HALL + 0x48, 0), 3);
    assert_eq!(heap.word(SP - 0x44 + 0x30, 0), 0);
    assert_eq!(fs, FS);
}

#[test]
fn mixed_rows_advance_the_native_byte_offset() {
    let (mut heap, frame, mut fs) = fixture(3);
    for (i, flags) in [1, 2, 0x20000].into_iter().enumerate() {
        heap.set_word(ROWS + i as u32 * 0x5c + 0x10, flags, 0);
    }
    let mut host = Host::default();
    prepare_hallway_9ef0(&mut heap, &mut fs, HALL, frame, &mut host).unwrap();
    assert_eq!(host.records.len(), 2);
    assert_eq!((host.records[0][0], host.records[1][0]), (0, 2));
    for (i, expected) in [0, u32::MAX, 1].into_iter().enumerate() {
        assert_eq!(heap.word(ROWS + i as u32 * 0x5c + 0x58, 0), expected);
    }
}

#[test]
fn callback_can_replace_the_rows_and_unwind_cleans_the_record() {
    let (mut heap, frame, mut fs) = fixture(1);
    heap.set_word(ROWS + 0x10, 1, 0);
    let mut host = Host {
        switch_rows: Some(OTHER_ROWS),
        ..Host::default()
    };
    prepare_hallway_9ef0(&mut heap, &mut fs, HALL, frame, &mut host).unwrap();
    assert_eq!(heap.word(ROWS + 0x58, 0), GUARD);
    assert_eq!(heap.word(OTHER_ROWS + 0x58, 0), 0);

    let (mut heap, frame, mut fs) = fixture(1);
    heap.set_word(ROWS + 0x10, 1, 0);
    let mut host = Host {
        fault: true,
        ..Host::default()
    };
    assert_eq!(
        prepare_hallway_9ef0(&mut heap, &mut fs, HALL, frame, &mut host),
        Err(HallwayPrepareError::Exception("insert"))
    );
    assert_eq!(host.deletes, [(AUX, 0x6d32, 0)]);
    assert_eq!(heap.word(ROWS + 0x58, 0), GUARD);
    assert_eq!(heap.word(SP - 4, 0), 0);
    assert_eq!(heap.word(SP - 0x44 + 0x30, 0), 0);
    assert_eq!(fs, SP - 0xc);
}

#[test]
fn unknown_virtual_targets_stop_at_their_call_sites() {
    for (slot, site) in [(4, 0x9f12), (0x10, 0x9fb6)] {
        let (mut heap, frame, mut fs) = fixture(1);
        heap.set_word(ROWS + 0x10, 1, 0);
        heap.set_word(TABLE + slot, 0xdead_beef, 0);
        let mut host = Host::default();
        assert_eq!(
            prepare_hallway_9ef0(&mut heap, &mut fs, HALL, frame, &mut host),
            Err(HallwayPrepareError::Unported {
                site,
                target: 0xdead_beef
            })
        );
        assert!(host.records.is_empty() && host.deletes.is_empty());
    }
}

#[test]
fn fault_while_restoring_saved_registers_keeps_the_current_fs_head() {
    let (mut heap, frame, mut fs) = fixture(1);
    heap.set_word(ROWS + 0x10, 1, 0);
    let mut host = Host {
        unmap_saved_esi: true,
        ..Host::default()
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        prepare_hallway_9ef0(&mut heap, &mut fs, HALL, frame, &mut host)
    }));
    let panic = result.unwrap_err();
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("");
    assert!(message.contains("0xa026"), "{message}");
    assert_eq!(fs, SP - 0xc);
}
