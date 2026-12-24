use fparkan_x87::ngi32::driver::new_block;

use super::{Dx7, Ngi};

impl Ngi {
    /// Terrain.dll RVA 0xe8a0 @0xeb1a..0xece3, build the four landscape names.
    pub(super) fn landscape_names_eb1a(&mut self, dx7: &mut Dx7, stem: &[u8]) -> [u32; 4] {
        assert!(
            !stem.contains(&0),
            "Terrain.dll RVA 0xeb1a: landscape stem contains NUL"
        );
        let length = (stem.len() as u32).wrapping_add(1);
        let mut names = [0; 4];
        for (address, (extra, rva)) in
            names
                .iter_mut()
                .zip([(4, 0xeb37), (5, 0xeb52), (5, 0xeb6d), (4, 0xeb85)])
        {
            *address = new_block(&mut self.heap, dx7, length.wrapping_add(extra), rva);
        }
        for (address, (suffix, dword_rva, byte_rva)) in names.into_iter().zip([
            (&b".msh\0"[..], 0xebab, 0xebb4),
            (&b"1.wea\0"[..], 0xebff, 0xec08),
            (&b"2.wea\0"[..], 0xec59, 0xec62),
            (&b".map\0"[..], 0xecad, 0xecb6),
        ]) {
            let rva = if length >= 4 { dword_rva } else { byte_rva };
            assert!(
                address != 0 && self.heap.mapped(address),
                "Terrain.dll RVA {rva:#x}: access to unmapped write address {address:#x}"
            );
            let bytes = self.heap.bytes_mut(address, rva);
            bytes[..stem.len()].copy_from_slice(stem);
            bytes[stem.len()] = 0;
            let end = bytes
                .iter()
                .position(|&byte| byte == 0)
                .expect("name terminator");
            bytes[end..end + suffix.len()].copy_from_slice(suffix);
        }
        names
    }
}
