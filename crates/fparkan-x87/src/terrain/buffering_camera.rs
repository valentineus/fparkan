//! Terrain.dll CBufferingCamera, offsets relative to its first interface.

use crate::X87Stack;

/// Terrain.dll RVA 0x4cf06, allocation of the complete component.
pub type BufferingCamera = [u32; 0x2ac / 4];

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

/// Terrain.dll RVA 0x4d7f0, component slot +0x6c.
pub fn set_window_4d7f0(camera: &mut BufferingCamera, window: &[u32; 5]) {
    camera[0x28c / 4..0x2a0 / 4].copy_from_slice(window);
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
