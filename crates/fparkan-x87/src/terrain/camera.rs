//! Terrain.dll GOG camera. Offsets are relative to the first interface
//! (vtable RVA 0x665b4). The object interface at +4 has vtable 0x66558.

use crate::{Real, X87Stack};

mod matrix;
pub use matrix::{set_matrix_54c70, MatrixEvent};

/// LoadCamera, RVA 0x4ebf6, allocates 0x1a4 bytes.
pub type Camera = [u32; 0x1a4 / 4];

/// Terrain.dll RVA 0x4ec60 @0x4ecd9, classify the reflection camera by name.
pub fn reflection_kind_4ecd9(name: u32, mut read: impl FnMut(u32, u32) -> u8) -> u32 {
    if name == 0 {
        return 0;
    }
    let mut compare = |expected: &[u8], first_rva, second_rva| {
        let mut address = name;
        let mut offset = 0;
        loop {
            let first = read(address, first_rva);
            if first != expected[offset] {
                return if first < expected[offset] {
                    u32::MAX
                } else {
                    1
                };
            }
            if first == 0 {
                return 0;
            }
            let second = read(address.wrapping_add(1), second_rva);
            if second != expected[offset + 1] {
                return if second < expected[offset + 1] {
                    u32::MAX
                } else {
                    1
                };
            }
            if second == 0 {
                return 0;
            }
            address = address.wrapping_add(2);
            offset += 2;
        }
    };
    let matched = compare(b"REFLECTION\0", 0x4ece0, 0x4ecec) == 0
        || compare(b"REFLECTION_SHIFTED\0", 0x4ed14, 0x4ed20) == 0;
    let shifted = compare(b"REFLECTION_SHIFTED\0", 0x4ed4e, 0x4ed5a);
    if matched {
        2 - u32::from(shifted != 0)
    } else {
        0
    }
}

/// Terrain.dll RVA 0x4ebe0, LoadCamera.
pub fn load_4ebe0(
    args: [u32; 4],
    allocate: impl FnOnce(u32) -> u32,
    construct: impl FnOnce(u32, [u32; 4]) -> u32,
) -> u32 {
    let ptr = allocate(0x1a4);
    if ptr == 0 {
        return 0;
    }
    let eax = construct(ptr, args);
    if eax == 0 {
        0
    } else {
        eax.wrapping_add(0x134)
    }
}

/// Terrain.dll RVA 0x4ee80, camera scalar deleting destructor.
pub fn delete_4ee80(
    scene: u32,
    flags: u32,
    destroy: impl FnOnce(u32),
    delete: impl FnOnce(u32),
) -> u32 {
    destroy(scene);
    let base = scene.wrapping_sub(4);
    if flags & 1 != 0 {
        delete(base);
    }
    base
}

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

/// Terrain.dll RVA 0x4ef80, camera first interface release.
pub fn release_4ef80(this: u32, destroy: impl FnOnce(u32, u32) -> u32) -> u32 {
    if this != 0 {
        destroy(this.wrapping_add(4), 1);
    }
    0
}

/// Terrain.dll RVA 0x4fc80, camera inner interface release.
pub fn release_inner_4fc80(this: u32, destroy: impl FnOnce(u32, u32) -> u32) -> u32 {
    let base = this.wrapping_sub(0x134);
    if base != 0 {
        destroy(base.wrapping_add(4), 1);
    }
    0
}

/// Terrain.dll RVA 0x4fb20, camera scene slot +0x34.
pub fn message_4fb20(
    camera: &Camera,
    scene: u32,
    eax: u32,
    [a, b, x]: [u32; 3],
    notify: impl FnOnce(u32, u32, u32) -> u32,
) -> u32 {
    if a != 6 {
        return eax;
    }
    if b != 1 {
        return b;
    }
    let listener = camera[0x194 / 4];
    if listener == 0 {
        return scene;
    }
    notify(listener, 1, x)
}

