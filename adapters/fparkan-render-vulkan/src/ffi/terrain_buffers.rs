//! Terrain's primitive-buffer owners, renderer references and lazy pools.

use fparkan_terrain::camera_layer::{
    configure_1e960, init_scene_layers_27350, init_world_layers_27260,
};
use fparkan_terrain::light::{sync_mask_4c9f0, LightGlobals};
use fparkan_terrain::shader::lifetime::{query_2d390, ShaderGlobals};
use fparkan_x87::ngi32::create::{release_7d80, RENDERER_VTABLE};
use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::ngi32::vertex_buffer::{
    create_vertex_buffer_7c00, release_11550, VERTEX_BUFFER_CAPS, VERTEX_BUFFER_D3D,
    VERTEX_BUFFER_FVF, VERTEX_BUFFER_NEXT, VERTEX_BUFFER_VTABLE,
};

use super::dx7::Dx7;
use super::ngi_com::Ngi;
use super::ngi_startup::get_3d_render;

pub(super) mod components;
pub(super) mod primitive_layer;
pub(super) mod shade;
pub(super) mod world;

pub(super) struct TerrainBuffers {
    /// Terrain.dll's shared light globals, initialized by its CRT constructors.
    pub(super) light: LightGlobals,
    /// Terrain.dll's CRT error cell at +0x73b9c, retained for the module lifetime.
    pub(super) errno_73b9c: u32,
    pub(super) doserrno_73ba0: u32,
    pub(super) settings_vtable_72c30: u32,
    pub(super) settings_enabled_72cc0: [u8; 36],
    pub(super) shade_flag_72048: u32,
    pub(super) shade_71f78: u32,
    pub(super) reflection_71f88: u32,
    pub(super) waves_71f84: u32,
    pub(super) primitive_buffers: [u32; 2],
    renderer_71db8: u32,
    pub(super) pool_71da0: u32,
    pub(super) pool_71d98: u32,
    pub(super) pool_71d9c: u32,
    pub(super) pool_71da4: u32,
    pub(super) shader: ShaderGlobals,
    pub(super) shader_71dbc: u32,
    pub(super) settings_72c34: [u32; 36],
}

impl Default for TerrainBuffers {
    fn default() -> Self {
        let mut light = LightGlobals::default();
        // Terrain.dll CRT entry +0x6a2ac invokes +0x4c9f0.
        sync_mask_4c9f0(&mut light, &std::array::from_fn(|i| 1 << i));
        Self {
            light,
            errno_73b9c: 0,
            doserrno_73ba0: 0,
            settings_vtable_72c30: 0,
            settings_enabled_72cc0: [0; 36],
            shade_flag_72048: 0,
            shade_71f78: 0,
            reflection_71f88: 0,
            waves_71f84: 0,
            primitive_buffers: [0; 2],
            renderer_71db8: 0,
            pool_71da0: 0,
            pool_71d98: 0,
            pool_71d9c: 0,
            pool_71da4: 0,
            shader: ShaderGlobals::default(),
            shader_71dbc: 0,
            settings_72c34: [0; 36],
        }
    }
}

impl TerrainBuffers {
    pub(super) fn has_owners(&self) -> bool {
        self.shade_flag_72048 != 0
            && self.shade_71f78 != 0
            && self.primitive_buffers.iter().all(|&r| r != 0)
    }
}

impl Ngi {
    // Terrain.dll RVA 0x278e0, CPrimBuffer construction and configuration @0x27e16..0x27eae.
    pub(super) fn acquire_primitive_renderers(&mut self, dx7: &mut Dx7) -> Result<(), String> {
        assert_eq!(
            self.terrain_buffers.primitive_buffers, [0; 2],
            "Terrain.dll RVA 0x27e16: CPrimBuffers already exist"
        );
        let refs_before = self.heap.word(self.world_renderer.wrapping_add(4), 0x27e16);
        let mut world = [[0; 6]; 4];
        init_world_layers_27260(&mut world);
        let mut scene = [[0; 6]; 14];
        scene[0][0] = 2;
        init_scene_layers_27350(&mut scene);
        for (i, (new_call, null_call)) in [(0x27e1e, 0x27e60), (0x27e73, 0x27e9f)]
            .into_iter()
            .enumerate()
        {
            let owner = new_block(&mut self.heap, dx7, 0x24, new_call);
            if owner == 0 {
                return Err(format!("Terrain.dll RVA {null_call:#x}: null CPrimBuffer"));
            }
            let owner = self.create_primitive_1e8d0(dx7, owner);
            self.terrain_buffers.primitive_buffers[i] = owner;
            configure_1e960(
                &mut (&mut *self, &mut *dx7),
                |(ngi, _)| &mut ngi.heap,
                owner,
                4,
                &world,
                14,
                &scene,
                |(ngi, dx7), layer, eax| {
                    ngi.delete_layer_1e7f0(dx7, layer, eax);
                },
                |(ngi, dx7), address, rva| delete_block(&mut ngi.heap, &mut **dx7, address, rva),
                |(ngi, dx7), bytes, rva| new_block(&mut ngi.heap, &mut **dx7, bytes, rva),
                // After 0x57f14 the byte at factory [ESP+0xf] is the high
                // byte of the 0x58886 allocation size (16 or 56, hence zero).
                |(ngi, dx7), params| {
                    ngi.create_layer_1dfe0(dx7, params, 0, |a, b, c| {
                        panic!(
                            "Terrain.dll RVA 0x1e26c/0x4fe60: unknown layer type ({a:#x}, {b:#x}, {c:#x})"
                        )
                    })
                },
            );
        }
        let refs_after = self.heap.word(self.world_renderer.wrapping_add(4), 0x27eae);
        eprintln!(
            "ngi32_coverage terrain_layers owners={:08x?} renderer={:08x} refs_before={} refs_after={}",
            self.terrain_buffers.primitive_buffers, self.world_renderer, refs_before, refs_after
        );
        Ok(())
    }

