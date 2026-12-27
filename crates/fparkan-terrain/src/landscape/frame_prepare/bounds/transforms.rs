//! Terrain.dll +0x578f0 and +0x57920, the FastProc array wrappers.

use crate::light::LightError;

/// Stack arguments following the FastProc return address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FastProcStack {
    Transform {
        source: u32,
        stride: u32,
        count: u32,
    },
    Local {
        scale: u32,
        source: u32,
        stride: u32,
        count: u32,
    },
}

/// The live indirect target and register/stack arguments of one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FastProcCall {
    pub slot: u32,
    pub target: u32,
    pub ecx: u32,
    pub edx: u32,
    pub stack: FastProcStack,
}

/// The caller owns the address space and the selected FastProc implementation.
/// Calls may modify the same memory subsequently read by the engine.
pub trait FastProcHost {
    fn read_word(&mut self, address: u32, rva: u32) -> Result<u32, LightError>;
    fn call_fast(&mut self, call: FastProcCall) -> Result<u32, LightError>;
}

/// Terrain.dll RVA 0x578f0. The last argument is passed through unchanged.
pub fn transform_578f0(
    host: &mut impl FastProcHost,
    image: u32,
    destination: u32,
    record: u32,
    source: u32,
    count: u32,
) -> Result<u32, LightError> {
    let matrix = host.read_word(record, 0x578fc)?;
    let table = host.read_word(image.wrapping_add(0x640f8), 0x578ff)?;
    let target = host.read_word(table.wrapping_add(0x80), 0x5790b)?;
    host.call_fast(FastProcCall {
        slot: 0x80,
        target,
        ecx: destination,
        edx: matrix,
        stack: FastProcStack::Transform {
            source,
            stride: 0xc,
            count,
        },
    })
}

/// Terrain.dll RVA 0x57920. `scale` is a pointer, passed without dereferencing.
pub fn transform_57920(
    host: &mut impl FastProcHost,
    image: u32,
    destination: u32,
    record: u32,
    scale: u32,
    source: u32,
    count: u32,
) -> Result<u32, LightError> {
    let matrix = host.read_word(record, 0x57939)?;
    let table = host.read_word(image.wrapping_add(0x640f8), 0x5793b)?;
    let target = host.read_word(table.wrapping_add(0xa0), 0x57940)?;
    host.call_fast(FastProcCall {
        slot: 0xa0,
        target,
        ecx: destination,
        edx: matrix,
        stack: FastProcStack::Local {
            scale,
            source,
            stride: 0xc,
            count,
        },
    })
}

#[cfg(test)]
mod tests;
