//! Ngi32.dll DirectSound device selection and capability queries.

use super::construct::CtorData;
use super::render::Globals;

pub mod group;
pub mod lifetime;
pub mod listener;

pub const ENUM_SOUND: u32 = 0x1000c230;
pub const SOUND_GUID: u32 = 0x1003a4a0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound {
    pub mix_36e30: u32,
    pub buffers_36e34: u32,
    pub min_36e38: u32,
    pub max_36e3c: u32,
    pub guid_3a4a0: [u32; 4],
    pub singleton_3a580: u32,
    pub selected_3a584: u32,
    pub memory_3a588: u32,
    pub flags_3a58c: u32,
    pub mode_3a590: u32,
}

impl Default for Sound {
    // Ngi32.dll image words at RVAs 0x36e30..0x36e3c, 0x3a4a0 and 0x3a580..0x3a590.
    fn default() -> Self {
        Self {
            mix_36e30: u32::MAX,
            buffers_36e34: u32::MAX,
            min_36e38: 100,
            max_36e3c: 100000,
            guid_3a4a0: [0; 4],
            singleton_3a580: 0,
            selected_3a584: 0,
            memory_3a588: 0,
            flags_3a58c: 0,
            mode_3a590: 0,
        }
    }
}

pub type EnumSound<'a, C> = dyn FnMut(&mut C, u32, &[u32; 4], u32) -> u32 + 'a;

pub trait SoundCom {
    /// Ngi32.dll RVA 0xc390, DirectSoundEnumerateA in .data 0x3a380.
    fn direct_sound_enumerate_a(
        &mut self,
        callback: u32,
        context: u32,
        each: &mut EnumSound<'_, Self>,
    ) -> u32;
    /// Ngi32.dll RVA 0xc248, DirectSoundCreate in .data 0x3a37c.
    fn direct_sound_create(&mut self, guid: u32, out: &mut u32, outer: u32) -> u32;
    /// Ngi32.dll IAT RVA 0x31148.
    fn get_foreground_window(&mut self) -> u32;
    /// Ngi32.dll IAT RVA 0x3114c.
    fn get_desktop_window(&mut self) -> u32;
    /// Ngi32.dll RVA 0xc230, IDirectSound::SetCooperativeLevel (+0x18).
    fn sound_set_cooperative_level(&mut self, this: u32, window: u32, level: u32) -> u32;
    /// Ngi32.dll RVA 0xc230, IDirectSound::GetCaps (+0x10).
    fn sound_get_caps(&mut self, this: u32, caps: &mut [u32; 24]) -> u32;
    /// Ngi32.dll RVA 0xc230, IDirectSound::Release (+0x08).
    fn sound_release(&mut self, this: u32) -> u32;
}

/// Ngi32.dll RVA 0xc230, DirectSound enumeration callback.
pub fn enum_sound_c230(
    com: &mut impl SoundCom,
    data: &CtorData,
    sound: &mut Sound,
    guid: u32,
    words: &[u32; 4],
    context: u32,
) -> u32 {
    assert_ne!(
        data.direct_sound[0], 0,
        "Ngi32.dll RVA 0xc248: missing DirectSoundCreate"
    );
    let mut ds = 0;
    let hr = com.direct_sound_create(guid, &mut ds, 0);
    if (hr as i32) < 0 {
        return 1;
    }
    let mut hwnd = context;
    if hwnd == 0 {
        hwnd = com.get_foreground_window();
        if hwnd == 0 {
            hwnd = com.get_desktop_window();
        }
    }
    assert_ne!(ds, 0, "Ngi32.dll RVA 0xc272: null IDirectSound");
    let hr = com.sound_set_cooperative_level(ds, hwnd, 1);
    if (hr as i32) >= 0 {
        let mut caps = [0; 24];
        caps[0] = 0x60;
        let hr = com.sound_get_caps(ds, &mut caps);
        if (hr as i32) >= 0
            && (sound.mix_36e30 as i32, sound.buffers_36e34 as i32)
                < (caps[5] as i32, caps[11] as i32)
        {
            sound.selected_3a584 = 0;
            if guid != 0 {
                sound.guid_3a4a0 = *words;
                sound.selected_3a584 = SOUND_GUID;
            }
            sound.mix_36e30 = caps[5];
            sound.memory_3a588 = caps[17];
            sound.buffers_36e34 = caps[11];
            sound.min_36e38 = if caps[2] == 0 { 100 } else { caps[2] };
            sound.max_36e3c = if caps[3] == 0 { 100000 } else { caps[3] };
            sound.flags_3a58c =
                (if caps[11] == 0 { 0x10000 } else { 0 }) | ((caps[1] & 12) << 2) | (caps[1] & 2);
        }
    }
    com.sound_release(ds);
    1
}

/// Ngi32.dll RVA 0xc390, niGet3DSoundCaps.
pub fn sound_caps_c390(
    com: &mut impl SoundCom,
    data: &CtorData,
    sound: &mut Sound,
    globals: &mut Globals,
    memory_out: u32,
    buffers_out: u32,
    mut store: impl FnMut(u32, u32),
) -> u32 {
    if data.direct_sound[1] != 0 && sound.flags_3a58c == 0 {
        globals.hresult =
            com.direct_sound_enumerate_a(ENUM_SOUND, 0, &mut |com, guid, words, ctx| {
                enum_sound_c230(com, data, sound, guid, words, ctx)
            });
    }
    if memory_out != 0 {
        store(memory_out, sound.memory_3a588);
    }
    if buffers_out != 0 {
        store(buffers_out, sound.buffers_36e34);
    }
    sound.flags_3a58c
}

#[cfg(test)]
mod device_tests;
