use fparkan_terrain::landscape::{
    delete_landscape_ffc0, query_landscape_106d0, query_scene_10680, release_landscape_106b0,
};
use fparkan_terrain::landscape_kind;
use fparkan_world::registry::registration::{register_object_55f0, unregister_object_5ea0};
use fparkan_world::registry::{FLAGS_WORD, GROUP_WORDS, LIMIT_WORD};
use fparkan_x87::ngi32::create::RENDERER_VTABLE;
use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::ngi32::resfile::{release_12060, ResFileCom, LIBRARY_VTABLE};
use fparkan_x87::terrain::scene::{
    construct_548b0, delete_children_54980, destroy_54960, object_id_55240, set_object_id_55250,
    SceneNode,
};

use super::{Dx7, Ngi};

mod cells;
mod coll_host;
mod effect_host;
mod frame_reset;
mod light_host;
mod lists;
mod mesh;
mod names;
mod shade_publication;
mod system_globals;
mod system_notify;
#[cfg(test)]
mod system_unregister;

const GROUP_BASE: usize = 0x1554a8;
const STAMP_WORD: usize = (0x158388 - GROUP_BASE) / 4;
const AUX_WORD: usize = (0x15e148 - GROUP_BASE) / 4;
const PLAYER_BYTE: usize = 0x161028 - GROUP_BASE;

fn registration_diagnostics(groups: &[u32], id: u32) -> [u32; 5] {
    let player = ((id >> 16) & 0xff) as usize;
    let group = player * GROUP_WORDS;
    let slot = (id & 0xffff) as usize;
    [
        slot,
        STAMP_WORD + slot,
        FLAGS_WORD + slot,
        AUX_WORD + slot,
        LIMIT_WORD,
    ]
    .map(|word| groups[group + word])
}

impl Ngi {
    #[cfg(test)]
    pub(in crate::ffi) fn create_landscape_light_ed96_for_test(
        &mut self,
        dx7: &mut Dx7,
        base: u32,
        scene: u32,
    ) {
        light_host::create_ed96(self, dx7, base, scene);
    }

    #[cfg(test)]
    pub(in crate::ffi) fn release_landscape_light_100c9_for_test(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
    ) {
        light_host::release_100c9(self, dx7, scene).unwrap();
    }

    // Terrain.dll RVA 0x13d65, notify the landscape's LightManager.
    pub(in crate::ffi) fn notify_landscape_light_13d65(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
        payload: u32,
    ) -> Result<u32, fparkan_terrain::light::LightError> {
        light_host::notify_13d65(self, dx7, scene, payload)
    }

    #[cfg(test)]
    pub(in crate::ffi) fn initialize_landscape_system_globals_for_test(&mut self) {
        system_globals::initialize(&mut self.heap);
    }

    // World3D.dll RVA 0x13e90, stdInitGame @0x13ec8..0x13ed8.
    pub(in crate::ffi) fn init_world_queue_13ec8(&mut self, dx7: &mut Dx7) -> Result<(), String> {
        self.queue_init_sample_526a = None;
        self.attach_net_48f0(dx7);
        let queue = self.create_queue_51f0(dx7);
        self.world_queue_79516c = queue;
        if queue == 0 {
            return Err("World3D.dll RVA 0x13ec8: could not create queue".into());
        }
        eprintln!(
            "ngi32_coverage world3d_queue queue={queue:08x} count={:08x} rows={:08x}",
            self.queue_count_7951d0,
            self.classes_3a758.len()
        );
        Ok(())
    }

    // World3D.dll RVA 0x51f0.
    fn create_queue_51f0(&mut self, dx7: &mut Dx7) -> u32 {
        if (self.queue_count_7951d0 as i32) > 0 {
            return self.queue_7951f0;
        }
        self.queue_count_7951d0 = self.queue_count_7951d0.wrapping_add(1);
        let this = new_block(&mut self.heap, dx7, 0x14, 0x520e);
        self.queue_7951f0 = if this != 0 {
            self.construct_queue_5250(dx7, this)
        } else {
            0
        };
        self.queue_7951f0
    }

