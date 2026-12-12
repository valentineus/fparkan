use crate::X87Stack;

pub type Surface = [u32; 34];
pub type Span = [u32; 6];

// Ngi32.dll RVA 0x1d640
pub fn fill(
    pixels: &mut [u8],
    mut offset: u32,
    mut count: u32,
    color: u32,
    stack: &mut X87Stack,
) -> u32 {
    assert!(count != 0, "Ngi32.dll RVA 0x1d640: zero pixel count");
    let mut eax = color;
    while offset & 3 != 0 {
        pixels
            .get_mut(offset as usize..)
            .and_then(|remaining| remaining.get_mut(..2))
            .expect("Ngi32.dll RVA 0x1d640: pixel write outside surface")
            .copy_from_slice(&(eax as u16).to_le_bytes());
        offset = offset.wrapping_add(2);
        count = count.wrapping_sub(1);
        if count == 0 {
            return eax;
        }
    }

    if count >= 4 {
        let packed_color = crate::mmx_splat_word(stack, color);
        let tail = count & 3;
        eax = count.wrapping_sub(tail);
        loop {
            pixels
                .get_mut(offset as usize..)
                .and_then(|remaining| remaining.get_mut(..8))
                .expect("Ngi32.dll RVA 0x1d640: pixel write outside surface")
                .copy_from_slice(&packed_color.to_le_bytes());
            offset = offset.wrapping_add(8);
            eax = eax.wrapping_sub(4);
            if eax == 0 {
                break;
            }
        }
        if tail == 0 {
            return eax;
        }
        eax = packed_color as u32;
        count = tail;
    }

    loop {
        pixels
            .get_mut(offset as usize..)
            .and_then(|remaining| remaining.get_mut(..2))
            .expect("Ngi32.dll RVA 0x1d640: pixel write outside surface")
            .copy_from_slice(&(eax as u16).to_le_bytes());
        offset = offset.wrapping_add(2);
        count = count.wrapping_sub(1);
        if count == 0 {
            return eax;
        }
    }
}

// Ngi32.dll RVA 0x24bb0
pub fn finish(stack: &mut X87Stack, eax: u32) -> u32 {
    crate::mmx_empty(stack);
    eax
}

// Ngi32.dll RVA 0x10740
pub fn flush(obj: &mut Surface, rows: &mut [Span], pixels: &mut [u8], stack: &mut X87Stack) -> u32 {
    let mut eax = obj[31];
    let mut offset = obj[28];
    let mut touched = false;
    for row_index in 0..obj[31] as i32 {
        let row = rows
            .get_mut(row_index as usize)
            .expect("Ngi32.dll RVA 0x10740: row index outside span table");
        let left = row[0];
        let right = row[1];
        eax = left;
        if (left as i32) < right as i32 {
            eax = fill(
                pixels,
                offset.wrapping_add(left.wrapping_mul(2)),
                right.wrapping_sub(left).wrapping_add(1),
                row[2],
                stack,
            );
            row[0] = 0x7fff_ffff;
            row[1] = 0x8000_0000;
            touched = true;
        }
        offset = offset.wrapping_add(obj[29]);
    }
    if touched {
        eax = finish(stack, eax);
    }
    obj[33] &= !255;
    eax
}

// Ngi32.dll RVA 0x107b0
#[allow(clippy::too_many_arguments)]
pub fn lock(
    obj: &mut Surface,
    self_va: u32,
    rows: &mut [Span],
    pixels: &mut [u8],
    stack: &mut X87Stack,
    records: &[[u32; 8]],
    records_base: u32,
    last: &mut u32,
    acquire: impl FnOnce(u32, u32, &mut [u32; 31], u32, u32) -> u32,
) -> u32 {
    let mut eax = obj[27];
    if eax == 0 && obj[13] != 0 {
        let mut desc = [0; 31];
        desc[0] = 0x7c;
        *last = acquire(obj[13], 0, &mut desc, 0x821, 0);
        // DirectDraw's outputs are consumed even on a failing HRESULT.
        obj[27] = desc[9];
        eax = desc[4];
        obj[29] = eax;
    }
    select(
        obj,
        rows,
        pixels,
        stack,
        records,
        records_base,
        obj[12],
        eax,
    );
    self_va.wrapping_add(0x6c)
}

