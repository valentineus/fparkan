use super::*;
use crate::frustum_globals::initialize_11cc0;

#[test]
fn complete_bounds_keeps_global_and_dispatch_writes_before_return_or_fault() {
    const STACK: u32 = 0x4000_0000;
    const RECEIVER: u32 = STACK + 0x13c;
    const IMAGE: u32 = 0x1000_0000;
    const NGI: u32 = 0x2000_0000;
    const IMPORT: u32 = IMAGE + 0x640f8;
    const GLOBAL: u32 = IMAGE + 0x71910;
    const DISPATCH: u32 = NGI + DISPATCH_RVA;
    for (first, second, fault) in [
        (GLOBAL, STACK - 4, false),
        (DISPATCH + 0x30, STACK - 4, false),
        (GLOBAL, IMPORT, true),
    ] {
        let mut frame = [0xabab_abab; 0x6a4 / 4];
        frame[(0x13c + 0x564) / 4] = 0x0001_0000;
        let original_frame = frame;
        let mut globals = FrustumGlobals::default();
        initialize_11cc0(&mut globals, IMAGE, |_, _| 0);
        let mut data = CtorData::default();
        data.dispatch[0x30 / 4] = NGI + 0x1d6f0;
        let mut heap = Heap::default();
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let mut call = FrameBoundsCall {
            receiver: RECEIVER,
            arguments: [0xdead_0000, first, second, 0x1234],
        };
        let result = bounds_572b0_ngi(
            &mut call,
            IMAGE,
            STACK,
            &mut frame,
            &mut heap,
            &mut globals,
            &mut stack,
            NGI,
            &(NGI + DISPATCH_RVA),
            &mut data,
            &mut mxcsr,
        );
        if fault {
            assert_eq!(
                result,
                Err(LightError::Write {
                    rva: 0x56a9c,
                    address: IMPORT
                })
            );
            assert_eq!(call.arguments[3], 0x1234);
        } else {
            assert_eq!(result, Ok(first));
            assert_eq!(call.arguments[3], 0);
        }
        if first == GLOBAL {
            assert_eq!(globals.words()[0], 0);
            assert_eq!(data.dispatch[0x30 / 4], NGI + 0x1d6f0);
        } else {
            assert_eq!(globals.words()[0], IMAGE + 0x71920);
            assert_eq!(data.dispatch[0x30 / 4], 0);
        }
        assert_eq!(frame, original_frame);
        assert_eq!(stack, X87Stack::EMPTY);
        assert_eq!(mxcsr, 0x1f80);
    }
}
use fparkan_x87::ngi32::fast::local_array_1cbf0;

const TERRAIN: u32 = 0x1000_0000;
const NGI: u32 = 0x2000_0000;
const MATRIX: u32 = 0x3000_0000;
const FRAME: u32 = 0x4000_0000;
const RECEIVER: u32 = 0x5000_0000;
const BOUNDS: u32 = 0x6000_0000;
const OUTPUT: u32 = 0x7000_0000;
const ONE: u32 = 0x3f80_0000;

fn matrix() -> Vec<u32> {
    vec![
        ONE,
        0,
        0,
        1.0f32.to_bits(),
        0,
        ONE,
        0,
        2.0f32.to_bits(),
        0,
        0,
        ONE,
        3.0f32.to_bits(),
    ]
}

