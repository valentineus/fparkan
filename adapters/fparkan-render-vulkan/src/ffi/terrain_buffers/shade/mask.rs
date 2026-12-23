use fparkan_binary::crt::vector_constructor_iterator;
use fparkan_x87::X87Stack;

use super::super::primitive_layer::layer_desc_d770;

pub(in crate::ffi) mod copy;

// Terrain.dll RVA 0x24d20, aligned matrix constructor.
pub(in crate::ffi) fn matrix_24d20(words: &mut [u32], this: u32, values: [u32; 16]) -> u32 {
    words[0] = this.wrapping_add(0x10) & !15;
    for (i, value) in values.into_iter().enumerate() {
        let address = words[0].wrapping_add((i as u32).wrapping_mul(4));
        let index = address.wrapping_sub(this) as usize / 4;
        words[index] = value;
    }
    this
}

// Terrain.dll RVA 0x278e0..0x27a9a, CShade constructor before profile registration.
pub(super) fn init_278e0_prefix(words: &mut [u32], this: u32, stack: &mut X87Stack) {
    words[..3].copy_from_slice(&[0x100651c0, 0x100651a0, 0x10065190]);
    let address = this.wrapping_add(0x14);
    let m = &mut words[0x14 / 4..0x57c / 4];
    let one = 0x3f800000;
    matrix_24d20(
        &mut m[..0x50 / 4],
        address,
        [one, 0, 0, 0, 0, one, 0, 0, 0, 0, one, 0, 0, 0, 0, one],
    );
    m[0x50 / 4..0x5c / 4].copy_from_slice(&[one, 0x42c80000, one]);
    m[0x6c / 4] = 0;
    m[0x70 / 4] = 0x3f7fff58;
    m[0x74 / 4..0x84 / 4].copy_from_slice(&[0, 0, 640, 480]);
    m[0x94 / 4] = 0x3f400000;
    vector_constructor_iterator(address.wrapping_add(0xe4), 12, 6, layer_desc_d770);
    m[0x31c / 4] = address.wrapping_add(0x13b) & !15;
    m[0x510 / 4] = address.wrapping_add(0x32f) & !15;
    stack.fld_m32(m[0x58 / 4]);
    stack.fmul_m32(0x3f000000);
    m[0x51c / 4] = 1;
    m[0x524 / 4] = 1;
    stack.fptan();
    m[0x550 / 4..0x564 / 4].copy_from_slice(&[0, 0, one, one, one]);
    m[0x564 / 4] &= 0xff000000;
    for (offset, value) in [
        (0x514, 0),
        (0x518, 4),
        (0x520, 0),
        (0x528, 2),
        (0x52c, 0),
        (0x530, 2),
        (0x534, 3),
        (0x538, 0),
        (0x53c, 3),
        (0x540, 4),
    ] {
        m[offset / 4] = value;
    }
    stack.fstp_st0();
    m[0x98 / 4] = stack.fstp_m32();
    m[0x548 / 4] = 3;
    m[0x544 / 4] = 4;
    m[0x54c / 4] = 2;
    for offset in [0x90, 0x88, 0x8c, 0x84] {
        m[offset / 4] = 0;
    }
    words[0x76c / 4] = this.wrapping_add(0x58b) & !15;
    words[0x960 / 4] = this.wrapping_add(0x77f) & !15;
    words[0xb54 / 4] = this.wrapping_add(0x973) & !15;
}
