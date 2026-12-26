use super::*;

mod native;

const IMAGE: u32 = 0x1000_0000;
const START: u32 = IMAGE + 0x55228;
const FLAG: u32 = IMAGE + 0x555e0;
const WORLD: u32 = IMAGE + 0x55560;

fn guarded() -> Heap {
    let mut heap = Heap::default();
    let words = (0..0x3c0 / 4)
        .map(|i| (i as u32).wrapping_mul(0x9e37_79b9) ^ 0xa55a_c33c)
        .collect();
    heap.blocks.insert(START, words);
    heap.set_byte(FLAG, 0, 0);
    heap
}

fn expected_initialized(heap: &mut Heap, world: u32) {
    heap.set_word(WORLD, world, 0);
    for offset in (0x55398..0x55498).step_by(4) {
        heap.set_word(IMAGE + offset, 0, 0);
    }
    heap.set_word(IMAGE + 0x55380, 0x14, 0);
    for offset in (0x55234..0x55374).step_by(0x10) {
        heap.set_byte(IMAGE + offset, 0, 0);
    }
    heap.set_byte(FLAG, 1, 0);
}

#[test]
fn initialize_cache_release_and_repeat_preserve_the_full_global_range() {
    let mut heap = guarded();
    let initial = heap.clone();
    let mut expected = heap.clone();
    expected_initialized(&mut expected, 0x1234_5678);
    let mut calls = 0;
    let eax = init_world_f980(&mut heap, IMAGE, 0xaabb_ccdd, |heap| {
        calls += 1;
        assert_eq!(heap, &initial);
        0x1234_5678
    });
    assert_eq!((eax, calls), (IMAGE + 0x55374, 1));
    assert_eq!(heap, expected);

    for flag in [1, 0x80, 0xff] {
        heap.set_byte(FLAG, flag, 0);
        let before = heap.clone();
        let eax = init_world_f980(&mut heap, IMAGE, 0xaabb_ccdd, |_| panic!("cached world"));
        assert_eq!(eax, 0xaabb_cc00 | u32::from(flag));
        assert_eq!(heap, before);
    }
    expected.set_word(WORLD, 0, 0);
    expected.set_byte(FLAG, 0, 0);
    assert_eq!(release_world_fa60(&mut heap, IMAGE), 0);
    assert_eq!(heap, expected);
    assert_eq!(init_world_f980(&mut heap, IMAGE, 0, |_| 0), IMAGE + 0x55374);
    expected_initialized(&mut expected, 0);
    assert_eq!(heap, expected);
}

#[test]
fn release_with_clear_flag_preserves_a_nonzero_borrowed_pointer() {
    let mut heap = guarded();
    heap.set_word(WORLD, 0x7654_3210, 0);
    let before = heap.clone();
    assert_eq!(release_world_fa60(&mut heap, IMAGE), 0);
    assert_eq!(heap, before);
}

#[test]
fn get_world_observes_pristine_globals_and_its_mutations_are_retained() {
    let mut heap = guarded();
    let mut expected = heap.clone();
    expected.set_word(IMAGE + 0x55384, 0x1122_3344, 0);
    expected_initialized(&mut expected, 0x5566_7788);
    let eax = init_world_f980(&mut heap, IMAGE, 0, |heap| {
        assert_eq!(heap.byte(FLAG, 0), 0);
        heap.set_word(IMAGE + 0x55384, 0x1122_3344, 0);
        heap.set_word(WORLD, 0xdead_beef, 0);
        0x5566_7788
    });
    assert_eq!(eax, IMAGE + 0x55374);
    assert_eq!(heap, expected);
}
