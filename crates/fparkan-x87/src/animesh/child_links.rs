//! AniMesh child scene and provider lists.

use super::children::{read, write, MeshChildrenHost};
use super::children_array::resize_children_0bf20;
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// The scene interface query made while adding a child.
pub trait ChildLinksHost: MeshChildrenHost {
    fn query_child(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        scene: u32,
        method: u32,
        id: u32,
        output: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;
}

// AniMesh.dll +0x19480 is the CRT memmove. Both calls from +0xb620
// move whole DWORDs, including when the array's address is unaligned.
fn move_children_19480(heap: &mut Heap, destination: u32, source: u32, bytes: u32) {
    let reverse = destination > source && destination < source.wrapping_add(bytes);
    let words = bytes / 4;
    for i in 0..words {
        let index = if reverse { words - 1 - i } else { i };
        let offset = index.wrapping_mul(4);
        let value = read(heap, source.wrapping_add(offset), 0x19480);
        write(heap, destination.wrapping_add(offset), value, 0x19480);
    }
}

struct GrowthSites {
    capacity: u32,
    count: u32,
    source: u32,
    copy: u32,
    reread: u32,
    store_capacity: u32,
    store_pointer: u32,
}

// The three inlined growth paths keep the old count until after the buffer
// stores. Allocation and release can change the owner or overlap its fields.
#[allow(clippy::too_many_arguments)]
fn grow<H: MeshChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    mesh: u32,
    data_offset: u32,
    count_offset: u32,
    capacity: u32,
    sites: GrowthSites,
    host: &mut H,
) -> Result<u32, H::Error> {
    let capacity_slot = mesh.wrapping_add(data_offset + 8);
    let pointer_slot = mesh.wrapping_add(data_offset);
    let old_capacity = read(heap, capacity_slot, sites.capacity);
    if capacity <= old_capacity {
        return Ok(old_capacity);
    }
    let new = host.allocate(heap, stack, capacity.wrapping_mul(4))?;
    if new == 0 {
        return Ok(0);
    }
    let count = read(heap, mesh.wrapping_add(count_offset), sites.count);
    if count != 0 {
        let old = read(heap, pointer_slot, sites.source);
        for i in 0..count {
            let offset = i.wrapping_mul(4);
            let value = read(heap, old.wrapping_add(offset), sites.copy);
            write(heap, new.wrapping_add(offset), value, sites.copy);
        }
    }
    let old = read(heap, pointer_slot, sites.reread);
    if old != 0 {
        host.release(heap, stack, old)?;
    }
    write(heap, capacity_slot, capacity, sites.store_capacity);
    write(heap, pointer_slot, new, sites.store_pointer);
    Ok(new)
}

fn rounded_capacity(count: u32) -> u32 {
    (count & !3).wrapping_add(4)
}

