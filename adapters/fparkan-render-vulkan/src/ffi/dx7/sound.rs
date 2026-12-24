//! The GOG DirectSound profile from the Ngi32.dll startup capture. The
//! interfaces and reference counts exist only in the Dx7 object model.

use fparkan_x87::ngi32::sound::lifetime::{SoundDeviceCom, LISTENER_IID};
use fparkan_x87::ngi32::sound::{EnumSound, SoundCom, ENUM_SOUND};

use super::{win32, Dx7, Object};

const DEVICES: [(u32, [u32; 4]); 4] = [
    (0, [0; 4]),
    (0x03290b40, [0xc91cb750, 0x4e1bb33b, 0x17c52f80, 0x11dc2b55]),
    (0x03290860, [0x09989917, 0x4c638196, 0x694e28a4, 0xa441a01f]),
    (0x03290ec8, [0xf2d839e4, 0x4e336619, 0x25936f85, 0x2b0e3611]),
];
const ENUM_DEVICE: u32 = 0x03291380;
const MAIN_DEVICE: u32 = 0x032912a8;
const PRIMARY: u32 = 0x03299908;
const LISTENER: u32 = 0x032998b0;

impl Dx7 {
    // Ngi32.dll RVA 0xccbe, IDirectSound::Compact (+0x1c).
    pub(in crate::ffi) fn sound_compact(&mut self, this: u32) -> u32 {
        let call = "Ngi32.dll RVA 0xccbe";
        assert!(
            this == MAIN_DEVICE && matches!(self.object(this, call), Object::DirectSound),
            "{call}: unsupported Compact request"
        );
        0
    }
}

impl SoundCom for Dx7 {
    // Ngi32.dll RVA 0xc435 / 0xc3aa, DirectSoundEnumerateA at 0x3a380.
    fn direct_sound_enumerate_a(
        &mut self,
        callback: u32,
        context: u32,
        each: &mut EnumSound<'_, Self>,
    ) -> u32 {
        assert_eq!(
            callback, ENUM_SOUND,
            "Ngi32.dll RVA 0xc435 / 0xc3aa: unsupported sound enumeration callback"
        );
        assert!(
            context == 0 || context == self.window,
            "Ngi32.dll RVA 0xc435 / 0xc3aa: unsupported sound enumeration window"
        );
        let previous = self.sound_enumeration_window;
        for (guid, words) in &DEVICES {
            self.sound_enumeration_window = Some(context);
            if each(self, *guid, words, context) == 0 {
                break;
            }
        }
        self.sound_enumeration_window = previous;
        0
    }

    // Ngi32.dll RVA 0xc248 / 0xc470, DirectSoundCreate at 0x3a37c.
    fn direct_sound_create(&mut self, guid: u32, out: &mut u32, outer: u32) -> u32 {
        let (handle, known_guid, call) = if self.sound_enumeration_window.is_some() {
            (
                ENUM_DEVICE,
                DEVICES.iter().any(|&(address, _)| guid == address),
                "Ngi32.dll RVA 0xc248",
            )
        } else {
            (MAIN_DEVICE, guid == 0, "Ngi32.dll RVA 0xc470")
        };
        assert!(
            *out == 0 && outer == 0 && known_guid && !self.objects.contains_key(&handle),
            "{call}: unsupported DirectSoundCreate request"
        );
        *out = self.create(handle, Object::DirectSound);
        0
    }

    // Ngi32.dll RVA 0xc25e, GetForegroundWindow.
    fn get_foreground_window(&mut self) -> u32 {
        let window = match self.hwnd {
            Some(_) => win32::get_foreground_window() as u32,
            None => self.window,
        };
        if let Some(expected) = &mut self.sound_enumeration_window {
            *expected = window;
        }
        window
    }

    // Ngi32.dll RVA 0xc268, GetDesktopWindow.
    fn get_desktop_window(&mut self) -> u32 {
        assert!(
            self.hwnd.is_some(),
            "Ngi32.dll RVA 0xc268: unsupported desktop window request"
        );
        let window = win32::get_desktop_window() as u32;
        if let Some(expected) = &mut self.sound_enumeration_window {
            *expected = window;
        }
        window
    }

    // Ngi32.dll RVA 0xc278 / 0xc48d, IDirectSound::SetCooperativeLevel.
    fn sound_set_cooperative_level(&mut self, this: u32, window: u32, level: u32) -> u32 {
        let (handle, expected_window, expected_level, call) = match self.sound_enumeration_window {
            Some(window) => (ENUM_DEVICE, window, 1, "Ngi32.dll RVA 0xc278"),
            None => (MAIN_DEVICE, self.window, 2, "Ngi32.dll RVA 0xc48d"),
        };
        assert!(
            this == handle
                && window == expected_window
                && level == expected_level
                && matches!(self.object(this, call), Object::DirectSound),
            "{call}: unsupported SetCooperativeLevel request"
        );
        0
    }

