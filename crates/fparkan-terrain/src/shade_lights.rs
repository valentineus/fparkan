//! The three CShade light-registration arrays, stored in the CShade itself.

use crate::light::{self, LightAllocator, LightError};
use fparkan_x87::ngi32::driver::Heap;

pub const HEADERS: [u32; 3] = [0x18b0, 0x18bc, 0x18c8];
const LIGHT_TABLE: u32 = 0x1006_6184;
pub mod selection;

/// Calls through a registered manager can change any of the three headers.
pub trait ShadeLightHost: LightAllocator {
    fn query_parent(
        &mut self,
        _heap: &mut Heap,
        parent: u32,
        _iid: u32,
        _out: &mut u32,
    ) -> Result<u32, LightError> {
        Err(LightError::MissingBinding {
            rva: 0x4c081,
            receiver: parent,
            slot: 0,
        })
    }

    fn query_manager(
        &mut self,
        heap: &mut Heap,
        manager: u32,
        table: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        if table != LIGHT_TABLE {
            return Err(LightError::MissingBinding {
                rva: if iid == 0x18 { 0x2a8ee } else { 0x2a9a9 },
                receiver: table,
                slot: 0,
            });
        }
        light::lifecycle::query_4c070(self, heap, manager, iid, out)
    }

    fn missing_registration(&mut self, manager: u32) -> Result<u32, LightError> {
        Err(LightError::MissingRegistration {
            rva: 0x4fe60,
            manager,
        })
    }
}

/// Terrain.dll RVA 0x27bf6..0x27c49, initialize the three headers in order.
pub fn construct_27bf6(host: &mut impl LightAllocator, heap: &mut Heap, shade: u32) {
    for (offset, rva) in HEADERS.into_iter().zip([0x27bf6, 0x27c17, 0x27c38]) {
        let data = host.light_new(heap, 0x190, rva);
        heap.set_word(shade.wrapping_add(offset), data, rva + 5);
        heap.set_word(shade.wrapping_add(offset + 8), 100, rva + 0xb);
        heap.set_word(shade.wrapping_add(offset + 4), 0, rva + 0x11);
    }
}

/// Terrain.dll RVA 0x284f9..0x2851f, free the current arrays in reverse order.
pub fn destroy_284f9(host: &mut impl LightAllocator, heap: &mut Heap, shade: u32) {
    for (offset, load, rva) in [
        (0x18c8, 0x284ee, 0x284f9),
        (0x18bc, 0x28501, 0x2850c),
        (0x18b0, 0x28514, 0x2851f),
    ] {
        let data = heap.word(shade.wrapping_add(offset), load);
        if data != 0 {
            host.light_delete(heap, data, rva);
        }
    }
}

// Each inlined array operation has its own instruction addresses.
struct AppendSites {
    init: [u32; 3],
    full: [u32; 3],
    copy: [u32; 3],
    free: [u32; 3],
    publish: [u32; 2],
    item: [u32; 5],
}

const APPEND: [AppendSites; 3] = [
    AppendSites {
        init: [0x2a838, 0x2a848, 0x2a850],
        full: [0x2a856, 0x2a85c, 0x2a86e],
        copy: [0x2a873, 0x2a879, 0x2a88b],
        free: [0x2a894, 0x2a89b, 0x2a8a0],
        publish: [0x2a8ac, 0x2a8b2],
        item: [0x2a8b8, 0x2a8be, 0x2a8c8, 0x2a8cb, 0x2a8d6],
    },
    AppendSites {
        init: [0x2a8f0, 0x2a8ff, 0x2a907],
        full: [0x2a90d, 0x2a913, 0x2a925],
        copy: [0x2a92a, 0x2a930, 0x2a942],
        free: [0x2a94b, 0x2a952, 0x2a957],
        publish: [0x2a967, 0x2a96d],
        item: [0x2a973, 0x2a979, 0x2a983, 0x2a986, 0x2a991],
    },
    AppendSites {
        init: [0x2a9ab, 0x2a9ba, 0x2a9c2],
        full: [0x2a9c8, 0x2a9ce, 0x2a9e0],
        copy: [0x2a9e5, 0x2a9eb, 0x2a9fd],
        free: [0x2aa06, 0x2aa0d, 0x2aa12],
        publish: [0x2aa1e, 0x2aa24],
        item: [0x2aa2a, 0x2aa30, 0x2aa3b, 0x2aa3e, 0x2aa46],
    },
];

