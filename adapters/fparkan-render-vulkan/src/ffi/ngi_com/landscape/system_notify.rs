//! Terrain's synchronous notification to the owned ArealMap System.

use fparkan_terrain::landscape::query_scene_10680;
use fparkan_world::registry::get_queue_5230;
use fparkan_x87::arealmap::system_owner::{system_message_1fe00, SystemMessageHost};
use fparkan_x87::ngi32::driver::Heap;

use crate::ffi::terrain_buffers::world::get_terrain_world_166a0;

use super::{Dx7, Ngi};

const IMAGE: u32 = 0x1000_0000;

struct SystemNotifyHost<'a> {
    dx7: &'a mut Dx7,
    queue_count: u32,
    queue: u32,
}

impl SystemMessageHost for SystemNotifyHost<'_> {
    fn query_scene(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        table: u32,
        id: u32,
        out: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(heap.word(scene, site), table);
        let mut value = heap.word(out, site);
        let result = query_scene_10680(heap, scene, id, &mut value, |outer, _, _| {
            panic!("ArealMap.dll RVA {site:#x}: unsupported outer scene {outer:#x}")
        });
        if result != 0 {
            heap.set_word(out, value, site);
        }
        result
    }

    fn get_world(&mut self, heap: &mut Heap, _: u32) -> u32 {
        get_terrain_world_166a0(heap, self.dx7, self.queue_count, self.queue)
    }

    fn get_queue(&mut self, _: &mut Heap, _: u32) -> u32 {
        get_queue_5230(self.queue_count, self.queue)
    }

    fn process_error(&mut self, _: &mut Heap, message: u32, site: u32) -> u32 {
        panic!("ArealMap.dll RVA {site:#x}: ngiProcessError({message:#x})")
    }
}

impl Ngi {
    // Terrain.dll RVA 0x13d21, the primary System's message 4 with argument 0.
    pub(in crate::ffi) fn notify_landscape_system_13d21_zero(&mut self, dx7: &mut Dx7, scene: u32) {
        let system = self.heap.word(scene.wrapping_add(0x7be8), 0x13d19);
        assert_eq!(
            self.heap.word(system, 0x13d1f),
            IMAGE + 0x39810,
            "Terrain.dll RVA 0x13d21: unknown System vtable"
        );
        let mut host = SystemNotifyHost {
            dx7,
            queue_count: self.queue_count_7951d0,
            queue: self.queue_7951f0,
        };
        system_message_1fe00(&mut self.heap, system, 4, 0, IMAGE, &mut host)
            .unwrap_or_else(|error| panic!("ArealMap.dll RVA {:#x}", error.0));
    }
}