    // Terrain.dll RVA 0x1e8d0, CPrimBuffer constructor (renderer and table ownership).
    fn create_primitive_1e8d0(&mut self, dx7: &mut Dx7, owner: u32) -> u32 {
        self.heap.set_word(owner, 0x10064df0, 0x1e8d5);
        let renderer = get_3d_render(&mut self.heap, &mut self.drivers);
        self.heap.set_word(owner.wrapping_add(4), renderer, 0x1e8e2);
        if renderer == 0 {
            eprintln!("Terrain.dll RVA 0x1e8f6 -> 0x4fe60: Unable to obtain I3DRender in CPrimBuffer::CPrimBuffer, TERRAIN.DLL");
        }
        let renderer = self.heap.word(owner.wrapping_add(4), 0x1e8fb);
        self.terrain_buffers.renderer_71db8 = renderer;
        let base = self.load_shader_14980(dx7, &mut None);
        assert_ne!(base, 0, "Terrain.dll RVA 0x1e912: null shader object");
        assert_eq!(
            self.heap.word(base, 0x1e912),
            0x100652a4,
            "Terrain.dll RVA 0x1e920: unsupported shader vtable"
        );
        let mut local = owner;
        query_2d390(base, 4, Some(&mut local));
        self.terrain_buffers.shader_71dbc = local;
        self.heap.set_byte(owner.wrapping_add(0x20), 0, 0x1e92e);
        eprintln!("ngi32_coverage terrain_prim_shader owner={owner:08x} renderer={renderer:08x} object={base:08x} interface={local:08x}");
        owner
    }

    fn acquire_terrain_renderer(&mut self, dx7: &mut Dx7, rva: u32) -> Result<u32, String> {
        let renderer = get_3d_render(&mut self.heap, &mut self.drivers);
        if renderer == 0 {
            return Err(format!(
                "Terrain.dll RVA {rva:#x}: niGet3DRender returned NULL"
            ));
        }
        if renderer != self.world_renderer {
            self.release_terrain_renderer(dx7, renderer);
            return Err(format!(
                "Terrain.dll RVA {rva:#x}: niGet3DRender returned {renderer:#x}, expected {:#x}",
                self.world_renderer
            ));
        }
        Ok(renderer)
    }

    // Terrain.dll RVA 0x1cc40, .data 0x71da0.
    pub(super) fn get_pool_1cc40(&mut self, dx7: &mut Dx7) -> u32 {
        if self.terrain_buffers.pool_71da0 == 0 {
            self.terrain_buffers.pool_71da0 = self.create_terrain_pool(
                dx7, 0x1cc40, 0x1cc62, 0x10064ae8, 0x10064ac0, 0x1cca4, 0x2c2, 1500,
            );
        }
        self.terrain_buffers.pool_71da0
    }

    // Terrain.dll RVA 0x1cb00, .data 0x71d98.
    pub(super) fn get_pool_1cb00(&mut self, dx7: &mut Dx7) -> u32 {
        if self.terrain_buffers.pool_71d98 == 0 {
            self.terrain_buffers.pool_71d98 = self.create_terrain_pool(
                dx7, 0x1cb00, 0x1cb22, 0x10064a48, 0x10064a20, 0x1cb64, 0x1c2, 1500,
            );
        }
        self.terrain_buffers.pool_71d98
    }

    // Terrain.dll RVA 0x1cba0, .data 0x71d9c.
    pub(super) fn get_pool_1cba0(&mut self, dx7: &mut Dx7) -> u32 {
        if self.terrain_buffers.pool_71d9c == 0 {
            self.terrain_buffers.pool_71d9c = self.create_terrain_pool(
                dx7, 0x1cba0, 0x1cbc2, 0x10064a98, 0x10064a70, 0x1cc04, 0x1c4, 2500,
            );
        }
        self.terrain_buffers.pool_71d9c
    }

