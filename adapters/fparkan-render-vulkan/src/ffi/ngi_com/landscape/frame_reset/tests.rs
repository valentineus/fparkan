use super::*;
use crate::ffi::ngi_com::landscape::effect_host::create_landscape_effect_ede6;

const LAND: u32 = 0x3800_0000;
const EFFECT: u32 = 0x3900_0000;
const SLOTS: u32 = 0x3a00_0000;
const FIRST: u32 = 0x3b00_0000;
const SECOND: u32 = 0x3c00_0000;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(LAND, vec![0xa5a5_a5a5; 0x7d40 / 4]);
    create_landscape_effect_ede6(&mut heap, LAND, LAND + 4, |heap, bytes, site| {
        assert_eq!((bytes, site), (0xb8, 0x140c5));
        heap.blocks.insert(EFFECT, vec![0xbaad_f00d; 0xb8 / 4]);
        EFFECT
    });
    heap.blocks.insert(SLOTS, vec![FIRST, SECOND]);
    heap.blocks.insert(FIRST, vec![0x7777_7777; 0x148 / 4]);
    heap.blocks.insert(SECOND, vec![0x8888_8888; 0x148 / 4]);
    heap.set_word(LAND + 0x284, 3, 0);
    heap.set_word(EFFECT + 0x48, SLOTS, 0);
    heap.set_word(EFFECT + 0x4c, 2, 0);
    heap.set_word(EFFECT + 0xa8, 0xffff_fffe, 0);
    heap
}

#[test]
fn live_effect_table_clears_both_owners_in_order() {
    let mut heap = fixture();
    let mut expected = heap.clone();
    expected.set_word(LAND + 0x7c20, 0, 0);
    for i in 0..3 {
        expected.set_byte(LAND + 0x5558 + i, 0, 0);
    }
    expected.set_byte(FIRST + 0x145, 0, 0);
    expected.set_byte(SECOND + 0x145, 0, 0);
    expected.set_word(EFFECT + 0xa8, 0xffff_fffa, 0);
    assert_eq!(reset_16640(&mut heap, LAND + 0x13c), Ok(0xffff_fffa));
    assert_eq!(heap, expected);
}

#[test]
fn unknown_slot_and_effect_fault_leave_landscape_writes_visible() {
    let mut heap = fixture();
    let table = 0x3d00_0000;
    heap.blocks.insert(table, vec![0; 0x4c / 4]);
    heap.set_word(table + 0x48, 0x1234_5678, 0);
    heap.set_word(EFFECT, table, 0);
    let mut expected = heap.clone();
    expected.set_word(LAND + 0x7c20, 0, 0);
    for i in 0..3 {
        expected.set_byte(LAND + 0x5558 + i, 0, 0);
    }
    assert_eq!(
        reset_16640(&mut heap, LAND + 0x13c),
        Err(ResetError::Call {
            rva: 0x13444,
            address: 0x1234_5678
        })
    );
    assert_eq!(heap, expected);

    heap.set_word(EFFECT, EFFECT_IMAGE + 0x1e478, 0);
    heap.set_word(SLOTS + 4, 0, 0);
    expected.set_word(EFFECT, EFFECT_IMAGE + 0x1e478, 0);
    expected.set_word(SLOTS + 4, 0, 0);
    expected.set_byte(FIRST + 0x145, 0, 0);
    assert_eq!(
        reset_16640(&mut heap, LAND + 0x13c),
        Err(ResetError::Effect(TransformError::Write {
            rva: 0x4d66,
            address: 0x145
        }))
    );
    assert_eq!(heap, expected);
}
