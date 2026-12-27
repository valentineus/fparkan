use super::*;
use crate::arealmap::hallway_prepare::{
    prepare_hallway_9ef0, HallwayPrepareError, HallwayPrepareFrame, HallwayPrepareHost,
};
use std::collections::BTreeMap;

const IMAGE: u32 = 0x1000_0000;
const HALL: u32 = 0x2000;
const ARRAY: u32 = 0x4000;
const SOURCE: u32 = 0x5000;
const TABLE: u32 = 0x6000;
const DATA: u32 = 0x8000;
const FRAME: u32 = 0x10000;
const ROWS: u32 = 0x12000;
const GUARD: u32 = 0xcccc_cccc;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x14000,
    seh: 0x1234,
};

#[derive(Default)]
struct Memory {
    next: u32,
    owned: BTreeMap<u32, u32>,
    events: Vec<(bool, u32, u32)>,
    fail: bool,
}

impl PlayerRowMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.events.push((true, bytes, site));
        if std::mem::take(&mut self.fail) {
            return 0;
        }
        self.next += 1;
        let base = 0x20000 + self.next * 0x1000;
        assert!(heap
            .blocks
            .insert(base, vec![GUARD; bytes.div_ceil(4) as usize])
            .is_none());
        assert!(self.owned.insert(base, bytes).is_none());
        base
    }

    fn delete(&mut self, heap: &mut Heap, base: u32, site: u32) -> u32 {
        self.events.push((false, base, site));
        self.owned.remove(&base).expect("owned nested buffer");
        heap.blocks.remove(&base).expect("mapped nested buffer");
        0
    }
}

