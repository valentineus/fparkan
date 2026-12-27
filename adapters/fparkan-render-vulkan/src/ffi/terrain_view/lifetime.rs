use super::{
    ngi_startup, notify_listener_4fb82, CameraPair, Dx7, Ngi, COMPONENT_ADDRESS, OWNER_ADDRESS,
    RENDERER_VTABLE,
};
use fparkan_world::registry::registration::unregister_object_5ea0;
use fparkan_x87::iron3d::instrument::release_camera_36c20;
use fparkan_x87::ngi32::driver::{delete_block, new_block, Heap};
use fparkan_x87::ngi32::sound::listener::{release_d220, select_listener_ccd0, LISTENER_VTABLE};
use fparkan_x87::terrain::scene::{
    construct_548b0, destroy_54960, object_id_55240, parent_54a50, set_object_id_55250, SceneNode,
};
use fparkan_x87::terrain::{buffering_camera, camera};
use fparkan_x87::X87Stack;

// Terrain.dll RVA 0x4fb20 @0x4fb42..0x4fb4a, listener slot +0x08.
fn notify_listener_4fb4a(heap: &Heap, listener: u32, id: u32, arg: u32) -> u32 {
    let vtable = heap.word(listener, 0x4fb42);
    assert_eq!(
        vtable, LISTENER_VTABLE,
        "Terrain.dll RVA 0x4fb4a: invalid camera listener vtable"
    );
    assert_eq!(
        id, 1,
        "Terrain.dll RVA 0x4fb4a: unexpected listener message ID"
    );
    let eax = fparkan_platform::ngi32::vrt_unbind(vtable, [arg]);
    eprintln!(
        "ngi32_coverage terrain_listener_message listener={listener:08x} id={id:08x} arg={arg:08x} eax={eax:08x}"
    );
    eax
}

#[cfg(test)]
mod registration_tests;

#[cfg(test)]
mod building_deletion_tests;
#[cfg(test)]
mod building_registration_tests;
#[cfg(test)]
mod camera_evaluation_tests;
#[cfg(test)]
mod physical_camera_attachment_tests;

impl CameraPair {
    fn scene_id_55240(&self, scene: u32) -> u32 {
        assert_eq!(
            scene, self.wrapper[2],
            "Terrain.dll RVA 0x55240: unknown camera scene"
        );
        object_id_55240((&self.owner[1..0x134 / 4]).try_into().unwrap())
    }

    // Terrain.dll RVA 0x4ec60 @0x4ec8f..0x4edcd, scene base and component.
    #[allow(clippy::too_many_arguments)]
    fn construct_fields_4ec60(
        owner_address: u32,
        component_address: u32,
        instrument: bool,
        args: [u32; 4],
        globals: &[u32; 28],
        stack: &mut X87Stack,
        heap: &mut Heap,
        allocate: impl FnOnce(&mut Heap, u32) -> u32,
    ) -> Self {
        let mut pair = Self::storage(owner_address, component_address, instrument);
        let owner = &mut pair.owner;
        owner[0] = 0x1006664c;
        construct_548b0(
            (&mut owner[1..0x134 / 4]).try_into().unwrap(),
            owner_address.wrapping_add(4),
            [args[2], args[3]],
            stack,
            |size| allocate(heap, size),
        );
        owner[0x134 / 4] = 0x100645e0;
        owner[0] = 0x100665b4;
        owner[1] = 0x10066558;
        owner[0x134 / 4] = 0x10066550;
        owner[0x138 / 4] = args[2];
        owner[0x1a0 / 4] = camera::reflection_kind_4ecd9(args[0], |address, rva| {
            let offset = address.wrapping_sub(0x1006b250) as usize;
            if let Some(&byte) = b"REFLECTION\0\0REFLECTION_SHIFTED\0\0".get(offset) {
                return byte;
            }
            assert!(
                heap.mapped(address),
                "Terrain.dll RVA {rva:#x}: access to unmapped address {address:#x}"
            );
            heap.byte(address, rva)
        });
        owner[0x198 / 4] = buffering_camera::create_4cef0(
            [args[0], args[1], owner_address, args[3]],
            |bytes| {
                assert_eq!(
                    bytes as usize,
                    std::mem::size_of::<buffering_camera::BufferingCamera>()
                );
                component_address
            },
            |this, args| {
                buffering_camera::construct_4cf70(&mut pair.component, this, args, globals, stack)
            },
        );
        assert_ne!(
            owner[0x198 / 4],
            0,
            "Terrain.dll RVA 0x4eda9: missing allocated camera component"
        );
        assert_ne!(
            buffering_camera::query_inner_4d180(owner[0x198 / 4], 0x12, &mut owner[0x19c / 4]),
            0,
            "Terrain.dll RVA 0x4edb9: missing camera component"
        );
        pair
    }

