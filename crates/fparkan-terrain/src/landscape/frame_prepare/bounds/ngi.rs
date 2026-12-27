//! The Ngi32 FastProc bridge for the bounds selector.

use super::planes::{planes_with_host, BoundsFastProc, BoundsMemory, PlanesPrepared};
use super::planes_finish::{planes_5737e_with_host, PlaneFastProc, PointOperation};
use super::transforms::{FastProcCall, FastProcStack};
use crate::{landscape::frame_prepare::FrameBoundsCall, light::LightError};
use fparkan_x87::{
    ngi32::{
        construct::CtorData,
        driver::Heap,
        fast::{
            local_array_1cbf0_in, local_array_1cd70_in, normalize_1d6f0_in, rotate_1ca00_in,
            rotate_scale_1cad0_in, FastMemory,
        },
    },
    X87Stack,
};

const DISPATCH_RVA: u32 = 0x3a058;

struct NgiBridge<'a> {
    data: &'a mut CtorData,
    mxcsr: &'a mut u32,
    image: u32,
    import_address: u32,
    import_word: &'a u32,
}

/// A projection of the same frame and heap plus the live Ngi dispatch words.
struct NgiMemory<'a> {
    memory: &'a mut dyn BoundsMemory,
    dispatch: &'a mut [u32],
    table: u32,
    import_address: u32,
    import_word: &'a u32,
}

impl NgiMemory<'_> {
    fn overlay(&self, address: u32) -> Option<(bool, usize)> {
        let import = address.wrapping_sub(self.import_address) as usize;
        if import < 4 {
            return Some((true, import));
        }
        let table = address.wrapping_sub(self.table) as usize;
        (table < self.dispatch.len() * 4).then_some((false, table))
    }

    fn overlay_byte(&self, import: bool, offset: usize) -> u8 {
        let word = if import {
            *self.import_word
        } else {
            self.dispatch[offset / 4]
        };
        (word >> (8 * (offset % 4))) as u8
    }

    fn set_dispatch_byte(&mut self, offset: usize, value: u8) {
        let word = &mut self.dispatch[offset / 4];
        let shift = 8 * (offset % 4);
        *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
    }
}

impl FastMemory for NgiMemory<'_> {
    type Error = LightError;

    fn read(&mut self, address: u32, bytes: &mut [u8], rva: u32) -> Result<(), LightError> {
        for (i, byte) in bytes.iter_mut().enumerate() {
            let at = address.wrapping_add(i as u32);
            if let Some((import, offset)) = self.overlay(at) {
                *byte = self.overlay_byte(import, offset);
            } else {
                self.memory.read(at, std::slice::from_mut(byte), rva)?;
            }
        }
        Ok(())
    }

    fn read_aligned_16(
        &mut self,
        address: u32,
        bytes: &mut [u8; 16],
        rva: u32,
    ) -> Result<(), LightError> {
        if address & 15 != 0 {
            return Err(LightError::Read { rva, address });
        }
        self.read(address, bytes, rva)
    }

    fn check_write(&mut self, address: u32, len: usize, rva: u32) -> Result<(), LightError> {
        for i in 0..len {
            let at = address
                .checked_add(i as u32)
                .ok_or(LightError::Write { rva, address: 0 })?;
            match self.overlay(at) {
                Some((true, _)) => return Err(LightError::Write { rva, address: at }),
                Some((false, _)) => (),
                None => self.memory.check_write(at, 1, rva)?,
            }
        }
        Ok(())
    }

    fn write(&mut self, address: u32, bytes: &[u8], rva: u32) -> Result<(), LightError> {
        self.check_write(address, bytes.len(), rva)?;
        for (i, &byte) in bytes.iter().enumerate() {
            let at = address + i as u32;
            if let Some((_, offset)) = self.overlay(at) {
                self.set_dispatch_byte(offset, byte);
            } else {
                self.memory.write(at, &[byte], rva)?;
            }
        }
        Ok(())
    }
}

impl NgiBridge<'_> {
    fn view<'a>(&'a mut self, memory: &'a mut dyn BoundsMemory) -> NgiMemory<'a> {
        NgiMemory {
            memory,
            dispatch: &mut self.data.dispatch,
            table: self.image.wrapping_add(DISPATCH_RVA),
            import_address: self.import_address,
            import_word: self.import_word,
        }
    }
}

