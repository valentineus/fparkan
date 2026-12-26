//! Effect.dll's process-wide sound catalog and per-manager sound handles.

use super::{
    catalog::CatalogHost,
    sound_rows::{
        append_sound_key_6ac0, append_sound_word_from, construct_sound_archives_6990,
        construct_sound_payloads_6a70, construct_sound_words_69b0, resize_sound_rows_6c80,
        sound_keys_equal_71e0,
    },
};
use crate::manager::transforms::{read_word, write_word, EffectArithmetic, TransformError};
use fparkan_x87::ngi32::driver::Heap;

const INITIALIZED: u32 = 0x23b58;
const KEYS: u32 = 0x23d78;
const ARCHIVES: u32 = 0x23d88;
const PAYLOADS: u32 = 0x23d98;
const LENGTHS: u32 = 0x23da8;
const REFERENCES: u32 = 0x23db8;

/// The sound receiver at manager +0x2c, virtual slot +0x24. Its raw return
/// value is decremented by the caller, including a zero return.
pub trait SoundProviderHost: CatalogHost {
    fn create_sound(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        count: u32,
        parameters: [u32; 2],
        rva: u32,
        arithmetic: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError>;
}

fn read_byte(heap: &Heap, address: u32, rva: u32) -> Result<u8, TransformError> {
    if address == 0 || !heap.mapped(address) {
        Err(TransformError::Read { rva, address })
    } else {
        Ok(heap.byte(address, rva))
    }
}

fn write_byte(heap: &mut Heap, address: u32, value: u8, rva: u32) -> Result<(), TransformError> {
    heap.try_store_u8(address, value)
        .map_err(|address| TransformError::Write { rva, address })
}

fn key_half(heap: &Heap, address: u32, rva: u32) -> Result<[u8; 32], TransformError> {
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = read_byte(heap, address.wrapping_add(i as u32), rva)?;
        if *byte == 0 {
            break;
        }
    }
    Ok(bytes)
}

fn initialize(
    heap: &mut Heap,
    image: u32,
    host: &mut impl CatalogHost,
) -> Result<(), TransformError> {
    let flag = read_byte(heap, image.wrapping_add(INITIALIZED), 0x65a3)?;
    if flag & 1 != 0 {
        return Ok(());
    }
    write_byte(heap, image.wrapping_add(INITIALIZED), flag | 1, 0x65c2)?;
    let keys = image.wrapping_add(KEYS);
    for (offset, value, rva) in [
        (4, 0, 0x65c8),
        (8, 0, 0x65ce),
        (12, 0, 0x65d4),
        (0, image.wrapping_add(0x1e4f4), 0x65da),
    ] {
        write_word(heap, keys.wrapping_add(offset), value, rva)?;
    }
    construct_sound_archives_6990(heap, image.wrapping_add(ARCHIVES), image)?;
    construct_sound_payloads_6a70(heap, image.wrapping_add(PAYLOADS), image)?;
    construct_sound_words_69b0(heap, image.wrapping_add(LENGTHS), image)?;
    construct_sound_words_69b0(heap, image.wrapping_add(REFERENCES), image)?;
    host.register_cleanup(heap, image.wrapping_add(0x6890), 0x660c)
}

