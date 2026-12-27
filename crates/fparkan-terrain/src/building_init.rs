//! Terrain.dll's initializer for the building's eight-byte array entries.

use fparkan_x87::ngi32::driver::Heap;

/// Terrain.dll RVA 0x379b0, initialize one array entry and return its address.
pub fn initialize_379b0(heap: &mut Heap, this: u32) -> u32 {
    for (address, value, rva) in [
        (this, 0, 0x379b2),
        (this.wrapping_add(4), u32::MAX - 1, 0x379b8),
    ] {
        heap.try_store_u32(address, value).unwrap_or_else(|at| {
            panic!("Terrain.dll RVA {rva:#x}: access to unmapped write address {at:#x}")
        });
    }
    this
}

#[cfg(test)]
#[path = "../../../tools/oracle/property.rs"]
mod property;

#[cfg(test)]
mod tests;