impl BoundsFastProc for NgiBridge<'_> {
    fn read_byte(
        &mut self,
        memory: &mut dyn BoundsMemory,
        address: u32,
        rva: u32,
    ) -> Result<u8, LightError> {
        let mut byte = [0];
        self.view(memory).read(address, &mut byte, rva)?;
        Ok(byte[0])
    }

    fn read_word(
        &mut self,
        memory: &mut dyn BoundsMemory,
        address: u32,
        rva: u32,
    ) -> Result<u32, LightError> {
        let mut bytes = [0; 4];
        self.view(memory).read(address, &mut bytes, rva)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn write_word(
        &mut self,
        memory: &mut dyn BoundsMemory,
        address: u32,
        value: u32,
        rva: u32,
    ) -> Result<(), LightError> {
        self.view(memory).write(address, &value.to_le_bytes(), rva)
    }

    fn call_fast(
        &mut self,
        memory: &mut dyn BoundsMemory,
        call: FastProcCall,
    ) -> Result<u32, LightError> {
        let image = self.image;
        let mxcsr = &mut *self.mxcsr;
        let mut view = NgiMemory {
            memory,
            dispatch: &mut self.data.dispatch,
            table: image.wrapping_add(DISPATCH_RVA),
            import_address: self.import_address,
            import_word: self.import_word,
        };
        match (call.target.wrapping_sub(image), call.stack) {
            (
                0x1cbf0,
                FastProcStack::Transform {
                    source,
                    stride,
                    count,
                },
            ) => local_array_1cbf0_in(&mut view, call.ecx, call.edx, source, stride, count, mxcsr),
            (
                0x1cd70,
                FastProcStack::Local {
                    scale,
                    source,
                    stride,
                    count,
                },
            ) => local_array_1cd70_in(
                &mut view, call.ecx, call.edx, scale, source, stride, count, mxcsr,
            ),
            _ => Err(LightError::MissingBinding {
                rva: if call.slot == 0x80 { 0x5790b } else { 0x57940 },
                receiver: image.wrapping_add(DISPATCH_RVA),
                slot: call.slot,
            }),
        }
    }
}

impl PlaneFastProc for NgiBridge<'_> {
    fn check_word(
        &mut self,
        memory: &mut dyn BoundsMemory,
        address: u32,
        rva: u32,
    ) -> Result<(), LightError> {
        self.view(memory).check_write(address, 4, rva)
    }

    fn point(
        &mut self,
        memory: &mut dyn BoundsMemory,
        target: u32,
        operation: PointOperation,
    ) -> Result<(), LightError> {
        let image = self.image;
        let mxcsr = &mut *self.mxcsr;
        let mut view = NgiMemory {
            memory,
            dispatch: &mut self.data.dispatch,
            table: image.wrapping_add(DISPATCH_RVA),
            import_address: self.import_address,
            import_word: self.import_word,
        };
        match (target.wrapping_sub(image), operation) {
            (0x1ca00, PointOperation::Rotate { matrix, point }) => {
                rotate_1ca00_in(&mut view, matrix, point, mxcsr)
            }
            (
                0x1cad0,
                PointOperation::Scale {
                    matrix,
                    scale,
                    point,
                },
            ) => rotate_scale_1cad0_in(&mut view, matrix, scale, point, mxcsr),
            (0x1d6f0, PointOperation::Normalize { point }) => {
                normalize_1d6f0_in(&mut view, point, mxcsr)
            }
            (_, operation) => {
                let (rva, slot) = match operation {
                    PointOperation::Rotate { .. } => (0x57977, 0x8c),
                    PointOperation::Scale { .. } => (0x579ab, 0xa4),
                    PointOperation::Normalize { .. } => (0x57421, 0x30),
                };
                Err(LightError::MissingBinding {
                    rva,
                    receiver: image.wrapping_add(DISPATCH_RVA),
                    slot,
                })
            }
        }
    }
}

/// Continue +0x572fa with the live Ngi dispatch and MXCSR. The Ngi image base
/// determines the addresses in its table. `fastproc_import` is the live
/// Terrain.dll +0x640f8 word, initially Ngi image +0x3a058.
#[allow(clippy::too_many_arguments)]
pub fn planes_572fa_ngi(
    call: &mut FrameBoundsCall,
    points_slot: u32,
    terrain_image: u32,
    frame_address: u32,
    frame: &mut [u32; 0x6a4 / 4],
    heap: &mut Heap,
    ngi_image: u32,
    fastproc_import: &u32,
    data: &mut CtorData,
    mxcsr: &mut u32,
) -> Result<PlanesPrepared, LightError> {
    let mut bridge = NgiBridge {
        data,
        mxcsr,
        image: ngi_image,
        import_address: terrain_image.wrapping_add(0x640f8),
        import_word: fastproc_import,
    };
    planes_with_host(
        call,
        points_slot,
        terrain_image,
        frame_address,
        frame,
        heap,
        &mut bridge,
    )
}

/// Continue the ordinary branch at +0x5737e through +0x57589.
/// Pass the same live argument words, x87 stack, dispatch and MXCSR as for
/// `planes_572fa_ngi`. The caller must have reached its Continue result.
/// Heap must also map S-0x28..S-0x14, the five live stack words.
#[allow(clippy::too_many_arguments)]
pub fn planes_5737e_ngi(
    call: &mut FrameBoundsCall,
    terrain_image: u32,
    frame_address: u32,
    frame: &mut [u32; 0x6a4 / 4],
    heap: &mut Heap,
    stack: &mut X87Stack,
    ngi_image: u32,
    fastproc_import: &u32,
    data: &mut CtorData,
    mxcsr: &mut u32,
) -> Result<u32, LightError> {
    let mut bridge = NgiBridge {
        data,
        mxcsr,
        image: ngi_image,
        import_address: terrain_image.wrapping_add(0x640f8),
        import_word: fastproc_import,
    };
    planes_5737e_with_host(
        call,
        terrain_image,
        frame_address,
        frame,
        heap,
        stack,
        &mut bridge,
    )
}

#[cfg(test)]
mod tests;