fn fixture(selector: u16) -> (Heap, CtorData, [u32; 0x6a4 / 4], FrameBoundsCall, u32) {
    let mut heap = Heap::default();
    heap.blocks.insert(MATRIX, matrix());
    let mut receiver = vec![0xa5a5_a5a5; 0x12c / 4];
    for i in 0..6 {
        receiver[0xe4 / 4 + i * 3..0xe4 / 4 + i * 3 + 3].copy_from_slice(&[
            (10.0 + i as f32).to_bits(),
            (20.0 + i as f32).to_bits(),
            (30.0 + i as f32).to_bits(),
        ]);
    }
    heap.blocks.insert(RECEIVER, receiver);
    let mut bounds = vec![0; 0x6c / 4];
    bounds[0] = MATRIX;
    bounds[0x5c / 4..0x68 / 4].copy_from_slice(&[
        2.0f32.to_bits(),
        3.0f32.to_bits(),
        4.0f32.to_bits(),
    ]);
    bounds[0x68 / 4] = u32::from(selector) << 16;
    heap.blocks.insert(BOUNDS, bounds);
    heap.blocks.insert(OUTPUT, vec![0xdead_beef]);
    let mut data = CtorData::default();
    data.dispatch[0x80 / 4] = NGI + 0x1cbf0;
    data.dispatch[0xa0 / 4] = NGI + 0x1cd70;
    let call = FrameBoundsCall {
        receiver: RECEIVER,
        arguments: [0, 0, OUTPUT, BOUNDS],
    };
    (
        heap,
        data,
        [0xabab_abab; 0x6a4 / 4],
        call,
        NGI + DISPATCH_RVA,
    )
}

#[test]
fn selectors_use_the_live_dispatch_and_mxcsr() {
    for selector in [2, 4, 8] {
        let (mut heap, mut data, mut frame, mut call, import) = fixture(selector);
        let mut expected = heap.clone();
        let receiver = expected.blocks.get_mut(&RECEIVER).unwrap();
        for i in 0..6 {
            let i_f = i as f32;
            let xyz = if selector == 2 {
                [9.0 + i_f, 18.0 + i_f, 27.0 + i_f]
            } else {
                [(9.0 + i_f) * 2.0, (18.0 + i_f) * 3.0, (27.0 + i_f) * 4.0]
            };
            receiver[0x9c / 4 + i * 3..0x9c / 4 + i * 3 + 3]
                .copy_from_slice(&xyz.map(f32::to_bits));
        }
        expected.blocks.get_mut(&OUTPUT).unwrap()[0] = RECEIVER + 0x9c;
        let mut mxcsr = 0x1f80;
        assert_eq!(
            planes_572fa_ngi(
                &mut call, OUTPUT, TERRAIN, FRAME, &mut frame, &mut heap, NGI, &import, &mut data,
                &mut mxcsr
            ),
            Ok(PlanesPrepared::Returned {
                arguments: call.arguments
            })
        );
        assert_eq!(heap, expected);
        assert_eq!(mxcsr, 0x1f80);
    }
}

#[test]
fn unknown_target_stops_before_geometry_or_point_store() {
    let (mut heap, mut data, mut frame, mut call, import) = fixture(2);
    data.dispatch[0x80 / 4] = NGI + 0x1cd70;
    let before = heap.clone();
    let mut mxcsr = 0x1f80;
    assert_eq!(
        planes_572fa_ngi(
            &mut call, OUTPUT, TERRAIN, FRAME, &mut frame, &mut heap, NGI, &import, &mut data,
            &mut mxcsr
        ),
        Err(LightError::MissingBinding {
            rva: 0x5790b,
            receiver: NGI + DISPATCH_RVA,
            slot: 0x80
        })
    );
    assert_eq!(heap, before);
    assert_eq!(mxcsr, 0x1f80);
}

#[test]
fn point_store_can_change_the_live_dispatch_or_import() {
    for into_import in [false, true] {
        let (mut heap, mut data, mut frame, mut call, import) = fixture(2);
        let slot = if into_import {
            TERRAIN + 0x640f8
        } else {
            NGI + DISPATCH_RVA + 0x80
        };
        let mut mxcsr = 0x1f80;
        let result = planes_572fa_ngi(
            &mut call, slot, TERRAIN, FRAME, &mut frame, &mut heap, NGI, &import, &mut data,
            &mut mxcsr,
        );
        if into_import {
            assert_eq!(
                result,
                Err(LightError::Write {
                    rva: 0x57370,
                    address: slot
                })
            );
            assert_eq!(import, NGI + DISPATCH_RVA);
        } else {
            assert!(result.is_ok());
            assert_eq!(data.dispatch[0x80 / 4], RECEIVER + 0x9c);
        }
    }
}

