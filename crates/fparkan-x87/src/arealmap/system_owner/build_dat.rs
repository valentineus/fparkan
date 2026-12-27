//! The BuildDat.lst block of ArealMap.dll's System constructor.

use crate::arealmap::arrays::player_rows::{throw, PlayerRowCall, PlayerRowMemory};
use crate::ngi32::driver::Heap;

use super::destructor::destroy_string_061d0;

/// Names and masks passed by the native 0x1ce90 initializer to 0x24c50.
pub const BUILD_DAT_CATEGORIES: [(&str, u32); 12] = [
    ("Bunker_Small", 0x8001_0000),
    ("Bunker_Medium", 0x8002_0000),
    ("Bunker_Large", 0x8004_0000),
    ("Generator", 0x8000_0002),
    ("Mine", 0x8000_0004),
    ("Storage", 0x8000_0008),
    ("Plant", 0x8000_0010),
    ("Hangar", 0x8000_0040),
    ("MainTeleport", 0x8000_0200),
    ("Institute", 0x8000_0400),
    ("Tower_Medium", 0x8010_0000),
    ("Tower_Large", 0x8020_0000),
];

/// Text-mode file and error boundaries used by the constructor.
pub trait BuildDatHost: PlayerRowMemory {
    /// Open the named file in the supplied mode. Zero denotes failure.
    fn open_build_dat(&mut self, heap: &mut Heap, name: u32, mode: u32, site: u32) -> u32;
    /// Read one text-mode byte, including CRT newline translation. None denotes EOF or failure.
    fn read_build_dat(&mut self, heap: &mut Heap, file: u32, site: u32) -> Option<u8>;
    fn close_build_dat(&mut self, heap: &mut Heap, file: u32, site: u32);
    fn build_dat_error(&mut self, heap: &mut Heap, message: u32, site: u32);
}

fn read_line(
    heap: &mut Heap,
    call: PlayerRowCall,
    file: u32,
    host: &mut impl BuildDatHost,
) -> Result<Vec<u8>, [u32; 6]> {
    let mut line = Vec::new();
    loop {
        let site = if line.is_empty() { 0x2d80e } else { 0x2d877 };
        let Some(byte) = host.read_build_dat(heap, file, site) else {
            return Err(throw(heap, call, 6, 0x3ff10));
        };
        if byte == b'\n' {
            break;
        }
        // The native reader writes into a 0x100-byte caller buffer.
        assert!(
            line.len() < 0xff,
            "ArealMap.dll RVA 0x2d862: BuildDat line overflows native buffer"
        );
        line.push(byte);
    }
    if let Some(end) = line.iter().position(|&byte| byte == 0) {
        line.truncate(end);
    }
    Ok(line)
}

fn c_string(heap: &Heap, address: u32, site: u32) -> Vec<u8> {
    let bytes = heap.bytes(address, site);
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .expect("native string terminator");
    bytes[..end].to_vec()
}

fn find_substring(line: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        None
    } else {
        line.windows(needle.len()).position(|part| part == needle)
    }
}

