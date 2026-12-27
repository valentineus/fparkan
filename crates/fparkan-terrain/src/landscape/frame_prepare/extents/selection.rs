//! Terrain.dll +0x11616..+0x116e9, choose the first grid cell and directions.

use super::{ExtentsPrepared, Memory};
use crate::light::LightError;
use fparkan_x87::{ngi32::driver::Heap, X87Stack};

/// Live registers at +0x116ea. The following block reads the global init byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionPrepared {
    pub eax: u32,
    pub ebx: u32,
    pub ecx: u32,
    pub edx: u32,
    pub esi: u32,
    pub edi: u32,
}

/// Continue the extent scan with its returned EBX/EAX and the same memory.
/// The first global read at +0x116ea remains outside this block.
#[allow(clippy::too_many_arguments)]
pub fn select_11616(
    heap: &mut Heap,
    base: u32,
    frame: &mut [u32; 0x6a4 / 4],
    scratch: &mut [u32; 2],
    stack: &mut X87Stack,
    errno: &mut u32,
    receiver: u32,
    extents: ExtentsPrepared,
) -> Result<SelectionPrepared, LightError> {
    let mut memory = Memory {
        base,
        frame,
        prefix: None,
        scratch,
        heap,
    };
    let area_max_y = memory.frame[0x1c / 4];
    let area_min_y = memory.frame[0x18 / 4];
    let area_max_x = memory.frame[0x20 / 4];
    let point = memory.frame[0x44 / 4];
    stack.fld_m32(memory.word(point, 0x1162b)?);
    stack.fsub_m32(memory.word(extents.grid.wrapping_add(4), 0x1162d)?);
    let edi = area_max_y
        .wrapping_sub(area_min_y)
        .wrapping_add(1)
        .wrapping_mul(area_max_x.wrapping_sub(extents.min_x).wrapping_add(1));
    stack.fmul_m32(memory.word(extents.grid.wrapping_add(0x14), 0x11637)?);
    memory.floor_argument(stack, errno);

    let point = memory.frame[0x44 / 4];
    let grid = memory.grid(receiver, 0x11646)?;
    let x = memory.store_integer(stack);
    memory.frame[0x6c / 4] = x;
    stack.fld_m32(memory.word(point.wrapping_add(4), 0x11658)?);
    stack.fsub_m32(memory.word(grid.wrapping_add(8), 0x1165b)?);
    stack.fmul_m32(memory.word(grid.wrapping_add(0x18), 0x1165e)?);
    memory.floor_argument(stack, errno);

    let grid = memory.grid(receiver, 0x11669)?;
    let y = memory.store_integer(stack);
    let height = memory.word(grid.wrapping_add(0x20), 0x11676)?;
    memory.frame[0x64 / 4] = y;
    memory.frame[0x68 / 4] = height.wrapping_mul(x).wrapping_add(y);

    let max_x = memory.frame[0x20 / 4];
    let x_left = x.wrapping_sub(extents.min_x);
    let x_right = max_x.wrapping_sub(x);
    let ebx = if (x_left as i32) > (x_right as i32) {
        memory.frame[0x34 / 4] = u32::MAX;
        max_x
    } else {
        memory.frame[0x34 / 4] = 1;
        extents.min_x
    };

    let max_y = memory.frame[0x1c / 4];
    let min_y = memory.frame[0x18 / 4];
    let esi = y.wrapping_sub(min_y);
    let y_right = max_y.wrapping_sub(y);
    let eax = if (esi as i32) > (y_right as i32) {
        memory.frame[0x20 / 4] = u32::MAX;
        memory.frame[0x38 / 4] = max_y;
        memory.frame[0x14 / 4] = min_y;
        max_y
    } else {
        memory.frame[0x20 / 4] = 1;
        memory.frame[0x38 / 4] = min_y;
        memory.frame[0x14 / 4] = max_y;
        min_y
    };
    memory.frame[0x1c / 4] = eax;
    Ok(SelectionPrepared {
        eax,
        ebx,
        ecx: min_y,
        edx: max_y,
        esi,
        edi,
    })
}

#[cfg(test)]
mod tests;
