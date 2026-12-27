use super::*;
use crate::arealmap::hallway_prepare::{
    destroy_record_6d20, HallwayPrepareError, HallwayPrepareHost,
};

const IMAGE: u32 = 0x1000_0000;
const RECORD: u32 = 0x2000;
const ALLOCATION: u32 = 0x4000;
const GUARD: u32 = 0xa5c3_7291;

#[derive(Default)]
struct Host {
    deletes: Vec<(u32, u32, [u32; 4])>,
    fail: bool,
}

impl HallwayPrepareHost for Host {
    type Exception = &'static str;

    fn insert_c8c0(
        &mut self,
        _: &mut Heap,
        _: &mut u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, HallwayPrepareError<Self::Exception>> {
        panic!("record lifetime does not insert records")
    }

    fn delete_2e1ce(
        &mut self,
        heap: &mut Heap,
        _: &mut u32,
        allocation: u32,
        site: u32,
    ) -> Result<(), HallwayPrepareError<Self::Exception>> {
        let descriptor = RECORD + 0x24;
        let words = std::array::from_fn(|i| heap.word(descriptor + i as u32 * 4, 0));
        self.deletes.push((allocation, site, words));
        if self.fail {
            return Err(HallwayPrepareError::Exception("delete"));
        }
        heap.blocks.remove(&allocation).expect("owned buffer");
        Ok(())
    }
}

#[test]
fn constructor_preserves_prefix_and_initializes_only_the_owned_fields() {
    let mut heap = Heap::default();
    heap.blocks.insert(RECORD - 4, vec![GUARD; 0x40 / 4]);
    let mut expected: Vec<u8> = (0..0x40).map(|i| heap.byte(RECORD - 4 + i, 0)).collect();
    let writes = [
        (0x14, 0xffff_fff0),
        (0x18, u32::MAX),
        (0x1c, 0),
        (0x20, 0),
        (0x28, 0),
        (0x2c, 0),
        (0x30, 0),
        (0x34, 0x10),
        (0x24, IMAGE + 0x392a8),
    ];
    for (offset, value) in writes {
        let at = offset as usize + 4;
        expected[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    assert_eq!(construct_record_d710(&mut heap, RECORD, IMAGE), RECORD);
    let actual: Vec<u8> = (0..0x40).map(|i| heap.byte(RECORD - 4 + i, 0)).collect();
    assert_eq!(actual, expected);
    let mut host = Host::default();
    let mut fs = 0x1234;
    destroy_record_6d20(&mut heap, &mut fs, RECORD, IMAGE, &mut host).unwrap();
    let after: Vec<u8> = (0..0x40).map(|i| heap.byte(RECORD - 4 + i, 0)).collect();
    assert_eq!(after, expected);
    assert!(host.deletes.is_empty());
    assert_eq!(fs, 0x1234);
}

#[test]
fn destruction_replaces_the_table_before_deleting_and_clears_only_after_return() {
    for fail in [false, true] {
        let mut heap = Heap::default();
        heap.blocks.insert(RECORD, vec![GUARD; 0x38 / 4]);
        heap.blocks.insert(ALLOCATION, vec![GUARD]);
        construct_record_d710(&mut heap, RECORD, IMAGE);
        for (offset, value) in [
            (0x24, 0xdead_beef),
            (0x28, 2),
            (0x2c, 3),
            (0x30, ALLOCATION),
        ] {
            heap.set_word(RECORD + offset, value, 0);
        }
        let mut host = Host {
            fail,
            ..Host::default()
        };
        let mut fs = 7;
        let result = destroy_record_6d20(&mut heap, &mut fs, RECORD, IMAGE, &mut host);
        assert_eq!(
            host.deletes,
            [(ALLOCATION, 0x6d32, [IMAGE + 0x392a8, 2, 3, ALLOCATION])]
        );
        assert_eq!(fs, 7);
        assert_eq!(heap.word(RECORD, 0), GUARD);
        assert_eq!(heap.word(RECORD + 0x34, 0), 0x10);
        if fail {
            assert_eq!(result, Err(HallwayPrepareError::Exception("delete")));
            assert_eq!(heap.word(RECORD + 0x30, 0), ALLOCATION);
            assert!(heap.blocks.contains_key(&ALLOCATION));
        } else {
            assert_eq!(result, Ok(()));
            for offset in [0x28, 0x2c, 0x30] {
                assert_eq!(heap.word(RECORD + offset, 0), 0);
            }
            assert!(!heap.blocks.contains_key(&ALLOCATION));
        }
    }
}

#[test]
fn a_fault_keeps_prior_stores_and_does_not_partially_write_a_dword() {
    let mut heap = Heap::default();
    heap.blocks.insert(RECORD, vec![GUARD; 7]);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        construct_record_d710(&mut heap, RECORD + 1, IMAGE)
    }));
    let panic = result.unwrap_err();
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or("");
    assert!(message.contains("0xd720"), "{message}");
    assert_eq!(heap.byte(RECORD + 0x15, 0), 0xf0);
    for offset in 0x16..0x19 {
        assert_eq!(heap.byte(RECORD + offset, 0), 0xff);
    }
    let guard = GUARD.to_le_bytes();
    for offset in 0x19..0x1c {
        assert_eq!(heap.byte(RECORD + offset, 0), guard[offset as usize % 4]);
    }
}

#[test]
fn table_is_the_last_store() {
    let mut heap = Heap::default();
    for offset in (0..0x38).step_by(4).filter(|offset| *offset != 0x24) {
        heap.blocks.insert(RECORD + offset, vec![GUARD]);
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        construct_record_d710(&mut heap, RECORD, IMAGE)
    }));
    let panic = result.unwrap_err();
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or("");
    assert!(message.contains("0xd73d"), "{message}");
    assert_eq!(heap.word(RECORD + 0x34, 0), 0x10);
    for offset in [0x1c, 0x20, 0x28, 0x2c, 0x30] {
        assert_eq!(heap.word(RECORD + offset, 0), 0);
    }
    assert_eq!(heap.word(RECORD + 0x10, 0), GUARD);
}
