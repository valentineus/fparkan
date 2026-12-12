//! Behavior.dll value readers. Pointers are offsets from the start of the object.

use crate::Real;

/// Behavior.dll RVA 0x45e30.
pub fn read_bool(object: &[u8], offset: u32) -> (u32, u16) {
    let kind = u32::from_le_bytes(object[8..12].try_into().unwrap());
    let at = offset as usize;
    match kind {
        0 | 4 => {
            if at == 0x30 || at == 0x34 {
                return (0, 0);
            }
            // REPE CMPSB includes the terminator at 0x634e8.
            for (i, byte) in b"TRUE\0".iter().enumerate() {
                if object[at + i] != *byte {
                    return (0, 0);
                }
            }
            (1, 0)
        }
        1 | 5 => (u32::from(object[at..at + 4] != [0; 4]), 0),
        2 => (
            u32::from_le_bytes(object[at..at + 4].try_into().unwrap()),
            0,
        ),
        3 => {
            let zero = 0u32;
            let sw: u16;
            let src = &object[at..at + 4];
            x87!(
                "fld dword ptr [{src}]", "fcomp dword ptr [{zero}]", "fnstsw ax";
                src = in(reg) src.as_ptr(), zero = in(reg) &raw const zero, out("ax") sw
            );
            // TEST AH,44h / JNP. Unordered sets both C2 and C3.
            (u32::from((sw & 0x4400).count_ones() != 1), sw)
        }
        _ => (0, 0),
    }
}

/// Behavior.dll RVA 0x466f0. Returns ST(0) and the status before the caller pops it.
pub fn inline_real_30(object: &[u8]) -> (Real, u16) {
    let kind = u32::from_le_bytes(object[8..12].try_into().unwrap());
    let src = &object[0x30..][..4];
    let mut result = [0; 10];
    let sw: u16;
    match kind {
        1 => x87!(
            "fild dword ptr [{src}]", "fnstsw ax", "fstp tbyte ptr [{dst}]";
            src = in(reg) src.as_ptr(), dst = in(reg) result.as_mut_ptr(), out("ax") sw
        ),
        5 => {
            let wide = u64::from(u32::from_le_bytes(src.try_into().unwrap()));
            x87!(
                "fild qword ptr [{src}]", "fnstsw ax", "fstp tbyte ptr [{dst}]";
                src = in(reg) &raw const wide, dst = in(reg) result.as_mut_ptr(), out("ax") sw
            );
        }
        _ => {
            let bits = match kind {
                2 if src != [0; 4] => 0x3f80_0000, // RVA 0x5914c
                3 => u32::from_le_bytes(src.try_into().unwrap()),
                _ => 0, // RVA 0x59140
            };
            x87!(
                "fld dword ptr [{src}]", "fnstsw ax", "fstp tbyte ptr [{dst}]";
                src = in(reg) &raw const bits, dst = in(reg) result.as_mut_ptr(), out("ax") sw
            );
        }
    }
    (result, sw)
}

/// Behavior.dll RVA 0x46760. Returns ST(0) and the status before the caller pops it.
pub fn inline_real_34(object: &[u8]) -> (Real, u16) {
    let kind = u32::from_le_bytes(object[8..12].try_into().unwrap());
    let src = &object[0x34..][..4];
    let mut result = [0; 10];
    let sw: u16;
    match kind {
        1 => x87!(
            "fild dword ptr [{src}]", "fnstsw ax", "fstp tbyte ptr [{dst}]";
            src = in(reg) src.as_ptr(), dst = in(reg) result.as_mut_ptr(), out("ax") sw
        ),
        5 => {
            let wide = u64::from(u32::from_le_bytes(src.try_into().unwrap()));
            x87!(
                "fild qword ptr [{src}]", "fnstsw ax", "fstp tbyte ptr [{dst}]";
                src = in(reg) &raw const wide, dst = in(reg) result.as_mut_ptr(), out("ax") sw
            );
        }
        _ => {
            let bits = match kind {
                2 if src != [0; 4] => 0x3f80_0000, // RVA 0x5914c
                3 => u32::from_le_bytes(src.try_into().unwrap()),
                _ => 0, // RVA 0x59140
            };
            x87!(
                "fld dword ptr [{src}]", "fnstsw ax", "fstp tbyte ptr [{dst}]";
                src = in(reg) &raw const bits, dst = in(reg) result.as_mut_ptr(), out("ax") sw
            );
        }
    }
    (result, sw)
}

