use super::arrays::area_refs::{insert_area_refs_28190, set_area_ref_size_4990};
use super::arrays::player_rows::{PlayerRowCall, PlayerRowMemory};
use super::player::event::system_area_count_20300;
use crate::ngi32::driver::Heap;

#[cfg(test)]
mod tests;

/// Packed type and subtype, then the area or world-object identifier.
pub type AreaReference = [u32; 2];

pub trait SystemLabelHost: PlayerRowMemory {
    fn zone_owner_21020(
        &mut self,
        heap: &mut Heap,
        system: u32,
        id: u32,
        site: u32,
    ) -> Result<u32, LabelError>;
    fn query_zone_303(
        &mut self,
        heap: &mut Heap,
        object: u32,
        table: u32,
        out: &mut u32,
        site: u32,
    ) -> Result<u32, LabelError>;
    fn zone_field(
        &mut self,
        heap: &mut Heap,
        zone: u32,
        table: u32,
        slot: u32,
        reference: AreaReference,
        site: u32,
    ) -> Result<u32, LabelError>;
    fn log_stream(&mut self, heap: &mut Heap, owner: u32, channel: u32, site: u32) -> u32;
    fn log_string(&mut self, heap: &mut Heap, stream: u32, text: u32, site: u32);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelError {
    Exception([u32; 6]),
    Unported(u32),
}

fn require_table(heap: &Heap, object: u32, expected: u32, site: u32) -> Result<(), LabelError> {
    if heap.word(object, site) != expected {
        return Err(LabelError::Unported(site));
    }
    Ok(())
}

fn row_at(heap: &Heap, system: u32, index: u32, site: u32) -> u32 {
    heap.word(system.wrapping_add(0x30), site)
        .wrapping_add(index.wrapping_mul(0x78))
}

fn aux_row_at(heap: &Heap, owner: u32, index: u32, site: u32) -> u32 {
    heap.word(owner.wrapping_add(0x3c), site)
        .wrapping_add(index.wrapping_mul(0xa0))
}

fn read_reference(heap: &Heap, address: u32, sites: [u32; 2]) -> AreaReference {
    [
        heap.word(address, sites[0]),
        heap.word(address.wrapping_add(4), sites[1]),
    ]
}

fn log_error(
    heap: &mut Heap,
    image: u32,
    text: u32,
    sites: [u32; 2],
    host: &mut impl SystemLabelHost,
) {
    let stream = host.log_stream(heap, image.wrapping_add(0x43420), 0, sites[0]);
    host.log_string(heap, stream, image.wrapping_add(text), sites[1]);
}

#[allow(clippy::too_many_arguments)]
fn call_world_zone(
    heap: &mut Heap,
    system: u32,
    reference: AreaReference,
    image: u32,
    slot: u32,
    sites: [u32; 6],
    host: &mut impl SystemLabelHost,
) -> Result<Option<u32>, LabelError> {
    require_table(heap, system, image.wrapping_add(0x39810), sites[0])?;
    let object = host.zone_owner_21020(heap, system, reference[1], sites[1])?;
    if object == 0 {
        return Ok(None);
    }
    let table = heap.word(object, sites[2]);
    // Both callers reuse their first argument as the query's output word.
    let mut zone = system;
    if host.query_zone_303(heap, object, table, &mut zone, sites[3])? == 0 {
        return Ok(None);
    }
    let table = heap.word(zone, sites[4]);
    host.zone_field(heap, zone, table, slot, reference, sites[5])
        .map(Some)
}

/// ArealMap.dll RVA 0x1e8c0. Resolve the link provider of an area reference.
pub fn system_area_provider_1e8c0(
    heap: &mut Heap,
    system: u32,
    reference: AreaReference,
    image: u32,
    host: &mut impl SystemLabelHost,
) -> Result<u32, LabelError> {
    let provider = match reference[0] & 0xf {
        1 => row_at(heap, system, reference[1], 0x1e91e).wrapping_add(0x28),
        2 => {
            let row = row_at(heap, system, reference[1], 0x1e980);
            let owner = heap.word(row.wrapping_add(0x4c), 0x1e983);
            aux_row_at(heap, owner, reference[0] >> 16, 0x1e98d).wrapping_add(0x30)
        }
        3 | 6 | 7 => {
            let Some(provider) = call_world_zone(
                heap,
                system,
                reference,
                image,
                0x58,
                [0x1e9b9, 0x1e9bb, 0x1e9c2, 0x1e9d0, 0x1e9dc, 0x1e9de],
                host,
            )?
            else {
                return Ok(0);
            };
            require_address(provider, 0x1e9e3)?
        }
        _ => return Ok(0),
    };
    if heap.word(provider.wrapping_add(0x10), 0x1e9e3) != reference[0]
        || heap.word(provider.wrapping_add(0x14), 0x1ea06) != reference[1]
    {
        log_error(heap, image, 0x3eba8, [0x1ea1c, 0x1ea23], host);
    }
    Ok(provider)
}

/// ArealMap.dll RVA 0x1ebe0. Resolve the writable label of an area reference.
pub fn system_area_label_1ebe0(
    heap: &mut Heap,
    system: u32,
    reference: AreaReference,
    image: u32,
    host: &mut impl SystemLabelHost,
) -> Result<u32, LabelError> {
    match reference[0] & 0xf {
        1 => Ok(row_at(heap, system, reference[1], 0x1ec3e).wrapping_add(0x24)),
        2 => {
            let row = row_at(heap, system, reference[1], 0x1ec9f);
            let owner = heap.word(row.wrapping_add(0x4c), 0x1eca2);
            Ok(aux_row_at(heap, owner, reference[0] >> 16, 0x1ecac).wrapping_add(0x2c))
        }
        3 | 6 | 7 => call_world_zone(
            heap,
            system,
            reference,
            image,
            0x60,
            [0x1ecd9, 0x1ecdb, 0x1ece7, 0x1ecf1, 0x1ecfe, 0x1ed00],
            host,
        )
        .map(|zone| zone.unwrap_or(0)),
        _ => Ok(0),
    }
}

fn require_address(address: u32, site: u32) -> Result<u32, LabelError> {
    if address == 0 {
        return Err(LabelError::Unported(site));
    }
    Ok(address)
}

/// ArealMap.dll RVA 0x1ee30. Label a directed connected region using the two
/// module-owned frontier arrays. `scratch` is the caller's mapped pair of stack words.
pub fn grow_linked_zone_1ee30(
    heap: &mut Heap,
    system: u32,
    seed: AreaReference,
    label: u32,
    scratch: u32,
    call: PlayerRowCall,
    host: &mut impl SystemLabelHost,
) -> Result<u32, LabelError> {
    let pending = call.image.wrapping_add(0x42fd0);
    let current = call.image.wrapping_add(0x42fe4);
    let system_vtable = call.image.wrapping_add(0x39810);
    let array_vtable = call.image.wrapping_add(0x39ae4);
    require_table(heap, system, system_vtable, 0x1ee41)?;
    let field = system_area_label_1ebe0(heap, system, seed, call.image, host)?;
    let field = require_address(field, 0x1ee4d)?;
    heap.set_word(field, label, 0x1ee4d);
    require_table(heap, current, array_vtable, 0x1ee4f)?;

    heap.set_word(scratch, seed[0], 0x1ee54);
    heap.set_word(scratch.wrapping_add(4), seed[1], 0x1ee54);
    heap.set_word(current.wrapping_add(4), 0, 0x1ee60);
    let mut eax = insert_area_refs_28190(heap, current, scratch, 1, u32::MAX, call, host)
        .map_err(LabelError::Exception)?;

    while (heap.word(current.wrapping_add(4), 0x1ee6d) as i32) > 0 {
        heap.set_word(pending.wrapping_add(4), 0, 0x1ee8b);
        let mut index = 0u32;
        while (index as i32) < (heap.word(current.wrapping_add(4), 0x1ef1e) as i32) {
            let rows = heap.word(current.wrapping_add(0xc), 0x1ee9d);
            require_table(heap, system, system_vtable, 0x1eeaa)?;
            let reference = read_reference(
                heap,
                rows.wrapping_add(index.wrapping_mul(8)),
                [0x1e8c6, 0x1e911],
            );
            let provider = system_area_provider_1e8c0(heap, system, reference, call.image, host)?;
            let provider = require_address(provider, 0x1eeb0)?;
            let count = heap.word(provider.wrapping_add(0x18), 0x1eeb0) as i32;
            if count > 0 {
                let mut link = heap.word(provider.wrapping_add(0x1c), 0x1eeb7);
                for _ in 0..count {
                    let target = read_reference(heap, link, [0x1eebc, 0x1eec4]);
                    heap.set_word(scratch, target[0], 0x1eec0);
                    heap.set_word(scratch.wrapping_add(4), target[1], 0x1eecb);
                    require_table(heap, system, system_vtable, 0x1eed1)?;
                    let field = system_area_label_1ebe0(heap, system, target, call.image, host)?;
                    let field = require_address(field, 0x1eed7)?;
                    let former = heap.word(field, 0x1eed7);
                    if former == u32::MAX {
                        require_table(heap, pending, array_vtable, 0x1eede)?;
                        heap.set_word(field, label, 0x1eef1);
                        insert_area_refs_28190(heap, pending, scratch, 1, u32::MAX, call, host)
                            .map_err(LabelError::Exception)?;
                    } else if former != label {
                        log_error(heap, call.image, 0x3ebc8, [0x1ef08, 0x1ef0f], host);
                    }
                    link = link.wrapping_add(0x10);
                }
            }
            index = index.wrapping_add(1);
        }

        let count = heap.word(pending.wrapping_add(4), 0x1ef30);
        let step = heap.word(pending.wrapping_add(0x10), 0x1ef36);
        require_table(heap, current, array_vtable, 0x1ef3b)?;
        heap.set_word(current.wrapping_add(0x10), step, 0x1ef47);
        eax = set_area_ref_size_4990(heap, current, count, call, host)
            .map_err(LabelError::Exception)?;
        let copied = heap.word(current.wrapping_add(4), 0x1ef4f) as i32;
        if copied > 0 {
            let mut to = heap.word(current.wrapping_add(0xc), 0x1ef59);
            let mut from = heap.word(pending.wrapping_add(0xc), 0x1ef5f);
            for _ in 0..copied {
                let kind = heap.word(from, 0x1ef6b);
                heap.set_word(to, kind, 0x1ef6e);
                let id = heap.word(from.wrapping_add(4), 0x1ef70);
                heap.set_word(to.wrapping_add(4), id, 0x1ef74);
                from = from.wrapping_add(8);
                to = to.wrapping_add(8);
            }
        }
    }
    Ok(eax)
}

/// ArealMap.dll RVA 0x1e790. Reset all system labels, then grow zones from the
/// unassigned rows in the order of the original system array.
pub fn label_system_areas_1e790(
    heap: &mut Heap,
    system: u32,
    scratch: u32,
    call: PlayerRowCall,
    host: &mut impl SystemLabelHost,
) -> Result<u32, LabelError> {
    let system_vtable = call.image.wrapping_add(0x39810);
    require_table(heap, system, system_vtable, 0x1e79e)?;
    let mut count = system_area_count_20300(heap, system);
    let mut index = 0u32;
    while (index as i32) < (count as i32) {
        let row = row_at(heap, system, index, 0x1e7a7);
        heap.set_word(row.wrapping_add(0x24), u32::MAX, 0x1e7ad);
        if heap.word(row.wrapping_add(0x48), 0x1e7b4) != 0 {
            let owner = heap.word(row.wrapping_add(0x4c), 0x1e7bb);
            let count = heap.word(owner.wrapping_add(0x34), 0x1e7be) as i32;
            if count > 0 {
                let mut aux = aux_row_at(heap, owner, 0, 0x1e7c5);
                for _ in 0..count {
                    heap.set_word(aux.wrapping_add(0x2c), u32::MAX, 0x1e7cb);
                    aux = aux.wrapping_add(0xa0);
                }
            }
        }
        index = index.wrapping_add(1);
        require_table(heap, system, system_vtable, 0x1e7e0)?;
        count = system_area_count_20300(heap, system);
    }

    require_table(heap, system, system_vtable, 0x1e7f2)?;
    let mut count = system_area_count_20300(heap, system);
    let mut index = 0u32;
    let mut label = 0u32;
    while (index as i32) < (count as i32) {
        let row = row_at(heap, system, index, 0x1e801);
        if heap.word(row.wrapping_add(0x48), 0x1e80b) != 0 {
            let owner = heap.word(row.wrapping_add(0x4c), 0x1e813);
            let mut subindex = 0u32;
            while (subindex as i32) < (heap.word(owner.wrapping_add(0x34), 0x1e818) as i32) {
                let aux = aux_row_at(heap, owner, subindex, 0x1e823);
                if heap.word(aux.wrapping_add(0x2c), 0x1e82a) == u32::MAX {
                    label = label.wrapping_add(1);
                    let seed = [0xfff2 | (subindex << 16), index];
                    grow_linked_zone_1ee30(heap, system, seed, label, scratch, call, host)?;
                }
                subindex = subindex.wrapping_add(1);
            }
        } else {
            let raw = heap.word(row.wrapping_add(4), 0x1e868);
            if heap.word(raw.wrapping_add(0x20), 0x1e86b) != 0
                && heap.word(row.wrapping_add(0x24), 0x1e872) == u32::MAX
            {
                label = label.wrapping_add(1);
                grow_linked_zone_1ee30(
                    heap,
                    system,
                    [0xffff_fff1, index],
                    label,
                    scratch,
                    call,
                    host,
                )?;
            }
        }
        index = index.wrapping_add(1);
        require_table(heap, system, system_vtable, 0x1e8ac)?;
        count = system_area_count_20300(heap, system);
    }
    Ok(count)
}
