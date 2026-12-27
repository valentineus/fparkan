use crate::ngi32::driver::Heap;
use crate::X87Stack;

use super::arrays::player_rows::PlayerRowCall;
use super::arrays::system_area_groups::{
    resize_primary_system_areas_27210, resize_secondary_system_areas_275d0,
};
use super::arrays::system_areas::SystemAreaMemory;

mod exception;
mod loader;
pub use exception::{
    copy_system_exception_2c9a0, destroy_system_exception_2ca00, format_system_exception_2ca10,
    handle_system_exception_1e67c, is_system_exception, SystemExceptionFormatHost,
    SystemExceptionFrame,
};
pub use loader::{load_system_1e0d0, SystemLoadCall, SystemLoadError, SystemLoadHost};

/// External calls used before the system loader binds its first area record.
#[allow(clippy::too_many_arguments)]
pub trait SystemResourceHost: SystemAreaMemory {
    fn open_map(&mut self, heap: &mut Heap, name: u32, site: u32) -> u32;
    fn find_type(&mut self, heap: &mut Heap, library: u32, table: u32, kind: u32, site: u32)
        -> u32;
    fn data(
        &mut self,
        heap: &mut Heap,
        library: u32,
        table: u32,
        index: u32,
        flags: u32,
        site: u32,
    ) -> u32;
    fn directory(&mut self, heap: &mut Heap, library: u32, table: u32, site: u32) -> u32;
    fn malloc_payload(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32;
    fn free_payload(&mut self, heap: &mut Heap, payload: u32, site: u32);
    fn copy_entry(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        library: u32,
        table: u32,
        index: u32,
        destination: u32,
        site: u32,
    ) -> u32;
    fn close_map(&mut self, heap: &mut Heap, library: u32, table: u32, site: u32);
    fn release_configuration(&mut self, heap: &mut Heap, owner: u32, table: u32, site: u32);
    fn log_stream(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        owner: u32,
        argument: u32,
        site: u32,
    ) -> u32;
    fn log_string(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        value: u32,
        site: u32,
    );
    fn process_error(&mut self, heap: &mut Heap, message: u32, site: u32);
}

/// The system owns this copy. The Ngi32 library is held separately at +0x1c.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemPayload {
    pub address: u32,
    pub bytes: u32,
    pub area_count: u32,
}

fn log_failure(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut impl SystemResourceHost,
    image: u32,
    lines: [(u32, u32, u32); 2],
    error: (u32, u32),
) {
    let owner = image.wrapping_add(0x43420);
    for (stream_site, string_site, offset) in lines {
        let stream = host.log_stream(heap, stack, owner, 0, stream_site);
        host.log_string(heap, stack, stream, image.wrapping_add(offset), string_site);
    }
    host.process_error(heap, image.wrapping_add(error.0), error.1);
}

fn clean_missing_entry(
    heap: &mut Heap,
    system: u32,
    image: u32,
    host: &mut impl SystemResourceHost,
) {
    for (offset, table_offset, site) in [(0x24, 0x39994, 0x1e199), (0x38, 0x3997c, 0x1e1a2)] {
        let group = system.wrapping_add(offset);
        assert_eq!(heap.word(group, site), image.wrapping_add(table_offset));
        // Both row tables have 0x2b30 at +4, the logical clear only.
        heap.set_word(group.wrapping_add(4), 0, 0x2b30);
    }
    let grid = system.wrapping_add(0x1b8);
    assert_eq!(heap.word(grid, 0x1e1ab), image.wrapping_add(0x39928));
    clear_owned_grid_25450(heap, grid, host);
    let library_slot = system.wrapping_add(0x1c);
    let library = heap.word(library_slot, 0x1e1ba);
    if library != 0 {
        let table = heap.word(library, 0x1e1c1);
        host.close_map(heap, library, table, 0x1e1c3);
        heap.set_word(library_slot, 0, 0x1e1c6);
    }
    let payload_slot = system.wrapping_add(0x20);
    let payload = heap.word(payload_slot, 0x1e1c9);
    if payload != 0 {
        host.free_payload(heap, payload, 0x1e1d1);
        heap.set_word(payload_slot, 0, 0x1e1d9);
    }
    let configuration_slot = system.wrapping_add(0x234);
    let configuration = heap.word(configuration_slot, 0x1e1dc);
    if configuration != 0 {
        let table = heap.word(configuration, 0x1e1ea);
        host.release_configuration(heap, configuration, table, 0x1e1ec);
        heap.set_word(configuration_slot, 0, 0x1e1ef);
    }
}