/// Behavior.dll RVA 0x46890.
pub fn inline_int_30(object: &[u8], scratch: &mut i64) -> (u32, u16) {
    let kind = u32::from_le_bytes(object[8..12].try_into().unwrap());
    match kind {
        1 | 5 => (
            u32::from_le_bytes(object[0x30..0x34].try_into().unwrap()),
            0,
        ),
        2 => (u32::from(object[0x30..0x34] != [0; 4]), 0),
        3 => {
            // Keep the tail jump to 0x1000 in the same x87 context as FLD.
            let bits = u32::from_le_bytes(object[0x30..0x34].try_into().unwrap());
            let sw: u16;
            x87!(
                "fld dword ptr [{src}]", "fistp qword ptr [{scratch}]", "fnstsw ax";
                src = in(reg) &raw const bits, scratch = in(reg) &raw mut *scratch, out("ax") sw
            );
            (*scratch as u32, sw)
        }
        _ => (0, 0),
    }
}

/// Behavior.dll RVA 0x468e0.
pub fn inline_int_34(object: &[u8], scratch: &mut i64) -> (u32, u16) {
    let kind = u32::from_le_bytes(object[8..12].try_into().unwrap());
    match kind {
        1 | 5 => (
            u32::from_le_bytes(object[0x34..0x38].try_into().unwrap()),
            0,
        ),
        2 => (u32::from(object[0x34..0x38] != [0; 4]), 0),
        3 => {
            // Keep the tail jump to 0x1000 in the same x87 context as FLD.
            let bits = u32::from_le_bytes(object[0x34..0x38].try_into().unwrap());
            let sw: u16;
            x87!(
                "fld dword ptr [{src}]", "fistp qword ptr [{scratch}]", "fnstsw ax";
                src = in(reg) &raw const bits, scratch = in(reg) &raw mut *scratch, out("ax") sw
            );
            (*scratch as u32, sw)
        }
        _ => (0, 0),
    }
}

/// Behavior.dll RVA 0x46930.
pub fn field_bool(object: &[u8]) -> (u32, u16) {
    let kind = u32::from_le_bytes(object[8..12].try_into().unwrap());
    let at = u32::from_le_bytes(object[0x28..0x2c].try_into().unwrap()) as usize;
    match kind {
        0 | 4 => {
            if at == 0x30 || at == 0x34 {
                return (0, 0);
            }
            // REPE CMPSB includes the terminator at 0x634e8.
            for (i, byte) in b"TRUE\0".iter().enumerate() {
                if object[at + i] != *byte {
                    return (0, 0);
                }
            }
            (1, 0)
        }
        1 | 5 => (u32::from(object[at..at + 4] != [0; 4]), 0),
        2 => (
            u32::from_le_bytes(object[at..at + 4].try_into().unwrap()),
            0,
        ),
        3 => {
            let zero = 0u32;
            let sw: u16;
            let src = &object[at..at + 4];
            x87!(
                "fld dword ptr [{src}]", "fcomp dword ptr [{zero}]", "fnstsw ax";
                src = in(reg) src.as_ptr(), zero = in(reg) &raw const zero, out("ax") sw
            );
            // TEST AH,44h / JNP. Unordered sets both C2 and C3.
            (u32::from((sw & 0x4400).count_ones() != 1), sw)
        }
        _ => (0, 0),
    }
}