    #[allow(clippy::too_many_arguments)]
    fn create_terrain_pool(
        &mut self,
        dx7: &mut Dx7,
        rva: u32,
        new_call: u32,
        base_vt: u32,
        derived_vt: u32,
        render_call: u32,
        fvf: u32,
        count: u32,
    ) -> u32 {
        let pool = new_block(&mut self.heap, dx7, 0x14, new_call);
        if pool == 0 {
            return 0;
        }
        let words = self
            .heap
            .blocks
            .get_mut(&pool)
            .expect("Terrain pool allocation");
        words[0] = base_vt;
        words[2] = count;
        words[3] = 0;
        let renderer = self.terrain_buffers.renderer_71db8;
        assert!(
            renderer != 0 && self.heap.word(renderer, render_call) == RENDERER_VTABLE,
            "Terrain.dll RVA {render_call:#x}: invalid renderer {renderer:#x}"
        );
        let vb = create_vertex_buffer_7c00(
            &mut self.lists,
            &mut self.globals,
            &mut self.heap,
            dx7,
            renderer,
            0,
            fvf,
            count,
        );
        let words = self
            .heap
            .blocks
            .get_mut(&pool)
            .expect("Terrain pool allocation");
        words[1] = vb;
        words[4] = 0;
        words[0] = derived_vt;
        if vb != 0 {
            eprintln!(
                "ngi32_coverage terrain_vb_create rva=0x{rva:x} pool=0x{pool:08x} vb=0x{vb:08x} \
                 d3d=0x{:08x} fvf=0x{fvf:x} count={count} caps=0x{:08x} next=0x{:08x}",
                self.heap.word(vb + VERTEX_BUFFER_D3D, render_call),
                self.heap.word(vb + VERTEX_BUFFER_CAPS, render_call),
                self.heap.word(vb + VERTEX_BUFFER_NEXT, render_call),
            );
        }
        pool
    }

    // Terrain.dll RVA 0x1eaa0: delete the layer tables and lazy pools in order, clear their
    // globals and release CPrimBuffer+4 at 0x1eb68.
    fn close_primitive_1eaa0(&mut self, dx7: &mut Dx7, owner: u32) -> u32 {
        let configured = self.heap.byte(owner.wrapping_add(0x20), 0x1eaa6);
        self.heap.set_word(owner, 0x10064df0, 0x1eaa9);
        if configured != 0 {
            let mut edi = 0u32;
            let mut count = self.heap.word(owner.wrapping_add(0x10), 0x1eab3);
            while (edi as i32) < count as i32 {
                let table = self.heap.word(owner.wrapping_add(0x14), 0x1eabd);
                let layer = self
                    .heap
                    .word(table.wrapping_add(edi.wrapping_mul(4)), 0x1eac0);
                assert_ne!(layer, 0, "Terrain.dll RVA 0x1eac3: null world layer");
                self.delete_layer_1e7f0(dx7, layer, table);
                count = self.heap.word(owner.wrapping_add(0x10), 0x1eac8);
                edi = edi.wrapping_add(1);
            }
            let table = self.heap.word(owner.wrapping_add(0x14), 0x1ead0);
            delete_block(&mut self.heap, dx7, table, 0x1ead4);
            let mut edi = 0u32;
            let mut count = self.heap.word(owner.wrapping_add(0x18), 0x1ead9);
            while (edi as i32) < count as i32 {
                let table = self.heap.word(owner.wrapping_add(0x1c), 0x1eae5);
                let layer = self
                    .heap
                    .word(table.wrapping_add(edi.wrapping_mul(4)), 0x1eae8);
                assert_ne!(layer, 0, "Terrain.dll RVA 0x1eaeb: null scene layer");
                self.delete_layer_1e7f0(dx7, layer, count);
                count = self.heap.word(owner.wrapping_add(0x18), 0x1eaf0);
                edi = edi.wrapping_add(1);
            }
            let table = self.heap.word(owner.wrapping_add(0x1c), 0x1eaf8);
            delete_block(&mut self.heap, dx7, table, 0x1eafc);
        }
        let pool = self.terrain_buffers.pool_71d98;
        if pool != 0 {
            self.check_pool_vtable(pool, 0x10064a20, 0x1eb13);
            self.delete_pool_1f1a0(dx7, pool, 1);
            self.terrain_buffers.pool_71d98 = 0;
        }
        let pool = self.terrain_buffers.pool_71d9c;
        if pool != 0 {
            self.check_pool_vtable(pool, 0x10064a70, 0x1eb2a);
            self.delete_pool_1f200(dx7, pool, 1);
            self.terrain_buffers.pool_71d9c = 0;
        }
        let pool = self.terrain_buffers.pool_71da0;
        if pool != 0 {
            self.check_pool_vtable(pool, 0x10064ac0, 0x1eb41);
            self.delete_pool_1f260(dx7, pool, 1);
            self.terrain_buffers.pool_71da0 = 0;
        }
        let pool = self.terrain_buffers.pool_71da4;
        if pool != 0 {
            self.check_pool_vtable(pool, 0x10064b10, 0x1eb58);
            self.delete_pool_1f2c0(dx7, pool, 1);
            self.terrain_buffers.pool_71da4 = 0;
        }
        let renderer = self.heap.word(owner.wrapping_add(4), 0x1eb61);
        assert_ne!(renderer, 0, "Terrain.dll RVA 0x1eb66: null renderer");
        self.release_terrain_renderer(dx7, renderer)
    }

