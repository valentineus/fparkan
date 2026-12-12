//! Terrain.dll. The sun interface at +0 uses vtable 0x6610c. The parameter
//! interface at +4 uses 0x660e0. Array offsets below refer to the whole object.

use crate::{fld32, fst32};

/// Terrain.dll RVA 0x3e832 allocates 0x9e8 bytes for the constructor at 0x49f80.
pub type Sun = [u32; 0x9e8 / 4];

// Terrain.dll RVA 0x4b680
pub fn query_interface(self_va: u32, index: u32, out: &mut u32) -> u32 {
    if index != 7 {
        return 0;
    }
    if self_va != 0 {
        *out = self_va.wrapping_add(4);
    } else {
        *out = 0;
    }
    1
}

// Terrain.dll RVA 0x4bd20
pub fn query_from_params(self_va: u32, index: u32, out: &mut u32) -> u32 {
    query_interface(self_va.wrapping_sub(4), index, out)
}

// Terrain.dll RVA 0x4b6b0. EAX retains the interface address in cases 0 and 3.
pub fn set_param(sun: &mut Sun, self_va: u32, index: u32, value: u32) -> u32 {
    let mut eax = index & 0xffff;
    match eax {
        0 => {
            eax = self_va;
            sun[0x84 / 4] = fst32(fld32(f32::from_bits(value))).to_bits();
        }
        1 => sun[0x88 / 4] = fst32(fld32(f32::from_bits(value))).to_bits(),
        2 => sun[0x8c / 4] = fst32(fld32(f32::from_bits(value))).to_bits(),
        3 => {
            eax = self_va;
            sun[0x94 / 4] = fst32(fld32(f32::from_bits(value))).to_bits();
        }
        4 => sun[0x98 / 4] = fst32(fld32(f32::from_bits(value))).to_bits(),
        5 => {
            eax = value;
            sun[0x95c / 4] = eax;
        }
        6 => sun[0x964 / 4] = value,
        _ => {}
    }
    eax
}

// Terrain.dll RVA 0x43790
pub fn params_0c(_sun: &mut Sun, _index: u32, _out: &mut u32) -> u32 {
    1
}

// Terrain.dll RVA 0xfe20. Both slots contain the same RET 0x0c.
pub fn params_10_14(_sun: &mut Sun, _index: u32, _out: &mut u32) {}

// Terrain.dll RVA 0x41860
pub fn params_18(_sun: &mut Sun, _index: u32) -> u32 {
    0
}

// Terrain.dll RVA 0x45b70
pub fn params_1c(_sun: &mut Sun, _index: u32) -> u32 {
    2
}

// Terrain.dll RVA 0x437a0. RET 8.
pub fn params_20(_sun: &mut Sun, _index: u32) {}

// Terrain.dll RVA 0x437b0
pub fn params_24(_sun: &mut Sun) -> u32 {
    0
}

// Terrain.dll RVA 0x437c0
pub fn params_28(_sun: &mut Sun, _index: u32) -> u32 {
    1
}

// Terrain.dll RVA 0x41850
pub fn sun_14(_sun: &mut Sun) -> u32 {
    0
}