/// Effect.dll RVA 0x6890. Release live archives and the five catalog arrays.
/// The initialization bit remains set, as in the native cleanup.
pub fn release_sound_catalog_6890(
    heap: &mut Heap,
    image: u32,
    host: &mut impl CatalogHost,
) -> Result<(), TransformError> {
    let mut index = 0u32;
    let mut count = read_word(heap, image.wrapping_add(KEYS + 8), 0x6890)?;
    while index < count {
        let refs = read_word(heap, image.wrapping_add(REFERENCES + 4), 0x689c)?;
        if read_word(heap, refs.wrapping_add(index.wrapping_mul(4)), 0x68a1)? != 0 {
            let archives = read_word(heap, image.wrapping_add(ARCHIVES + 4), 0x68a7)?;
            let receiver = read_word(heap, archives.wrapping_add(index.wrapping_mul(4)), 0x68ad)?;
            host.release_archive(heap, receiver, 0x68b2)?;
        }
        count = read_word(heap, image.wrapping_add(KEYS + 8), 0x68b5)?;
        index = index.wrapping_add(1);
    }
    for (header, table, load, reset, free) in [
        (REFERENCES, 0x1e4f8, 0x68bf, 0x68cb, 0x68d4),
        (LENGTHS, 0x1e4f8, 0x68dc, 0x68e1, 0x68ed),
        (PAYLOADS, 0x1e5f8, 0x68f5, 0x68fa, 0x6909),
        (ARCHIVES, 0x1e4f0, 0x6911, 0x6916, 0x6925),
        (KEYS, 0x1e4f4, 0x692d, 0x6932, 0x6941),
    ] {
        let at = image.wrapping_add(header);
        let block = read_word(heap, at.wrapping_add(4), load)?;
        write_word(heap, at, image.wrapping_add(table), reset)?;
        if block != 0 {
            host.free(heap, block, free)?;
        }
    }
    Ok(())
}

// Return the process catalog index, retaining the first vacant slot across
// archive callbacks. The caller's key is read again after those callbacks.
fn sound_index(
    heap: &mut Heap,
    image: u32,
    key: u32,
    host: &mut impl CatalogHost,
) -> Result<u32, TransformError> {
    if read_byte(heap, key, 0x661c)? == 0 || read_byte(heap, key.wrapping_add(32), 0x6621)? == 0 {
        return Ok(u32::MAX);
    }
    let mut index = 0u32;
    let mut count = read_word(heap, image.wrapping_add(KEYS + 8), 0x6633)?;
    while index < count {
        let keys = read_word(heap, image.wrapping_add(KEYS + 4), 0x6640)?;
        let row = keys.wrapping_add(index.wrapping_mul(64));
        let equal = sound_keys_equal_71e0(heap, row, key)? != 0;
        let refs = read_word(heap, image.wrapping_add(REFERENCES + 4), 0x664f)?;
        if equal {
            let at = refs.wrapping_add(index.wrapping_mul(4));
            let value = read_word(heap, at, 0x6659)?;
            if value != 0 {
                let value = read_word(heap, at, 0x666e)?;
                write_word(heap, at, value.wrapping_add(1), 0x6674)?;
                return Ok(index);
            }
        }
        count = read_word(heap, image.wrapping_add(KEYS + 8), 0x665f)?;
        index = index.wrapping_add(1);
    }
    let refs = read_word(heap, image.wrapping_add(REFERENCES + 4), 0x667c)?;
    let mut vacant = 0u32;
    while vacant < count && read_word(heap, refs.wrapping_add(vacant.wrapping_mul(4)), 0x6688)? != 0
    {
        vacant = vacant.wrapping_add(1);
    }
    let archive_key = key_half(heap, key, 0x6698)?;
    let receiver = host.open_archive(heap, &archive_key, 4, 0x6698)?;
    if receiver == 0 {
        return Ok(u32::MAX);
    }
    let name_key = key_half(heap, key.wrapping_add(32), 0x66b1)?;
    let ordinal = host.find_resource(heap, receiver, &name_key, 0x66b1)?;
    if ordinal == u32::MAX {
        host.release_archive(heap, receiver, 0x66c1)?;
        return Ok(u32::MAX);
    }
    let payload = host.resource_address(heap, receiver, ordinal, 0, 0x66d5)?;
    let length = host.resource_length(heap, receiver, ordinal, 0x66e4)?;
    let current = read_word(heap, image.wrapping_add(KEYS + 8), 0x66eb)?;
    if vacant == current {
        append_sound_key_6ac0(heap, image.wrapping_add(KEYS), key, host)?;
        for (header, value) in [
            (ARCHIVES, receiver),
            (PAYLOADS, payload),
            (LENGTHS, length),
            (REFERENCES, 1),
        ] {
            append_sound_word_from(heap, image.wrapping_add(header), host, |_| Ok(value))?;
        }
    } else {
        let keys = read_word(heap, image.wrapping_add(KEYS + 4), 0x6745)?;
        let destination = keys.wrapping_add(vacant.wrapping_mul(64));
        for i in 0..16u32 {
            let word = read_word(heap, key.wrapping_add(i * 4), 0x6756)?;
            write_word(heap, destination.wrapping_add(i * 4), word, 0x6756)?;
        }
        for (header, value, ptr_rva, store_rva) in [
            (ARCHIVES, receiver, 0x6758, 0x6762),
            (PAYLOADS, payload, 0x6765, 0x676f),
            (LENGTHS, length, 0x6772, 0x677b),
            (REFERENCES, 1, 0x677e, 0x6784),
        ] {
            let data = read_word(heap, image.wrapping_add(header + 4), ptr_rva)?;
            write_word(
                heap,
                data.wrapping_add(vacant.wrapping_mul(4)),
                value,
                store_rva,
            )?;
        }
    }
    Ok(vacant)
}