    // World3D.dll RVA 0x7bf9, clear the ID at 0x7d12 / 0x83b7 and notify
    // at 0x7d1a / 0x83e6 (Terrain.dll 0x4fb60).
    fn init_scene_7bf9(
        &mut self,
        handle: u32,
        stack: &mut X87Stack,
        listener: impl FnOnce(u32, u32, u32) -> u32,
    ) {
        assert!(
            handle == self.owner_address.wrapping_add(0x134) && self.owner[0x134 / 4] == 0x10066550,
            "World3D.dll RVA 0x7bf9: unexpected camera handle {handle:#x}"
        );
        assert_ne!(
            camera::query_inner_4fca0(&self.owner, handle, 6, &mut self.wrapper[2], |_, _, _| {
                panic!("Terrain.dll RVA 0x4fca0: unknown query interface")
            }),
            0
        );
        assert_eq!(self.wrapper[2], self.owner_address.wrapping_add(4));
        set_object_id_55250(
            (&mut self.owner[1..0x134 / 4]).try_into().unwrap(),
            self.wrapper[2],
            0,
        );
        self.notify_4fb60(self.owner[1], 0, 0, [0; 4], stack, listener, |_, _| {
            panic!("Terrain.dll RVA 0x4fbf2: unexpected renderer call")
        });
    }

    // iron3d.dll RVA 0x36b5e, Terrain.dll object query 0x4fe40.
    fn query_public_owner_4fe40(&mut self) {
        assert_ne!(
            camera::query_object_4fe40(
                &self.owner,
                self.wrapper[2],
                8,
                &mut self.wrapper[1],
                |_, _, _| panic!("Terrain.dll RVA 0x4ef40: unknown query interface")
            ),
            0
        );
        assert_eq!(self.wrapper[1], self.owner_address);
    }

    // Terrain.dll RVA 0x4ec60 and World3D.dll RVA 0x7bf9, isolated fixture.
    #[cfg(test)]
    pub(super) fn new(
        owner_address: u32,
        component_address: u32,
        instrument: bool,
        globals: &[u32; 28],
        stack: &mut X87Stack,
        allocate: impl FnOnce(u32) -> u32,
    ) -> Self {
        let fourth = if instrument { u32::MAX } else { 0 };
        let mut pair = Self::construct_fields_4ec60(
            owner_address,
            component_address,
            instrument,
            [0, 0, 0, fourth],
            globals,
            stack,
            &mut Heap::default(),
            |_, size| allocate(size),
        );
        pair.init_scene_7bf9(owner_address.wrapping_add(0x134), stack, |_, _, _| {
            unreachable!("Terrain.dll RVA 0x4fb82: isolated camera has no listener")
        });
        pair.query_public_owner_4fe40();
        pair
    }
}

