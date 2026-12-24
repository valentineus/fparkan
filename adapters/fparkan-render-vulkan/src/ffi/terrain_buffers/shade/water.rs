use super::{Dx7, Ngi};
use fparkan_render::water::legacy_embm_reflection_size;
use fparkan_x87::ngi32::create::{renderer_ref, RENDERER_VTABLE};
use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::ngi32::render::get_info_7fb0;
use fparkan_x87::ngi32::resource::ResourceCom;
use fparkan_x87::ngi32::texture_object::{create_lockable_7e50, release_heap, LOCKABLE_VTABLE};
use fparkan_x87::terrain::waves::{generate_2bf50, select_page};

// The caller's temporary Page, below the camera owners and their matrices.
const PAGE_ADDR: u32 = 0x5ffd_0000;

impl Ngi {
    // Terrain.dll RVA 0x278e0 @0x27f88..0x281c9, the reflection surface and
    // signed Du/Dv texture.
    pub(super) fn construct_water_27f88(&mut self, dx7: &mut Dx7, this: u32) {
        if self.heap.word(this.wrapping_add(0x1668), 0x27f88) == 0
            || self.heap.word(this.wrapping_add(0x166c), 0x27f9b) == 0
        {
            return;
        }
        let before = (self.terrain_view.stack.status, self.terrain_view.stack.tags);
        let r = self.heap.word(this.wrapping_add(0xc9c), 0x27fa7);
        assert_eq!(
            self.heap.word(r, 0x27fb6),
            RENDERER_VTABLE,
            "Terrain.dll RVA 0x27fb6: unknown renderer"
        );
        let (mut width, mut height, mut bpp, mut caps) = (0, 0, 0, 0);
        get_info_7fb0(
            renderer_ref(&self.heap, r),
            r,
            &self.globals,
            &self.heap,
            &self.data.formats,
            &mut self.terrain_view.stack,
            Some(&mut width),
            Some(&mut height),
            Some(&mut bpp),
            Some(&mut caps),
        );
        let side = legacy_embm_reflection_size([width, height]);
        assert!(
            (0..16).all(|i| !self.heap.mapped(PAGE_ADDR + i)),
            "Terrain.dll RVA 0x2801e: Page stack address already mapped"
        );
        self.heap
            .blocks
            .insert(PAGE_ADDR, vec![0x65676150, 1, side << 16, side << 16]);
        let reflection = new_block(&mut self.heap, dx7, 0x10, 0x2801e);
        if reflection != 0 {
            let r = self.heap.word(this.wrapping_add(0xc9c), 0x28039);
            self.heap
                .set_word(reflection.wrapping_add(0xc), side, 0x28049);
            self.heap.set_word(reflection, 0x100650bc, 0x2804c);
            let mut flags = 0x08000000;
            match side {
                0x20 | 0x40 | 0x80 | 0x100 | 0x200 | 0x400 | 0x800 => flags |= side,
                _ => eprintln!("Terrain.dll RVA 0x280bd: Unsupported texture size in CTexture::CTexture(), TERRAIN.DLL"),
            }
            assert_eq!(
                self.heap.word(r, 0x280e4),
                RENDERER_VTABLE,
                "Terrain.dll RVA 0x280e4: unknown renderer"
            );
            let tex = create_lockable_7e50(
                &mut self.lists,
                &mut self.globals,
                &self.data,
                &mut self.heap,
                dx7,
                &mut self.terrain_view.stack,
                r,
                flags,
                PAGE_ADDR,
                0,
            );
            self.heap.set_word(reflection.wrapping_add(4), tex, 0x280f7);
            if tex == 0 {
                eprintln!("Terrain.dll RVA 0x2810b: Unable to create texture in CTexture::CTexture(), TERRAIN.DLL");
            }
        }
        self.heap.blocks.remove(&PAGE_ADDR);
        self.terrain_buffers.reflection_71f88 = reflection;
        assert_ne!(
            reflection, 0,
            "Terrain.dll RVA 0x2811a: null reflection wrapper"
        );
        let tex0 = self.heap.word(reflection.wrapping_add(4), 0x2811a);
        assert_ne!(tex0, 0, "Terrain.dll RVA 0x2811f: null reflection texture");
        assert_eq!(
            self.heap.word(tex0, 0x2811f),
            LOCKABLE_VTABLE,
            "Terrain.dll RVA 0x28126: unknown reflection texture vtable"
        );
        select_page(&mut self.heap, &mut self.terrain_view.stack, tex0, 0);

        assert!(
            (0..16).all(|i| !self.heap.mapped(PAGE_ADDR + i)),
            "Terrain.dll RVA 0x28154: Page stack address already mapped"
        );
        self.heap
            .blocks
            .insert(PAGE_ADDR, vec![0x65676150, 1, 128 << 16, 128 << 16]);
        let waves = new_block(&mut self.heap, dx7, 0x10, 0x28154);
        if waves != 0 {
            let r = self.heap.word(this.wrapping_add(0xc9c), 0x2816b);
            self.heap.set_word(waves.wrapping_add(0xc), 128, 0x28176);
            self.heap.set_word(waves, 0x100650b0, 0x28179);
            assert_eq!(
                self.heap.word(r, 0x2817f),
                RENDERER_VTABLE,
                "Terrain.dll RVA 0x2817f: unknown renderer"
            );
            let tex = create_lockable_7e50(
                &mut self.lists,
                &mut self.globals,
                &self.data,
                &mut self.heap,
                dx7,
                &mut self.terrain_view.stack,
                r,
                0x00800080,
                PAGE_ADDR,
                0,
            );
            self.heap.set_word(waves.wrapping_add(4), tex, 0x2818d);
            if tex == 0 {
                eprintln!("Terrain.dll RVA 0x281a1: Unable to create texture in CTexture::CTexture(), TERRAIN.DLL");
            }
        }
        self.heap.blocks.remove(&PAGE_ADDR);
        self.terrain_buffers.waves_71f84 = waves;
        assert_ne!(waves, 0, "Terrain.dll RVA 0x281b0: null Du/Dv wrapper");
        let tex1 = self.heap.word(waves.wrapping_add(4), 0x281b0);
        assert_ne!(tex1, 0, "Terrain.dll RVA 0x281b5: null Du/Dv texture");
        assert_eq!(
            self.heap.word(tex1, 0x281b5),
            LOCKABLE_VTABLE,
            "Terrain.dll RVA 0x281bc: unknown Du/Dv texture vtable"
        );
        select_page(&mut self.heap, &mut self.terrain_view.stack, tex1, 0);
        assert_eq!(
            self.heap.word(waves, 0x281c5),
            0x100650b0,
            "Terrain.dll RVA 0x281c5: unknown Du/Dv wrapper vtable"
        );
        let amplitude = self.terrain_buffers.settings_72c34[33];
        generate_2bf50(
            &mut self.heap,
            &mut self.globals,
            &self.data.formats,
            &mut self.terrain_view.stack,
            waves,
            amplitude,
            dx7,
            ResourceCom::surface_lock,
            ResourceCom::surface_unlock,
        );
        let surface0 = self.heap.word(tex0.wrapping_add(0x34), 0x281c9);
        let surface1 = self.heap.word(tex1.wrapping_add(0x34), 0x281c9);
        let stack = &self.terrain_view.stack;
        eprintln!(
            "ngi32_coverage terrain_water_new width={width:08x} height={height:08x} side={side:08x} reflection={reflection:08x} waves={waves:08x} tex0={tex0:08x} tex1={tex1:08x} surface0={surface0:08x} surface1={surface1:08x} amplitude={amplitude:08x} before={:04x}/{:04x} sw={:04x} tags={:04x}",
            before.0, before.1, stack.status, stack.tags
        );
    }