fn setup() -> (Heap, Memory) {
    let mut heap = Heap::default();
    heap.blocks.insert(HALL, vec![0; 0x58 / 4]);
    heap.blocks.insert(ARRAY, vec![GUARD; 5 * 0x38 / 4]);
    heap.blocks.insert(SOURCE, vec![GUARD; 2 * 0x38 / 4]);
    heap.blocks.insert(TABLE, vec![0; 5]);
    heap.blocks.insert(IMAGE + 0x392a8, vec![0; 4]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    for message in [0x3d23c, 0x3d264, 0x3d27c] {
        heap.blocks.insert(IMAGE + message, vec![0]);
    }
    for (offset, value) in [(4, 0), (8, 5), (0xc, ARRAY), (0x10, 2)] {
        heap.set_word(HALL + 0x44 + offset, value, 0);
    }
    heap.set_word(HALL + 0x44, TABLE, 0);
    for (offset, value) in [(4, 0x2b30), (8, 0x4940), (0x10, 0xc8c0)] {
        heap.set_word(TABLE + offset, IMAGE + value, 0);
    }
    heap.set_word(IMAGE + 0x392a8 + 8, IMAGE + 0x4940, 0);
    heap.set_word(IMAGE + 0x392a8 + 0xc, IMAGE + 0x4990, 0);
    for i in 0..5 {
        let data = DATA + i * 0x100;
        heap.blocks.insert(data, vec![GUARD; 8]);
        init_record(&mut heap, ARRAY + i * 0x38, i + 1, data, i % 3);
    }
    for i in 0..2 {
        let data = DATA + 0x500 + i * 0x100;
        heap.blocks.insert(data, vec![0x100 + i; 8]);
        init_record(&mut heap, SOURCE + i * 0x38, 10 + i, data, 2);
    }
    (heap, Memory::default())
}

fn init_record(heap: &mut Heap, record: u32, tag: u32, data: u32, count: u32) {
    for i in 0..9 {
        heap.set_word(record + i * 4, tag * 16 + i, 0);
    }
    for (offset, value) in [
        (0x24, IMAGE + 0x392a8),
        (0x28, count),
        (0x2c, 2),
        (0x30, data),
        (0x34, 16),
    ] {
        heap.set_word(record + offset, value, 0);
    }
    for i in 0..count * 4 {
        heap.set_word(data + i * 4, tag * 100 + i, 0);
    }
}

fn check_record(heap: &Heap, record: u32, tag: u32, count: u32, data: u32) {
    for i in 0..9 {
        assert_eq!(heap.word(record + i * 4, 0), tag * 16 + i);
    }
    for (offset, expected) in [
        (0x24, IMAGE + 0x392a8),
        (0x28, count),
        (0x2c, 2),
        (0x30, data),
        (0x34, 16),
    ] {
        assert_eq!(heap.word(record + offset, 0), expected);
    }
    for i in 0..count * 4 {
        assert_eq!(heap.word(data + i * 4, 0), tag * 100 + i);
    }
}

#[test]
fn insertion_shifts_deep_records_and_retains_each_destination_buffer() {
    let (mut heap, mut memory) = setup();
    heap.set_word(HALL + 0x48, 3, 0);
    assert_eq!(
        insert_hallway_records_c8c0(&mut heap, HALL + 0x44, SOURCE, 2, 1, CALL, &mut memory),
        Ok(5)
    );
    assert_eq!(heap.word(HALL + 0x48, 0), 5);
    for (i, tag, count) in [(0, 1, 0), (1, 10, 2), (2, 11, 2), (3, 2, 1), (4, 3, 2)] {
        check_record(&heap, ARRAY + i * 0x38, tag, count, DATA + i * 0x100);
    }
    assert!(memory.events.is_empty());
}

#[test]
fn growth_of_nested_buffer_uses_4940_and_propagates_allocation_failure() {
    for fail in [false, true] {
        let (mut heap, mut memory) = setup();
        let dest = ARRAY;
        heap.set_word(dest + 0x2c, 0, 0);
        heap.set_word(dest + 0x30, 0, 0);
        memory.fail = fail;
        let result = insert_hallway_records_c8c0(
            &mut heap,
            HALL + 0x44,
            SOURCE,
            1,
            u32::MAX,
            CALL,
            &mut memory,
        );
        assert_eq!(memory.events, [(true, 288, 0x4d55)]);
        if fail {
            assert!(matches!(result, Err(HallwayRecordsError::Exception(_))));
            assert_eq!(heap.word(HALL + 0x48, 0), 0);
            assert_eq!(heap.word(dest + 0x30, 0), 0);
        } else {
            assert_eq!(result, Ok(1));
            let data = heap.word(dest + 0x30, 0);
            assert_eq!(heap.word(dest + 0x28, 0), 2);
            assert_eq!(heap.word(dest + 0x2c, 0), 18);
            for i in 0..8 {
                assert_eq!(heap.word(data + i * 4, 0), 1000 + i);
            }
        }
    }
}

#[test]
fn invalid_position_and_unported_calls_stop_at_their_native_boundaries() {
    let (mut heap, mut memory) = setup();
    assert!(matches!(
        insert_hallway_records_c8c0(&mut heap, HALL + 0x44, SOURCE, 1, 1, CALL, &mut memory),
        Err(HallwayRecordsError::Exception(_))
    ));
    assert_eq!(
        insert_hallway_records_c8c0(&mut heap, HALL + 0x44, SOURCE, 6, 0, CALL, &mut memory),
        Err(HallwayRecordsError::Unported {
            site: 0xcae1,
            target: IMAGE + 0xd750
        })
    );
    heap.set_word(IMAGE + 0x392a8 + 0xc, 0xdead_beef, 0);
    assert_eq!(
        insert_hallway_records_c8c0(&mut heap, HALL + 0x44, SOURCE, 1, 0, CALL, &mut memory),
        Err(HallwayRecordsError::Unported {
            site: 0xca5b,
            target: 0xdead_beef
        })
    );
    heap.set_word(IMAGE + 0x392a8 + 0xc, IMAGE + 0x4990, 0);
    heap.set_word(IMAGE + 0x392a8 + 8, 0xdead_beef, 0);
    heap.set_word(ARRAY + 0x2c, 0, 0);
    assert_eq!(
        insert_hallway_records_c8c0(&mut heap, HALL + 0x44, SOURCE, 1, 0, CALL, &mut memory),
        Err(HallwayRecordsError::Unported {
            site: 0x49a7,
            target: 0xdead_beef
        })
    );
    assert!(memory.events.is_empty());
}

struct Host(Memory);

impl HallwayPrepareHost for Host {
    type Exception = [u32; 6];

    fn insert_c8c0(
        &mut self,
        heap: &mut Heap,
        _: &mut u32,
        receiver: u32,
        method: u32,
        record: u32,
        count: u32,
        index: u32,
    ) -> Result<u32, HallwayPrepareError<Self::Exception>> {
        assert_eq!(method, IMAGE + 0xc8c0);
        insert_hallway_records_c8c0(heap, receiver, record, count, index, CALL, &mut self.0)
            .map_err(|error| match error {
                HallwayRecordsError::Exception(value) => HallwayPrepareError::Exception(value),
                HallwayRecordsError::Unported { site, target } => {
                    HallwayPrepareError::Unported { site, target }
                }
            })
    }

    fn delete_2e1ce(
        &mut self,
        heap: &mut Heap,
        _: &mut u32,
        allocation: u32,
        site: u32,
    ) -> Result<(), HallwayPrepareError<Self::Exception>> {
        self.0.delete(heap, allocation, site);
        Ok(())
    }
}

#[test]
fn prepare_repeats_on_the_same_owner_after_clearing_the_logical_size() {
    let (mut heap, memory) = setup();
    heap.blocks.insert(FRAME, vec![GUARD; 0x90 / 4]);
    heap.blocks.insert(ROWS, vec![GUARD; 3 * 0x5c / 4]);
    let sp = FRAME + 0x80;
    heap.set_word(sp, 0x1234, 0);
    heap.set_word(HALL + 0x20, 3, 0);
    heap.set_word(HALL + 0x28, ROWS, 0);
    heap.set_word(ROWS + 0x10, 1, 0);
    heap.set_word(ROWS + 0x5c + 0x10, 0, 0);
    heap.set_word(ROWS + 2 * 0x5c + 0x10, 0x20000, 0);
    let frame = HallwayPrepareFrame {
        image: IMAGE,
        esp: sp,
        ebx: 1,
        esi: 2,
        edi: 3,
        ebp: 4,
    };
    let mut fs = CALL.seh;
    let mut host = Host(memory);
    for selected in [
        [true, false, true],
        [false, true, false],
        [false, false, false],
    ] {
        for (i, selected) in selected.into_iter().enumerate() {
            heap.set_word(ROWS + i as u32 * 0x5c + 0x10, u32::from(selected), 0);
        }
        prepare_hallway_9ef0(&mut heap, &mut fs, HALL, frame, &mut host).unwrap();
        let mut next = 0;
        for (i, selected) in selected.into_iter().enumerate() {
            let expected = if selected {
                let index = next;
                assert_eq!(heap.word(ARRAY + index * 0x38, 0), i as u32);
                next += 1;
                index
            } else {
                u32::MAX
            };
            assert_eq!(heap.word(ROWS + i as u32 * 0x5c + 0x58, 0), expected);
        }
        assert_eq!(heap.word(HALL + 0x48, 0), next);
        assert_eq!(heap.word(HALL + 0x4c, 0), 5);
        assert_eq!(heap.word(HALL + 0x50, 0), ARRAY);
        assert_eq!(fs, CALL.seh);
    }
    assert!(host.0.events.is_empty());
}