    fn check_pool_vtable(&self, pool: u32, expected: u32, rva: u32) {
        assert!(
            self.heap.blocks.get(&pool).and_then(|words| words.first()) == Some(&expected),
            "Terrain.dll RVA {rva:#x}: invalid pool vtable at {pool:#x}"
        );
    }

    // Terrain.dll RVA 0x1f1a0: scalar deleting destructor.
    pub(super) fn delete_pool_1f1a0(&mut self, dx7: &mut Dx7, pool: u32, flag: u32) -> u32 {
        self.destroy_pool_1f1c0(dx7, pool);
        if flag & 1 != 0 {
            delete_block(&mut self.heap, dx7, pool, 0x1f1b0);
        }
        pool
    }

    // Terrain.dll RVA 0x1f200: scalar deleting destructor.
    pub(super) fn delete_pool_1f200(&mut self, dx7: &mut Dx7, pool: u32, flag: u32) -> u32 {
        self.destroy_pool_1f220(dx7, pool);
        if flag & 1 != 0 {
            delete_block(&mut self.heap, dx7, pool, 0x1f210);
        }
        pool
    }

    // Terrain.dll RVA 0x1f260: scalar deleting destructor.
    pub(super) fn delete_pool_1f260(&mut self, dx7: &mut Dx7, pool: u32, flag: u32) -> u32 {
        self.destroy_pool_1f280(dx7, pool);
        if flag & 1 != 0 {
            delete_block(&mut self.heap, dx7, pool, 0x1f270);
        }
        pool
    }

    // Terrain.dll RVA 0x1f2c0: scalar deleting destructor.
    fn delete_pool_1f2c0(&mut self, dx7: &mut Dx7, pool: u32, flag: u32) -> u32 {
        self.destroy_pool_1f2e0(dx7, pool);
        if flag & 1 != 0 {
            delete_block(&mut self.heap, dx7, pool, 0x1f2d0);
        }
        pool
    }

    // Terrain.dll RVA 0x1f1c0: base vtable and tailcall Ngi32 Release.
    fn destroy_pool_1f1c0(&mut self, dx7: &mut Dx7, pool: u32) -> u32 {
        self.release_terrain_pool(dx7, pool, 0x10064a48, 0x1f1c9)
    }

    // Terrain.dll RVA 0x1f220: base vtable and tailcall Ngi32 Release.
    fn destroy_pool_1f220(&mut self, dx7: &mut Dx7, pool: u32) -> u32 {
        self.release_terrain_pool(dx7, pool, 0x10064a98, 0x1f229)
    }

    // Terrain.dll RVA 0x1f280: base vtable and tailcall Ngi32 Release.
    fn destroy_pool_1f280(&mut self, dx7: &mut Dx7, pool: u32) -> u32 {
        self.release_terrain_pool(dx7, pool, 0x10064ae8, 0x1f289)
    }

    // Terrain.dll RVA 0x1f2e0: base vtable and tailcall Ngi32 Release.
    fn destroy_pool_1f2e0(&mut self, dx7: &mut Dx7, pool: u32) -> u32 {
        self.release_terrain_pool(dx7, pool, 0x10064b38, 0x1f2e9)
    }

    fn release_terrain_pool(&mut self, dx7: &mut Dx7, pool: u32, base_vt: u32, rva: u32) -> u32 {
        let words = self
            .heap
            .blocks
            .get_mut(&pool)
            .filter(|words| words.len() == 5)
            .unwrap_or_else(|| panic!("Terrain.dll RVA {rva:#x}: invalid pool {pool:#x}"));
        words[0] = base_vt;
        let vb = words[1];
        assert!(
            vb != 0 && self.heap.word(vb, rva) == VERTEX_BUFFER_VTABLE,
            "Terrain.dll RVA {rva:#x}: invalid vertex buffer {vb:#x}"
        );
        let fvf = self.heap.word(vb + VERTEX_BUFFER_FVF, rva);
        let refs = release_11550(&mut self.lists, &mut self.heap, dx7, vb);
        eprintln!(
            "ngi32_coverage terrain_vb_release fvf=0x{fvf:x} vb=0x{vb:08x} refs={refs} head=0x{:08x}",
            self.lists.vertex_buffers
        );
        refs
    }

