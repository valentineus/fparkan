use crate::ffi::terrain_buffers::TerrainBuffers;
use fparkan_x87::{ngi32::driver::Heap, terrain::packet_distance_on_stack, X87Stack};

fn word(heap: &Heap, address: u32, rva: u32) -> u32 {
    assert!(
        address != 0
            && address.is_multiple_of(4)
            && heap.mapped(address)
            && heap.mapped(address.wrapping_add(3)),
        "Terrain.dll RVA {rva:#x}: unavailable word at {address:#x}"
    );
    heap.word(address, rva)
}

// Terrain.dll 0x246a0, the distance callback at 0x25b75 on world-space vertices.
// The manager comes from CShade+10 (0x18aa0); the selected scene layer is the
// caller's 0x1eb70 row and its own eye is read at 0x24733..0x24740.
pub(super) fn packet_distance_for_camera(
    stack: &mut X87Stack,
    scratch: &mut u32,
    mxcsr: &mut u32,
    native: Option<(&Heap, &TerrainBuffers, &[u32; 197])>,
    static_eye: [u32; 3],
    queue: usize,
    vertex: [u32; 3],
) -> (u32, [u32; 3]) {
    let (layer, eye) = if let Some((heap, buffers, dispatch)) = native {
        let shade = buffers.shade_71f78;
        assert!(
            buffers.shade_flag_72048 != 0 && shade != 0,
            "Terrain.dll RVA 0x18aa0: missing CShade"
        );
        let manager = word(heap, shade.wrapping_add(0x10), 0x18aa0);
        assert!(
            manager != 0 && buffers.primitive_buffers.contains(&manager),
            "Terrain.dll RVA 0x18aa0: unknown primitive buffer {manager:#x}"
        );
        assert_eq!(
            word(heap, manager, 0x1eba8),
            0x10064df0,
            "Terrain.dll RVA 0x1eba8: invalid primitive buffer vtable"
        );
        let table = word(heap, manager.wrapping_add(0x1c), 0x1eba8);
        assert_ne!(
            table, 0,
            "Terrain.dll RVA 0x1eba8: missing scene layer table"
        );
        let row = queue as u32 + 5;
        let layer = word(heap, table.wrapping_add(row.wrapping_mul(4)), 0x1ebb5);
        assert!(
            layer != 0 && heap.blocks.contains_key(&layer),
            "Terrain.dll RVA 0x1ebb5: unknown layer {layer:#x}"
        );
        assert!(
            matches!(word(heap, layer, 0x25b6b), 0x10064d34 | 0x10064d04),
            "Terrain.dll RVA 0x25b6b: invalid sorted layer vtable"
        );
        let eye = [
            word(heap, layer.wrapping_add(0xc4), 0x24733),
            word(heap, layer.wrapping_add(0xc8), 0x24739),
            word(heap, layer.wrapping_add(0xcc), 0x24740),
        ];
        assert_eq!(
            dispatch[0x2c / 4],
            0x1001d6d0,
            "Terrain.dll RVA 0x24765: unsupported Ngi32 FastProc +0x2c"
        );
        (layer, eye)
    } else {
        (0, static_eye)
    };
    packet_distance_on_stack(stack, vertex, eye, scratch, mxcsr);
    (layer, eye)
}
