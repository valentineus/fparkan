//! Terrain's owned Effect manager, created before the System.

use fparkan_fx::manager::lifetime::{release_3d20, LifetimeHost};
use fparkan_fx::manager::transforms::TransformError;
use fparkan_fx::manager::{create_fx_manager_140c0, query_3ca0};
use fparkan_x87::ngi32::driver::{delete_block, Heap};
use std::sync::Arc;

use super::Dx7;

pub(super) const EFFECT_IMAGE: u32 = 0x1000_0000;

const EFFECT_SLOTS: [(u32, u32); 4] = [
    (0x1e470, 0x3ca0),
    (0x1e47c, 0x3d20),
    (0x1e4c0, 0x4d50),
    (0x1e4c8, 0x3bd0),
];

fn map_effect_manager_slots(heap: &mut Heap) {
    for (slot, method) in EFFECT_SLOTS {
        let address = EFFECT_IMAGE + slot;
        if !heap.mapped(address) {
            heap.map_module(address, Arc::from((EFFECT_IMAGE + method).to_le_bytes()));
        }
    }
}

/// Terrain.dll RVA 0xede6..0xedfb. Create the secondary Effect interface,
/// then query its primary owner into the landscape's +0x7be8 field.
pub(super) fn create_landscape_effect_ede6(
    heap: &mut Heap,
    landscape: u32,
    scene: u32,
    allocate: impl FnOnce(&mut Heap, u32, u32) -> u32,
) {
    map_effect_manager_slots(heap);
    let secondary = create_fx_manager_140c0(heap, 0, 0, scene, EFFECT_IMAGE, allocate);
    assert_ne!(
        secondary, 0,
        "Terrain.dll RVA 0xedeb: access to null Effect interface"
    );
    let table = heap.word(secondary, 0xedeb);
    assert_eq!(
        heap.word(table, 0xedfb),
        EFFECT_IMAGE + 0x3ca0,
        "Terrain.dll RVA 0xedfb: unknown Effect query"
    );
    let result = query_3ca0(heap, secondary, 0x13, landscape.wrapping_add(0x7be8));
    assert_ne!(result, 0, "Terrain.dll RVA 0xee10: Effect query failed");
}

struct EffectLifetimeHost<'a> {
    dx7: &'a mut Dx7,
}

impl LifetimeHost for EffectLifetimeHost<'_> {
    fn delete_instance(
        &mut self,
        _: &mut Heap,
        _: u32,
        method: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, TransformError> {
        // A nonempty manager needs the instance's actual deleting destructor.
        Err(TransformError::Call {
            rva: site,
            address: method,
        })
    }

    fn free(&mut self, heap: &mut Heap, address: u32, site: u32) -> Result<(), TransformError> {
        delete_block(heap, self.dx7, address, site);
        Ok(())
    }
}

/// Terrain.dll RVA 0x1008a..0x10092. Release the primary Effect interface.
pub(super) fn delete_landscape_effect_10092(heap: &mut Heap, dx7: &mut Dx7, scene: u32) {
    let effect = heap.word(scene.wrapping_add(0x7be4), 0x1008a);
    assert_ne!(effect, 0, "Terrain.dll RVA 0x10090: null Effect interface");
    let table = heap.word(effect, 0x10090);
    assert_eq!(
        heap.word(table.wrapping_add(4), 0x10092),
        EFFECT_IMAGE + 0x3d20,
        "Terrain.dll RVA 0x10092: unknown Effect interface"
    );
    release_3d20(heap, effect, EFFECT_IMAGE, &mut EffectLifetimeHost { dx7 })
        .unwrap_or_else(|error| panic!("{error}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANDSCAPE: u32 = 0x1000_0000;
    const EFFECT: u32 = 0x2000_0000;

    #[test]
    fn creation_publishes_the_primary_interface_and_preserves_neighbors() {
        let mut heap = Heap::default();
        heap.blocks.insert(LANDSCAPE, vec![0xbaad_f00d; 0x7bf0 / 4]);
        let before = heap.blocks[&LANDSCAPE].clone();
        let mut calls = Vec::new();
        create_landscape_effect_ede6(&mut heap, LANDSCAPE, LANDSCAPE + 4, |heap, bytes, rva| {
            calls.push((bytes, rva));
            heap.blocks.insert(EFFECT, vec![0xbaad_f00d; 0xb8 / 4]);
            EFFECT
        });
        assert_eq!(calls, [(0xb8, 0x140c5)]);
        let mut expected = before;
        expected[0x7be8 / 4] = EFFECT;
        assert_eq!(heap.blocks[&LANDSCAPE], expected);
        assert_eq!(heap.word(EFFECT, 0), EFFECT_IMAGE + 0x1e478);
        assert_eq!(heap.word(EFFECT + 4, 0), EFFECT_IMAGE + 0x1e470);
        assert_eq!(heap.word(EFFECT + 8, 0), LANDSCAPE + 4);
    }

    #[test]
    #[should_panic(expected = "Terrain.dll RVA 0xedeb")]
    fn allocation_failure_reaches_the_native_null_interface_read() {
        create_landscape_effect_ede6(&mut Heap::default(), LANDSCAPE, LANDSCAPE + 4, |_, _, _| 0);
    }

    #[test]
    fn release_uses_the_effect_slot_and_preserves_adjacent_interfaces() {
        use crate::ffi::dx7_tests::started_textures;
        use fparkan_x87::ngi32::driver::new_block;

        for alternate in [false, true] {
            let (mut dx7, mut ngi) = started_textures();
            let base = 0x3800_0000;
            let scene = base + 4;
            let mut words = vec![0xa5a5_a5a5; 0x7c00 / 4];
            words[0x7be4 / 4] = 0x1111_1111;
            words[0x7bec / 4] = 0x2222_2222;
            ngi.heap.blocks.insert(base, words);
            create_landscape_effect_ede6(&mut ngi.heap, base, scene, |heap, size, site| {
                new_block(heap, &mut dx7, size, site)
            });
            let effect = ngi.heap.word(base + 0x7be8, 0);
            assert!(ngi.heap.mapped(effect));
            if alternate {
                let table = 0x3900_0000;
                let mut slots = vec![0; 21];
                slots[1] = EFFECT_IMAGE + 0x3d20;
                slots[20] = EFFECT_IMAGE + 0x3bd0;
                ngi.heap.blocks.insert(table, slots);
                ngi.heap.set_word(effect, table, 0);
            }
            let before = ngi.heap.blocks[&base].clone();
            delete_landscape_effect_10092(&mut ngi.heap, &mut dx7, scene);
            assert!(!ngi.heap.mapped(effect));
            assert_eq!(ngi.heap.blocks[&base], before);
            assert_eq!(ngi.heap.word(base + 0x7be4, 0), 0x1111_1111);
            assert_eq!(ngi.heap.word(base + 0x7bec, 0), 0x2222_2222);
        }
    }
}
