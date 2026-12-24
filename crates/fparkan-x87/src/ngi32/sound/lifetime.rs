use super::{enum_sound_c230, Sound, SoundCom, ENUM_SOUND};
use crate::ngi32::{
    construct::{CtorData, DISABLE_DSOUND},
    driver::Heap,
    mixer::{mix_ce30, MixerCom},
    render::Globals,
};
use crate::X87Stack;

pub const SOUND_VTABLE: u32 = 0x100316b8;
pub const LISTENER_IID: [u32; 4] = [0x279afa84, 0x11ce4981, 0x200021a5, 0x60e50baf];
pub type SoundObject = [u32; 0x88 / 4];

pub trait SoundDeviceCom: SoundCom + MixerCom {
    /// Ngi32.dll RVA 0xc4d5, IDirectSound::CreateSoundBuffer (+0x0c).
    fn sound_create_buffer(&mut self, this: u32, desc: &[u32; 9], out: &mut u32, outer: u32)
        -> u32;
    /// Ngi32.dll RVA 0xc550, IDirectSoundBuffer::SetFormat (+0x38).
    fn primary_set_format(&mut self, this: u32, format: &[u8; 18]) -> u32;
    /// Ngi32.dll RVA 0xc571, IDirectSoundBuffer::QueryInterface (+0x00).
    fn primary_query(&mut self, this: u32, iid: &[u32; 4], out: &mut u32) -> u32;
    /// Ngi32.dll RVA 0xc67c, IDirectSoundBuffer::Play (+0x30).
    fn primary_play(&mut self, this: u32, a: u32, b: u32, flags: u32) -> u32;
    /// Ngi32.dll RVA 0xc730, additional object's release (+0x04).
    fn sound_release_aux(&mut self, this: u32) -> u32;
}

/// Ngi32.dll RVA 0xc910, increment the sound object's reference count.
pub fn add_ref_c910(heap: &mut Heap, this: u32) -> u32 {
    let address = this.wrapping_add(0x50);
    let refs = heap.word(address, 0xc914).wrapping_add(1);
    heap.set_word(address, refs, 0xc918);
    refs
}

/// Ngi32.dll RVA 0xccb0, compact the DirectSound device if present.
pub fn compact_ccb0(
    heap: &Heap,
    globals: &mut Globals,
    this: u32,
    compact: impl FnOnce(&mut Globals, u32) -> u32,
) -> u32 {
    let device = heap.word(this.wrapping_add(4), 0xccb4);
    if device == 0 {
        return 0;
    }
    let hresult = compact(globals, device);
    globals.hresult = hresult;
    hresult
}

/// Ngi32.dll RVA 0xc200, niGet3DSound.
pub fn get_sound_c200(sound: &mut Sound, add: impl FnOnce(&mut Sound, u32) -> u32) -> u32 {
    let object = sound.singleton_3a580;
    if object != 0 {
        add(sound, object);
    }
    sound.singleton_3a580
}

/// Ngi32.dll RVA 0xc1e0, release the sound singleton until its slot is cleared.
pub fn detach_c1e0(
    sound: &mut Sound,
    mut eax: u32,
    mut release: impl FnMut(&mut Sound, u32) -> u32,
) -> u32 {
    while sound.singleton_3a580 != 0 {
        eax = release(sound, sound.singleton_3a580);
    }
    eax
}

