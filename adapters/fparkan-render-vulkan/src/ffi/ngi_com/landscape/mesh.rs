use fparkan_x87::ngi32::driver::{delete_block, new_block};
use fparkan_x87::ngi32::resfile::{
    data_11f80, directory_df80, find_type_11f20, open_res_file_11a70, LIBRARY_VTABLE,
};

use super::{Dx7, Ngi};

/// Terrain.dll RVA 0xd780, write the three raw coordinates to a point.
fn point_d780(dst: &mut [u8; 12], x: u32, y: u32, z: u32) -> &mut [u8; 12] {
    dst[0..4].copy_from_slice(&x.to_le_bytes());
    dst[4..8].copy_from_slice(&y.to_le_bytes());
    dst[8..12].copy_from_slice(&z.to_le_bytes());
    dst
}

impl Ngi {
    /// Terrain.dll RVA 0xe8a0 @0xee54..0xf346, load the mesh, grid and water level.
    pub(super) fn load_mesh_ee54(&mut self, dx7: &mut Dx7, base: u32, names: [u32; 4]) -> u32 {
        let library = open_res_file_11a70(&mut self.res_files, &mut self.heap, dx7, names[0]);
        self.heap
            .set_word(base.wrapping_add(0x7c28), library, 0xee60);
        assert_ne!(
            library, 0,
            "Terrain.dll RVA 0xee77: 0x4fe60 could not open landscape mesh"
        );
        assert_eq!(
            self.heap.word(library, 0xee83),
            LIBRARY_VTABLE,
            "Terrain.dll RVA 0xee83: invalid mesh library vtable"
        );
        let directory = directory_df80(&self.heap, library);
        self.heap.set_word(base.wrapping_add(0x284), 1, 0xee8c);

        let find = |ngi: &mut Ngi, kind, rva| {
            let index = find_type_11f20(&mut ngi.documents, &ngi.heap, library, kind);
            assert_ne!(
                index,
                u32::MAX,
                "Terrain.dll RVA {rva:#x}: 0x4fe60 missing mesh type {kind:#x}"
            );
            index
        };
        let data = |ngi: &mut Ngi, index, touch| {
            data_11f80(&mut ngi.documents, &ngi.heap, library, index, touch)
        };

        let index = find(self, 3, 0xeeba);
        let attr = self.heap.word(
            directory
                .wrapping_add(index.wrapping_mul(0x40))
                .wrapping_add(4),
            0xeecb,
        );
        self.heap.set_word(base.wrapping_add(0x288), attr, 0xeecf);
        let vertices = data(self, index, 1);
        self.heap
            .set_word(base.wrapping_add(0x294), vertices, 0xeee1);
        self.heap.set_word(base.wrapping_add(0x298), 0xc, 0xeee7);

        let index = find(self, 4, 0xef19);
        let payload = data(self, index, 1);
        self.heap
            .set_word(base.wrapping_add(0x29c), payload, 0xef2d);
        self.heap.set_word(base.wrapping_add(0x2a0), 4, 0xef33);
        let index = find(self, 5, 0xef5d);
        let payload = data(self, index, 1);
        self.heap
            .set_word(base.wrapping_add(0x2b4), payload, 0xef71);
        self.heap.set_word(base.wrapping_add(0x2b8), 4, 0xef77);
        self.heap.set_word(base.wrapping_add(0x2bc), 0, 0xef7d);

        let index = find(self, 0x12, 0xefab);
        let payload = data(self, index, 1);
        self.heap
            .set_word(base.wrapping_add(0x2bc), payload, 0xefbf);
        self.heap.set_word(base.wrapping_add(0x2c0), 4, 0xefc5);
        let index = find_type_11f20(&mut self.documents, &self.heap, library, 0xe);
        if index == u32::MAX {
            self.heap.set_word(base.wrapping_add(0x2ec), 0, 0xefe0);
        } else {
            let payload = data(self, index, 1);
            self.heap
                .set_word(base.wrapping_add(0x2ec), payload, 0xeff7);
            self.heap.set_word(base.wrapping_add(0x2f0), 4, 0xeffd);
        }
        self.heap.set_word(base.wrapping_add(0x2a4), 0, 0xf005);
        self.heap.set_word(base.wrapping_add(0x2ac), 0, 0xf00b);

        let index = find(self, 0x15, 0xf035);
        let attr = self.heap.word(
            directory
                .wrapping_add(index.wrapping_mul(0x40))
                .wrapping_add(4),
            0xf046,
        );
        self.heap.set_word(base.wrapping_add(0x28c), attr, 0xf04a);
        let payload = data(self, index, 1);
        self.heap
            .set_word(base.wrapping_add(0x2f4), payload, 0xf05c);
        let index = find(self, 2, 0xf086);
        let view = data(self, index, 0);
        self.heap.set_word(base.wrapping_add(0x14c), view, 0xf09c);

        let grid = new_block(&mut self.heap, dx7, 0x28, 0xf0a2);
        self.heap.set_word(base.wrapping_add(0x7b60), grid, 0xf0a7);
        for word in 0..24u32 {
            let offset = word.wrapping_mul(4);
            let value = self.heap.word(view.wrapping_add(offset), 0xf0be);
            self.heap.set_word(
                base.wrapping_add(0x7b80).wrapping_add(offset),
                value,
                0xf0be,
            );
        }
        let first = self.heap.word(view, 0xf0cf);
        let address = grid.wrapping_add(4);
        assert!(
            self.heap.mapped(address),
            "Terrain.dll RVA 0xf0d1: access to unmapped write address {address:#x}"
        );
        self.heap.set_word(address, first, 0xf0d1);
        let second = self.heap.word(view.wrapping_add(4), 0xf0e2);
        self.heap.set_word(grid.wrapping_add(8), second, 0xf0e5);

        let index = find(self, 1, 0xf10a);
        let payload = data(self, index, 0);
        self.heap
            .set_word(base.wrapping_add(0x148), payload, 0xf11e);
        let entry = directory.wrapping_add(index.wrapping_mul(0x40));
        let total = self.heap.word(entry.wrapping_add(4), 0xf133);
        self.heap.set_word(grid.wrapping_add(0x24), total, 0xf136);
        let width = self.heap.word(entry.wrapping_add(8), 0xf13f);
        self.heap.set_word(grid.wrapping_add(0x1c), width, 0xf142);
        let dividend = self.heap.word(grid.wrapping_add(0x24), 0xf14b) as i32;
        let divisor = self.heap.word(grid.wrapping_add(0x1c), 0xf14f) as i32;
        let quotient = dividend.checked_div(divisor).unwrap_or_else(|| {
            if divisor == 0 {
                panic!("Terrain.dll RVA 0xf14f: integer division by zero");
            }
            panic!("Terrain.dll RVA 0xf14f: integer division overflow");
        });
        self.heap
            .set_word(grid.wrapping_add(0x20), quotient as u32, 0xf152);

        let bounds = view.wrapping_add(0x94);
        let mut dst = [0; 12];
        let mut low = [0; 12];
        let mut high = [0; 12];
        for (index, (offsets, rvas)) in [
            ([0, 4, 8], [0xf167, 0xf164, 0xf161]),
            ([0xc, 4, 8], [0xf19a, 0xf18c, 0xf17e]),
            ([0xc, 0x10, 8], [0xf1ad, 0xf1aa, 0xf1a7]),
            ([0xc, 0x10, 0x14], [0xf1c2, 0xf1bf, 0xf1bc]),
            ([0, 0x10, 0x14], [0xf1f6, 0xf1e8, 0xf1da]),
            ([0, 4, 0x14], [0xf208, 0xf205, 0xf202]),
            ([0, 0x10, 8], [0xf21c, 0xf219, 0xf216]),
            ([0xc, 4, 0x14], [0xf230, 0xf22d, 0xf22a]),
        ]
        .into_iter()
        .enumerate()
        {
            let z = self.heap.word(bounds.wrapping_add(offsets[2]), rvas[2]);
            let y = self.heap.word(bounds.wrapping_add(offsets[1]), rvas[1]);
            let x = self.heap.word(bounds.wrapping_add(offsets[0]), rvas[0]);
            let corner = point_d780(&mut dst, x, y, z);
            match index {
                0 => low = *corner,
                3 => high = *corner,
                _ => {}
            }
        }
        let stack = &mut self.terrain_view.stack;
        stack.fld_m32(u32::from_le_bytes(high[0..4].try_into().unwrap()));
        stack.fsub_m32(u32::from_le_bytes(low[0..4].try_into().unwrap()));
        self.heap
            .set_word(grid.wrapping_add(0xc), stack.fstp_m32(), 0xf255);
        stack.fld_m32(u32::from_le_bytes(high[4..8].try_into().unwrap()));
        stack.fsub_m32(u32::from_le_bytes(low[4..8].try_into().unwrap()));
        self.heap
            .set_word(grid.wrapping_add(0x10), stack.fstp_m32(), 0xf26c);
        stack.fld_m32(0x3f800000);
        stack.fdiv_m32(self.heap.word(grid.wrapping_add(0xc), 0xf27b));
        self.heap
            .set_word(grid.wrapping_add(0x14), stack.fstp_m32(), 0xf27e);
        stack.fld_m32(0x3f800000);
        stack.fdiv_m32(self.heap.word(grid.wrapping_add(0x10), 0xf28d));
        self.heap
            .set_word(grid.wrapping_add(0x18), stack.fstp_m32(), 0xf290);

        let index = find(self, 0xb, 0xf2b5);
        let payload = data(self, index, 1);
        self.heap
            .set_word(base.wrapping_add(0x150), payload, 0xf2c9);
        for (address, rva) in names.into_iter().zip([0xf2d4, 0xf2de, 0xf2e8, 0xf2f2]) {
            delete_block(&mut self.heap, dx7, address, rva);
        }
        self.heap
            .set_word(base.wrapping_add(0x7cdc), 0xbf800000, 0xf2f7);
        let faces = self.heap.word(base.wrapping_add(0x28c), 0xf301);
        if faces == 0 {
            return 0;
        }
        let mut face = self.heap.word(base.wrapping_add(0x2f4), 0xf310);
        for _ in 0..faces {
            if self.heap.word(face, 0xf316) & 0x20000 != 0 {
                let vertices = self.heap.word(base.wrapping_add(0x294), 0xf32a);
                let first = self.heap.byte(face.wrapping_add(8), 0xf330);
                let second = self.heap.byte(face.wrapping_add(9), 0xf330);
                let index = u32::from(u16::from_le_bytes([first, second]));
                let stride = self.heap.word(base.wrapping_add(0x298), 0xf334);
                let vertex = vertices.wrapping_add(index.wrapping_mul(stride));
                let height = self.heap.word(vertex.wrapping_add(8), 0xf33d);
                self.heap
                    .set_word(base.wrapping_add(0x7cdc), height, 0xf340);
                return vertex;
            }
            face = face.wrapping_add(0x1c);
        }
        faces
    }
}

#[cfg(test)]
pub(super) mod tests;
