//! Control.dll camera motion state.

use crate::X87Stack;

/// The fields used by Control.dll RVA 0x23ab0 and 0x234c0.
/// Floating-point fields retain their original binary32 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraMotion {
    pub time_origin: u32,        // +0xa0
    pub power: u32,              // +0xa4
    pub frequency: u32,          // +0xa8
    pub transition_seconds: u32, // +0xac
    pub target: [u32; 3],        // +0xb0
    pub offset: [u32; 3],        // +0xbc
    pub previous: [u32; 3],      // +0xc8
    pub transitioning: u8,       // +0xd4
}

/// Control.dll RVA 0x23ab0. `clock` is the owner's +0xe4 word in milliseconds.
/// The caller supplies the x87 state at the call boundary.
pub fn camera_motion_update_23ab0(
    motion: &mut CameraMotion,
    stack: &mut X87Stack,
    clock: u32,
    vector: [u32; 3],
) {
    const SECONDS_PER_MILLISECOND: u32 = 0x3a83_126f;
    const LENGTH_THRESHOLD: u32 = 0x3e99_999a;
    const HALF: u32 = 0x3f00_0000;
    // Keep the time and the original components live until the comparison.
    // The original compares the 24-bit x87 sum before any binary32 store.
    stack.fld_m32(SECONDS_PER_MILLISECOND);
    stack.fmul_m32(clock);
    stack.fld_m32(vector[2]);
    stack.fld_m32(vector[1]);
    stack.fld_m32(vector[0]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fcomp_m32(LENGTH_THRESHOLD);
    stack.fstp_st0();
    let decision = stack.status;
    stack.fstp_st0();
    stack.fstp_st0();

    // C0 is also set for an unordered comparison.
    if decision & 0x0100 == 0 {
        let mut halves = [0_u32; 3];
        for i in 0..3 {
            stack.fld_m32(vector[i]);
            stack.fmul_m32(HALF);
            halves[i] = stack.fstp_m32();
        }
        let time = stack.fstp_m32();
        motion.previous = motion.offset;
        motion.target = halves;
        motion.time_origin = time;
        motion.transitioning = 1;
    } else if motion.transitioning != 0 {
        motion.time_origin = stack.fstp_m32();
        motion.previous = motion.offset;
        motion.target = motion.offset;
        motion.transitioning = 0;
    } else {
        stack.fstp_st0();
    }
}

#[cfg(test)]
mod tests;
