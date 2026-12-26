use crate::ngi32::driver::Heap;
use crate::X87Stack;

pub mod center;
pub mod length;
pub mod links;

fn read(heap: &Heap, address: u32, rva: u32) -> u32 {
    u32::from_le_bytes(heap.bytes(address, rva)[..4].try_into().unwrap())
}

fn write(heap: &mut Heap, address: u32, value: u32, rva: u32) {
    heap.bytes_mut(address, rva)[..4].copy_from_slice(&value.to_le_bytes());
}

/// ArealMap.dll RVA 0x7640. Bind a record, find the following record, and
/// compute XY bounds. The caller's x87 stack is live across the call.
pub fn record_07640(
    heap: &mut Heap,
    stack: &mut X87Stack,
    owner: u32,
    payload: u32,
    next_out: u32,
) -> u32 {
    write(heap, owner.wrapping_add(4), payload, 0x7646);
    let count = read(heap, payload.wrapping_add(0x30), 0x764e);
    let polygons = read(heap, payload.wrapping_add(0x34), 0x7650);
    let vertices = payload.wrapping_add(0x38);
    write(heap, owner.wrapping_add(0xc), vertices, 0x765e);
    write(heap, owner.wrapping_add(8), count, 0x7661);
    let links = vertices.wrapping_add(count.wrapping_mul(12));
    write(heap, owner.wrapping_add(0x10), links, 0x766c);
    let mut next = links.wrapping_add(count.wrapping_add(polygons.wrapping_mul(3)).wrapping_mul(8));
    if (polygons as i32) > 0 {
        for _ in 0..polygons {
            let n = read(heap, next, 0x7678);
            next = next.wrapping_add(n.wrapping_mul(12)).wrapping_add(4);
        }
    }
    write(heap, next_out, next, 0x768a);
    let vertices = read(heap, owner.wrapping_add(0xc), 0x768c);
    if (count as i32) <= 0 {
        for (offset, rva) in [
            (0x20, 0x773f),
            (0x18, 0x7742),
            (0x1c, 0x7745),
            (0x14, 0x7748),
        ] {
            write(heap, owner.wrapping_add(offset), 0, rva);
        }
        return vertices;
    }

    stack.fld_m32(read(heap, vertices, 0x7695));
    let x = stack.fst_m32();
    write(heap, owner.wrapping_add(0x1c), x, 0x769a);
    let x = stack.fst_m32();
    write(heap, owner.wrapping_add(0x14), x, 0x769d);
    stack.fld_m32(read(heap, vertices.wrapping_add(4), 0x76a0));
    let mut min_y = stack.fst_m32();
    let y = stack.fst_m32();
    write(heap, owner.wrapping_add(0x20), y, 0x76a7);
    let y = stack.fstp_m32();
    write(heap, owner.wrapping_add(0x18), y, 0x76aa);
    if (count as i32) <= 1 {
        stack.fstp_st0();
        return vertices;
    }

    let mut max_x = stack.fst_m32();
    let mut min_x = stack.fstp_m32();
    stack.fld_m32(min_y);
    let mut at = vertices.wrapping_add(12);
    let mut remaining = count.wrapping_sub(1);
    loop {
        stack.fld_m32(min_x);
        let x = read(heap, at, 0x76cf);
        if stack.fcomp_m32(x) & 0x4100 == 0 {
            min_x = read(heap, at, 0x76da);
        }
        stack.fld_m32(max_x);
        if (stack.fcomp_m32(read(heap, at, 0x76e4)) & 0x0500).count_ones() == 1 {
            max_x = read(heap, at, 0x76ed);
        }
        let y = read(heap, at.wrapping_add(4), 0x76f7);
        stack.fld_m32(min_y);
        if stack.fcomp_m32(y) & 0x4100 == 0 {
            min_y = read(heap, at.wrapping_add(4), 0x7703);
        }
        if (stack.fcom_m32(read(heap, at.wrapping_add(4), 0x770a)) & 0x0500).count_ones() == 1 {
            stack.fstp_st0();
            stack.fld_m32(read(heap, at.wrapping_add(4), 0x7716));
        }
        at = at.wrapping_add(12);
        remaining = remaining.wrapping_sub(1);
        if remaining == 0 {
            break;
        }
    }
    let max_y = stack.fstp_m32();
    write(heap, owner.wrapping_add(0x20), max_y, 0x7727);
    write(heap, owner.wrapping_add(0x1c), max_x, 0x772a);
    write(heap, owner.wrapping_add(0x14), min_x, 0x7733);
    write(heap, owner.wrapping_add(0x18), min_y, 0x7736);
    min_x
}

#[cfg(test)]
mod tests;
