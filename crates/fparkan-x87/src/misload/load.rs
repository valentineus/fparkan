//! TRF loading and cleanup at the Ngi32 and World3D boundaries.

use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// Calls made by MisLoad to the resource library, CRT and World3D.
pub trait TrfLoadHost {
    fn open_resource(&mut self, heap: &mut Heap, path: u32, rva: u32) -> u32;
    fn directory(&mut self, heap: &mut Heap, library: u32, rva: u32) -> u32;
    fn find_type(&mut self, heap: &mut Heap, library: u32, tag: u32, rva: u32) -> u32;
    fn data(&mut self, heap: &mut Heap, library: u32, index: u32, flags: u32, rva: u32) -> u32;
    fn copy_entry(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        library: u32,
        index: u32,
        dst: u32,
        rva: u32,
    );
    fn allocate(&mut self, heap: &mut Heap, size: u32, rva: u32) -> u32;
    fn free(&mut self, heap: &mut Heap, address: u32, rva: u32);
    fn release_library(&mut self, heap: &mut Heap, library: u32, rva: u32) -> Result<(), u32>;
    /// GetQueue, queue slot +90, then the returned Net owner's slot +30.
    fn network_mode(&mut self, heap: &mut Heap, rva: u32) -> Result<u32, u32>;
}

fn read_payload_word(heap: &Heap, address: u32, rva: u32) -> u32 {
    let bytes = heap.bytes(address, rva);
    u32::from_le_bytes(bytes[..4].try_into().expect("four payload bytes"))
}

fn find(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    trf: u32,
    tag: u32,
    load_rva: u32,
    call_rva: u32,
) -> u32 {
    let library = heap.word(trf.wrapping_add(0xc), load_rva);
    host.find_type(heap, library, tag, call_rva)
}

fn data(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    trf: u32,
    index: u32,
    load_rva: u32,
    call_rva: u32,
) -> u32 {
    let library = heap.word(trf.wrapping_add(0xc), load_rva);
    host.data(heap, library, index, 0, call_rva)
}

fn attr(heap: &Heap, directory: u32, index: u32, offset: u32, rva: u32) -> u32 {
    read_payload_word(
        heap,
        directory
            .wrapping_add(index.wrapping_shl(6))
            .wrapping_add(offset),
        rva,
    )
}

fn zero_bytes(heap: &mut Heap, address: u32, size: u32, word_rva: u32, byte_rva: u32) {
    if address == 0 || (size.wrapping_sub(1) as i32) < 0 {
        return;
    }
    for i in 0..(size >> 2) {
        heap.set_word(address.wrapping_add(i.wrapping_mul(4)), 0, word_rva);
    }
    for i in 0..(size & 3) {
        heap.set_byte(address.wrapping_add(size & !3).wrapping_add(i), 0, byte_rva);
    }
}

fn zero_pairs(heap: &mut Heap, address: u32, count: u32, first: u32, second: u32) {
    if address == 0 || (count.wrapping_sub(1) as i32) < 0 {
        return;
    }
    for i in 0..count {
        let at = address.wrapping_add(i.wrapping_mul(8));
        heap.set_word(at, 0, first);
        heap.set_word(at.wrapping_add(4), 0, second);
    }
}

// The count stream is copied into the first word of each pair.
fn copy_counts(
    heap: &mut Heap,
    trf: u32,
    count_offset: u32,
    pairs_offset: u32,
    source: u32,
    sites: [u32; 5],
) -> Result<(), u32> {
    let [count_rva, pairs_rva, source_rva, write_rva, reload_rva] = sites;
    let mut count = heap.word(trf.wrapping_add(count_offset), count_rva);
    let mut i = 0u32;
    while (i as i32) < (count as i32) {
        let pairs = heap.word(trf.wrapping_add(pairs_offset), pairs_rva);
        if source == 0 {
            return Err(source_rva);
        }
        let value = read_payload_word(heap, source.wrapping_add(i.wrapping_mul(4)), source_rva);
        if pairs == 0 {
            return Err(write_rva);
        }
        heap.set_word(pairs.wrapping_add(i.wrapping_mul(8)), value, write_rva);
        count = heap.word(trf.wrapping_add(count_offset), reload_rva);
        i = i.wrapping_add(1);
    }
    Ok(())
}

// Optional payloads share the source cursor across rows with positive counts.
fn wire_pairs(
    heap: &mut Heap,
    trf: u32,
    count_offset: u32,
    pairs_offset: u32,
    mut source: u32,
    sites: [u32; 7],
) -> Result<(), u32> {
    let [count_rva, pairs_rva, length_rva, write_rva, pairs_reload, length_reload, count_reload] =
        sites;
    let mut count = heap.word(trf.wrapping_add(count_offset), count_rva);
    if (count as i32) <= 0 {
        return Ok(());
    }
    let mut pairs = heap.word(trf.wrapping_add(pairs_offset), pairs_rva);
    let mut i = 0u32;
    while (i as i32) < (count as i32) {
        if pairs == 0 {
            return Err(length_rva);
        }
        let at = pairs.wrapping_add(i.wrapping_mul(8));
        let length = heap.word(at, length_rva);
        if (length as i32) > 0 {
            heap.set_word(at.wrapping_add(4), source, write_rva);
            pairs = heap.word(trf.wrapping_add(pairs_offset), pairs_reload);
            let length = heap.word(pairs.wrapping_add(i.wrapping_mul(8)), length_reload);
            source = source.wrapping_add(length.wrapping_mul(4));
        }
        count = heap.word(trf.wrapping_add(count_offset), count_reload);
        i = i.wrapping_add(1);
    }
    Ok(())
}