/// ArealMap.dll RVA 0x25450. Clear the descriptor grid and keep the borrowed
/// source address in the adjacent system field.
pub fn clear_owned_grid_25450(
    heap: &mut Heap,
    this: u32,
    memory: &mut impl SystemAreaMemory,
) -> u32 {
    let slot = this.wrapping_add(0xc);
    let old = heap.word(slot, 0x25453);
    let eax = if old == 0 {
        0
    } else {
        memory.delete(heap, old, 0x2545b)
    };
    heap.set_word(slot, 0, 0x25463);
    heap.set_word(this.wrapping_add(4), 0, 0x2546a);
    heap.set_word(this.wrapping_add(8), 0, 0x25471);
    eax
}

/// ArealMap.dll 0x1e0d0 @0x1e102–0x1e29f. Open the type-12 map, allocate both
/// area arrays and give the system a writable copy of the resource payload.
pub fn load_system_payload_1e102(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    name: u32,
    call: PlayerRowCall,
    host: &mut impl SystemResourceHost,
) -> Result<Option<SystemPayload>, [u32; 6]> {
    let library_slot = system.wrapping_add(0x1c);
    let library = host.open_map(heap, name, 0x1e102);
    heap.set_word(library_slot, library, 0x1e10b);
    if library == 0 {
        log_failure(
            heap,
            stack,
            host,
            call.image,
            [(0x1e116, 0x1e122, 0x3e908), (0x1e12d, 0x1e139, 0x3e934)],
            (0x3e954, 0x1e143),
        );
        return Ok(None);
    }

    let table = heap.word(library, 0x1e14d);
    let index = host.find_type(heap, library, table, 12, 0x1e152);
    if index == u32::MAX {
        log_failure(
            heap,
            stack,
            host,
            call.image,
            [(0x1e167, 0x1e173, 0x3e988), (0x1e17e, 0x1e18a, 0x3e9bc)],
            (0x3e9dc, 0x1e194),
        );
        clean_missing_entry(heap, system, call.image, host);
        return Ok(None);
    }

    let table = heap.word(library, 0x1e1fa);
    if host.data(heap, library, table, index, 0, 0x1e1fe) == 0 {
        log_failure(
            heap,
            stack,
            host,
            call.image,
            [(0x1e20e, 0x1e21a, 0x3ea10), (0x1e225, 0x1e231, 0x3ea48)],
            (0x3ea68, 0x1e23b),
        );
        let table = heap.word(library, 0x1e240);
        host.close_map(heap, library, table, 0x1e244);
        heap.set_word(library_slot, 0, 0x1e247);
        return Ok(None);
    }

    let table = heap.word(library, 0x1e24f);
    let count_directory = host.directory(heap, library, table, 0x1e252);
    let table = heap.word(library, 0x1e258);
    let entry = index.wrapping_shl(6);
    let area_count = heap.word(count_directory.wrapping_add(entry).wrapping_add(4), 0x1e25e);
    let size_directory = host.directory(heap, library, table, 0x1e265);
    let bytes = heap.word(
        size_directory.wrapping_add(entry).wrapping_add(0xc),
        0x1e268,
    );
    let primary = system.wrapping_add(0x24);
    assert_eq!(
        heap.word(primary, 0x1e26f),
        call.image.wrapping_add(0x39994)
    );
    resize_primary_system_areas_27210(heap, primary, area_count, call, host)?;
    let secondary = system.wrapping_add(0x38);
    assert_eq!(
        heap.word(secondary, 0x1e27c),
        call.image.wrapping_add(0x3997c)
    );
    resize_secondary_system_areas_275d0(heap, secondary, area_count, call, host)?;
    let address = host.malloc_payload(heap, bytes, 0x1e287);
    let library = heap.word(library_slot, 0x1e294);
    let table = heap.word(library, 0x1e299);
    heap.set_word(system.wrapping_add(0x20), address, 0x1e29c);
    host.copy_entry(heap, stack, library, table, index, address, 0x1e29f);
    Ok(Some(SystemPayload {
        address,
        bytes,
        area_count,
    }))
}

#[cfg(test)]
mod tests;
