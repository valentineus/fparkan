use super::*;

const FRAME: u32 = 0x4000_0000;
const FRUSTUM: u32 = FRAME + 0x13c;
const RECT: u32 = 0x5000_0000;
const ONE: u32 = 0x3f80_0000;

fn dispatch() -> [u32; 197] {
    let mut dispatch = [0; 197];
    dispatch[0x30 / 4] = 0x1001_d6f0;
    dispatch[0x78 / 4] = 0x1001_d280;
    dispatch
}

#[test]
fn complete_bounds_keeps_builder_effects_before_a_slot_fault() {
    use super::ngi::bounds_572b0_ngi;
    use crate::frustum_globals::{initialize_11cc0, FrustumGlobals};
    use fparkan_x87::ngi32::construct::CtorData;

    const IMAGE: u32 = 0x1000_0000;
    const NGI: u32 = 0x1000_0000;
    const INVALID: u32 = 0xdead_0000;
    for points_slot in [FRAME + 0x44, FRAME - 4] {
        let mut actual = frame(false);
        let mut expected = actual;
        let mut stack = X87Stack::EMPTY;
        let mut expected_stack = stack;
        let mut mxcsr = 0x1f80;
        let mut expected_mxcsr = mxcsr;
        let mut data = CtorData::default();
        data.dispatch[0x30 / 4] = NGI + 0x1d6f0;
        data.dispatch[0x78 / 4] = NGI + 0x1d280;
        let mut writes = Vec::new();
        let eax = build_564e0(
            &mut expected_stack,
            &mut expected_mxcsr,
            &data.dispatch,
            &mut expected[0x13c / 4..],
            FRUSTUM,
            None,
            INVALID,
            points_slot,
            &mut |slot, value| writes.push((slot, value)),
        );
        assert_eq!(eax, points_slot);
        assert_eq!(
            writes,
            [(points_slot, FRUSTUM + 0xe4), (INVALID, FRUSTUM + 0x12c)]
        );
        let mut call = FrameBoundsCall {
            receiver: FRUSTUM,
            arguments: [0, INVALID, points_slot, IMAGE + 0x71910],
        };
        if points_slot == FRAME + 0x44 {
            expected[0x44 / 4] = FRUSTUM + 0xe4;
        }
        let mut globals = FrustumGlobals::default();
        initialize_11cc0(&mut globals, IMAGE, |_, _| 0);
        let mut heap = Heap::default();
        assert_eq!(
            bounds_572b0_ngi(
                &mut call,
                IMAGE,
                FRAME,
                &mut actual,
                &mut heap,
                &mut globals,
                &mut stack,
                NGI,
                &(NGI + 0x3a058),
                &mut data,
                &mut mxcsr,
            ),
            Err(LightError::Write {
                rva: 0x56a6e,
                address: INVALID
            })
        );
        assert_eq!(
            call.arguments[3],
            if points_slot == FRAME - 4 {
                FRUSTUM + 0xe4
            } else {
                IMAGE + 0x71910
            }
        );
        assert_eq!(actual, expected);
        assert_eq!(stack, expected_stack);
        assert_eq!(mxcsr, expected_mxcsr);
        assert_eq!(globals.words()[0], IMAGE + 0x71920);
    }
}

