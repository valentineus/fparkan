use crate::arealmap::in_tactical_polygon_bytes;
use crate::behavior::next_crt_rand;
use crate::ngi32::driver::Heap;
use crate::X87Stack;

fn coordinate(
    heap: &mut Heap,
    stack: &mut X87Stack,
    rng: u32,
    center: u32,
    half: u32,
    width: u32,
) -> u32 {
    stack.fld_m32(center);
    stack.fadd_m32(half);
    let upper = stack.fstp_m32();
    let mut state = heap.word(rng, 0x2e4b2);
    let random = next_crt_rand(&mut state);
    heap.set_word(rng, state, 0x2e4c2);
    stack.fild_m32(random as i32);
    stack.fmul_m32(0x3800_0100);
    stack.fmul_m32(width);
    stack.fsubr_m32(upper);
    stack.fstp_m32()
}

fn read_xy(heap: &Heap, address: u32, rva: u32) -> (u32, u32) {
    let bytes = heap.bytes(address, rva);
    (
        u32::from_le_bytes(bytes[..4].try_into().unwrap()),
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
    )
}

fn inside(heap: &Heap, stack: &mut X87Stack, vertices: u32, count: u32, x: u32, y: u32) -> bool {
    let vertices = if count == 0 {
        &[]
    } else {
        heap.bytes(vertices, 0x17ba1)
    };
    in_tactical_polygon_bytes(stack, vertices, count, x, y) != 0
}

/// ArealMap.dll RVAs 0x1e2e3–0x1e446, the center search in the system loader.
///
/// The record retains its original XY for every attempt. The module's RNG
/// word at image+0x3ffcc is shared across records and successive loads.
pub fn adjust_record_center_1e2e3(heap: &mut Heap, stack: &mut X87Stack, owner: u32, image: u32) {
    let raw = heap.word(owner.wrapping_add(4), 0x1e2e6);
    let vertices = heap.word(owner.wrapping_add(0xc), 0x1e2e8);
    let (x, y) = read_xy(heap, raw, 0x1e2ee);
    let count = heap.word(owner.wrapping_add(8), 0x1e301);
    if inside(heap, stack, vertices, count, x, y) {
        return;
    }

    let rng = image.wrapping_add(0x3ffcc);
    for (attempts, half, width) in [
        (100, 0x41f0_0000, 0x4270_0000),
        (200, 0x42c8_0000, 0x4348_0000),
    ] {
        for _ in 0..attempts {
            let candidate_x = coordinate(heap, stack, rng, x, half, width);
            let candidate_y = coordinate(heap, stack, rng, y, half, width);
            if inside(heap, stack, vertices, count, candidate_x, candidate_y) {
                let raw = heap.word(owner.wrapping_add(4), 0x1e393);
                heap.bytes_mut(raw, 0x1e39b)[..4].copy_from_slice(&candidate_x.to_le_bytes());
                heap.bytes_mut(raw.wrapping_add(4), 0x1e39d)[..4]
                    .copy_from_slice(&candidate_y.to_le_bytes());
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
