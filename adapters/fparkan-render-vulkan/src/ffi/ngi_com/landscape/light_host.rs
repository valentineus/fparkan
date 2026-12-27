//! The landscape's LightManager and the shared Terrain CShade.

use fparkan_terrain::{
    landscape::query_scene_10680,
    light::{
        self,
        lifecycle::{self, LifecycleHost},
        LightAllocator, LightError, LightHost,
    },
    shade_lights::{register_2a830, unregister_2aa60, ShadeLightHost, HEADERS},
};
use fparkan_x87::ngi32::driver::{delete_block, new_block, Heap};

use super::{Dx7, Ngi};
use crate::ffi::terrain_buffers::shade::get_shade_27720;

pub(super) mod selection;

const MANAGER_TABLE: u32 = 0x1006_6184;
const SHADE_TABLE: u32 = 0x1006_5108;

fn trace_enabled() -> bool {
    std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref() == Some(std::ffi::OsStr::new("1"))
}

/// Read only published storage. Diagnostics must never acquire a CShade.
fn shade_snapshot(heap: &Heap, shade: u32, owner: u32) -> Option<([u32; 3], bool)> {
    if shade == 0 || word(heap, shade, 0x13d65).ok()? != SHADE_TABLE {
        return None;
    }
    let mut counts = [0; 3];
    for (count, header) in counts.iter_mut().zip(HEADERS) {
        *count = word(heap, shade.wrapping_add(header + 4), 0x13d65).ok()?;
    }
    let first = word(heap, shade.wrapping_add(HEADERS[0]), 0x13d65).ok()?;
    let capacity = word(heap, shade.wrapping_add(HEADERS[0] + 8), 0x13d65).ok()?;
    if counts[0] > capacity || (counts[0] != 0 && first == 0) {
        return None;
    }
    let mut registered = false;
    for i in 0..counts[0] {
        let address = first.wrapping_add(i.wrapping_mul(4));
        if word(heap, address, 0x13d65).ok()? == owner {
            registered = true;
            break;
        }
    }
    Some((counts, registered))
}

fn trace_word(value: Option<u32>) -> String {
    value
        .map(|value| format!("{value:08x}"))
        .unwrap_or_else(|| "unmapped".into())
}

fn trace_light_word(heap: &Heap, owner: u32, offset: u32, rva: u32) -> Option<u32> {
    if owner == 0 {
        None
    } else {
        word(heap, owner.wrapping_add(offset), rva).ok()
    }
}

struct Bound<'a> {
    dx7: &'a mut Dx7,
}

impl LightAllocator for Bound<'_> {
    fn light_new(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        new_block(heap, self.dx7, bytes, rva)
    }

    fn light_delete(&mut self, heap: &mut Heap, address: u32, rva: u32) {
        delete_block(heap, self.dx7, address, rva);
    }
}

fn word(heap: &Heap, address: u32, rva: u32) -> Result<u32, LightError> {
    let mut bytes = [0; 4];
    for (offset, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(offset as u32);
        if !heap.mapped(at) {
            return Err(LightError::Read { rva, address: at });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

fn query_scene(
    heap: &Heap,
    scene: u32,
    iid: u32,
    out: &mut u32,
    rva: u32,
) -> Result<u32, LightError> {
    let table = word(heap, scene, rva)?;
    if table != 0x1006_4474 {
        return Err(LightError::MissingBinding {
            rva,
            receiver: table,
            slot: 0,
        });
    }
    let outer = word(heap, scene.wrapping_add(0x270), rva)?;
    if outer != 0 {
        return Err(LightError::MissingBinding {
            rva,
            receiver: outer,
            slot: 0,
        });
    }
    Ok(query_scene_10680(
        heap,
        scene,
        iid,
        out,
        |_, _, _| unreachable!(),
    ))
}

impl ShadeLightHost for Bound<'_> {
    fn query_parent(
        &mut self,
        heap: &mut Heap,
        parent: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        query_scene(heap, parent, iid, out, 0x4c081)
    }
}

impl LightHost for Bound<'_> {
    fn query_world(
        &mut self,
        heap: &mut Heap,
        world: u32,
        iid: u32,
        out: u32,
    ) -> Result<u32, LightError> {
        let mut value = 0;
        let result = query_scene(heap, world, iid, &mut value, 0x4be07)?;
        if result != 0 {
            heap.try_store_u32(out, value)
                .map_err(|address| LightError::Write {
                    rva: 0x4be07,
                    address,
                })?;
        }
        Ok(result)
    }
}

struct Calls<'a> {
    ngi: &'a mut Ngi,
    dx7: &'a mut Dx7,
}

