//! Control.dll settings. Handles are 32-bit words in the GOG build.

/// Control.dll RVA 0x32d74. Import thunk for World3D.dll!CreateGameSettings.
pub fn create_game_settings(create: impl FnOnce() -> u32) -> u32 {
    create()
}

/// Control.dll RVA 0x32260. Pass the global block at RVA 0x42478 to slot +0x24.
pub fn initialize_settings(
    block: &mut [u8],
    create: impl FnOnce() -> u32,
    register: impl FnOnce(u32, u32, &mut [u8]) -> u32,
) -> u32 {
    let settings = create_game_settings(create);
    register(settings, 0x15, block)
}