    pub(super) fn release_terrain_renderer(&mut self, dx7: &mut Dx7, renderer: u32) -> u32 {
        release_7d80(
            &mut self.globals,
            &mut self.drivers,
            &mut self.data,
            &mut self.heap,
            &mut self.lists,
            dx7,
            renderer,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::dx7_tests::{
        open_terrain_shade_for_test, prepare_shade_fixture, release_terrain_shade_for_test,
        shade_atlas_blocks, shade_atlas_delete_calls, shade_light_deletes, shade_test_parts,
        started_textures, terrain_layer_delete_calls,
    };

    fn owner_with_tables(
        ngi: &mut Ngi,
        dx7: &mut Dx7,
        world_count: u32,
        scene_count: u32,
        flag: u32,
    ) -> (u32, u32, u32) {
        let owner = new_block(&mut ngi.heap, dx7, 0x24, 0x1eaa0);
        let world = new_block(&mut ngi.heap, dx7, 16, 0x1eaa0);
        let scene = new_block(&mut ngi.heap, dx7, 16, 0x1eaa0);
        let renderer = ngi.world_renderer;
        ngi.heap.blocks.get_mut(&owner).unwrap().copy_from_slice(&[
            0x12345678,
            renderer,
            0,
            0,
            world_count,
            world,
            scene_count,
            scene,
            flag,
        ]);
        ngi.heap.set_word(world, 0, 0);
        ngi.heap.set_word(scene, 0, 0);
        (owner, world, scene)
    }

    #[test]
    fn primitive_owner_empty_tables_return_native_release_value() {
        // s7j5-leaves.txt E, all 27 combinations of signed counts and readiness byte.
        let (mut dx7, mut ngi) = started_textures();
        let renderer = ngi.world_renderer;
        let refs = ngi.heap.word(renderer + 4, 0);
        let before = ngi.heap.blocks.clone();
        for world_count in [0, 0xffffffff, 0x80000000] {
            for scene_count in [0, 0xffffffff, 0x80000000] {
                for byte in [1, 0x80, 0xff] {
                    let flag = 0xfffedc00 | byte;
                    let (owner, world, scene) =
                        owner_with_tables(&mut ngi, &mut dx7, world_count, scene_count, flag);
                    ngi.heap.set_word(renderer + 4, 0x12345679, 0);
                    let calls = dx7.release_log.len();
                    assert_eq!(ngi.close_primitive_1eaa0(&mut dx7, owner), 0x12345678);
                    assert_eq!(ngi.heap.word(renderer + 4, 0), 0x12345678);
                    assert_eq!(
                        dx7.release_log[calls..],
                        [[2, world, 0, 0], [2, scene, 0, 0]]
                    );
                    assert!(!ngi.heap.mapped(world) && !ngi.heap.mapped(scene));
                    assert_eq!(
                        ngi.heap.blocks[&owner],
                        [
                            0x10064df0,
                            renderer,
                            0,
                            0,
                            world_count,
                            world,
                            scene_count,
                            scene,
                            flag
                        ]
                    );
                    delete_block(&mut ngi.heap, &mut dx7, owner, 0x1eaa0);
                    ngi.heap.set_word(renderer + 4, refs, 0);
                    assert_eq!(ngi.heap.blocks, before);
                }
            }
        }
    }

    #[test]
    fn primitive_owner_null_layer_or_renderer_reports_native_vtable_read() {
        // s7j5-leaves.txt N 0 and NR.
        let (mut dx7, mut ngi) = started_textures();
        let renderer = ngi.world_renderer;
        let before = ngi.heap.blocks.clone();
        for (world_count, scene_count, rva) in [(0, 1, "0x1eaeb"), (1, 0, "0x1eac3")] {
            let (owner, world, scene) =
                owner_with_tables(&mut ngi, &mut dx7, world_count, scene_count, 1);
            let calls = dx7.release_log.len();
            let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ngi.close_primitive_1eaa0(&mut dx7, owner)
            }))
            .unwrap_err();
            assert!(error.downcast_ref::<String>().unwrap().contains(rva));
            assert_eq!(ngi.heap.word(owner, 0), 0x10064df0);
            assert_eq!(ngi.heap.word(owner + 0x20, 0), 1);
            assert_eq!(ngi.heap.word(renderer + 4, 0), before[&renderer][1]);
            if world_count == 0 {
                assert_eq!(dx7.release_log[calls..], [[2, world, 0, 0]]);
                assert!(!ngi.heap.mapped(world));
            } else {
                assert_eq!(dx7.release_log.len(), calls);
                assert!(ngi.heap.mapped(world));
                delete_block(&mut ngi.heap, &mut dx7, world, 0x1eaa0);
            }
            assert!(ngi.heap.mapped(scene));
            delete_block(&mut ngi.heap, &mut dx7, scene, 0x1eaa0);
            delete_block(&mut ngi.heap, &mut dx7, owner, 0x1eaa0);
            assert_eq!(ngi.heap.blocks, before);
        }

