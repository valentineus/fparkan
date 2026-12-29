use fparkan_fx::manager::startup::{
    activate_3d30, query_manager_outer_3ca0, query_manager_primary_3cf0, ActivationHost,
    ActivationImport,
};
use fparkan_fx::manager::transforms::{EffectArithmetic, TransformError};
use fparkan_terrain::landscape::query_scene_10680;
use fparkan_world::registry::get_queue_5230;
use fparkan_x87::ngi32::construct::FormatTable;
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::ngi32::render::Globals;
use fparkan_x87::ngi32::sound::group::SOUND_GROUP_VTABLE;

use super::{
    buffering_camera, camera, get_info_7fb0, ngi_startup, notify_listener_4fb82, renderer_ref,
    report_uninitialized, Dx7, Ngi, X87Stack, OWNER_ADDRESS, RENDERER_VTABLE,
};

use crate::ffi::terrain_buffers::{shade::get_shade_27720, world::get_terrain_world_166a0};

const EFFECT_IMAGE: u32 = 0x1000_0000;
const EFFECT_PRIMARY: u32 = EFFECT_IMAGE + 0x1e478;
const EFFECT_SECONDARY: u32 = EFFECT_IMAGE + 0x1e470;
const LANDSCAPE_TABLE: u32 = 0x1006_4474;

fn effect_read(heap: &Heap, address: u32, rva: u32) -> Result<u32, TransformError> {
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(i as u32);
        if at == 0 || !heap.mapped(at) {
            return Err(TransformError::Read { rva, address: at });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

// Effect's synchronous calls use the scene and the same World3D-owned services
// as the rest of the landscape. The game initializes CShade before this event.
struct LandscapeEffect<'a> {
    ngi: &'a mut Ngi,
    dx7: &'a mut Dx7,
    manager: u32,
    blocked_shade: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
enum LandscapeEffectError {
    Fault(TransformError),
    ShadeOwner { allocation: u32 },
}

impl From<TransformError> for LandscapeEffectError {
    fn from(error: TransformError) -> Self {
        Self::Fault(error)
    }
}

impl std::fmt::Display for LandscapeEffectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Fault(error) => std::fmt::Display::fmt(error, f),
            Self::ShadeOwner { allocation } => write!(
                f,
                "Terrain.dll RVA 0x2774e: CShade allocation {allocation:#x} requires the World3D material and random state owners"
            ),
        }
    }
}

impl ActivationHost for LandscapeEffect<'_> {
    fn query_interface(
        &mut self,
        heap: &mut Heap,
        arithmetic: &mut EffectArithmetic<'_>,
        receiver: u32,
        iid: u32,
        out: u32,
    ) -> Result<u32, TransformError> {
        let table = effect_read(heap, receiver, 0x3cf0)?;
        if receiver == self.manager && table == EFFECT_PRIMARY {
            return query_manager_primary_3cf0(heap, receiver, iid, out, arithmetic, self);
        }
        if receiver == self.manager.wrapping_add(4) && table == EFFECT_SECONDARY {
            return query_manager_outer_3ca0(receiver, iid, |value, rva| {
                heap.try_store_u32(out, value)
                    .map_err(|address| TransformError::Write { rva, address })
            });
        }
        if table != LANDSCAPE_TABLE {
            return Err(TransformError::Call {
                rva: 0x3cf8,
                address: table,
            });
        }
        let outer = effect_read(heap, receiver.wrapping_add(0x270), 0x10680)?;
        if outer != 0 {
            return Err(TransformError::Call {
                rva: 0x10694,
                address: outer,
            });
        }
        let mut value = 0;
        let result = query_scene_10680(heap, receiver, iid, &mut value, |_, _, _| {
            unreachable!("checked landscape outer")
        });
        if result != 0 {
            heap.try_store_u32(out, value)
                .map_err(|address| TransformError::Write {
                    rva: 0x3cf0,
                    address,
                })?;
        }
        Ok(result)
    }

    fn import(
        &mut self,
        heap: &mut Heap,
        _: &mut EffectArithmetic<'_>,
        import: ActivationImport,
    ) -> Result<u32, TransformError> {
        let count = self.ngi.queue_count_7951d0;
        let queue = self.ngi.queue_7951f0;
        Ok(match import {
            ActivationImport::TerrainShade => {
                // GetShade sets its flag before allocating. A failed allocation
                // returns and caches null, and Effect continues its imports.
                std::mem::swap(&mut self.ngi.heap, heap);
                let mut allocated = None;
                let shade = get_shade_27720(
                    &mut (&mut *self.ngi, &mut *self.dx7),
                    |(ngi, dx7)| (&mut **ngi, &mut **dx7),
                    |_, this, _| {
                        allocated = Some(this);
                        Err("World3D CShade constructor owners are unavailable".into())
                    },
                );
                std::mem::swap(&mut self.ngi.heap, heap);
                if let Some(allocation) = allocated {
                    // The allocation is real. Construction requires callbacks
                    // owned by World3D, which are absent on this boundary.
                    self.blocked_shade = Some(allocation);
                    return Err(TransformError::Call {
                        rva: 0x2774e,
                        address: 0x1002_78e0,
                    });
                }
                shade.expect("GetShade only fails in the constructor callback")
            }
            ActivationImport::WorldQueue => get_queue_5230(count, queue),
            ActivationImport::TerrainWorld => get_terrain_world_166a0(heap, self.dx7, count, queue),
        })
    }
}