/// Effect.dll RVA 0x65a0. Acquire or recycle a manager's sound handle.
///
/// `key` addresses the caller's 64-byte archive/name key. The high three bytes
/// of `row_scratch` are the caller's retained stack word at +0x28.
pub fn get_sound_65a0(
    heap: &mut Heap,
    image: u32,
    manager: u32,
    key: u32,
    mode: u32,
    row_scratch: u32,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl SoundProviderHost,
) -> Result<u32, TransformError> {
    initialize(heap, image, host)?;
    let selected = sound_index(heap, image, key, host)?;
    let count = read_word(heap, manager.wrapping_add(0x8c), 0x678f)?;
    if count != 0 {
        let rows = read_word(heap, manager.wrapping_add(0x88), 0x679d)?;
        for i in 0..count {
            let row = rows.wrapping_add(i.wrapping_mul(12));
            if read_byte(heap, row.wrapping_add(4), 0x67a3)? == 0
                && read_word(heap, row, 0x67aa)? == selected
            {
                let rows = read_word(heap, manager.wrapping_add(0x88), 0x67ba)?;
                write_byte(
                    heap,
                    rows.wrapping_add(i.wrapping_mul(12)).wrapping_add(4),
                    1,
                    0x67c6,
                )?;
                let rows = read_word(heap, manager.wrapping_add(0x88), 0x67cb)?;
                return read_word(
                    heap,
                    rows.wrapping_add(i.wrapping_mul(12)).wrapping_add(8),
                    0x67d3,
                );
            }
        }
    }
    let global_count = read_word(heap, image.wrapping_add(KEYS + 8), 0x67df)?;
    let payload = if selected < global_count {
        let data = read_word(heap, image.wrapping_add(PAYLOADS + 4), 0x67e7)?;
        read_word(heap, data.wrapping_add(selected.wrapping_mul(4)), 0x67ed)?
    } else {
        0
    };
    let flags = match mode {
        1 => 0x200,
        2 => 2,
        3 => 0x202,
        _ => 0,
    };
    let receiver = read_word(heap, manager.wrapping_add(0x2c), 0x682e)?;
    if receiver == 0 {
        return Err(TransformError::Read {
            rva: 0x6838,
            address: 0,
        });
    }
    let handle = host
        .create_sound(heap, receiver, 1, [payload, flags], 0x683b, arithmetic)?
        .wrapping_sub(1);
    let count = read_word(heap, manager.wrapping_add(0x8c), 0x6849)?;
    resize_sound_rows_6c80(
        heap,
        manager.wrapping_add(0x84),
        count.wrapping_add(1),
        host,
    )?;
    let rows = read_word(heap, manager.wrapping_add(0x88), 0x685a)?;
    let row = rows.wrapping_add(count.wrapping_mul(12));
    write_word(heap, row, selected, 0x6868)?;
    write_word(heap, row.wrapping_add(4), (row_scratch & !0xff) | 1, 0x686a)?;
    write_word(heap, row.wrapping_add(8), handle, 0x686d)?;
    Ok(handle)
}

#[cfg(test)]
mod tests;