/// Terrain.dll RVA 0x4fe40, object interface at +4.
pub fn query_object_4fe40(
    camera: &Camera,
    this: u32,
    id: u32,
    out: &mut u32,
    query: impl FnOnce(u32, u32, &mut u32) -> u32,
) -> u32 {
    query_4ef40(camera, this.wrapping_sub(4), id, out, query)
}

/// Terrain.dll RVA 0x4fe50, release thunk for the object interface at +4.
pub fn release_object_4fe50(this: u32, destroy: impl FnOnce(u32, u32) -> u32) -> u32 {
    release_4ef80(this.wrapping_sub(4), destroy)
}

/// Terrain.dll RVA 0x55280, object interface at +4.
/// The callback invokes slot +0x30 of the child at the supplied list cell.
pub fn mark_dirty_55280(camera: &mut Camera, mut child: impl FnMut(&mut Camera, u32)) -> u32 {
    try_mark_dirty_55280(camera, |camera, cell| {
        child(camera, cell);
        Ok(())
    })
    .expect("infallible child callback")
}

/// The same child traversal, with a fallible address-space callback.
pub fn try_mark_dirty_55280(
    camera: &mut Camera,
    mut child: impl FnMut(&mut Camera, u32) -> Result<(), &'static str>,
) -> Result<u32, &'static str> {
    camera[0x120 / 4] = 1;
    let mut i = 0i32;
    let mut count = camera[0x18 / 4];
    while i < count as i32 {
        let cell = camera[0x14 / 4].wrapping_add((i as u32).wrapping_mul(4));
        child(camera, cell)?;
        count = camera[0x18 / 4];
        i = i.wrapping_add(1);
    }
    Ok(count)
}

/// Terrain.dll RVA 0x55370, RET 0xc, EAX preserved.
pub fn notify_55370(eax: u32, _this: u32, _source: u32, _event: u32) -> u32 {
    eax
}

/// Terrain.dll RVA 0x54c70, selector 2 for a standalone instrument camera.
pub fn set_instrument_matrix_54c70(
    camera: &mut Camera,
    this: u32,
    selector: u32,
    matrix: &[u32; 16],
    guard: &mut u32,
    atexit: impl FnOnce(u32) -> u32,
) -> Result<u32, &'static str> {
    if selector != 2 {
        return Err("Terrain.dll RVA 0x54cab: unsupported instrument matrix selector");
    }
    if camera[0x0c / 4] != 0 {
        return Err("Terrain.dll RVA 0x54e32: parent transform");
    }
    if camera[0x10 / 4] != u32::MAX {
        return Err("Terrain.dll RVA 0x551d6: scene transform");
    }
    if camera[0x18 / 4] != 0 {
        return Err("Terrain.dll RVA 0x54dc7: child list");
    }
    if camera[0x138 / 4] != 0 {
        return Err("Terrain.dll RVA 0x4ef40: aggregate owner");
    }

    let mut atexit = Some(atexit);
    set_matrix_54c70(
        camera,
        this,
        selector,
        matrix,
        guard,
        |camera, _, event| match event {
            MatrixEvent::QueryIid6 { receiver } => {
                let mut object = 0;
                query_object_4fe40(camera, receiver, 6, &mut object, |_, _, _| {
                    panic!("Terrain.dll RVA 0x54d8d: external query")
                });
                if object != this {
                    return Err("Terrain.dll RVA 0x54d8d: unexpected camera interface");
                }
                Ok(object)
            }
            MatrixEvent::Notify {
                receiver,
                source,
                event,
            } => {
                if receiver != this {
                    return Err("Terrain.dll RVA 0x54da7: external notification");
                }
                Ok(notify_55370(receiver, receiver, source, event))
            }
            MatrixEvent::RegisterExit { callback } => {
                Ok(atexit.take().expect("duplicate atexit registration")(
                    callback,
                ))
            }
            MatrixEvent::InvalidateSelf { receiver } => {
                if receiver != this {
                    return Err("Terrain.dll RVA 0x54fc4: external invalidation");
                }
                Ok(mark_dirty_55280(camera, |_, _| {
                    panic!("Terrain.dll RVA 0x552a2: child notification")
                }))
            }
            MatrixEvent::ReadChild { .. } => Err("Terrain.dll RVA 0x552a2: child notification"),
        },
    )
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
pub fn set_scalar_4fae0(camera: &mut Camera, bits: u32, stack: &mut X87Stack) {
    stack.fld_m32(bits);
    camera[0x180 / 4] = stack.fstp_m32();
}

