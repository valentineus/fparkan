//! The allocation and early-unwind portion of Terrain.dll's building constructor.
//!
//! The resource-opening portion starts at RVA 0x32820. The caller owns the
//! continuation and retains the same allocation, globals and exception state.

use crate::building_init::initialize_379b0;
use fparkan_binary::crt::vector_constructor_iterator;
use fparkan_x87::ngi32::driver::Heap;

/// The CRT calls used by the prefix. Allocations returned by `allocate` must
/// already be mapped in `heap`. A returned error represents an unwinding call.
pub trait BuildingMemory {
    type Error;

    fn allocate(&mut self, heap: &mut Heap, size: u32, site: u32) -> Result<u32, Self::Error>;
    fn delete(&mut self, heap: &mut Heap, block: u32, site: u32);

    /// Terrain.dll 0x1330, called by the first three array allocations.
    fn initialize_vector(
        &mut self,
        heap: &mut Heap,
        start: u32,
        _site: u32,
    ) -> Result<(), Self::Error> {
        vector_constructor_iterator(start, 8, 10, |entry| initialize_379b0(heap, entry));
        Ok(())
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum PrefixError<E> {
    Call(E),
    Access { site: u32, address: u32 },
}

fn store<E>(heap: &mut Heap, address: u32, value: u32, site: u32) -> Result<(), PrefixError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| PrefixError::Access { site, address })
}

fn load<E>(heap: &Heap, address: u32, site: u32) -> Result<u32, PrefixError<E>> {
    let mut bytes = [0; 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(index as u32);
        if at == 0 || !heap.mapped(at) {
            return Err(PrefixError::Access { site, address: at });
        }
        *byte = heap.byte(at, site);
    }
    Ok(u32::from_le_bytes(bytes))
}

fn destroy_array(heap: &mut Heap, memory: &mut impl BuildingMemory, owner: u32, offset: u32) {
    // Terrain.dll 0x2cc90 reads the first word and deletes it only when nonzero.
    let block = heap.word(owner.wrapping_add(offset), 0x2cc90);
    if block != 0 {
        memory.delete(heap, block, 0x2cc97);
    }
}

/// MSVC unwind map for the early states of Terrain.dll 0x324d0.
/// State 11 owns an empty per-building list. Its destructor is restricted here
/// to the empty state produced by the prefix, before resource callbacks run.
pub fn unwind_prefix_324d0(
    heap: &mut Heap,
    memory: &mut impl BuildingMemory,
    image: u32,
    owner: u32,
    mut state: i8,
    temporary: u32,
) {
    loop {
        state = match state {
            -1 => return,
            0 | 2 | 4 => {
                let site = match state {
                    0 => 0x630e7,
                    2 => 0x63103,
                    _ => 0x6311f,
                };
                memory.delete(heap, temporary, site);
                match state {
                    0 => -1,
                    2 => 1,
                    _ => 3,
                }
            }
            1 | 3 | 5 | 6 | 7 | 8 | 9 | 10 => {
                let offset = match state {
                    1 => 0x5c,
                    3 => 0x68,
                    5 => 0x74,
                    6 => 0x80,
                    7 => 0x8c,
                    8 => 0x98,
                    9 => 0xd0,
                    _ => 0xdc,
                };
                destroy_array(heap, memory, owner, offset);
                match state {
                    1 => -1,
                    3 => 1,
                    5 => 3,
                    6 => 5,
                    7 => 6,
                    8 => 7,
                    9 => 8,
                    _ => 9,
                }
            }
            11 => {
                // Terrain.dll 0x331c0, empty list as created at 0x327be.
                let list = heap.word(owner.wrapping_add(0x108), 0x331ca);
                let count = heap.word(owner.wrapping_add(0x110), 0x331cd);
                assert_eq!(
                    heap.word(list, 0x331d2),
                    list,
                    "Terrain.dll 0x331c0: nonempty list"
                );
                assert_eq!(count, 0);
                let list = heap.word(owner.wrapping_add(0x108), 0x33239);
                memory.delete(heap, list, 0x3323d);
                heap.set_word(owner.wrapping_add(0x108), 0, 0x33242);
                heap.set_word(owner.wrapping_add(0x110), 0, 0x33245);
                let count_slot = image.wrapping_add(0x72694);
                let count = heap.word(count_slot, 0x33248).wrapping_sub(1);
                heap.set_word(count_slot, count, 0x33251);
                if count == 0 {
                    let nil_slot = image.wrapping_add(0x72698);
                    let list = heap.word(nil_slot, 0x33258);
                    heap.set_word(nil_slot, 0, 0x3325d);
                    if list != 0 {
                        memory.delete(heap, list, 0x33268);
                    }
                }
                10
            }
            _ => panic!("Terrain.dll 0x324d0: unsupported unwind state {state}"),
        };
    }
}

