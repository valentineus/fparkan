//! Terrain's primitive-layer factory and deleting destructors in the Ngi32 heap.

use fparkan_terrain::packet_queue::init_1f8b0;
use fparkan_x87::ngi32::create::{RENDERER_BYTES, RENDERER_VTABLE};
use fparkan_x87::ngi32::driver::{delete_block, new_block};

use super::super::dx7::Dx7;
use super::super::ngi_com::Ngi;
use super::super::ngi_startup::get_3d_render;

// Terrain.dll RVA 0xd770, the descriptor prefix constructor.
pub(in crate::ffi) fn layer_desc_d770(this: u32) -> u32 {
    this
}

impl Ngi {
    // Terrain.dll RVA 0x1dfe0, CreatePrimLayer.
    pub(in crate::ffi) fn create_layer_1dfe0(
        &mut self,
        dx7: &mut Dx7,
        params: &[u32; 6],
        stack_0f: u8,
        report: impl FnOnce(u32, u32, u32),
    ) -> u32 {
        match params[0] {
            0 => {
                let this = new_block(&mut self.heap, dx7, 0xc8, 0x1e185);
                if this == 0 {
                    return 0;
                }
                let words = self
                    .heap
                    .blocks
                    .get_mut(&this)
                    .expect("Terrain.dll RVA 0x1e180: missing allocated layer");
                words[0] = 0x10064dc4;
                words[1..7].copy_from_slice(params);
                layer_desc_d770(this.wrapping_add(0x1c));
                let renderer = get_3d_render(&mut self.heap, &mut self.drivers);
                let words = self
                    .heap
                    .blocks
                    .get_mut(&this)
                    .expect("Terrain.dll RVA 0x1e1b9: missing allocated layer");
                words[0x98 / 4] = renderer;
                words[0x1c / 4] = 100;
                self.heap
                    .set_byte(this.wrapping_add(0xb8), stack_0f, 0x1e180);
                let words = self
                    .heap
                    .blocks
                    .get_mut(&this)
                    .expect("Terrain.dll RVA 0x1e180: missing allocated layer");
                words[0xbc / 4..=0xc4 / 4].fill(0);
                words[0] = 0x10064cd4;
                this
            }
            1 => {
                let this = new_block(&mut self.heap, dx7, 0xd0, 0x1e089);
                if this == 0 {
                    return 0;
                }
                let words = self
                    .heap
                    .blocks
                    .get_mut(&this)
                    .expect("Terrain.dll RVA 0x1e084: missing allocated layer");
                words[0] = 0x10064dc4;
                words[1..7].copy_from_slice(params);
                layer_desc_d770(this.wrapping_add(0x1c));
                let renderer = get_3d_render(&mut self.heap, &mut self.drivers);
                let words = self
                    .heap
                    .blocks
                    .get_mut(&this)
                    .expect("Terrain.dll RVA 0x1e0c1: missing allocated layer");
                words[0x98 / 4] = renderer;
                words[0] = 0x10064d94;
                words[0x1c / 4] = 100;
                self.init_sorted_layer_1f8b0(dx7, this.wrapping_add(0xb8));
                self.heap.set_word(this, 0x10064d34, 0x1e084);
                this
            }
            3 => {
                let this = new_block(&mut self.heap, dx7, 0xd0, 0x1e107);
                if this == 0 {
                    return 0;
                }
                let words = self
                    .heap
                    .blocks
                    .get_mut(&this)
                    .expect("Terrain.dll RVA 0x1e102: missing allocated layer");
                words[0] = 0x10064dc4;
                words[1..7].copy_from_slice(params);
                layer_desc_d770(this.wrapping_add(0x1c));
                let renderer = get_3d_render(&mut self.heap, &mut self.drivers);
                let words = self
                    .heap
                    .blocks
                    .get_mut(&this)
                    .expect("Terrain.dll RVA 0x1e13f: missing allocated layer");
                words[0x98 / 4] = renderer;
                words[0] = 0x10064d94;
                words[0x1c / 4] = 100;
                self.init_sorted_layer_1f8b0(dx7, this.wrapping_add(0xb8));
                self.heap.set_word(this, 0x10064d04, 0x1e102);
                this
            }
            2 => {
                let this = new_block(&mut self.heap, dx7, 0xc4, 0x1e014);
                if this == 0 {
                    return 0;
                }
                let words = self
                    .heap
                    .blocks
                    .get_mut(&this)
                    .expect("Terrain.dll RVA 0x1e00f: missing allocated layer");
                words[0] = 0x10064dc4;
                words[1..7].copy_from_slice(params);
                let renderer = get_3d_render(&mut self.heap, &mut self.drivers);
                let words = self
                    .heap
                    .blocks
                    .get_mut(&this)
                    .expect("Terrain.dll RVA 0x1e042: missing allocated layer");
                words[0x98 / 4] = renderer;
                words[0] = 0x10064d94;
                words[0x1c / 4] = 100;
                self.init_layer_array_1f880(dx7, this.wrapping_add(0xb8));
                self.heap.set_word(this, 0x10064d64, 0x1e00f);
                this
            }
            5 => {
                let this = new_block(&mut self.heap, dx7, 0xc4, 0x1e211);
                if this == 0 {
                    return 0;
                }
                let this = self.init_layer_1e2a0(this, params);
                self.init_layer_array_1f880(dx7, this.wrapping_add(0xb8));
                self.heap.set_word(this, 0x10064ca4, 0x1e20c);
                this
            }
            _ => {
                report(0x1006a3fc, 0x1006bac0, 0x1006bad4);
                0
            }
        }
    }

