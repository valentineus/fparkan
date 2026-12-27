use super::*;

const RECEIVER: u32 = 0x1000;
const EFFECT: u32 = 0x10000;
const TABLE: u32 = 0x20000;
const METHOD: u32 = 0x1000_4d50;

fn fixture(count: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(RECEIVER, vec![0xa5a5_a5a5; 0x7af0 / 4]);
    heap.blocks.insert(EFFECT, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0; 0x4c / 4]);
    heap.set_word(RECEIVER + 0x14c, count, 0);
    heap.set_word(RECEIVER + 0x7ab0, EFFECT, 0);
    heap.set_word(TABLE + 0x48, METHOD, 0);
    heap
}

#[test]
fn both_entries_clear_the_same_words_before_dispatch() {
    for count in [0, 1, 3, 0x8000_0000, u32::MAX] {
        for thunk in [false, true] {
            let mut heap = fixture(count);
            let mut expected = heap.clone();
            expected.set_word(RECEIVER + 0x7ae8, 0, 0);
            for i in 0..(count as i32).max(0) as u32 {
                expected.set_byte(RECEIVER + 0x5420 + i, 0, 0);
            }
            let dispatch = |heap: &mut Heap, effect, method| {
                assert_eq!((effect, method), (EFFECT, METHOD));
                assert_eq!(*heap, expected);
                heap.set_word(EFFECT, 0x1234_5678, 0);
                Some(Ok::<_, ()>(0x8765_4321))
            };
            let result = if thunk {
                reset_16640(&mut heap, RECEIVER + 4, dispatch)
            } else {
                reset_13410(&mut heap, RECEIVER, dispatch)
            };
            assert_eq!(result, Ok(0x8765_4321));
            expected.set_word(EFFECT, 0x1234_5678, 0);
            assert_eq!(heap, expected);
        }
    }
}

#[test]
fn effect_pointer_is_read_after_the_byte_loop() {
    let mut heap = fixture(0x2691);
    heap.set_word(RECEIVER + 0x7ab0, EFFECT + 4, 0);
    let mut expected = heap.clone();
    expected.set_word(RECEIVER + 0x7ae8, 0, 0);
    for i in 0..0x2691 {
        expected.set_byte(RECEIVER + 0x5420 + i, 0, 0);
    }
    assert_eq!(
        reset_13410(&mut heap, RECEIVER, |_, effect, method| {
            assert_eq!((effect, method), (EFFECT, METHOD));
            Some(Ok::<_, ()>(9))
        }),
        Ok(9)
    );
    assert_eq!(heap, expected);
}

#[test]
fn failed_dispatch_and_reads_preserve_completed_stores() {
    let mut heap = fixture(2);
    let mut expected = heap.clone();
    expected.set_word(RECEIVER + 0x7ae8, 0, 0);
    expected.set_byte(RECEIVER + 0x5420, 0, 0);
    expected.set_byte(RECEIVER + 0x5421, 0, 0);
    assert_eq!(
        reset_13410::<()>(&mut heap, RECEIVER, |_, _, _| None),
        Err(ResetError::Call {
            rva: 0x13444,
            address: METHOD
        })
    );
    assert_eq!(heap, expected);
    assert_eq!(
        reset_13410(&mut heap, RECEIVER, |_, _, _| Some(Err::<u32, _>(7))),
        Err(ResetError::Effect(7))
    );
    assert_eq!(heap, expected);

    heap.set_word(RECEIVER + 0x7ab0, 0, 0);
    expected.set_word(RECEIVER + 0x7ab0, 0, 0);
    assert_eq!(
        reset_13410::<()>(&mut heap, RECEIVER, |_, _, _| unreachable!()),
        Err(ResetError::Read {
            rva: 0x13442,
            address: 0
        })
    );
    assert_eq!(heap, expected);
}
