//! Geometry used by the two planar angle calls during a timeline update.

use super::planar_angle::planar_angle_26e20;
use crate::{
    control::{
        camera_motion::{divide_vector_23bc0, scale_vector_13a60},
        vector::{dot_15fe0, subtract_5bb0},
    },
    ngi32::{
        fast::{matrix_product_1c540, quaternion_matrix_17d70},
        point::transform_1cef0_mxcsr,
    },
    X87Stack,
};

/// Inputs common to the two angles. Both CPT points use mesh evaluation mode 0.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TimelinePoseGeometry {
    pub origin: [u32; 3],
    pub normal: [u32; 3],
    pub reference: [u32; 3],
    pub point: [u32; 3],
}

impl TimelinePoseGeometry {
    /// Control.dll RVA 0x27470, yaw call at 0x275da. Leaves the angle in ST(0).
    pub fn yaw(&self, stack: &mut X87Stack, mxcsr: &mut u32, errno: &mut u32) {
        planar_angle_26e20(
            self.normal,
            self.origin,
            self.reference,
            self.point,
            stack,
            mxcsr,
            errno,
        );
    }

    /// Control.dll RVA 0x27470, pitch call at 0x27925. Leaves the angle in ST(0).
    pub fn pitch(&self, stack: &mut X87Stack, mxcsr: &mut u32, errno: &mut u32) {
        let (normal, reference) = self.pitch_plane(stack);
        planar_angle_26e20(
            normal,
            self.origin,
            reference,
            self.point,
            stack,
            mxcsr,
            errno,
        );
    }

    // Control.dll RVA 0x27470, 0x27826..0x27925. The cross product uses
    // live point differences and the projection reloads stored differences.
    pub(super) fn pitch_plane(&self, stack: &mut X87Stack) -> ([u32; 3], [u32; 3]) {
        for i in 0..3 {
            stack.fld_m32(self.point[i]);
            stack.fsub_m32(self.origin[i]);
        }
        let [nx, ny, nz] = self.normal;

        stack.fld_st(1);
        stack.fmul_m32(nz);
        stack.fld_m32(ny);
        stack.fmul_st0_st2();
        stack.fsubp_st1();
        let x = stack.fstp_m32();

        stack.fmul_m32(nx);
        stack.fld_st(2);
        stack.fmul_m32(nz);
        stack.fsubp_st1();
        let y = stack.fstp_m32();

        stack.fld_m32(ny);
        stack.fmul_st0_st2();
        stack.fxch(1);
        stack.fmul_m32(nx);
        stack.fsubp_st1();
        let z = stack.fstp_m32();
        stack.fstp_st0();

        stack.fld_m32(nx);
        stack.fmul_m32(nx);
        stack.fld_m32(nz);
        stack.fmul_m32(nz);
        stack.faddp_st1();
        stack.fld_m32(ny);
        stack.fmul_m32(ny);
        stack.faddp_st1();
        let squared = stack.fstp_m32();

        let difference = subtract_5bb0(self.point, self.origin, stack);
        dot_15fe0(self.normal, difference, stack);
        let dot = stack.fstp_m32();
        let scaled = scale_vector_13a60(stack, self.normal, dot);
        let projection = divide_vector_23bc0(stack, scaled, squared);
        let reference = subtract_5bb0(self.point, projection, stack);
        ([x, y, z], reference)
    }
}

/// Control.dll RVA 0x15f20. The quaternion is at owner +0x244 and the
/// current body matrix is at +0x264. The original owner matrix is unaligned.
pub fn pose_matrix_15f20(
    quaternion: [u32; 4],
    body: &[u32; 16],
    mxcsr: &mut u32,
    stack: &mut X87Stack,
) -> [u32; 16] {
    const QUATERNION: u32 = 0;
    const ROTATION: u32 = 16;
    const BODY: u32 = 84;
    const RESULT: u32 = 160;
    let mut memory = [0u8; 224];
    for (dst, word) in memory[..16].chunks_exact_mut(4).zip(quaternion) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    for (dst, word) in memory[BODY as usize..][..64].chunks_exact_mut(4).zip(body) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    quaternion_matrix_17d70(&mut memory, QUATERNION, ROTATION, stack);
    matrix_product_1c540(&mut memory, RESULT, BODY, ROTATION, mxcsr, stack);
    std::array::from_fn(|i| {
        let offset = RESULT as usize + i * 4;
        u32::from_le_bytes(memory[offset..offset + 4].try_into().unwrap())
    })
}

/// Control.dll RVA 0x27470, point conversion at 0x275c2 after 0x15f20.
pub fn point_in_pose_space(matrix: &[u32; 16], point: &mut [u32; 3], mxcsr: &mut u32) {
    transform_1cef0_mxcsr(matrix[..12].try_into().unwrap(), point, mxcsr);
}

#[cfg(test)]
mod tests;