    // Terrain.dll RVA 0x1e2a0, base layer constructor used by type 5.
    fn init_layer_1e2a0(&mut self, this: u32, params: &[u32; 6]) -> u32 {
        let words = self
            .heap
            .blocks
            .get_mut(&this)
            .expect("Terrain.dll RVA 0x1e2a0: missing allocated layer");
        words[0] = 0x10064dc4;
        words[1..7].copy_from_slice(params);
        let renderer = get_3d_render(&mut self.heap, &mut self.drivers);
        let words = self
            .heap
            .blocks
            .get_mut(&this)
            .expect("Terrain.dll RVA 0x1e2b9: missing allocated layer");
        words[0x98 / 4] = renderer;
        words[0] = 0x10064d94;
        words[0x1c / 4] = 100;
        this
    }

    // Terrain.dll RVA 0x1f880, pointer array initialization.
    pub(in crate::ffi) fn init_layer_array_1f880(&mut self, dx7: &mut Dx7, this: u32) -> u32 {
        let ptr = new_block(&mut self.heap, dx7, 0x190, 0x1f888);
        self.heap.set_word(this, ptr, 0x1f880);
        self.heap.set_word(this.wrapping_add(8), 100, 0x1f880);
        self.heap.set_word(this.wrapping_add(4), 0, 0x1f880);
        this
    }

    // Terrain.dll RVA 0x1f8b0, sorted pair array initialization.
    fn init_sorted_layer_1f8b0(&mut self, dx7: &mut Dx7, this: u32) -> u32 {
        let (ptr, count, capacity) =
            init_1f8b0(|size| new_block(&mut self.heap, dx7, size, 0x1f8b8));
        self.heap.set_word(this, ptr, 0x1f8b0);
        self.heap.set_word(this.wrapping_add(8), capacity, 0x1f8b0);
        self.heap.set_word(this.wrapping_add(4), count, 0x1f8b0);
        this
    }

    // Terrain.dll RVA 0x1e7f0, layer deletion via vtable slot +0x2c.
    pub(in crate::ffi) fn delete_layer_1e7f0(&mut self, dx7: &mut Dx7, this: u32, eax: u32) -> u32 {
        if this == 0 {
            return eax;
        }
        match self.heap.word(this, 0x1e7f4) {
            0x10064cd4 => self.delete_type0_layer_1e800(dx7, this, 1),
            0x10064d34 | 0x10064d04 => self.delete_sorted_layer_1e520(dx7, this, 1),
            0x10064d64 | 0x10064ca4 => self.delete_array_layer_1e480(dx7, this, 1),
            vtable => panic!("Terrain.dll RVA 0x1e7f8: invalid layer vtable {vtable:#x}"),
        }
    }

    // Terrain.dll RVA 0x1e800, type 0 scalar deleting destructor.
    fn delete_type0_layer_1e800(&mut self, dx7: &mut Dx7, this: u32, flag: u32) -> u32 {
        self.destroy_type0_layer_1e820(dx7, this);
        if flag & 1 != 0 {
            delete_block(&mut self.heap, dx7, this, 0x1e810);
        }
        this
    }

