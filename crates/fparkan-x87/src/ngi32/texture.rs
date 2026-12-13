use super::construct::FormatTable;
use crate::X87Stack;

pub type Texture = [u32; 24];

// FILD dword ptr [value]; FDIVR float ptr [0x10031684] (1.0); FSTP float ptr.
fn reciprocal(stack: &mut X87Stack, value: i32) -> f32 {
    let one = 1.0_f32;
    let mut out = 0.0_f32;
    x87!(@stack stack;
        "fild dword ptr [{value}]",
        "fdivr dword ptr [{one}]",
        "fstp dword ptr [{out}]";
        value = in(reg) &raw const value, one = in(reg) &raw const one,
        out = in(reg) &raw mut out
    );
    out
}

// FILD dword ptr [value]; FMUL float ptr [factor]; FSTP float ptr.
fn scaled(stack: &mut X87Stack, value: i32, factor: f32) -> u32 {
    let mut out = 0.0_f32;
    x87!(@stack stack;
        "fild dword ptr [{value}]",
        "fmul dword ptr [{factor}]",
        "fstp dword ptr [{out}]";
        value = in(reg) &raw const value, factor = in(reg) &raw const factor,
        out = in(reg) &raw mut out
    );
    out.to_bits()
}

// Ngi32.dll RVA 0xf580. Number of top mip levels skipped before 0xff60.
pub fn mip_skip(obj: &Texture) -> u32 {
    let levels = obj[0x44 / 4] as i32;
    if levels <= 1 {
        return 0;
    }
    let flags = obj[0x14 / 4] & 0x7200_0000;
    let width = obj[0x3c / 4] as i32;
    let height = obj[0x40 / 4] as i32;
    if flags > 0x2000_0000 {
        if flags != 0x4000_0000 {
            return 0;
        }
        if width > 128 && height > 128 {
            return u32::from(levels > 2) + 1;
        }
        return u32::from(width == 128 || height == 128);
    }
    if flags == 0x2000_0000 {
        return u32::from(width >= 256 || height >= 256);
    }
    if flags == 0x0200_0000 {
        return if levels > 2 { 2 } else { 1 };
    }
    u32::from(flags == 0x1000_0000)
}

// Ngi32.dll RVA 0xff60. Builds the base image record and optional source records.
// With a source the x87 sequence runs on `stack` (registers, tags, status).
// `rows` holds the Page fields x, w, y, h of each row as the original reads
// them (MOVSX at 0xffe3, 0xfffb, 0x10009, 0x10036); `None` is a field the
// original cannot read, which faults there after the stores before it.
// `alloc` answers operator new with the table address and its records (empty
// for NULL or a block too small): new is not checked, so a missing record
// faults at its first store (0xfff8 for a source record, 0x1005f for the base).
pub fn build_records<'a>(
    obj: &mut Texture,
    source: Option<(i32, &[[Option<i16>; 4]])>,
    shift: u32,
    stack: &mut X87Stack,
    free: impl FnOnce(u32),
    alloc: impl FnOnce(u32) -> (u32, &'a mut [[u32; 8]]),
) -> u32 {
    if let Some((count, _)) = source {
        obj[0x28 / 4] = count as u32;
        // Set the source-present byte at +0x5d.
        obj[0x5c / 4] = (obj[0x5c / 4] & !0x0000_ff00) | 0x0000_0100;
    }

    free(obj[0x24 / 4]);
    let count = obj[0x28 / 4];
    let (new_address, records) = alloc(count.wrapping_add(1).wrapping_shl(5));
    obj[0x24 / 4] = new_address;

    if let Some((_, rows)) = source {
        let width = (obj[0x3c / 4] as i32).wrapping_shl(shift);
        let height = (obj[0x40 / 4] as i32).wrapping_shl(shift);
        let inv_width = reciprocal(stack, width);
        let inv_height = reciprocal(stack, height);

        for index in 0..count as i32 {
            let row = rows.get(index as usize).copied().unwrap_or([None; 4]);
            let field = |k: usize, rva: u32| {
                row[k].map(i32::from).unwrap_or_else(|| {
                    panic!("Ngi32.dll RVA {rva:#x}: Page row {index} outside the source")
                })
            };
            let x = field(0, 0xffe3);
            let record = records.get_mut(index as usize + 1).unwrap_or_else(|| {
                panic!(
                    "Ngi32.dll RVA 0xfff8: record {} outside the table",
                    index + 1
                )
            });
            record[0] = x.wrapping_shl(shift) as u32;
            let dx = field(1, 0xfffb);
            let y = field(2, 0x10009);
            record[4] = scaled(stack, x, inv_width);
            record[5] = scaled(stack, dx, inv_width);
            record[2] = x.wrapping_add(dx).wrapping_shl(shift) as u32;
            record[6] = scaled(stack, y, inv_height);
            record[1] = y.wrapping_shl(shift) as u32;
            let dy = field(3, 0x10036);
            record[3] = y.wrapping_add(dy).wrapping_shl(shift) as u32;
            record[7] = scaled(stack, dy, inv_height);
        }
    }

    let record = records
        .first_mut()
        .unwrap_or_else(|| panic!("Ngi32.dll RVA 0x1005f: base record outside the table"));
    record[1] = 0;
    record[0] = 0;
    record[2] = obj[0x3c / 4];
    record[3] = obj[0x40 / 4];
    record[6] = 0;
    record[4] = 0;
    record[7] = 0x3f80_0000;
    record[5] = 0x3f80_0000;
    new_address
}

