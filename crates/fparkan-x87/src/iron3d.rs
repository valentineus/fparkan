use crate::{fld32, fsin, fst32};

/// iron3d.dll RVA 0x41270. Constant at RVA 0xe5db8, destination at 0x10918c.
pub fn init_sine(destination: &mut f32) {
    *destination = fst32(fsin(fld32(f32::from_bits(0x3f06_0a92))));
}

/// iron3d.dll RVA 0x745f0. Each frame holds its left and bottom edges.
/// Returns the address left in EAX and the final x87 status word.
pub fn project_map(
    point: [i32; 2],
    extent: f32,
    layout: u8,
    frames: [[i32; 2]; 2],
    output: &mut [i32; 2],
) -> (&mut i32, u16) {
    // The last two DWORDs are the constants at RVAs 0xe59cc and 0xe64cc.
    let source = [
        point[0] as u32,
        point[1] as u32,
        extent.to_bits(),
        0x3f80_0000,
        0x4380_0000,
    ];
    let mut xy = [0i64; 2];
    let mut status = 0u16;
    // All five reads are inside source. Each FISTP writes a full i64.
    x87!(
        "fld dword ptr [{src} + 8]",
        "fdivr dword ptr [{src} + 12]",
        "fild dword ptr [{src}]",
        "fmul dword ptr [{src} + 16]",
        "fmul st(0), st(1)",
        "fistp qword ptr [{xy}]",
        "fild dword ptr [{src} + 4]",
        "fmul dword ptr [{src} + 16]",
        "fmul st(0), st(1)",
        "fistp qword ptr [{xy} + 8]",
        "fstp st(0)",
        "fnstsw word ptr [{sw}]";
        src = in(reg) source.as_ptr(), xy = in(reg) xy.as_mut_ptr(), sw = in(reg) &raw mut status
    );
    let [left, bottom] = if layout == 0 { frames[0] } else { frames[1] };
    output[0] = left.wrapping_add(xy[0] as i32).wrapping_add(5);
    output[1] = bottom.wrapping_sub(xy[1] as i32).wrapping_sub(5);
    (&mut output[1], status)
}
