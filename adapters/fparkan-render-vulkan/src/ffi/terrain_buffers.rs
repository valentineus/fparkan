//! Terrain's renderer references and the three observed lazy pools.
//! The scene caller currently reaches only the CreateVertexBuffer projection
//! of Terrain's primitive-buffer calls.

use fparkan_x87::ngi32::create::{release_7d80, RENDERER_VTABLE};
use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::ngi32::vertex_buffer::{
    create_vertex_buffer_7c00, release_11550, VERTEX_BUFFER_CAPS, VERTEX_BUFFER_D3D,
    VERTEX_BUFFER_FVF, VERTEX_BUFFER_NEXT, VERTEX_BUFFER_VTABLE,
};

use super::dx7::Dx7;
use super::ngi_com::Ngi;
use super::ngi_startup::get_3d_render;

#[derive(Default)]
pub(super) struct TerrainBuffers {
    pub(super) shade_renderer: u32,
    pub(super) primitive_renderers: [u32; 2],
    pub(super) pool_71da0: u32,
    pub(super) pool_71d98: u32,
    pub(super) pool_71d9c: u32,
}

impl TerrainBuffers {
    pub(super) fn has_owners(&self) -> bool {
        self.shade_renderer != 0 && self.primitive_renderers.iter().all(|&r| r != 0)
    }
}

impl Ngi {
    // Terrain.dll RVA 0x278e0 @0x27d8e: CShade+0xc9c owns niGet3DRender.
    pub(super) fn acquire_shade_renderer(&mut self, dx7: &mut Dx7) -> Result<(), String> {
        assert_eq!(
            self.terrain_buffers.shade_renderer, 0,
            "Terrain.dll RVA 0x27d8e: CShade already holds a renderer"
        );
        self.terrain_buffers.shade_renderer = self.acquire_terrain_renderer(dx7, 0x27dac)?;
        Ok(())
    }

    // Terrain.dll RVA 0x1e8d0 @0x1e8db: each CPrimBuffer+4 owns
    // niGet3DRender. The last pointer is also .data 0x71db8.
    pub(super) fn acquire_primitive_renderers(&mut self, dx7: &mut Dx7) -> Result<(), String> {
        assert_eq!(
            self.terrain_buffers.primitive_renderers, [0; 2],
            "Terrain.dll RVA 0x1e8db: CPrimBuffers already hold renderers"
        );
        for i in 0..2 {
            match self.acquire_terrain_renderer(dx7, 0x1e8f6) {
                Ok(renderer) => self.terrain_buffers.primitive_renderers[i] = renderer,
                Err(error) => {
                    self.close_terrain_buffers(dx7);
                    return Err(error);
                }
            }
        }
        Ok(())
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
        let renderer = self.terrain_buffers.primitive_renderers[1];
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

    // Terrain.dll RVA 0x28370, calls at 0x28404, 0x28428 and 0x2844c.
    // Both CPrimBuffers visit the same pool globals before releasing their
    // own renderer references. CShade releases its renderer last.
    pub(super) fn close_terrain_buffers(&mut self, dx7: &mut Dx7) {
        if self.terrain_buffers.shade_renderer == 0
            && self.terrain_buffers.primitive_renderers == [0; 2]
        {
            return;
        }
        for i in 0..2 {
            if self.terrain_buffers.primitive_renderers[i] != 0 {
                self.close_primitive_1eaa0(dx7, i);
            }
        }
        let renderer = self.terrain_buffers.shade_renderer;
        if renderer != 0 {
            let refs = self.release_terrain_renderer(dx7, renderer);
            self.terrain_buffers.shade_renderer = 0;
            eprintln!(
                "ngi32_coverage terrain_vb_close head=0x{:08x} renderer_refs={refs}",
                self.lists.vertex_buffers
            );
        }
    }

    // Terrain.dll RVA 0x1eaa0: delete lazy pools in order, clear their
    // globals and release CPrimBuffer+4 at 0x1eb68.
    fn close_primitive_1eaa0(&mut self, dx7: &mut Dx7, owner: usize) {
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
        let renderer = self.terrain_buffers.primitive_renderers[owner];
        self.release_terrain_renderer(dx7, renderer);
        self.terrain_buffers.primitive_renderers[owner] = 0;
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
            dx7,
            renderer,
        )
    }
}