/// AniMesh.dll RVA 0x0b620. Add or remove the first matching child.
/// `query_out` addresses the original uninitialized local word passed to QI.
/// The return is the EAX left by the original routine.
///
/// # Errors
/// Propagates errors from the allocation, release, and interface callbacks.
#[allow(clippy::too_many_arguments)]
pub fn set_child_0b620<H: ChildLinksHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    mesh: u32,
    scene: u32,
    flag: u32,
    query_out: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    if flag as u8 != 0 {
        let index = read(heap, mesh.wrapping_add(0x2c8), 0x0b635);
        resize_children_0bf20(
            heap,
            stack,
            mesh.wrapping_add(0x2c0),
            index.wrapping_add(1),
            host,
        )?;
        let scenes = read(heap, mesh.wrapping_add(0x2c4), 0x0b64c);
        write(
            heap,
            scenes.wrapping_add(index.wrapping_mul(4)),
            scene,
            0x0b653,
        );
        let table = read(heap, scene, 0x0b656);
        let method = read(heap, table, 0x0b662);
        if host.query_child(heap, stack, scene, method, 0x18, query_out, 0x0b662)? != 0 {
            let index = read(heap, mesh.wrapping_add(0x2d8), 0x0b66c);
            let count = index.wrapping_add(1);
            grow(
                heap,
                stack,
                mesh,
                0x2d4,
                0x2d8,
                rounded_capacity(count),
                GrowthSites {
                    capacity: 0x0b686,
                    count: 0x0b6ab,
                    source: 0x0b6b5,
                    copy: 0x0b6bd,
                    reread: 0x0b6c3,
                    store_capacity: 0x0b6da,
                    store_pointer: 0x0b6e0,
                },
                host,
            )?;
            let providers = read(heap, mesh.wrapping_add(0x2d4), 0x0b6e6);
            let provider = read(heap, query_out, 0x0b6f0);
            write(heap, mesh.wrapping_add(0x2d8), count, 0x0b6f4);
            write(
                heap,
                providers.wrapping_add(index.wrapping_mul(4)),
                provider,
                0x0b6fd,
            );
            Ok(provider)
        } else {
            let index = read(heap, mesh.wrapping_add(0x2d8), 0x0b707);
            resize_children_0bf20(
                heap,
                stack,
                mesh.wrapping_add(0x2d0),
                index.wrapping_add(1),
                host,
            )?;
            let providers = read(heap, mesh.wrapping_add(0x2d4), 0x0b71e);
            write(
                heap,
                providers.wrapping_add(index.wrapping_mul(4)),
                0,
                0x0b721,
            );
            Ok(providers)
        }
    } else {
        let count = read(heap, mesh.wrapping_add(0x2c8), 0x0b732);
        if count == 0 {
            return Ok(0);
        }
        let scenes = read(heap, mesh.wrapping_add(0x2c4), 0x0b746);
        let mut index = 0u32;
        loop {
            if read(heap, scenes.wrapping_add(index.wrapping_mul(4)), 0x0b750) == scene {
                break;
            }
            index = index.wrapping_add(1);
            if index >= count {
                return Ok(index);
            }
        }
        if index == u32::MAX {
            return Ok(index);
        }
        let count = read(heap, mesh.wrapping_add(0x2c8), 0x0b777);
        let next = index.wrapping_add(1);
        if next < count {
            let scenes = read(heap, mesh.wrapping_add(0x2c4), 0x0b784);
            move_children_19480(
                heap,
                scenes.wrapping_add(index.wrapping_mul(4)),
                scenes.wrapping_add(next.wrapping_mul(4)),
                count.wrapping_sub(next).wrapping_mul(4),
            );
        }
        let count = read(heap, mesh.wrapping_add(0x2c8), 0x0b7a7).wrapping_sub(1);
        grow(
            heap,
            stack,
            mesh,
            0x2c4,
            0x2c8,
            rounded_capacity(count),
            GrowthSites {
                capacity: 0x0b7ad,
                count: 0x0b7e4,
                source: 0x0b7ee,
                copy: 0x0b7f6,
                reread: 0x0b800,
                store_capacity: 0x0b817,
                store_pointer: 0x0b81d,
            },
            host,
        )?;
        write(heap, mesh.wrapping_add(0x2c8), count, 0x0b823);
        let provider_count = read(heap, mesh.wrapping_add(0x2d8), 0x0b829);
        if next < provider_count {
            let providers = read(heap, mesh.wrapping_add(0x2d4), 0x0b835);
            move_children_19480(
                heap,
                providers.wrapping_add(index.wrapping_mul(4)),
                providers.wrapping_add(next.wrapping_mul(4)),
                provider_count.wrapping_sub(next).wrapping_mul(4),
            );
        }
        let count = read(heap, mesh.wrapping_add(0x2d8), 0x0b85a).wrapping_sub(1);
        let eax = grow(
            heap,
            stack,
            mesh,
            0x2d4,
            0x2d8,
            rounded_capacity(count),
            GrowthSites {
                capacity: 0x0b860,
                count: 0x0b893,
                source: 0x0b89d,
                copy: 0x0b8a5,
                reread: 0x0b8ab,
                store_capacity: 0x0b8c2,
                store_pointer: 0x0b8c8,
            },
            host,
        )?;
        write(heap, mesh.wrapping_add(0x2d8), count, 0x0b8ce);
        Ok(eax)
    }
}

#[cfg(test)]
mod tests;