/// Ngi32.dll RVA 0xc3e0, niCreate3DSound.
#[allow(clippy::too_many_arguments)]
pub fn create_sound_c3e0<C: SoundDeviceCom>(
    com: &mut C,
    stack: &mut X87Stack,
    heap: &mut Heap,
    data: &CtorData,
    globals: &mut Globals,
    sound: &mut Sound,
    request: u32,
    window: u32,
    allocate: impl FnOnce(&mut Heap, &mut C, u32, u32) -> u32,
    add: impl FnOnce(&mut Sound, &mut Heap, u32) -> u32,
) -> u32 {
    let singleton = sound.singleton_3a580;
    if singleton != 0 {
        add(sound, heap, singleton);
        return singleton;
    }

    let force = request & 0x10000 != 0;
    let (mut ds, mut primary, mut listener) = (0, 0, 0);
    if data.direct_sound[1] != 0 && data.dispatch[DISABLE_DSOUND] == 0 {
        globals.hresult =
            com.direct_sound_enumerate_a(ENUM_SOUND, window, &mut |com, guid, words, ctx| {
                enum_sound_c230(com, data, sound, guid, words, ctx)
            });
    }
    if request & 0x20000 == 0 {
        sound.selected_3a584 = 0;
    }
    if data.direct_sound[0] != 0 && data.dispatch[DISABLE_DSOUND] == 0 {
        'open: {
            let hr = com.direct_sound_create(sound.selected_3a584, &mut ds, 0);
            globals.hresult = hr;
            if (hr as i32) < 0 {
                // The failure still passes the output word to the constructor.
                break 'open;
            }
            assert_ne!(ds, 0, "Ngi32.dll RVA 0xc487: null IDirectSound");
            let hr = com.sound_set_cooperative_level(ds, window, 2);
            globals.hresult = hr;
            if (hr as i32) >= 0 {
                let desc = [0x24, if force { 1 } else { 0x11 }, 0, 0, 0, 0, 0, 0, 0];
                let hr = com.sound_create_buffer(ds, &desc, &mut primary, 0);
                globals.hresult = hr;
                if (hr as i32) >= 0 {
                    assert_ne!(primary, 0, "Ngi32.dll RVA 0xc548: null primary buffer");
                    let bits = if request & 0x10 != 0 { 8_u16 } else { 16 };
                    let hz = if request & 0x100 != 0 {
                        22050_u32
                    } else {
                        44100
                    };
                    let step = 2 * (bits >> 3);
                    let mut format = [0; 18];
                    format[0..2].copy_from_slice(&1_u16.to_le_bytes());
                    format[2..4].copy_from_slice(&2_u16.to_le_bytes());
                    format[4..8].copy_from_slice(&hz.to_le_bytes());
                    format[8..12].copy_from_slice(&hz.wrapping_mul(u32::from(step)).to_le_bytes());
                    format[12..14].copy_from_slice(&step.to_le_bytes());
                    format[14..16].copy_from_slice(&bits.to_le_bytes());
                    let hr = com.primary_set_format(primary, &format);
                    globals.hresult = hr;
                    if force {
                        break 'open;
                    }
                    if (hr as i32) >= 0 {
                        let hr = com.primary_query(primary, &LISTENER_IID, &mut listener);
                        globals.hresult = hr;
                        if (hr as i32) >= 0 {
                            break 'open;
                        }
                    }
                    // @0xc57c: clean up the primary buffer after SetFormat or QueryInterface.
                    if primary != 0 {
                        com.sound_release(primary);
                        primary = 0;
                    }
                }
            }
            // @0xc58e: a failed CreateSoundBuffer can leave primary nonzero.
            if ds != 0 {
                com.sound_release(ds);
                ds = 0;
            }
        }
    }

    let this = allocate(heap, com, 0x88, 0xc5a5);
    let object = if this != 0 {
        let obj: &mut SoundObject = heap
            .blocks
            .get_mut(&this)
            .and_then(|words| words.as_mut_slice().try_into().ok())
            .unwrap_or_else(|| panic!("Ngi32.dll RVA 0xc5f0: invalid sound block {this:#x}"));
        construct_c5f0(
            com,
            stack,
            globals,
            sound,
            this,
            obj,
            [ds, primary, listener, request, window],
        )
    } else {
        // The allocated COM outputs are left alone when operator new fails.
        0
    };
    sound.singleton_3a580 = object;
    object
}