    // Ngi32.dll RVA 0xc2a5, IDirectSound::GetCaps.
    fn sound_get_caps(&mut self, this: u32, caps: &mut [u32; 24]) -> u32 {
        let call = "Ngi32.dll RVA 0xc2a5";
        assert!(
            this == ENUM_DEVICE
                && matches!(self.object(this, call), Object::DirectSound)
                && caps[0] == 0x60
                && caps[1..] == [0; 23],
            "{call}: unsupported DirectSound capability request"
        );
        caps[..8].copy_from_slice(&[0x60, 0xf1f, 0x64, 0x30d40, 1, 1, 1, 1]);
        0
    }

    // Ngi32.dll RVA 0xc380, 0xc587, 0xc599, 0xc747, 0xc757 and 0xc767,
    // Release through the +8 slot on the corresponding interface.
    fn sound_release(&mut self, this: u32) -> u32 {
        match this {
            ENUM_DEVICE => self.release(this, "Ngi32.dll RVA 0xc380", |object| matches!(object, Object::DirectSound)),
            MAIN_DEVICE => self.release(this, "Ngi32.dll RVA 0xc599 / 0xc767", |object| matches!(object, Object::DirectSound)),
            PRIMARY => self.release(this, "Ngi32.dll RVA 0xc587 / 0xc757", |object| matches!(object, Object::SoundPrimary)),
            LISTENER => self.release(this, "Ngi32.dll RVA 0xc747", |object| matches!(object, Object::SoundListener)),
            _ => panic!("Ngi32.dll RVA 0xc380 / 0xc587 / 0xc599 / 0xc747 / 0xc757 / 0xc767: unknown sound interface {this:#x}"),
        }
    }
}

impl SoundDeviceCom for Dx7 {
    // Ngi32.dll RVA 0xc4d5, IDirectSound::CreateSoundBuffer.
    fn sound_create_buffer(
        &mut self,
        this: u32,
        desc: &[u32; 9],
        out: &mut u32,
        outer: u32,
    ) -> u32 {
        let call = "Ngi32.dll RVA 0xc4d5";
        assert!(
            this == MAIN_DEVICE
                && matches!(self.object(this, call), Object::DirectSound)
                && matches!(*desc, [0x24, 1 | 0x11, 0, 0, 0, 0, 0, 0, 0])
                && *out == 0
                && outer == 0
                && !self.objects.contains_key(&PRIMARY),
            "{call}: unsupported CreateSoundBuffer request"
        );
        *out = self.create(PRIMARY, Object::SoundPrimary);
        0
    }

    // Ngi32.dll RVA 0xc550, IDirectSoundBuffer::SetFormat.
    fn primary_set_format(&mut self, this: u32, format: &[u8; 18]) -> u32 {
        let call = "Ngi32.dll RVA 0xc550";
        assert!(
            this == PRIMARY
                && matches!(self.object(this, call), Object::SoundPrimary)
                && matches!(
                    *format,
                    [1, 0, 2, 0, 0x22, 0x56, 0, 0, 0x88, 0x58, 1, 0, 4, 0, 16, 0, 0, 0]
                        | [1, 0, 2, 0, 0x44, 0xac, 0, 0, 0x10, 0xb1, 2, 0, 4, 0, 16, 0, 0, 0]
                ),
            "{call}: unsupported primary sound format"
        );
        0
    }

    // Ngi32.dll RVA 0xc571, IDirectSoundBuffer::QueryInterface.
    fn primary_query(&mut self, this: u32, iid: &[u32; 4], out: &mut u32) -> u32 {
        let call = "Ngi32.dll RVA 0xc571";
        assert!(
            this == PRIMARY
                && matches!(self.object(this, call), Object::SoundPrimary)
                && *iid == LISTENER_IID
                && *out == 0
                && !self.objects.contains_key(&LISTENER),
            "{call}: unsupported sound interface query"
        );
        *out = self.create(LISTENER, Object::SoundListener);
        0
    }

    // Ngi32.dll RVA 0xc67c, IDirectSoundBuffer::Play.
    fn primary_play(&mut self, _: u32, _: u32, _: u32, _: u32) -> u32 {
        panic!("Ngi32.dll RVA 0xc67c: unsupported primary sound playback request")
    }

    // Ngi32.dll RVA 0xc776, Release on the auxiliary object.
    fn sound_release_aux(&mut self, _: u32) -> u32 {
        panic!("Ngi32.dll RVA 0xc776: unsupported auxiliary sound release")
    }
}

#[cfg(test)]
mod tests;
