//! Controlled owner pose phase update.

use super::{
    interpolation::{interpolate_owner_pose_15a50, PoseInterpolationState},
    phase_leaves::movement_rate_28990,
};
use crate::X87Stack;

/// Owner fields used by Control.dll RVA 0x59a0. Floating-point values retain
/// their binary32 representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerPhaseState {
    pub mesh_attached: bool, // owner +0x20
    pub start: u32,          // owner +0xd8
    pub duration: u32,       // owner +0xf0
    pub old_weight: u32,     // owner +0xf4
    pub new_weight: u32,     // owner +0xf8
    pub pose: PoseInterpolationState,
    pub phase_base: u32,        // owner +0x1ec
    pub phase_scale: u32,       // owner +0x1f0
    pub last_offset: [u32; 3],  // owner +0x330
    pub cached_delta: [u32; 3], // owner +0x33c
    pub phase_enabled: u8,      // owner +0x65c
    pub phase_blocked: u8,      // owner +0x35d
}

/// The selected movement device, obtained after scene publication.
/// Its divisor is the selected row's +0x1c word.
pub struct PhaseDevice<'a> {
    pub flags: u32,
    pub divisor: u32,
    pub rate: &'a mut u32,
    pub phase: &'a mut u32,
}

/// The EAX left by Control.dll +0x59a0. Pointer identity is resolved by the
/// caller that owns the corresponding native objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhaseEax {
    /// The value of owner +0x38, including a null value.
    OwnerScene,
    /// The row-table pointer at device [+0x28]+4, with AL replaced.
    DeviceRows { al: u8 },
}

/// Native calls made during the owner update. Implementations share the
/// caller's arithmetic state and can report an unavailable physical provider.
pub trait PosePhaseHost {
    type Error;

    fn update_mesh_sample(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error>;

    fn query_pivot(
        &mut self,
        pivot: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error>;

    fn submit_scene(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error>;

    /// Check owner +0x38 and +0x5c8 here, after scene publication.
    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, Self::Error>;
}

/// Control.dll RVA 0x59a0. Calls the mesh, pose and scene in native order.
/// Errors from a host call leave earlier effects and arithmetic state intact.
pub fn update_owner_phase_59a0<H: PosePhaseHost>(
    state: &mut OwnerPhaseState,
    clock: u32,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    host: &mut H,
) -> Result<(), H::Error> {
    update_owner_phase_59a0_eax(state, clock, stack, mxcsr, cell, host).map(|_| ())
}

/// Control.dll RVA 0x59a0, including the pointer-derived EAX at return.
/// The unit-returning entry point keeps existing callers unchanged.
pub fn update_owner_phase_59a0_eax<H: PosePhaseHost>(
    state: &mut OwnerPhaseState,
    clock: u32,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    host: &mut H,
) -> Result<PhaseEax, H::Error> {
    const ONE: u32 = 0x3f80_0000;
    const FOUR: u32 = 0x4080_0000;

    stack.fld_m32(clock);
    stack.fsub_m32(state.start);
    stack.fdiv_m32(state.duration);
    let ratio = stack.fstp_m32();
    stack.fld_m32(0);
    let lower = stack.fcomp_m32(ratio);
    let mut alpha = if lower & 0x4100 != 0 { ratio } else { 0 };
    stack.fld_m32(ONE);
    if stack.fcomp_m32(alpha) & 0x0100 != 0 {
        alpha = ONE;
    }

    stack.fld_m32(alpha);
    stack.fmul_m32(FOUR);
    let scaled = stack.fstp_m32();
    stack.fld_m32(ONE);
    let t = if stack.fcomp_m32(scaled) & 0x0100 != 0 {
        ONE
    } else {
        scaled
    };
    stack.fld_m32(t);
    stack.fld_m32(ONE);
    stack.fsub_st0_st(1);
    stack.fmul_m32(state.old_weight);
    stack.fxch(1);
    stack.fmul_m32(state.new_weight);
    stack.faddp_st1();
    let weight = stack.fstp_m32();

    if state.mesh_attached {
        host.update_mesh_sample(alpha, weight, stack, mxcsr, cell)?;
    }
    interpolate_owner_pose_15a50(
        &mut state.pose,
        alpha,
        weight,
        stack,
        mxcsr,
        cell,
        |pivot, stack, mxcsr, cell| host.query_pivot(pivot, stack, mxcsr, cell),
    )?;
    host.submit_scene(2, &state.pose.published, stack, mxcsr, cell)?;
    let Some(device) = host.device_after_publish()? else {
        return Ok(PhaseEax::OwnerScene);
    };

    stack.fld_m32(ONE);
    stack.fsub_m32(alpha);
    let remainder = stack.fst_m32();
    stack.fld_st(0);
    stack.fmul_m32(state.cached_delta[0]);
    let x = stack.fstp_m32();
    stack.fld_st(0);
    stack.fmul_m32(state.cached_delta[1]);
    let y = stack.fstp_m32();
    stack.fmul_m32(state.cached_delta[2]);
    stack.fld_m32(x);
    stack.fsub_m32(state.last_offset[0]);
    stack.fstp_m32();
    stack.fld_m32(y);
    stack.fsub_m32(state.last_offset[1]);
    stack.fstp_m32();
    stack.fsub_m32(state.last_offset[2]);
    let z = stack.fstp_m32();
    *device.rate = movement_rate_28990(z, device.flags, device.divisor, stack);

    // +0x5aff replaces AL in the row-table pointer returned by +0x28990.
    // +0x5b09 replaces it again when the first byte is nonzero.
    let al = if state.phase_enabled != 0 {
        state.phase_blocked
    } else {
        0
    };
    if state.phase_enabled != 0 && state.phase_blocked == 0 {
        stack.fld_m32(remainder);
        stack.fmul_m32(state.phase_scale);
        stack.fsubr_m32(state.phase_base);
        *device.phase = stack.fstp_m32();
    }
    Ok(PhaseEax::DeviceRows { al })
}

#[cfg(test)]
mod tests;
