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

    // Terrain.dll RVA 0xe8a0 @0xfc73..0xfdb1, the plane and static face
    // backing consumed by the landscape's collision-face queries.
    pub(super) fn init_collision_faces_fc73(&mut self, dx7: &mut Dx7, base: u32) {
        self.heap
            .set_word(base.wrapping_add(0x170), base.wrapping_add(0x7c48), 0xfc8b);

        let pointers = base.wrapping_add(0x278);
        let count_slot = base.wrapping_add(0x27c);
        let capacity_slot = base.wrapping_add(0x280);
        let source_count = base.wrapping_add(0x28c);
        let source_faces = base.wrapping_add(0x2f4);
        let mut table = self.heap.word(pointers, 0xfcd1);
        let added = self.heap.word(source_count, 0xfcd7);
        if table == 0 {
            table = new_block(&mut self.heap, dx7, 0x1f40, 0xfcf2);
            self.heap.set_word(pointers, table, 0xfcfa);
        }
        let count = self.heap.word(count_slot, 0xfd00).wrapping_add(added);
        let capacity = self.heap.word(capacity_slot, 0xfd09);
        if (count as i32) > (capacity as i32) {
            let size = count.wrapping_mul(8).wrapping_add(0x320);
            let replacement = new_block(&mut self.heap, dx7, size, 0xfd1b);
            for offset in (0..capacity.wrapping_mul(8)).step_by(4) {
                let value = self.heap.word(table.wrapping_add(offset), 0xfd3a);
                let address = replacement.wrapping_add(offset);
                assert!(
                    self.heap.try_store_u32(address, value).is_ok(),
                    "Terrain.dll RVA 0xfd3a: invalid collision face destination {address:#x}"
                );
            }
            delete_block(&mut self.heap, dx7, table, 0xfd4a);
            self.heap.set_word(pointers, replacement, 0xfd62);
            self.heap
                .set_word(capacity_slot, count.wrapping_add(0x64), 0xfd6b);
        }
        self.heap.set_word(count_slot, count, 0xfd71);

        let mut index = 0u32;
        let mut faces = self.heap.word(source_count, 0xfd77);
        while index < faces {
            let source = self.heap.word(source_faces, 0xfd85);
            let face = source.wrapping_add(index.wrapping_mul(0x1c));
            let table = self.heap.word(pointers, 0xfd8f);
            let entry = table.wrapping_add(index.wrapping_mul(8));
            assert!(
                self.heap.try_store_u32(entry, face).is_ok(),
                "Terrain.dll RVA 0xfd98: invalid collision face destination {entry:#x}"
            );
            let table = self.heap.word(pointers, 0xfd9b);
            let group = table.wrapping_add(index.wrapping_mul(8)).wrapping_add(4);
            self.heap.set_byte(group, 0, 0xfda1);
            faces = self.heap.word(source_count, 0xfda6);
            index = index.wrapping_add(1);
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
