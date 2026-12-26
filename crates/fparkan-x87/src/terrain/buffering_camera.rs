//! Terrain.dll CBufferingCamera, offsets relative to its first interface.

use super::camera::Camera;
use crate::X87Stack;

/// Terrain.dll RVA 0x4cf06, allocation of the complete component.
pub type BufferingCamera = [u32; 0x2ac / 4];

/// Terrain.dll RVA 0x4e560, initialization of the global camera matrix.
pub fn init_4e560(globals: &mut [u32; 28], atexit: impl FnOnce(u32) -> u32) -> u32 {
    globals[0] = 0x10073470 & !15u32;
    for offset in [0x50, 0x58, 0x5c, 0x54, 0x64, 0x60] {
        globals[offset / 4] = 0x3f800000;
    }
    globals[0x68 / 4] = 0x00010000;
    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f800000;
    }
    let offset = globals[0].wrapping_sub(0x10073460) as usize / 4;
    globals[offset..offset + 16].copy_from_slice(&matrix);
    atexit(0x1004e690)
}

/// Terrain.dll RVA 0x4e6c0, initialization of the global camera mask.
pub fn init_4e6c0(globals: &mut [u32; 28]) -> u32 {
    let eax = 0x400 | 0x200 | 0x100 | 0x80 | 0x40 | 0x20 | 0x10 | 8 | 4 | 2 | 0x800 | 1;
    globals[0x6c / 4] = eax;
    eax
}

/// Terrain.dll RVA 0x4cf70, CBufferingCamera constructor.
pub fn construct_4cf70(
    camera: &mut BufferingCamera,
    this: u32,
    args: [u32; 4],
    globals: &[u32; 28],
    stack: &mut X87Stack,
) -> u32 {
    camera[0..3].copy_from_slice(&[0x100663dc, 0x100663cc, 0x100645e0]);
    camera[0x214 / 4] = this.wrapping_add(0x33) & !15u32;
    camera[0x224 / 4] = 1;
    camera[0x228 / 4] = 0;
    camera[0x22c / 4] = 0;
    camera[0x230 / 4] = 0;
    camera[0x234 / 4] = 0x3f800000;
    camera[0x280 / 4] = 0;
    camera[0x284 / 4] = 0;
    camera[0x2a0 / 4] = globals[0x6c / 4];
    camera[0x2a4 / 4] = globals[0x6c / 4];
    camera[0x2a8 / 4] = 0x400 | 8 | 0x80 | 2;
    camera[0..3].copy_from_slice(&[0x10066344, 0x10066334, 0x1006632c]);
    camera[0x20 / 4] = 0;
    camera[0x21c / 4] = 0;
    camera[0x220 / 4] = 0;
    camera[0x218 / 4] = 0;

    let offset = globals[0].wrapping_sub(0x10073460) as usize / 4;
    stack.fld_m32(globals[0x50 / 4]);
    let mut matrix: [u32; 16] = globals
        .get(offset..offset + 16)
        .expect("Terrain.dll RVA 0x4cf70: camera matrix outside global area")
        .try_into()
        .unwrap();
    stack.fmul_m32(matrix[0]);
    matrix[0] = stack.fstp_m32();
    for i in [4, 8] {
        stack.fld_m32(globals[0x50 / 4]);
        stack.fmul_m32(matrix[i]);
        matrix[i] = stack.fstp_m32();
    }
    for i in [1, 5, 9] {
        stack.fld_m32(globals[0x54 / 4]);
        stack.fmul_m32(matrix[i]);
        matrix[i] = stack.fstp_m32();
    }
    for i in [2, 6] {
        stack.fld_m32(matrix[i]);
        stack.fmul_m32(globals[0x58 / 4]);
        matrix[i] = stack.fstp_m32();
    }
    stack.fld_m32(matrix[10]);
    stack.fmul_m32(globals[0x58 / 4]);
    camera[0x238 / 4] = 0;
    camera[0x23c / 4] = 0;
    camera[0x14 / 4] = 0;
    camera[0x10 / 4] = 0;
    camera[0x18 / 4] = 320;
    camera[0x1c / 4] = 200;
    matrix[10] = stack.fstp_m32();
    camera[0x240 / 4..0x280 / 4].copy_from_slice(&matrix);
    camera[0x288 / 4] &= 0xffffff00;
    camera[0xc / 4] = args[2];
    this
}

/// Terrain.dll RVA 0x4cef0, allocation and construction of a camera component.
pub fn create_4cef0(
    args: [u32; 4],
    allocate: impl FnOnce(u32) -> u32,
    construct: impl FnOnce(u32, [u32; 4]) -> u32,
) -> u32 {
    let ptr = allocate(0x2ac);
    if ptr == 0 {
        return 0;
    }
    let eax = construct(ptr, args);
    if eax == 0 {
        0
    } else {
        eax.wrapping_add(8)
    }
}