    // World3D.dll RVA 0x5250, partial constructor: vtable @0x5258,
    // player groups and classes @0x5302..0x539c, standalone player
    // activation @0x54cb..0x54d5. NetWatcher remains outside this path.
    fn construct_queue_5250(&mut self, dx7: &mut Dx7, this: u32) -> u32 {
        self.heap.set_word(this, 0x10020a18, 0x5258);
        let sample = dx7.time_get_time();
        self.queue_init_sample_526a = Some(sample);
        self.game_ms_32a38 = sample;
        self.heap.set_byte(this + 0x10, 0, 0x52a3);
        let owner = self.net_get_78c0(dx7, 0);
        self.heap.set_word(this + 0xc, owner, 0x52ad);
        if owner == 0 {
            let owner = self.net_create_7820(dx7, 0).unwrap_or_else(|rva| {
                panic!("Net.dll RVA {rva:#x}: offline owner creation failed")
            });
            self.heap.set_word(this + 0xc, owner, 0x52bc);
            self.net_setup_4ad0(dx7, owner);
            self.heap.set_byte(this + 0x10, 1, 0x52eb);
        }
        self.groups_1554a8.resize(8 * GROUP_WORDS, 0);
        for group in self.groups_1554a8.chunks_exact_mut(GROUP_WORDS) {
            group.fill(0);
            for i in 0..3000 {
                group[i] = 0;
                group[STAMP_WORD + i] = 0;
                group[FLAGS_WORD + i] = 0;
                let player = PLAYER_BYTE + i;
                group[player / 4] &= !(0xff << ((player % 4) * 8));
            }
            group[LIMIT_WORD] = 0;
            group[(0x161be8 - GROUP_BASE) / 4] = 0;
            group[(0x161be4 - GROUP_BASE) / 4] = 1;
            group[(0x21d3ec - GROUP_BASE) / 4] = u32::MAX;
            group[(0x21d410 - GROUP_BASE) / 4] &= !0xff;
            group[(0x21d3f0 - GROUP_BASE) / 4] &= !0xff;
            group[(0x21d430 - GROUP_BASE) / 4] = 0;
        }
        self.classes_3a758.resize(15 * 0xbb9, 0);
        self.classes_3a758.fill(0);
        self.heap.set_word(this.wrapping_add(4), 0, 0x539c);
        // World3D.dll @0x53bf, before the Net calls at 0x53d9 and 0x53e1.
        self.queue_player.number_a5940 = 0;
        let mode = self.net_world_mode_53e1(this);
        assert_eq!(
            mode,
            u32::MAX,
            "World3D.dll RVA 0x53ec: network mode is not ported"
        );
        // World3D.dll @0x54b4, before the two selected-group stores.
        self.queue_flag_7951b4 = 0;
        self.queue_player
            .activate_group_54cb(&mut self.groups_1554a8);
        this
    }

    pub(in crate::ffi) fn register_and_notify_landscape(
        &mut self,
        dx7: &mut Dx7,
        stem: &[u8],
        game_ms: u32,
        clock_ms: u64,
    ) -> Result<u32, String> {
        self.game_ms_32a38 = game_ms;
        let scene = self.register_landscape_7a50(dx7, stem, clock_ms)?;
        self.add_landscape_8310(dx7, scene, game_ms)?;
        Ok(scene)
    }

