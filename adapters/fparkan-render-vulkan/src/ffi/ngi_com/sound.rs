use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::ngi32::sound::lifetime::{
    add_ref_c910, create_sound_c3e0, get_sound_c200, release_c920, SOUND_VTABLE,
};

use super::{Dx7, Ngi};

impl Ngi {
    /// Ngi32.dll RVA 0xc200, dispatch the singleton's AddRef at 0xc209.
    fn get_sound_c200(&mut self) -> u32 {
        get_sound_c200(&mut self.sound, |_, pointer| {
            assert_eq!(
                self.heap.word(pointer, 0xc209),
                SOUND_VTABLE,
                "Ngi32.dll RVA 0xc209: invalid sound vtable"
            );
            add_ref_c910(&mut self.heap, pointer)
        })
    }

    /// Dispatch services.dll's calls to the Ngi32.dll sound Release at 0xc920.
    fn release_sound_c920(&mut self, dx7: &mut Dx7, pointer: u32, rva: u32) -> u32 {
        assert_eq!(
            self.heap.word(pointer, rva),
            SOUND_VTABLE,
            "services.dll RVA {rva:#x}: invalid Ngi32 sound vtable"
        );
        release_c920(
            dx7,
            &mut self.terrain_view.stack,
            &mut self.heap,
            &mut self.sound,
            pointer,
            delete_block,
        )
    }

    /// services.dll RVA 0x11900, open the Ngi32 sound object.
    pub(in crate::ffi) fn open_sound_11900(&mut self, dx7: &mut Dx7, window: u32) -> bool {
        let mut pointer = self.get_sound_c200();
        if pointer == 0 {
            let before_status = self.terrain_view.stack.status;
            let before_tags = self.terrain_view.stack.tags;
            pointer = create_sound_c3e0(
                dx7,
                &mut self.terrain_view.stack,
                &mut self.heap,
                &self.data,
                &mut self.globals,
                &mut self.sound,
                0x120,
                window,
                new_block,
                |_, heap, pointer| {
                    assert_eq!(
                        heap.word(pointer, 0xc3ef),
                        SOUND_VTABLE,
                        "Ngi32.dll RVA 0xc3ef: invalid sound vtable"
                    );
                    add_ref_c910(heap, pointer)
                },
            );
            if pointer != 0 {
                let words = &self.heap.blocks[&pointer];
                eprintln!(
                    "ngi32_coverage sound_create object={pointer:#010x} window={window:#010x} \
                     ds={:#010x} primary={:#010x} listener={:#010x} flags={:#010x} mode={} \
                     mix={} buffers={} min={} max={} selected={:#010x} memory={:#010x} refs={} \
                     wave={:#010x} cd={:#010x} hr={:#010x} before={before_status:04x}/{before_tags:04x} \
                     after={:04x}/{:04x}",
                    words[1],
                    words[2],
                    words[3],
                    self.sound.flags_3a58c,
                    self.sound.mode_3a590,
                    self.sound.mix_36e30,
                    self.sound.buffers_36e34,
                    self.sound.min_36e38,
                    self.sound.max_36e3c,
                    self.sound.selected_3a584,
                    self.sound.memory_3a588,
                    words[0x50 / 4],
                    words[0x80 / 4],
                    words[0x84 / 4],
                    self.globals.hresult,
                    self.terrain_view.stack.status,
                    self.terrain_view.stack.tags,
                );
            }
        } else {
            self.release_sound_c920(dx7, pointer, 0x11922);
        }
        // The calls through the services object's slots +0x1c and +0x14
        // are outside the ported Ngi32 sound chain.
        pointer != 0
    }

    /// services.dll RVA 0x11950, release the Ngi32 sound object.
    pub(in crate::ffi) fn close_sound_11950(&mut self, dx7: &mut Dx7) {
        let pointer = self.get_sound_c200();
        if pointer != 0 {
            let add = self.heap.blocks[&pointer][0x50 / 4];
            let first = self.release_sound_c920(dx7, pointer, 0x1195f);
            let second = self.release_sound_c920(dx7, pointer, 0x11966);
            eprintln!(
                "ngi32_coverage sound_close object={pointer:#010x} add={add} first={first} \
                 second={second} singleton={:#010x} mapped={}",
                self.sound.singleton_3a580,
                self.heap.blocks.contains_key(&pointer),
            );
        }
        // The call through the services object's +0x14 slot is unported.
    }
}
