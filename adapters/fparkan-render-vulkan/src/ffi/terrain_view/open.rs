use fparkan_x87::ngi32::driver::Heap;

use super::*;
use crate::ffi::terrain_buffers::shade::get_shade_27720;

mod bind;
mod frustum;

// Terrain.dll RVA 0x2a070, CShade::StartOfFrame through 0x2a0dd.
fn start_of_frame_2a070<C>(
    ctx: &mut C,
    heap: fn(&mut C) -> &mut Heap,
    shade: u32,
    pair: &CameraPair,
    query: impl FnOnce(&mut C, &CameraPair, u32, u32, &mut u32) -> u32,
    mut report: impl FnMut(&mut C, u32, [u32; 3]),
) {
    assert_eq!(
        pair.component[0], 0x10066344,
        "Terrain.dll RVA 0x2a08b: invalid camera component vtable"
    );
    // The original stack slot is not initialized before the query. The
    // callback writes its output; the game stops at 0x2a0a4 on query failure.
    let mut out = 0;
    if query(ctx, pair, pair.component_address, 8, &mut out) == 0 {
        report(ctx, 0x2a0a4, [0x6a3fc, 0x6c144, 0x6c15c]);
    }
    heap(ctx).set_word(shade.wrapping_add(0xc), out, 0x2a0b6);
    heap(ctx).set_word(shade.wrapping_add(0xbb8), pair.component_address, 0x2a0b9);
    let reflection = buffering_camera::reflection_4e470(&pair.component, ctx, &mut report);
    heap(ctx).set_word(shade.wrapping_add(0xbcc), reflection, 0x2a0c4);
    let buffer = buffering_camera::prim_buffer_4d8a0(&pair.component, ctx, &mut report);
    let _component = heap(ctx).word(shade.wrapping_add(0xbb8), 0x2a0d1);
    heap(ctx).set_word(shade.wrapping_add(0x10), buffer, 0x2a0dd);
}

// Terrain.dll RVA 0x4fd40, stdSetCurrentCamera2.
fn set_current_camera_4fd40<C>(
    ctx: &mut C,
    current: u32,
    owner: u32,
    query: impl FnOnce(&mut C, u32, u32, &mut u32) -> u32,
    report: impl FnOnce(&mut C, [u32; 3]),
    open: impl FnOnce(&mut C, u32) -> Option<u32>,
) -> Option<u32> {
    if current == 0 {
        return Some(0);
    }
    let mut slot = owner;
    if query(ctx, owner, 0x12, &mut slot) == 0 {
        report(ctx, [0x6a3fc, 0x6e144, 0x6c124]);
    }
    open(ctx, slot)
}