fn frame(window: bool) -> [u32; 0x6a4 / 4] {
    let mut frame = [0xbaa0_0000; 0x6a4 / 4];
    let m = &mut frame[0x13c / 4..];
    m[0] = (FRUSTUM + 0x10) & !15;
    m[0x31c / 4] = (FRUSTUM + 0x13b) & !15;
    m[0x510 / 4] = (FRUSTUM + 0x32f) & !15;
    let matrix = ((m[0] - FRUSTUM) / 4) as usize;
    m[matrix..matrix + 16].copy_from_slice(&[
        ONE, 0, 0, 0xc1366666, 0, ONE, 0, 0x4212cccd, 0, 0, ONE, 0x40000000, 0, 0, 0, ONE,
    ]);
    m[0x50 / 4..0x9c / 4].fill(0);
    m[0x50 / 4..0x5c / 4].copy_from_slice(&[ONE, 0x42c80000, ONE]);
    m[0x5c / 4..0x6c / 4].copy_from_slice(&[0x3b4ccccd, 0x3b4cccce, 0x43a00000, 0x43700000]);
    m[0x74 / 4..0x84 / 4].copy_from_slice(&[0, 0, 640, 480]);
    m[0x94 / 4] = 0x3f400000;
    m[0x98 / 4] = 0x3f0bda7b;
    m[0x514 / 4..0x550 / 4].copy_from_slice(&[0, 4, 1, 0, 1, 2, 0, 2, 3, 0, 3, 4, 4, 3, 2]);
    m[0x550 / 4..0x564 / 4].copy_from_slice(&if window {
        [0xbf000000, 0x3f400000, 0xbf800000, 0x40000000, 0x3f200000]
    } else {
        [0, 0, ONE, ONE, ONE]
    });
    m[0x564 / 4] = if window { 0x0001_0000 } else { 0 };
    frame
}

#[test]
fn both_builders_preserve_raw_frame_x87_mxcsr_and_slot_order() {
    for window in [false, true] {
        for rectangle in [false, true] {
            for (pp, pt) in [
                (FRAME + 0x70, FRAME + 0x44),
                (0, FRAME + 0x44),
                (FRAME + 0x70, 0),
                (0, 0),
                (FRAME + 0x70, FRAME + 0x70),
            ] {
                if window && rectangle && (pp == 0 || pt == 0) {
                    continue;
                }
                for depth in [0, 1] {
                    let mut actual = frame(window);
                    let mut expected = actual;
                    let mut heap = Heap::default();
                    heap.blocks.insert(RECT, vec![17, 23, 528, 337]);
                    let mut stack = X87Stack::EMPTY;
                    if depth != 0 {
                        stack.fld_m32(ONE);
                    }
                    let mut expected_stack = stack;
                    let mut mxcsr = 0x1f80;
                    let mut expected_mxcsr = mxcsr;
                    let mut writes = Vec::new();
                    let expected_eax = build_564e0(
                        &mut expected_stack,
                        &mut expected_mxcsr,
                        &dispatch(),
                        &mut expected[0x13c / 4..],
                        FRUSTUM,
                        rectangle.then_some([17, 23, 528, 337]),
                        pp,
                        pt,
                        &mut |slot, value| writes.push((slot, value)),
                    );
                    for (slot, value) in writes {
                        let i = ((slot - FRAME) / 4) as usize;
                        expected[i] = value;
                    }
                    let call = FrameBoundsCall {
                        receiver: FRUSTUM,
                        arguments: [if rectangle { RECT } else { 0 }, pp, pt, 0x1007_1910],
                    };
                    assert_eq!(
                        bounds_572b0(
                            call,
                            FRAME,
                            &mut actual,
                            &mut heap,
                            &mut stack,
                            &mut mxcsr,
                            &dispatch()
                        ),
                        Ok(BoundsPrepared::Continue {
                            eax: expected_eax,
                            arguments: call.arguments,
                            points_slot: pt,
                        }),
                        "window={window} rect={rectangle} pp={pp:x} pt={pt:x} depth={depth}"
                    );
                    assert_eq!(actual, expected);
                    assert_eq!(stack, expected_stack);
                    assert_eq!(mxcsr, expected_mxcsr);
                }
            }
        }
    }
}

