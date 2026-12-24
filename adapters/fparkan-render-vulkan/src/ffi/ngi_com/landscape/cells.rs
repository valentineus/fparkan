use fparkan_binary::crt::{eh_vector_constructor_iterator, eh_vector_destructor_iterator};
use fparkan_x87::ngi32::driver::{delete_block, new_block};

use super::{Dx7, Ngi};

impl Ngi {
    // Terrain.dll RVA 0x164b0, initialize a cell's pair array.
    fn init_cell_pairs_164b0(&mut self, dx7: &mut Dx7, this: u32) -> u32 {
        let ptr = new_block(&mut self.heap, dx7, 0x28, 0x164b5);
        self.heap.set_word(this, ptr, 0x164bd);
        self.heap.set_word(this.wrapping_add(8), 5, 0x164bf);
        self.heap.set_word(this.wrapping_add(4), 0, 0x164c6);
        this
    }

    // Terrain.dll RVA 0x164e0, initialize a cell's pointer array.
    fn init_cell_pointers_164e0(&mut self, dx7: &mut Dx7, this: u32) -> u32 {
        let ptr = new_block(&mut self.heap, dx7, 0x14, 0x164e5);
        self.heap.set_word(this, ptr, 0x164ed);
        self.heap.set_word(this.wrapping_add(8), 5, 0x164ef);
        self.heap.set_word(this.wrapping_add(4), 0, 0x164f6);
        this
    }

    // Terrain.dll RVA 0x2cc90, release a cell's list allocation.
    fn destroy_cell_list_2cc90(&mut self, dx7: &mut Dx7, this: u32) -> u32 {
        let ptr = self.heap.word(this, 0x2cc90);
        if ptr == 0 {
            return 0;
        }
        delete_block(&mut self.heap, dx7, ptr, 0x2cc97);
        1
    }

    // Terrain.dll RVA 0xe8a0 @0xfb00..0xfbfe, construct the three cell arrays.
    pub(super) fn init_cells_fb00(&mut self, dx7: &mut Dx7, base: u32) {
        let mut grid = self.heap.word(base.wrapping_add(0x7b60), 0xfb00);
        for (field, count_load, alloc, store_count, next_grid, store_ptr, construct) in [
            (
                0x7b64,
                0xfb06,
                0xfb14,
                0xfb3f,
                Some(0xfb4a),
                0xfb50,
                Self::init_cell_pairs_164b0 as fn(&mut Self, &mut Dx7, u32) -> u32,
            ),
            (
                0x7b70,
                0xfb5e,
                0xfb6c,
                0xfb95,
                Some(0xfba0),
                0xfba6,
                Self::init_layer_array_1f880,
            ),
            (
                0x7b68,
                0xfbb4,
                0xfbc2,
                0xfbeb,
                None,
                0xfbf8,
                Self::init_cell_pointers_164e0,
            ),
        ] {
            let count = self.heap.word(grid.wrapping_add(0x24), count_load);
            let bytes = count.wrapping_mul(12).wrapping_add(4);
            let header = new_block(&mut self.heap, dx7, bytes, alloc);
            let ptr = if header == 0 {
                0
            } else {
                self.heap.set_word(header, count, store_count);
                let ptr = header.wrapping_add(4);
                eh_vector_constructor_iterator(
                    ptr,
                    12,
                    count,
                    &mut (&mut *self, &mut *dx7),
                    |(ngi, dx7), cell| {
                        construct(ngi, dx7, cell);
                    },
                    |(ngi, dx7), cell| {
                        ngi.destroy_cell_list_2cc90(dx7, cell);
                    },
                );
                ptr
            };
            if let Some(rva) = next_grid {
                grid = self.heap.word(base.wrapping_add(0x7b60), rva);
            }
            self.heap.set_word(base.wrapping_add(field), ptr, store_ptr);
        }
    }

    // Terrain.dll RVA 0xfff0 @0x1011a..0x1018f, destroy the three cell arrays.
    pub(super) fn destroy_cells_1011a(&mut self, dx7: &mut Dx7, scene: u32) {
        for (field, load_ptr, load_count, delete) in [
            (0x7b60, 0x1011a, 0x10124, 0x10139),
            (0x7b64, 0x10141, 0x1014b, 0x10160),
            (0x7b6c, 0x10168, 0x10172, 0x10187),
        ] {
            let ptr = self.heap.word(scene.wrapping_add(field), load_ptr);
            if ptr != 0 {
                let header = ptr.wrapping_sub(4);
                let count = self.heap.word(header, load_count);
                eh_vector_destructor_iterator(
                    ptr,
                    12,
                    count,
                    &mut (&mut *self, &mut *dx7),
                    |(ngi, dx7), cell| {
                        ngi.destroy_cell_list_2cc90(dx7, cell);
                    },
                );
                delete_block(&mut self.heap, dx7, header, delete);
            }
        }
    }
}

#[cfg(test)]
mod tests;
