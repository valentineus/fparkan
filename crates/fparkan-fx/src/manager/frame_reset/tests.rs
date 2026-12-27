use super::*;

const MANAGER: u32 = 0x1000;
const SLOTS: u32 = 0x2000;
const FIRST: u32 = 0x3000;
const SECOND: u32 = 0x4000;

fn fixture(count: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(MANAGER, vec![0xa5a5_a5a5; 0xb0 / 4]);
    heap.blocks.insert(SLOTS, vec![FIRST, SECOND, FIRST]);
    heap.blocks.insert(FIRST, vec![0x7979_7979; 0x148 / 4]);
    heap.blocks.insert(SECOND, vec![0x8181_8181; 0x148 / 4]);
    heap.set_word(MANAGER + 0x48, SLOTS, 0);
    heap.set_word(MANAGER + 0x4c, count, 0);
    heap
}

#[test]
fn clears_only_the_instance_bytes_and_manager_bit() {
    for (count, flags) in [
        (0, 0),
        (1, 4),
        (2, 0xffff_ffff),
        (3, 0x8000_0004),
        (3, 0x1234_5678),
    ] {
        let mut heap = fixture(count);
        heap.set_word(MANAGER + 0xa8, flags, 0);
        let mut expected = heap.clone();
        if count >= 1 {
            expected.set_byte(FIRST + 0x145, 0, 0);
        }
        if count >= 2 {
            expected.set_byte(SECOND + 0x145, 0, 0);
        }
        expected.set_word(MANAGER + 0xa8, flags & !4, 0);
        assert_eq!(reset_4d50(&mut heap, MANAGER), Ok(flags & !4));
        assert_eq!(heap, expected);
    }
}

#[test]
fn count_and_array_are_reread_after_each_store() {
    let mut heap = fixture(3);
    // The first instance's +145 byte aliases the low byte of the count.
    heap.set_word(SLOTS, MANAGER + 0x4c - 0x145, 0);
    let mut expected = heap.clone();
    expected.set_byte(MANAGER + 0x4c, 0, 0);
    expected.set_word(MANAGER + 0xa8, 0xa5a5_a5a5 & !4, 0);
    assert_eq!(reset_4d50(&mut heap, MANAGER), Ok(0xa5a5_a5a1));
    assert_eq!(heap, expected);

    let mut heap = fixture(2);
    heap.blocks.insert(0x2100, vec![0; 0x90 / 4]);
    heap.set_word(MANAGER + 0x48, 0x2188, 0);
    heap.set_word(0x2188, MANAGER + 0x48 - 0x145, 0);
    heap.set_word(0x2104, SECOND, 0);
    let mut expected = heap.clone();
    expected.set_byte(MANAGER + 0x48, 0, 0);
    expected.set_byte(SECOND + 0x145, 0, 0);
    expected.set_word(MANAGER + 0xa8, 0xa5a5_a5a5 & !4, 0);
    assert_eq!(reset_4d50(&mut heap, MANAGER), Ok(0xa5a5_a5a1));
    assert_eq!(heap, expected);
}

#[test]
fn unsigned_count_and_faults_leave_prior_writes_visible() {
    let mut heap = fixture(0x8000_0000);
    heap.set_word(SLOTS + 4, 0, 0);
    let mut expected = heap.clone();
    expected.set_byte(FIRST + 0x145, 0, 0);
    assert_eq!(
        reset_4d50(&mut heap, MANAGER),
        Err(TransformError::Write {
            rva: 0x4d66,
            address: 0x145,
        })
    );
    assert_eq!(heap, expected);

    let mut heap = fixture(0);
    heap.blocks.remove(&MANAGER);
    heap.blocks.insert(MANAGER + 0x4c, vec![0]);
    assert_eq!(
        reset_4d50(&mut heap, MANAGER),
        Err(TransformError::Read {
            rva: 0x4d73,
            address: MANAGER + 0xa8,
        })
    );
}