impl Ngi {
    // Terrain.dll RVA 0x4ec60, including the shader query and listener creation.
    pub(super) fn construct_camera_4ec60(
        &mut self,
        dx7: &mut Dx7,
        index: usize,
        base: u32,
        args: [u32; 4],
    ) -> Result<u32, String> {
        let pair = match index {
            0 => &mut self.terrain_view.main,
            3 => &mut self.terrain_view.reflection,
            _ => &mut self.terrain_view.instruments[index - 1],
        };
        let component_address = if index == 3 {
            // A second reflection pair has a new owner and component address.
            base.wrapping_sub(OWNER_ADDRESS - COMPONENT_ADDRESS)
        } else {
            COMPONENT_ADDRESS.wrapping_sub((index as u32).wrapping_mul(0x2000))
        };
        *pair = CameraPair::construct_fields_4ec60(
            base,
            component_address,
            pair.matrix_present,
            args,
            &self.terrain_view.camera_globals_73460,
            &mut self.terrain_view.stack,
            &mut self.heap,
            |heap, size| new_block(heap, dx7, size, 0x548bc),
        );
        if index == 0 {
            self.terrain_view.cockpit_projection = None;
        }
        eprintln!(
            "ngi32_coverage terrain_scene_new owner={base:08x} scene={:08x} list={:08x} count={:08x} cap={:08x}",
            base.wrapping_add(4), pair.owner[5], pair.owner[6], pair.owner[7]
        );
        let renderer = ngi_startup::get_3d_render(&mut self.heap, &mut self.drivers);
        pair.owner[0x184 / 4] = renderer;
        if renderer == 0 {
            return Err("Terrain.dll RVA 0x4edeb: niGet3DRender returned NULL".into());
        }
        assert_eq!(
            self.heap.word(renderer, 0x4edeb),
            RENDERER_VTABLE,
            "Terrain.dll RVA 0x4edeb: invalid renderer vtable"
        );
        self.bind_camera_shade_4edf0(dx7, index)?;
        self.bind_listener_4ee2e(dx7, index);
        Ok(base)
    }

    // World3D.dll RVA 0x7a50 @0x7b05..0x7b2b, 0x7c22 and 0x7bdc,
    // followed by camera initialization through the returned interfaces.
    pub(in crate::ffi) fn load_camera_7a50(
        &mut self,
        dx7: &mut Dx7,
        index: usize,
        game_ms: u32,
    ) -> Result<(), String> {
        if self.terrain_buffers.shade_flag_72048 == 0 {
            return Err("Terrain.dll RVA 0x4edf0: CShade is not published".into());
        }
        let pair = if index == 0 {
            &self.terrain_view.main
        } else {
            &self.terrain_view.instruments[index - 1]
        };
        if pair.owner_address != 0 || pair.component_address != 0 {
            return Err("World3D.dll RVA 0x7a50: camera already exists".into());
        }
        let rows = self
            .components
            .rows_666b8
            .get(..self.components.count_795284 as usize)
            .ok_or("World3D.dll RVA 0x7b2b: component table out of bounds")?;
        let component = rows
            .iter()
            .find(|row| row[0] == 2)
            .ok_or("World3D.dll RVA 0x7c22: camera component missing")?;
        if component[3] != 0x026e0000 + 0x4ebe0 {
            return Err("World3D.dll RVA 0x7bdc: unexpected camera component".into());
        }
        let fourth = if index == 0 { 0 } else { u32::MAX };
        let mut error = None;
        let handle = camera::load_4ebe0(
            [0, 0, 0, fourth],
            |size| {
                assert_eq!(
                    size, 0x1a4,
                    "Terrain.dll RVA 0x4ebf6: camera allocation size"
                );
                OWNER_ADDRESS.wrapping_sub((index as u32).wrapping_mul(0x2000))
            },
            |base, args| match self.construct_camera_4ec60(dx7, index, base, args) {
                Ok(base) => base,
                Err(reason) => {
                    error = Some(reason);
                    0
                }
            },
        );
        self.components.last_795288 = handle;
        if handle == 0 {
            let reason = error.as_deref().unwrap_or("null camera object");
            return Err(format!(
                "World3D.dll RVA 0x7be9: could not load camera: {reason}"
            ));
        }
        let pair = if index == 0 {
            &mut self.terrain_view.main
        } else {
            &mut self.terrain_view.instruments[index - 1]
        };
        pair.init_scene_7bf9(handle, &mut self.terrain_view.stack, |listener, id, arg| {
            notify_listener_4fb82(&self.heap, listener, id, arg)
        });
        // World3D.dll 0x7cb0 @0x7db3 and 0x8310 @0x84be.
        let scene = pair.wrapper[2];
        let seed = if index == 0 { pair.owner[1] } else { 0 };
        let [a, b, x] = [6, 7, 0];
        let eax =
            camera::message_4fb20(&pair.owner, scene, seed, [a, b, x], |listener, id, arg| {
                notify_listener_4fb4a(&self.heap, listener, id, arg)
            });
        eprintln!(
            "ngi32_coverage terrain_camera_message scene={scene:08x} listener={:08x} a={a:08x} b={b:08x} x={x:08x} eax={eax:08x}",
            pair.owner[0x194 / 4]
        );
        let after_notify = self.notify_camera_pair_4fb60(index, game_ms);
        let pair = if index == 0 {
            &mut self.terrain_view.main
        } else {
            &mut self.terrain_view.instruments[index - 1]
        };
        // World3D.dll 0x7cb0 @0x7e7f (camera class 5) and 0x8310 @0x87b5.
        let scene = pair.wrapper[2];
        let seed = if index == 0 {
            pair.owner[1]
        } else {
            after_notify
        };
        let [a, b, x] = [6, 0xc, 0];
        let eax =
            camera::message_4fb20(&pair.owner, scene, seed, [a, b, x], |listener, id, arg| {
                notify_listener_4fb4a(&self.heap, listener, id, arg)
            });
        eprintln!(
            "ngi32_coverage terrain_camera_message scene={scene:08x} listener={:08x} a={a:08x} b={b:08x} x={x:08x} eax={eax:08x}",
            pair.owner[0x194 / 4]
        );
        pair.query_public_owner_4fe40();
        let r = pair.owner[0x184 / 4];
        eprintln!(
            "ngi32_coverage terrain_camera_load owner={:08x} component={:08x} handle={handle:08x} renderer={r:08x} refs={:08x}",
            pair.owner_address, pair.component_address, self.heap.word(r.wrapping_add(4), 0x4edcd)
        );
        self.activate_camera_pair(index);
        Ok(())
    }