    // World3D.dll RVA 0x7a50, landscape component (object 1, component 0).
    pub(in crate::ffi) fn register_landscape_7a50(
        &mut self,
        dx7: &mut Dx7,
        stem: &[u8],
        clock_ms: u64,
    ) -> Result<u32, String> {
        let rows = self
            .components
            .rows_666b8
            .get(..self.components.count_795284 as usize)
            .ok_or("World3D.dll RVA 0x7a91: component table out of bounds")?;
        let component = rows
            .iter()
            .find(|row| row[0] == 0)
            .ok_or("World3D.dll RVA 0x7a9e: landscape component missing")?;
        if component[3] != 0x026e0000 + 0xe860 {
            return Err("World3D.dll RVA 0x7bdc: unexpected landscape component".into());
        }

        let queue = self.world_queue_79516c;
        if queue == 0 || !self.heap.mapped(queue) || self.heap.word(queue, 0x55f0) != 0x10020a18 {
            return Err("World3D.dll RVA 0x55f0: missing or invalid queue".into());
        }
        let row = self
            .classes_3a758
            .get(3001..3003)
            .ok_or("World3D.dll RVA 0x55f0: missing landscape class row")?;
        if row[0] != 0 {
            return Err("World3D.dll RVA 0x55f0: landscape already registered".into());
        }

        let base = self.load_landscape_e860(dx7, stem, 0);
        self.components.last_795288 = base;
        if base == 0 {
            return Err("World3D.dll RVA 0x7be9: could not load landscape".into());
        }
        assert_eq!(
            self.heap.word(base, 0x7bf9),
            0x100644d0,
            "World3D.dll RVA 0x7bf9: unexpected landscape vtable"
        );
        let mut scene = 0;
        query_landscape_106d0(&self.heap, base, 6, &mut scene);
        assert_eq!(
            scene,
            base.wrapping_add(4),
            "World3D.dll RVA 0x83b7: unexpected landscape scene"
        );
        if self.heap.word(scene, 0x83b7) != 0x10064474 {
            return Err("World3D.dll RVA 0x83b7: unexpected landscape scene vtable".into());
        }
        // World3D.dll 0x8310 @0x83b7 clears the scene ID before @0x83d8 calls the queue.
        let node = (&mut self.heap.blocks.get_mut(&base).unwrap()[1..0x134 / 4])
            .try_into()
            .unwrap();
        set_object_id_55250(node, scene, 0);

        let count_address = queue.wrapping_add(4);
        let mut count = self.heap.word(count_address, 0x5a14);
        let mut kind = 0;
        let mut error = None;
        let eax = register_object_55f0(
            &mut self.groups_1554a8,
            &mut self.classes_3a758,
            &mut count,
            clock_ms,
            0,
            &[],
            scene,
            0,
            None,
            Some(stem),
            1,
            &mut self.heap,
            |heap, object| {
                assert_eq!(object, scene, "World3D.dll RVA 0x560c: unexpected object");
                assert_eq!(
                    heap.word(object, 0x560c),
                    0x10064474,
                    "World3D.dll RVA 0x560c: unexpected scene vtable"
                );
                object_id_55240(heap.blocks[&base][1..0x134 / 4].try_into().unwrap())
            },
            |heap, object| {
                assert_eq!(object, scene, "World3D.dll RVA 0x5835: unexpected object");
                assert_eq!(
                    heap.word(object, 0x5835),
                    0x10064474,
                    "World3D.dll RVA 0x5835: unexpected scene vtable"
                );
                kind = landscape_kind();
                kind
            },
            |heap, object, id| {
                assert_eq!(object, scene, "World3D.dll RVA 0x599f: unexpected object");
                assert_eq!(
                    heap.word(object, 0x599f),
                    0x10064474,
                    "World3D.dll RVA 0x599f: unexpected scene vtable"
                );
                let node = (&mut heap.blocks.get_mut(&base).unwrap()[1..0x134 / 4])
                    .try_into()
                    .unwrap();
                set_object_id_55250(node, object, id)
            },
            |heap, object, interface, out| {
                assert_eq!(
                    interface, 0x18,
                    "World3D.dll RVA 0x56be: unsupported interface"
                );
                assert_eq!(object, scene, "World3D.dll RVA 0x59f1: unexpected object");
                assert_eq!(
                    heap.word(object, 0x59f1),
                    0x10064474,
                    "World3D.dll RVA 0x59f1: unexpected scene vtable"
                );
                query_scene_10680(heap, object, interface, out, |outer, _, _| {
                    panic!("Terrain.dll RVA 0x10694: unknown landscape outer {outer:#x}")
                })
            },
            |_, object, key, _| {
                panic!("World3D.dll RVA 0x56ce: unsupported property {key:#x} on {object:#x}")
            },
            |_, address| {
                panic!("World3D.dll RVA 0x56d8: unsupported property read at {address:#x}")
            },
            |_, _, fmt, _| {
                let call = match fmt {
                    0x1002382c => 0x5697,
                    0x10023818 => 0x56e7,
                    0x100237ec => 0x5701,
                    _ => 0x55f0,
                };
                panic!("World3D.dll RVA {call:#x}: unsupported 0x1708e format {fmt:#x}")
            },
            |_, message, _| {
                error = Some(message);
                0
            },
            |_, _, _, _, object, _| {
                panic!("World3D.dll RVA 0x5716: unsupported deletion of {object:#x}")
            },
        );
        if eax == 0 {
            return Err(match error {
                Some(message) => format!(
                    "World3D.dll RVA 0x83d8: 0x55f0 failed at 0x28e0 for message {message:#010x}"
                ),
                None => "World3D.dll RVA 0x83d8: 0x55f0 failed without calling 0x28e0".into(),
            });
        }
        self.heap.set_word(count_address, count, 0x5a19);
        let id = self.heap.word(scene.wrapping_add(0x120), 0x55240);
        let [ptr, stamp, flags, aux, limit] = registration_diagnostics(&self.groups_1554a8, id);
        let class_n = self.classes_3a758[3001];
        let count = self.heap.word(count_address, 0x5a19);
        let lo = clock_ms as u32;
        let hi = (clock_ms >> 32) as u32;
        eprintln!(
            "ngi32_coverage world3d_register queue={queue:08x} scene={scene:08x} id={id:08x} \
             ptr={ptr:08x} stamp={stamp:08x} flags={flags:08x} aux={aux:08x} limit={limit:08x} \
             class_n={class_n:08x} count={count:08x} lo={lo:08x} hi={hi:08x}"
        );
        let height = self.heap.word(base.wrapping_add(0x7cdc), 0xf340);
        eprintln!(
            "ngi32_coverage world3d_landscape queue={queue:08x} base={base:08x} scene={scene:08x} kind={kind:08x} height={height:08x} last={:08x}",
            self.components.last_795288
        );
        Ok(scene)
    }

