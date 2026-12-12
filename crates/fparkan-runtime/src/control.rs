//! Control.dll settings and device table. Handles are 32-bit words in the GOG build.

use crate::EffectiveControlDevice;

/// Control.dll RVA 0x8830. The receiver is owner + 0x0c, count is at +0x5b4.
pub(super) fn device_count(devices: &[EffectiveControlDevice]) -> u32 {
    devices.len() as u32
}

/// Control.dll RVA 0x2c390. Table at +0x5b0, current descriptor at device +0x48.
pub(super) fn device_tag(devices: &[EffectiveControlDevice], index: u32) -> u32 {
    devices[index as usize].descriptor.tag
}

/// Control.dll RVA 0x2c3c0. EDX is the tag, the stack argument is inclusive.
pub(super) fn find_device_tag(devices: &[EffectiveControlDevice], tag: u32, mut index: u32) -> u32 {
    let count = devices.len() as u32;
    while index < count {
        if devices[index as usize].descriptor.tag == tag {
            return index;
        }
        index += 1;
    }
    u32::MAX
}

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