#[test]
fn zero_fourth_argument_returns_builder_eax_and_alias_is_reread() {
    for window in [false, true] {
        let mut frame = frame(window);
        let mut heap = Heap::default();
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let call = FrameBoundsCall {
            receiver: FRUSTUM,
            arguments: [0, 0, 0, 0],
        };
        assert_eq!(
            bounds_572b0(
                call,
                FRAME,
                &mut frame,
                &mut heap,
                &mut stack,
                &mut mxcsr,
                &dispatch()
            ),
            Ok(BoundsPrepared::Returned {
                eax: 0,
                arguments: [0; 4]
            })
        );
        let call = FrameBoundsCall {
            receiver: FRUSTUM,
            arguments: [0, 0, FRAME - 4, 0],
        };
        assert_eq!(
            bounds_572b0(
                call,
                FRAME,
                &mut frame,
                &mut heap,
                &mut stack,
                &mut mxcsr,
                &dispatch()
            ),
            Ok(BoundsPrepared::Continue {
                eax: FRAME - 4,
                arguments: [0, 0, FRAME - 4, FRUSTUM + 0xe4],
                points_slot: FRAME - 4,
            })
        );
    }
}

#[test]
fn overwritten_argument_slots_keep_the_original_points_register() {
    let mut frame = frame(false);
    let mut heap = Heap::default();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let call = FrameBoundsCall {
        receiver: FRUSTUM,
        arguments: [0, FRAME - 8, FRAME - 12, 1],
    };
    assert_eq!(
        bounds_572b0(
            call,
            FRAME,
            &mut frame,
            &mut heap,
            &mut stack,
            &mut mxcsr,
            &dispatch()
        ),
        Ok(BoundsPrepared::Continue {
            eax: FRAME - 12,
            arguments: [0, FRUSTUM + 0xe4, FRUSTUM + 0x12c, 1],
            points_slot: FRAME - 12,
        })
    );
    let call = FrameBoundsCall {
        receiver: FRUSTUM,
        arguments: [0, FRAME - 8, FRAME - 12, 0],
    };
    assert_eq!(
        bounds_572b0(
            call,
            FRAME,
            &mut frame,
            &mut heap,
            &mut stack,
            &mut mxcsr,
            &dispatch()
        ),
        Ok(BoundsPrepared::Returned {
            eax: FRAME - 12,
            arguments: [0, FRUSTUM + 0xe4, FRUSTUM + 0x12c, 0],
        })
    );
}

#[test]
fn window_rectangle_needs_only_the_mode_byte_and_returns_pp() {
    let mut frame = frame(true);
    let mut expected = frame;
    expected[0x70 / 4] = 0;
    expected[0x44 / 4] = 0;
    let mut heap = Heap::default();
    heap.blocks.insert(0x6000_0564, vec![0x0001_0000]);
    let mut stack = X87Stack::EMPTY;
    let before = stack;
    let mut mxcsr = 0x1f80;
    let call = FrameBoundsCall {
        receiver: 0x6000_0000,
        arguments: [RECT, FRAME + 0x70, FRAME + 0x44, 0],
    };
    assert_eq!(
        bounds_572b0(
            call,
            FRAME,
            &mut frame,
            &mut heap,
            &mut stack,
            &mut mxcsr,
            &dispatch()
        ),
        Ok(BoundsPrepared::Returned {
            eax: FRAME + 0x70,
            arguments: call.arguments,
        })
    );
    assert_eq!(frame, expected);
    assert_eq!(stack, before);
    assert_eq!(mxcsr, 0x1f80);
}