/// ArealMap.dll RVA 0x2e673. Decimal conversion wraps at 32 bits.
fn decimal_2e673(bytes: &[u8]) -> u32 {
    let mut pos = 0;
    while bytes
        .get(pos)
        .is_some_and(|byte| matches!(*byte, b' ' | b'\t'..=b'\r'))
    {
        pos += 1;
    }
    let negative = bytes.get(pos) == Some(&b'-');
    if negative || bytes.get(pos) == Some(&b'+') {
        pos += 1;
    }
    let mut value = 0u32;
    while let Some(&byte) = bytes.get(pos) {
        if !byte.is_ascii_digit() {
            break;
        }
        value = value.wrapping_mul(10).wrapping_add(u32::from(byte - b'0'));
        pos += 1;
    }
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// ArealMap.dll RVA 0x2dce0. Assign the extracted string to a constructed row.
fn assign_string_2dce0(
    heap: &mut Heap,
    row: u32,
    text: &[u8],
    call: PlayerRowCall,
    host: &mut impl BuildDatHost,
) {
    let length = text.len() as u32;
    let capacity = heap.word(row.wrapping_add(4), 0x2dd03);
    if (capacity as i32) < (length as i32) {
        let old = heap.word(row.wrapping_add(8), 0x2dd09);
        if old != 0 {
            host.delete(heap, old, 0x2dd11);
        }
        heap.set_word(row.wrapping_add(8), 0, 0x2dd1b);
        heap.set_word(row.wrapping_add(4), 0, 0x2dd1e);
        let capacity = length.wrapping_add(heap.word(call.image.wrapping_add(0x3ff84), 0x2dd23));
        heap.set_word(row.wrapping_add(4), capacity, 0x2dd2a);
        let data = host.allocate(heap, capacity.wrapping_add(1), 0x2dd2f);
        heap.set_word(row.wrapping_add(8), data, 0x2dd3a);
        for offset in 0..=capacity {
            heap.set_byte(data.wrapping_add(offset), 0, 0x2dd47);
        }
    }
    if length != 0 {
        let data = heap.word(row.wrapping_add(8), 0x2dd60);
        for (offset, &byte) in text.iter().chain(std::iter::once(&0)).enumerate() {
            heap.set_byte(data.wrapping_add(offset as u32), byte, 0x2dd68);
        }
    }
}

/// ArealMap.dll RVA 0x3510, flags 3. Delete the old vector in reverse order.
fn delete_strings_03510(
    heap: &mut Heap,
    rows: u32,
    call: PlayerRowCall,
    host: &mut impl BuildDatHost,
) {
    assert_eq!(
        heap.word(rows, 0x1d434),
        call.image.wrapping_add(0x39be8),
        "ArealMap.dll RVA 0x1d438: unsupported BuildDat vector destructor"
    );
    let base = rows.wrapping_sub(4);
    let count = heap.word(base, 0x351e);
    for index in (0..count).rev() {
        let row = rows.wrapping_add(index.wrapping_mul(12));
        destroy_string_061d0(heap, row, call.image, host);
    }
    host.delete(heap, base, 0x3538);
}

/// ArealMap.dll RVA 0x283b0, as called by the BuildDat block.
fn allocate_strings_283b0(
    heap: &mut Heap,
    slot: u32,
    size: u32,
    call: PlayerRowCall,
    host: &mut impl BuildDatHost,
) -> Result<(), [u32; 6]> {
    if heap.word(slot, 0x283d0) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (size as i32) <= 0 {
        return Ok(());
    }
    let base = host.allocate(heap, size.wrapping_mul(12).wrapping_add(4), 0x2840a);
    let rows = if base != 0 {
        heap.set_word(base, size, 0x28436);
        let rows = base.wrapping_add(4);
        for index in 0..size {
            let row = rows.wrapping_add(index.wrapping_mul(12));
            heap.set_word(row.wrapping_add(4), 0, 0x2dbe4);
            heap.set_word(row.wrapping_add(8), 0, 0x2dbe7);
            heap.set_word(row, call.image.wrapping_add(0x39be8), 0x2dbea);
        }
        rows
    } else {
        0
    };
    heap.set_word(slot, rows, 0x2844e);
    if rows == 0 {
        return Err(throw(heap, call, 8, 0x3d264));
    }
    Ok(())
}

fn load_groups(
    heap: &mut Heap,
    call: PlayerRowCall,
    groups: u32,
    file: u32,
    host: &mut impl BuildDatHost,
) -> Result<(), [u32; 6]> {
    for index in 0..12u32 {
        let group = groups.wrapping_add(index.wrapping_mul(0x58));
        let key = c_string(heap, group, 0x1d3f6);
        let count = loop {
            let mut line = read_line(heap, call, file, host)?;
            if let Some(comment) = find_substring(&line, b"//") {
                line.truncate(comment);
            }
            if let Some(start) = find_substring(&line, &key) {
                break decimal_2e673(&line[start + key.len()..]);
            }
        };
        let slot = group.wrapping_add(0x50);
        let old = heap.word(slot, 0x1d42a);
        if old != 0 {
            delete_strings_03510(heap, old, call, host);
        }
        heap.set_word(slot, 0, 0x1d444);
        heap.set_word(group.wrapping_add(0x4c), 0, 0x1d44e);
        heap.set_word(group.wrapping_add(0x48), 0, 0x1d454);
        let capacity = heap
            .word(group.wrapping_add(0x54), 0x1d446)
            .wrapping_add(count);
        allocate_strings_283b0(heap, slot, capacity, call, host)?;
        let step = heap.word(group.wrapping_add(0x54), 0x1d462);
        heap.set_word(group.wrapping_add(0x48), count, 0x1d46a);
        heap.set_word(group.wrapping_add(0x4c), step.wrapping_add(count), 0x1d470);
        let mut row_index = 0u32;
        while (row_index as i32) < (count as i32) {
            let line = read_line(heap, call, file, host)?;
            let extracted = line
                .iter()
                .position(|&byte| byte == b'"')
                .map(|start| {
                    let tail = &line[start + 1..];
                    &tail[..tail
                        .iter()
                        .position(|&byte| byte == b'"')
                        .unwrap_or(tail.len())]
                })
                .unwrap_or_default();
            if extracted.is_empty() {
                host.build_dat_error(heap, call.image.wrapping_add(0x3e660), 0x1d4f4);
            } else {
                let rows = heap.word(slot, 0x1d4d2);
                assign_string_2dce0(
                    heap,
                    rows.wrapping_add(row_index.wrapping_mul(12)),
                    extracted,
                    call,
                    host,
                );
            }
            row_index = row_index.wrapping_add(1);
        }
    }
    Ok(())
}

/// ArealMap.dll RVA 0x1d34e through 0x1d540. Replace the twelve module-owned
/// BuildDat arrays. `groups` addresses the first 0x58-byte category object.
pub fn load_build_dat_1d34e(
    heap: &mut Heap,
    call: PlayerRowCall,
    groups: u32,
    host: &mut impl BuildDatHost,
) -> Result<(), [u32; 6]> {
    let file = host.open_build_dat(
        heap,
        call.image.wrapping_add(0x3e64c),
        call.image.wrapping_add(0x3e648),
        0x2d79f,
    );
    if file == 0 {
        return Err(throw(heap, call, 10, 0x3e64c));
    }
    if load_groups(heap, call, groups, file, host).is_err() {
        // The constructor catches this exception before destroying the stream.
        host.build_dat_error(heap, call.image.wrapping_add(0x3e690), 0x1d50f);
        heap.set_word(call.exception, call.image.wrapping_add(0x39be0), 0x2ca00);
    }
    host.close_build_dat(heap, file, 0x2d741);
    Ok(())
}

#[cfg(test)]
mod tests;