fn shade_table(heap: &Heap, shade: u32, rva: u32, slot: u32) -> Result<(), LightError> {
    let table = word(heap, shade, rva)?;
    if table != SHADE_TABLE {
        return Err(LightError::MissingBinding {
            rva,
            receiver: table,
            slot,
        });
    }
    Ok(())
}

impl LifecycleHost for Calls<'_> {
    fn heap(&mut self) -> &mut Heap {
        &mut self.ngi.heap
    }

    fn get_shade(&mut self) -> Result<u32, LightError> {
        // World3D acquires the shared CShade before loading the landscape.
        if self.ngi.terrain_buffers.shade_flag_72048 == 0 {
            return Err(LightError::MissingBinding {
                rva: 0x27720,
                receiver: 0,
                slot: 0,
            });
        }
        get_shade_27720(
            &mut (&mut *self.ngi, &mut *self.dx7),
            |(ngi, dx7)| (&mut **ngi, &mut **dx7),
            |_, _, _| Err("Terrain.dll RVA 0x27720: CShade is not published".into()),
        )
        .map_err(|_| LightError::MissingBinding {
            rva: 0x27720,
            receiver: 0,
            slot: 0,
        })
    }

    fn register(&mut self, shade: u32, owner: u32) -> Result<u32, LightError> {
        shade_table(&self.ngi.heap, shade, 0x4c065, 0x28)?;
        register_2a830(
            &mut Bound { dx7: self.dx7 },
            &mut self.ngi.heap,
            shade,
            owner,
        )
    }

    fn unregister(&mut self, shade: u32, owner: u32) -> Result<u32, LightError> {
        shade_table(&self.ngi.heap, shade, 0x4c000, 0x2c)?;
        unregister_2aa60(
            &mut Bound { dx7: self.dx7 },
            &mut self.ngi.heap,
            shade,
            owner,
        )
    }

    fn delete(&mut self, address: u32, rva: u32) -> Result<(), LightError> {
        if !self.ngi.heap.blocks.contains_key(&address) {
            return Err(LightError::Delete { rva, address });
        }
        delete_block(&mut self.ngi.heap, self.dx7, address, rva);
        Ok(())
    }
}

fn manager_table(heap: &Heap, owner: u32, rva: u32, slot: u32) -> Result<u32, LightError> {
    let table = word(heap, owner, rva)?;
    if table != MANAGER_TABLE {
        return Err(LightError::MissingBinding {
            rva,
            receiver: table,
            slot,
        });
    }
    Ok(table)
}