// Ngi32.dll RVA 0x10090. Writes the compact texture description. `caps` is
// the driver word +0x474, which the original reads only when the width and
// height differ; out[3] is the dword at .data 0x3447c + row * 0x44, word 1 of
// the format table row at 0x34478 (the bit count).
pub fn describe(obj: &Texture, caps: u32, formats: &FormatTable, out: &mut [u32; 6]) -> u32 {
    let width = obj[0x3c / 4];
    let height = obj[0x40 / 4];
    out[0] = width;
    out[1] = height;
    if width != height && caps & 0x20 != 0 {
        let side = (width as i32).max(height as i32) as u32;
        out[0] = side;
        out[1] = side;
    }
    out[2] = obj[0x0c / 4];
    // MOV EAX, dword ptr [EAX + 0x1003447c] with EAX = row * 0x44.
    out[3] = formats[obj[0x58 / 4] as usize][1];
    out[4] = u32::from(obj[0x5c / 4] as u8 != 0);
    out[5] = 0;
    out[4]
}

// Ngi32.dll RVA 0x100f0. Exchanges the texture flags.
pub fn exchange_flags(obj: &mut Texture, flags: u32) -> u32 {
    std::mem::replace(&mut obj[0x14 / 4], flags)
}

// Ngi32.dll RVA 0x10100. Releases the DirectDraw surface.
pub fn release_surface(obj: &mut Texture, release: impl FnOnce(u32) -> u32) -> u32 {
    let surface = obj[0x34 / 4];
    if surface == 0 {
        return 0;
    }
    let result = release(surface);
    obj[0x34 / 4] = 0;
    result
}

// Ngi32.dll RVA 0x10120. Invokes the deleting destructor at vtable slot +0x38.
// The reference count is the dword at +0x04 (`obj[1]`).
pub fn release(obj: &mut Texture, self_va: u32, destroy: impl FnOnce(u32, u32) -> u32) -> u32 {
    let refs = obj[1].wrapping_sub(1);
    obj[1] = refs;
    if refs as i32 <= 0 {
        destroy(self_va, 1);
    }
    refs
}

// Ngi32.dll RVA 0x10140. Resolves the local interface or forwards to the parent.
pub fn query(
    obj: &Texture,
    self_va: u32,
    id: u32,
    out: &mut u32,
    delegate: impl FnOnce(u32, u32, &mut u32) -> u32,
) -> u32 {
    if id == 0x102 || id == 0 {
        *out = self_va;
        return 1;
    }
    let parent = obj[0x2c / 4];
    if parent == 0 {
        return 0;
    }
    delegate(parent, id, out)
}

// Ngi32.dll RVA 0x10180. Increments the reference count at +0x04 (`obj[1]`).
pub fn add_ref(obj: &mut Texture) -> u32 {
    let refs = obj[1].wrapping_add(1);
    obj[1] = refs;
    refs
}