/// MisLoad.dll RVA 0x2fe0. Load the TRF owner in place. Ordinary failures
/// preserve the original EAX bits. Unsupported network mode stops at 0x3402.
pub fn load_trf_02fe0(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    stack: &mut X87Stack,
    trf: u32,
    path: u32,
) -> Result<u32, u32> {
    let library = host.open_resource(heap, path, 0x2fea);
    heap.set_word(trf.wrapping_add(0xc), library, 0x2ff4);
    if library == 0 {
        return Ok(0);
    }
    let directory = host.directory(heap, library, 0x3005);
    let first = find(heap, host, trf, 0x3046_5254, 0x300a, 0x3018);
    if first == u32::MAX {
        return Ok(0xffff_ff00);
    }
    if attr(heap, directory, first, 8, 0x302c) != 3 {
        return Ok(first.wrapping_shl(6) & !0xff);
    }
    let second = find(heap, host, trf, 0x3146_5254, 0x303c, 0x3047);
    if second == u32::MAX {
        return Ok(0xffff_ff00);
    }
    let flag = attr(heap, directory, second, 8, 0x305b) == 1;
    let library = heap.word(trf.wrapping_add(0xc), 0x305f);
    heap.set_byte(trf.wrapping_add(0x7c), u8::from(flag), 0x306d);
    let first = host.find_type(heap, library, 0x3046_5254, 0x3073);
    if first == u32::MAX {
        return Ok(0xffff_ff00);
    }
    let count = attr(heap, directory, first, 4, 0x3089);
    heap.set_word(trf.wrapping_add(0x10), count, 0x308f);
    let source = data(heap, host, trf, first, 0x3092, 0x3099);
    heap.set_word(trf.wrapping_add(0x14), source, 0x309c);
    let second = find(heap, host, trf, 0x3146_5254, 0x309f, 0x30aa);
    if second == u32::MAX {
        return Ok(0xffff_ff00);
    }
    let count = heap.word(trf.wrapping_add(0x10), 0x30bd);
    let flags = host.allocate(heap, count, 0x30c1);
    zero_bytes(heap, flags, count, 0x30e3, 0x30ed);
    let library = heap.word(trf.wrapping_add(0xc), 0x30f5);
    heap.set_word(trf.wrapping_add(0x18), flags, 0x30fa);
    if flags == 0 {
        return Err(0x3100);
    }
    host.copy_entry(heap, stack, library, second, flags, 0x3100);

    let shared = find(heap, host, trf, 0x4246_5254, 0x3103, 0x310e);
    if shared == u32::MAX {
        return Ok(0xffff_ff00);
    }
    let value = attr(heap, directory, shared, 4, 0x3127);
    heap.set_word(trf.wrapping_add(0x1c), value, 0x312d);
    let pointer = data(heap, host, trf, shared, 0x3130, 0x3137);
    heap.set_word(trf.wrapping_add(0x20), pointer, 0x313a);

    for (tag, offset, load_find, call_find, load_data, call_data, store) in [
        (0x3646_5254, 0x24, 0x313d, 0x3148, 0x3159, 0x3162, 0x3165),
        (0x3746_5254, 0x28, 0x3168, 0x3173, 0x3184, 0x318d, 0x3190),
        (0x3846_5254, 0x2c, 0x3193, 0x319e, 0x31af, 0x31b8, 0x31bb),
        (0x3946_5254, 0x30, 0x31be, 0x31c9, 0x31da, 0x31e3, 0x31e6),
        (0x4146_5254, 0x34, 0x31e9, 0x31f4, 0x3205, 0x320e, 0x3211),
    ] {
        let index = find(heap, host, trf, tag, load_find, call_find);
        if index == u32::MAX {
            return Ok(0xffff_ff00);
        }
        let pointer = data(heap, host, trf, index, load_data, call_data);
        heap.set_word(trf.wrapping_add(offset), pointer, store);
    }

    let first_pairs = find(heap, host, trf, 0x3246_5254, 0x3214, 0x321f);
    if first_pairs == u32::MAX {
        return Ok(0xffff_ff00);
    }
    let rows = attr(heap, directory, first_pairs, 4, 0x3237);
    heap.set_word(trf.wrapping_add(0x3c), rows, 0x323d);
    if rows != 0 {
        let pairs = host.allocate(heap, rows.wrapping_mul(8), 0x324a);
        zero_pairs(heap, pairs, rows, 0x3260, 0x3266);
        heap.set_word(trf.wrapping_add(0x40), pairs, 0x3277);
    }
    let counts = data(heap, host, trf, first_pairs, 0x327a, 0x3283);
    copy_counts(
        heap,
        trf,
        0x3c,
        0x40,
        counts,
        [0x3286, 0x328f, 0x3292, 0x3294, 0x3297],
    )?;
    let links = find(heap, host, trf, 0x3346_5254, 0x32a2, 0x32ad);
    if links != u32::MAX {
        let source = data(heap, host, trf, links, 0x32b5, 0x32be);
        wire_pairs(
            heap,
            trf,
            0x3c,
            0x40,
            source,
            [0x32c1, 0x32ca, 0x32cd, 0x32d3, 0x32d7, 0x32da, 0x32e0],
        )?;
    }

    let second_pairs = find(heap, host, trf, 0x3446_5254, 0x32e8, 0x32f3);
    if second_pairs == u32::MAX {
        return Ok(0xffff_ff00);
    }
    let rows = attr(heap, directory, second_pairs, 4, 0x330e);
    heap.set_word(trf.wrapping_add(0x44), rows, 0x3314);
    if (rows as i32) > 0 {
        let pairs = host.allocate(heap, rows.wrapping_mul(8), 0x3321);
        zero_pairs(heap, pairs, rows, 0x3337, 0x333d);
        heap.set_word(trf.wrapping_add(0x48), pairs, 0x334e);
    }
    let counts = data(heap, host, trf, second_pairs, 0x3351, 0x335a);
    copy_counts(
        heap,
        trf,
        0x44,
        0x48,
        counts,
        [0x335d, 0x3368, 0x336b, 0x336d, 0x3370],
    )?;
    let links = find(heap, host, trf, 0x3546_5254, 0x337b, 0x3386);
    if links != u32::MAX {
        let source = data(heap, host, trf, links, 0x338e, 0x3396);
        wire_pairs(
            heap,
            trf,
            0x44,
            0x48,
            source,
            [0x3399, 0x33a2, 0x33a5, 0x33aa, 0x33ae, 0x33b1, 0x33b7],
        )?;
    }

    let count = heap.word(trf.wrapping_add(0x10), 0x33bf);
    let flags = host.allocate(heap, count.wrapping_mul(4), 0x33c6);
    let count = heap.word(trf.wrapping_add(0x10), 0x33cb);
    heap.set_word(trf.wrapping_add(0x38), flags, 0x33ce);
    let mut count = count;
    let mut index = 0u32;
    while (index as i32) < (count as i32) {
        if flags == 0 {
            return Err(0x33dd);
        }
        heap.set_word(flags.wrapping_add(index.wrapping_mul(4)), 0, 0x33dd);
        count = heap.word(trf.wrapping_add(0x10), 0x33e0);
        index = index.wrapping_add(1);
    }
    let mode = host.network_mode(heap, 0x33e8)?;
    if mode != u32::MAX {
        return Err(0x3402);
    }
    Ok((mode & !0xff) | 1)
}

