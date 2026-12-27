use super::*;
use crate::ffi::dx7_tests::{open_terrain_shade_for_test, started_textures};
use fparkan_terrain::{
    landscape::frame_prepare::{
        bounds::{bounds_572b0, BoundsPrepared},
        camera_11447, FrameCameraHost, FrameHost,
    },
    light::LightError,
};

// S7l2 GetFrustum case 0, with the local identity matrix.
const PARAMS: [u32; 4] = [0x3f800000, 0x42c80000, 0x3dcccccd, 0x3f7d70a4];
const STACK: u32 = 0x4200_0000;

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
        let mut actual_x87 = X87Stack::EMPTY;
        if depth != 0 {
            actual_x87.fld_m32(0x3f800000);
        }
        let mut reference_x87 = actual_x87;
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
            stack: &mut actual_x87,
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
        let mut mxcsr = 0x1f80;
        assert_eq!(
            bounds_572b0(
                bounds,
                STACK,
                &mut frame,
                calls.heap,
                calls.stack,
                &mut mxcsr,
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
