use super::*;

#[test]
fn stage_retirement_removes_the_first_motion_row_and_preserves_the_old_tail() {
    // Active ordinals before and after the Control.dll 0x11220 retirement cases.
    for (ordinals, removed, active_ordinals, expected_slots) in [
        ([2_u32, 5, 8], true, &[2_u32, 8][..], [0, 2, 2]),
        ([5, 5, 8], true, &[5, 8][..], [1, 2, 2]),
        ([2, 7, 8], false, &[2, 7, 8][..], [0, 1, 2]),
    ] {
        let rows: Vec<_> = ordinals
            .into_iter()
            .enumerate()
            .map(|(i, ordinal)| {
                let mut row = [0x50 + i as u8; 0x88];
                row[0x64..0x68].copy_from_slice(&ordinal.to_le_bytes());
                row
            })
            .collect();
        let mut queue = DetachedQueue::from_slots(49, 3, rows.clone()).unwrap();
        let original = queue.rows.as_ptr();
        assert_eq!(remove_motion_node(&mut queue, 5), Ok(removed));
        assert_eq!(queue.marker(), 49);
        assert_eq!(queue.capacity(), 3);
        assert_eq!(queue.count() as usize, active_ordinals.len());
        assert_eq!(queue.rows.as_ptr(), original);
        for (row, slot) in queue.rows.iter().zip(expected_slots) {
            assert_eq!(row.bytes, rows[slot]);
            assert!(row.fully_initialized);
        }
    }
    let mut queue = DetachedQueue::new(49);
    assert_eq!(remove_motion_node(&mut queue, 5), Ok(false));
    assert_eq!((queue.count(), queue.capacity()), (0, 0));
}

#[test]
fn retirement_reads_the_known_ordinal_of_a_partial_row() {
    let mut queue = DetachedQueue::new(49);
    resize_11dd0(&mut queue, 2).unwrap();
    let original = queue.rows.clone();
    assert_eq!(remove_motion_node(&mut queue, 5), Ok(false));
    assert_eq!(remove_motion_node(&mut queue, u32::MAX), Ok(true));
    assert_eq!((queue.count(), queue.capacity()), (1, 3));
    assert_eq!(queue.rows, original);
}

#[test]
fn native_resize_vectors() {
    // old count, old capacity, request, resulting capacity, pointer changed,
    // fully known prefix. The first five columns were observed in Control.dll.
    let cases = [
        (0, 0, 0, 1, true, 0),
        (2, 3, 0, 3, false, 3),
        (2, 3, 1, 3, false, 3),
        (2, 3, 2, 3, false, 3),
        (3, 3, 3, 4, true, 3),
        (2, 3, 4, 5, true, 2),
        (4, 6, 5, 6, false, 6),
    ];
    for (count, capacity, requested, expected_capacity, moved, complete) in cases {
        let rows: Vec<_> = (0..capacity).map(|i| [0x50 + i as u8; 0x88]).collect();
        let mut queue = DetachedQueue::from_slots(0x7acf_1983, count, rows).unwrap();
        let address = if queue.rows.is_empty() {
            std::ptr::null()
        } else {
            queue.rows.as_ptr()
        };
        assert_eq!(resize_11dd0(&mut queue, requested), Ok(()));
        let after = if queue.rows.is_empty() {
            std::ptr::null()
        } else {
            queue.rows.as_ptr()
        };
        assert_eq!(after != address, moved, "{count}/{capacity} -> {requested}");
        assert_eq!(queue.marker(), 0x7acf_1983);
        assert_eq!(queue.count(), requested);
        assert_eq!(queue.capacity(), expected_capacity);
        let preserved = if moved { count } else { capacity };
        for (index, row) in queue.rows.iter().enumerate() {
            assert_eq!(row.fully_initialized, index < complete);
            if index < preserved as usize {
                assert_eq!(row.bytes, [0x50 + index as u8; 0x88]);
            } else {
                for (offset, byte) in row.bytes.iter().enumerate() {
                    // The original leaves 0x24..0x63 and 0x69..0x6b untouched.
                    let expected = match offset {
                        0..=0x23 | 0x6c..=0x87 => Some(0),
                        0x64..=0x67 => Some(0xff),
                        0x68 => Some(1),
                        _ => None,
                    };
                    if let Some(expected) = expected {
                        assert_eq!(*byte, expected, "row {index} byte {offset:#x}");
                    }
                }
            }
        }
        assert_eq!(queue.active_rows().is_ok(), requested as usize <= complete);
    }
}