/// MisLoad.dll RVA 0x2970. Release owned buffers and the resource reference.
pub fn destroy_trf_02970(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    trf: u32,
    image: u32,
) -> Result<(), u32> {
    let mut pointer = heap.word(trf.wrapping_add(0x18), 0x2973);
    heap.set_word(trf, image.wrapping_add(0xe18c), 0x2978);
    host.free(heap, pointer, 0x297e);
    pointer = heap.word(trf.wrapping_add(0x38), 0x2983);
    heap.set_word(trf.wrapping_add(0x18), 0, 0x2989);
    host.free(heap, pointer, 0x298c);
    pointer = heap.word(trf.wrapping_add(0x40), 0x2991);
    heap.set_word(trf.wrapping_add(0x38), 0, 0x2995);
    host.free(heap, pointer, 0x2998);
    pointer = heap.word(trf.wrapping_add(0x48), 0x299d);
    heap.set_word(trf.wrapping_add(0x40), 0, 0x29a1);
    host.free(heap, pointer, 0x29a4);
    pointer = heap.word(trf.wrapping_add(0x58), 0x29a9);
    heap.set_word(trf.wrapping_add(0x48), 0, 0x29ad);
    host.free(heap, pointer, 0x29b0);
    pointer = heap.word(trf.wrapping_add(0x60), 0x29b5);
    heap.set_word(trf.wrapping_add(0x58), 0, 0x29b9);
    heap.set_word(trf.wrapping_add(0x54), 0, 0x29bc);
    host.free(heap, pointer, 0x29bf);
    let library = heap.word(trf.wrapping_add(0xc), 0x29c4);
    heap.set_word(trf.wrapping_add(0x60), 0, 0x29cc);
    heap.set_word(trf.wrapping_add(0x5c), 0, 0x29cf);
    if library != 0 {
        host.release_library(heap, library, 0x29d6)?;
        heap.set_word(trf.wrapping_add(0xc), 0, 0x29d9);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