fn append(
    host: &mut impl LightAllocator,
    heap: &mut Heap,
    header: u32,
    value: impl FnOnce(&Heap) -> Result<u32, LightError>,
    sites: &AppendSites,
) -> Result<u32, LightError> {
    if light::read(heap, header, sites.init[0])? == 0 {
        let data = host.light_new(heap, 0x190, sites.init[1]);
        light::write(heap, header, data, sites.init[2])?;
    }
    let capacity = light::read(heap, header.wrapping_add(8), sites.full[0])?;
    let count = light::read(heap, header.wrapping_add(4), sites.full[1])?;
    if count == capacity {
        let new = host.light_new(
            heap,
            capacity.wrapping_mul(4).wrapping_add(0x50),
            sites.full[2],
        );
        let capacity = light::read(heap, header.wrapping_add(8), sites.copy[0])?;
        let old = light::read(heap, header, sites.copy[1])?;
        // SHL ECX,2 followed by SHR ECX,2 bounds REP MOVSD to the
        // low 30 bits of the capacity.
        for i in 0..(capacity.wrapping_mul(4) >> 2) {
            let offset = i.wrapping_mul(4);
            let word = light::read(heap, old.wrapping_add(offset), sites.copy[2])?;
            light::write(heap, new.wrapping_add(offset), word, sites.copy[2])?;
        }
        let old = light::read(heap, header, sites.free[0])?;
        host.light_delete(heap, old, sites.free[1]);
        let capacity = light::read(heap, header.wrapping_add(8), sites.free[2])?;
        light::write(heap, header, new, sites.publish[0])?;
        light::write(
            heap,
            header.wrapping_add(8),
            capacity.wrapping_add(20),
            sites.publish[1],
        )?;
    }
    let count = light::read(heap, header.wrapping_add(4), sites.item[0])?;
    let data = light::read(heap, header, sites.item[1])?;
    let value = value(heap)?;
    light::write(
        heap,
        data.wrapping_add(count.wrapping_mul(4)),
        value,
        sites.item[2],
    )?;
    let count = light::read(heap, header.wrapping_add(4), sites.item[3])?.wrapping_add(1);
    light::write(heap, header.wrapping_add(4), count, sites.item[4])?;
    Ok(count)
}

/// Terrain.dll RVA 0x2a830, register the manager and its two queried interfaces.
pub fn register_2a830(
    host: &mut impl ShadeLightHost,
    heap: &mut Heap,
    shade: u32,
    manager: u32,
) -> Result<u32, LightError> {
    append(
        host,
        heap,
        shade.wrapping_add(HEADERS[0]),
        |_| Ok(manager),
        &APPEND[0],
    )?;
    let mut out = 0;
    let table = light::read(heap, manager, 0x2a8dc)?;
    host.query_manager(heap, manager, table, 0x18, &mut out)?;
    append(
        host,
        heap,
        shade.wrapping_add(HEADERS[1]),
        |_| Ok(out),
        &APPEND[1],
    )?;
    let mut out = 0;
    let table = light::read(heap, manager, 0x2a997)?;
    host.query_manager(heap, manager, table, 6, &mut out)?;
    append(
        host,
        heap,
        shade.wrapping_add(HEADERS[2]),
        |_| Ok(out),
        &APPEND[2],
    )
}

struct RemoveSites {
    init: [u32; 3],
    source: [u32; 3],
    count: [u32; 2],
}

