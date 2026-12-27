//! Terrain's owned Control collision manager.

use std::sync::Arc;

use fparkan_terrain::landscape::query_scene_10680;
use fparkan_world::registry::get_queue_5230;
use fparkan_x87::control::collision_manager::{
    create_coll_manager_325d0,
    lifetime::{destroy_1d5d0, release_1cdf0},
    message::{message_1ce00, query_2fd80},
    query_1cdb0,
};
use fparkan_x87::ngi32::driver::{delete_block, new_block, Heap};

use super::{Dx7, Ngi};

const IMAGE: u32 = 0x1000_0000;

fn trace_enabled() -> bool {
    std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref() == Some(std::ffi::OsStr::new("1"))
}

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
    if trace_enabled() {
        let coll = heap.word(owner.wrapping_add(0x7bf0), 0xedbf);
        eprintln!(
            "ngi32_coverage terrain_coll_lifecycle phase=create scene={scene:08x} coll={coll:08x} owner={owner:08x} mapped={}",
            heap.mapped(coll)
        );
    }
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
    if trace_enabled() {
        let owner = scene.wrapping_sub(4);
        eprintln!(
            "ngi32_coverage terrain_coll_lifecycle phase=free scene={scene:08x} coll={coll:08x} owner={owner:08x} mapped={}",
            heap.mapped(coll)
        );
    }
}

impl Ngi {
    /// Terrain.dll +0x13d32, notify the owned Coll interface.
    pub(in crate::ffi) fn notify_landscape_coll_13d32(&mut self, scene: u32, arg: u32) {
        let coll = self.heap.word(scene.wrapping_add(0x7bec), 0x13d24);
        let count = self.queue_count_7951d0;
        let queue = self.queue_7951f0;
        let mut eax = 0;
        with_slots(
            &mut self.heap,
            [(0x3c180, 0x1ce00), (0x3c178, 0x2fd80), (0x3c170, 0x1cdb0)],
            |heap| {
                let table = heap.word(coll, 0x13d30);
                assert_eq!(
                    table,
                    IMAGE + 0x3c178,
                    "Terrain.dll RVA 0x13d30: unknown Coll"
                );
                assert_eq!(heap.word(table.wrapping_add(8), 0x13d32), IMAGE + 0x1ce00);
                eax = message_1ce00(
                    heap,
                    coll,
                    table,
                    4,
                    arg,
                    |heap, receiver, table, id, out, site| {
                        assert_eq!(heap.word(table, site), IMAGE + 0x2fd80);
                        query_2fd80(
                            heap,
                            receiver,
                            id,
                            out,
                            |heap, target, table, id, out, site| {
                                if target == coll.wrapping_add(4) {
                                    assert_eq!(heap.word(table, site), IMAGE + 0x1cdb0);
                                    return query_1cdb0(heap, target, id, out);
                                }
                                assert_eq!(
                                    target, scene,
                                    "Control.dll RVA {site:#x}: unknown Coll scene"
                                );
                                assert_eq!(table, 0x1006_4474);
                                let mut value = 0;
                                let result = query_scene_10680(
                                    heap,
                                    target,
                                    id,
                                    &mut value,
                                    |outer, _, _| {
                                        panic!("Terrain.dll RVA 0x10680: unsupported outer scene {outer:#x}")
                                    },
                                );
                                if result != 0 {
                                    heap.set_word(out, value, site);
                                }
                                result
                            },
                        )
                    },
                    |_| get_queue_5230(count, queue),
                );
            },
        );
        if trace_enabled() {
            let word = |offset| self.heap.word(coll.wrapping_add(offset), 0x13d32);
            let [scene_q, qi17, qi11, cached_queue] = [0x0c, 0x10, 0x14, 0x18].map(word);
            let phase = if arg == 0 { "init" } else { "update" };
            let queue_owner = get_queue_5230(count, queue);
            eprintln!(
                "ngi32_coverage terrain_coll_notify phase={phase} scene={scene:08x} coll={coll:08x} arg={arg:08x} eax={eax:08x} scene_q={scene_q:08x} qi17={qi17:08x} qi11={qi11:08x} queue={cached_queue:08x} queue_owner={queue_owner:08x}"
            );
        }
    }
}
