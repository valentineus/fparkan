use super::super::ngi::{planes_572fa_ngi, planes_5737e_ngi};
use super::super::planes::PlanesPrepared;
use super::*;
use crate::landscape::frame_prepare::FrameBoundsCall;
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::ngi32::{construct::CtorData, fast::normalize_1d6f0};

const TERRAIN: u32 = 0x1000_0000;
const NGI: u32 = 0x2000_0000;
const MATRIX: u32 = 0x3000_0000;
const FRAME: u32 = 0x4000_0000;
const RECEIVER: u32 = 0x5000_0000;
const POINTS: u32 = 0x6000_0000;
const PLANES: u32 = 0x6100_0000;
const BOUNDS: u32 = 0x6200_0000;
const OUTPUT: u32 = 0x7000_0000;

fn fixture(selector: u16) -> (Heap, CtorData, [u32; 0x6a4 / 4], FrameBoundsCall) {
    let mut heap = Heap::default();
    heap.blocks.insert(
        MATRIX,
        [
            1.0_f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
        ]
        .map(f32::to_bits)
        .to_vec(),
    );
    let mut receiver = vec![0; 0x6a4 / 4];
    for i in 0..6 {
        receiver[0x9c / 4 + i * 3 + 2] = 2.0_f32.to_bits();
    }
    receiver[0x31c / 4] = POINTS;
    receiver[0x510 / 4] = PLANES;
    for i in 0..5 {
        receiver[0x514 / 4 + i] = i as u32;
    }
    heap.blocks.insert(RECEIVER, receiver);
    let mut points = vec![0; 0x60 / 4];
    for i in 0..5 {
        points[0x10 / 4 + 4 * i + 2] = 1.0_f32.to_bits();
    }
    heap.blocks.insert(POINTS, points);
    heap.blocks.insert(PLANES, vec![0xcccc_cccc; 0x1e0 / 4]);
    let mut bounds = vec![0; 0x6c / 4];
    bounds[0] = MATRIX;
    bounds[0x5c / 4..0x68 / 4].copy_from_slice(&[2.0_f32, 3.0, 4.0].map(f32::to_bits));
    bounds[0x68 / 4] = u32::from(selector) << 16;
    heap.blocks.insert(BOUNDS, bounds);
    heap.blocks.insert(OUTPUT, vec![0xdead_beef]);
    heap.blocks.insert(FRAME - 0x28, vec![0xeeee_eeee; 5]);
    let mut data = CtorData::default();
    data.dispatch[0x30 / 4] = NGI + 0x1d6f0;
    data.dispatch[0x8c / 4] = NGI + 0x1ca00;
    data.dispatch[0xa4 / 4] = NGI + 0x1cad0;
    let call = FrameBoundsCall {
        receiver: RECEIVER,
        arguments: [0, OUTPUT, 0, BOUNDS],
    };
    (heap, data, [0xa5a5_a5a5; 0x6a4 / 4], call)
}

#[test]
fn selectors_build_all_planes_and_simd_copies() {
    for selector in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, u16::MAX] {
        let (mut heap, mut data, mut frame, mut call) = fixture(selector);
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        assert_eq!(
            planes_5737e_ngi(
                &mut call,
                TERRAIN,
                FRAME,
                &mut frame,
                &mut heap,
                &mut stack,
                NGI,
                &(NGI + 0x3a058),
                &mut data,
                &mut mxcsr,
            ),
            Ok(0)
        );
        assert_eq!(
            call.arguments,
            [
                RECEIVER + 0x514 + 5 * 0xc,
                OUTPUT,
                POINTS + 0x14 + 5 * 0x10,
                BOUNDS
            ]
        );
        assert_eq!(heap.blocks[&OUTPUT], [RECEIVER + 0x320]);
        let mut reference = [0_u8; 12];
        let z = if matches!(selector, 4 | 8) {
            4.0_f32
        } else {
            1.0_f32
        };
        reference[8..].copy_from_slice(&z.to_bits().to_le_bytes());
        let mut reference_mxcsr = 0x1f80;
        normalize_1d6f0(&mut reference, 0, &mut reference_mxcsr);
        let normal: [u32; 3] = std::array::from_fn(|i| {
            u32::from_le_bytes(reference[4 * i..4 * i + 4].try_into().unwrap())
        });
        let d = (-2.0_f32 * f32::from_bits(normal[2])).to_bits();
        let planes = &heap.blocks[&PLANES];
        for i in 1..6 {
            let plane = &planes[4 * i..4 * i + 4];
            assert_eq!(
                plane,
                [normal[0], normal[1], normal[2], d],
                "selector {selector}, plane {i}"
            );
            for c in 0..4 {
                let start = 0x60 / 4 + i * 16 + c * 4;
                assert_eq!(
                    &planes[start..start + 4],
                    [plane[c]; 4],
                    "selector {selector}, plane {i}, component {c}"
                );
            }
        }
        let near = &planes[..4];
        assert_eq!(near[2], (-1.0_f32).to_bits());
        assert_eq!(near[3], 2.0_f32.to_bits());
        for c in 0..4 {
            assert_eq!(
                &planes[0x60 / 4 + 4 * c..0x60 / 4 + 4 * c + 4],
                [near[c]; 4]
            );
        }
        assert_eq!(stack.tags, 0xffff);
        assert_eq!(frame, [0xa5a5_a5a5; 0x6a4 / 4]);
    }
}