    // Terrain.dll RVA 0x1e820, type 0 destructor body.
    fn destroy_type0_layer_1e820(&mut self, dx7: &mut Dx7, this: u32) -> u32 {
        self.heap.set_word(this, 0x10064cd4, 0x1e820);
        let buffer = self.heap.word(this.wrapping_add(0xbc), 0x1e835);
        delete_block(&mut self.heap, dx7, buffer, 0x1e835);
        self.heap.set_word(this.wrapping_add(0xbc), 0, 0x1e820);
        self.heap.set_word(this.wrapping_add(0xc0), 0, 0x1e820);
        self.heap.set_word(this.wrapping_add(0xc4), 0, 0x1e820);
        let renderer = self.heap.word(this.wrapping_add(0x98), 0x1e851);
        self.heap.set_word(this, 0x10064d94, 0x1e820);
        assert!(
            self.heap
                .blocks
                .get(&renderer)
                .is_some_and(|words| words.len() == RENDERER_BYTES as usize / 4
                    && words[0] == RENDERER_VTABLE),
            "Terrain.dll RVA 0x1e85d: invalid renderer {renderer:#x}"
        );
        self.release_terrain_renderer(dx7, renderer)
    }

    // Terrain.dll RVA 0x1e520, types 1 and 3 scalar deleting destructor.
    fn delete_sorted_layer_1e520(&mut self, dx7: &mut Dx7, this: u32, flag: u32) -> u32 {
        self.destroy_sorted_layer_1e540(dx7, this);
        if flag & 1 != 0 {
            delete_block(&mut self.heap, dx7, this, 0x1e530);
        }
        this
    }

    // Terrain.dll RVA 0x1e540, sorted layer destructor body.
    fn destroy_sorted_layer_1e540(&mut self, dx7: &mut Dx7, this: u32) -> u32 {
        self.heap.set_word(this, 0x10064d34, 0x1e540);
        let buffer = self.heap.word(this.wrapping_add(0xb8), 0x1e554);
        if buffer != 0 {
            delete_block(&mut self.heap, dx7, buffer, 0x1e554);
        }
        let renderer = self.heap.word(this.wrapping_add(0x98), 0x1e55c);
        self.heap.set_word(this, 0x10064d94, 0x1e540);
        assert!(
            self.heap
                .blocks
                .get(&renderer)
                .is_some_and(|words| words.len() == RENDERER_BYTES as usize / 4
                    && words[0] == RENDERER_VTABLE),
            "Terrain.dll RVA 0x1e569: invalid renderer {renderer:#x}"
        );
        self.release_terrain_renderer(dx7, renderer)
    }

    // Terrain.dll RVA 0x1e480, types 2 and 5 scalar deleting destructor.
    fn delete_array_layer_1e480(&mut self, dx7: &mut Dx7, this: u32, flag: u32) -> u32 {
        self.destroy_array_layer_1e8a0(dx7, this);
        if flag & 1 != 0 {
            delete_block(&mut self.heap, dx7, this, 0x1e490);
        }
        this
    }

    // Terrain.dll RVA 0x1e8a0, pointer array layer destructor body.
    fn destroy_array_layer_1e8a0(&mut self, dx7: &mut Dx7, this: u32) -> u32 {
        self.heap.set_word(this, 0x10064d64, 0x1e8a0);
        let buffer = self.heap.word(this.wrapping_add(0xb8), 0x1e8b4);
        if buffer != 0 {
            delete_block(&mut self.heap, dx7, buffer, 0x1e8b4);
        }
        let renderer = self.heap.word(this.wrapping_add(0x98), 0x1e8bc);
        self.heap.set_word(this, 0x10064d94, 0x1e8a0);
        assert!(
            self.heap
                .blocks
                .get(&renderer)
                .is_some_and(|words| words.len() == RENDERER_BYTES as usize / 4
                    && words[0] == RENDERER_VTABLE),
            "Terrain.dll RVA 0x1e8c9: invalid renderer {renderer:#x}"
        );
        self.release_terrain_renderer(dx7, renderer)
    }
}

#[cfg(test)]
mod tests;