// Ngi32.dll RVA 0x8bf0. Replaces the texture bound to the Direct3D stage.
#[allow(clippy::too_many_arguments)]
pub fn bind_texture(
    renderer: &mut [u32; 267],
    textures: &mut [Texture],
    stage: u32,
    incoming: u32,
    eax: u32,
    hresult: &mut u32,
    destroy: impl FnOnce(u32, u32, u32) -> u32,
    set_texture: impl FnOnce(u32, u32, u32) -> u32,
) -> u32 {
    let offset = 0x68_u32.wrapping_add(stage.wrapping_mul(4));
    let slot = renderer
        .get_mut((offset / 4) as usize)
        .expect("Ngi32.dll RVA 0x8bf0: texture slot outside renderer");
    let old = *slot;
    if old == incoming {
        return eax;
    }
    if old != 0 {
        let obj = textures
            .get_mut((old - 1) as usize)
            .expect("Ngi32.dll RVA 0x8bf0: old texture outside supplied table");
        release(obj, old, |receiver, flag| destroy(receiver, flag, *slot));
        *slot = 0;
    }
    *slot = incoming;
    let surface = if incoming != 0 {
        let obj = textures
            .get_mut((incoming - 1) as usize)
            .expect("Ngi32.dll RVA 0x8bf0: incoming texture outside supplied table");
        add_ref(obj);
        obj[0x34 / 4]
    } else {
        0
    };
    *hresult = set_texture(stage, surface, *slot);
    *hresult
}

// Ngi32.dll RVA 0x10190. Reads the source record count.
pub fn record_count(obj: &Texture) -> u32 {
    obj[0x28 / 4]
}

// Ngi32.dll RVA 0x101a0. Returns the UV address for a source record.
pub fn record_uv(obj: &Texture, index: i32) -> u32 {
    if index >= obj[0x28 / 4] as i32 {
        return 0;
    }
    if index < 0 {
        return 0;
    }
    obj[0x24 / 4]
        .wrapping_add((index as u32) << 5)
        .wrapping_add(0x30)
}

// Ngi32.dll RVA 0x101c0. Uses the saved record index without checking its bounds.
pub fn current_uv(obj: &Texture) -> u32 {
    obj[0x24 / 4]
        .wrapping_add(obj[0x30 / 4] << 5)
        .wrapping_add(0x30)
}

// Ngi32.dll RVA 0x101d0. The original accepts indices that meet either bound.
pub fn select_record(obj: &mut Texture, index: i32) -> u32 {
    if index >= -1 || index < obj[0x28 / 4] as i32 {
        obj[0x30 / 4] = index as u32;
    }
    index as u32
}

// Ngi32.dll RVA 0x101f0. Writes the DirectDraw surface description and priority bit.
// `caps` is the driver word +0x474, which the original reads only when the
// width and height differ.
pub fn surface_description(
    obj: &mut Texture,
    caps: u32,
    formats: &FormatTable,
    out: &mut [u32; 31],
) -> u32 {
    out.fill(0);
    out[0] = 0x7c;
    out[1] = 0x0012_1007;
    let width = obj[0x3c / 4];
    let height = obj[0x40 / 4];
    out[3] = width;
    out[2] = height;
    out[6] = obj[0x0c / 4];
    if width != height && caps & 0x20 != 0 {
        let side = (width as i32).max(height as i32) as u32;
        out[3] = side;
        out[2] = side;
    }
    // REP MOVSD of the DDPIXELFORMAT at .data 0x3449c + row * 0x44.
    out[18..26].copy_from_slice(&formats[obj[0x58 / 4] as usize][9..17]);

    let priority = (obj[0x14 / 4] >> 21) & 1;
    obj[0x18 / 4] = priority;
    out[26] = 0x0040_1008;
    out[27] = if obj[0x10 / 4] != 0 { 0x90 } else { 0x14 };
    out[30] = priority;
    priority
}

// Ngi32.dll RVA 0x10290. Updates the mip level count and returns the level cap.
pub fn mip_levels(obj: &mut Texture, raster: u32, min_width: i32, min_height: i32) -> u32 {
    let min_width = min_width.max(8);
    let min_height = min_height.max(8);
    let mut cap = if raster & 0x1000 != 0 { 10 } else { 5 };
    let max_level = obj[0x44 / 4] as i32;
    if cap > max_level {
        cap = max_level;
    }

    let mut width = (obj[0x3c / 4] as i32) >> 1;
    let mut height = (obj[0x40 / 4] as i32) >> 1;
    let mut levels = 1;
    while width >= min_width && height >= min_height && levels <= cap {
        width >>= 1;
        height >>= 1;
        levels += 1;
    }
    obj[0x0c / 4] = levels as u32;
    cap as u32
}

// Ngi32.dll RVA 0x10bf0. Index -1 selects the UVs for the whole surface.
pub fn surface_record_uv(obj: &Texture, index: i32) -> u32 {
    if index >= obj[0x28 / 4] as i32 {
        return 0;
    }
    if index < -1 {
        return 0;
    }
    obj[0x24 / 4]
        .wrapping_add((index as u32) << 5)
        .wrapping_add(0x30)
}