/// Terrain.dll RVA 0x4fae0, with an initially empty x87 stack.
pub fn set_scalar(camera: &mut Camera, bits: u32) -> u16 {
    let mut stack = X87Stack::EMPTY;
    set_scalar_4fae0(camera, bits, &mut stack);
    stack.status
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
            refresh_matrix_551c0(
                camera,
                0,
                &mut (),
                |_, _, _, _| Err("Terrain.dll RVA 0x551dd: parent transform"),
                |_, _, _, _, _| Err("Terrain.dll RVA 0x5520b: parent transform"),
            )?;
            Ok(0x60)
        }
        _ => Err("Terrain.dll RVA 0x5513d: unknown matrix selector"),
    }
}

/// Terrain.dll RVA 0x551c0, object interface at camera +4.
/// The callbacks receive addresses in the caller's 32-bit object space.
pub fn refresh_matrix_551c0<C>(
    camera: &mut Camera,
    camera_address: u32,
    context: &mut C,
    mut query_transform: impl FnMut(&mut C, &mut Camera, u32, u32) -> Result<u32, &'static str>,
    mut matrix_product: impl FnMut(&mut C, &mut Camera, u32, u32, u32) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    if camera[0x10 / 4] == u32::MAX && camera[0x120 / 4] == 0 {
        return Ok(());
    }
    if camera[0x0c / 4] != 0 {
        let child = query_transform(context, camera, camera_address.wrapping_add(4), 0)?;
        // The child query can replace the parent before its vtable is read.
        let parent = camera[0x0c / 4];
        if parent == 0 {
            return Err("Terrain.dll RVA 0x551f4: null parent transform");
        }
        let parent_matrix = query_transform(context, camera, parent, 2)?;
        matrix_product(
            context,
            camera,
            camera_address.wrapping_add(0x60),
            parent_matrix,
            child,
        )?;
        camera[0x120 / 4] = 0;
        return Ok(());
    }
    camera[0x120 / 4] = 0;
    camera.copy_within(0x20 / 4..0x60 / 4, 0x60 / 4);
    Ok(())
}

#[cfg(test)]
mod lifetime_tests;

