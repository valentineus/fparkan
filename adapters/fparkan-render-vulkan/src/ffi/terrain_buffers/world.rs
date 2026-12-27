//! Terrain World acquisition and the World3D owning reference.

use std::sync::Arc;

use fparkan_world::registry::get_queue_5230;
use fparkan_x87::ngi32::driver::{delete_block, new_block, Heap};
use fparkan_x87::terrain::world::{get_world_166a0, release_world_167d0};

use super::components::TERRAIN;
use super::{Dx7, Ngi};

pub(in crate::ffi) mod ray;

const WORLD_TABLE: u32 = TERRAIN + 0x64628;
const WORLD_SLOT: u32 = TERRAIN + 0x71a80;

// The two .data words start at zero when Terrain is loaded. Keep the slot
// after release, as the original retains its old pointer until the next get.
fn map_terrain_world(heap: &mut Heap) {
    if !heap.mapped(WORLD_SLOT) {
        assert!(!heap.mapped(WORLD_SLOT + 4));
        heap.blocks.insert(WORLD_SLOT, vec![0, 0]);
    }
    if !heap.mapped(WORLD_TABLE) {
        // Terrain.dll's World table at +0x64628, through its last method.
        let table: Vec<u8> = [
            TERRAIN + 0x16780,
            TERRAIN + 0x167d0,
            TERRAIN + 0x121f0,
            TERRAIN + 0x174b0,
            TERRAIN + 0x17ac0,
            TERRAIN + 0x17ad0,
            TERRAIN + 0x16800,
            TERRAIN + 0x16950,
            TERRAIN + 0x171d0,
            TERRAIN + 0x176e0,
            TERRAIN + 0x17ae0,
            TERRAIN + 0x17500,
            TERRAIN + 0x16d70,
        ]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
        heap.map_module(WORLD_TABLE, Arc::from(table));
    }
}

// Terrain.dll RVA 0x166a0, shared by CShade, System and World3D.
pub(in crate::ffi) fn get_terrain_world_166a0(
    heap: &mut Heap,
    dx7: &mut Dx7,
    queue_count: u32,
    queue: u32,
) -> u32 {
    map_terrain_world(heap);
    get_world_166a0(
        heap,
        TERRAIN,
        |heap, bytes, rva| new_block(heap, dx7, bytes, rva),
        |_| get_queue_5230(queue_count, queue),
    )
}

impl Ngi {
    // Terrain.dll RVA 0x166a0. CShade and World3D call the same singleton.
    pub(in crate::ffi) fn terrain_get_world_166a0(&mut self, dx7: &mut Dx7) -> u32 {
        let count = self.queue_count_7951d0;
        let queue = self.queue_7951f0;
        get_terrain_world_166a0(&mut self.heap, dx7, count, queue)
    }

    // World3D.dll RVA 0x14198, with the owning reference stored @0x1419d.
    pub(in crate::ffi) fn acquire_terrain_world_14198(&mut self, dx7: &mut Dx7) {
        let world = self.terrain_get_world_166a0(dx7);
        self.world_7951a4 = world;
    }

    // World3D.dll RVA 0x144d6..0x144fd, before component unloading.
    pub(in crate::ffi) fn close_terrain_world_144fa(&mut self, dx7: &mut Dx7) {
        let world = self.world_7951a4;
        self.world_renderer = 0;
        if world == 0 {
            return;
        }
        let table = self.heap.word(world, 0x144f8);
        assert_eq!(
            table, WORLD_TABLE,
            "World3D.dll RVA 0x144f8: unknown world table"
        );
        assert_eq!(
            self.heap.word(table + 4, 0x144fa),
            TERRAIN + 0x167d0,
            "World3D.dll RVA 0x144fa: unknown world release"
        );
        release_world_167d0(&mut self.heap, world, TERRAIN, 0, |heap, address, rva| {
            delete_block(heap, dx7, address, rva);
            0
        });
        self.world_7951a4 = 0;
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod detached_support_tests;
