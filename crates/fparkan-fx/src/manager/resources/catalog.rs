//! Effect's process-wide resource catalog.

use super::{resize_rows_4f60, resize_slots_5000, RowAllocator};
use crate::manager::transforms::{read_word, write_word, TransformError};
use fparkan_x87::ngi32::driver::Heap;
use std::cmp::Ordering;

const NAMES: u32 = 0x238e0;
const ARCHIVES: u32 = 0x238f0;
const PAYLOADS: u32 = 0x23900;
const LENGTHS: u32 = 0x23910;
const REFERENCES: u32 = 0x23920;

/// Calls made by the catalog to the CRT registrar and the resource library.
/// Each receiver is the current raw interface returned by the preceding call.
pub trait CatalogHost: RowAllocator {
    fn register_cleanup(
        &mut self,
        heap: &mut Heap,
        callback: u32,
        rva: u32,
    ) -> Result<(), TransformError>;
    fn open_archive(
        &mut self,
        heap: &mut Heap,
        key: &[u8; 32],
        mode: u32,
        rva: u32,
    ) -> Result<u32, TransformError>;
    fn find_resource(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        key: &[u8; 32],
        rva: u32,
    ) -> Result<u32, TransformError>;
    fn resource_address(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        ordinal: u32,
        touch: u32,
        rva: u32,
    ) -> Result<u32, TransformError>;
    fn resource_length(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        ordinal: u32,
        rva: u32,
    ) -> Result<u32, TransformError>;
    fn release_archive(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        rva: u32,
    ) -> Result<(), TransformError>;
}

/// Which fixed input lacks a terminator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyHalf {
    Archive,
    Name,
}

/// The native scan needs bytes beyond the supplied input, or an Effect operand
/// or external call failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogError {
    UnterminatedInput { half: KeyHalf, rva: u32 },
    Effect(TransformError),
}

impl From<TransformError> for CatalogError {
    fn from(error: TransformError) -> Self {
        Self::Effect(error)
    }
}