impl Ngi {
    // World3D.dll RVA 0x8310 @0x83e0..0x83e9 and @0x8576..0x8583,
    // the two landscape notifications.
    pub(in crate::ffi) fn add_landscape_8310(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
        game_ms: u32,
    ) -> Result<(), String> {
        self.notify_landscape_system_13d21(dx7, scene, 0)?;
        self.notify_landscape_13cf0(dx7, scene, 0)?;
        self.notify_landscape_system_13d21(dx7, scene, game_ms)?;
        self.notify_landscape_13cf0(dx7, scene, game_ms)
    }

    // Terrain.dll RVA 0x13cf0: Coll @0x13d32, Effect @0x13d43,
    // sound @0x13d54, LightManager @0x13d65, mesh @0x13d6a..0x13d98
    // and reflection @0x13dab..0x13f33.
    pub(in crate::ffi) fn notify_landscape_13cf0(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
        game_ms: u32,
    ) -> Result<(), String> {
        self.notify_landscape_coll_13d32(scene, game_ms);
        self.notify_landscape_effect_13d43(dx7, scene, game_ms)
            .map_err(|error| format!("Terrain.dll RVA 0x13d43: {error}"))?;
        let group = self.heap.word(scene.wrapping_add(0x7bf0), 0x13d46);
        let vtable = self.heap.word(group, 0x13d52);
        assert_eq!(
            vtable, SOUND_GROUP_VTABLE,
            "Terrain.dll RVA 0x13d52: invalid landscape sound group vtable"
        );
        let eax = fparkan_platform::ngi32::vrt_unbind(vtable, [game_ms]);
        self.notify_landscape_light_13d65(dx7, scene, game_ms)
            .map_err(|error| format!("Terrain.dll RVA 0x13d65: {error}"))?;
        if game_ms != 0 {
            assert_eq!(
                self.heap.word(scene, 0x13d6e),
                0x10064474,
                "Terrain.dll RVA 0x13d6e: invalid landscape scene vtable"
            );
            let address = scene.wrapping_add(0x7ccc);
            let mut mesh = self.heap.word(address, 0x13d70);
            let found = query_scene_10680(&self.heap, scene, 0x18, &mut mesh, |_, _, _| {
                panic!("Terrain.dll RVA 0x10694: unsupported landscape outer interface")
            });
            if found == 0 {
                return Err(
                    "Terrain.dll RVA 0x13d93: 0x4fe60 for missing landscape mesh is not ported"
                        .into(),
                );
            }
            self.heap.set_word(address, mesh, 0x107e6);
        }
        eprintln!(
            "ngi32_coverage terrain_land_notify scene={scene:08x} arg={game_ms:08x} group={group:08x} eax={eax:08x}"
        );
        let current = self.terrain_view.reflection.owner_address;
        // ESP after the x86 prologue at 0x13dbc, as in the RCAM traces.
        self.init_reflection_13dab(dx7, scene, game_ms, 0x001a_f400, |size| {
            assert_eq!(
                size, 0x1a4,
                "Terrain.dll RVA 0x13df9: reflection camera allocation size"
            );
            if current == 0 {
                OWNER_ADDRESS.wrapping_sub(0x6000)
            } else {
                current.wrapping_sub(0x2000)
            }
        })?;
        Ok(())
    }