#[test]
fn misaligned_matrix_and_partial_destination_report_the_instruction() {
    for misaligned in [false, true] {
        let (mut heap, mut data, mut frame, mut call, import) = fixture(2);
        if misaligned {
            heap.blocks.get_mut(&BOUNDS).unwrap()[0] = MATRIX + 1;
        } else {
            let receiver = heap.blocks.remove(&RECEIVER).unwrap();
            heap.blocks.insert(RECEIVER + 0x9c, vec![0xa5a5_a5a5; 2]);
            heap.blocks
                .insert(RECEIVER + 0xe4, receiver[0xe4 / 4..].to_vec());
        }
        let mut mxcsr = 0x1f80;
        let result = planes_572fa_ngi(
            &mut call, OUTPUT, TERRAIN, FRAME, &mut frame, &mut heap, NGI, &import, &mut data,
            &mut mxcsr,
        );
        assert_eq!(
            result,
            if misaligned {
                Err(LightError::Read {
                    rva: 0x1cbf9,
                    address: MATRIX + 1,
                })
            } else {
                Err(LightError::Write {
                    rva: 0x1cc53,
                    address: RECEIVER + 0xa4,
                })
            }
        );
        if !misaligned {
            assert_eq!(
                heap.blocks[&(RECEIVER + 0x9c)],
                [9.0f32.to_bits(), 18.0f32.to_bits()]
            );
        }
        assert_eq!(heap.blocks[&OUTPUT][0], 0xdead_beef);
    }
}

#[test]
fn matrix_and_destination_can_alias_the_frame() {
    let (mut heap, mut data, mut frame, mut call, import) = fixture(2);
    call.receiver = FRAME + 0x13c;
    let matrix_address = FRAME + 0x1c0;
    heap.blocks.get_mut(&BOUNDS).unwrap()[0] = matrix_address;
    let m = (matrix_address - FRAME) as usize / 4;
    frame[m..m + 12].copy_from_slice(&matrix());
    let source = (call.receiver + 0xe4 - FRAME) as usize / 4;
    for i in 0..18 {
        frame[source + i] = (10.0 + i as f32).to_bits();
    }
    let mut expected: Vec<u8> = frame.iter().flat_map(|word| word.to_le_bytes()).collect();
    let mut expected_mxcsr = 0x1f80;
    local_array_1cbf0(
        &mut expected,
        0x13c + 0x9c,
        0x1c0,
        0x13c + 0xe4,
        12,
        6,
        &mut expected_mxcsr,
    );
    let mut mxcsr = 0x1f80;
    assert!(planes_572fa_ngi(
        &mut call, 0, TERRAIN, FRAME, &mut frame, &mut heap, NGI, &import, &mut data, &mut mxcsr
    )
    .is_ok());
    let actual: Vec<u8> = frame.iter().flat_map(|word| word.to_le_bytes()).collect();
    assert_eq!(actual, expected);
    assert_eq!(mxcsr, expected_mxcsr);
}

#[test]
fn scaled_helper_loads_scale_before_overwriting_it() {
    let (mut heap, mut data, mut frame, mut call, import) = fixture(4);
    call.arguments[3] = RECEIVER + 0x40;
    let receiver = heap.blocks.get_mut(&RECEIVER).unwrap();
    receiver[0x40 / 4] = MATRIX;
    receiver[0x9c / 4..0xa8 / 4].copy_from_slice(&[
        2.0f32.to_bits(),
        3.0f32.to_bits(),
        4.0f32.to_bits(),
    ]);
    receiver[0xa8 / 4] = 4 << 16;
    let mut mxcsr = 0x1f80;
    assert!(planes_572fa_ngi(
        &mut call, OUTPUT, TERRAIN, FRAME, &mut frame, &mut heap, NGI, &import, &mut data,
        &mut mxcsr,
    )
    .is_ok());
    let receiver = &heap.blocks[&RECEIVER];
    for i in 0..6 {
        let d = 0x9c / 4 + i * 3;
        assert_eq!(
            &receiver[d..d + 3],
            &[
                (18.0 + 2.0 * i as f32).to_bits(),
                (54.0 + 3.0 * i as f32).to_bits(),
                (108.0 + 4.0 * i as f32).to_bits()
            ]
        );
    }
}
