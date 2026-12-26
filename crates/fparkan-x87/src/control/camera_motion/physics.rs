//! Control.dll camera velocity and device publication at RVA 0xc591.

use crate::{ngi32::fast::rotate_1ca00, X87Stack};

/// The rotated velocity and the stored reciprocal of the physical step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraMotionVelocity {
    pub velocity: [u32; 3],
    pub inverse_duration: u32,
}

/// Calls through the camera's +0x38 provider. Each call may change the
/// floating-point state that the following native instructions observe.
pub trait CameraMotionDevices {
    fn count(&mut self, stack: &mut X87Stack, mxcsr: &mut u32) -> u32;
    fn tag(&mut self, index: u32, stack: &mut X87Stack, mxcsr: &mut u32) -> u32;
    fn set(&mut self, index: u32, signal: [u32; 3], stack: &mut X87Stack, mxcsr: &mut u32);
}

/// Control.dll RVA 0xc591..0xc668. Matrices use the native 16-word layout.
pub fn camera_motion_velocity_c591(
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    current: &[u32; 16],
    prior: &[u32; 16],
    duration_ms: u32,
) -> CameraMotionVelocity {
    stack.fld_m32(0x3a83_126f);
    stack.fmul_m32(duration_ms);
    stack.fdivr_m32(0x3f80_0000);
    let inverse_duration = stack.fstp_m32();

    // X remains live while the other components are stored to locals.
    stack.fld_m32(prior[3]);
    stack.fld_m32(prior[7]);
    let prior_y = stack.fstp_m32();
    stack.fld_m32(prior[11]);
    let prior_z = stack.fstp_m32();
    stack.fld_m32(current[7]);
    let current_y = stack.fstp_m32();
    stack.fld_m32(current[11]);
    let current_z = stack.fstp_m32();
    stack.fsubr_m32(current[3]);
    stack.fld_m32(current_y);
    stack.fsub_m32(prior_y);
    let dy = stack.fstp_m32();
    stack.fld_m32(current_z);
    stack.fsub_m32(prior_z);
    let dz = stack.fstp_m32();
    stack.fmul_m32(inverse_duration);
    let x = stack.fstp_m32();
    stack.fld_m32(dy);
    stack.fmul_m32(inverse_duration);
    let y = stack.fstp_m32();
    stack.fld_m32(dz);
    stack.fmul_m32(inverse_duration);
    let z = stack.fstp_m32();

    // The original copies the matrix to a 16-byte-aligned local and rotates
    // the three words in place. The fourth SIMD lane also affects MXCSR.
    let mut local = [0_u8; 80];
    for (dst, value) in local[..64].chunks_exact_mut(4).zip(current) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    for (dst, value) in local[64..76].chunks_exact_mut(4).zip([x, y, z]) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    rotate_1ca00(&mut local, 0, 64, mxcsr);
    let velocity = std::array::from_fn(|i| {
        u32::from_le_bytes(local[64 + 4 * i..68 + 4 * i].try_into().unwrap())
    });
    CameraMotionVelocity {
        velocity,
        inverse_duration,
    }
}

/// Control.dll RVA 0xc68d..0xc6e0. The difference is stored before scaling
/// for Y and Z. X remains live until the multiply.
pub fn camera_motion_signal_c68d(
    stack: &mut X87Stack,
    current: CameraMotionVelocity,
    cached: [u32; 3],
) -> [u32; 3] {
    stack.fld_m32(cached[0]);
    stack.fsub_m32(current.velocity[0]);
    stack.fld_m32(cached[1]);
    stack.fsub_m32(current.velocity[1]);
    let dy = stack.fstp_m32();
    stack.fld_m32(cached[2]);
    stack.fsub_m32(current.velocity[2]);
    let dz = stack.fstp_m32();
    stack.fmul_m32(current.inverse_duration);
    let x = stack.fstp_m32();
    stack.fld_m32(dy);
    stack.fmul_m32(current.inverse_duration);
    let y = stack.fstp_m32();
    stack.fld_m32(dz);
    stack.fmul_m32(current.inverse_duration);
    let z = stack.fstp_m32();
    [x, y, z]
}

/// Control.dll RVA 0xc586..0xc70d. An absent provider skips the calculation
/// and leaves the cache unchanged. A present provider receives calls in
/// descending index order, and the velocity is published after the loop.
pub fn camera_motion_physics_c591(
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    current: &[u32; 16],
    prior: &[u32; 16],
    duration_ms: u32,
    cached: &mut [u32; 3],
    provider: Option<&mut dyn CameraMotionDevices>,
) {
    let Some(provider) = provider else { return };
    let velocity = camera_motion_velocity_c591(stack, mxcsr, current, prior, duration_ms);
    let count = provider.count(stack, mxcsr);
    for index in (0..count).rev() {
        if provider.tag(index, stack, mxcsr) == 4 {
            let signal = camera_motion_signal_c68d(stack, velocity, *cached);
            provider.set(index, signal, stack, mxcsr);
        }
    }
    *cached = velocity.velocity;
}

#[cfg(test)]
mod tests;
