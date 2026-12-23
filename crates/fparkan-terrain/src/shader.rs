use fparkan_x87::{ngi32::driver::Heap, X87Stack};

pub mod lifetime;

// Terrain.dll RVA 0x2d3f0. Returns EAX and EDX.
pub fn merge_2d3f0(
    stack: &mut X87Stack,
    dst: &mut [u32; 12],
    src: &[u32; 12],
    old: &[u32; 12],
) -> (u32, u32) {
    let mask = src[1];
    if mask == 0 {
        dst[1..12].copy_from_slice(&old[1..12]);
        return (old[11], old[10]);
    }
    let flags = if mask & 1 != 0 { src[2] } else { old[2] };
    dst[2] = (dst[2] & !1) | (flags & 1);
    let flags = if mask & 2 != 0 { src[2] } else { old[2] };
    dst[2] = (dst[2] & !2) | (flags & 2);

    stack.fld_m32(if mask & 4 != 0 { src[3] } else { old[3] });
    dst[3] = stack.fstp_m32();
    dst[4] = if mask & 8 != 0 { src[4] } else { old[4] };
    if mask & 0x10 != 0 {
        dst[5..9].copy_from_slice(&src[5..9]);
    } else {
        dst[5..9].copy_from_slice(&old[5..9]);
    }
    dst[9] = if mask & 0x20 != 0 { src[9] } else { old[9] };

    if mask & 0x40 != 0 {
        stack.fld_m32(src[11]);
        stack.fld_m32(src[10]);
    } else {
        stack.fld_m32(old[11]);
        stack.fld_m32(old[10]);
    }
    dst[10] = stack.fstp_m32();
    dst[11] = stack.fstp_m32();

    let flags = if mask & 0x100 != 0 { src[2] } else { old[2] };
    dst[2] = (dst[2] & !4) | (flags & 4);
    let flags = if mask & 0x80 != 0 { src[2] } else { old[2] };
    let edx = (flags >> 3) & 0xffffff01;
    dst[2] = (dst[2] & !8) | ((edx & 1) << 3);
    (dst[2], edx)
}

// Terrain.dll RVA 0x2f490. Returns EAX, ECX and EDX.
pub fn apply_2f490(
    stack: &mut X87Stack,
    heap: &mut Heap,
    this: u32,
    src: &[u32; 12],
    temp: &mut [u32; 12],
) -> (u32, u32, u32) {
    temp[1] = 0;
    temp[0] = 0x100647e4;
    let old = std::array::from_fn(|i| heap.word(this.wrapping_add(0x34 + 4 * i as u32), 0x2f4ac));
    merge_2d3f0(stack, temp, src, &old);
    for (i, rva) in [
        (2, 0x2f4bd),
        (1, 0x2f4c0),
        (3, 0x2f4c7),
        (4, 0x2f4d1),
        (5, 0x2f4d8),
        (6, 0x2f4de),
        (7, 0x2f4e5),
        (10, 0x2f4ec),
        (8, 0x2f4ef),
        (9, 0x2f4fa),
        (11, 0x2f4fd),
    ] {
        heap.set_word(this.wrapping_add(0x34 + 4 * i as u32), temp[i], rva);
    }
    (temp[11], temp[9], temp[10])
}

#[cfg(test)]
mod tests;
