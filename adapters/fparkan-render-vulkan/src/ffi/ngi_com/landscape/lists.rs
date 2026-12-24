use fparkan_binary::crt::vector_constructor_iterator;
use fparkan_x87::ngi32::driver::{delete_block, new_block};

use super::{Dx7, Ngi};
use crate::ffi::terrain_buffers::primitive_layer::layer_desc_d770;

impl Ngi {
    /// Terrain.dll RVA 0xe8a0 @0xe8e7..0xeacd, initialize the six landscape lists.
    pub(super) fn init_landscape_lists_e8e7(&mut self, dx7: &mut Dx7, base: u32) {
        for (offset, word, rva) in [
            (0x134, 0x100645b0, 0xe8e7),
            (0x138, 0x10064570, 0xe8f1),
            (0x13c, 0x1006453c, 0xe8fb),
            (0x140, 0x100644e8, 0xe907),
            (0x144, 0x100644d8, 0xe916),
            (0x1e8, 0, 0xe927),
            (0x1ec, 0xfffffffe, 0xe92d),
        ] {
            self.heap.set_word(base.wrapping_add(offset), word, rva);
        }
        for i in 0..3u32 {
            let slot = base.wrapping_add(0x214).wrapping_add(i.wrapping_mul(0x14));
            self.heap.set_word(slot, 0, 0xe941);
            self.heap.set_word(slot.wrapping_add(4), 0xfffffffe, 0xe943);
            self.heap.set_word(slot.wrapping_add(8), u32::MAX, 0xe946);
            self.heap.set_word(slot.wrapping_add(0xc), u32::MAX, 0xe949);
            self.heap
                .set_word(slot.wrapping_add(0x10), u32::MAX, 0xe94c);
        }
        let list = new_block(&mut self.heap, dx7, 0x1f40, 0xe95a);
        self.heap.set_word(base.wrapping_add(0x278), list, 0xe962);
        self.heap.set_word(base.wrapping_add(0x280), 1000, 0xe968);
        self.heap.set_word(base.wrapping_add(0x27c), 0, 0xe972);

        for i in 0..100u32 {
            let row = base.wrapping_add(0x2fc).wrapping_add(i.wrapping_mul(0xd4));
            vector_constructor_iterator(row, 12, 8, layer_desc_d770);
        }

        for (offset, bytes, call_rva, cap, ptr_rva, cap_rva, count_rva) in [
            (0x7b74, 0x190, 0xe9b4, 0x64, 0xe9bb, 0xe9c1, 0xe9c7),
            (0x7c00, 0xfa0, 0xe9da, 0x3e8, 0xe9df, 0xe9e5, 0xe9ef),
            (0x7c0c, 0x190, 0xea02, 0x64, 0xea07, 0xea0d, 0xea13),
            (0x7c2c, 0x190, 0xea26, 0x64, 0xea2b, 0xea31, 0xea37),
            (0x7c84, 0xa0, 0xea4a, 0x28, 0xea4f, 0xea55, 0xea5f),
        ] {
            let field = base.wrapping_add(offset);
            let ptr = new_block(&mut self.heap, dx7, bytes, call_rva);
            self.heap.set_word(field, ptr, ptr_rva);
            self.heap.set_word(field.wrapping_add(8), cap, cap_rva);
            self.heap.set_word(field.wrapping_add(4), 0, count_rva);
        }

        for (offset, word, rva) in [
            (0x7c98, 1, 0xea65),
            (0x7c9c, 0, 0xea6f),
            (0x7ca0, 0, 0xea75),
            (0x7ca8, 0, 0xea7b),
            (0x7cac, 0, 0xea81),
            (0x7cb8, 0, 0xea87),
            (0x7cb4, 0, 0xea8d),
            (0x7cb0, 0, 0xea93),
            (0x7cc4, 0, 0xea99),
            (0x7cc0, 0, 0xea9f),
            (0x7cbc, 0, 0xeaa5),
            (0x7cc8, 0xbf800000, 0xeaab),
            (0x7ccc, 0, 0xeab5),
            (0x7cd0, 0, 0xeabb),
            (0x7cd4, 0, 0xeac1),
            (0x7cd8, 0, 0xeac7),
        ] {
            self.heap.set_word(base.wrapping_add(offset), word, rva);
        }
    }

    /// Terrain.dll RVA 0xfff0 @0x101e3..0x10255, free the six landscape lists.
    pub(super) fn destroy_landscape_lists_101e3(&mut self, dx7: &mut Dx7, scene: u32) {
        for (offset, read, delete) in [
            (0x7c80, 0x101e3, 0x101ee),
            (0x7c28, 0x101f6, 0x10201),
            (0x7c08, 0x10209, 0x10214),
            (0x7bfc, 0x1021c, 0x10227),
            (0x7b70, 0x1022f, 0x1023a),
            (0x274, 0x10242, 0x1024d),
        ] {
            let pointer = self.heap.word(scene.wrapping_add(offset), read);
            if pointer != 0 {
                delete_block(&mut self.heap, dx7, pointer, delete);
            }
        }
    }
}

#[cfg(test)]
mod tests;