const REMOVE: [RemoveSites; 3] = [
    RemoveSites {
        init: [0x2aaab, 0x2aaba, 0x2aac2],
        source: [0x2aacc, 0x2aad4, 0x2aaef],
        count: [0x2aaf4, 0x2aafe],
    },
    RemoveSites {
        init: [0x2ab04, 0x2ab13, 0x2ab1b],
        source: [0x2ab21, 0x2ab27, 0x2ab3b],
        count: [0x2ab40, 0x2ab4a],
    },
    RemoveSites {
        init: [0x2ab50, 0x2ab5f, 0x2ab67],
        source: [0x2ab6d, 0x2ab73, 0x2ab87],
        count: [0x2ab8c, 0x2ab97],
    },
];

fn move_suffix(
    host: &mut impl LightAllocator,
    heap: &mut Heap,
    header: u32,
    ordinal: u32,
    sites: &RemoveSites,
) -> Result<u32, LightError> {
    if light::read(heap, header, sites.init[0])? == 0 {
        let data = host.light_new(heap, 0x190, sites.init[1]);
        light::write(heap, header, data, sites.init[2])?;
    }
    let count = light::read(heap, header.wrapping_add(4), sites.source[0])?;
    let data = light::read(heap, header, sites.source[1])?;
    let length = count.wrapping_sub(ordinal.wrapping_add(1)).wrapping_mul(4);
    let dst = data.wrapping_add(ordinal.wrapping_mul(4));
    let src = dst.wrapping_add(4);
    // The native memmove handles either direction, including a wrapped address.
    if dst <= src {
        for i in 0..length {
            let at = src.wrapping_add(i);
            if !heap.mapped(at) {
                return Err(LightError::Read {
                    rva: sites.source[2],
                    address: at,
                });
            }
            let value = heap.byte(at, sites.source[2]);
            heap.try_store_u8(dst.wrapping_add(i), value)
                .map_err(|address| LightError::Write {
                    rva: sites.source[2],
                    address,
                })?;
        }
    } else {
        for i in (0..length).rev() {
            let at = src.wrapping_add(i);
            if !heap.mapped(at) {
                return Err(LightError::Read {
                    rva: sites.source[2],
                    address: at,
                });
            }
            let value = heap.byte(at, sites.source[2]);
            heap.try_store_u8(dst.wrapping_add(i), value)
                .map_err(|address| LightError::Write {
                    rva: sites.source[2],
                    address,
                })?;
        }
    }
    let count = light::read(heap, header.wrapping_add(4), sites.count[0])?.wrapping_sub(1);
    light::write(heap, header.wrapping_add(4), count, sites.count[1])?;
    Ok(count)
}

/// Terrain.dll RVA 0x2aa60, remove the first matching ordinal from all arrays.
pub fn unregister_2aa60(
    host: &mut impl ShadeLightHost,
    heap: &mut Heap,
    shade: u32,
    manager: u32,
) -> Result<u32, LightError> {
    let first = shade.wrapping_add(HEADERS[0]);
    let data = light::read(heap, first, 0x2aa67)?;
    if data == 0 {
        return host.missing_registration(manager);
    }
    let count = light::read(heap, first.wrapping_add(4), 0x2aa71)?;
    if (count as i32) <= 0 {
        return host.missing_registration(manager);
    }
    for ordinal in 0..count {
        if light::read(heap, data.wrapping_add(ordinal.wrapping_mul(4)), 0x2aa81)? == manager {
            move_suffix(host, heap, first, ordinal, &REMOVE[0])?;
            move_suffix(
                host,
                heap,
                shade.wrapping_add(HEADERS[1]),
                ordinal,
                &REMOVE[1],
            )?;
            return move_suffix(
                host,
                heap,
                shade.wrapping_add(HEADERS[2]),
                ordinal,
                &REMOVE[2],
            );
        }
    }
    host.missing_registration(manager)
}

#[cfg(test)]
mod tests;