    // Terrain.dll RVA 0x13d43, notify the owned Effect manager through slot +8.
    fn notify_landscape_effect_13d43(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
        game_ms: u32,
    ) -> Result<u32, LandscapeEffectError> {
        let manager = effect_read(&self.heap, scene.wrapping_add(0x7be4), 0x13d41)?;
        let table = effect_read(&self.heap, manager, 0x13d43)?;
        if table != EFFECT_PRIMARY {
            return Err(TransformError::Call {
                rva: 0x13d43,
                address: table,
            }
            .into());
        }
        // The Effect callback owns the same heap and x87 state as Terrain.
        // Temporarily move the heap so callbacks can borrow the remaining Ngi.
        let mut heap = std::mem::take(&mut self.heap);
        let mut stack = self.terrain_view.stack;
        let mut mxcsr = self.mxcsr;
        let mut cell = self.length_3722c;
        let (result, blocked_shade) = {
            let mut host = LandscapeEffect {
                ngi: self,
                dx7,
                manager,
                blocked_shade: None,
            };
            let result = activate_3d30(
                &mut heap,
                manager,
                game_ms,
                &mut EffectArithmetic {
                    stack: &mut stack,
                    mxcsr: &mut mxcsr,
                    cell: &mut cell,
                },
                &mut host,
            );
            (result, host.blocked_shade)
        };
        self.heap = heap;
        self.terrain_view.stack = stack;
        self.mxcsr = mxcsr;
        self.length_3722c = cell;
        match blocked_shade {
            Some(allocation) => Err(LandscapeEffectError::ShadeOwner { allocation }),
            None => result.map_err(Into::into),
        }
    }

    // Terrain.dll RVA 0x13cf0 @0x13dab..0x13f1f, initialize the reflection camera.
    fn init_reflection_13dab(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
        game_ms: u32,
        sp: u32,
        allocate: impl FnOnce(u32) -> u32,
    ) -> Result<Option<u32>, String> {
        if self.terrain_buffers.settings_72c34[26] == 0 {
            return Ok(None);
        }
        let renderer = ngi_startup::get_3d_render(&mut self.heap, &mut self.drivers);
        if renderer == 0 {
            return Err("Terrain.dll RVA 0x13dcc: access to unmapped address 0x0".into());
        }
        assert_eq!(
            self.heap.word(renderer, 0x13dcc),
            RENDERER_VTABLE,
            "Terrain.dll RVA 0x13dcc: invalid Ngi32 renderer vtable"
        );
        let get_info = |heap: &Heap,
                        globals: &Globals,
                        formats: &FormatTable,
                        renderer,
                        stack: &mut X87Stack| {
            let (mut width, mut height, mut bpp, mut caps) = (0, 0, 0, 0);
            get_info_7fb0(
                renderer_ref(heap, renderer),
                renderer,
                globals,
                heap,
                formats,
                stack,
                Some(&mut width),
                Some(&mut height),
                Some(&mut bpp),
                Some(&mut caps),
            );
            [width, height, bpp, caps]
        };
        let [width, height, _, _] = get_info(
            &self.heap,
            &self.globals,
            &self.data.formats,
            renderer,
            &mut self.terrain_view.stack,
        );
        if game_ms == 0 {
            let name = if self.terrain_buffers.settings_72c34[30] != 0 {
                0x1006b25c
            } else {
                0x1006b250
            };
            let address = allocate(0x1a4);
            self.terrain_view.reflection_71f80 = if address == 0 {
                0
            } else {
                // A second zero tick overwrites 0x71f80 without deleting the first camera.
                let old = &self.terrain_view.reflection;
                if old.owner_address != 0 {
                    let blocks = [
                        (old.owner_address, old.owner.as_slice()),
                        (old.component_address, old.component.as_slice()),
                    ];
                    for (base, words) in blocks {
                        assert!(
                            (0..(words.len() as u32) * 4)
                                .all(|offset| !self.heap.mapped(base.wrapping_add(offset))),
                            "Terrain.dll RVA 0x13e5a: overlapping reflection allocation at {base:#x}"
                        );
                    }
                    for (base, words) in blocks {
                        self.heap.blocks.insert(base, words.to_vec());
                    }
                }
                self.construct_camera_4ec60(dx7, 3, address, [name, 0, 0, 0])?
            };
        }
        let owner = self.terrain_view.reflection_71f80;
        if owner == 0 {
            return Err("Terrain.dll RVA 0x13e66: access to unmapped address 0x4".into());
        }
        let pair = &mut self.terrain_view.reflection;
        assert!(
            owner == pair.owner_address && pair.owner[1] == 0x10066558,
            "Terrain.dll RVA 0x13e66: invalid reflection scene interface"
        );
        let scratch = if game_ms == 0 {
            [0; 4]
        } else {
            [
                self.heap.word(renderer.wrapping_add(0x64), 0x7fef),
                sp.wrapping_add(0x10),
                renderer,
                sp.wrapping_add(0x4c),
            ]
        };
        pair.notify_4fb60(
            owner.wrapping_add(4),
            game_ms,
            self.terrain_buffers.primitive_buffers[0],
            scratch,
            &mut self.terrain_view.stack,
            |listener, id, arg| notify_listener_4fb82(&self.heap, listener, id, arg),
            |renderer, stack| {
                assert!(
                    renderer != 0 && self.heap.word(renderer, 0x4fbf2) == RENDERER_VTABLE,
                    "Terrain.dll RVA 0x4fbf2: invalid reflection renderer {renderer:#x}"
                );
                get_info(
                    &self.heap,
                    &self.globals,
                    &self.data.formats,
                    renderer,
                    stack,
                )
            },
        );

        if game_ms != 0 {
            assert_eq!(
                pair.owner[0], 0x100665b4,
                "Terrain.dll RVA 0x13e88: invalid reflection owner vtable"
            );
            let mut component = scene; // The query reuses the landscape argument's stack slot.
            pair.query_owner(owner, 0x12, &mut component);
            let vtable = pair.component[0];
            assert!(
                component != 0 && component == pair.component_address && vtable == 0x10066344,
                "Terrain.dll RVA 0x13e97: invalid reflection component"
            );
            let shifted = self.terrain_buffers.settings_72c34[30] != 0;
            let (target, texture) = if shifted {
                let wrapper = self.terrain_buffers.reflection_71f88;
                if wrapper == 0 {
                    return Err("Terrain.dll RVA 0x13ea1: access to unmapped address 0x4".into());
                }
                (2, self.heap.word(wrapper.wrapping_add(4), 0x13ea1))
            } else {
                (1, 0)
            };
            buffering_camera::set_target_4d6f0(
                &mut pair.component,
                vtable,
                target,
                texture,
                &mut (),
                &mut report_uninitialized,
            );
            let (rect, mode) = if shifted {
                let wrapper = self.terrain_buffers.reflection_71f88;
                let side = self.heap.word(wrapper.wrapping_add(0xc), 0x13ebe);
                ([0, 0, side, side], 2)
            } else {
                ([0, 0, width, height], 0)
            };
            buffering_camera::set_rect_4d740(
                &mut pair.component,
                &rect,
                &mut (),
                &mut report_uninitialized,
            );
            buffering_camera::set_mode_4d780(
                &mut pair.component,
                mode,
                &mut (),
                &mut report_uninitialized,
            );
            buffering_camera::set_fov_4d7b0(
                &mut pair.component,
                0x3fd9999a,
                &mut (),
                &mut report_uninitialized,
            );
            buffering_camera::camera_set_flags_4f730(
                &mut pair.owner,
                pair.component_address,
                &mut pair.component,
                1,
                &mut (),
                &mut report_uninitialized,
            );
        }

        let refs = self.release_terrain_renderer(dx7, renderer);
        let pair = &self.terrain_view.reflection;
        eprintln!(
            "ngi32_coverage terrain_reflection_init owner={owner:08x} component={:08x} arg={game_ms:08x} \
             kind={:08x} target={:08x} texture={:08x} width={:08x} height={:08x} mode={:08x} \
             flags={:08x} renderer={renderer:08x} refs={refs:08x}",
            pair.component_address,
            pair.owner[0x1a0 / 4],
            pair.component[0x224 / 4],
            pair.component[0x22c / 4],
            pair.component[0x18 / 4],
            pair.component[0x1c / 4],
            pair.component[0x230 / 4],
            pair.owner[0x164 / 4],
        );
        Ok(Some(refs))
    }

