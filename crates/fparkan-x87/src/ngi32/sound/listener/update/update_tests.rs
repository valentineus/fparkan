use super::*;

const DEVICE: u32 = 0x3000_0000;
const FIRST: u32 = DEVICE + 0x100;
const SECOND: u32 = DEVICE + 0x200;
const THIRD: u32 = DEVICE + 0x300;

fn descriptor_word(words: &[u32; 20]) -> impl Fn(&Heap, u32, u32) -> u32 + '_ {
    |_, offset, _| words[(offset / 4) as usize]
}

fn fixture() -> (Heap, Sound) {
    let mut heap = Heap::default();
    heap.blocks.insert(DEVICE, vec![0; 0x100 / 4]);
    for address in [FIRST, SECOND, THIRD] {
        heap.blocks.insert(address, vec![0xeeee_eeee; 0x78 / 4]);
    }
    heap.set_word(DEVICE + 0x6c, FIRST, 0);
    heap.set_word(FIRST + 0x74, SECOND, 0);
    heap.set_word(SECOND + 0x74, THIRD, 0);
    heap.set_word(THIRD + 0x74, 0, 0);
    let sound = Sound {
        singleton_3a580: DEVICE,
        ..Sound::default()
    };
    (heap, sound)
}

#[test]
fn listener_update_copies_only_masked_words() {
    let mut descriptor = std::array::from_fn(|i| 0x7f80_0000 + i as u32);
    descriptor[1] = 0;
    let fields = [
        (2, 2, 6),
        (2, 3, 7),
        (2, 4, 8),
        (4, 5, 9),
        (4, 6, 10),
        (4, 7, 11),
        (8, 8, 12),
        (8, 9, 13),
        (8, 10, 14),
        (16, 11, 15),
        (16, 12, 16),
        (16, 13, 17),
        (32, 14, 19),
        (64, 15, 20),
        (128, 16, 22),
        (256, 17, 23),
        (512, 18, 24),
        (1024, 19, 25),
    ];
    for bits in 0..0x800 {
        let mask = bits | 0x8000_0000;
        let (mut heap, mut sound) = fixture();
        heap.set_word(SECOND + 8, 0, 0);
        let mut expected = heap.blocks[&SECOND].clone();
        for (bit, source, destination) in fields {
            if mask & bit != 0 {
                expected[destination] = descriptor[source];
            }
        }
        if mask & 1 != 0 {
            expected[2] = 0;
        }
        let eax = update_listener_d370(
            &mut heap,
            &mut sound,
            SECOND,
            mask,
            descriptor_word(&descriptor),
            |_, _, _, _| panic!("unexpected selection"),
        );
        assert_eq!(heap.blocks[&SECOND], expected, "mask {mask:08x}");
        assert_eq!(
            eax,
            if mask & 0x400 != 0 {
                descriptor[19]
            } else {
                mask
            }
        );
    }
}

#[test]
fn listener_update_selects_after_clearing_other_active_flags() {
    let (mut heap, mut sound) = fixture();
    heap.set_word(FIRST + 8, 0xa5, 0);
    heap.set_word(SECOND + 8, 0x40, 0);
    heap.set_word(THIRD + 8, 0x83, 0);
    let mut descriptor = [0; 20];
    descriptor[1] = 0x81;
    let mut calls = Vec::new();
    let eax = update_listener_d370(
        &mut heap,
        &mut sound,
        SECOND,
        1,
        descriptor_word(&descriptor),
        |heap, _, device, arg| {
            calls.push((device, arg));
            assert_eq!(heap.word(FIRST + 8, 0), 0xa4);
            assert_eq!(heap.word(SECOND + 8, 0), 0x40);
            assert_eq!(heap.word(THIRD + 8, 0), 0x82);
            assert_eq!(heap.word(SECOND + 0x54, 0), 0);
            0x8000_0001
        },
    );
    assert_eq!(eax, 1);
    assert_eq!(calls, [(DEVICE, SECOND)]);
    assert_eq!(heap.word(SECOND + 8, 0), 0x81);

    descriptor[1] = 0x80;
    let eax = update_listener_d370(
        &mut heap,
        &mut sound,
        SECOND,
        1,
        descriptor_word(&descriptor),
        |heap, _, device, arg| {
            calls.push((device, arg));
            assert_eq!(heap.word(SECOND + 8, 0), 0x81);
            0
        },
    );
    assert_eq!(eax, 1);
    assert_eq!(calls, [(DEVICE, SECOND), (DEVICE, 0)]);
    assert_eq!(heap.word(SECOND + 8, 0), 0x80);
}

#[test]
fn listener_update_reads_aliased_descriptor_in_instruction_order() {
    let (mut heap, mut sound) = fixture();
    let descriptor = SECOND + 4;
    heap.set_word(SECOND + 0xc, 0x1111, 0);
    heap.set_word(SECOND + 0x10, 0x2222, 0);
    heap.set_word(SECOND + 0x14, 0x3333, 0);
    let first = heap.word(descriptor + 8, 0);
    let second = heap.word(descriptor + 12, 0);
    let third = heap.word(descriptor + 16, 0);
    let eax = update_listener_d370(
        &mut heap,
        &mut sound,
        SECOND,
        2 | 4,
        |heap, offset, rva| heap.word(descriptor + offset, rva),
        |_, _, _, _| panic!("unexpected selection"),
    );
    assert_eq!(eax, 6);
    assert_eq!(heap.word(SECOND + 0x18, 0), first);
    assert_eq!(heap.word(SECOND + 0x1c, 0), second);
    assert_eq!(heap.word(SECOND + 0x20, 0), third);
    assert_eq!(heap.word(SECOND + 0x24, 0), first);
    assert_eq!(heap.word(SECOND + 0x28, 0), second);
    assert_eq!(heap.word(SECOND + 0x2c, 0), third);
}

#[test]
fn listener_update_reads_each_triple_in_instruction_order() {
    let (mut heap, mut sound) = fixture();
    let descriptor = SECOND + 0xc;
    heap.set_word(SECOND + 0x14, 0x1111, 0);
    heap.set_word(SECOND + 0x18, 0x2222, 0);
    heap.set_word(SECOND + 0x1c, 0x3333, 0);
    let eax = update_listener_d370(
        &mut heap,
        &mut sound,
        SECOND,
        2,
        |heap, offset, rva| heap.word(descriptor + offset, rva),
        |_, _, _, _| panic!("unexpected selection"),
    );
    assert_eq!(eax, 2);
    assert_eq!(heap.word(SECOND + 0x18, 0), 0x1111);
    assert_eq!(heap.word(SECOND + 0x1c, 0), 0x1111);
    assert_eq!(heap.word(SECOND + 0x20, 0), 0x3333);
}
