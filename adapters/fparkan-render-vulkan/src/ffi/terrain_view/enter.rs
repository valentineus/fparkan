use super::*;
use fparkan_terrain::camera_layer::params_1e330;
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::ngi32::render::get_camera_73f0;

impl TerrainView {
    fn component_at(&self, address: u32, rva: u32) -> &buffering_camera::BufferingCamera {
        assert_ne!(
            address, 0,
            "Terrain.dll RVA {rva:#x}: null camera component"
        );
        let pair = std::iter::once(&self.main)
            .chain(&self.instruments)
            .find(|pair| pair.component_address == address)
            .unwrap_or_else(|| {
                panic!("Terrain.dll RVA {rva:#x}: unknown camera component {address:#x}")
            });
        assert_eq!(
            pair.component[0], 0x10066344,
            "Terrain.dll RVA {rva:#x}: invalid camera component vtable"
        );
        &pair.component
    }
}

impl Ngi {
    // Terrain.dll RVA 0x25490, enter a layer and publish its six global words.
    pub(in crate::ffi) fn enter_layer_25490(
        &mut self,
        dx7: &mut Dx7,
        layer: u32,
        mut report: impl FnMut(&mut Heap, u32, [u32; 3]),
        set_view: impl FnOnce(&mut Ngi, &mut Dx7, u32, u32, [u32; 25]),
    ) -> u32 {
        let this = self.heap.word(layer.wrapping_add(0x98), 0x25497);
        let vtable = self.heap.word(this, 0x254a4);
        assert_eq!(
            vtable, RENDERER_VTABLE,
            "Terrain.dll RVA 0x254a4: invalid renderer vtable"
        );
        let mut desc: [u32; 25] = self.heap.blocks[&layer][7..32].try_into().unwrap();
        get_camera_73f0(renderer_ref(&self.heap, this), vtable, &mut desc);
        self.heap.blocks.get_mut(&layer).unwrap()[7..32].copy_from_slice(&desc);
        for (from, to, rva) in [
            (0x20, 0x80, 0x254b0),
            (0x24, 0x84, 0x254b9),
            (0x6c, 0x8c, 0x254c1),
            (0x68, 0x88, 0x254c9),
        ] {
            let word = self.heap.word(layer.wrapping_add(from), rva);
            self.heap.set_word(layer.wrapping_add(to), word, rva);
        }
        let params = |heap: &Heap, rva| {
            assert!(
                matches!(
                    heap.word(layer, rva),
                    0x10064cd4 | 0x10064d34 | 0x10064d64 | 0x10064d04 | 0x10064ca4
                ),
                "Terrain.dll RVA {rva:#x}: invalid layer vtable"
            );
            params_1e330(layer)
        };
        let near = self
            .heap
            .word(params(&self.heap, 0x254d2).wrapping_add(4), 0x254d2);
        self.heap.set_word(layer.wrapping_add(0x20), near, 0x254d9);
        let far = self
            .heap
            .word(params(&self.heap, 0x254df).wrapping_add(8), 0x254df);
        self.heap.set_word(layer.wrapping_add(0x24), far, 0x254e6);
        let min_depth = self
            .heap
            .word(params(&self.heap, 0x254ec).wrapping_add(0xc), 0x254ec);
        self.heap
            .set_word(layer.wrapping_add(0x68), min_depth, 0x254f3);
        let max_depth = self
            .heap
            .word(params(&self.heap, 0x254f9).wrapping_add(0x10), 0x254f9);
        let camera = self.heap.word(layer.wrapping_add(0x90), 0x254fc);
        self.heap
            .set_word(layer.wrapping_add(0x6c), max_depth, 0x25502);
        let component = self.terrain_view.component_at(camera, 0x25507);
        let mode = buffering_camera::mode_4d930(component, &mut self.heap, &mut report);
        let flags = if mode == 2 {
            let address = self.heap.word(layer.wrapping_add(0x90), 0x2550f);
            let component = self.terrain_view.component_at(address, 0x25519);
            let w = *buffering_camera::window_4d810(component);
            self.heap.set_word(layer.wrapping_add(0x74), w[1], 0x25535);
            self.heap.set_word(layer.wrapping_add(0x70), w[0], 0x2553c);
            self.heap.set_word(layer.wrapping_add(0x28), w[4], 0x25543);
            self.heap.set_word(layer.wrapping_add(0x78), w[2], 0x25547);
            self.heap.set_word(layer.wrapping_add(0x7c), w[3], 0x2554a);
            0x18
        } else {
            9
        };
        let this = self.heap.word(layer.wrapping_add(0x98), 0x2555a);
        assert_eq!(
            self.heap.word(this, 0x25563),
            RENDERER_VTABLE,
            "Terrain.dll RVA 0x25563: invalid renderer vtable"
        );
        let desc = self.heap.blocks[&layer][7..32].try_into().unwrap();
        set_view(self, dx7, this, flags, desc);
        for (i, rva) in [0x25566, 0x25573, 0x2557f, 0x2558a, 0x25596, 0x255a2]
            .into_iter()
            .enumerate()
        {
            self.terrain_view.layer_globals_71c88[i] =
                self.heap.word(layer.wrapping_add(0xa0 + i as u32 * 4), rva);
        }
        let words = self.terrain_view.layer_globals_71c88;
        let eax = words[5];
        if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            eprintln!(
                "ngi32_coverage terrain_enter layer={layer:08x} camera={camera:08x} \
                 mode={mode:08x} flags={flags:08x} words={:08x},{:08x},{:08x},{:08x},{:08x},{:08x} eax={eax:08x}",
                words[0], words[1], words[2], words[3], words[4], words[5]
            );
        }
        eax
    }

    pub(in crate::ffi) fn begin_terrain_layer(&mut self, dx7: &mut Dx7, layer: u32) -> WorldView {
        self.enter_layer_25490(
            dx7,
            layer,
            report_uninitialized,
            |ngi, dx7, this, flags, desc| {
                ngi.set_terrain_view(dx7, this, flags, desc, None);
            },
        );
        WorldView::from_dx7(dx7)
    }
}