    // Terrain.dll RVA 0xfff0 @0x10050..0x10078, delete the separate reflection camera.
    pub(in crate::ffi) fn delete_reflection_10050(&mut self, dx7: &mut Dx7) -> u32 {
        if self.terrain_buffers.settings_72c34[26] == 0 || self.terrain_view.reflection_71f80 == 0 {
            return 0;
        }
        let owner = self.terrain_view.reflection_71f80;
        let mut pair = self.terrain_view.reflection;
        assert!(
            owner == pair.owner_address && pair.owner[1] == 0x10066558,
            "Terrain.dll RVA 0x10075: invalid reflection scene interface"
        );
        let renderer = pair.owner[0x184 / 4];
        let mut owner_address = owner;
        let mut refs = 0;
        let result = camera::delete_4ee80(
            owner.wrapping_add(4),
            1,
            |scene| refs = self.destroy_camera_4eeb0(dx7, &mut pair, scene),
            |address| {
                assert_eq!(
                    address, owner,
                    "Terrain.dll RVA 0x4ee96: unknown reflection allocation"
                );
                owner_address = 0;
            },
        );
        pair.owner_address = owner_address;
        self.terrain_view.reflection = pair;
        let saved = self.terrain_view.reflection_71f80;
        eprintln!(
            "ngi32_coverage terrain_reflection_free owner={owner:08x} renderer={renderer:08x} refs={refs:08x} saved={saved:08x}"
        );
        result
    }
}

#[cfg(test)]
mod tests;
