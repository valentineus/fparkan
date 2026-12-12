//! iron3d.dll contact methods. The observed clan provides vtable slot +0x20.

/// iron3d.dll RVA 0x395b0.
pub(super) fn relation_zero(observer: u32, query: &mut impl FnMut(u32) -> i32) -> u32 {
    u32::from(query(observer) == 0)
}

/// iron3d.dll RVA 0x395d0.
pub(super) fn relation_one(observer: u32, query: &mut impl FnMut(u32) -> i32) -> u32 {
    u32::from(query(observer) == 1)
}

/// iron3d.dll RVA 0x395f0.
pub(super) fn relation_two(observer: u32, query: &mut impl FnMut(u32) -> i32) -> u32 {
    u32::from(query(observer) == 2)
}

/// iron3d.dll RVA 0x39610, DWORD at clan + 0x0c.
pub(super) fn mode_three(mode: u32) -> u32 {
    u32::from(mode == 3)
}

/// iron3d.dll RVA 0x39620, DWORD at clan + 0x0c.
pub(super) fn mode_zero(mode: u32) -> u32 {
    u32::from(mode == 0)
}

/// iron3d.dll RVA 0x658a0. Mode and query belong to the target clan,
/// at mission + 0x724 + target * 0x68. Each predicate makes its own call.
pub(super) fn contact_color(
    observer: u32,
    target: u32,
    mode: u32,
    query: &mut impl FnMut(u32) -> i32,
) -> u32 {
    if target == observer {
        return 0xff80_80ff;
    }
    if mode_zero(mode) != 0 {
        return 0xffff_ff00;
    }
    if mode_three(mode) != 0 {
        return 0xffa0_a0a0;
    }
    if relation_one(observer, query) != 0 {
        return 0xffff_00ff;
    }
    if relation_two(observer, query) != 0 {
        return 0xff00_ffff;
    }
    let mask = relation_zero(observer, query).wrapping_neg();
    (mask & 0xffff_0100).wrapping_add(0xffff_ff00)
}

/// iron3d.dll RVA 0x9f460. The comparisons at 0x9f466, 0x9f470
/// and 0x9f4c9 are signed. EAX is an icon index, including the -1 sentinel.
pub(super) fn building_icon(class: u32) -> u32 {
    let signed = class as i32;
    if signed <= 0x8000_0400u32 as i32 {
        if class == 0x8000_0400 {
            return 7;
        }
        if signed <= 0x8000_0010u32 as i32 {
            return match class {
                0x8000_0010 => 3,
                0x8000_0002 => 0,
                0x8000_0004 => 1,
                0x8000_0008 => 2,
                _ => u32::MAX,
            };
        }
        return match class {
            0x8000_0040 => 5,
            0x8000_0200 => 9,
            _ => u32::MAX,
        };
    }
    if signed <= 0x8004_0000u32 as i32 {
        return match class {
            0x8004_0000 | 0x8001_0000 | 0x8002_0000 => 4,
            _ => u32::MAX,
        };
    }
    match class {
        0x8010_0000 | 0x8020_0000 => 8,
        _ => u32::MAX,
    }
}
