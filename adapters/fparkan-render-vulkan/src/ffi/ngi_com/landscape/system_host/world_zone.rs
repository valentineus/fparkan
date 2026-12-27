//! The interface calls made while resolving a System's world-zone references.

use fparkan_msh::animesh_scene::query::{query_interface_1320, query_secondary_12d0};
use fparkan_terrain::building_query::{
    query_339f0, query_33ab0_with_sites, BUILDING_TABLE, SCENE_TABLE,
};
use fparkan_terrain::landscape::query_landscape_106d0;
use fparkan_x87::arealmap::hallway::{
    query_aab0, query_ab10, zone_label_bc60, zone_provider_bad0, PRIMARY_TABLE, SECONDARY_TABLE,
};
use fparkan_x87::arealmap::system_labels::{AreaReference, LabelError};
use fparkan_x87::behavior::query::{query_local_5700, query_owner_56d0};
use fparkan_x87::ngi32::driver::Heap;

const ANIMESH_SECONDARY: u32 = 0x1002_01cc;
const ANIMESH_PRIMARY: u32 = 0x1002_01d4;
const BEHAVIOR_PRIMARY: u32 = 0x1005_9250;
const BEHAVIOR_EMBEDDED: u32 = 0x1005_9204;
const LANDSCAPE_SCENE: u32 = 0x1006_4474;
const LANDSCAPE_PRIMARY: u32 = 0x1006_44d0;

// The port stores only the accessed words of these read-only image tables.
// Existing mappings remain authoritative, including test-supplied tables.
fn map_table(heap: &mut Heap, table: u32) {
    let slots: &[(u32, u32)] = match table {
        BUILDING_TABLE => &[(0, 0x1003_3ab0)],
        SCENE_TABLE => &[(0, 0x1003_39f0)],
        ANIMESH_SECONDARY => &[(0, 0x1000_12d0)],
        ANIMESH_PRIMARY => &[(0, 0x1000_1320)],
        BEHAVIOR_PRIMARY => &[(0, 0x1000_56d0)],
        BEHAVIOR_EMBEDDED => &[(0, 0x1000_5700)],
        SECONDARY_TABLE => &[(0, 0x1000_ab10), (0x58, 0x1000_bad0), (0x60, 0x1000_bc60)],
        PRIMARY_TABLE => &[(0, 0x1000_aab0)],
        LANDSCAPE_SCENE => &[(0, 0x1001_0680)],
        LANDSCAPE_PRIMARY => &[(0, 0x1001_06d0)],
        _ => &[],
    };
    for &(offset, method) in slots {
        let address = table.wrapping_add(offset);
        if !heap.mapped(address) {
            heap.map_module(address, method.to_le_bytes().to_vec().into());
        }
    }
}

pub(super) fn initialize_tables(heap: &mut Heap) {
    for table in [
        BUILDING_TABLE,
        SCENE_TABLE,
        ANIMESH_SECONDARY,
        ANIMESH_PRIMARY,
        BEHAVIOR_PRIMARY,
        BEHAVIOR_EMBEDDED,
        SECONDARY_TABLE,
        PRIMARY_TABLE,
        LANDSCAPE_SCENE,
        LANDSCAPE_PRIMARY,
    ] {
        map_table(heap, table);
    }
}

fn query_method(heap: &Heap, table: u32, site: u32) -> Result<u32, LabelError> {
    if !heap.mapped(table) {
        return Err(LabelError::Unported(site));
    }
    Ok(heap.word(table, site))
}