#[cfg(test)]
mod refresh_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        iron3d::instrument::{set_matrix_36d80, set_rect_36e90},
        terrain::buffering_camera::{camera_set_rect_4efa0, BufferingCamera},
    };

    #[test]
    fn native_mark_dirty_vectors() {
        // s7i-owner.txt DIRTY: id, EAX, dirty, calls, child sequence, final count.
        let vectors = [
            [0, 0x00000000, 1, 0, 0, 0x00000000],
            [1, 0xffffffff, 1, 0, 0, 0xffffffff],
            [2, 0xfffffffe, 1, 0, 0, 0xfffffffe],
            [3, 0x00000003, 1, 3, 121, 0x00000003],
            [4, 0x00000001, 1, 1, 1, 0x00000001],
            [5, 0x00000003, 1, 3, 121, 0x00000003],
            [6, 0x00000003, 1, 3, 112, 0x00000003],
        ];
        let first_list = [1, 2, 1];
        let second_list = [1, 1, 2];
        let first_base = 0x5ffec000u32;
        let second_base = 0x5ffed000u32;
        for [id, expected_eax, expected_dirty, expected_calls, expected_sequence, expected_count] in
            vectors
        {
            let mut camera: Camera = std::array::from_fn(|i| 0xaabb0000 + i as u32);
            camera[0x14 / 4] = first_base;
            camera[0x18 / 4] = [0, u32::MAX, u32::MAX - 1, 3, 3, 1, 3][id as usize];
            camera[0x120 / 4] = 0x88776655;
            let mut expected = camera;
            expected[0x120 / 4] = expected_dirty;
            expected[0x18 / 4] = expected_count;
            if id == 6 {
                expected[0x14 / 4] = second_base;
            }
            let mut calls = 0;
            let mut sequence = 0;
            let eax = mark_dirty_55280(&mut camera, |owner, cell| {
                assert_eq!(owner[0x120 / 4], 1);
                let base = owner[0x14 / 4];
                assert_eq!(cell, base.wrapping_add(4 * calls));
                let list = if id == 6 && calls > 0 {
                    assert_eq!(base, second_base);
                    &second_list
                } else {
                    assert_eq!(base, first_base);
                    &first_list
                };
                sequence = 10 * sequence + list[(cell.wrapping_sub(base) / 4) as usize];
                calls += 1;
                if calls == 1 {
                    match id {
                        4 => owner[0x18 / 4] = 1,
                        5 => owner[0x18 / 4] = 3,
                        6 => owner[0x14 / 4] = second_base,
                        _ => {}
                    }
                }
            });
            assert_eq!(
                (eax, camera[0x120 / 4], calls, sequence, camera[0x18 / 4]),
                (
                    expected_eax,
                    expected_dirty,
                    expected_calls,
                    expected_sequence,
                    expected_count
                ),
                "DIRTY {id}"
            );
            assert_eq!(camera, expected, "DIRTY {id}");
        }
    }

    #[test]
    fn native_notify_vectors() {
        // s7i-owner.txt NOTIFY: initial and returned EAX.
        for [eax, expected] in [
            [0x00000000, 0x00000000],
            [0x00000001, 0x00000001],
            [0x7f812345, 0x7f812345],
            [0xffffffff, 0xffffffff],
        ] {
            assert_eq!(notify_55370(eax, 0x5ffeffa4, 0x11223344, 9), expected);
        }
    }

    #[test]
    fn native_instrument_matrix_vectors() {
        // s7i-owner.txt SET: id, matrix EAX, dirty, local[0], rect EAX,
        // returned matrix offset, second matrix EAX, full guard word, atexit bytes.
        let vectors = [
            [0, 0x40, 0, 0xbb110000, 0x22a, 0x60, 0x40, 0x55aa44c0, 0],
            [1, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [2, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [3, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [4, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [5, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [6, 0, 1, 0, 0xfefdfcfb, 0x60, 0x40, 0x55aa44c1, 4],
            [7, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [8, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [9, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [10, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [11, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [12, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [13, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [14, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [15, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [16, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [17, 0x80000000, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [18, 1, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [19, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [20, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
            [21, 0, 1, 0, 0x22a, 0x60, 0x40, 0x55aa44c1, 4],
        ];
        let mut matrix = std::array::from_fn(|i| 0x3f800000 + i as u32);
        matrix[0] = 0;
        matrix[4] = 0x7f812345;
        matrix[15] = 0x80000000;
        let local: [u32; 16] = std::array::from_fn(|i| 0xbb110000 + i as u32);
        let wrapper = [0x55aa4433, 0x5ffeffa0, 0x5ffeffa4];
        let mut guard = 0x55aa44c0;
        let mut registrations = Vec::new();
        for [id, eax, dirty, local0, rect_eax, offset, second_eax, expected_guard, atexit_bytes] in
            vectors
        {
            let mut camera: Camera = std::array::from_fn(|i| 0x88660000 + i as u32);
            camera[0] = 0x100665b4;
            camera[1] = 0x10066558;
            camera[0xc / 4] = 0;
            camera[0x10 / 4] = u32::MAX;
            camera[0x18 / 4] = 0;
            camera[0x20 / 4..0x60 / 4].copy_from_slice(&local);
            camera[0x60 / 4..0xa0 / 4].copy_from_slice(&matrix);
            camera[0x120 / 4] = 0;
            camera[0x134 / 4] = 0x10066550;
            camera[0x138 / 4] = 0;
            camera[0x19c / 4] = 0x5ffef000;
            match id {
                1..=16 => camera[0x60 / 4 + id as usize - 1] ^= 0x80000000,
                17 => camera[0x120 / 4] = 0x80000000,
                18 => camera[0x120 / 4] = 1,
                19 => camera[0x60 / 4 + 15] ^= 1,
                20 => camera[0x60 / 4 + 4] ^= 1,
                21 => camera[0x60 / 4] ^= 1,
                _ => {}
            }
            let mut expected = camera;
            if dirty != 0 {
                expected[0x20 / 4..0x60 / 4].copy_from_slice(&matrix);
            }
            expected[0x120 / 4] = dirty;

            let actual = set_matrix_36d80(&wrapper, &matrix, |this, selector, matrix| {
                set_instrument_matrix_54c70(
                    &mut camera,
                    this,
                    selector,
                    matrix,
                    &mut guard,
                    |address| {
                        registrations.push(address);
                        0xaabbccdd
                    },
                )
                .unwrap()
            });
            assert_eq!(
                (actual, camera[0x120 / 4], camera[0x20 / 4]),
                (eax, dirty, local0),
                "SET {id}"
            );
            assert_eq!(camera, expected, "SET {id}, before reading matrix");

            let rect = [629, 394, 789, if id == 6 { 0xfefdfcfb } else { 554 }];
            let mut component: BufferingCamera = std::array::from_fn(|i| 0x66220000 + i as u32);
            component[0x288 / 4] |= 1;
            let mut expected_component = component;
            expected_component[0x10 / 4..0x20 / 4].copy_from_slice(&rect);
            let actual = set_rect_36e90(&wrapper, &rect, |this, rect| {
                assert_eq!(this, wrapper[1]);
                camera_set_rect_4efa0(&mut component, rect, &mut (), &mut |_, _, _| {
                    panic!("Unexpected report")
                })
            });
            assert_eq!(actual, rect_eax, "SET {id}, rectangle");
            assert_eq!(component, expected_component);
            assert_eq!(camera, expected);

            assert_eq!(query_matrix(&mut camera, 2), Ok(offset));
            expected[0x120 / 4] = 0;
            expected[0x60 / 4..0xa0 / 4].copy_from_slice(&matrix);
            assert_eq!(camera, expected, "SET {id}, after reading matrix");

            let actual = set_matrix_36d80(&wrapper, &matrix, |this, selector, matrix| {
                set_instrument_matrix_54c70(&mut camera, this, selector, matrix, &mut guard, |_| {
                    panic!("Unexpected atexit registration")
                })
                .unwrap()
            });
            assert_eq!(
                (actual, guard, 4 * registrations.len() as u32),
                (second_eax, expected_guard, atexit_bytes)
            );
            assert_eq!(camera, expected);
            assert_eq!(component, expected_component);
        }
        assert_eq!(registrations, [0x10055100]);
    }

    #[test]
    fn instrument_matrix_rejects_other_paths() {
        let mut camera: Camera = [0; 0x1a4 / 4];
        camera[0x10 / 4] = u32::MAX;
        let mut guard = 0x55aa44c0;
        for (offset, value, selector, rva) in [
            (0x0c, 1, 2, "0x54e32"),
            (0x10, 0, 2, "0x551d6"),
            (0x18, 1, 2, "0x54dc7"),
            (0x18, u32::MAX, 2, "0x54dc7"),
            (0x138, 1, 2, "0x4ef40"),
            (0x14, 0, 3, "0x54cab"),
        ] {
            let mut input = camera;
            input[offset / 4] = value;
            let before = input;
            let error = set_instrument_matrix_54c70(
                &mut input,
                0x5ffeffa4,
                selector,
                &[1; 16],
                &mut guard,
                |_| panic!("Unexpected atexit registration"),
            )
            .unwrap_err();
            assert!(error.contains(rva));
            assert_eq!(input, before);
            assert_eq!(guard, 0x55aa44c0);
        }
    }
}