impl std::fmt::Display for CatalogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::UnterminatedInput { half, rva } => write!(
                f,
                "Effect.dll RVA {rva:#x}: {half:?} input has no NUL in 32 bytes"
            ),
            Self::Effect(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CatalogError {}

/// Effect.dll RVA 0x41d0. Initialize the five catalog headers and register their
/// cleanup with the current CRT registrar.
///
/// # Errors
/// Returns the first inaccessible operand or registrar error.
pub fn initialize_catalog_41d0(
    heap: &mut Heap,
    image: u32,
    host: &mut impl CatalogHost,
) -> Result<(), TransformError> {
    for (header, table, sites) in [
        (NAMES, 0x1e4f4, [0x41dc, 0x41e1, 0x41e6, 0x41eb]),
        (ARCHIVES, 0x1e4f0, [0x41f5, 0x41fa, 0x41ff, 0x4204]),
        (PAYLOADS, 0x1e4ec, [0x420e, 0x4213, 0x4218, 0x421d]),
        (LENGTHS, 0x1e4f8, [0x4227, 0x422c, 0x4231, 0x4236]),
        (REFERENCES, 0x1e4f8, [0x423c, 0x4241, 0x4246, 0x424b]),
    ] {
        let address = image.wrapping_add(header);
        for (offset, value, rva) in [
            (4, 0, sites[0]),
            (8, 0, sites[1]),
            (12, 0, sites[2]),
            (0, image.wrapping_add(table), sites[3]),
        ] {
            write_word(heap, address.wrapping_add(offset), value, rva)?;
        }
    }
    host.register_cleanup(heap, image.wrapping_add(0x4260), 0x4251)
}

/// Effect.dll RVA 0x4260. Release live archives, then the five arrays in reverse
/// order. The native function resets each table word before freeing its data.
///
/// # Errors
/// Returns the first inaccessible operand or callback error. Earlier releases
/// and writes remain visible.
pub fn release_catalog_4260(
    heap: &mut Heap,
    image: u32,
    host: &mut impl CatalogHost,
) -> Result<(), TransformError> {
    let mut index = 0u32;
    let mut count = read_word(heap, image.wrapping_add(NAMES + 8), 0x4260)?;
    while index < count {
        let refs = read_word(heap, image.wrapping_add(REFERENCES + 4), 0x426c)?;
        if read_word(heap, refs.wrapping_add(index.wrapping_mul(4)), 0x4271)? != 0 {
            let archives = read_word(heap, image.wrapping_add(ARCHIVES + 4), 0x4277)?;
            let receiver = read_word(heap, archives.wrapping_add(index.wrapping_mul(4)), 0x427d)?;
            host.release_archive(heap, receiver, 0x4282)?;
        }
        count = read_word(heap, image.wrapping_add(NAMES + 8), 0x4285)?;
        index = index.wrapping_add(1);
    }
    for (header, table, load, reset, free) in [
        (REFERENCES, 0x1e4f8, 0x428f, 0x429b, 0x42a4),
        (LENGTHS, 0x1e4f8, 0x42ac, 0x42b1, 0x42bd),
        (PAYLOADS, 0x1e4ec, 0x42c5, 0x42ca, 0x42d9),
        (ARCHIVES, 0x1e4f0, 0x42e1, 0x42e6, 0x42f5),
        (NAMES, 0x1e4f4, 0x42fd, 0x4302, 0x4311),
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

fn copy_key(
    scratch: &mut [u8; 64],
    input: Option<&[u8; 32]>,
    half: KeyHalf,
) -> Result<(), CatalogError> {
    let (start, rva) = match half {
        KeyHalf::Archive => (0, 0x4334),
        KeyHalf::Name => (32, 0x4364),
    };
    if let Some(input) = input {
        let end = input
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(CatalogError::UnterminatedInput { half, rva })?;
        scratch[start..=start + end].copy_from_slice(&input[..=end]);
    } else {
        scratch[start] = 0;
    }
    Ok(())
}

fn compare_key(heap: &Heap, address: u32, key: &[u8; 32]) -> Result<bool, TransformError> {
    let mut fault = None;
    let order = fparkan_nres::strcmpi_307b0(
        |i| key[i],
        |i| {
            let at = address.wrapping_add(i as u32);
            if at == 0 || !heap.mapped(at) {
                fault = Some(TransformError::Read {
                    rva: 0x1d1c3,
                    address: at,
                });
                0
            } else {
                heap.byte(at, 0x1d1c3)
            }
        },
    );
    if let Some(error) = fault {
        return Err(error);
    }
    Ok(order == Ordering::Equal)
}

fn publish_key(
    heap: &mut Heap,
    address: u32,
    key: &[u8; 64],
    rva: u32,
) -> Result<(), TransformError> {
    for (i, word) in key.chunks_exact(4).enumerate() {
        write_word(
            heap,
            address.wrapping_add(i as u32 * 4),
            u32::from_le_bytes(word.try_into().unwrap()),
            rva,
        )?;
    }
    Ok(())
}

/// Effect.dll RVA 0x4320. Open or reuse a resource catalog row. The caller's
/// scratch retains bytes after each copied NUL, as in the native stack frame.
/// The raw result is a zero-based index or `u32::MAX` on failure.
///
/// # Errors
/// Returns the first inaccessible operand, callback error, or missing NUL in a
/// supplied fixed-size input. Earlier writes and callback effects remain visible.
pub fn open_resource_4320(
    heap: &mut Heap,
    image: u32,
    _manager: u32,
    archive: Option<&[u8; 32]>,
    name: Option<&[u8; 32]>,
    key_scratch: &mut [u8; 64],
    host: &mut impl CatalogHost,
) -> Result<u32, CatalogError> {
    copy_key(key_scratch, archive, KeyHalf::Archive)?;
    copy_key(key_scratch, name, KeyHalf::Name)?;
    if key_scratch[0] == 0 || key_scratch[32] == 0 {
        return Ok(u32::MAX);
    }
    let archive_key: &[u8; 32] = key_scratch[..32].try_into().unwrap();
    let name_key: &[u8; 32] = key_scratch[32..].try_into().unwrap();
    let mut index = 0u32;
    let mut count = read_word(heap, image.wrapping_add(NAMES + 8), 0x43a4)?;
    while index < count {
        let names = read_word(heap, image.wrapping_add(NAMES + 4), 0x43b1)?;
        let row = names.wrapping_add(index.wrapping_shl(6));
        if compare_key(heap, row, archive_key)?
            && compare_key(heap, row.wrapping_add(0x20), name_key)?
        {
            let refs = read_word(heap, image.wrapping_add(REFERENCES + 4), 0x43e1)?;
            let at = refs.wrapping_add(index.wrapping_mul(4));
            let value = read_word(heap, at, 0x43e6)?;
            if value != 0 {
                write_word(heap, at, value.wrapping_add(1), 0x4436)?;
                return Ok(index);
            }
        }
        count = read_word(heap, image.wrapping_add(NAMES + 8), 0x43ec)?;
        index = index.wrapping_add(1);
    }
    let mut vacant = 0u32;
    if count != 0 {
        let refs = read_word(heap, image.wrapping_add(REFERENCES + 4), 0x43ff)?;
        while vacant < count {
            if read_word(heap, refs.wrapping_add(vacant.wrapping_mul(4)), 0x4405)? == 0 {
                break;
            }
            vacant = vacant.wrapping_add(1);
        }
    }
    let receiver = host.open_archive(heap, archive_key, 4, 0x4419)?;
    if receiver == 0 {
        return Ok(u32::MAX);
    }
    let ordinal = host.find_resource(heap, receiver, name_key, 0x444c)?;
    if ordinal == u32::MAX {
        host.release_archive(heap, receiver, 0x445a)?;
        return Ok(u32::MAX);
    }
    let payload = host.resource_address(heap, receiver, ordinal, 0, 0x446f)?;
    let length = host.resource_length(heap, receiver, ordinal, 0x447a)?;
    let current = read_word(heap, image.wrapping_add(NAMES + 8), 0x447d)?;
    if vacant == current {
        resize_rows_4f60(
            heap,
            image.wrapping_add(NAMES),
            current.wrapping_add(1),
            host,
        )?;
        let names = read_word(heap, image.wrapping_add(NAMES + 4), 0x449d)?;
        publish_key(
            heap,
            names.wrapping_add(current.wrapping_shl(6)),
            key_scratch,
            0x44b1,
        )?;
        for (header, value, count_rva, ptr_rva, store_rva) in [
            (ARCHIVES, receiver, 0x44b3, 0x44c6, 0x44d1),
            (PAYLOADS, payload, 0x44d4, 0x44e2, 0x44eb),
            (LENGTHS, length, 0x44ee, 0x4501, 0x4510),
            (REFERENCES, 1, 0x4513, 0x4521, 0x452a),
        ] {
            let at = image.wrapping_add(header);
            let count = read_word(heap, at.wrapping_add(8), count_rva)?;
            resize_slots_5000(heap, at, count.wrapping_add(1), host)?;
            let data = read_word(heap, at.wrapping_add(4), ptr_rva)?;
            write_word(
                heap,
                data.wrapping_add(count.wrapping_mul(4)),
                value,
                store_rva,
            )?;
        }
    } else {
        let names = read_word(heap, image.wrapping_add(NAMES + 4), 0x453a)?;
        publish_key(
            heap,
            names.wrapping_add(vacant.wrapping_shl(6)),
            key_scratch,
            0x4550,
        )?;
        for (header, value, ptr_rva, store_rva) in [
            (ARCHIVES, receiver, 0x4552, 0x455a),
            (PAYLOADS, payload, 0x455d, 0x4567),
            (LENGTHS, length, 0x456a, 0x4570),
            (REFERENCES, 1, 0x4573, 0x457b),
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

#[cfg(test)]
mod tests;
