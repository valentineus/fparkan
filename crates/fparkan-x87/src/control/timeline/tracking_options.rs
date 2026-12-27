//! Control.dll's position descriptor preparation.

/// Initial words at Control.dll +0x3ca60 through +0x3ca8c.
pub const POSITION_FLAGS: [u32; 12] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048];

/// Control.dll +0x29140. Publish the OR of the twelve live flag words at +0x48028.
pub fn initialize_position_mask_29140(flags: &[u32; 12], mask: &mut u32) {
    let mut value = flags[10];
    for index in (1..=9).rev() {
        value |= flags[index];
    }
    value |= flags[11];
    value |= flags[0];
    *mask = value;
}

/// Control.dll +0x291b0. Snapshot +0x48028 into the Part descriptor
/// at +0x48110. Whole uses a separate descriptor at +0x48000.
pub fn prepare_part_position_291b0(mask: u32, part: &mut [u32; 4]) {
    part[3] = 1;
    part[0] = mask;
    part[1] = 0;
    part[2] = 0;
}

/// Control.dll +0x291e0. Publish the Whole descriptor at +0x48000.
/// The native return leaves the mask in EAX.
pub fn prepare_whole_position_291e0(mask: u32, whole: &mut [u32; 4]) -> u32 {
    whole[1] = 0;
    whole[0] = mask;
    whole[2] = 1;
    whole[3] = 2;
    mask
}

#[cfg(test)]
mod tests;