    // Terrain.dll RVA 0x28370 @0x283a1..0x283dc.
    pub(super) fn destroy_water_283a1(&mut self, dx7: &mut Dx7, this: u32) {
        if self.heap.word(this.wrapping_add(0x1668), 0x283a1) == 0
            || self.heap.word(this.wrapping_add(0x166c), 0x283b3) == 0
        {
            return;
        }
        let reflection = self.terrain_buffers.reflection_71f88;
        let waves = self.terrain_buffers.waves_71f84;
        if reflection != 0 {
            assert_eq!(
                self.heap.word(reflection, 0x283c7),
                0x100650bc,
                "Terrain.dll RVA 0x283cb: unknown reflection wrapper vtable"
            );
            self.delete_reflection_2c050(dx7, reflection, 1);
        }
        if waves != 0 {
            assert_eq!(
                self.heap.word(waves, 0x283d7),
                0x100650b0,
                "Terrain.dll RVA 0x283db: unknown Du/Dv wrapper vtable"
            );
            self.delete_waves_2c080(dx7, waves, 1);
        }
        let stack = &self.terrain_view.stack;
        eprintln!("ngi32_coverage terrain_water_close reflection={reflection:08x} waves={waves:08x} head={:08x} sw={:04x} tags={:04x}", self.lists.textures, stack.status, stack.tags);
    }

    // Terrain.dll RVA 0x2c050, reflection wrapper deleting destructor.
    fn delete_reflection_2c050(&mut self, dx7: &mut Dx7, this: u32, flags: u32) -> u32 {
        let tex = self.heap.word(this.wrapping_add(4), 0x2c053);
        self.heap.set_word(this, 0x100650bc, 0x2c056);
        assert_eq!(
            self.heap.word(tex, 0x2c05c),
            LOCKABLE_VTABLE,
            "Terrain.dll RVA 0x2c05e: unknown texture vtable"
        );
        release_heap(&mut self.lists, &mut self.heap, dx7, tex);
        if flags & 1 != 0 {
            delete_block(&mut self.heap, dx7, this, 0x2c069);
        }
        this
    }

    // Terrain.dll RVA 0x2c080, Du/Dv wrapper deleting destructor.
    fn delete_waves_2c080(&mut self, dx7: &mut Dx7, this: u32, flags: u32) -> u32 {
        let tex = self.heap.word(this.wrapping_add(4), 0x2c083);
        self.heap.set_word(this, 0x100650b0, 0x2c086);
        assert_eq!(
            self.heap.word(tex, 0x2c08c),
            LOCKABLE_VTABLE,
            "Terrain.dll RVA 0x2c08e: unknown texture vtable"
        );
        release_heap(&mut self.lists, &mut self.heap, dx7, tex);
        if flags & 1 != 0 {
            delete_block(&mut self.heap, dx7, this, 0x2c099);
        }
        this
    }
}

#[cfg(test)]
mod tests;