        let owner = new_block(&mut ngi.heap, &mut dx7, 0x24, 0x1eaa0);
        ngi.heap.set_word(owner + 4, 0, 0);
        ngi.heap.set_word(owner + 0x20, 0, 0);
        let calls = dx7.release_log.len();
        let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ngi.close_primitive_1eaa0(&mut dx7, owner)
        }))
        .unwrap_err();
        assert!(error.downcast_ref::<String>().unwrap().contains("0x1eb66"));
        assert_eq!(ngi.heap.word(owner, 0), 0x10064df0);
        assert_eq!(ngi.heap.byte(owner + 0x20, 0), 0);
        assert_eq!(dx7.release_log.len(), calls);
        delete_block(&mut ngi.heap, &mut dx7, owner, 0x1eaa0);
        assert_eq!(ngi.heap.blocks, before);
    }

    #[test]
    fn fourth_pool_deleting_destructor_matches_native_vectors() {
        // s7j5-leaves.txt V, direct destructor (ffffffff) and the scalar deleting flags.
        let (mut dx7, mut ngi) = started_textures();
        prepare_shade_fixture(&mut ngi, &mut dx7);
        let renderer = ngi.world_renderer;
        let before_owner = ngi.heap.blocks.clone();
        let live = dx7.live_objects();
        let owner = new_block(&mut ngi.heap, &mut dx7, 0x24, 0x27e1e);
        assert_eq!(ngi.create_primitive_1e8d0(&mut dx7, owner), owner);
        let before = ngi.heap.blocks.clone();
        const POOL: u32 = 0x3000_0000;
        for flag in [0, 1, 2, 0x100, 0x80000001, 0xffffffff] {
            for failure in 0..3 {
                match failure {
                    0 => dx7.queue_news([POOL]),
                    1 => dx7.queue_news([0]),
                    2 => dx7.queue_news([POOL, 0]),
                    _ => unreachable!(),
                }
                let calls = dx7.release_log.len();
                let pool = ngi.create_terrain_pool(
                    &mut dx7, 0x1cce0, 0x1cd02, 0x10064b38, 0x10064b10, 0x1cd44, 0x2c2, 1500,
                );
                ngi.terrain_buffers.pool_71da4 = pool;
                if failure == 1 {
                    assert_eq!(pool, 0);
                    assert_eq!(dx7.release_log.len(), calls);
                    assert_eq!(ngi.heap.blocks, before);
                    assert_eq!(dx7.live_objects(), live);
                    continue;
                }
                assert_eq!(pool, POOL);
                let vb = ngi.heap.word(pool + 4, 0);
                assert_eq!(ngi.heap.blocks[&pool], [0x10064b10, vb, 1500, 0, 0]);
                let destroy = |ngi: &mut Ngi, dx7: &mut Dx7| {
                    if flag == 0xffffffff {
                        ngi.destroy_pool_1f2e0(dx7, pool)
                    } else {
                        ngi.delete_pool_1f2c0(dx7, pool, flag)
                    }
                };
                if failure == 2 {
                    assert_eq!(vb, 0);
                    let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        destroy(&mut ngi, &mut dx7)
                    }))
                    .unwrap_err();
                    assert!(error.downcast_ref::<String>().unwrap().contains("0x1f2e9"));
                    assert_eq!(dx7.release_log.len(), calls);
                    assert_eq!(ngi.heap.blocks[&pool], [0x10064b38, 0, 1500, 0, 0]);
                    delete_block(&mut ngi.heap, &mut dx7, pool, 0x1f2e9);
                } else {
                    assert_ne!(vb, 0);
                    let handle = ngi.heap.word(vb + VERTEX_BUFFER_D3D, 0);
                    let calls = dx7.release_log.len();
                    let eax = destroy(&mut ngi, &mut dx7);
                    let frees_pool = flag != 0xffffffff && flag & 1 != 0;
                    // Dx7 and the live Ngi32 VB have one reference before Release.
                    assert_eq!(eax, if flag == 0xffffffff { 0 } else { pool });
                    assert!(!ngi.heap.mapped(vb));
                    let mut expected = vec![[8, handle, 0, 0], [2, vb, 0, 0]];
                    if frees_pool {
                        expected.push([2, pool, 0, 0]);
                    }
                    assert_eq!(dx7.release_log[calls..], expected);
                    if frees_pool {
                        assert!(!ngi.heap.mapped(pool));
                    } else {
                        assert_eq!(ngi.heap.blocks[&pool], [0x10064b38, vb, 1500, 0, 0]);
                        delete_block(&mut ngi.heap, &mut dx7, pool, 0x1f2c0);
                    }
                }
                ngi.terrain_buffers.pool_71da4 = 0;
                assert_eq!(ngi.lists.vertex_buffers, 0);
                assert_eq!(ngi.heap.blocks, before);
                assert_eq!(dx7.live_objects(), live);
            }
        }
        assert_eq!(
            ngi.close_primitive_1eaa0(&mut dx7, owner),
            before_owner[&renderer][1]
        );
        delete_block(&mut ngi.heap, &mut dx7, owner, 0x2840a);
        assert_eq!(ngi.heap.blocks, before_owner);
    }

    #[test]
    fn primitive_buffer_owners_match_native_vectors() {
        // s7j5-owners.txt: all 64 BASE lines, including absent tables and each pool mask.
        for base in [1, 7] {
            for with_tables in [false, true] {
                for mask in 0..16u32 {
                    let (mut dx7, mut ngi) = started_textures();
                    prepare_shade_fixture(&mut ngi, &mut dx7);
                    ngi.terrain_get_world_166a0(&mut dx7);
                    let renderer = ngi.world_renderer;
                    let old_refs = ngi.heap.word(renderer + 4, 0);
                    ngi.heap.set_word(renderer + 4, base, 0);
                    let heap_before = ngi.heap.blocks.clone();
                    let live_before = dx7.live_objects();
                    let shade = if with_tables {
                        let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
                        assert_eq!(ngi.heap.word(renderer + 4, 0), base + 39);
                        shade
                    } else {
                        // BASE without configured tables supplies the CShade
                        // renderer field and directly initializes each owner.
                        let shade = shade::get_shade_27720(
                            &mut (&mut ngi, &mut dx7),
                            shade_test_parts,
                            |ctx, this, _| {
                                let (ngi, dx7) = shade_test_parts(ctx);
                                fparkan_terrain::shade_lights::construct_27bf6(
                                    dx7,
                                    &mut ngi.heap,
                                    this,
                                );
                                fparkan_terrain::shade_lights::selection::construct_27c59(
                                    dx7,
                                    &mut ngi.heap,
                                    this,
                                );
                                let renderer = ngi.acquire_terrain_renderer(dx7, 0x27dac)?;
                                ngi.heap.set_word(this + 0xc9c, renderer, 0x27d95);
                                // This fixture builds only the primitive owners.
                                // The destructor must see an absent atlas.
                                ngi.heap.set_word(this + 0xd28, 0, 0);
                                Ok(this)
                            },
                        )
                        .unwrap();
                        assert_eq!(ngi.heap.word(renderer + 4, 0), base + 1);
                        for (i, rva) in [0x27e1e, 0x27e73].into_iter().enumerate() {
                            let owner = new_block(&mut ngi.heap, &mut dx7, 0x24, rva);
                            assert_eq!(ngi.create_primitive_1e8d0(&mut dx7, owner), owner);
                            ngi.terrain_buffers.primitive_buffers[i] = owner;
                            assert_eq!(ngi.heap.word(renderer + 4, 0), base + 2 + i as u32);
                        }
                        shade
                    };
                    let atlas = with_tables.then(|| shade_atlas_blocks(&ngi, shade));
                    let atlas_deletes = if with_tables {
                        shade_atlas_delete_calls(&ngi, shade)
                    } else {
                        Vec::new()
                    };
                    let blocks: Vec<_> = ngi
                        .heap
                        .blocks
                        .keys()
                        .copied()
                        .filter(|address| {
                            !heap_before.contains_key(address)
                                && !atlas.as_ref().is_some_and(|a| a.contains(address))
                        })
                        .collect();
                    let owner_size = if with_tables { 33 } else { 1 };
                    assert_eq!(blocks.len(), owner_size * 2 + 1 + 6);
                    assert_eq!(
                        ngi.heap.blocks.len(),
                        heap_before.len() + blocks.len() + atlas.as_ref().map_or(0, |a| a.len())
                    );
                    assert_eq!(blocks[0], shade);
                    let lights = shade_light_deletes(&ngi, shade, &blocks[1..]);
                    let blocks = &blocks[1 + lights.len()..];
                    let owners = ngi.terrain_buffers.primitive_buffers;
                    assert_eq!(owners, [blocks[0], blocks[owner_size]]);
                    assert!(ngi.terrain_buffers.has_owners());
                    assert_eq!(ngi.terrain_buffers.renderer_71db8, renderer);
                    for (owner, allocated) in
                        owners.into_iter().zip(blocks.chunks_exact(owner_size))
                    {
                        assert_eq!(ngi.heap.word(owner, 0), 0x10064df0);
                        assert_eq!(ngi.heap.word(owner + 4, 0), renderer);
                        assert_eq!(ngi.heap.byte(owner + 0x20, 0), u8::from(with_tables));
                        if with_tables {
                            let world = &allocated[2..6];
                            let scene = [8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 27, 29, 30, 32]
                                .map(|i| allocated[i - 1]);
                            assert_eq!(
                                &ngi.heap.blocks[&owner][4..8],
                                &[4, allocated[1], 14, allocated[6]]
                            );
                            assert_eq!(ngi.heap.blocks[&allocated[1]], world);
                            assert_eq!(ngi.heap.blocks[&allocated[6]], scene);
                            for layer in world.iter().chain(&scene) {
                                assert_eq!(ngi.heap.word(*layer + 0x98, 0), renderer);
                            }
                        }
                    }

                    let mut pool_release = Vec::new();
                    for i in 0..4 {
                        if mask & (1 << i) == 0 {
                            continue;
                        }
                        let pool = match i {
                            0 => ngi.get_pool_1cb00(&mut dx7),
                            1 => ngi.get_pool_1cba0(&mut dx7),
                            2 => ngi.get_pool_1cc40(&mut dx7),
                            3 => {
                                let pool = ngi.create_terrain_pool(
                                    &mut dx7, 0x1cce0, 0x1cd02, 0x10064b38, 0x10064b10, 0x1cd44,
                                    0x2c2, 1500,
                                );
                                ngi.terrain_buffers.pool_71da4 = pool;
                                pool
                            }
                            _ => unreachable!(),
                        };
                        let vb = ngi.heap.word(pool + 4, 0);
                        let handle = ngi.heap.word(vb + VERTEX_BUFFER_D3D, 0);
                        pool_release.extend([[8, handle, 0, 0], [2, vb, 0, 0], [2, pool, 0, 0]]);
                    }
                    assert_eq!(
                        ngi.heap.word(renderer + 4, 0),
                        base + if with_tables { 39 } else { 3 }
                    );

                    // Actual 0x1eaa0 return values, before the owner blocks
                    // are freed by CShade. Pool destruction occurs in the first call.
                    let start = dx7.release_log.len();
                    let first = owners[0];
                    assert_eq!(
                        ngi.close_primitive_1eaa0(&mut dx7, first),
                        base + if with_tables { 20 } else { 2 }
                    );
                    assert_eq!(ngi.heap.byte(first + 0x20, 0), u8::from(with_tables));
                    assert_eq!(ngi.terrain_buffers.pool_71d98, 0);
                    assert_eq!(ngi.terrain_buffers.pool_71d9c, 0);
                    assert_eq!(ngi.terrain_buffers.pool_71da0, 0);
                    assert_eq!(ngi.terrain_buffers.pool_71da4, 0);
                    assert_eq!(ngi.lists.vertex_buffers, 0);
                    delete_block(&mut ngi.heap, &mut dx7, first, 0x2840a);
                    ngi.terrain_buffers.primitive_buffers[0] = 0;
                    let mut expected = if with_tables {
                        terrain_layer_delete_calls(&blocks[..33])
                    } else {
                        Vec::new()
                    };
                    expected.extend(pool_release);
                    expected.push([2, first, 0, 0]);
                    assert_eq!(dx7.release_log[start..], expected);
                    assert_eq!(
                        ngi.heap.blocks.len(),
                        heap_before.len()
                            + owner_size
                            + 1
                            + lights.len()
                            + atlas.as_ref().map_or(0, |a| a.len())
                    );

                    let start = dx7.release_log.len();
                    let second = owners[1];
                    assert_eq!(ngi.close_primitive_1eaa0(&mut dx7, second), base + 1);
                    assert_eq!(ngi.heap.byte(second + 0x20, 0), u8::from(with_tables));
                    delete_block(&mut ngi.heap, &mut dx7, second, 0x2842e);
                    ngi.terrain_buffers.primitive_buffers[1] = 0;
                    let mut expected = if with_tables {
                        terrain_layer_delete_calls(&blocks[33..])
                    } else {
                        Vec::new()
                    };
                    expected.push([2, second, 0, 0]);
                    assert_eq!(dx7.release_log[start..], expected);
                    let start = dx7.release_log.len();
                    release_terrain_shade_for_test(&mut ngi, &mut dx7, shade);
                    let expected: Vec<_> = atlas_deletes
                        .into_iter()
                        .chain(lights)
                        .chain([[2, shade, 0, 0]])
                        .collect();
                    assert_eq!(dx7.release_log[start..], expected);
                    assert_eq!(ngi.heap.word(renderer + 4, 0), base);
                    assert_eq!(ngi.heap.blocks, heap_before);
                    assert_eq!(dx7.live_objects(), live_before);
                    assert_eq!(ngi.terrain_buffers.renderer_71db8, renderer);
                    assert!(!ngi.terrain_buffers.has_owners());
                    ngi.heap.set_word(renderer + 4, old_refs, 0);
                }
            }
        }
    }
}
