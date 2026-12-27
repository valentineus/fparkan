use super::*;
use crate::landscape::frame_prepare::bounds::transforms::FastProcStack;

const FRAME: u32 = 0x4000_0000;
const RECEIVER: u32 = 0x5000_0000;
const BOUNDS: u32 = 0x6000_0000;
const OUTPUT: u32 = 0x7000_0000;
const IMAGE: u32 = 0x1000_0000;
const TABLE: u32 = 0x8000_0000;

fn fixture(selector: u16) -> (Heap, [u32; 0x6a4 / 4], FrameBoundsCall) {
    let mut heap = Heap::default();
    let receiver: Vec<u32> = (0..0x12c / 4).map(|i| 0x1234_0000 + i).collect();
    heap.blocks.insert(RECEIVER, receiver);
    let mut bounds = vec![0xabab_abab; 0x6c / 4];
    bounds[0x68 / 4] = (u32::from(selector) << 16) | 0xabcd;
    heap.blocks.insert(BOUNDS, bounds);
    heap.blocks.insert(OUTPUT, vec![0xdead_beef]);
    heap.blocks.insert(IMAGE + 0x640f8, vec![TABLE]);
    let mut table = vec![0; 0xa4 / 4];
    table[0x80 / 4] = 0x1001_cbf0;
    table[0xa0 / 4] = 0x1001_cd70;
    heap.blocks.insert(TABLE, table);
    let frame = [0x9876_5432; 0x6a4 / 4];
    let call = FrameBoundsCall {
        receiver: RECEIVER,
        arguments: [0x1111, 0x2222, OUTPUT, BOUNDS],
    };
    (heap, frame, call)
}

fn no_fast(_: &mut dyn BoundsMemory, _: FastProcCall) -> Result<u32, LightError> {
    panic!("unexpected FastProc call")
}

#[test]
fn selectors_follow_the_jump_table_and_leave_other_state_unchanged() {
    for selector in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, u16::MAX] {
        let (mut heap, mut frame, mut call) = fixture(selector);
        let mut expected = heap.clone();
        let old_frame = frame;
        let mut fast_calls = Vec::new();
        let result = planes_572fa(
            &mut call,
            OUTPUT,
            IMAGE,
            FRAME,
            &mut frame,
            &mut heap,
            |_, fast| {
                fast_calls.push(fast);
                Ok(0x1234_5678)
            },
        );
        if matches!(selector, 2 | 4 | 8) {
            assert_eq!(
                fast_calls,
                [FastProcCall {
                    slot: if selector == 2 { 0x80 } else { 0xa0 },
                    target: if selector == 2 {
                        0x1001_cbf0
                    } else {
                        0x1001_cd70
                    },
                    ecx: RECEIVER + 0x9c,
                    edx: 0xabab_abab,
                    stack: if selector == 2 {
                        FastProcStack::Transform {
                            source: RECEIVER + 0xe4,
                            stride: 12,
                            count: 6,
                        }
                    } else {
                        FastProcStack::Local {
                            scale: BOUNDS + 0x5c,
                            source: RECEIVER + 0xe4,
                            stride: 12,
                            count: 6,
                        }
                    },
                }]
            );
        } else {
            assert!(fast_calls.is_empty());
            if selector == 1 {
                let words = expected.blocks.get_mut(&RECEIVER).unwrap();
                for i in 0..18 {
                    words[0x9c / 4 + i] = words[0xe4 / 4 + i];
                }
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
        assert_eq!(heap, expected, "selector={selector}");
        assert_eq!(frame, old_frame);
    }
}

#[test]
fn selector_one_reloads_point_slot_and_reads_plane_argument_after_the_store() {
    let (mut heap, mut frame, mut call) = fixture(1);
    call.arguments[1] = 0;
    call.arguments[2] = FRAME - 0xc;
    let result = planes_572fa(
        &mut call, OUTPUT, IMAGE, FRAME, &mut frame, &mut heap, no_fast,
    );
    assert_eq!(call.arguments[1], RECEIVER + 0x9c);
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
        planes_572fa(&mut call, OUTPUT, IMAGE, FRAME, &mut frame, &mut heap, no_fast),
        Ok(PlanesPrepared::Returned {
            arguments: call.arguments,
        })
    );
    assert_eq!(heap.blocks[&OUTPUT][0], RECEIVER + 0x9c);
}

