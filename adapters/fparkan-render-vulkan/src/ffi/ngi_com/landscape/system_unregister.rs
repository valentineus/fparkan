//! Controlled World3D removal and ArealMap notification boundary.

use fparkan_x87::arealmap::system_update::{update_system_object_1fa20, SystemUpdateHost};
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::X87Stack;

const IMAGE: u32 = 0x1000_0000;

/// World3D.dll RVA 0x5fc2 calls the primary System interface.
fn notify_removed_system_5fc2<H: SystemUpdateHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    scene: u32,
    query_out: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    let table = heap.word(system, 0x5fc0);
    assert_eq!(
        heap.word(table.wrapping_add(0x10), 0x5fc2),
        IMAGE + 0x1fa20,
        "World3D.dll RVA 0x5fc2: unexpected System update"
    );
    update_system_object_1fa20(heap, stack, system, scene, query_out, IMAGE, host)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod loaded_building_tests;