/// Terrain.dll RVA 0x4d110, component scalar deleting destructor.
pub fn delete_4d110(
    camera: &mut BufferingCamera,
    this: u32,
    flags: u32,
    delete: impl FnOnce(u32),
) -> u32 {
    let flags = flags as u8;
    camera[0] = 0x10066344;
    camera[1] = 0x10066334;
    camera[2] = 0x1006632c;
    if flags & 1 != 0 {
        delete(this);
    }
    this
}

/// Terrain.dll RVA 0x4d140, component's first interface.
pub fn query_4d140(
    camera: &BufferingCamera,
    this: u32,
    id: u32,
    out: &mut u32,
    query: impl FnOnce(u32, u32, &mut u32) -> u32,
) -> u32 {
    let owner = camera[0xc / 4];
    if owner != 0 {
        query(owner, id, out)
    } else {
        query_inner_4d180(this.wrapping_add(8), id, out)
    }
}

/// Terrain.dll RVA 0x4d170, component first interface release.
pub fn release_4d170(
    camera: &mut BufferingCamera,
    this: u32,
    release: impl FnOnce(&mut BufferingCamera, u32, u32) -> u32,
) -> u32 {
    let vtable = camera[2];
    release(camera, vtable, this.wrapping_add(8))
}

/// Terrain.dll RVA 0x4d180, component interface at +8.
pub fn query_inner_4d180(this: u32, id: u32, out: &mut u32) -> u32 {
    let base = this.wrapping_sub(8);
    match id {
        0 | 0x12 => *out = base,
        0x14 => *out = if base == 0 { 0 } else { this.wrapping_sub(4) },
        _ => return 0,
    }
    1
}

/// Terrain.dll RVA 0x4d1e0, component inner interface release.
pub fn release_inner_4d1e0(
    camera: &mut BufferingCamera,
    this: u32,
    delete: impl FnOnce(u32),
) -> u32 {
    let base = this.wrapping_sub(8);
    if base != 0 {
        assert_eq!(
            camera[0], 0x10066344,
            "Terrain.dll RVA 0x4d1eb: unknown component vtable"
        );
        delete_4d110(camera, base, 1, delete);
    }
    0
}

/// Terrain.dll RVA 0x4d200, component slot +8.
pub fn event_4d200(
    camera: &mut BufferingCamera,
    code: u32,
    value: u32,
    mut query: impl FnMut(&mut BufferingCamera, u32, u32, usize) -> u32,
) {
    if code != 4 || value != 0 {
        return;
    }
    let owner = camera[0xc / 4];
    if query(camera, owner, 6, 0x238) == 0 {
        camera[0x238 / 4] = 0;
    }
    let owner = camera[0xc / 4];
    if query(camera, owner, 8, 0x23c) == 0 {
        camera[0x23c / 4] = 0;
    }
    camera[0x288 / 4] = (camera[0x288 / 4] & 0xffffff00) | 1;
}

fn check_initialized<C>(
    camera: &BufferingCamera,
    method: u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) {
    if camera[0x288 / 4] & 0xff == 0 {
        // Terrain.dll calls 0x4fe60 and continues if the handler returns.
        report(context, method, [0x6a3fc, 0x6dc98, 0x6dcac]);
    }
}

/// Terrain.dll RVA 0x4d650, component slot +0x14.
pub fn set_renderer_4d650<C>(
    camera: &mut BufferingCamera,
    renderer: u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) {
    check_initialized(camera, 0x4d650, context, report);
    if renderer == 0 {
        report(context, 0x4d650, [0x6a3fc, 0x6dcdc, 0x6dcfc]);
    }
    camera[0x21c / 4] = renderer;
}

/// Terrain.dll RVA 0x4d6a0, component slot +0x18.
pub fn set_prim_buffer_4d6a0<C>(
    camera: &mut BufferingCamera,
    buffer: u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) {
    check_initialized(camera, 0x4d6a0, context, report);
    if buffer == 0 {
        report(context, 0x4d6a0, [0x6a3fc, 0x6dd1c, 0x6dd40]);
    }
    camera[0x220 / 4] = buffer;
}

/// Terrain.dll RVA 0x4d6f0, component slot +0x1c.
pub fn set_target_4d6f0<C>(
    camera: &mut BufferingCamera,
    eax: u32,
    kind: u32,
    texture: u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) -> u32 {
    let ready = camera[0x288 / 4] & 0xff;
    let result = if ready == 0 {
        check_initialized(camera, 0x4d6f0, context, report);
        texture
    } else {
        (eax & !0xff) | ready
    };
    camera[0x224 / 4] = kind;
    camera[0x22c / 4] = texture;
    result
}

