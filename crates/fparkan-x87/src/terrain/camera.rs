//! Terrain.dll GOG camera. Offsets are relative to the first interface
//! (vtable RVA 0x665b4). The object interface at +4 has vtable 0x66558.

use crate::Real;

/// LoadCamera, RVA 0x4ebf6, allocates 0x1a4 bytes.
pub type Camera = [u32; 0x1a4 / 4];

/// Terrain.dll RVA 0x4fca0, owner interface at +0x134.
pub fn query_inner_4fca0(
    camera: &Camera,
    this: u32,
    id: u32,
    out: &mut u32,
    query: impl FnOnce(u32, u32, &mut u32) -> u32,
) -> u32 {
    let base = this.wrapping_sub(0x134);
    match id {
        8 => *out = base,
        0 | 6 => {
            *out = if base == 0 {
                0
            } else {
                this.wrapping_sub(0x130)
            }
        }
        0x12 => *out = camera[0x19c / 4],
        0x108 => *out = camera[0x194 / 4],
        _ => return query(camera[0x198 / 4], id, out),
    }
    1
}

/// Terrain.dll RVA 0x4ef40, public owner interface.
pub fn query_4ef40(
    camera: &Camera,
    this: u32,
    id: u32,
    out: &mut u32,
    query: impl FnOnce(u32, u32, &mut u32) -> u32,
) -> u32 {
    let external = camera[0x138 / 4];
    if external != 0 {
        query(external, id, out)
    } else {
        query_inner_4fca0(camera, this.wrapping_add(0x134), id, out, query)
    }
}

/// Terrain.dll RVA 0x4f620.
pub fn set_mode(camera: &mut Camera, value: u32) {
    camera[0x16c / 4] = value;
}

/// Terrain.dll RVA 0x4f640.
pub fn mode(camera: &Camera) -> u32 {
    camera[0x16c / 4]
}

/// Terrain.dll RVA 0x4f650.
pub fn set_rect(camera: &mut Camera, rect: [u32; 4]) {
    camera[0x170 / 4..0x180 / 4].copy_from_slice(&rect);
}

/// Terrain.dll RVA 0x4f680.
pub fn rect(camera: &Camera) -> [u32; 4] {
    camera[0x170 / 4..0x180 / 4].try_into().unwrap()
}

/// Terrain.dll RVA 0x4f760.
pub fn flags(camera: &Camera) -> u32 {
    camera[0x164 / 4]
}

/// Terrain.dll RVA 0x4f770.
pub fn set_callback(camera: &mut Camera, address: u32) {
    camera[0x160 / 4] = address;
}

/// Terrain.dll RVA 0x4f980. The third position word also remains in EAX.
pub fn position(camera: &mut Camera) -> Result<[u32; 4], &'static str> {
    let i = query_matrix(camera, 0)? as usize / 4;
    Ok([
        camera[i + 3],
        camera[i + 7],
        camera[i + 11],
        camera[0x15c / 4],
    ])
}

/// Terrain.dll RVA 0x4f9c0. All matrix reads precede the three stores.
pub fn angles(camera: &mut Camera) -> Result<([u32; 3], u16), &'static str> {
    let i = query_matrix(camera, 2)? as usize / 4;
    let matrix = &camera[i..i + 16];
    let mut output = [0u32; 3];
    let mut sw = 0u16;
    x87!(
        "fld dword ptr [{m}]",
        "fld dword ptr [{m} + 16]",
        "fld dword ptr [{m} + 32]",
        "fld st(1)",
        "fld st(3)",
        "fpatan",
        "fstp dword ptr [{out}]",
        "fld st(2)",
        "fld st(2)",
        "fpatan",
        "fstp dword ptr [{out} + 4]",
        "fld st(1)",
        "fmul st(0), st(2)",
        "fld st(3)",
        "fmul st(0), st(4)",
        "faddp st(1), st(0)",
        "fsqrt",
        "fstp st(3)",
        "fxch st(1)",
        "fxch st(2)",
        "fpatan",
        "fstp dword ptr [{out} + 8]",
        "fstp st(0)",
        "fnstsw word ptr [{sw}]";
        m = in(reg) matrix.as_ptr(), out = in(reg) output.as_mut_ptr(),
        sw = in(reg) &raw mut sw
    );
    Ok((output, sw))
}

/// Terrain.dll RVA 0x4fa20. The returned address is relative to the camera.
pub fn matrix(camera: &mut Camera) -> Result<u32, &'static str> {
    query_matrix(camera, 2)
}

/// Terrain.dll RVA 0x4fa60. Both stack arguments are discarded.
pub fn parameter(camera: &Camera, _first: u32, _second: u32) -> u32 {
    camera[0x168 / 4]
}

/// Terrain.dll RVA 0x4fae0. FLD and FSTP can quiet a signaling NaN.
pub fn set_scalar(camera: &mut Camera, bits: u32) -> u16 {
    let mut sw = 0u16;
    x87!(
        "fld dword ptr [{src}]",
        "fstp dword ptr [{dst}]",
        "fnstsw word ptr [{sw}]";
        src = in(reg) &raw const bits, dst = in(reg) &raw mut camera[0x180 / 4],
        sw = in(reg) &raw mut sw
    );
    sw
}

/// Terrain.dll RVA 0x4fb00. Read SW before removing the result from ST(0).
pub fn scalar(camera: &Camera) -> (Real, u16) {
    let mut value = [0; 10];
    let mut sw = 0u16;
    x87!(
        "fld dword ptr [{src}]",
        "fnstsw word ptr [{sw}]",
        "fstp tbyte ptr [{dst}]";
        src = in(reg) &raw const camera[0x180 / 4], dst = in(reg) value.as_mut_ptr(),
        sw = in(reg) &raw mut sw
    );
    (value, sw)
}

/// Terrain.dll RVA 0x55110, slot +0x20 of the owner interface at +4.
/// Selector 0 queries the scene transform (the local matrix on a standalone
/// camera), selector 1 the local matrix and selector 2 the refreshed world
/// matrix. The result is an offset from the complete Camera, whose output
/// address has storage here. Only standalone transforms are available.
pub fn query_matrix(camera: &mut Camera, selector: u32) -> Result<u32, &'static str> {
    match selector {
        0 if camera[0x10 / 4] == u32::MAX => Ok(0x20),
        0 => Err("Terrain.dll RVA 0x55184: scene transform"),
        1 => Ok(0x20),
        2 => {
            refresh_matrix(camera)?;
            Ok(0x60)
        }
        _ => Err("Terrain.dll RVA 0x5513d: unknown matrix selector"),
    }
}

// Terrain.dll RVA 0x551c0, object interface at camera +4.
fn refresh_matrix(camera: &mut Camera) -> Result<(), &'static str> {
    if camera[0x10 / 4] == u32::MAX && camera[0x120 / 4] == 0 {
        return Ok(());
    }
    if camera[0x0c / 4] != 0 {
        return Err("Terrain.dll RVA 0x551dd: parent transform");
    }
    camera[0x120 / 4] = 0;
    camera.copy_within(0x20 / 4..0x60 / 4, 0x60 / 4);
    Ok(())
}