#[test]
fn failed_allocation_publishes_only_the_requested_count() {
    let mut queue = DetachedQueue::from_slots(17, 2, vec![[0x51; 0x88]; 3]).unwrap();
    let address = queue.rows.as_ptr();
    let original = queue.rows.clone();
    let mut allocation = None;
    assert_eq!(
        resize(&mut queue, 4, |capacity| {
            allocation = Some(capacity);
            None
        }),
        Ok(())
    );
    assert_eq!(allocation, Some(5));
    assert_eq!(queue.marker(), 17);
    assert_eq!(queue.count(), 4);
    assert_eq!(queue.capacity(), 3);
    assert_eq!(queue.rows.as_ptr(), address);
    assert_eq!(queue.rows, original);
    assert!(matches!(
        queue.active_rows(),
        Err(QueueError::InvalidCount {
            rva: 0x11b50,
            count: 4,
            capacity: 3
        })
    ));

    // A later successful growth would read past the old allocation.
    assert_eq!(
        resize_11dd0(&mut queue, 5),
        Err(QueueError::UnbackedPrefix { rva: RVA, count: 4 })
    );
    assert_eq!(queue.count(), 4);
    assert_eq!(queue.capacity(), 3);
    assert_eq!(queue.rows.as_ptr(), address);
}

#[test]
fn partial_rows_stay_partial_through_resize_and_growth() {
    let mut queue = DetachedQueue::<0x88>::new(5);
    resize_11dd0(&mut queue, 3).unwrap();
    assert_eq!(queue.capacity(), 4);
    assert!(queue.rows.iter().all(|row| !row.fully_initialized));
    assert!(queue.active_rows().is_err());
    assert!(queue.active_row_mut(0).is_none());
    resize_11dd0(&mut queue, 1).unwrap();
    resize_11dd0(&mut queue, 4).unwrap();
    assert_eq!(queue.capacity(), 5);
    assert!(queue.rows.iter().all(|row| !row.fully_initialized));
    assert!(queue.active_rows().is_err());
}

#[test]
fn append_copies_partial_slots_without_marking_them_complete() {
    // Native sequence 11dd0(4) then 11b50 on the same 2/3 allocation.
    let old = vec![[0x50; 0x88], [0x51; 0x88], [0x52; 0x88]];
    let mut queue = DetachedQueue::from_slots(9, 2, old.clone()).unwrap();
    assert_eq!(resize_11dd0(&mut queue, 4), Ok(()));
    let source = [0x91; 0x88];
    assert_eq!(super::super::append_11b50(&mut queue, &source), Ok(4));
    assert_eq!((queue.count(), queue.capacity()), (5, 6));
    assert_eq!(queue.rows[0].bytes, old[0]);
    assert_eq!(queue.rows[1].bytes, old[1]);
    for row in &queue.rows[2..4] {
        assert!(!row.fully_initialized);
        assert_eq!(row.bytes[0x64..0x68], [0xff; 4]);
        assert_eq!(row.bytes[0x68], 1);
    }
    assert!(matches!(
        queue.active_rows(),
        Err(QueueError::IncompleteRow {
            rva: 0x11b50,
            index: 2
        })
    ));
    assert_eq!(queue.active_row_mut(4).map(|row| *row), Some(source));
    assert!(!queue.rows[5].fully_initialized);
}

#[test]
fn count_plus_one_wraps_before_the_unsigned_comparison() {
    let mut queue = DetachedQueue::from_slots(9, 1, vec![[0x67; 0x88]; 2]).unwrap();
    let address = queue.rows.as_ptr();
    assert_eq!(
        resize(&mut queue, u32::MAX, |_| panic!("unexpected allocation")),
        Ok(())
    );
    assert_eq!(queue.count(), u32::MAX);
    assert_eq!(queue.capacity(), 2);
    assert_eq!(queue.rows.as_ptr(), address);
    assert!(queue.active_rows().is_err());
}