/// Terrain.dll RVA 0x324d0, through the call at 0x32820. `stack_byte` is
/// the byte read from the original constructor's stack at 0x32730.
pub fn construct_prefix_324d0<M: BuildingMemory>(
    heap: &mut Heap,
    memory: &mut M,
    owner: u32,
    image: u32,
    outer: u32,
    stack_byte: u8,
) -> Result<u32, PrefixError<M::Error>> {
    let mut state = -1;
    let mut temporary = 0;
    let result = (|| {
        for (offset, table, site) in [
            (0, 0x655dc, 0x324f6),
            (4, 0x655bc, 0x324fd),
            (8, 0x645e0, 0x32504),
            (0xc, 0x65574, 0x3250b),
            (0x10, 0x64570, 0x32516),
        ] {
            store(
                heap,
                owner.wrapping_add(offset),
                image.wrapping_add(table),
                site,
            )?;
        }
        for (index, (offset, site, write_site)) in [
            (0x5c, 0x3251d, 0x32564),
            (0x68, 0x32581, 0x325be),
            (0x74, 0x325d8, 0x32615),
        ]
        .into_iter()
        .enumerate()
        {
            temporary = memory
                .allocate(heap, 0xe8, site)
                .map_err(PrefixError::Call)?;
            state = (index * 2) as i8;
            if temporary != 0 {
                for row in 0..2 {
                    memory
                        .initialize_vector(
                            heap,
                            temporary.wrapping_add(4 + row * 0x74),
                            [0x3254d, 0x325ab, 0x32602][index],
                        )
                        .map_err(PrefixError::Call)?;
                }
            }
            store(heap, owner.wrapping_add(offset), temporary, write_site)?;
            store(heap, owner.wrapping_add(offset + 8), 2, write_site + 3)?;
            store(heap, owner.wrapping_add(offset + 4), 0, write_site + 0xa)?;
            state = (index * 2 + 1) as i8;
        }
        for (index, (offset, site, write_site)) in [
            (0x80, 0x3262c, 0x3265a),
            (0x8c, 0x32676, 0x32695),
            (0x98, 0x326b1, 0x326d0),
        ]
        .into_iter()
        .enumerate()
        {
            let block = memory
                .allocate(heap, 0x50, site)
                .map_err(PrefixError::Call)?;
            state = (6 + index) as i8;
            if block != 0 {
                for entry in 0..10 {
                    store(
                        heap,
                        block.wrapping_add(entry * 8),
                        0,
                        [0x32646, 0x32686, 0x326c1][index],
                    )?;
                    store(
                        heap,
                        block.wrapping_add(entry * 8 + 4),
                        u32::MAX - 1,
                        [0x32648, 0x32688, 0x326c3][index],
                    )?;
                }
            }
            store(heap, owner.wrapping_add(offset), block, write_site)?;
            store(heap, owner.wrapping_add(offset + 8), 10, write_site + 6)?;
            store(heap, owner.wrapping_add(offset + 4), 0, write_site + 0xc)?;
        }
        store(heap, owner.wrapping_add(0xa4), 0, 0x326ec)?;
        store(heap, owner.wrapping_add(0xa8), 0, 0x326f2)?;
        for (index, (offset, site, write_site)) in
            [(0xd0, 0x326f8, 0x326fd), (0xdc, 0x32719, 0x3271e)]
                .into_iter()
                .enumerate()
        {
            let block = memory
                .allocate(heap, 0x28, site)
                .map_err(PrefixError::Call)?;
            state = (9 + index) as i8;
            store(heap, owner.wrapping_add(offset), block, write_site)?;
            store(heap, owner.wrapping_add(offset + 8), 10, write_site + 6)?;
            store(heap, owner.wrapping_add(offset + 4), 0, write_site + 0xc)?;
        }
        for (offset, site) in [
            (0xf8, 0x32738),
            (0xf4, 0x3273e),
            (0xf0, 0x32744),
            (0xfc, 0x3274a),
        ] {
            store(heap, owner.wrapping_add(offset), 0, site)?;
        }
        heap.set_byte(owner.wrapping_add(0x104), stack_byte, 0x3275a);
        heap.set_byte(owner.wrapping_add(0x105), stack_byte, 0x32760);
        heap.set_byte(owner.wrapping_add(0x10c), 0, 0x32766);
        let candidate = memory
            .allocate(heap, 0x24, 0x3276d)
            .map_err(PrefixError::Call)?;
        store(heap, candidate.wrapping_add(4), 0, 0x32772)?;
        store(heap, candidate.wrapping_add(0x20), 1, 0x32775)?;
        let nil_slot = image.wrapping_add(0x72698);
        let new_global = load(heap, nil_slot, 0x3277c)? == 0;
        if new_global {
            store(heap, nil_slot, candidate, 0x3278b)?;
            store(heap, candidate, 0, 0x32790)?;
            let published = load(heap, nil_slot, 0x32792)?;
            store(heap, published.wrapping_add(8), 0, 0x32799)?;
        }
        let count_slot = image.wrapping_add(0x72694);
        let count = load(heap, count_slot, 0x3279c)?.wrapping_add(1);
        store(heap, count_slot, count, 0x327a5)?;
        if !new_global {
            memory.delete(heap, candidate, 0x327ae);
        }
        // ESI captures the global head before the final operator new.
        let global_for_list = load(heap, nil_slot, 0x327b6)?;
        let list = memory
            .allocate(heap, 0x24, 0x327be)
            .map_err(PrefixError::Call)?;
        store(heap, list.wrapping_add(4), global_for_list, 0x327c3)?;
        store(heap, list.wrapping_add(0x20), 0, 0x327c6)?;
        store(heap, owner.wrapping_add(0x108), list, 0x327c9)?;
        store(heap, owner.wrapping_add(0x110), 0, 0x327cf)?;
        store(heap, list, list, 0x327d5)?;
        store(heap, list.wrapping_add(8), list, 0x327e0)?;
        state = 11;
        for (offset, table, site) in [
            (0, 0x6551c, 0x327fa),
            (4, 0x654fc, 0x32801),
            (8, 0x654f4, 0x32808),
            (0xc, 0x654ac, 0x3280f),
            (0x10, 0x6546c, 0x32816),
        ] {
            store(
                heap,
                owner.wrapping_add(offset),
                image.wrapping_add(table),
                site,
            )?;
        }
        store(heap, owner.wrapping_add(0x14), outer, 0x3281d)?;
        Ok(owner)
    })();
    if result.is_err() {
        unwind_prefix_324d0(heap, memory, image, owner, state, temporary);
    }
    result
}

#[cfg(test)]
mod tests;