    // iron3d.dll RVA 0x368d8 / 0x36bd0, activate the initialized camera.
    pub(in crate::ffi) fn activate_camera_pair(&mut self, index: usize) {
        let pair = if index == 0 {
            &mut self.terrain_view.main
        } else {
            &mut self.terrain_view.instruments[index - 1]
        };
        if index == 0 {
            pair.activate_main_368d8();
        } else {
            pair.activate_instrument_36bd0();
        }
        eprintln!(
            "ngi32_coverage terrain_camera_active owner={:08x} component={:08x} cb={:08x} flags={:08x} field168={:08x} mode={:08x} scalar={:08x} child={:08x}",
            pair.owner_address,
            pair.component_address,
            pair.owner[0x160 / 4],
            pair.owner[0x164 / 4],
            pair.owner[0x168 / 4],
            pair.owner[0x16c / 4],
            pair.owner[0x180 / 4],
            pair.component[0x228 / 4]
        );
    }

    // iron3d.dll RVA 0x36c20 and World3D.dll RVA 0x87e0 @0x883b..0x888e.
    // Release the available cameras in order: both instruments, then the main camera.
    pub(in crate::ffi) fn release_cameras_888e(&mut self, dx7: &mut Dx7) {
        for index in [1, 2, 0] {
            self.release_camera_pair(dx7, index);
        }
    }

    // World3D.dll RVA 0x5ea0, remove the camera from the world queue.
    fn unregister_camera_5ea0(&mut self, pair: &CameraPair, scene: u32) {
        let queue = self.world_queue_79516c;
        assert!(
            queue != 0 && self.heap.mapped(queue) && self.heap.word(queue, 0x5ead) == 0x10020a18,
            "World3D.dll RVA 0x8887: missing or invalid queue"
        );
        let id = pair.scene_id_55240(scene);
        assert_eq!(
            self.world_object_7860(id),
            scene,
            "World3D.dll RVA 0x8887: camera ID belongs to a different scene"
        );
        let count_address = queue.wrapping_add(4);
        let mut count = self.heap.word(count_address, 0x6062);
        let mut pair = pair;
        let eax = unregister_object_5ea0(
            &mut self.groups_1554a8,
            &mut self.classes_3a758,
            &mut count,
            self.game_ms_32a38,
            queue,
            scene,
            &mut pair,
            |pair, scene| pair.scene_id_55240(scene),
            |_, queue| panic!("World3D.dll RVA 0x5f93: unsupported queue call for {queue:#x}"),
            |_, object, interface, _| {
                panic!(
                    "World3D.dll RVA 0x5fb0: unsupported interface {interface:#x} on {object:#x}"
                )
            },
            |_, _, object, scene| {
                panic!("World3D.dll RVA 0x5fc2: unsupported removal of {scene:#x} from {object:#x}")
            },
            |_, _, fmt, _| panic!("World3D.dll RVA 0x5f20: unsupported format {fmt:#x}"),
            |_, message, _| {
                panic!("World3D.dll RVA 0x8887: 0x5ea0 called 0x28e0 for message {message:#010x}")
            },
        );
        assert_eq!(eax, 1, "World3D.dll RVA 0x8887: camera unregister failed");
        self.heap.set_word(count_address, count, 0x6067);
    }

