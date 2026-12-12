//! The GOG iron_3d.exe launcher. Addresses and module handles are PE32 words.

use std::ffi::CStr;

#[cfg(test)]
mod tests;

/// iron_3d.exe RVA 0x1000. Initializes the block at RVA 0x6550 shared by
/// the shell and game. The return value is the EAX left by the final STOSD.
pub fn init_launch_block(block: &mut [u8; 0x158]) -> u32 {
    block[..4].fill(0);
    block[0x104..0x108].fill(0);
    block[0x84..0xc4].fill(0);
    block[0xc4..0x104].fill(0);
    block[0x108..0x148].fill(0);
    block[0x14c..0x150].copy_from_slice(&1_u32.to_le_bytes());
    block[0x154] = 1;
    block[0x155] = 1;
    block[0x148..0x14c].copy_from_slice(&u32::MAX.to_le_bytes());
    block[0x150..0x154].copy_from_slice(&2_u32.to_le_bytes());
    block[0x156] = 0;
    block[0x157] = 0;
    block[4..0x84].fill(0);
    0
}

/// iron_3d.exe RVA 0x1080. The module handle occupies RVA 0x66cc, the
/// eight export slots start at 0x66ac. The caller frees a nonzero handle
/// even when a symbol is missing.
pub fn load_iron3d(
    module: &mut u32,
    exports: &mut [u32; 8],
    load_library: impl FnOnce(&CStr) -> u32,
    mut get_proc_address: impl FnMut(u32, &CStr) -> u32,
) -> u32 {
    *module = load_library(c"iron3d.dll");
    if *module == 0 {
        return 0;
    }
    exports[0] = get_proc_address(*module, c"getIShell");
    exports[1] = get_proc_address(*module, c"createShell");
    exports[2] = get_proc_address(*module, c"deleteShell");
    exports[3] = get_proc_address(*module, c"getIGame");
    exports[4] = get_proc_address(*module, c"createGame");
    exports[5] = get_proc_address(*module, c"deleteGame");
    exports[6] = get_proc_address(*module, c"createSubsystems");
    exports[7] = get_proc_address(*module, c"deleteSubsystems");

    // The first null check in the EXE follows the eighth lookup.
    if exports[0] == 0
        || exports[1] == 0
        || exports[2] == 0
        || exports[3] == 0
        || exports[4] == 0
        || exports[5] == 0
        || exports[6] == 0
        || exports[7] == 0
    {
        return 0;
    }
    1
}
