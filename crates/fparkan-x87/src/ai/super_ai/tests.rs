use super::*;

mod native;

const BASE: u32 = 0x10000;
const OBJECT: u32 = BASE + 8;
const IMAGE: u32 = 0x1000_0000;

fn guarded() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, vec![0xa55a_c33c; 0x880 / 4]);
    heap
}

fn expected_container(heap: &mut Heap, object: u32, vtable: u32) {
    heap.set_word(object, IMAGE + vtable, 0);
    for offset in [4, 8, 0xc] {
        heap.set_word(object + offset, 0, 0);
    }
    heap.set_word(object + 0x10, 0x10, 0);
}

fn expected_research_context(heap: &mut Heap, object: u32) {
    expected_container(heap, object + 0x10, 0x344bc);
    expected_container(heap, object + 0x24, 0x344cc);
    expected_container(heap, object + 0x7c0, 0x344dc);
    for offset in [
        0x364, 0x368, 0x36c, 0x370, 0x374, 0x378, 0x37c, 0x388, 0x3bc,
    ] {
        heap.set_word(object + offset, 0, 0);
    }
    heap.set_word(object + 0x380, 2, 0);
    heap.set_word(object + 0x38c, 0x442f_0000, 0);
    let research = object + 0x390;
    heap.set_word(research, IMAGE + 0x34684, 0);
    for offset in [4, 0xc, 0x10, 0x18, 0x1c, 0x20, 0x28] {
        heap.set_word(research + offset, 0, 0);
    }
    for offset in [0x14, 0x24, 0x25] {
        heap.set_byte(research + offset, 0, 0);
    }
    for index in 0..100 {
        heap.set_word(object + 0x38 + index * 4, u32::MAX, 0);
        heap.set_word(object + 0x1c8 + index * 4, u32::MAX, 0);
    }
    for index in 0..64 {
        let entry = object + 0x3c0 + index * 0x10;
        heap.set_word(entry, 0x3e2a_a64c, 0);
        heap.set_word(entry + 4, 0, 0);
        heap.set_word(entry + 8, 0, 0);
        heap.set_word(entry + 0xc, 1, 0);
    }
}

#[test]
fn base_constructors_return_this_and_preserve_guards() {
    let constructors: [(fn(&mut Heap, u32, u32) -> u32, u32); 3] = [
        (construct_02800, 0x34210),
        (construct_02820, 0x34268),
        (construct_02840, 0x34274),
    ];
    for (construct, table) in constructors {
        let mut heap = guarded();
        let mut expected = heap.clone();
        expected.set_word(OBJECT, IMAGE + table, 0);
        assert_eq!(construct(&mut heap, OBJECT, IMAGE), OBJECT);
        assert_eq!(heap, expected);
    }
    assert_eq!(identity_11510(0xdead_beef), 0xdead_beef);
}

#[test]
fn container_constructors_install_their_own_tables() {
    let constructors: [(fn(&mut Heap, u32, u32) -> u32, u32); 7] = [
        (construct_03bf0, 0x3429c),
        (construct_03c10, 0x342c0),
        (construct_03c30, 0x342d0),
        (construct_03c50, 0x342ec),
        (construct_06d00, 0x344bc),
        (construct_06d30, 0x344cc),
        (construct_06d70, 0x344dc),
    ];
    for (construct, table) in constructors {
        let mut heap = guarded();
        let mut expected = heap.clone();
        expected_container(&mut expected, OBJECT, table);
        assert_eq!(construct(&mut heap, OBJECT, IMAGE), OBJECT);
        assert_eq!(heap, expected);
    }
}

#[test]
fn embedded_containers_preserve_their_padding() {
    let mut heap = guarded();
    let mut expected = heap.clone();
    expected_container(&mut expected, OBJECT + 0x10, 0x3429c);
    expected_container(&mut expected, OBJECT + 0x24, 0x342d0);
    expected.set_word(OBJECT, 0, 0);
    expected.set_byte(OBJECT + 0x38, 1, 0);
    expected.set_byte(OBJECT + 0x39, 0, 0);
    assert_eq!(construct_11920(&mut heap, OBJECT, IMAGE), OBJECT);
    assert_eq!(heap, expected);
}

#[test]
fn research_context_initializes_all_tables_and_preserves_other_bytes() {
    let mut heap = guarded();
    let mut expected = heap.clone();
    expected_research_context(&mut expected, OBJECT);
    assert_eq!(construct_057f0(&mut heap, OBJECT, IMAGE), OBJECT);
    assert_eq!(heap, expected);
}

#[test]
fn super_ai_prefix_stops_before_the_first_clock() {
    for arg3 in [0, 0x1234_5678, u32::MAX] {
        let mut heap = guarded();
        let mut expected = heap.clone();
        expected.set_word(OBJECT, IMAGE + 0x341b8, 0);
        expected.set_word(OBJECT + 4, arg3, 0);
        expected.set_word(OBJECT + 8, 0, 0);
        expected_container(&mut expected, OBJECT + 0x18, 0x3429c);
        expected_container(&mut expected, OBJECT + 0x2c, 0x342d0);
        expected.set_byte(OBJECT + 0x40, 1, 0);
        expected.set_byte(OBJECT + 0x41, 0, 0);
        expected_research_context(&mut expected, OBJECT + 0x7c);
        expected.set_byte(OBJECT + 0x78, 0, 0);
        expected.set_word(OBJECT + 0x850, 0, 0);
        assert_eq!(prepare_super_ai_01000(&mut heap, OBJECT, IMAGE, arg3), arg3);
        assert_eq!(heap, expected);
    }
}
