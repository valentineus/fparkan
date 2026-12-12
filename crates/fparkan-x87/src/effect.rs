use crate::Real;

/// Effect.dll RVA 0x2680. Globals start at 0x23688. Returns EAX and ST(0).
pub fn random_offset(globals: &mut [u32; 3], width: f32) -> (u32, Real) {
    let word = globals[0];
    globals[2] = 0;
    let low = (word as u16).wrapping_shl(1) ^ (word >> 16) as u16;
    let high = ((word >> 17) as u16) ^ low;
    globals[0] = u32::from(low) | (u32::from(high) << 16);

    // Width, constants at RVAs 0x1e248 and 0x1e21c, then the FILD operand.
    let args = [width.to_bits(), 0x3780_0000, 0x3f00_0000, u32::from(high)];
    let mut offset = [0; 10];
    // The first product passes through global f32 storage even for subnormals.
    x87!(
        "fld dword ptr [{args}]",
        "fmul dword ptr [{args} + 4]",
        "fstp dword ptr [{scale}]",
        "fild dword ptr [{args} + 12]",
        "fmul dword ptr [{scale}]",
        "fld dword ptr [{args}]",
        "fmul dword ptr [{args} + 8]",
        "fsubp st(1), st(0)",
        "fstp tbyte ptr [{offset}]";
        args = in(reg) args.as_ptr(),
        scale = in(reg) &raw mut globals[1],
        offset = in(reg) &raw mut offset
    );
    (u32::from(high), offset)
}
