use super::*;
use crate::ffi::dx7_tests::{open_terrain_shade_for_test, started_textures};
use fparkan_terrain::{
    frustum_globals::{initialize_11cc0, FrustumGlobals},
    landscape::frame_prepare::{
        bounds::{
            bounds_572b0,
            ngi::{bounds_572b0_ngi, planes_572fa_ngi, planes_5737e_ngi},
            planes::PlanesPrepared,
            BoundsPrepared,
        },
        camera_11447,
        extents::{
            extents_1148b,
            selection::select_11616,
            traversal_init::{
                children_11737, initialize_116ea, reset_158e0, ChildrenPrepared, ResetCall,
                TraversalHost,
            },
        },
        FrameCameraHost, FrameHost,
    },
    light::LightError,
};

// S7l2 GetFrustum case 0, with the local identity matrix.
const PARAMS: [u32; 4] = [0x3f800000, 0x42c80000, 0x3dcccccd, 0x3f7d70a4];
const STACK: u32 = 0x4200_0000;

struct TraversalCalls {
    events: Vec<(u32, u32)>,
}

impl TraversalHost for TraversalCalls {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> Result<u32, LightError> {
        self.events.push((site, bytes));
        let address = match site {
            0x1584d => 0x4600_0000,
            0x1589f => 0x4700_0000,
            _ => panic!("unexpected allocation at {site:#x}"),
        };
        heap.blocks.insert(address, vec![0xcccc_cccc; 6]);
        Ok(address)
    }

    fn release(&mut self, _: &mut Heap, address: u32, site: u32) -> Result<(), LightError> {
        panic!("unexpected release of {address:#x} at {site:#x}")
    }

    fn register_exit(&mut self, _: &mut Heap, callback: u32, site: u32) -> Result<u32, LightError> {
        self.events.push((site, callback));
        Ok(0)
    }
}

struct Calls<'a> {
    heap: &'a mut Heap,
    pair: &'a mut CameraPair,
    stack: &'a mut X87Stack,
    local: [u32; 0x568 / 4],
    local_address: u32,
}

impl FrameHost for Calls<'_> {
    fn heap(&mut self) -> &mut Heap {
        self.heap
    }

    fn query(
        &mut self,
        receiver: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        assert_eq!(
            (receiver, method, iid),
            (self.pair.component_address, 0x1004_d140, 0x12)
        );
        Ok(buffering_camera::query_4d140(
            &self.pair.component,
            receiver,
            iid,
            out,
            |this, id, out| self.pair.query_owner(this, id, out),
        ))
    }

    fn prepass(&mut self, _: u32, _: u32, _: u32, _: u32, _: u32) -> Result<u32, LightError> {
        panic!("unexpected prepass")
    }
}

impl FrameCameraHost for Calls<'_> {
    fn frustum(
        &mut self,
        receiver: u32,
        method: u32,
        destination: u32,
        output: &mut [u32; 0x568 / 4],
        selection_address: u32,
        selection: &[u32; 2],
    ) -> Result<u32, LightError> {
        assert_eq!(receiver, self.pair.component_address);
        assert_eq!(method, 0x1004_d9c0);
        assert_eq!(selection_address, STACK + 0x3c);
        Ok(get_frustum_4d9c0(
            self.heap,
            self.pair,
            receiver,
            self.stack,
            output,
            destination,
            &mut self.local,
            self.local_address,
            *selection,
            |method, args| panic!("unexpected report {method:#x} {args:x?}"),
        ))
    }
}