/// Terrain.dll RVA 0x4e440, component slot +0x5c.
pub fn set_reflection_4e440<C>(
    camera: &mut BufferingCamera,
    reflection: u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) {
    check_initialized(camera, 0x4e440, context, report);
    camera[0x280 / 4] = reflection;
}

/// Terrain.dll RVA 0x4e4a0, component slot +0x64.
pub fn set_flag_4e4a0<C>(
    camera: &mut BufferingCamera,
    value: u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) {
    check_initialized(camera, 0x4e4a0, context, report);
    camera[0x228 / 4] = value;
}

/// Terrain.dll RVA 0x4f730, owner slot +0x34.
pub fn camera_set_flags_4f730<C>(
    owner: &mut Camera,
    component_address: u32,
    component: &mut BufferingCamera,
    flags: u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) {
    let set = flags & 0x10 != 0;
    owner[0x164 / 4] = flags;
    let child = owner[0x19c / 4];
    assert!(
        child != 0 && child == component_address && component[0] == 0x10066344,
        "Terrain.dll RVA 0x4f747: unknown camera component"
    );
    if set {
        set_flag_4e4a0(component, 1, context, report);
    } else {
        set_flag_4e4a0(component, 0, context, report);
    }
}

/// Terrain.dll RVA 0x4d740, component slot +0x20.
pub fn set_rect_4d740<C>(
    camera: &mut BufferingCamera,
    rect: &[u32; 4],
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) -> u32 {
    check_initialized(camera, 0x4d740, context, report);
    camera[0x10 / 4..0x20 / 4].copy_from_slice(rect);
    rect[3]
}

/// Terrain.dll RVA 0x4efa0, public camera slot +0xc. `child` is the
/// component addressed by the owner's +0x19c field.
pub fn camera_set_rect_4efa0<C>(
    child: &mut BufferingCamera,
    rect: &[u32; 4],
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) -> u32 {
    set_rect_4d740(child, rect, context, report)
}

/// Terrain.dll RVA 0x4d780, component slot +0x24.
pub fn set_mode_4d780<C>(
    camera: &mut BufferingCamera,
    mode: u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) {
    check_initialized(camera, 0x4d780, context, report);
    camera[0x230 / 4] = mode;
}

/// Terrain.dll RVA 0x4d7b0, component slot +0x28.
pub fn set_fov_4d7b0<C>(
    camera: &mut BufferingCamera,
    fov: u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) {
    check_initialized(camera, 0x4d7b0, context, report);
    camera[0x234 / 4] = fov;
}

/// Terrain.dll RVA 0x4f5f0, owner slot +0x1c.
/// Returns the recovered EAX on the initialized path. A returning error report
/// leaves EAX dependent on the external error handler.
pub fn camera_get_projection_4f5f0<C>(
    owner: &mut Camera,
    component_address: u32,
    component: &BufferingCamera,
    out: &mut [u32; 8],
    stack: &mut X87Stack,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) -> Option<u32> {
    let child = owner[0x19c / 4];
    assert!(
        child != 0 && child == component_address && component[0] == 0x10066344,
        "Terrain.dll RVA 0x4f5fe: unknown camera component"
    );
    let ready = component[0x288 / 4] & 0xff;
    let eax = (ready != 0).then_some((component[0] & !0xff) | ready);
    fov_4d960(component, stack, context, report);
    owner[0x150 / 4] = stack.fstp_m32();
    out.copy_from_slice(&owner[0x13c / 4..0x15c / 4]);
    eax
}

/// Terrain.dll RVA 0x4f5a0, owner slot +0x18.
pub fn camera_set_projection_4f5a0<C>(
    owner: &mut Camera,
    component_address: u32,
    component: &mut BufferingCamera,
    src: &[u32; 8],
    stack: &mut X87Stack,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) -> u32 {
    owner[0x13c / 4..0x15c / 4].copy_from_slice(src);
    stack.fld_m32(owner[0x148 / 4]);
    let fov = owner[0x150 / 4];
    stack.fld_m32(fov);
    stack.fmul_m64(0x3fe0000000000000); // Terrain.dll RVA 0x666e8.
    stack.fcos();
    stack.fdivp_st1();
    owner[0x15c / 4] = stack.fstp_m32();

    let child = owner[0x19c / 4];
    assert!(
        child != 0 && child == component_address && component[0] == 0x10066344,
        "Terrain.dll RVA 0x4f5e6: unknown camera component"
    );
    let ready = component[0x288 / 4] & 0xff;
    set_fov_4d7b0(component, fov, context, report);
    if ready != 0 {
        (component_address & !0xff) | ready
    } else {
        fov
    }
}