// Ngi32.dll RVA 0x10a40
pub fn clear(
    obj: &Surface,
    self_va: u32,
    pixels: &mut [u8],
    mut color: u32,
    stack: &mut X87Stack,
) -> u32 {
    let mut eax = self_va;
    if obj[27] == 0 || obj[13] == 0 {
        return eax;
    }

    let mut offset = obj[28];
    match obj[22] {
        4 => {
            let mut packed_color = (color >> 4) & 0x0f00_0000;
            packed_color |= color & 0x00f0_0000;
            packed_color >>= 4;
            packed_color |= color & 0x0000_f000;
            packed_color >>= 4;
            packed_color |= color & 0x0000_00f0;
            color = packed_color >> 4;
        }
        7 => color &= 0xffff,
        _ => {}
    }
    for _ in 0..obj[31] as i32 {
        eax = fill(pixels, offset, obj[30], color, stack);
        offset = offset.wrapping_add(obj[29]);
    }
    finish(stack, eax)
}

// Ngi32.dll RVA 0x10ae0. The last argument of the fast procedure
// enables its reverse pass. EAX at entry to that procedure is the lock.
pub fn blur_surface(
    obj: &mut Surface,
    rows: &mut [Span],
    pixels: &mut [u8],
    reverse: u32,
    stack: &mut X87Stack,
) -> u32 {
    if obj[27] == 0 || obj[13] == 0 {
        return 0;
    }
    if obj[33] & 255 != 0 {
        flush(obj, rows, pixels, stack);
    }
    super::blur::blur(
        pixels, obj[28], obj[29], obj[30], obj[31], reverse, obj[27], stack,
    )
}

// Ngi32.dll RVA 0x10b30
pub fn unlock(
    obj: &mut Surface,
    rows: &mut [Span],
    pixels: &mut [u8],
    stack: &mut X87Stack,
    last: &mut u32,
    release: impl FnOnce(u32, u32, &[u8]) -> u32,
) -> u32 {
    let mut eax = 0;
    if obj[27] != 0 && obj[13] != 0 {
        if obj[33] & 255 != 0 {
            flush(obj, rows, pixels, stack);
        }
        eax = release(obj[13], 0, pixels);
        *last = eax;
    }
    obj[27] = 0;
    eax
}

// Ngi32.dll RVA 0x10b80
#[allow(clippy::too_many_arguments)]
pub fn select(
    obj: &mut Surface,
    rows: &mut [Span],
    pixels: &mut [u8],
    stack: &mut X87Stack,
    records: &[[u32; 8]],
    records_base: u32,
    index: u32,
    eax: u32,
) -> u32 {
    if (index as i32) < -1 && (index as i32) >= obj[10] as i32 {
        return eax;
    }
    if obj[27] != 0 && obj[13] != 0 && obj[33] & 255 != 0 {
        flush(obj, rows, pixels, stack);
    }

    let address = obj[9].wrapping_add(index.wrapping_add(1).wrapping_mul(32));
    let record_offset = address.wrapping_sub(records_base);
    assert!(
        record_offset & 31 == 0,
        "Ngi32.dll RVA 0x10b80: unaligned rectangle record"
    );
    let record = records
        .get((record_offset / 32) as usize)
        .expect("Ngi32.dll RVA 0x10b80: rectangle record outside table");
    obj[30] = record[2].wrapping_sub(record[0]);
    obj[31] = record[3].wrapping_sub(record[1]);
    let offset = obj[29]
        .wrapping_mul(record[1])
        .wrapping_add(obj[32].wrapping_mul(record[0]));
    obj[12] = index;
    obj[28] = offset;
    offset
}