#[test]
#[ignore = "requires the saved S7l3 s7l3-pers-live.hex capture"]
fn dispatch_calls_replay_saved_native_frames() {
    const WORDS: usize = 0x568 / 4;
    let path = std::env::var_os("FPARKAN_TERRAIN_PERS_LIVE").expect("FPARKAN_TERRAIN_PERS_LIVE");
    let trace = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for line in trace.lines() {
        let row: Vec<u32> = line
            .split_whitespace()
            .map(|s| u32::from_str_radix(s, 16).unwrap())
            .collect();
        assert_eq!(row.len(), 710);
        let [line_id, rva, base, sw, mut mxcsr, depth, flags]: [u32; 7] =
            row[..7].try_into().unwrap();
        if rva != 0x564e0 {
            continue;
        }
        assert_eq!(depth, 0);
        let frame_address = base.wrapping_sub(0x13c);
        let mut frame = [0; 0x6a4 / 4];
        frame[0x13c / 4..].copy_from_slice(&row[11..11 + WORDS]);
        assert_eq!((frame[(0x13c + 0x564) / 4] >> 16) & 0xff, 0);
        frame[0x70 / 4] = 0xaaaa_aaaa;
        frame[0x44 / 4] = 0xbbbb_bbbb;
        let pp = if flags & 2 != 0 {
            frame_address + 0x70
        } else {
            0
        };
        let pt = if flags & 4 == 0 {
            0
        } else if flags & 8 != 0 {
            pp
        } else {
            frame_address + 0x44
        };
        let mut heap = Heap::default();
        heap.blocks.insert(RECT, row[7..11].to_vec());
        let call = FrameBoundsCall {
            receiver: base,
            arguments: [if flags & 1 != 0 { RECT } else { 0 }, pp, pt, 0],
        };
        let mut stack = X87Stack {
            status: sw as u16,
            ..X87Stack::EMPTY
        };
        let result = bounds_572b0(
            call,
            frame_address,
            &mut frame,
            &mut heap,
            &mut stack,
            &mut mxcsr,
            &dispatch(),
        )
        .unwrap();
        let [fault, ret, first, second, sw_out, tags_out, mx_out]: [u32; 7] =
            row[11 + WORDS..18 + WORDS].try_into().unwrap();
        assert_eq!(fault, 0, "line {line_id:x}");
        let expected_eax = match ret {
            0 => 0,
            1 => pp,
            2 => pt,
            _ => panic!("unknown EAX {ret}"),
        };
        assert_eq!(
            result,
            BoundsPrepared::Returned {
                eax: expected_eax,
                arguments: call.arguments,
            },
            "line {line_id:x} EAX"
        );
        assert_eq!(
            (frame[0x70 / 4], frame[0x44 / 4]),
            (first, second),
            "line {line_id:x} slots"
        );
        assert_eq!(u32::from(stack.status), sw_out, "line {line_id:x} SW");
        assert_eq!(u32::from(stack.tags), tags_out, "line {line_id:x} tags");
        assert_eq!(mxcsr, mx_out, "line {line_id:x} MXCSR");
        for (i, (&actual, &expected)) in frame[0x13c / 4..]
            .iter()
            .zip(&row[18 + WORDS..])
            .enumerate()
        {
            assert_eq!(actual, expected, "line {line_id:x} frustum+{:x}", i * 4);
        }
        count += 1;
    }
    assert_eq!(count, 186);
}

#[test]
fn window_rectangle_faults_keep_the_first_store() {
    for (pp, pt, site, stored) in [
        (0, FRAME + 0x44, 0x56a9a, false),
        (FRAME + 0x70, 0, 0x56a9c, true),
        (FRAME + 0x70, 0x5000_0000, 0x56a9c, true),
    ] {
        let mut frame = frame(true);
        let old = frame[0x70 / 4];
        let mut heap = Heap::default();
        let mut stack = X87Stack::EMPTY;
        let before = stack;
        let mut mxcsr = 0x1f80;
        let call = FrameBoundsCall {
            receiver: FRUSTUM,
            arguments: [RECT, pp, pt, 1],
        };
        assert_eq!(
            bounds_572b0(
                call,
                FRAME,
                &mut frame,
                &mut heap,
                &mut stack,
                &mut mxcsr,
                &dispatch()
            ),
            Err(LightError::Write {
                rva: site,
                address: if pp == 0 { pp } else { pt }
            })
        );
        assert_eq!(frame[0x70 / 4], if stored { 0 } else { old });
        assert_eq!(stack, before);
        assert_eq!(mxcsr, 0x1f80);
    }
}