impl Ngi {
    // Terrain.dll RVA 0x4d4d0, shared camera opening through the represented prefix.
    pub(in crate::ffi) fn open_camera_4d4d0(
        &mut self,
        dx7: &mut Dx7,
        pair: &mut CameraPair,
    ) -> Option<u32> {
        assert_eq!(
            pair.component[0], 0x10066344,
            "Terrain.dll RVA 0x4d4dd: invalid camera component vtable"
        );
        let mut owner = pair.component_address;
        buffering_camera::query_4d140(
            &pair.component,
            pair.component_address,
            8,
            &mut owner,
            |this, id, out| pair.query_owner(this, id, out),
        );
        self.terrain_view.owner_7355c = owner;
        assert_eq!(
            owner, pair.owner_address,
            "Terrain.dll RVA 0x4d4f2: unknown camera owner"
        );
        self.submit_camera_pair(dx7, pair);

        assert_ne!(
            self.terrain_buffers.shade_flag_72048, 0,
            "Terrain.dll RVA 0x4d4f5: CShade is not loaded"
        );
        let shade = get_shade_27720(
            &mut (&mut *self, &mut *dx7),
            |(ngi, dx7)| (&mut **ngi, &mut **dx7),
            |_, _, _| Err("Terrain.dll RVA 0x4d4f5: CShade constructor requires World3D".into()),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_ne!(shade, 0, "Terrain.dll RVA 0x4d4f5: missing CShade");
        assert_eq!(
            self.heap.word(shade, 0x4d4fa),
            0x10065108,
            "Terrain.dll RVA 0x4d4fa: invalid CShade vtable"
        );
        start_of_frame_2a070(
            &mut self.heap,
            |heap| heap,
            shade,
            pair,
            |_, pair, this, id, out| {
                buffering_camera::query_4d140(&pair.component, this, id, out, |this, id, out| {
                    pair.query_owner(this, id, out)
                })
            },
            |_, method, args| {
                if method == 0x2a0a4 {
                    panic!("Terrain.dll RVA 0x2a0a4: Camera does not support ICamera in CShade::StartOfFrame(), TERRAIN.DLL");
                }
                report_uninitialized(&mut (), method, args);
            },
        );
        self.write_frusta_2a0e0(shade, pair);
        self.bind_camera_layers_2a451(shade, pair);
        if pair.component[0x288 / 4] & 0xff == 0 {
            report_uninitialized(&mut (), 0x4d4d0, [0x6a3fc, 0x6dc98, 0x6dcac]);
        }
        assert_eq!(
            pair.component[0x20 / 4],
            0,
            "Terrain.dll RVA 0x4d52a: camera callback not ported"
        );
        assert_eq!(
            pair.component[0x228 / 4] & 1,
            0,
            "Terrain.dll RVA 0x4d542: camera 0x4d250 not ported"
        );
        // The remainder of 0x2a070, its EAX and the branches at 0x4d52a
        // and 0x4d542..0x4d564 remain open.
        None
    }

    // World3D.dll RVA 0x13be5, call Terrain.dll stdSetCurrentCamera2 on the prepared main camera.
    pub(in crate::ffi) fn set_current_main_camera_13be5(&mut self, dx7: &mut Dx7) -> Option<u32> {
        let current = self.terrain_view.owner_7355c;
        let mut pair = self.terrain_view.main;
        let owner = pair.owner_address;
        let mut ctx = (&mut *self, dx7, &mut pair);
        let eax = set_current_camera_4fd40(
            &mut ctx,
            current,
            owner,
            |(_, _, pair), this, id, out| pair.query_owner(this, id, out),
            |_, _| {
                eprintln!("Terrain.dll RVA 0x4fd6e: Camera doesn't support ICamera2 in stdSetCurrentCamera2(), TERRAIN.DLL")
            },
            |(ngi, dx7, pair), slot| {
                assert_eq!(
                    slot, pair.component_address,
                    "Terrain.dll RVA 0x4fd79: unknown camera component"
                );
                assert_eq!(
                    pair.component[0], 0x10066344,
                    "Terrain.dll RVA 0x4fd79: invalid camera component vtable"
                );
                let eax = ngi.open_camera_4d4d0(dx7, pair);
                ngi.trace_terrain_open(0x4fd79, pair);
                eax
            },
        );
        self.terrain_view.main = pair;
        eax
    }

    pub(in crate::ffi) fn trace_terrain_open(&self, site: u32, pair: &CameraPair) {
        if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            != Some(std::ffi::OsStr::new("1"))
        {
            return;
        }
        let s = self.terrain_buffers.shade_71f78;
        let so = self.heap.word(s.wrapping_add(0xc), 0x2a070);
        let sp = self.heap.word(s.wrapping_add(0x10), 0x2a070);
        let sc = self.heap.word(s.wrapping_add(0xbb8), 0x2a070);
        let sr = self.heap.word(s.wrapping_add(0xbcc), 0x2a070);
        let refs = self.heap.word(self.world_renderer.wrapping_add(4), 0x4d4f5);
        eprintln!("ngi32_coverage terrain_open site={site:05x} camera={:08x} current={:08x} shade={s:08x} so={so:08x} sp={sp:08x} sc={sc:08x} sr={sr:08x} refs={refs:08x}", pair.component_address, self.terrain_view.owner_7355c);
    }
}

#[cfg(test)]
mod tests;

impl Ngi {
    // World3D.dll RVA 0x13bfe..0x13c34, activate the current camera's listener.
    pub(in crate::ffi) fn activate_world_listener_13c34(&mut self) {
        use fparkan_x87::ngi32::sound::listener::{
            select_listener_ccd0, update_listener_d370, LISTENER_VTABLE,
        };

        let pair = &self.terrain_view.main;
        let mut scene = pair.owner_address;
        pair.query_owner(pair.owner_address, 6, &mut scene);
        assert_eq!(
            scene,
            pair.owner_address.wrapping_add(4),
            "World3D.dll RVA 0x13bfe: unknown camera scene"
        );
        assert_eq!(
            pair.owner[1], 0x10066558,
            "World3D.dll RVA 0x13c10: unknown camera scene vtable"
        );
        let mut listener = 0;
        let queried = camera::query_object_4fe40(
            &pair.owner,
            scene,
            0x108,
            &mut listener,
            |address, id, out| {
                assert_eq!(
                    address,
                    pair.component_address.wrapping_add(8),
                    "Terrain.dll RVA 0x4fca0: unknown query interface"
                );
                buffering_camera::query_inner_4d180(address, id, out)
            },
        );
        if queried == 0 {
            return;
        }
        assert_ne!(
            listener, 0,
            "World3D.dll RVA 0x13c2f: access to unmapped address 0x0"
        );
        assert_eq!(
            self.heap.word(listener, 0x13c2f),
            LISTENER_VTABLE,
            "World3D.dll RVA 0x13c34: unknown listener vtable"
        );
        let mut descriptor = [0; 20];
        descriptor[0] = 0x50;
        descriptor[1] = 1;
        let globals = &mut self.globals;
        update_listener_d370(
            &mut self.heap,
            &mut self.sound,
            listener,
            1,
            |_, offset, _| descriptor[(offset / 4) as usize],
            |heap, sound, device, arg| {
                select_listener_ccd0(
                    heap,
                    sound,
                    globals,
                    device,
                    arg,
                    |_, _, _, _| panic!("Ngi32.dll RVA 0xcd9e: IDirectSoundBuffer::SetVolume"),
                    |_, _, _, _, _| {
                        panic!("Ngi32.dll RVA 0xcdb3: IDirectSound3DBuffer::SetMinDistance")
                    },
                    |_, _, _| {
                        panic!(
                            "Ngi32.dll RVA 0xcded: IDirectSound3DListener::CommitDeferredSettings"
                        )
                    },
                )
            },
        );
    }
}

#[cfg(test)]
mod listener_activation_tests;