pub(super) fn query(
    heap: &mut Heap,
    object: u32,
    method: u32,
    iid: u32,
    out: &mut u32,
    site: u32,
) -> Result<u32, LabelError> {
    match method {
        0x1003_39f0 => {
            let mut error = None;
            let eax = query_339f0(
                heap,
                object,
                iid,
                out,
                |heap, receiver, method, iid, out| match query(
                    heap, receiver, method, iid, out, 0x33a78,
                ) {
                    Ok(eax) => eax,
                    Err(err) => {
                        error = Some(err);
                        0
                    }
                },
            );
            error.map_or(Ok(eax), Err)
        }
        0x1001_06d0 => Ok(query_landscape_106d0(heap, object, iid, out)),
        0x1003_3ab0 => {
            let mut error = None;
            let eax = query_33ab0_with_sites(
                heap,
                object,
                iid,
                out,
                |heap, receiver, method, iid, out, callsite| match query(
                    heap, receiver, method, iid, out, callsite,
                ) {
                    Ok(eax) => eax,
                    Err(err) => {
                        error = Some(err);
                        0
                    }
                },
            );
            error.map_or(Ok(eax), Err)
        }
        0x1000_12d0 => query_secondary_12d0(iid, out, |offset| {
            Ok(heap.word(object.wrapping_add(offset), 0x12e5))
        }),
        0x1000_1320 => {
            let outer = heap.word(object.wrapping_add(4), 0x1320);
            if outer != 0 && iid != 0x15 {
                let table = heap.word(outer, 0x1336);
                let method = query_method(heap, table, 0x1336)?;
                return query(heap, outer, method, iid, out, 0x1336);
            }
            query_interface_1320(
                0,
                iid,
                out,
                |offset| Ok(heap.word(object.wrapping_add(offset), 0x1350)),
                |_, _, _| unreachable!(),
            )
        }
        0x1000_56d0 => {
            let outer = heap.word(object.wrapping_add(0x58), 0x56d0);
            query_owner_56d0(
                heap,
                object,
                iid,
                out,
                |heap, receiver, method, iid, out| {
                    query(
                        heap,
                        receiver,
                        method,
                        iid,
                        out,
                        if outer == 0 { 0x56f2 } else { 0x56e1 },
                    )
                },
            )
        }
        0x1000_5700 => Ok(query_local_5700(object, iid, out)),
        0x1000_aab0 => Ok(query_aab0(object, iid, out)),
        0x1000_ab10 => {
            let outer = heap.word(object.wrapping_add(8), 0xab10);
            let mut error = None;
            let eax = query_ab10(
                heap,
                object,
                iid,
                out,
                |heap, receiver, method, iid, out| match query(
                    heap,
                    receiver,
                    method,
                    iid,
                    out,
                    if outer == 0 { 0xab32 } else { 0xab21 },
                ) {
                    Ok(eax) => eax,
                    Err(err) => {
                        error = Some(err);
                        0
                    }
                },
            );
            error.map_or(Ok(eax), Err)
        }
        0x1001_0680 => {
            let outer = heap.word(object.wrapping_add(0x270), 0x10680);
            if outer != 0 {
                let table = heap.word(outer, 0x1068f);
                let method = query_method(heap, table, 0x10694)?;
                return query(heap, outer, method, iid, out, 0x10694);
            }
            let base = object.wrapping_sub(4);
            let table = heap.word(base, 0x1069e);
            let method = query_method(heap, table, 0x106a5)?;
            if method == 0x1001_06d0 {
                Ok(query_landscape_106d0(heap, base, iid, out))
            } else {
                query(heap, base, method, iid, out, 0x106a5)
            }
        }
        _ => Err(LabelError::Unported(site)),
    }
}

pub(super) fn query_zone(
    heap: &mut Heap,
    object: u32,
    table: u32,
    out: &mut u32,
    site: u32,
) -> Result<u32, LabelError> {
    let method = query_method(heap, table, site)?;
    query(heap, object, method, 0x303, out, site)
}

pub(super) fn field(
    heap: &mut Heap,
    zone: u32,
    table: u32,
    slot: u32,
    reference: AreaReference,
    site: u32,
) -> Result<u32, LabelError> {
    let address = table.wrapping_add(slot);
    if !heap.mapped(address) {
        return Err(LabelError::Unported(site));
    }
    match heap.word(address, site) {
        0x1000_bad0 => Ok(zone_provider_bad0(heap, zone, reference)),
        0x1000_bc60 => Ok(zone_label_bc60(heap, zone, reference)),
        _ => Err(LabelError::Unported(site)),
    }
}
