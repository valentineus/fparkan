//! Ngi32.dll directory operations on an expanded RsLi memory image.
//! The caller supplies all addressed bytes, including the prefix for negative
//! indices. Names have a NUL in their first 16 bytes. Errors are the argument
//! of ngiProcessError at the boundary of the call.

use super::EntryMeta;
use std::cmp::Ordering;

const RSLI: u32 = u32::from_le_bytes(*b"RsLi");

// Ngi32.dll RVA 0x19420, rsOpenLib. Only the directory fields are needed
// here. Payload addresses are relative to the start of the archive.
pub(super) fn expanded_directory(entries: &[EntryMeta], overlay: u32) -> Vec<u8> {
    let mut bytes = vec![0; 0x38 + entries.len() * 64];
    bytes[..4].copy_from_slice(&RSLI.to_le_bytes());
    bytes[4..8].copy_from_slice(&(entries.len() as u32).to_le_bytes());
    bytes[8..12].copy_from_slice(&overlay.to_le_bytes());
    bytes[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    bytes[32..36].copy_from_slice(&u32::MAX.to_le_bytes());
    for (row, entry) in bytes[0x38..].chunks_exact_mut(64).zip(entries) {
        row[..12].copy_from_slice(&entry.name_raw);
        row[16..20].copy_from_slice(&entry.flags.to_le_bytes());
        row[20..24].copy_from_slice(&i32::from(entry.sort_to_original).to_le_bytes());
        row[24..28].copy_from_slice(&entry.unpacked_size.to_le_bytes());
        row[28..32].copy_from_slice(&(entry.data_offset as u32).to_le_bytes());
        row[32..36].copy_from_slice(&entry.packed_size.to_le_bytes());
    }
    bytes
}

fn dword(memory: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(memory[offset..offset + 4].try_into().unwrap())
}

fn row(base: u32, index: u32) -> usize {
    base.wrapping_add(0x38).wrapping_add(index << 6) as usize
}

/// Ngi32.dll RVA 0x19bc0, rsFind. A miss returns 0xffffffff.
pub fn rs_find(memory: &[u8], base: u32, query: &[u8]) -> Result<u32, u32> {
    if dword(memory, base as usize) != RSLI {
        return Err(5);
    }
    let mut key = [0; 16];
    let len = query.len().min(15);
    key[..len].copy_from_slice(&query[..len]);
    let end = key.iter().position(|&b| b == 0).unwrap();
    let key = &mut key[..end];
    key.make_ascii_uppercase(); // Ngi32.dll RVA 0x30867, C locale.
    let mapped = |i: i32| dword(memory, row(base, i as u32) + 20);
    let name = |i| {
        let start = row(base, i);
        let bytes = &memory[start..start + 16];
        &bytes[..bytes.iter().position(|&b| b == 0).unwrap()]
    };
    let count = dword(memory, base as usize + 4) as i32;
    let mut lo = 0;
    let mut hi = count.wrapping_sub(1);
    while lo < hi {
        let mid = lo + ((hi - lo) >> 1);
        let index = mapped(mid);
        match key[..].cmp(name(index)) {
            Ordering::Less => hi = mid - 1,
            Ordering::Greater => lo = mid + 1,
            Ordering::Equal => return Ok(index),
        }
    }
    if lo != hi {
        return Ok(u32::MAX);
    }
    let index = mapped(hi);
    if name(index) == key {
        return Ok(index);
    }
    for i in 0..count {
        if name(i as u32) == key {
            return Ok(i as u32);
        }
    }
    Ok(u32::MAX)
}

/// Ngi32.dll RVA 0x19d60, rsGetInfo. EAX is relative to the library base.
pub fn rs_get_info(memory: &[u8], base: u32, index: i32, out: &mut [u8; 20]) -> Result<u32, u32> {
    if dword(memory, base as usize) != RSLI {
        return Err(5);
    }
    if index >= dword(memory, base as usize + 4) as i32 {
        return Err(3);
    }
    let mut cursor = row(base, index as u32);
    out[..4].copy_from_slice(&memory[cursor + 24..cursor + 28]);
    for byte in &mut out[4..] {
        *byte = memory[cursor];
        cursor += 1;
        if *byte == 0 {
            break;
        }
    }
    Ok((cursor as u32).wrapping_sub(base))
}

/// Ngi32.dll RVA 0x19db0, rsGetPackMethod.
pub fn rs_get_pack_method(memory: &[u8], base: u32, index: i32) -> Result<u32, u32> {
    if dword(memory, base as usize) != RSLI {
        return Err(5);
    }
    if index >= dword(memory, base as usize + 4) as i32 {
        return Err(3);
    }
    Ok(dword(memory, row(base.wrapping_add(16), index as u32)) & 0x1c0)
}

/// Ngi32.dll RVA 0x19df0, rsLibNum.
#[must_use]
pub fn rs_lib_num(memory: &[u8], base: u32) -> u32 {
    dword(memory, base as usize + 4)
}
