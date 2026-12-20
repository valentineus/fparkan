//! The first Terrain world layer and its startup parameter table.

// Terrain.dll RVA 0x27260, four records at 0x71fe0.
pub fn init_world_layers_27260(rows: &mut [[u32; 6]; 4]) -> u32 {
    for (index, row) in rows.iter_mut().enumerate() {
        if index != 0 {
            row[0] = 0;
        }
        row[1..5].copy_from_slice(&[0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4]);
        row[5] = (row[5] & 0xffffff00) | u32::from(index == 0);
    }
    0
}

/// Type 0 layer prefix from Terrain.dll 0x1e180. The remaining fields of
/// the layer and its ownership are handled by the full constructor later.
#[repr(C)]
pub struct Layer {
    pub vtable: u32,
    pub params: [u32; 6],
    pub desc: [u32; 25],
    pub saved: [u32; 4],
}

impl Layer {
    pub fn new(params: [u32; 6]) -> Self {
        let mut desc = [0; 25];
        desc[0] = 100;
        Self {
            vtable: 0x10064cd4,
            params,
            desc,
            saved: [0; 4],
        }
    }

    // Terrain.dll RVA 0x1e330, slot +0x14.
    pub fn params_1e330(&self) -> &[u32; 6] {
        &self.params
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_layer_parameter_table() {
        for initial in [0, 0xa5a5a5a5] {
            let mut rows = [[initial; 6]; 4];
            assert_eq!(init_world_layers_27260(&mut rows), 0);
            assert_eq!(
                rows,
                [
                    [
                        initial,
                        0x3f000000,
                        0x442f0000,
                        0x3dcccccd,
                        0x3f7d70a4,
                        (initial & 0xffffff00) | 1
                    ],
                    [
                        0,
                        0x3f000000,
                        0x442f0000,
                        0x3dcccccd,
                        0x3f7d70a4,
                        initial & 0xffffff00
                    ],
                    [
                        0,
                        0x3f000000,
                        0x442f0000,
                        0x3dcccccd,
                        0x3f7d70a4,
                        initial & 0xffffff00
                    ],
                    [
                        0,
                        0x3f000000,
                        0x442f0000,
                        0x3dcccccd,
                        0x3f7d70a4,
                        initial & 0xffffff00
                    ],
                ]
            );
            let layer = Layer::new(rows[0]);
            assert_eq!(layer.vtable, 0x10064cd4);
            assert_eq!(*layer.params_1e330(), rows[0]);
            assert_eq!(
                layer.params_1e330() as *const _ as usize - &layer as *const _ as usize,
                4
            );
        }
        assert_eq!(std::mem::size_of::<Layer>(), 0x90);
        assert_eq!(std::mem::offset_of!(Layer, desc), 0x1c);
        assert_eq!(std::mem::offset_of!(Layer, saved), 0x80);
    }
}