/// Terrain.dll RVA 0x4d7f0, component slot +0x6c.
pub fn set_window_4d7f0(camera: &mut BufferingCamera, window: &[u32; 5]) {
    camera[0x28c / 4..0x2a0 / 4].copy_from_slice(window);
}

/// Terrain.dll RVA 0x4d8a0, component slot +0x34.
pub fn prim_buffer_4d8a0<C>(
    camera: &BufferingCamera,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) -> u32 {
    check_initialized(camera, 0x4d8a0, context, report);
    camera[0x220 / 4]
}

/// Terrain.dll RVA 0x4e470, component slot +0x60.
pub fn reflection_4e470<C>(
    camera: &BufferingCamera,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) -> u32 {
    check_initialized(camera, 0x4e470, context, report);
    camera[0x280 / 4]
}

/// Terrain.dll RVA 0x4d900, component slot +0x3c.
pub fn rect_4d900<'a, C>(
    camera: &'a BufferingCamera,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) -> &'a [u32; 4] {
    check_initialized(camera, 0x4d900, context, report);
    camera[0x10 / 4..0x20 / 4].try_into().unwrap()
}

/// Terrain.dll RVA 0x4d930, component slot +0x40.
pub fn mode_4d930<C>(
    camera: &BufferingCamera,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) -> u32 {
    check_initialized(camera, 0x4d930, context, report);
    camera[0x230 / 4]
}

/// Terrain.dll RVA 0x4d960, component slot +0x44. Return in ST(0).
pub fn fov_4d960<C>(
    camera: &BufferingCamera,
    stack: &mut X87Stack,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
) {
    check_initialized(camera, 0x4d960, context, report);
    stack.fld_m32(camera[0x234 / 4]);
}

/// Terrain.dll RVA 0x4d810, component slot +0x70.
pub fn window_4d810(camera: &BufferingCamera) -> &[u32; 5] {
    camera[0x28c / 4..0x2a0 / 4].try_into().unwrap()
}

/// EAX from 0x4e3f0. The local-matrix branch returns the address of `out`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixReturn {
    Provider(u32),
    Out,
}

/// Terrain.dll RVA 0x4e3f0, component interface at base +4, slot +0xc.
pub fn query_matrix_4e3f0<C>(
    camera: &BufferingCamera,
    base: u32,
    selector: u32,
    out: &mut u32,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
    provider: impl FnOnce(&mut C, u32, u32, &mut u32) -> u32,
) -> MatrixReturn {
    check_initialized(camera, 0x4e3f0, context, report);
    let address = camera[0x238 / 4];
    if address != 0 {
        MatrixReturn::Provider(provider(context, address, selector, out))
    } else {
        *out = base.wrapping_add(0x240);
        MatrixReturn::Out
    }
}

/// Terrain.dll RVA 0x4d3d0, component slot +0x74.
pub fn render_4d3d0<C>(
    camera: &BufferingCamera,
    base: u32,
    desc: &mut [u32; 25],
    stack: &mut X87Stack,
    context: &mut C,
    report: &mut impl FnMut(&mut C, u32, [u32; 3]),
    provider: impl FnOnce(&mut C, u32, u32, &mut u32) -> u32,
    get_renderer: impl FnOnce(&mut C) -> u32,
    set_view: impl FnOnce(&mut C, u32, u32, &[u32; 25], &mut X87Stack),
    release_renderer: impl FnOnce(&mut C, u32) -> u32,
) -> u32 {
    desc[0] = 100;
    query_matrix_4e3f0(camera, base, 2, &mut desc[5], context, report, provider);
    desc[1] = 0x40a00000;
    desc[2] = 0x442f0000;
    fov_4d960(camera, stack, context, report);
    desc[3] = stack.fstp_m32();
    desc[4] = 0;
    let [left, top, right, bottom] = *rect_4d900(camera, context, report);
    desc[15..21].copy_from_slice(&[
        left,
        top,
        right.wrapping_sub(left),
        bottom.wrapping_sub(top),
        0,
        0x3f800000,
    ]);
    let flags = if mode_4d930(camera, context, report) == 2 {
        let window = *window_4d810(camera);
        desc[21..25].copy_from_slice(&window[..4]);
        desc[3] = window[4];
        0x1a
    } else {
        0xb
    };
    let renderer = get_renderer(context);
    if renderer == 0 {
        return 0;
    }
    set_view(context, renderer, flags, desc, stack);
    release_renderer(context, renderer)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod query_tests;

#[cfg(test)]
mod flags_tests;

#[cfg(test)]
mod projection_tests;

#[cfg(test)]
mod cockpit_projection_tests;

#[cfg(test)]
mod release_tests;
