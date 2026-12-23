//! Идентичные копии функций MSVC CRT для управляющего слова x87.
//!
//! | Модуль | control87 | abstract_cw | hw_cw |
//! |---|---|---|---|
//! | AniMesh.dll | 0x1cc31 | 0x1cc7c | 0x1cd0e |
//! | ArealMap.dll | 0x33d7c | 0x33dc7 | 0x33e59 |
//! | Behavior.dll | 0x51f33 | 0x51f7e | 0x52010 |
//! | Control.dll | 0x35cb8 | 0x35d03 | 0x35d95 |
//! | Effect.dll | 0x1909c | 0x190e7 | 0x19179 |
//! | iron3d.dll | 0xbe66c | 0xbe6b7 | 0xbe749 |
//! | MisLoad.dll | 0xb10a | 0xb155 | 0xb1e7 |
//! | Ngi32.dll | 0x2dab7 | 0x2db02 | 0x2db94 |
//! | services.dll | 0x161a5 | 0x161f0 | 0x16282 |
//! | Terrain.dll | 0x5f230 | 0x5f27b | 0x5f30d |
//! | Wizard.dll | 0x87c6 | 0x8811 | 0x88a3 |
//! | World3D.dll | 0x1781f | 0x1786a | 0x178fc |

// World3D.dll RVA 0x1786a.
pub fn abstract_cw(word: u32) -> u32 {
    let mut out = 0;
    if word & 1 != 0 {
        out |= 0x10;
    }
    if word & 4 != 0 {
        out |= 8;
    }
    if word & 8 != 0 {
        out |= 4;
    }
    if word & 0x10 != 0 {
        out |= 2;
    }
    if word & 0x20 != 0 {
        out |= 1;
    }
    if word & 2 != 0 {
        out |= 0x80000;
    }
    match word & 0xc00 {
        0x400 => out |= 0x100,
        0x800 => out |= 0x200,
        0xc00 => out |= 0x300,
        _ => {}
    }
    match word & 0x300 {
        0 => out |= 0x20000,
        0x200 => out |= 0x10000,
        _ => {}
    }
    if word & 0x1000 != 0 {
        out |= 0x40000;
    }
    out
}

// World3D.dll RVA 0x178fc.
pub fn hw_cw(word: u32) -> u32 {
    let mut out = 0;
    if word & 0x10 != 0 {
        out |= 1;
    }
    if word & 8 != 0 {
        out |= 4;
    }
    if word & 4 != 0 {
        out |= 8;
    }
    if word & 2 != 0 {
        out |= 0x10;
    }
    if word & 1 != 0 {
        out |= 0x20;
    }
    if word & 0x80000 != 0 {
        out |= 2;
    }
    match word & 0x300 {
        0x100 => out |= 0x400,
        0x200 => out |= 0x800,
        0x300 => out |= 0xc00,
        _ => {}
    }
    match word & 0x30000 {
        0 => out |= 0x300,
        0x10000 => out |= 0x200,
        _ => {}
    }
    if word & 0x40000 != 0 {
        out |= 0x1000;
    }
    out
}

// World3D.dll RVA 0x1781f.
pub fn control87(cw: &mut u16, desired: u32, mask: u32) -> u32 {
    let original = abstract_cw(u32::from((*cw & 0x1f3f) | 0x40));
    let out = (original & !mask) | (desired & mask);
    *cw = hw_cw(out) as u16 | 0x40;
    out
}

#[cfg(test)]
mod tests;