#[test]
fn output_store_follows_the_first_near_plane_store() {
    for output in [PLANES, 0xdead_beef] {
        let (mut heap, mut data, mut frame, mut call) = fixture(1);
        call.arguments[1] = output;
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let result = planes_5737e_ngi(
            &mut call,
            TERRAIN,
            FRAME,
            &mut frame,
            &mut heap,
            &mut stack,
            NGI,
            &(NGI + 0x3a058),
            &mut data,
            &mut mxcsr,
        );
        if output == PLANES {
            assert_eq!(result, Ok(0));
            assert_eq!(heap.blocks[&PLANES][0], RECEIVER + 0x320);
        } else {
            assert_eq!(
                result,
                Err(LightError::Write {
                    rva: 0x5750d,
                    address: output
                })
            );
            assert_eq!(heap.blocks[&PLANES][0], (-0.0_f32).to_bits());
            assert_eq!(heap.blocks[&PLANES][0x60 / 4], 0xcccc_cccc);
            assert_ne!(stack.tags, 0xffff);
        }
    }
}

#[test]
fn plane_writes_can_change_live_arguments_and_the_next_iteration() {
    let (mut heap, mut data, mut frame, mut call) = fixture(1);
    heap.blocks.get_mut(&RECEIVER).unwrap()[0x510 / 4] = FRAME - 0x18;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let result = planes_5737e_ngi(
        &mut call,
        TERRAIN,
        FRAME,
        &mut frame,
        &mut heap,
        &mut stack,
        NGI,
        &(NGI + 0x3a058),
        &mut data,
        &mut mxcsr,
    );
    assert_eq!(
        result,
        Err(LightError::Read {
            rva: 0x573c0,
            address: 0x14
        })
    );
    assert_eq!(call.arguments[0], RECEIVER + 0x514 + 0xc);
    assert_eq!(call.arguments[2], 0x10);
    assert_eq!(call.arguments[3], 0);
}

#[test]
fn unknown_dispatch_stops_at_the_live_slot() {
    for (selector, slot, rva) in [(1, 0x30, 0x57421), (2, 0x8c, 0x57977), (4, 0xa4, 0x579ab)] {
        let (mut heap, mut data, mut frame, mut call) = fixture(selector);
        data.dispatch[slot / 4] = NGI + 0x1234;
        let mut before = heap.clone();
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        assert_eq!(
            planes_5737e_ngi(
                &mut call,
                TERRAIN,
                FRAME,
                &mut frame,
                &mut heap,
                &mut stack,
                NGI,
                &(NGI + 0x3a058),
                &mut data,
                &mut mxcsr,
            ),
            Err(LightError::MissingBinding {
                rva,
                receiver: NGI + 0x3a058,
                slot: slot as u32
            })
        );
        // The first two stack locals are written before the dispatch.
        before.blocks.get_mut(&(FRAME - 0x28)).unwrap()[..2]
            .copy_from_slice(&[5, POINTS.wrapping_sub(PLANES)]);
        before.blocks.get_mut(&(FRAME - 0x28)).unwrap()[2..].copy_from_slice(&[
            0,
            0,
            1.0_f32.to_bits(),
        ]);
        assert_eq!(heap, before);
        assert_eq!(call.arguments[0], RECEIVER + 0x514);
        assert_eq!(call.arguments[2], POINTS + 0x14);
    }
}

#[test]
fn a_fault_before_fstp_preserves_the_supplied_stack_words() {
    let (mut heap, mut data, mut frame, mut call) = fixture(1);
    heap.blocks.get_mut(&RECEIVER).unwrap()[0x31c / 4] = 0xdead_0000;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    assert_eq!(
        planes_5737e_ngi(
            &mut call,
            TERRAIN,
            FRAME,
            &mut frame,
            &mut heap,
            &mut stack,
            NGI,
            &(NGI + 0x3a058),
            &mut data,
            &mut mxcsr,
        ),
        Err(LightError::Read {
            rva: 0x573c0,
            address: 0xdead_0018
        })
    );
    assert_eq!(
        heap.blocks[&(FRAME - 0x28)],
        [
            5,
            0xdead_0000_u32.wrapping_sub(PLANES),
            0xeeee_eeee,
            0xeeee_eeee,
            0xeeee_eeee
        ]
    );
}

#[test]
fn selector_store_remains_visible_to_the_finish_on_a_fault() {
    let (mut heap, mut data, mut frame, mut call) = fixture(0);
    let point_slot = FRAME - 0x20;
    let mut mxcsr = 0x1f80;
    assert!(matches!(
        planes_572fa_ngi(
            &mut call,
            point_slot,
            TERRAIN,
            FRAME,
            &mut frame,
            &mut heap,
            NGI,
            &(NGI + 0x3a058),
            &mut data,
            &mut mxcsr,
        ),
        Ok(PlanesPrepared::Continue { .. })
    ));
    assert_eq!(heap.blocks[&(FRAME - 0x28)][2], RECEIVER + 0x9c);
    heap.blocks.get_mut(&RECEIVER).unwrap()[0x31c / 4] = 0xdead_0000;
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        planes_5737e_ngi(
            &mut call,
            TERRAIN,
            FRAME,
            &mut frame,
            &mut heap,
            &mut stack,
            NGI,
            &(NGI + 0x3a058),
            &mut data,
            &mut mxcsr,
        ),
        Err(LightError::Read {
            rva: 0x573c0,
            address: 0xdead_0018
        })
    );
    assert_eq!(heap.blocks[&(FRAME - 0x28)][2], RECEIVER + 0x9c);
}