    // World3D.dll RVA 0x87e0, standalone cameras have no parent.
    pub(in crate::ffi) fn release_camera_pair(&mut self, dx7: &mut Dx7, index: usize) {
        let mut pair = if index == 0 {
            self.terrain_view.main
        } else {
            self.terrain_view.instruments[index - 1]
        };
        let owner = pair.owner_address;
        let component = pair.component_address;
        let renderer = pair.owner[0x184 / 4];
        let mut wrapper = pair.wrapper;
        let scene = wrapper[2];
        let mut owner_address = owner;
        let mut refs = 0;
        let eax = release_camera_36c20(&mut wrapper, |_, scene, flag| {
            assert_eq!(
                flag, 1,
                "World3D.dll RVA 0x87e0: unsupported camera delete flag"
            );
            assert!(
                owner != 0 && scene == owner.wrapping_add(4) && pair.owner[1] == 0x10066558,
                "World3D.dll RVA 0x888e: invalid camera scene interface"
            );
            let node: &SceneNode = pair.owner[1..0x134 / 4].try_into().unwrap();
            let id = object_id_55240(node);
            let parent = parent_54a50(node);
            assert_eq!(parent, 0, "World3D.dll RVA 0x886c: camera has a parent");
            let after = object_id_55240(node);
            if after != 0 {
                self.unregister_camera_5ea0(&pair, scene);
            }
            eprintln!(
                "ngi32_coverage terrain_camera_unlink scene={scene:08x} id={id:08x} parent={parent:08x} after={after:08x}"
            );
            camera::release_object_4fe50(scene, |this, flags| {
                let base = camera::delete_4ee80(
                    this,
                    flags,
                    |this| refs = self.destroy_camera_4eeb0(dx7, &mut pair, this),
                    |address| {
                        assert_eq!(
                            address, owner,
                            "Terrain.dll RVA 0x4ee96: unknown camera allocation"
                        );
                        owner_address = 0;
                    },
                );
                assert_eq!(base, owner, "Terrain.dll RVA 0x4ee80: invalid camera base");
                base
            })
        });
        assert_eq!(eax, 0, "Terrain.dll RVA 0x4fe50: camera release result");
        pair.wrapper = wrapper;
        pair.owner_address = owner_address;
        if index == 0 {
            self.terrain_view.main = pair;
            if owner_address == 0 {
                self.terrain_view.cockpit_projection = None;
            }
        } else {
            self.terrain_view.instruments[index - 1] = pair;
        }
        if scene != 0 {
            eprintln!(
                "ngi32_coverage terrain_camera_release owner={owner:08x} component={component:08x} renderer={renderer:08x} refs={refs:08x}"
            );
        }
    }