#[test]
fn helpers_use_saved_edi_and_read_the_plane_argument_after_the_store() {
    for selector in [2, 4, 8] {
        let (mut heap, mut frame, mut call) = fixture(selector);
        // The saved EDI points at argument 2. The helper changes argument 3.
        let saved_edi = FRAME - 0xc;
        let result = planes_572fa(
            &mut call,
            saved_edi,
            IMAGE,
            FRAME,
            &mut frame,
            &mut heap,
            |memory, _| {
                memory.write_word(FRAME - 8, OUTPUT, 0x1234)?;
                memory.write_word(FRAME - 0xc, 0, 0x1234)?;
                Ok(0xffff_ffff)
            },
        );
        assert_eq!(call.arguments[1], RECEIVER + 0x9c);
        assert_eq!(call.arguments[2], OUTPUT);
        assert_eq!(
            result,
            Ok(PlanesPrepared::Continue {
                receiver: RECEIVER,
                arguments: call.arguments,
            })
        );
        assert_eq!(heap.blocks[&OUTPUT][0], 0xdead_beef);
    }
}

#[test]
fn helper_or_point_store_failure_keeps_prior_writes() {
    for fail_in_helper in [false, true] {
        let (mut heap, mut frame, mut call) = fixture(2);
        let helper_error = LightError::MissingBinding {
            rva: 0x5790b,
            receiver: TABLE,
            slot: 0x80,
        };
        let result = planes_572fa(
            &mut call,
            0x9000_0000,
            IMAGE,
            FRAME,
            &mut frame,
            &mut heap,
            |memory, _| {
                memory.write_word(OUTPUT, 0x1234_5678, 0x1234)?;
                memory.write_word(FRAME - 0xc, 0x9876_5432, 0x1234)?;
                memory.write_word(FRAME - 8, 0x7654_3210, 0x1234)?;
                if fail_in_helper {
                    Err(helper_error.clone())
                } else {
                    Ok(0)
                }
            },
        );
        assert_eq!(
            result,
            if fail_in_helper {
                Err(helper_error)
            } else {
                Err(LightError::Write {
                    rva: 0x57370,
                    address: 0x9000_0000,
                })
            }
        );
        assert_eq!(heap.blocks[&OUTPUT][0], 0x1234_5678);
        assert_eq!(call.arguments[1], 0x9876_5432);
        assert_eq!(call.arguments[2], 0x7654_3210);
    }
}

#[test]
fn missing_fastproc_global_stops_before_the_point_store() {
    for (selector, rva) in [(2, 0x578ff), (4, 0x5793b), (8, 0x5793b)] {
        let (mut heap, mut frame, mut call) = fixture(selector);
        heap.blocks.remove(&(IMAGE + 0x640f8));
        let before = heap.clone();
        assert_eq!(
            planes_572fa(&mut call, OUTPUT, IMAGE, FRAME, &mut frame, &mut heap, no_fast),
            Err(LightError::Read {
                rva,
                address: IMAGE + 0x640f8,
            })
        );
        assert_eq!(heap, before);
    }
}

#[test]
fn missing_third_word_keeps_the_first_two_stores() {
    let (mut heap, mut frame, mut call) = fixture(1);
    heap.blocks.get_mut(&RECEIVER).unwrap().truncate(0xec / 4);
    let before = heap.clone();
    assert_eq!(
        planes_572fa(&mut call, OUTPUT, IMAGE, FRAME, &mut frame, &mut heap, no_fast),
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
