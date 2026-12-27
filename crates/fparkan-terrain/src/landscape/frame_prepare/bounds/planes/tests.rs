use super::*;

const FRAME: u32 = 0x4000_0000;
const RECEIVER: u32 = 0x5000_0000;
const BOUNDS: u32 = 0x6000_0000;
const OUTPUT: u32 = 0x7000_0000;

fn fixture(selector: u16) -> (Heap, [u32; 0x6a4 / 4], FrameBoundsCall) {
    let mut heap = Heap::default();
    let receiver: Vec<u32> = (0..0x12c / 4).map(|i| 0x1234_0000 + i).collect();
    heap.blocks.insert(RECEIVER, receiver);
    let mut bounds = vec![0xabab_abab; 0x6c / 4];
    bounds[0x68 / 4] = (u32::from(selector) << 16) | 0xabcd;
    heap.blocks.insert(BOUNDS, bounds);
    heap.blocks.insert(OUTPUT, vec![0xdead_beef]);
    let frame = [0x9876_5432; 0x6a4 / 4];
    let call = FrameBoundsCall {
        receiver: RECEIVER,
        arguments: [0x1111, 0x2222, OUTPUT, BOUNDS],
    };
    (heap, frame, call)
}

#[test]
fn selectors_follow_the_jump_table_and_leave_other_state_unchanged() {
    for selector in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, u16::MAX] {
        let (mut heap, mut frame, call) = fixture(selector);
        let mut expected = heap.clone();
        let old_frame = frame;
        let result = planes_572fa(call, OUTPUT, FRAME, &mut frame, &mut heap);
        if matches!(selector, 2 | 4 | 8) {
            assert_eq!(
                result,
                Ok(PlanesPrepared::Helper {
                    entry: if selector == 2 { 0x578f0 } else { 0x57920 },
                    receiver: RECEIVER,
                    arguments: call.arguments,
                    points_slot: OUTPUT,
                })
            );
        } else {
            if selector == 1 {
                let words = expected.blocks.get_mut(&RECEIVER).unwrap();
                for i in 0..18 {
                    words[0x9c / 4 + i] = words[0xe4 / 4 + i];
                }
            }
            expected.blocks.get_mut(&OUTPUT).unwrap()[0] = RECEIVER + 0x9c;
            assert_eq!(
                result,
                Ok(PlanesPrepared::Continue {
                    receiver: RECEIVER,
                    arguments: call.arguments,
                })
            );
        }
        assert_eq!(heap, expected, "selector={selector}");
        assert_eq!(frame, old_frame);
    }
}

#[test]
fn selector_one_reloads_point_slot_and_reads_plane_argument_after_the_store() {
    let (mut heap, mut frame, mut call) = fixture(1);
    call.arguments[1] = 0;
    call.arguments[2] = FRAME - 0xc;
    let result = planes_572fa(call, OUTPUT, FRAME, &mut frame, &mut heap);
    call.arguments[1] = RECEIVER + 0x9c;
    assert_eq!(
        result,
        Ok(PlanesPrepared::Continue {
            receiver: RECEIVER,
            arguments: call.arguments,
        })
    );
    assert_eq!(heap.blocks[&OUTPUT][0], 0xdead_beef);
}

#[test]
fn default_selector_keeps_saved_edi_and_zero_plane_output_returns() {
    let (mut heap, mut frame, mut call) = fixture(3);
    call.arguments[1] = 0;
    call.arguments[2] = 0;
    assert_eq!(
        planes_572fa(call, OUTPUT, FRAME, &mut frame, &mut heap),
        Ok(PlanesPrepared::Returned {
            arguments: call.arguments,
        })
    );
    assert_eq!(heap.blocks[&OUTPUT][0], RECEIVER + 0x9c);
}

#[test]
fn missing_third_word_keeps_the_first_two_stores() {
    let (mut heap, mut frame, call) = fixture(1);
    heap.blocks.get_mut(&RECEIVER).unwrap().truncate(0xec / 4);
    let before = heap.clone();
    assert_eq!(
        planes_572fa(call, OUTPUT, FRAME, &mut frame, &mut heap),
        Err(LightError::Read {
            rva: 0x57345,
            address: RECEIVER + 0xec,
        })
    );
    let mut expected = before;
    let words = expected.blocks.get_mut(&RECEIVER).unwrap();
    words[0x9c / 4] = words[0xe4 / 4];
    words[0xa0 / 4] = words[0xe8 / 4];
    assert_eq!(heap, expected);
}
