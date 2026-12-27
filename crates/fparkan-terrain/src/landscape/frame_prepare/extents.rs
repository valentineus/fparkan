//! Terrain.dll +0x1148b..+0x11615, the five-point grid extent scan.

use crate::light::LightError;
use fparkan_x87::{crt::floor::floor_583b3, ngi32::driver::Heap, X87Stack};

pub mod selection;
pub mod traversal_init;

/// State used by the following block at +0x11616. The three other bounds
/// and the live point pointer remain in the caller's frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtentsPrepared {
    pub min_x: u32,
    pub grid: u32,
}

struct Memory<'a> {
    base: u32,
    frame: &'a mut [u32; 0x6a4 / 4],
    /// S-0x10..S-8 when the caller retains all four argument words.
    prefix: Option<&'a mut [u32; 2]>,
    /// S-8..S, the binary64 argument to floor.
    scratch: &'a mut [u32; 2],
    heap: &'a mut Heap,
}

impl Memory<'_> {
    fn byte(&self, address: u32, rva: u32) -> Result<u8, LightError> {
        let frame_offset = address.wrapping_sub(self.base) as usize;
        let prefix_offset = address.wrapping_sub(self.base.wrapping_sub(0x10)) as usize;
        let scratch_offset = address.wrapping_sub(self.base.wrapping_sub(8)) as usize;
        if self.prefix.is_some() && prefix_offset < 8 {
            Ok(
                (self.prefix.as_ref().unwrap()[prefix_offset / 4] >> (8 * (prefix_offset % 4)))
                    as u8,
            )
        } else if scratch_offset < 8 {
            Ok((self.scratch[scratch_offset / 4] >> (8 * (scratch_offset % 4))) as u8)
        } else if frame_offset < self.frame.len() * 4 {
            Ok((self.frame[frame_offset / 4] >> (8 * (frame_offset % 4))) as u8)
        } else if self.heap.mapped(address) {
            Ok(self.heap.byte(address, rva))
        } else {
            Err(LightError::Read { rva, address })
        }
    }

    fn word(&self, address: u32, rva: u32) -> Result<u32, LightError> {
        let mut bytes = [0; 4];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = self.byte(address.wrapping_add(i as u32), rva)?;
        }
        Ok(u32::from_le_bytes(bytes))
    }

    fn grid(&self, receiver: u32, rva: u32) -> Result<u32, LightError> {
        self.word(receiver.wrapping_add(0x7a28), rva)
    }

    fn floor_argument(&mut self, stack: &mut X87Stack, errno: &mut u32) {
        let bits = stack.fstp_m64();
        self.scratch[0] = bits as u32;
        self.scratch[1] = (bits >> 32) as u32;
        floor_583b3(stack, errno, bits);
    }

    fn store_integer(&mut self, stack: &mut X87Stack) -> u32 {
        let integer = stack.fistp_m64() as u64;
        self.frame[0x28 / 4] = integer as u32;
        self.frame[0x2c / 4] = (integer >> 32) as u32;
        integer as u32
    }
}

#[derive(Clone, Copy)]
enum Bound {
    MinX,
    MinY,
    MaxX,
    MaxY,
}

impl Bound {
    fn offsets(self) -> (u32, usize, Option<usize>, u32, u32, u32) {
        match self {
            Self::MinX => (0, 0x30 / 4, None, 0x114b8, 0x114c5, 0x114d0),
            Self::MinY => (4, 0x34 / 4, Some(0x18 / 4), 0x114ef, 0x11503, 0x114fd),
            Self::MaxX => (0, 0x38 / 4, Some(0x20 / 4), 0x1152d, 0x1153a, 0x11545),
            Self::MaxY => (4, 0x14 / 4, Some(0x1c / 4), 0x11568, 0x1157c, 0x11576),
        }
    }
}

