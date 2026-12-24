use fparkan_x87::iron3d::volume::apply_volume_5bd38;
use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::ngi32::mixer::{get_volume_d0b0, set_volume_d080};
use fparkan_x87::ngi32::sound::group::{create_group_c7d0, release_group_da90, SOUND_GROUP_VTABLE};
use fparkan_x87::ngi32::sound::lifetime::{
    add_ref_c910, create_sound_c3e0, get_sound_c200, release_c920, SOUND_VTABLE,
};
use fparkan_x87::ngi32::sound::listener::create_listener_c8c0;
use fparkan_x87::ngi32::sound::sound_caps_c390;
use fparkan_x87::world3d::{close_world_sound_144c1, init_world_sound_13f39};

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

    /// Dispatch the caller's slot +0x04 to the Ngi32.dll sound Release at 0xc920.
    fn release_sound_c920(&mut self, dx7: &mut Dx7, pointer: u32, module: &str, rva: u32) -> u32 {
        assert_eq!(
            self.heap.word(pointer, rva),
            SOUND_VTABLE,
            "{module} RVA {rva:#x}: invalid Ngi32 sound vtable"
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
            self.release_sound_c920(dx7, pointer, "services.dll", 0x11922);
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
            let first = self.release_sound_c920(dx7, pointer, "services.dll", 0x1195f);
            let second = self.release_sound_c920(dx7, pointer, "services.dll", 0x11966);
            eprintln!(
                "ngi32_coverage sound_close object={pointer:#010x} add={add} first={first} \
                 second={second} singleton={:#010x} mapped={}",
                self.sound.singleton_3a580,
                self.heap.blocks.contains_key(&pointer),
            );
        }
        // The call through the services object's +0x14 slot is unported.
    }

    /// iron3d.dll RVA 0x5bbc0 @0x5bd27..0x5c056, apply the profile's volumes.
    pub(in crate::ffi) fn volume_5bd27(
        &mut self,
        dx7: &mut Dx7,
        exists: impl FnMut(&str) -> bool,
        read: impl FnMut(&str) -> i32,
    ) -> u32 {
        let pointer = self.get_sound_c200();
        if pointer == 0 {
            return 0;
        }
        assert_eq!(
            self.heap.word(pointer, 0x5bd38),
            SOUND_VTABLE,
            "iron3d.dll RVA 0x5bd38: invalid Ngi32 sound vtable"
        );
        let before_status = self.terrain_view.stack.status;
        let before_tags = self.terrain_view.stack.tags;
        apply_volume_5bd38(
            dx7,
            &mut self.terrain_view.stack,
            exists,
            read,
            |dx7, stack, kind, address, value| {
                let eax = get_volume_d0b0(dx7, stack, kind, address, value);
                eprintln!(
                    "ngi32_coverage sound_mixer write=0 kind={kind} value={value:08x} \
                     eax={eax} sw={:04x} tw={:04x}",
                    stack.status, stack.tags
                );
                eax
            },
            |dx7, stack, kind, value| {
                let eax = set_volume_d080(dx7, stack, kind, value);
                eprintln!(
                    "ngi32_coverage sound_mixer write=1 kind={kind} value={value:08x} \
                     eax={eax} sw={:04x} tw={:04x}",
                    stack.status, stack.tags
                );
                eax
            },
        );
        let add = self.heap.blocks[&pointer][0x50 / 4];
        let release = self.release_sound_c920(dx7, pointer, "iron3d.dll", 0x5c053);
        eprintln!(
            "ngi32_coverage sound_volume object={pointer:#010x} add={add} release={release} \
             before={before_status:04x}/{before_tags:04x} after={:04x}/{:04x}",
            self.terrain_view.stack.status, self.terrain_view.stack.tags
        );
        release
    }

    /// World3D.dll RVA 0x14a60 @0x14c1c, query Ngi32.dll 0xc390 with no output pointers.
    pub(in crate::ffi) fn sound_caps_c390(&mut self, dx7: &mut Dx7) -> u32 {
        sound_caps_c390(
            dx7,
            &self.data,
            &mut self.sound,
            &mut self.globals,
            0,
            0,
            |_, _| unreachable!("World3D.dll RVA 0x14c1c: requested no sound caps outputs"),
        )
    }

    /// World3D.dll RVA 0x13e90 @0x13f39..0x13f84, keep and compact the sound object.
    pub(in crate::ffi) fn init_world_sound_13f39(
        &mut self,
        dx7: &mut Dx7,
        options: [u32; 4],
        mode: u32,
    ) -> [u32; 2] {
        let previous = self.sound.singleton_3a580;
        let [request, eax] = init_world_sound_13f39(
            dx7,
            &mut self.terrain_view.stack,
            &mut self.heap,
            &self.data,
            &mut self.globals,
            &mut self.sound,
            &mut self.world_sound_795184,
            options,
            mode,
            self.window_795168,
            new_block,
            |com, _, device| com.sound_compact(device),
        );
        let slot = self.world_sound_795184;
        let words = &self.heap.blocks[&slot];
        eprintln!(
            "ngi32_coverage world3d_sound_open before={previous:08x} object={slot:08x} \
             request={request:08x} ds={:08x} eax={eax:08x} hr={:08x} refs={}",
            words[1],
            self.globals.hresult,
            words[0x50 / 4],
        );
        [request, eax]
    }

    /// World3D.dll RVA 0x14390 @0x144c1..0x144d6, release the world sound reference.
    pub(in crate::ffi) fn close_world_sound_144c1(&mut self, dx7: &mut Dx7, eax: u32) -> u32 {
        let previous = self.world_sound_795184;
        let result = close_world_sound_144c1(
            dx7,
            &mut self.terrain_view.stack,
            &mut self.heap,
            &mut self.sound,
            &mut self.world_sound_795184,
            eax,
            delete_block,
        );
        if previous != 0 {
            eprintln!(
                "ngi32_coverage world3d_sound_close object={previous:08x} refs={result} \
                 world={:08x} singleton={:08x}",
                self.world_sound_795184, self.sound.singleton_3a580,
            );
        }
        result
    }

    /// Terrain.dll RVA 0x4ec60 @0x4ee2e..0x4ee64, create the camera's listener.
    pub(in crate::ffi) fn bind_listener_4ee2e(&mut self, dx7: &mut Dx7, index: usize) {
        let pointer = self.get_sound_c200();
        let pair = match index {
            0 => &mut self.terrain_view.main,
            3 => &mut self.terrain_view.reflection,
            _ => &mut self.terrain_view.instruments[index - 1],
        };
        let owner = pair.owner_address;
        let scene = if owner == 0 { 0 } else { owner.wrapping_add(4) };
        pair.owner[0x194 / 4] = 0;
        assert_ne!(
            pointer, 0,
            "Terrain.dll RVA 0x4ee4a: niGet3DSound returned NULL"
        );
        assert_eq!(
            self.heap.word(pointer, 0x4ee4a),
            SOUND_VTABLE,
            "Terrain.dll RVA 0x4ee4a: invalid Ngi32 sound vtable"
        );
        let listener =
            create_listener_c8c0(&mut self.heap, pointer, 0, scene, |heap, size, rva| {
                new_block(heap, dx7, size, rva)
            });
        pair.owner[0x194 / 4] = listener;
        let add = self.heap.blocks[&pointer][0x50 / 4];
        let release = self.release_sound_c920(dx7, pointer, "Terrain.dll", 0x4ee5d);
        if listener != 0 {
            let words = &self.heap.blocks[&listener];
            eprintln!(
                "ngi32_coverage terrain_listener_new owner={owner:08x} sound={pointer:08x} \
                 listener={listener:08x} scene={:08x} next={:08x} add={add} release={release}",
                words[0x0c / 4],
                words[0x74 / 4],
            );
        }
    }

    /// Terrain.dll RVA 0xe8a0 @0xed07..0xed4c, retain the sound and create the landscape group.
    pub(super) fn bind_landscape_sound_ed07(&mut self, dx7: &mut Dx7, base: u32) {
        let sound = self.get_sound_c200();
        let sound_slot = base.wrapping_add(0x7bf8);
        self.heap.set_word(sound_slot, sound, 0xed0e);
        assert_ne!(
            sound, 0,
            "Terrain.dll RVA 0xed25: 0x4fe60 for missing sound is not ported"
        );
        let device = self.heap.word(sound_slot, 0xed2a);
        assert_eq!(
            self.heap.word(device, 0xed34),
            SOUND_VTABLE,
            "Terrain.dll RVA 0xed34: invalid Ngi32 sound vtable"
        );
        let scene = if base == 0 { 0 } else { base.wrapping_add(4) };
        let group = create_group_c7d0(
            dx7,
            &mut self.heap,
            &mut self.sound,
            &mut self.globals,
            device,
            0,
            0,
            scene,
            new_block,
            delete_block,
            |_, _, _, _, _, _| {
                panic!("Ngi32.dll RVA 0xe150: sound record configuration is not ported")
            },
            |_, _, _, _, _, _| panic!("Ngi32.dll RVA 0xc859: IDirectSoundBuffer::SetVolume"),
            |_, _, _, _, _, _, _| {
                panic!("Ngi32.dll RVA 0xc86f: IDirectSound3DBuffer::SetMinDistance")
            },
            |_, _, _, _, _| {
                panic!("Ngi32.dll RVA 0xc8a5: IDirectSound3DListener::CommitDeferredSettings")
            },
        );
        self.heap.set_word(base.wrapping_add(0x7bf4), group, 0xed46);
        let words = &self.heap.blocks[&group];
        eprintln!(
            "ngi32_coverage terrain_group_new scene={scene:08x} sound={device:08x} group={group:08x} \
             ds={:08x} next={:08x} refs={} hr={:08x}",
            words[0x18 / 4],
            words[0x1c / 4],
            self.heap.blocks[&device][0x50 / 4],
            self.globals.hresult,
        );
    }

    /// Terrain.dll RVA 0xfff0 @0x100b6..0x100be, release the landscape sound group.
    pub(super) fn release_landscape_group_100b6(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
    ) -> (u32, u32) {
        let group = self.heap.word(scene.wrapping_add(0x7bf0), 0x100b6);
        assert_eq!(
            self.heap.word(group, 0x100bc),
            SOUND_GROUP_VTABLE,
            "Terrain.dll RVA 0x100bc: invalid Ngi32 sound group vtable"
        );
        let result = release_group_da90(
            dx7,
            &mut self.heap,
            &mut self.sound,
            &mut self.globals,
            group,
            |_, _, _, _, _| panic!("Ngi32.dll RVA 0xd9a1: IDirectSoundBuffer::Stop"),
            |_, _, _, _, _| panic!("Ngi32.dll RVA 0xda0a/0xda1d: sound buffer Release"),
            |heap, com, _, _, pointer, rva| {
                delete_block(heap, com, pointer, rva);
                u32::from(pointer != 0)
            },
        );
        (group, result)
    }

    /// Terrain.dll RVA 0xfff0 @0x101d8..0x101e0, release the landscape sound reference.
    pub(super) fn release_landscape_sound_101d8(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
        group: u32,
        result: u32,
    ) {
        let device = self.heap.word(scene.wrapping_add(0x7bf4), 0x101d8);
        let refs = self.release_sound_c920(dx7, device, "Terrain.dll", 0x101de);
        let singleton = self.sound.singleton_3a580;
        let head = if singleton == 0 {
            0
        } else {
            self.heap.blocks[&singleton][0x70 / 4]
        };
        eprintln!(
            "ngi32_coverage terrain_group_free scene={scene:08x} sound={device:08x} group={group:08x} \
             result={result:08x} refs={refs} head={head:08x} mapped={}",
            self.heap.mapped(group),
        );
    }
}
