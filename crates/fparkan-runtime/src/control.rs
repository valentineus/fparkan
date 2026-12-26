//! Control.dll settings and device table. Handles are 32-bit words in the GOG build.

pub mod device_mode;
pub mod weapon;

use crate::{EffectiveControlDevice, Engine, MissionControlDeviceTableStatus, StartingCockpit};

impl StartingCockpit {
    /// Resolve the first live tag-4 row selected by iron3d.dll RVA 0x7eac0.
    /// A component override may replace the descriptor without moving the device.
    #[must_use]
    pub fn camera_device(self, engine: &Engine) -> Option<&EffectiveControlDevice> {
        let tables = &engine.loaded.as_ref()?.control_device_tables;
        let table = tables
            .get(self.object_index)
            .filter(|table| table.handle == self.handle)
            .or_else(|| tables.iter().find(|table| table.handle == self.handle))?;
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            return None;
        };
        let device = devices.get(search_devices(devices, 0, 4) as usize)?;
        (device.factory_provenance.unit_component_index == self.component_index).then_some(device)
    }
}

/// Control.dll RVA 0x8830. The receiver is owner + 0x0c, count is at +0x5b4.
pub(super) fn device_count(devices: &[EffectiveControlDevice]) -> u32 {
    devices.len() as u32
}

/// Control.dll RVA 0x2c390. Table at +0x5b0, current descriptor at device +0x48.
pub(super) fn device_tag(devices: &[EffectiveControlDevice], index: u32) -> u32 {
    devices[index as usize].descriptor.tag
}

/// Control.dll RVA 0x2c3a0. Both scaled offsets wrap in the x86 address space.
pub(super) fn device_category(
    devices: &[EffectiveControlDevice],
    index: u32,
    read: impl FnOnce(u32) -> Option<u32>,
) -> Option<u32> {
    let device = &devices[(index & 0x3fff_ffff) as usize];
    let tag = device.descriptor.tag;
    read(0x3ccc8u32.wrapping_add(tag.wrapping_mul(4)))
}

// Control.dll data at 0x3ccc4..=0x3cd87, including the words on either side
// of the categories. The lookup itself has no tag range check.
pub(super) fn category_word(rva: u32) -> Option<u32> {
    const WORDS: [u32; 49] = [
        0x305, 0, 4, 4, 0, 2, 3, 0, 0, 2, 5, 5, 0, 0, 0, 1, 0, 3, 2, 0, 1, 3, 5, 4, 0, 4, 0, 3, 5,
        0, 0, 4, 0, 1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768,
    ];
    WORDS.get((rva.wrapping_sub(0x3ccc4) / 4) as usize).copied()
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

/// Control.dll RVA 0x2ea80. Outer slot +0x24 passes the tag in EDX to slot +0x44.
pub(super) fn search_devices(devices: &[EffectiveControlDevice], start: u32, tag: u32) -> u32 {
    find_device_tag(devices, tag, start)
}

/// Control.dll RVA 0x2bb40, selector 0x600 only. Slot +0x18 returns success in AL.
pub(super) fn read_device_state(devices: &[EffectiveControlDevice], index: u32) -> (u32, u32) {
    let word = devices[index as usize]
        .native_word_50_bits
        .expect("Control.dll RVA 0x2bb40 requires device +0x50");
    ((word & !0xff) | 1, word)
}

/// Control.dll RVA 0x2ed60. NEG AL / SBB EAX,EAX masks the output of slot +0x18.
pub(super) fn device_state(index: u32, read: impl FnOnce(u32, u32) -> (u32, u32)) -> u32 {
    let (status, word) = read(index, 0x600);
    0u32.wrapping_sub(u32::from(status as u8 != 0)) & word
}

/// Control.dll RVA 0x2b410, selector 13 only. The cached device is at +0x5bc.
fn cached_command_flag(cached_flags: Option<u32>) -> bool {
    let Some(flags) = cached_flags else {
        return false;
    };
    flags & 0x0800_0000 != 0
}

/// Control.dll RVA 0x2e580, selector 0x75 only. None leaves the out pointer intact.
pub(super) fn command_property(index: u32, count: u32, cached_flags: Option<u32>) -> Option<u32> {
    if index >= count {
        return None;
    }
    Some(u32::from(cached_command_flag(cached_flags)))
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
