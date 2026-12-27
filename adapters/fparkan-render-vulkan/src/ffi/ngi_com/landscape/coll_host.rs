//! Terrain's owned Control collision manager.

use std::sync::Arc;

use fparkan_x87::control::collision_manager::{
    create_coll_manager_325d0,
    lifetime::{destroy_1d5d0, release_1cdf0},
    query_1cdb0,
};
use fparkan_x87::ngi32::driver::{delete_block, new_block, Heap};

use super::Dx7;

const IMAGE: u32 = 0x1000_0000;

#[cfg(test)]
mod tests;

fn with_slots<const N: usize>(
    heap: &mut Heap,
    slots: [(u32, u32); N],
    call: impl FnOnce(&mut Heap),
) {
    let mut added = [0; N];
    let mut count = 0;
    for (slot, method) in slots {
        let address = IMAGE + slot;
        if !heap.mapped(address) {
            heap.map_module(address, Arc::from((IMAGE + method).to_le_bytes()));
            added[count] = address;
            count += 1;
        } else {
            assert_eq!(
                heap.word(address, 0),
                IMAGE + method,
                "conflicting Control table slot"
            );
        }
    }
    call(heap);
    for address in &added[..count] {
        heap.modules.remove(address);
    }
}

// Terrain.dll +0xedaa..0xedbf. Query the factory's secondary interface.
pub(super) fn create_edaa(heap: &mut Heap, dx7: &mut Dx7, owner: u32, scene: u32) {
    let secondary = create_coll_manager_325d0(heap, scene, IMAGE, |heap, size, site| {
        new_block(heap, dx7, size, site)
    });
    assert_ne!(secondary, 0, "Terrain.dll RVA 0xedaf: null Coll interface");
    with_slots(heap, [(0x3c170, 0x1cdb0)], |heap| {
        let table = heap.word(secondary, 0xedaf);
        assert_eq!(heap.word(table, 0xedbf), IMAGE + 0x1cdb0);
        assert_ne!(
            query_1cdb0(heap, secondary, 0x203, owner.wrapping_add(0x7bf0)),
            0,
            "Terrain.dll RVA 0xedd4: Coll query failed"
        );
    });
}

// Terrain.dll +0x100ab..0x100b3. Release the queried primary interface.
pub(super) fn release_100b3(heap: &mut Heap, dx7: &mut Dx7, scene: u32) {
    let coll = heap.word(scene.wrapping_add(0x7bec), 0x100ab);
    with_slots(heap, [(0x3c17c, 0x1cdf0), (0x3c198, 0x1d5d0)], |heap| {
        let table = heap.word(coll, 0x100b1);
        assert_eq!(
            heap.word(table.wrapping_add(4), 0x100b3),
            IMAGE + 0x1cdf0,
            "Terrain.dll RVA 0x100b3: unknown Coll release"
        );
        release_1cdf0(heap, coll, |heap, this, table, flags, site| {
            assert_eq!(heap.word(table.wrapping_add(0x20), site), IMAGE + 0x1d5d0);
            destroy_1d5d0(heap, this, flags, IMAGE, |heap, address, site| {
                delete_block(heap, dx7, address, site);
            });
        });
    });
}