/// Ngi32.dll RVA 0xc5f0, sound object constructor.
pub fn construct_c5f0(
    com: &mut impl SoundDeviceCom,
    stack: &mut X87Stack,
    globals: &mut Globals,
    sound: &mut Sound,
    this: u32,
    obj: &mut SoundObject,
    [ds, primary, listener, request, window]: [u32; 5],
) -> u32 {
    obj[0x08 / 4] = primary;
    obj[0x0c / 4] = listener;
    obj[0x64 / 4] = window;
    obj[0x04 / 4] = ds;
    obj[0x50 / 4] = 1;
    obj[0x54 / 4] = 0x3f800000;
    for offset in [0x58, 0x5c, 0x60, 0x6c, 0x70, 0x74, 0x78] {
        obj[offset / 4] = 0;
    }
    obj[0x80 / 4] = 0xbf800000;
    obj[0x84 / 4] = 0xbf800000;
    obj[0] = SOUND_VTABLE;
    obj[0x7c / 4] = (request >> 16) & 1;

    if ds != 0 && request & 0x1000 != 0 {
        assert_ne!(primary, 0, "Ngi32.dll RVA 0xc675: null primary buffer");
        globals.hresult = com.primary_play(primary, 0, 0, 1);
    }
    stack.fld_m32(if request & 1 != 0 {
        0xbf800000
    } else {
        0x3f800000
    });
    obj[0x68 / 4] = stack.fstp_m32();
    sound.mode_3a590 = 0;
    if request & 0x100000 != 0 {
        sound.mode_3a590 = 1;
    } else if request & 0x200000 != 0 {
        sound.mode_3a590 = 2;
    }
    // The WAVEFORMATEX stores at 0xc6d1..0xc6f4 only affect the local frame.
    if this.wrapping_add(0x80) != 0 {
        obj[0x80 / 4] = 0;
        mix_ce30(com, stack, 2, 0, &mut obj[0x80 / 4]);
    }
    if this.wrapping_add(0x84) != 0 {
        obj[0x84 / 4] = 0;
        mix_ce30(com, stack, 1, 0, &mut obj[0x84 / 4]);
    }
    this
}

/// Ngi32.dll RVA 0xc730, sound object destructor.
pub fn destroy_c730(
    com: &mut impl SoundDeviceCom,
    stack: &mut X87Stack,
    obj: &mut SoundObject,
) -> u32 {
    obj[0] = SOUND_VTABLE;
    for offset in [0x0c, 0x08, 0x04] {
        let pointer = obj[offset / 4];
        if pointer != 0 {
            com.sound_release(pointer);
            obj[offset / 4] = 0;
        }
    }
    if obj[0x78 / 4] != 0 {
        com.sound_release_aux(obj[0x78 / 4]);
        obj[0x78 / 4] = 0;
    }
    let mut volume = obj[0x80 / 4];
    if volume != 0xbf800000 {
        mix_ce30(com, stack, 2, 1, &mut volume);
    }
    let mut volume = obj[0x84 / 4];
    if volume != 0xbf800000 {
        mix_ce30(com, stack, 1, 1, &mut volume)
    } else {
        volume
    }
}

/// Ngi32.dll RVA 0xc920, decrement the reference count and release the singleton.
pub fn release_c920<C: SoundDeviceCom>(
    com: &mut C,
    stack: &mut X87Stack,
    heap: &mut Heap,
    sound: &mut Sound,
    this: u32,
    delete: impl FnOnce(&mut Heap, &mut C, u32, u32),
) -> u32 {
    let address = this.wrapping_add(0x50);
    let refs = heap.word(address, 0xc923).wrapping_sub(1);
    heap.set_word(address, refs, 0xc92c);
    if (refs as i32) <= 0 {
        let obj: &mut SoundObject = heap
            .blocks
            .get_mut(&this)
            .and_then(|words| words.as_mut_slice().try_into().ok())
            .unwrap_or_else(|| panic!("Ngi32.dll RVA 0xc730: invalid sound block {this:#x}"));
        destroy_c730(com, stack, obj);
        delete(heap, com, this, 0xc939);
        sound.singleton_3a580 = 0;
    }
    refs
}

#[cfg(test)]
mod tests;
