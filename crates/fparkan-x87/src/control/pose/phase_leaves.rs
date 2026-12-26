//! Control.dll physical pose history and signed movement rate.

use crate::X87Stack;

/// Control.dll RVA 0x145b0. Copy T264 to T2a4 and clear the three
/// cached movement components. This leaf performs no floating-point work.
pub fn save_pose_history_145b0(
    current: &[u32; 16],
    previous: &mut [u32; 16],
    cached_delta: &mut [u32; 3],
) {
    *previous = *current;
    *cached_delta = [0; 3];
}

/// Control.dll RVA 0x28990. Return the word stored at device+0xe8.
/// The selected row supplies divisor_bits. Only the vector's Z is used.
pub fn movement_rate_28990(
    z_bits: u32,
    flags: u32,
    divisor_bits: u32,
    stack: &mut X87Stack,
) -> u32 {
    stack.fld_m32(z_bits);
    if flags & 0x0400_0000 == 0 {
        stack.fmul_m32(0xbf80_0000);
    }
    stack.fdiv_m32(divisor_bits);
    stack.fstp_m32()
}

#[cfg(test)]
mod tests;
