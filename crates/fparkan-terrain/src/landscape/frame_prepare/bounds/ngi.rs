//! Live Ngi32 FastProc dispatch for Terrain bounds.

use super::planes::{planes_with_memory, BoundsFastProc, BoundsMemory, PlanesPrepared};
use super::planes_finish::{planes_5737e_with_memory, PlaneFastProc, PointOperation};
use super::transforms::{FastProcCall, FastProcStack};
use super::{bounds_572b0_with_memory, BoundsPrepared, FrameMemory};
use crate::{
    frustum_globals::FrustumGlobals, landscape::frame_prepare::FrameBoundsCall, light::LightError,
};
use fparkan_x87::{
    ngi32::{
        construct::CtorData,
        driver::Heap,
        fast::{
            local_array_1cbf0_in, local_array_1cd70_in, normalize_1d6f0_in, rotate_1ca00_in,
            rotate_scale_1cad0_in,
        },
    },
    X87Stack,
};

const DISPATCH_RVA: u32 = 0x3a058;

struct NgiBridge<'a> {
    mxcsr: &'a mut u32,
    image: u32,
}

impl BoundsFastProc for NgiBridge<'_> {
    fn call_fast(
        &mut self,
        memory: &mut dyn BoundsMemory,
        call: FastProcCall,
    ) -> Result<u32, LightError> {
        match (call.target.wrapping_sub(self.image), call.stack) {
            (
                0x1cbf0,
                FastProcStack::Transform {
                    source,
                    stride,
                    count,
                },
            ) => local_array_1cbf0_in(
                memory, call.ecx, call.edx, source, stride, count, self.mxcsr,
            ),
            (
                0x1cd70,
                FastProcStack::Local {
                    scale,
                    source,
                    stride,
                    count,
                },
            ) => local_array_1cd70_in(
                memory, call.ecx, call.edx, scale, source, stride, count, self.mxcsr,
            ),
            _ => Err(LightError::MissingBinding {
                rva: if call.slot == 0x80 { 0x5790b } else { 0x57940 },
                receiver: self.image.wrapping_add(DISPATCH_RVA),
                slot: call.slot,
            }),
        }
    }
}

impl PlaneFastProc for NgiBridge<'_> {
    fn point(
        &mut self,
        memory: &mut dyn BoundsMemory,
        target: u32,
        operation: PointOperation,
    ) -> Result<(), LightError> {
        match (target.wrapping_sub(self.image), operation) {
            (0x1ca00, PointOperation::Rotate { matrix, point }) => {
                rotate_1ca00_in(memory, matrix, point, self.mxcsr)
            }
            (
                0x1cad0,
                PointOperation::Scale {
                    matrix,
                    scale,
                    point,
                },
            ) => rotate_scale_1cad0_in(memory, matrix, scale, point, self.mxcsr),
            (0x1d6f0, PointOperation::Normalize { point }) => {
                normalize_1d6f0_in(memory, point, self.mxcsr)
            }
            (_, operation) => {
                let (rva, slot) = match operation {
                    PointOperation::Rotate { .. } => (0x57977, 0x8c),
                    PointOperation::Scale { .. } => (0x579ab, 0xa4),
                    PointOperation::Normalize { .. } => (0x57421, 0x30),
                };
                Err(LightError::MissingBinding {
                    rva,
                    receiver: self.image.wrapping_add(DISPATCH_RVA),
                    slot,
                })
            }
        }
    }
}

/// Continue +0x572fa with the live Ngi dispatch and MXCSR.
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
    let mut memory = FrameMemory {
        base: frame_address,
        frame,
        arguments: &mut call.arguments,
        heap,
        globals: None,
        dispatch: Some((ngi_image.wrapping_add(DISPATCH_RVA), &mut data.dispatch)),
        import: Some((terrain_image.wrapping_add(0x640f8), fastproc_import)),
    };
    let mut bridge = NgiBridge {
        mxcsr,
        image: ngi_image,
    };
    planes_with_memory(
        call.receiver,
        points_slot,
        terrain_image,
        &mut memory,
        &mut bridge,
    )
}

/// Continue the ordinary branch at +0x5737e through +0x57589.
/// Heap must map S-0x28..S-0x14 for the five live stack words.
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
    let mut memory = FrameMemory {
        base: frame_address,
        frame,
        arguments: &mut call.arguments,
        heap,
        globals: None,
        dispatch: Some((ngi_image.wrapping_add(DISPATCH_RVA), &mut data.dispatch)),
        import: Some((terrain_image.wrapping_add(0x640f8), fastproc_import)),
    };
    let mut bridge = NgiBridge {
        mxcsr,
        image: ngi_image,
    };
    planes_5737e_with_memory(
        call.receiver,
        terrain_image,
        frame_address,
        &mut memory,
        stack,
        &mut bridge,
    )
}

/// Terrain.dll +0x572b0. The caller supplies the same frame and shared
/// frustum used by +0x11447. Heap maps the five stack locals S-0x28..S-0x14.
/// All three phases use the same arguments, frustum, dispatch and address space.
#[allow(clippy::too_many_arguments)]
pub fn bounds_572b0_ngi(
    call: &mut FrameBoundsCall,
    terrain_image: u32,
    frame_address: u32,
    frame: &mut [u32; 0x6a4 / 4],
    heap: &mut Heap,
    globals: &mut FrustumGlobals,
    stack: &mut X87Stack,
    ngi_image: u32,
    fastproc_import: &u32,
    data: &mut CtorData,
    mxcsr: &mut u32,
) -> Result<u32, LightError> {
    let receiver = call.receiver;
    let mut memory = FrameMemory {
        base: frame_address,
        frame,
        arguments: &mut call.arguments,
        heap,
        globals: Some((terrain_image.wrapping_add(0x71910), globals)),
        dispatch: Some((ngi_image.wrapping_add(DISPATCH_RVA), &mut data.dispatch)),
        import: Some((terrain_image.wrapping_add(0x640f8), fastproc_import)),
    };
    let points_slot = match bounds_572b0_with_memory(receiver, &mut memory, stack, mxcsr, None)? {
        BoundsPrepared::Returned { eax, .. } => return Ok(eax),
        BoundsPrepared::Continue { points_slot, .. } => points_slot,
    };
    let mut bridge = NgiBridge {
        mxcsr,
        image: ngi_image,
    };
    match planes_with_memory(
        receiver,
        points_slot,
        terrain_image,
        &mut memory,
        &mut bridge,
    )? {
        PlanesPrepared::Returned { .. } => Ok(0),
        PlanesPrepared::Continue { .. } => planes_5737e_with_memory(
            receiver,
            terrain_image,
            frame_address,
            &mut memory,
            stack,
            &mut bridge,
        ),
    }
}

#[cfg(test)]
mod tests;