/// Terrain.dll +0xed96..+0xed9b, publish even a null factory result.
pub(super) fn create_ed96(ngi: &mut Ngi, dx7: &mut Dx7, base: u32, scene: u32) {
    let owner = light::create_4bd40(
        &mut Bound { dx7 },
        &mut ngi.heap,
        &mut ngi.terrain_buffers.light,
        0,
        0,
        scene,
        None,
    )
    .unwrap_or_else(|error| panic!("Terrain.dll RVA 0xed96: {error}"));
    ngi.heap.set_word(base.wrapping_add(0x7bfc), owner, 0xed9b);
    if trace_enabled() {
        let rows = trace_word(trace_light_word(&ngi.heap, owner, 0xc, 0xed9b));
        let count = trace_word(trace_light_word(&ngi.heap, owner, 0x10, 0xed9b));
        let active = trace_word(trace_light_word(&ngi.heap, owner, 0x18, 0xed9b));
        let capacity = trace_word(trace_light_word(&ngi.heap, owner, 0x14, 0xed9b));
        eprintln!(
            "ngi32_coverage terrain_light_lifecycle phase=create scene={scene:08x} owner={base:08x} light={owner:08x} shade={:08x} rows={rows} count={count} active={active} capacity={capacity} mask={:08x}",
            ngi.terrain_buffers.shade_71f78, ngi.terrain_buffers.light.mask_733f8
        );
    }
}

/// Terrain.dll +0x13d57..+0x13d65, notify the current manager.
pub(super) fn notify_13d65(
    ngi: &mut Ngi,
    dx7: &mut Dx7,
    scene: u32,
    payload: u32,
) -> Result<u32, LightError> {
    let owner = word(&ngi.heap, scene.wrapping_add(0x7bf8), 0x13d57)?;
    let table = manager_table(&ngi.heap, owner, 0x13d63, 8)?;
    let trace = trace_enabled();
    let shade = ngi.terrain_buffers.shade_71f78;
    let before = if trace {
        shade_snapshot(&ngi.heap, shade, owner)
    } else {
        None
    };
    let result = lifecycle::event_4c050(&mut Calls { ngi, dx7 }, owner, 4, payload, table);
    if trace {
        let after = shade_snapshot(&ngi.heap, shade, owner);
        match &result {
            Ok(eax) => eprintln!(
                "ngi32_coverage terrain_light_lifecycle phase=notify scene={scene:08x} light={owner:08x} shade={shade:08x} arg={payload:08x} eax={eax:08x} before={before:?} after={after:?}"
            ),
            Err(error) => eprintln!(
                "ngi32_coverage terrain_light_lifecycle phase=notify scene={scene:08x} light={owner:08x} shade={shade:08x} arg={payload:08x} error={error:?} before={before:?} after={after:?}"
            ),
        }
    }
    result
}

/// Terrain.dll +0x100c1..+0x100c9, release the manager after the sound group.
pub(super) fn release_100c9(ngi: &mut Ngi, dx7: &mut Dx7, scene: u32) -> Result<u32, LightError> {
    let owner = word(&ngi.heap, scene.wrapping_add(0x7bf8), 0x100c1)?;
    manager_table(&ngi.heap, owner, 0x100c7, 4)?;
    let trace = trace_enabled();
    let shade = ngi.terrain_buffers.shade_71f78;
    let before = if trace {
        shade_snapshot(&ngi.heap, shade, owner)
    } else {
        None
    };
    let rows_address = if trace {
        trace_light_word(&ngi.heap, owner, 0xc, 0x100c9)
    } else {
        None
    };
    let rows = if trace {
        trace_word(rows_address)
    } else {
        String::new()
    };
    let result = lifecycle::release_4c030(&mut Calls { ngi, dx7 }, owner);
    if trace {
        let after = shade_snapshot(&ngi.heap, shade, owner);
        let rows_mapped = rows_address.map(|rows| ngi.heap.mapped(rows));
        match &result {
            Ok(eax) => eprintln!(
                "ngi32_coverage terrain_light_lifecycle phase=free scene={scene:08x} light={owner:08x} shade={shade:08x} rows={rows} eax={eax:08x} light_mapped={} rows_mapped={rows_mapped:?} before={before:?} after={after:?}",
                ngi.heap.mapped(owner)
            ),
            Err(error) => eprintln!(
                "ngi32_coverage terrain_light_lifecycle phase=free scene={scene:08x} light={owner:08x} shade={shade:08x} rows={rows} error={error:?} before={before:?} after={after:?}"
            ),
        }
    }
    result
}

#[cfg(test)]
mod tests;
