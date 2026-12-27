//! Geometry and center selection in the nested part of ArealMap.dll 0x23240.

use crate::arealmap::area_record::length::horizontal_length_17660;
use crate::arealmap::in_tactical_polygon_bytes;
use crate::behavior::next_crt_rand;
use crate::ngi32::driver::Heap;
use crate::X87Stack;

fn next_vertex(edge: u32, count: u32, site: u32) -> u32 {
    assert!(
        count != 0,
        "ArealMap.dll RVA {site:#x}: integer division by zero"
    );
    (edge.wrapping_add(1) as i32).wrapping_rem(count as i32) as u32
}

// 0x239f5 and 0x23a65 store each difference before calling 0x17660.
fn edge_distance_below_two(heap: &Heap, stack: &mut X87Stack, a: u32, b: u32) -> bool {
    let mut delta = [0; 3];
    for (axis, value) in delta.iter_mut().enumerate() {
        let offset = axis as u32 * 4;
        stack.fld_m32(heap.word(a.wrapping_add(offset), 0x239f5));
        stack.fsub_m32(heap.word(b.wrapping_add(offset), 0x23a4d));
        *value = stack.fstp_m32();
    }
    horizontal_length_17660(stack, &delta);
    stack.fcomp_m32(0x4000_0000) & 0x0500 == 0x0100
}

/// Compare the two directed edges using the original strict distance test.
pub(super) fn matching_edges(
    heap: &Heap,
    stack: &mut X87Stack,
    source: u32,
    edge: u32,
    target: u32,
    target_edge: u32,
) -> bool {
    let source_vertices = heap.word(source.wrapping_add(0x5c), 0x23985);
    let target_vertices = heap.word(target.wrapping_add(0x5c), 0x239ff);
    let a_next = next_vertex(edge, heap.word(source.wrapping_add(0x54), 0x239b1), 0x239b1);
    let b_next = next_vertex(
        target_edge,
        heap.word(target.wrapping_add(0x54), 0x23a3a),
        0x23a3a,
    );
    if !edge_distance_below_two(
        heap,
        stack,
        source_vertices.wrapping_add(edge.wrapping_mul(12)),
        target_vertices.wrapping_add(b_next.wrapping_mul(12)),
    ) {
        return false;
    }
    edge_distance_below_two(
        heap,
        stack,
        source_vertices.wrapping_add(a_next.wrapping_mul(12)),
        target_vertices.wrapping_add(target_edge.wrapping_mul(12)),
    )
}

fn inside(heap: &Heap, stack: &mut X87Stack, child: u32, point: [u32; 2]) -> bool {
    let count = heap.word(child.wrapping_add(0x54), 0x23f9c);
    let vertices = if count == 0 {
        &[][..]
    } else {
        let address = heap.word(child.wrapping_add(0x5c), 0x23fa7);
        heap.bytes(address, 0x23fba)
    };
    in_tactical_polygon_bytes(stack, vertices, count, point[0], point[1]) != 0
}

fn random_coordinate(
    heap: &mut Heap,
    stack: &mut X87Stack,
    rng: u32,
    upper: u32,
    width: u32,
) -> u32 {
    let mut state = heap.word(rng, 0x2e4b2);
    let random = next_crt_rand(&mut state);
    heap.set_word(rng, state, 0x2e4c2);
    stack.fild_m32(random as i32);
    stack.fmul_m32(0x3800_0100);
    stack.fmul_m32(width);
    stack.fsubr_m32(upper);
    stack.fstp_m32()
}

/// 0x23ee4–0x240e4. Publish polygon pointers, average vertices, and search if needed.
pub(super) fn update_center(heap: &mut Heap, stack: &mut X87Stack, child: u32, image: u32) {
    let count = heap.word(child.wrapping_add(0x54), 0x23ee4);
    heap.set_word(child.wrapping_add(0x10), count, 0x23ee9);
    let vertices = if (count as i32) > 0 {
        heap.word(child.wrapping_add(0x5c), 0x23ef4)
    } else {
        0
    };
    let pairs = if (heap.word(child.wrapping_add(0x7c), 0x23ef9) as i32) > 0 {
        heap.word(child.wrapping_add(0x84), 0x23f04)
    } else {
        0
    };
    heap.set_word(child.wrapping_add(0x14), vertices, 0x23ef6);
    heap.set_word(child.wrapping_add(0x18), pairs, 0x23f0a);
    for axis in 0..3u32 {
        heap.set_word(child.wrapping_add(4 + axis * 4), 0, 0x23f13 + axis * 4);
    }
    let mut index = 0_u32;
    while (index as i32) < (heap.word(child.wrapping_add(0x10), 0x23f4c) as i32) {
        for axis in 0..3u32 {
            let at = child.wrapping_add(4 + axis * 4);
            let vertex = heap
                .word(child.wrapping_add(0x14), 0x23f2b)
                .wrapping_add(index.wrapping_mul(12))
                .wrapping_add(axis * 4);
            stack.fld_m32(heap.word(vertex, 0x23f34));
            stack.fadd_m32(heap.word(at, 0x23f36));
            heap.set_word(at, stack.fstp_m32(), 0x23f38);
        }
        index = index.wrapping_add(1);
    }
    let count = heap.word(child.wrapping_add(0x10), 0x23f51);
    if (count as i32) > 0 {
        stack.fild_m64(i64::from(count));
        stack.fdivr_m32(0x3f80_0000);
        let mut center = [0; 3];
        for (axis, value) in center.iter_mut().take(2).enumerate() {
            stack.fld_st(0);
            stack.fmul_m32(heap.word(child.wrapping_add(4 + axis as u32 * 4), 0x23f6c));
            *value = stack.fstp_m32();
        }
        stack.fmul_m32(heap.word(child.wrapping_add(0x0c), 0x23f84));
        heap.set_word(child.wrapping_add(4), center[0], 0x23f87);
        heap.set_word(child.wrapping_add(8), center[1], 0x23f8a);
        center[2] = stack.fstp_m32();
        heap.set_word(child.wrapping_add(0x0c), center[2], 0x23f95);
    }
    let center = [
        heap.word(child.wrapping_add(4), 0x23fb1),
        heap.word(child.wrapping_add(8), 0x23faa),
    ];
    if inside(heap, stack, child, center) {
        return;
    }
    let rng = image.wrapping_add(0x3ffcc);
    for (attempts, half, width) in [
        (100, 0x41f0_0000, 0x4270_0000),
        (200, 0x42c8_0000, 0x4348_0000),
    ] {
        let mut upper = [0; 2];
        for axis in 0..2 {
            stack.fld_m32(center[axis]);
            stack.fadd_m32(half);
            upper[axis] = stack.fstp_m32();
        }
        for _ in 0..attempts {
            let point = [
                random_coordinate(heap, stack, rng, upper[0], width),
                random_coordinate(heap, stack, rng, upper[1], width),
            ];
            if inside(heap, stack, child, point) {
                heap.set_word(child.wrapping_add(4), point[0], 0x240de);
                heap.set_word(child.wrapping_add(8), point[1], 0x240e1);
                return;
            }
        }
    }
}
