//! The live AniMesh child-query interface and its module-owned result array.

use fparkan_x87::{
    animesh::children::{scene_children_142d0, MeshChildrenHost},
    ngi32::driver::{delete_block, new_block, Heap},
    X87Stack,
};

use super::{
    building_sphere, dispatch, landscape_sphere, mesh_sphere, Dx7, WorldRayError, ANIMESH_RAY,
    ANIMESH_SPHERE, BUILDING_RAY, FRAME, LANDSCAPE_RAY,
};

// Test image base. The production module owner and its unload order remain open.
pub(super) const ANIMESH: u32 = 0x02f6_0000;
const FLAGS: u32 = ANIMESH + 0x27078;
const DESCRIPTOR: u32 = ANIMESH + 0x27178;
const PACKET: u32 = FRAME + 0x40;

struct MeshCalls<'a> {
    dx7: &'a mut Dx7,
    runtime: &'a mut Runtime,
}

#[derive(Default)]
pub(super) struct Runtime {
    callbacks: Vec<u32>,
    pub(super) fail_registration: bool,
}

impl Runtime {
    pub(super) fn run_callbacks(&mut self, heap: &mut Heap, dx7: &mut Dx7) {
        while let Some(callback) = self.callbacks.pop() {
            assert_eq!(callback, ANIMESH + 0x14560);
            cleanup_14560(heap, dx7);
        }
    }

    pub(super) fn unload(&mut self, heap: &mut Heap) {
        assert!(self.callbacks.is_empty());
        heap.blocks.remove(&FLAGS);
        heap.blocks.remove(&DESCRIPTOR);
    }
}

impl MeshChildrenHost for MeshCalls<'_> {
    type Error = WorldRayError;

    fn register_cleanup(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        callback: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!(callback, ANIMESH + 0x14560);
        if self.runtime.fail_registration {
            return Ok(u32::MAX);
        }
        self.runtime.callbacks.push(callback);
        Ok(0)
    }

    fn allocate(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        bytes: u32,
    ) -> Result<u32, Self::Error> {
        Ok(new_block(heap, self.dx7, bytes, 0x19466))
    }

    fn release(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        address: u32,
    ) -> Result<(), Self::Error> {
        delete_block(heap, self.dx7, address, 0x1935d);
        Ok(())
    }

    fn sphere(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        provider: u32,
        mode: u32,
        output: &mut [u32; 4],
    ) -> Result<u32, Self::Error> {
        let table = heap.word(provider, 0x14385);
        if table == BUILDING_RAY {
            return building_sphere(heap, stack, provider, mode, output);
        }
        if table == LANDSCAPE_RAY {
            return Ok(landscape_sphere(output));
        }
        if table != ANIMESH_RAY {
            return Err(dispatch(0x14385, provider, table));
        }
        let slot = table + 0x24;
        let method = if heap.mapped(slot) {
            heap.word(slot, 0x14385)
        } else {
            ANIMESH_SPHERE
        };
        if method != ANIMESH_SPHERE {
            return Err(dispatch(0x14385, provider, table));
        }
        Ok(mesh_sphere(heap, stack, provider, mode, output))
    }
}

// The virtual argument points four bytes into the enclosing AniMesh object.
pub(super) fn search(
    heap: &mut Heap,
    stack: &mut X87Stack,
    dx7: &mut Dx7,
    runtime: &mut Runtime,
    mesh: u32,
    point: u32,
    output: u32,
) -> Result<u32, WorldRayError> {
    if !heap.mapped(FLAGS) {
        assert!(!heap.mapped(DESCRIPTOR));
        heap.blocks.insert(FLAGS, vec![0]);
        heap.blocks.insert(DESCRIPTOR, vec![0; 4]);
    }
    let mut calls = MeshCalls { dx7, runtime };
    scene_children_142d0(
        heap,
        stack,
        mesh.wrapping_sub(4),
        ANIMESH,
        point,
        output,
        &mut calls,
    )
}

// AniMesh.dll +0x14560. The descriptor count and capacity remain unchanged.
fn cleanup_14560(heap: &mut Heap, dx7: &mut Dx7) {
    let data = heap.word(DESCRIPTOR + 4, 0x14560);
    heap.set_word(DESCRIPTOR, ANIMESH + 0x2061c, 0x14565);
    if data != 0 {
        delete_block(heap, dx7, data, 0x14574);
    }
}

// Materialize the outgoing stack packet and remove it on return or unwind.
pub(super) fn with_packet<T>(
    heap: &mut Heap,
    query: &[u32; 7],
    call: impl FnOnce(&mut Heap, u32) -> T,
) -> T {
    struct Packet<'a>(&'a mut Heap);
    impl Drop for Packet<'_> {
        fn drop(&mut self) {
            self.0.blocks.remove(&PACKET);
        }
    }
    assert!((0..28).all(|i| !heap.mapped(PACKET + i)));
    heap.blocks.insert(PACKET, query.to_vec());
    let packet = Packet(heap);
    call(packet.0, PACKET)
}
