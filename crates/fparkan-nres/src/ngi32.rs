//! NRes directory comparators. ECX and EDX point at adjacent 64-byte
//! rows. The caller tests AL, but the oracle also compares the rest of EAX.

use super::{cmp_ascii_casefold, ENTRY_LEN};

type Row = [u8; ENTRY_LEN];

fn word(row: &Row, offset: usize) -> u32 {
    u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap())
}

/// Ngi32.dll RVA 0x12690.
pub fn by_attr1(left: &Row, right: &Row) -> u32 {
    u32::from(word(left, 4) <= word(right, 4))
}

/// Ngi32.dll RVA 0x126a0.
pub fn by_type(left: &Row, right: &Row) -> u32 {
    u32::from(word(left, 0) <= word(right, 0))
}

/// Ngi32.dll RVA 0x126b0. MOV AL,CL preserves the upper bytes of _stricmp.
pub fn by_name(left: &Row, right: &Row) -> u32 {
    let result = cmp_ascii_casefold(&left[20..56], &right[20..56]) as i32;
    (result as u32 & 0xffff_ff00) | u32::from(result <= 0)
}

/// Ngi32.dll RVA 0x126d0.
pub fn by_attr2(left: &Row, right: &Row) -> u32 {
    u32::from(word(left, 8) <= word(right, 8))
}

/// Ngi32.dll RVA 0x126e0.
pub fn by_attr1_attr2(left: &Row, right: &Row) -> u32 {
    let (a, b) = (word(left, 4), word(right, 4));
    if a < b {
        return 1;
    }
    if a != b {
        return 0;
    }
    u32::from(word(left, 8) <= word(right, 8))
}

/// Ngi32.dll RVA 0x12700.
pub fn by_type_name(left: &Row, right: &Row) -> u32 {
    let (a, b) = (word(left, 0), word(right, 0));
    if a < b {
        return 1;
    }
    if a != b {
        return 0;
    }
    u32::from(cmp_ascii_casefold(&left[20..56], &right[20..56]).is_le())
}

/// Ngi32.dll RVA 0x12730.
pub fn by_attr1_name(left: &Row, right: &Row) -> u32 {
    let (a, b) = (word(left, 4), word(right, 4));
    if a < b {
        return 1;
    }
    if a != b {
        return 0;
    }
    u32::from(cmp_ascii_casefold(&left[20..56], &right[20..56]).is_le())
}

/// Ngi32.dll RVA 0x12760.
pub fn by_attr2_name(left: &Row, right: &Row) -> u32 {
    let (a, b) = (word(left, 8), word(right, 8));
    if a < b {
        return 1;
    }
    if a != b {
        return 0;
    }
    u32::from(cmp_ascii_casefold(&left[20..56], &right[20..56]).is_le())
}

/// Ngi32.dll RVA 0x12790. Both modes 5 and 6 select this entry.
pub fn by_type_attr1(left: &Row, right: &Row) -> u32 {
    let (a, b) = (word(left, 0), word(right, 0));
    if a < b {
        return 1;
    }
    if a != b {
        return 0;
    }
    u32::from(word(left, 4) <= word(right, 4))
}

/// Ngi32.dll RVA 0x127b0.
pub fn by_type_attr1_attr2(left: &Row, right: &Row) -> u32 {
    let (a, b) = (word(left, 0), word(right, 0));
    if a < b {
        return 1;
    }
    if a != b {
        return 0;
    }
    let (a, b) = (word(left, 4), word(right, 4));
    if a < b {
        return 1;
    }
    if a != b {
        return 0;
    }
    u32::from(word(left, 8) <= word(right, 8))
}