    // Terrain.dll RVA 0x4eeb0, listener, renderer, component and scene-base destruction.
    pub(super) fn destroy_camera_4eeb0(
        &mut self,
        dx7: &mut Dx7,
        pair: &mut CameraPair,
        scene: u32,
    ) -> u32 {
        assert_eq!(scene, pair.owner_address.wrapping_add(4));
        pair.owner[0] = 0x100665b4;
        pair.owner[1] = 0x10066558;
        pair.owner[0x134 / 4] = 0x10066550;
        let listener = pair.owner[0x194 / 4];
        if listener != 0 {
            assert_eq!(
                self.heap.word(listener, 0x4eef8),
                LISTENER_VTABLE,
                "Terrain.dll RVA 0x4eefa: invalid camera listener vtable"
            );
            // Snapshot the list head for the log without adding a faulting
            // read before Ngi32's reference-count and singleton checks.
            let list_head =
                |heap: &super::Heap, object| heap.blocks.get(&object)?.get(0x6c / 4).copied();
            let head = list_head(&self.heap, self.sound.singleton_3a580);
            let eax = release_d220(
                &mut self.heap,
                &mut self.sound,
                listener,
                |heap, sound, device, arg| {
                    select_listener_ccd0(
                        heap,
                        sound,
                        &mut self.globals,
                        device,
                        arg,
                        |_, _, _, _| {
                            panic!("Ngi32.dll RVA 0xcd2b/0xcd9e: IDirectSoundBuffer::SetVolume")
                        },
                        |_, _, _, _, _| {
                            panic!(
                                "Ngi32.dll RVA 0xcd41/0xcdb3: IDirectSound3DBuffer::SetMinDistance"
                            )
                        },
                        |_, _, _| {
                            panic!("Ngi32.dll RVA 0xcded: IDirectSound3DListener::CommitDeferredSettings")
                        },
                    )
                },
                |heap, pointer, rva| delete_block(heap, dx7, pointer, rva),
            );
            if let (Some(head), Some(after)) =
                (head, list_head(&self.heap, self.sound.singleton_3a580))
            {
                eprintln!(
                    "ngi32_coverage terrain_listener_free owner={:08x} listener={listener:08x} \
                     head={head:08x} after={after:08x} eax={eax:08x} mapped={}",
                    pair.owner_address,
                    self.heap.mapped(listener),
                );
            }
        }
        let renderer = pair.owner[0x184 / 4];
        assert!(
            renderer != 0 && self.heap.word(renderer, 0x4ef05) == RENDERER_VTABLE,
            "Terrain.dll RVA 0x4ef05: invalid renderer"
        );
        let refs = self.release_terrain_renderer(dx7, renderer);
        let child = pair.owner[0x19c / 4];
        assert!(
            child != 0 && child == pair.component_address && pair.component[0] == 0x10066344,
            "Terrain.dll RVA 0x4ef10: unknown camera component"
        );
        let component_address = &mut pair.component_address;
        buffering_camera::release_4d170(&mut pair.component, child, |component, vt, inner| {
            assert!(
                vt == 0x1006632c && inner == component_address.wrapping_add(8),
                "Terrain.dll RVA 0x4d170: unknown component interface"
            );
            buffering_camera::release_inner_4d1e0(component, inner, |address| {
                assert_eq!(
                    address, *component_address,
                    "Terrain.dll RVA 0x4d110: unknown component allocation"
                );
                *component_address = 0;
            })
        });
        destroy_54960(
            (&mut pair.owner[1..0x134 / 4]).try_into().unwrap(),
            0,
            |address| {
                delete_block(&mut self.heap, dx7, address, 0x5496e);
                1
            },
        );
        eprintln!(
            "ngi32_coverage terrain_scene_free owner={:08x} scene={scene:08x} list={:08x} vt={:08x} mapped={}",
            pair.owner_address, pair.owner[5], pair.owner[1], self.heap.mapped(pair.owner[5])
        );
        refs
    }
}

#[cfg(test)]
mod message_tests;
#[cfg(test)]
mod name_tests;

#[cfg(test)]
#[test]
fn init_scene_7bf9_clears_camera_object_id() {
    for instrument in [false, true] {
        let mut view = super::TerrainView::new();
        let mut pair = CameraPair::construct_fields_4ec60(
            OWNER_ADDRESS,
            COMPONENT_ADDRESS,
            instrument,
            [0, 0, 0, if instrument { u32::MAX } else { 0 }],
            &view.camera_globals_73460,
            &mut view.stack,
            &mut Heap::default(),
            |_, _| OWNER_ADDRESS.wrapping_add(0x1b8),
        );
        pair.owner[(4 + 0x120) / 4] = 0x1234fedc;
        pair.init_scene_7bf9(OWNER_ADDRESS + 0x134, &mut view.stack, |_, _, _| {
            unreachable!("isolated camera has no listener")
        });
        let node: &SceneNode = pair.owner[1..0x134 / 4].try_into().unwrap();
        assert_eq!(object_id_55240(node), 0);
    }
}
