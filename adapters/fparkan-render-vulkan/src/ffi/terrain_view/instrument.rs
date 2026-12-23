use fparkan_x87::iron3d::instrument::{set_matrix_36d80, set_rect_36e90};
use fparkan_x87::ngi32::construct::CtorCom;
use fparkan_x87::ngi32::stages::set_texture_stages;
use fparkan_x87::ngi32::state::{get_render_state, set_blend_mode, set_render_state};
use fparkan_x87::ngi32::technique::{DESCRIPTORS_VA, RECORD_LISTS_VA};

use super::*;

impl Ngi {
    // iron3d.dll RVA 0x412a0, instrument-rendering calls at 0x4203e..0x421a1.
    pub(in crate::ffi) fn instrument_view<C>(
        &mut self,
        context: &mut C,
        dx7: fn(&mut C) -> &mut Dx7,
        mut clear: impl FnMut(&mut C, &mut Ngi, Option<[i32; 4]>),
        side: usize,
        matrix: &[u32; 16],
        fov: u32,
        rect: [u32; 4],
        nonempty: bool,
        use_reflections: u32,
    ) -> Option<WorldView> {
        let mut pair = self.terrain_view.instruments[side];
        assert_ne!(
            pair.wrapper[1], 0,
            "iron3d.dll RVA 0x41a7e: missing camera owner"
        );
        set_matrix_36d80(&pair.wrapper, matrix, |this, selector, matrix| {
            assert_eq!(this, pair.owner_address.wrapping_add(4));
            camera::set_instrument_matrix_54c70(
                &mut pair.owner,
                this,
                selector,
                matrix,
                &mut self.terrain_view.guard_73994,
                |handler| {
                    self.terrain_view.atexit = handler;
                    0
                },
            )
            .unwrap_or_else(|error| panic!("{error}"))
        });
        let mut component = 0;
        pair.query_owner(pair.wrapper[1], 0x12, &mut component);
        set_rect_36e90(&pair.wrapper, &rect, |this, rect| {
            assert_eq!(this, pair.owner_address);
            assert_eq!(
                pair.owner[0x19c / 4],
                pair.component_address,
                "Terrain.dll RVA 0x4efa0: unknown camera component"
            );
            buffering_camera::camera_set_rect_4efa0(
                &mut pair.component,
                rect,
                &mut (),
                &mut report_uninitialized,
            )
        });

        let mut world = None;
        if component != 0 {
            assert_eq!(
                component, pair.component_address,
                "iron3d.dll RVA 0x420aa: unknown camera component"
            );
            buffering_camera::set_fov_4d7b0(
                &mut pair.component,
                fov,
                &mut (),
                &mut report_uninitialized,
            );
            clear(context, self, Some(rect.map(|word| word as i32)));

            let saved = self.prepare_instrument_states(dx7(context));
            self.set_instrument_states(dx7(context), [1, 1, 4]);

            // Terrain.dll RVA 0x4d4d0, slot +0xc. Save the queried owner.
            let mut owner = 0;
            buffering_camera::query_4d140(
                &pair.component,
                component,
                8,
                &mut owner,
                |this, id, out| pair.query_owner(this, id, out),
            );
            self.terrain_view.owner_7355c = owner;
            assert_eq!(
                owner, pair.owner_address,
                "Terrain.dll RVA 0x4d4f2: unknown camera owner"
            );
            self.submit_camera_pair(dx7(context), &mut pair);

            // Terrain.dll RVA 0x4d570, both layer manager walks.
            let mut pending = [0; 18];
            pending[0] = u32::from(nonempty);
            let owner = pair.component[0x220 / 4];
            let mut views =
                self.terrain_layer_views(context, dx7, clear, owner, use_reflections, &mut pending);
            world = views[0].take();
            assert!(
                views[16].is_none(),
                "Terrain.dll RVA 0x1e870: unexpected nonempty scene row 12 view"
            );
            self.set_instrument_states(dx7(context), saved);
        }
        self.terrain_view.instruments[side] = pair;

        // iron3d.dll RVA 0x42177..0x421a1, render the main camera again.
        let mut main = self.terrain_view.main;
        let mut component = 0;
        main.query_owner(main.owner_address, 0x12, &mut component);
        assert_eq!(
            component, main.component_address,
            "iron3d.dll RVA 0x4219f: missing main camera component"
        );
        self.submit_camera_pair(dx7(context), &mut main);
        self.terrain_view.main = main;
        world
    }

    // iron3d.dll RVA 0x420b9..0x4210e, before setting the three instrument states.
    fn prepare_instrument_states(&mut self, dx7: &mut Dx7) -> [u32; 3] {
        let renderer = renderer_mut(&mut self.heap, self.world_renderer);
        let device = self.globals.device;
        assert!(
            renderer[0x68 / 4..0x78 / 4]
                .iter()
                .all(|&texture| texture == 0),
            "Ngi32.dll RVA 0x8bf0: bound texture outside S7"
        );

        set_texture_stages(
            (&mut renderer[..466]).try_into().unwrap(),
            &mut [],
            device != 0,
            &mut self.globals.hresult,
            1,
            0,
            0,
            &[0; 8],
            |address| {
                let offset = address.wrapping_sub(DESCRIPTORS_VA);
                assert_eq!(
                    offset % 0x2c,
                    0,
                    "Ngi32.dll RVA 0x8750: unaligned descriptor"
                );
                let descriptor = self
                    .data
                    .descriptors
                    .get((offset / 0x2c) as usize)
                    .expect("Ngi32.dll RVA 0x8750: descriptor outside .data");
                let offset = descriptor[2].wrapping_sub(RECORD_LISTS_VA);
                assert_eq!(offset % 4, 0, "Ngi32.dll RVA 0x8750: unaligned record list");
                let start = (offset / 4) as usize;
                let end = start + descriptor[3] as usize * 3;
                let words = self
                    .data
                    .record_lists
                    .get(start..end)
                    .expect("Ngi32.dll RVA 0x8750: records outside .data");
                (descriptor, words.as_chunks::<3>().0)
            },
            |event| match event {
                [0x9c, handle, _, _] => dx7.apply_state_block(device, handle),
                _ => {
                    panic!("Ngi32.dll RVA 0x8750: unsupported instrument stage command {event:x?}")
                }
            },
        );
        let renderer: &mut [u32; 267] = (&mut renderer[..267]).try_into().unwrap();
        set_blend_mode(renderer, 0, |state, value, _| {
            dx7.device_set_render_state(device, state, value)
        });
        let mut saved = [0; 3];
        for (state, value) in [7, 14, 23].into_iter().zip(&mut saved) {
            get_render_state(renderer, state, value, 0);
        }
        saved
    }

    // iron3d.dll RVA 0x420f0..0x4210e and 0x42158..0x42174.
    fn set_instrument_states(&mut self, dx7: &mut Dx7, values: [u32; 3]) {
        let renderer = renderer_mut(&mut self.heap, self.world_renderer);
        let renderer: &mut [u32; 267] = (&mut renderer[..267]).try_into().unwrap();
        let device = self.globals.device;
        for (state, value) in [7, 14, 23].into_iter().zip(values) {
            set_render_state(
                renderer,
                device != 0,
                0,
                &mut self.globals.hresult,
                state,
                value,
                |state, value, _| dx7.device_set_render_state(device, state, value),
            );
        }
    }
}