fn prepare(ngi: &mut Ngi, pair: &mut CameraPair, fov: u32, rect: &[u32], matrix: &[u32]) {
    let owner = ngi.terrain_buffers.primitive_buffers[0];
    let layer = layer_1e940(&ngi.heap, owner, 0, 0);
    ngi.heap.blocks.get_mut(&layer).unwrap()[2..6].copy_from_slice(&PARAMS);
    pair.component[0x220 / 4] = owner;
    pair.component[0x288 / 4] = 0x101;
    pair.component[0x230 / 4] = 0;
    pair.component[0x234 / 4] = fov;
    pair.component[0x238 / 4] = 0;
    pair.component[0x10 / 4..0x20 / 4].copy_from_slice(rect);
    pair.component[0x240 / 4..0x280 / 4].copy_from_slice(matrix);
    // The camera component and its vtable live in CameraPair, outside Heap.
    ngi.heap
        .blocks
        .insert(pair.component_address, vec![pair.component[0]]);
    let mut table = vec![0; 0x50 / 4];
    table[0] = 0x1004_d140;
    table[0x4c / 4] = 0x1004_d9c0;
    ngi.heap.blocks.insert(pair.component[0], table);
}

#[test]
fn landscape_camera_uses_the_same_frustum_and_live_x87_stack() {
    let (mut dx7, mut ngi) = started_textures();
    open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let mut pair = ngi.terrain_view.main;
    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f800000;
    }
    prepare(&mut ngi, &mut pair, 0x3f800000, &[0, 0, 640, 480], &matrix);
    for depth in [0, 1] {
        ngi.terrain_view.stack = X87Stack::EMPTY;
        if depth != 0 {
            ngi.terrain_view.stack.fld_m32(0x3f800000);
        }
        let mut reference_x87 = ngi.terrain_view.stack;
        let mut reference_pair = pair;
        let mut expected = [0xbaadf00d; 0x568 / 4];
        let mut reference_local = [0xcdcdcdcd; 0x568 / 4];
        let component = pair.component_address;
        let result = get_frustum_4d9c0(
            &ngi.heap,
            &mut reference_pair,
            component,
            &mut reference_x87,
            &mut expected,
            STACK + 0x13c,
            &mut reference_local,
            0x4300_0000,
            [0, 0],
            |method, args| panic!("unexpected report {method:#x} {args:x?}"),
        );
        let mut frame = [0xbaadf00d; 0x6a4 / 4];
        let mut calls = Calls {
            heap: &mut ngi.heap,
            pair: &mut pair,
            stack: &mut ngi.terrain_view.stack,
            local: [0xcdcdcdcd; 0x568 / 4],
            local_address: 0x4300_0000,
        };
        let bounds = camera_11447(&mut calls, component, 0x1000_0000, STACK, &mut frame).unwrap();
        assert_eq!(bounds.receiver, result);
        assert_eq!(
            bounds.arguments,
            [0, STACK + 0x70, STACK + 0x44, 0x1007_1910]
        );
        assert_eq!(frame[0x50 / 4], component);
        let frustum = &frame[0x13c / 4..];
        for (offset, word) in [
            (0x50, 0x3f800000),
            (0x54, 0x42c80000),
            (0x58, 0x3f800000),
            (0x7c, 640),
            (0x80, 480),
            (0x98, 0x3f0bda7b),
        ] {
            assert_eq!(frustum[offset / 4], word, "S7l2 +{offset:x}");
        }
        assert_eq!(&frame[0x13c / 4..], &expected);
        assert_eq!(calls.local, reference_local);
        assert_eq!(*calls.stack, reference_x87);
        assert_eq!(
            bounds_572b0(
                bounds,
                STACK,
                &mut frame,
                calls.heap,
                calls.stack,
                &mut ngi.mxcsr,
                &ngi.data.dispatch,
            ),
            Ok(BoundsPrepared::Continue {
                eax: STACK + 0x44,
                arguments: [0, STACK + 0x70, STACK + 0x44, 0x1007_1910],
                points_slot: STACK + 0x44,
            })
        );
        assert_eq!(frame[0x70 / 4], STACK + 0x13c + 0x12c);
        assert_eq!(frame[0x44 / 4], STACK + 0x13c + 0xe4);
    }
}

