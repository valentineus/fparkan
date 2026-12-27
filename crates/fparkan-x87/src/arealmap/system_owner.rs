use crate::ngi32::driver::Heap;

use super::system_resource::{clear_owned_grid_25450, SystemResourceHost};

mod bounds;
mod bounds_array;
mod build_dat;
mod constructor;
mod constructor_parts;
mod destructor;
#[cfg(test)]
mod leaves;
mod message;
mod string_delete;
mod unwind;

pub use bounds::{system_finalize_24af0, SystemBoundsHost, SystemMessageCall};
pub use bounds_array::resize_system_bounds_array_42d0;
pub use build_dat::{load_build_dat_1d34e, BuildDatHost, BUILD_DAT_CATEGORIES};
pub use constructor::construct_system_1cfb0;
pub use destructor::delete_system_24cd0;
pub use message::{
    system_message_1fe00, system_secondary_message_2b0b0, SystemMessageError, SystemMessageHost,
};
pub use string_delete::delete_strings_03510;

/// The System owner deleting slot, `ArealMap.dll` RVA 0x24cd0.
pub trait SystemReleaseHost: SystemResourceHost {
    fn delete_system(&mut self, heap: &mut Heap, system: u32, flags: u32, site: u32);
}

struct ResourceSites {
    clear: [u32; 3],
    library: [u32; 4],
    payload: [u32; 3],
    configuration: [u32; 4],
}

const RELEASE_SITES: ResourceSites = ResourceSites {
    clear: [0x20d89, 0x20d92, 0x20da1],
    library: [0x20da4, 0x20dab, 0x20dad, 0x20db0],
    payload: [0x20db7, 0x20dbf, 0x20dc7],
    configuration: [0x20dce, 0x20dd8, 0x20dda, 0x20ddd],
};

const DESTRUCTOR_SITES: ResourceSites = ResourceSites {
    clear: [0x1d5a7, 0x1d5b4, 0x1d5c5],
    library: [0x1d5c8, 0x1d5d1, 0x1d5d3, 0x1d5d6],
    payload: [0x1d5d9, 0x1d5e1, 0x1d5e9],
    configuration: [0x1d5ec, 0x1d5f6, 0x1d5f8, 0x1d5fb],
};

fn clear_system_resources(
    heap: &mut Heap,
    system: u32,
    image: u32,
    sites: &ResourceSites,
    host: &mut impl SystemResourceHost,
) {
    let [primary, secondary, grid_site] = sites.clear;
    for (offset, table, site) in [(0x24, 0x39994, primary), (0x38, 0x3997c, secondary)] {
        let group = system.wrapping_add(offset);
        assert_eq!(
            heap.word(group, site),
            image.wrapping_add(table),
            "ArealMap.dll RVA {site:#x}: unsupported system array vtable"
        );
        heap.set_word(group.wrapping_add(4), 0, 0x2b30);
    }
    let grid = system.wrapping_add(0x1b8);
    assert_eq!(
        heap.word(grid, grid_site),
        image.wrapping_add(0x39928),
        "ArealMap.dll RVA {grid_site:#x}: unsupported system grid vtable"
    );
    clear_owned_grid_25450(heap, grid, host);

    let library_slot = system.wrapping_add(0x1c);
    let [load, vtable, close, clear] = sites.library;
    let library = heap.word(library_slot, load);
    if library != 0 {
        let table = heap.word(library, vtable);
        host.close_map(heap, library, table, close);
        heap.set_word(library_slot, 0, clear);
    }
    let payload_slot = system.wrapping_add(0x20);
    let [load, free, clear] = sites.payload;
    let payload = heap.word(payload_slot, load);
    if payload != 0 {
        host.free_payload(heap, payload, free);
        heap.set_word(payload_slot, 0, clear);
    }
    let configuration_slot = system.wrapping_add(0x234);
    let [load, vtable, release, clear] = sites.configuration;
    let configuration = heap.word(configuration_slot, load);
    if configuration != 0 {
        let table = heap.word(configuration, vtable);
        host.release_configuration(heap, configuration, table, release);
        heap.set_word(configuration_slot, 0, clear);
    }
}

/// ArealMap.dll RVA 0x20d80. Clear the three groups, release the map and
/// configuration, then run the owner deleting slot with flag 1.
pub fn release_system_20d80(
    heap: &mut Heap,
    system: u32,
    image: u32,
    host: &mut impl SystemReleaseHost,
) -> u32 {
    clear_system_resources(heap, system, image, &RELEASE_SITES, host);
    assert_eq!(
        heap.word(system, 0x20de7),
        image.wrapping_add(0x39810),
        "ArealMap.dll RVA 0x20ded: unsupported system owner vtable"
    );
    host.delete_system(heap, system, 1, 0x20ded);
    0
}