// The min comparisons test C0 alone, including unordered. The max
// comparisons test C0|C3. The point and grid pointers are reloaded in the
// instruction order, even when they alias the frame.
fn update(
    memory: &mut Memory<'_>,
    stack: &mut X87Stack,
    errno: &mut u32,
    receiver: u32,
    point: u32,
    bound: Bound,
    min_x: &mut u32,
) -> Result<(), LightError> {
    let (axis, limit, index, compare_rva, move_rva, grid_rva) = bound.offsets();
    stack.fld_m32(memory.word(point.wrapping_add(axis), compare_rva)?);
    let status = stack.fcomp_m32(memory.frame[limit]);
    let improves = match bound {
        Bound::MinX | Bound::MinY => status & 0x0100 != 0,
        Bound::MaxX | Bound::MaxY => status & 0x4100 == 0,
    };
    if !improves {
        return Ok(());
    }

    let y = axis != 0;
    let mut grid = if y {
        Some(memory.grid(receiver, grid_rva)?)
    } else {
        None
    };
    let value = memory.word(point.wrapping_add(axis), move_rva)?;
    stack.fld_m32(memory.word(point.wrapping_add(axis), move_rva + if y { 3 } else { 5 })?);
    if !y {
        memory.frame[limit] = value;
        grid = Some(memory.grid(receiver, grid_rva)?);
    }
    let grid = grid.unwrap();
    let origin_rva = match bound {
        Bound::MinX => 0x114d6,
        Bound::MinY => 0x11509,
        Bound::MaxX => 0x1154b,
        Bound::MaxY => 0x11582,
    };
    stack.fsub_m32(memory.word(grid.wrapping_add(4 + axis), origin_rva)?);
    if y {
        memory.frame[limit] = value;
    }
    let scale_rva = match bound {
        Bound::MinX => 0x114d9,
        Bound::MinY => 0x11513,
        Bound::MaxX => 0x1154e,
        Bound::MaxY => 0x1158c,
    };
    stack.fmul_m32(memory.word(grid.wrapping_add(0x14 + axis), scale_rva)?);
    memory.floor_argument(stack, errno);
    let integer = memory.store_integer(stack);
    if let Some(index) = index {
        memory.frame[index] = integer;
    } else {
        *min_x = integer;
    }
    Ok(())
}

/// Execute the five-point scan and signed grid clamps. `base` is S at
/// +0x1148b, and `receiver` is the primary landscape in EBP. The incoming
/// S+0x54 and unmodified index locals are retained on paths without updates.
#[allow(clippy::too_many_arguments)]
pub fn extents_1148b(
    heap: &mut Heap,
    base: u32,
    frame: &mut [u32; 0x6a4 / 4],
    scratch: &mut [u32; 2],
    stack: &mut X87Stack,
    errno: &mut u32,
    receiver: u32,
) -> Result<ExtentsPrepared, LightError> {
    let mut memory = Memory {
        base,
        frame,
        prefix: None,
        scratch,
        heap,
    };
    let mut point = memory.frame[0x44 / 4];
    let mut min_x = memory.frame[0x54 / 4];
    memory.frame[0x34 / 4] = 0x7f7f_ffff;
    memory.frame[0x30 / 4] = 0x7f7f_ffff;
    memory.frame[0x14 / 4] = 0x0080_0000;
    memory.frame[0x38 / 4] = 0x0080_0000;
    for _ in 0..5 {
        for bound in [Bound::MinX, Bound::MinY, Bound::MaxX, Bound::MaxY] {
            update(
                &mut memory,
                stack,
                errno,
                receiver,
                point,
                bound,
                &mut min_x,
            )?;
        }
        point = point.wrapping_add(0xc);
    }

    if (min_x as i32) < 0 {
        min_x = 0;
    }
    let grid = memory.grid(receiver, 0x115b6)?;
    let width = memory.word(grid.wrapping_add(0x1c), 0x115bc)?;
    if (min_x as i32) >= (width as i32) {
        min_x = width.wrapping_sub(1);
    }
    let min_y = &mut memory.frame[0x18 / 4];
    if (*min_y as i32) < 0 {
        *min_y = 0;
    }
    let height = memory.word(grid.wrapping_add(0x20), 0x115d6)?;
    if (memory.frame[0x18 / 4] as i32) >= (height as i32) {
        memory.frame[0x18 / 4] = height.wrapping_sub(1);
    }
    for (index, size) in [(0x20 / 4, width), (0x1c / 4, height)] {
        if (memory.frame[index] as i32) < 0 {
            memory.frame[index] = 0;
        }
        if (memory.frame[index] as i32) >= (size as i32) {
            memory.frame[index] = size.wrapping_sub(1);
        }
    }
    Ok(ExtentsPrepared { min_x, grid })
}

#[cfg(test)]
mod tests;