    // Terrain.dll RVA 0xe860, LoadLandscape. Allocate the landscape owner.
    fn load_landscape_e860(&mut self, dx7: &mut Dx7, stem: &[u8], outer: u32) -> u32 {
        let this = new_block(&mut self.heap, dx7, 0x7d40, 0xe865);
        if this == 0 {
            return 0;
        }
        self.construct_landscape_e8a0(dx7, this, stem, outer)
    }

    // Terrain.dll RVA 0xe8a0, partial constructor @0xe8db..0xeb14,
    // resource names @0xeb1a..0xece3, renderer and sound @0xece4..0xed4c,
    // mesh and level @0xee54..0xf346, and cell arrays @0xfb00..0xfbfe.
    fn construct_landscape_e8a0(
        &mut self,
        dx7: &mut Dx7,
        this: u32,
        stem: &[u8],
        outer: u32,
    ) -> u32 {
        self.heap.set_word(this, 0x100645e0, 0xe8db);
        let scene = this.wrapping_add(4);
        let mut node: SceneNode = self.heap.blocks[&this][1..0x134 / 4].try_into().unwrap();
        construct_548b0(
            &mut node,
            scene,
            [outer, 0],
            &mut self.terrain_view.stack,
            |size| new_block(&mut self.heap, dx7, size, 0x548bc),
        );
        self.heap.blocks.get_mut(&this).unwrap()[1..0x134 / 4].copy_from_slice(&node);
        eprintln!(
            "ngi32_coverage terrain_scene_new owner={this:08x} scene={scene:08x} list={:08x} count={:08x} cap={:08x}",
            node[4], node[5], node[6]
        );

        self.init_landscape_lists_e8e7(dx7, this);
        for (offset, vtable) in [
            (0, 0x644d0),
            (4, 0x64474),
            (0x134, 0x64444),
            (0x138, 0x64404),
            (0x13c, 0x643d0),
            (0x140, 0x6437c),
            (0x144, 0x6436c),
        ] {
            self.heap
                .set_word(this.wrapping_add(offset), 0x10000000 + vtable, 0xead4);
        }
        self.heap.set_word(this.wrapping_add(0x274), outer, 0xeb14);
        let names = self.landscape_names_eb1a(dx7, stem);
        self.bind_landscape_renderer_ece4(this);
        self.bind_landscape_sound_ed07(dx7, this);
        light_host::create_ed96(self, dx7, this, scene);
        coll_host::create_edaa(&mut self.heap, dx7, this, scene);
        effect_host::create_landscape_effect_ede6(
            &mut self.heap,
            this,
            scene,
            |heap, bytes, rva| new_block(heap, dx7, bytes, rva),
        );
        if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            let bytes = self.heap.bytes(names[3], 0xee25);
            let end = bytes
                .iter()
                .position(|&byte| byte == 0)
                .expect("landscape map name");
            eprintln!(
                "ngi32_coverage terrain_landscape_asset scene={scene:08x} map={}",
                String::from_utf8_lossy(&bytes[..end])
            );
        }
        self.bind_landscape_system_ee25(dx7, this, names[3], scene);
        self.load_mesh_ee54(dx7, this, names);
        let library = self.heap.blocks[&this][0x7c28 / 4];
        let view = self.heap.blocks[&library][8 / 4];
        let grid = self.heap.blocks[&this][0x7b60 / 4];
        let words = &self.heap.blocks[&grid];
        let [x, y, total, dx, dy, invx, invy] =
            [0x1c, 0x20, 0x24, 0xc, 0x10, 0x14, 0x18].map(|offset| words[offset / 4]);
        let height = self.heap.blocks[&this][0x7cdc / 4];
        eprintln!(
            "ngi32_coverage terrain_mesh_new base={this:08x} library={library:08x} view={view:08x} grid={grid:08x} x={x:08x} y={y:08x} total={total:08x} dx={dx:08x} dy={dy:08x} invx={invx:08x} invy={invy:08x} height={height:08x}"
        );
        self.init_cells_fb00(dx7, this);
        self.init_collision_faces_fc73(dx7, this);
        let n = total;
        let [a, b, c] = [0x7b64, 0x7b70, 0x7b68].map(|offset| self.heap.blocks[&this][offset / 4]);
        let [[fa, la], [fb, lb], [fc, lc]] = [a, b, c].map(|ptr| {
            if ptr == 0 || (n as i32) <= 0 {
                [0; 2]
            } else {
                [
                    self.heap.word(ptr, 0xfbfe),
                    self.heap
                        .word(ptr.wrapping_add(n.wrapping_sub(1).wrapping_mul(12)), 0xfbfe),
                ]
            }
        });
        eprintln!(
            "ngi32_coverage terrain_cells_new base={this:08x} n={n:08x} a={a:08x} b={b:08x} c={c:08x} first={fa:08x}/{fb:08x}/{fc:08x} last={la:08x}/{lb:08x}/{lc:08x}"
        );
        shade_publication::publish_fdc6(self, dx7, this);
        this
    }

    // Terrain.dll RVA 0xe8a0 @0xece4..0xed07, keep the Ngi32 renderer.
    fn bind_landscape_renderer_ece4(&mut self, base: u32) -> u32 {
        let renderer = crate::ffi::ngi_startup::get_3d_render(&mut self.heap, &mut self.drivers);
        self.heap
            .set_word(base.wrapping_add(0x7c1c), renderer, 0xece9);
        assert_ne!(
            renderer, 0,
            "Terrain.dll RVA 0xed02: 0x4fe60 for missing renderer is not ported"
        );
        let scene = base.wrapping_add(4);
        let refs = self.heap.blocks[&renderer][1];
        eprintln!(
            "ngi32_coverage terrain_land_renderer_new scene={scene:08x} renderer={renderer:08x} refs={refs:08x}"
        );
        renderer
    }

    // World3D.dll RVA 0x87e0 @0x8887..0x888e, one registered landscape
    // with a nonzero ID and no parent. Deferred deletion and notification
    // at 0x13b59c are outside this path.
    pub(in crate::ffi) fn delete_landscape_87e0(
        &mut self,
        dx7: &mut Dx7,
        scene: u32,
        flag: u32,
    ) -> u32 {
        assert_eq!(
            flag, 1,
            "World3D.dll RVA 0x87e0: unsupported landscape delete flag"
        );
        let queue = self.world_queue_79516c;
        assert!(
            queue != 0 && self.heap.mapped(queue) && self.heap.word(queue, 0x8883) == 0x10020a18,
            "World3D.dll RVA 0x8887: missing or invalid world queue"
        );
        let count = self.classes_3a758[3001];
        assert_eq!(
            count, 1,
            "World3D.dll RVA 0x6020: expected one landscape class entry"
        );
        assert!(
            scene != 0 && scene == self.classes_3a758[3002],
            "World3D.dll RVA 0x6020: unknown landscape scene {scene:#x}"
        );
        assert_eq!(
            self.heap.word(scene, 0x888a),
            0x10064474,
            "World3D.dll RVA 0x888a: invalid landscape scene vtable"
        );
        let base = scene.wrapping_sub(4);
        let count_address = queue.wrapping_add(4);
        let mut count = self.heap.word(count_address, 0x6062);
        let ms = self.game_ms_32a38;
        let eax = unregister_object_5ea0(
            &mut self.groups_1554a8,
            &mut self.classes_3a758,
            &mut count,
            ms,
            queue,
            scene,
            &mut self.heap,
            |heap, object| {
                assert_eq!(object, scene, "World3D.dll RVA 0x5ead: unexpected object");
                assert_eq!(
                    heap.word(object, 0x5ead),
                    0x10064474,
                    "World3D.dll RVA 0x5ead: unexpected scene vtable"
                );
                object_id_55240(heap.blocks[&base][1..0x134 / 4].try_into().unwrap())
            },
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
        assert_eq!(eax, 1, "World3D.dll RVA 0x8887: 0x5ea0 failed");
        self.heap.set_word(count_address, count, 0x6067);
        let id = self.heap.word(scene.wrapping_add(0x120), 0x55240);
        let [ptr, stamp, flags, aux, limit] = registration_diagnostics(&self.groups_1554a8, id);
        let class_n = self.classes_3a758[3001];
        let count = self.heap.word(count_address, 0x6067);
        eprintln!(
            "ngi32_coverage world3d_unregister queue={queue:08x} scene={scene:08x} id={id:08x} \
             ptr={ptr:08x} stamp={stamp:08x} flags={flags:08x} aux={aux:08x} limit={limit:08x} \
             class_n={class_n:08x} count={count:08x} ms={ms:08x}"
        );
        release_landscape_106b0(scene, |scene, flags| {
            assert_eq!(
                self.heap.word(scene, 0x106bc),
                0x10064474,
                "Terrain.dll RVA 0x106bc: invalid landscape scene vtable"
            );
            delete_landscape_ffc0(
                &mut (self, dx7),
                scene,
                flags,
                |ctx, scene| ctx.0.destroy_landscape_fff0(ctx.1, scene),
                |ctx, address| delete_block(&mut ctx.0.heap, ctx.1, address, 0xffd3),
            )
        })
    }

    // Terrain.dll RVA 0xfff0, partial landscape destruction: reflection camera,
    // children, renderer, sound, cell arrays @0x1011a..0x1018f, mesh,
    // lists @0x101e3..0x10255 and scene base.
    fn destroy_landscape_fff0(&mut self, dx7: &mut Dx7, scene: u32) {
        let base = scene.wrapping_sub(4);
        // The child loop takes EAX from the reflection deletion at 0x10075,
        // or zero on the branches at 0x10064/0x1006d.
        let eax = self.delete_reflection_10050(dx7);
        delete_children_54980(&mut self.heap, scene, eax, |_, _, _| {
            panic!("World3D.dll RVA 0x87e0: unsupported landscape child at Terrain.dll RVA 0x54993")
        });
        self.release_landscape_renderer_1007f(dx7, scene);
        let managers = (std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1")))
        .then(|| {
            (
                self.heap.word(scene.wrapping_add(0x7be4), 0x10092),
                self.heap.word(scene.wrapping_add(0x7be8), 0x100a8),
            )
        });
        effect_host::delete_landscape_effect_10092(&mut self.heap, dx7, scene);
        self.release_landscape_system_100a8(dx7, scene);
        if let Some((effect, system)) = managers {
            let effect_mapped = self.heap.mapped(effect);
            let system_mapped = self.heap.mapped(system);
            eprintln!("ngi32_coverage terrain_land_managers_free scene={scene:08x} effect={effect:08x} system={system:08x} effect_mapped={effect_mapped} system_mapped={system_mapped}");
        }
        coll_host::release_100b3(&mut self.heap, dx7, scene);
        let (group, result) = self.release_landscape_group_100b6(dx7, scene);
        light_host::release_100c9(self, dx7, scene)
            .unwrap_or_else(|error| panic!("Terrain.dll RVA 0x100c9: {error}"));
        self.destroy_cells_1011a(dx7, scene);
        let [a, b, c] = [0x7b64, 0x7b70, 0x7b68].map(|offset| self.heap.blocks[&base][offset / 4]);
        let [ma, mb, mc] = [a, b, c].map(|ptr| self.heap.mapped(ptr));
        eprintln!(
            "ngi32_coverage terrain_cells_free scene={scene:08x} a={a:08x} b={b:08x} c={c:08x} mapped={ma}/{mb}/{mc}"
        );
        let grid = self.heap.word(scene.wrapping_add(0x7b5c), 0x1018f);
        delete_block(&mut self.heap, dx7, grid, 0x10196);
        let library = self.heap.word(scene.wrapping_add(0x7c24), 0x101cd);
        assert_eq!(
            self.heap.word(library, 0x101d3),
            LIBRARY_VTABLE,
            "Terrain.dll RVA 0x101d3: invalid landscape mesh library vtable"
        );
        let refs = release_12060(&mut self.res_files, &mut self.heap, dx7, library);
        eprintln!(
            "ngi32_coverage terrain_mesh_free scene={scene:08x} library={library:08x} grid={grid:08x} refs={refs:08x} mapped={}",
            self.heap.mapped(grid)
        );
        self.release_landscape_sound_101d8(dx7, scene, group, result);
        self.destroy_landscape_lists_101e3(dx7, scene);
        // Terrain.dll 0xfff0 @0x10266, destroy the scene node at +4.
        let mut node: SceneNode = self.heap.blocks[&base][1..0x134 / 4].try_into().unwrap();
        destroy_54960(&mut node, 0, |addr| {
            delete_block(&mut self.heap, dx7, addr, 0x5496e);
            1
        });
        self.heap.blocks.get_mut(&base).unwrap()[1..0x134 / 4].copy_from_slice(&node);
        eprintln!(
            "ngi32_coverage terrain_scene_free owner={base:08x} scene={scene:08x} list={:08x} vt={:08x} mapped={}",
            node[4],
            node[0],
            self.heap.mapped(node[4])
        );
    }

    // Terrain.dll RVA 0xfff0 @0x1007f..0x10087, release the landscape's renderer.
    fn release_landscape_renderer_1007f(&mut self, dx7: &mut Dx7, scene: u32) -> u32 {
        let renderer = self.heap.word(scene.wrapping_add(0x7c18), 0x1007f);
        assert_eq!(
            self.heap.word(renderer, 0x10085),
            RENDERER_VTABLE,
            "Terrain.dll RVA 0x10085: invalid Ngi32 renderer vtable"
        );
        let refs = self.release_terrain_renderer(dx7, renderer);
        eprintln!(
            "ngi32_coverage terrain_land_renderer_free scene={scene:08x} renderer={renderer:08x} refs={refs:08x}"
        );
        refs
    }

    // World3D.dll @0x136b1..0x136c0, release the queue through slot +4 (0x5550).
    pub(in crate::ffi) fn close_world_queue_136b1(&mut self, dx7: &mut Dx7) {
        let queue = self.world_queue_79516c;
        if queue == 0 {
            return;
        }
        assert_eq!(
            self.classes_3a758[3001], 0,
            "World3D.dll RVA 0x136b1: landscape must be deleted before the queue"
        );
        let scene = self.classes_3a758[3002];
        assert_eq!(
            self.heap.word(queue, 0x136b1),
            0x10020a18,
            "World3D.dll RVA 0x136b1: unexpected queue vtable"
        );
        self.release_queue_5550(dx7, queue);
        self.world_queue_79516c = 0;
        eprintln!(
            "ngi32_coverage world3d_queue_close queue={queue:08x} scene={scene:08x} count={:08x} saved={:08x} current={:08x}",
            self.queue_count_7951d0, self.queue_7951f0, self.world_queue_79516c
        );
    }

    // World3D.dll RVA 0x5550, release the owned Net interface before the queue.
    fn release_queue_5550(&mut self, dx7: &mut Dx7, queue: u32) {
        self.queue_count_7951d0 = 0;
        self.queue_flag_7951b4 = 0;
        if self.heap.byte(queue + 0x10, 0x5571) != 0 {
            let owner = self.heap.word(queue + 0xc, 0x5578);
            self.net_release_4d90(dx7, owner)
                .unwrap_or_else(|rva| panic!("Net.dll RVA {rva:#x}: offline owner release failed"));
            self.heap.set_word(queue + 0xc, 0, 0x5580);
        }
        delete_block(&mut self.heap, dx7, queue, 0x5584);
    }
}

#[cfg(test)]
mod arealmap_startup;
mod system_host;
pub(super) fn initialize_world_zone_tables(heap: &mut fparkan_x87::ngi32::driver::Heap) {
    system_host::initialize_world_zone_tables(heap);
}
#[cfg(test)]
mod tests;