#[test]
fn camera_call_runs_bounds_and_returns_to_the_live_points_slot() {
    const IMAGE: u32 = 0x1000_0000;
    const NGI: u32 = 0x1000_0000;
    const GLOBAL: u32 = IMAGE + 0x71910;
    let (mut dx7, mut ngi) = started_textures();
    open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let mut pair = ngi.terrain_view.main;
    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f800000;
    }
    prepare(&mut ngi, &mut pair, 0x3f800000, &[0, 0, 640, 480], &matrix);
    for depth in [0, 1] {
        ngi.terrain_view.stack = X87Stack::EMPTY;
        ngi.terrain_buffers.errno_73b9c = 2;
        if depth != 0 {
            ngi.terrain_view.stack.fld_m32(0x3f800000);
        }
        let mut frame = [0xbaadf00d; 0x6a4 / 4];
        frame[0x54 / 4] = 0x40;
        let mut call = {
            let mut calls = Calls {
                heap: &mut ngi.heap,
                pair: &mut pair,
                stack: &mut ngi.terrain_view.stack,
                local: [0xcdcdcdcd; 0x568 / 4],
                local_address: 0x4300_0000,
            };
            let component = calls.pair.component_address;
            camera_11447(&mut calls, component, IMAGE, STACK, &mut frame).unwrap()
        };
        let mut globals = FrustumGlobals::default();
        initialize_11cc0(&mut globals, IMAGE, |_, _| 0);
        ngi.heap.blocks.insert(STACK - 0x28, vec![0xcccc_cccc; 5]);
        let mut expected_heap = ngi.heap.clone();
        expected_heap
            .blocks
            .insert(GLOBAL, globals.words().to_vec());
        let mut expected_data = ngi.data.clone();
        let mut expected_frame = frame;
        let mut expected_stack = ngi.terrain_view.stack;
        let mut expected_mxcsr = ngi.mxcsr;
        let mut expected_call = call;
        let points_slot = match bounds_572b0(
            expected_call,
            STACK,
            &mut expected_frame,
            &mut expected_heap,
            &mut expected_stack,
            &mut expected_mxcsr,
            &expected_data.dispatch,
        )
        .unwrap()
        {
            BoundsPrepared::Continue {
                arguments,
                points_slot,
                ..
            } => {
                expected_call.arguments = arguments;
                points_slot
            }
            result => panic!("unexpected bounds result {result:?}"),
        };
        let import = NGI + 0x3a058;
        assert!(matches!(
            planes_572fa_ngi(
                &mut expected_call,
                points_slot,
                IMAGE,
                STACK,
                &mut expected_frame,
                &mut expected_heap,
                NGI,
                &import,
                &mut expected_data,
                &mut expected_mxcsr,
            )
            .unwrap(),
            PlanesPrepared::Continue { .. }
        ));
        let expected_eax = planes_5737e_ngi(
            &mut expected_call,
            IMAGE,
            STACK,
            &mut expected_frame,
            &mut expected_heap,
            &mut expected_stack,
            NGI,
            &import,
            &mut expected_data,
            &mut expected_mxcsr,
        )
        .unwrap();
        let expected_globals = expected_heap.blocks.remove(&GLOBAL).unwrap();
        assert_eq!(
            bounds_572b0_ngi(
                &mut call,
                IMAGE,
                STACK,
                &mut frame,
                &mut ngi.heap,
                &mut globals,
                &mut ngi.terrain_view.stack,
                NGI,
                &import,
                &mut ngi.data,
                &mut ngi.mxcsr,
            ),
            Ok(expected_eax)
        );
        assert_eq!(call, expected_call);
        assert_eq!(frame, expected_frame);
        assert_eq!(globals.words().as_slice(), expected_globals);
        assert_eq!(ngi.heap, expected_heap);
        assert_eq!(ngi.data.dispatch, expected_data.dispatch);
        assert_eq!(ngi.terrain_view.stack, expected_stack);
        assert_eq!(ngi.mxcsr, expected_mxcsr);
        // +0x1148b reads the actual output slot after the call.
        // Selector 1 replaces the builder's points slot with the transformed
        // points, and the tail replaces the plane slot with receiver+0x320.
        assert_eq!(frame[0x44 / 4], STACK + 0x13c + 0x9c);
        assert_eq!(frame[0x70 / 4], STACK + 0x13c + 0x320);
        assert_eq!(expected_eax, 0);

        // Continue at +0x1148b with the point slot produced by +0x11486.
        const LANDSCAPE: u32 = 0x4400_0000;
        const GRID: u32 = 0x4500_0000;
        let mut landscape = vec![0; 0x7a2c / 4];
        landscape[0x7a28 / 4] = GRID;
        ngi.heap.blocks.insert(LANDSCAPE, landscape);
        let mut grid = vec![0; 0x24 / 4];
        grid[0x14 / 4] = 1.0f32.to_bits();
        grid[0x18 / 4] = 1.0f32.to_bits();
        grid[0x1c / 4] = 8;
        grid[0x20 / 4] = 6;
        ngi.heap.blocks.insert(GRID, grid);
        let point_offset = (frame[0x44 / 4] - STACK) as usize / 4;
        let points: [[f32; 2]; 5] = std::array::from_fn(|i| {
            [
                f32::from_bits(frame[point_offset + 3 * i]),
                f32::from_bits(frame[point_offset + 3 * i + 1]),
            ]
        });
        assert!(points
            .iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() < 1_000_000.0));
        let limits = |axis: usize| {
            let mut min = f32::MAX;
            let mut max = f32::MIN_POSITIVE;
            for point in &points {
                if point[axis] < min {
                    min = point[axis];
                }
                if point[axis] > max {
                    max = point[axis];
                }
            }
            (min, max)
        };
        let (min_x, max_x) = limits(0);
        let (min_y, max_y) = limits(1);
        let max_x_index = if max_x > f32::MIN_POSITIVE {
            max_x.floor() as i32
        } else {
            frame[0x20 / 4] as i32
        };
        let max_y_index = if max_y > f32::MIN_POSITIVE {
            max_y.floor() as i32
        } else {
            frame[0x1c / 4] as i32
        };
        let scratch_before = [call.arguments[2], call.arguments[3]];
        let mut expected_heap = ngi.heap.clone();
        let mut expected_frame = frame;
        let mut expected_stack = ngi.terrain_view.stack;
        let mut expected_errno = ngi.terrain_buffers.errno_73b9c;
        let expected = extents_1148b(
            &mut expected_heap,
            STACK,
            &mut expected_frame,
            (&mut expected_call.arguments[2..4]).try_into().unwrap(),
            &mut expected_stack,
            &mut expected_errno,
            LANDSCAPE,
        )
        .unwrap();
        let actual = extents_1148b(
            &mut ngi.heap,
            STACK,
            &mut frame,
            (&mut call.arguments[2..4]).try_into().unwrap(),
            &mut ngi.terrain_view.stack,
            &mut ngi.terrain_buffers.errno_73b9c,
            LANDSCAPE,
        )
        .unwrap();
        assert_eq!(actual, expected);
        assert_eq!(actual.grid, GRID);
        assert_eq!(frame, expected_frame);
        assert_eq!(ngi.heap, expected_heap);
        assert_eq!(ngi.terrain_view.stack, expected_stack);
        assert_eq!(ngi.terrain_buffers.errno_73b9c, expected_errno);
        assert_eq!(ngi.terrain_buffers.errno_73b9c, 2);
        assert_eq!(call, expected_call);
        assert_ne!([call.arguments[2], call.arguments[3]], scratch_before);
        assert_eq!(frame[0x30 / 4], min_x.to_bits());
        assert_eq!(frame[0x34 / 4], min_y.to_bits());
        assert_eq!(frame[0x38 / 4], max_x.to_bits());
        assert_eq!(frame[0x14 / 4], max_y.to_bits());
        assert_eq!(actual.min_x, (min_x.floor() as i32).clamp(0, 7) as u32);
        assert_eq!(frame[0x18 / 4], (min_y.floor() as i32).clamp(0, 5) as u32);
        assert_eq!(frame[0x20 / 4], max_x_index.clamp(0, 7) as u32);
        assert_eq!(frame[0x1c / 4], max_y_index.clamp(0, 5) as u32);

        let min_x = actual.min_x;
        let min_y = frame[0x18 / 4];
        let max_x = frame[0x20 / 4];
        let max_y = frame[0x1c / 4];
        let x = points[0][0].floor() as i32 as u32;
        let y = points[0][1].floor() as i32 as u32;
        let reverse_x = (x.wrapping_sub(min_x) as i32) > (max_x.wrapping_sub(x) as i32);
        let reverse_y = (y.wrapping_sub(min_y) as i32) > (max_y.wrapping_sub(y) as i32);
        let expected_x = if reverse_x { max_x } else { min_x };
        let expected_y = if reverse_y { max_y } else { min_y };
        let expected_selection = select_11616(
            &mut expected_heap,
            STACK,
            &mut expected_frame,
            (&mut expected_call.arguments[2..4]).try_into().unwrap(),
            &mut expected_stack,
            &mut expected_errno,
            LANDSCAPE,
            expected,
        )
        .unwrap();
        let selected = select_11616(
            &mut ngi.heap,
            STACK,
            &mut frame,
            (&mut call.arguments[2..4]).try_into().unwrap(),
            &mut ngi.terrain_view.stack,
            &mut ngi.terrain_buffers.errno_73b9c,
            LANDSCAPE,
            actual,
        )
        .unwrap();
        assert_eq!(selected, expected_selection);
        assert_eq!(selected.eax, expected_y);
        assert_eq!(selected.ebx, expected_x);
        assert_eq!(selected.ecx, min_y);
        assert_eq!(selected.edx, max_y);
        assert_eq!(selected.esi, y.wrapping_sub(min_y));
        assert_eq!(frame[0x34 / 4], if reverse_x { u32::MAX } else { 1 });
        assert_eq!(frame[0x20 / 4], if reverse_y { u32::MAX } else { 1 });
        assert_eq!(frame[0x38 / 4], expected_y);
        assert_eq!(frame[0x14 / 4], if reverse_y { min_y } else { max_y });
        assert_eq!(
            selected.edi,
            max_x
                .wrapping_sub(min_x)
                .wrapping_add(1)
                .wrapping_mul(max_y.wrapping_sub(min_y).wrapping_add(1))
        );
        assert_eq!([frame[0x6c / 4], frame[0x64 / 4]], [x, y]);
        assert_eq!(frame[0x68 / 4], 6u32.wrapping_mul(x).wrapping_add(y));
        assert_eq!(frame, expected_frame);
        assert_eq!(ngi.heap, expected_heap);
        assert_eq!(ngi.terrain_view.stack, expected_stack);
        assert_eq!(ngi.terrain_buffers.errno_73b9c, 2);
        assert_eq!(ngi.terrain_buffers.errno_73b9c, expected_errno);
        assert_eq!(call, expected_call);

        const OWNER: u32 = IMAGE + 0x718f8;
        const NIL_SLOT: u32 = IMAGE + 0x71a78;
        const NIL: u32 = 0x4600_0000;
        const HEADER: u32 = 0x4700_0000;
        let owner_words = vec![0x1122_3344, 0x5555_5555, 0x7788_99aa, 0xbbbb_bbbb, 0xa0];
        ngi.heap.blocks.insert(OWNER, owner_words.clone());
        expected_heap.blocks.insert(OWNER, owner_words);
        ngi.heap.blocks.insert(NIL_SLOT, vec![0, 0]);
        expected_heap.blocks.insert(NIL_SLOT, vec![0, 0]);
        let first = (frame[0x10 / 4] >> 16) as u8;
        let second = (frame[0x10 / 4] >> 24) as u8;
        let mut expected_host = TraversalCalls { events: Vec::new() };
        let expected_reset = initialize_116ea(
            &mut expected_heap,
            STACK,
            &mut expected_frame,
            &mut expected_call.arguments,
            IMAGE,
            expected_selection,
            &mut expected_host,
        )
        .unwrap();
        let mut host = TraversalCalls { events: Vec::new() };
        let reset = initialize_116ea(
            &mut ngi.heap,
            STACK,
            &mut frame,
            &mut call.arguments,
            IMAGE,
            selected,
            &mut host,
        )
        .unwrap();
        assert_eq!(reset, expected_reset);
        assert_eq!(
            reset,
            ResetCall {
                receiver: OWNER,
                output: STACK + 0x3c,
                begin: HEADER,
                end: HEADER
            }
        );
        assert_eq!(host.events, expected_host.events);
        assert_eq!(
            host.events,
            [(0x1584d, 0x18), (0x1589f, 0x18), (0x11717, IMAGE + 0x12120)]
        );
        assert_eq!(
            ngi.heap.blocks[&OWNER][0] & 0xffff,
            u32::from(second) | (u32::from(first) << 8)
        );
        assert_eq!(ngi.heap.blocks[&OWNER][4], 0xa1);
        assert_eq!(ngi.heap.blocks[&NIL_SLOT], [NIL, 1]);
        assert_eq!(
            call.arguments,
            [call.arguments[0], STACK + 0x3c, HEADER, HEADER]
        );
        assert_eq!(frame[0x18 / 4], selected.ebx);
        let expected_output = reset_158e0(
            &mut expected_heap,
            STACK,
            &mut expected_frame,
            &mut expected_call.arguments,
            IMAGE,
            expected_reset.receiver,
            &mut expected_host,
        )
        .unwrap();
        let output = reset_158e0(
            &mut ngi.heap,
            STACK,
            &mut frame,
            &mut call.arguments,
            IMAGE,
            reset.receiver,
            &mut host,
        )
        .unwrap();
        assert_eq!(output, STACK + 0x3c);
        assert_eq!(output, expected_output);
        assert_eq!(frame[0x3c / 4], HEADER);
        assert_eq!(
            call.arguments,
            [IMAGE + 0x11737, STACK + 0x3c, HEADER, HEADER]
        );
        const SCENE_TABLE: u32 = 0x4800_0000;
        const LIST: u32 = 0x4900_0000;
        for heap in [&mut ngi.heap, &mut expected_heap] {
            let landscape = heap.blocks.get_mut(&LANDSCAPE).unwrap();
            landscape[1] = SCENE_TABLE;
            landscape[5] = LIST;
            landscape[6] = 0;
            let mut table = vec![0; 7];
            table[6] = IMAGE + 0x54c40;
            heap.blocks.insert(SCENE_TABLE, table);
        }
        let expected_children = children_11737(
            &mut expected_heap,
            STACK,
            &mut expected_frame,
            &mut expected_call.arguments,
            IMAGE,
            LANDSCAPE,
            expected_selection.esi,
        )
        .unwrap();
        let children = children_11737(
            &mut ngi.heap,
            STACK,
            &mut frame,
            &mut call.arguments,
            IMAGE,
            LANDSCAPE,
            selected.esi,
        )
        .unwrap();
        assert_eq!(children, ChildrenPrepared::Skip { count: 0 });
        assert_eq!(children, expected_children);
        assert_eq!(frame[0x58 / 4], LIST);
        assert_eq!(
            call.arguments,
            [selected.esi, IMAGE + 0x1174c, LANDSCAPE + 4, STACK + 0x58]
        );
        assert_eq!(host.events, expected_host.events);
        assert_eq!(frame, expected_frame);
        assert_eq!(ngi.heap, expected_heap);
        assert_eq!(call, expected_call);
        assert_eq!(ngi.terrain_view.stack, expected_stack);
        assert_eq!(ngi.terrain_buffers.errno_73b9c, 2);
    }
}
