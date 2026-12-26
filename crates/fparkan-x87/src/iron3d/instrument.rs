use crate::{
    crt::ci_acos,
    ngi32::{fast, normal},
    services::{scale_x_4a80, scale_y_4a90},
    X87Stack,
};

/// iron3d.dll RVA 0x7eda0, read Control's durability fraction and round its percentage.
pub fn durability_percent_7eda0(read_property: impl FnOnce(u32) -> u32) -> i32 {
    let bits = read_property(0x31);
    crate::fistp64(crate::fmul(
        crate::fld32(f32::from_bits(bits)),
        crate::fld32(100.0),
    )) as i32
}

/// iron3d.dll RVA 0x36c20, delete the camera wrapper's scene and clear both pointers.
pub fn release_camera_36c20(
    wrapper: &mut [u32; 3],
    delete_game_object: impl FnOnce(&mut [u32; 3], u32, u32) -> u32,
) -> u32 {
    let scene = wrapper[2];
    let eax = if scene == 0 {
        0
    } else {
        delete_game_object(wrapper, scene, 1)
    };
    wrapper[2] = 0;
    wrapper[1] = 0;
    eax
}

/// iron3d.dll RVA 0x36d80, wrapper slot +0x1c with selector 2.
pub fn set_matrix_36d80(
    wrapper: &[u32; 3],
    matrix: &[u32; 16],
    call: impl FnOnce(u32, u32, &[u32; 16]) -> u32,
) -> u32 {
    let address = wrapper[2];
    if address == 0 {
        0
    } else {
        call(address, 2, matrix)
    }
}

/// iron3d.dll RVA 0x36e90, wrapper slot +0xc.
pub fn set_rect_36e90(
    wrapper: &[u32; 3],
    rect: &[u32; 4],
    call: impl FnOnce(u32, &[u32; 4]) -> u32,
) -> u32 {
    let address = wrapper[1];
    if address == 0 {
        0
    } else {
        call(address, rect)
    }
}

// iron3d.dll RVA 0x412a0, rectangle calculation at 0x412e9..0x414c2.
pub fn instrument_rect_412a0(stack: &mut X87Stack, mode: &[u32; 6], side: u32) -> [u32; 4] {
    scale_x_4a80(stack, mode);
    let scale_x = stack.fstp_m32();
    scale_y_4a90(stack, mode);
    let scale_y = stack.fstp_m32();
    let coefficients = if side == 0 {
        [0x41100000, 0x439d8000, 0x43090000, 0x43dd8000]
    } else {
        [0x43fb8000, 0x439d8000, 0x441dc000, 0x43dd8000]
    };
    let scale = [scale_x, scale_y];
    std::array::from_fn(|i| {
        stack.fld_m32(scale[i % 2]);
        stack.fmul_m32(coefficients[i]);
        crate::scan_round_pop(stack) as u32
    })
}

// iron3d.dll RVA 0x44eb0. Startup global at 0x109168.
pub fn init_axis_x_44eb0(axis: &mut [u32; 3]) {
    *axis = [0x3f80_0000, 0, 0];
}

// iron3d.dll RVA 0x44ed0. Startup global at 0x10915c.
pub fn init_axis_y_44ed0(axis: &mut [u32; 3]) {
    *axis = [0, 0x3f80_0000, 0];
}

#[derive(Clone, Copy)]
pub enum PoseSource {
    Same([u32; 16]),
    Other { origin: [u32; 3], kind: u32 },
}

#[derive(Clone, Copy)]
pub struct PoseInput {
    pub source: PoseSource,
    pub center: [u32; 3],
    pub radius: u32,
    pub inverse: u32,
    pub axis_x: [u32; 3],
    pub axis_y: [u32; 3],
}

#[derive(Debug, PartialEq, Eq)]
pub struct InstrumentPose {
    pub forward: [u32; 3],
    pub distance: u32,
    pub fov: u32,
    pub matrix: [u32; 16],
}

fn check_slot(dispatch: &[u32; 197], slot: usize, va: u32) -> Result<(), String> {
    if dispatch[slot / 4] != va {
        return Err(format!(
            "iron3d.dll RVA 0x412a0: unimplemented Ngi32.dll g_FastProc +{slot:#x} target {:#010x}",
            dispatch[slot / 4]
        ));
    }
    Ok(())
}

fn vector_bytes(words: [u32; 3]) -> [u8; 12] {
    let mut bytes = [0; 12];
    for (chunk, word) in bytes.chunks_exact_mut(4).zip(words) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

fn vector_words(bytes: [u8; 12]) -> [u32; 3] {
    std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()))
}

fn normalize_direction(
    forward: &mut [u32; 3],
    dispatch: &[u32; 197],
    mxcsr: &mut u32,
) -> Result<(), String> {
    check_slot(dispatch, 0x30, 0x1001_d6f0)?;
    let mut mem = vector_bytes(*forward);
    fast::normalize_1d6f0(&mut mem, 0, mxcsr);
    *forward = vector_words(mem);
    Ok(())
}

fn product_difference(stack: &mut X87Stack, a: u32, b: u32, c: u32, d: u32) {
    stack.fld_m32(a);
    stack.fmul_m32(b);
    stack.fld_m32(c);
    stack.fmul_m32(d);
    x87!(@stack stack; "fsubp st(1), st(0)";);
}

fn eq0(stack: &mut X87Stack, value: u32) -> bool {
    stack.fld_m32(value);
    stack.fcomp_m32(0) & 0x4400 == 0x4000
}

// iron3d.dll RVA 0x32160. Operands are read before overlapping stores.
pub fn cross_32160<'a>(
    stack: &mut X87Stack,
    dst: &'a mut [u32; 3],
    f: [u32; 3],
    a: [u32; 3],
) -> &'a mut [u32; 3] {
    let [x, y, z] = f;
    let [ax, ay, az] = a;
    product_difference(stack, az, y, z, ay);
    dst[0] = stack.fstp_m32();
    product_difference(stack, z, ax, az, x);
    dst[1] = stack.fstp_m32();
    product_difference(stack, x, ay, ax, y);
    dst[2] = stack.fstp_m32();
    dst
}

// iron3d.dll RVA 0x441b0. MOV of each matrix word.
pub fn matrix_441b0(dst: &mut [u32; 16], words: [u32; 16]) -> &mut [u32; 16] {
    *dst = words;
    dst
}

// iron3d.dll RVA 0x412a0, subset 0x41b44..0x4203c.
pub fn pose_412a0(
    stack: &mut X87Stack,
    errno: &mut u32,
    mxcsr: &mut u32,
    cell: &mut u32,
    dispatch: &[u32; 197],
    input: PoseInput,
    read_planes: impl FnOnce() -> Option<[u32; 2]>,
) -> Result<Option<InstrumentPose>, String> {
    let mut f = [0; 3];
    match input.source {
        PoseSource::Same(m) => {
            for (word, index) in f.iter_mut().zip([1, 5, 9]) {
                stack.fld_m32(m[index]);
                *word = stack.fstp_m32();
            }
        }
        PoseSource::Other { origin, kind } => {
            for i in 0..3 {
                stack.fld_m32(input.center[i]);
                stack.fsub_m32(origin[i]);
                f[i] = stack.fstp_m32();
            }
            normalize_direction(&mut f, dispatch, mxcsr)?;
            if kind == 3 {
                stack.fld_m32(f[2]);
                if stack.fcomp_m32(0) & 0x4100 == 0 {
                    f[2] = 0;
                }
            }
            normalize_direction(&mut f, dispatch, mxcsr)?;
        }
    }
    let planes = read_planes().ok_or("Terrain.dll RVA 0x28250: missing live layer parameters")?;
    let Some((distance, fov, eye)) = fit_sphere_412a0(
        stack,
        errno,
        input.inverse,
        input.radius,
        planes,
        f,
        input.center,
    ) else {
        return Ok(None);
    };

    let [x, y, z] = f;
    let mut a = [0; 3];
    stack.fld_m32(z);
    stack.fmul_m32(0);
    stack.fld_m32(y);
    x87!(@stack stack; "fsubr st(0), st(1)";);
    a[0] = stack.fstp_m32();
    stack.fld_m32(x);
    stack.fsub_st0_st(1);
    a[1] = stack.fstp_m32();
    x87!(@stack stack; "fstp st(0)";);
    product_difference(stack, y, 0, x, 0);
    a[2] = stack.fstp_m32();
    check_slot(dispatch, 0x98, 0x1001_df50)?;
    let mut mem = vector_bytes(a);
    fast::normalize_length_1df50(&mut mem, 0, cell, mxcsr, stack);
    a = vector_words(mem);

    let mut m = [0; 16];
    if stack.fcomp_m32(0) & 0x4100 == 0 {
        let [ax, ay, az] = a;
        product_difference(stack, y, az, ay, z);
        product_difference(stack, ax, z, az, x);
        product_difference(stack, ay, x, y, ax);
        let tmpz = stack.fstp_m32();
        stack.fld_m32(x);
        m[0] = stack.fstp_m32();
        stack.fld_m32(ax);
        m[1] = stack.fstp_m32();
        stack.fxch(1);
        m[2] = stack.fstp_m32();
        for (word, value) in m[3..6].iter_mut().zip([eye[0], y, ay]) {
            stack.fld_m32(value);
            *word = stack.fstp_m32();
        }
        m[6] = stack.fstp_m32();
        for (word, value) in m[7..12].iter_mut().zip([eye[1], z, az, tmpz, eye[2]]) {
            stack.fld_m32(value);
            *word = stack.fstp_m32();
        }
        m[15] = 0x3f80_0000;
    } else {
        if eq0(stack, x) {
            a = input.axis_x;
        } else if eq0(stack, y) {
            a = input.axis_y;
        } else {
            stack.fld_m32(y);
            x87!(@stack stack; "fchs";);
            a[0] = stack.fstp_m32();
            stack.fld_m32(x);
            a[1] = stack.fstp_m32();
            a[2] = 0;
            if !eq0(stack, z) {
                check_slot(dispatch, 0x34, 0x1001_d7b0)?;
                normal::normalize_1d7b0(&mut a, &mut 0, &[0; 128], mxcsr);
            }
        }
        let mut u = [0; 3];
        cross_32160(stack, &mut u, f, a);
        matrix_441b0(
            &mut m,
            [
                x,
                a[0],
                u[0],
                eye[0],
                y,
                a[1],
                u[1],
                eye[1],
                z,
                a[2],
                u[2],
                eye[2],
                0,
                0,
                0,
                0x3f80_0000,
            ],
        );
    }
    Ok(Some(InstrumentPose {
        forward: f,
        distance,
        fov,
        matrix: m,
    }))
}

// iron3d.dll RVA 0x41280. Reciprocal of the startup sine at 0x10918c.
pub fn init_inverse_sine_41280(stack: &mut X87Stack, sine: u32) -> u32 {
    stack.fld_m32(0x3f80_0000);
    x87!(@stack stack; "fdiv dword ptr [{v}]"; v = in(reg) &raw const sine);
    stack.fstp_m32()
}

// iron3d.dll RVA 0x412a0, subset 0x41c4f..0x41d98.
pub fn fit_sphere_412a0(
    stack: &mut X87Stack,
    errno: &mut u32,
    inverse: u32,
    radius: u32,
    planes: [u32; 2],
    forward: [u32; 3],
    center: [u32; 3],
) -> Option<(u32, u32, [u32; 3])> {
    let [near, far] = planes;
    stack.fld_m32(far);
    stack.fsub_m32(near);
    stack.fld_m32(radius);
    stack.fadd_st0_st(0);
    x87!(@stack stack; "fcompp";);
    if stack.status & 0x4100 == 0 {
        return None;
    }

    stack.fld_m32(inverse);
    stack.fsub_m32(0x3f80_0000);
    stack.fmul_m32(radius);
    let near_ok = stack.fcomp_m32(near) & 0x0100 == 0;
    stack.fld_m32(inverse);
    stack.fadd_m32(0x3f80_0000);
    stack.fmul_m32(radius);
    let far_ok = matches!(stack.fcomp_m32(far) & 0x4100, 0x0100 | 0x4000);

    let mut distance = 0;
    if near_ok && far_ok {
        stack.fld_m32(radius);
        stack.fmul_m32(inverse);
        distance = stack.fstp_m32();
        stack.fld_m32(0x3f06_0a92);
        stack.fadd_st0_st(0);
    }
    if !near_ok {
        stack.fld_m32(near);
        stack.fadd_m32(radius);
        distance = fit_angle(stack, errno, radius);
        if !far_ok {
            x87!(@stack stack; "fstp st(0)";);
        }
    }
    if !far_ok {
        stack.fld_m32(far);
        stack.fsub_m32(radius);
        distance = fit_angle(stack, errno, radius);
    }
    stack.fmul_m32(0x3fa0_0000);
    let fov = stack.fstp_m32();

    stack.fld_m32(forward[0]);
    stack.fmul_m32(distance);
    stack.fld_m32(forward[1]);
    stack.fmul_m32(distance);
    stack.fld_m32(distance);
    stack.fmul_m32(forward[2]);
    let dz = stack.fstp_m32();
    stack.fld_m32(center[0]);
    stack.fsub_st0_st(2);
    let x = stack.fstp_m32();
    stack.fld_m32(center[1]);
    stack.fsub_st0_st(1);
    let y = stack.fstp_m32();
    x87!(@stack stack; "fstp st(0)", "fstp st(0)";);
    stack.fld_m32(center[2]);
    stack.fsub_m32(dz);
    let z = stack.fstp_m32();
    Some((distance, fov, [x, y, z]))
}

// iron3d.dll RVA 0x41cea / 0x41d21, near/far branches of 0x412a0.
// The candidate distance is in ST(0).
fn fit_angle(stack: &mut X87Stack, errno: &mut u32, radius: u32) -> u32 {
    let distance = stack.fst_m32();
    stack.fld_m32(radius);
    x87!(@stack stack; "fdiv st(0), st(1)";);
    let ratio = stack.fstp_m32();
    x87!(@stack stack; "fstp st(0)";);
    stack.fld_m32(ratio);
    stack.fmul_m32(ratio);
    stack.fadd_st0_st(0);
    stack.fsubr_m32(0x3f80_0000);
    ci_acos(stack, errno);
    distance
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_instrument_wrapper_vectors() {
        // s7i-owner.txt WRAP: presence mask, matrix EAX, rect EAX, call sequence.
        let vectors = [
            [0, 0, 0, 0],
            [1, 0, 0xb7c44321, 1],
            [2, 0xa59127fe, 0, 2],
            [3, 0xa59127fe, 0xb7c44321, 21],
        ];
        let matrix = std::array::from_fn(|i| 0x3f800000 + i as u32);
        let rect = [629, 394, 789, 554];
        let before_matrix = matrix;
        let before_rect = rect;
        for [mask, matrix_eax, rect_eax, calls] in vectors {
            let wrapper = [
                0x99aa0011,
                if mask & 1 != 0 { 0x5ffeffa0 } else { 0 },
                if mask & 2 != 0 { 0x5ffeffa4 } else { 0 },
            ];
            let before = wrapper;
            let mut sequence = 0;
            let eax = set_matrix_36d80(&wrapper, &matrix, |this, selector, input| {
                assert_eq!((this, selector), (0x5ffeffa4, 2));
                assert!(std::ptr::eq(input, &matrix));
                assert_eq!(*input, before_matrix);
                sequence = 10 * sequence + 2;
                0xa59127fe
            });
            assert_eq!(eax, matrix_eax, "mask {mask}");
            let eax = set_rect_36e90(&wrapper, &rect, |this, input| {
                assert_eq!(this, 0x5ffeffa0);
                assert!(std::ptr::eq(input, &rect));
                assert_eq!(*input, before_rect);
                sequence = 10 * sequence + 1;
                0xb7c44321
            });
            assert_eq!((eax, sequence), (rect_eax, calls), "mask {mask}");
            assert_eq!(wrapper, before);
            assert_eq!(matrix, before_matrix);
            assert_eq!(rect, before_rect);
        }
    }

    // mode[0..6], dimension SW, then two groups of getter SWs, final SW, RECT.
    #[test]
    fn native_dimension_rectangle_vectors() {
        let vectors = r"00000280 000001e0 00000010 3faaaaab 3f800000 3f800000 0020 3800 3800 0000 00000009 0000013b 00000089 000001bb 3800 3800 0000 000001f7 0000013b 00000277 000001bb
00000320 00000258 00000020 3faaaaab 3fa00000 3fa00001 0020 3800 3800 0220 0000000b 0000018a 000000ab 0000022a 3800 3800 0220 00000275 0000018a 00000315 0000022a
00000500 00000400 00000020 3fa00000 40000000 40088889 0020 3800 3800 0020 00000012 000002a0 00000112 000003b1 3800 3800 0020 000003ee 000002a0 000004ee 000003b1
00000400 00000300 00000010 3faaaaab 3fcccccd 3fccccce 0020 3800 3800 0220 0000000e 000001f8 000000db 000002c5 3800 3800 0220 00000325 000001f8 000003f2 000002c5
000003c0 0000021c 00000020 3fe38e39 3fc00000 3f900000 0020 3800 3800 0020 0000000e 00000162 000000ce 000001f2 3800 3800 0020 000002f2 00000162 000003b2 000001f2
00000780 00000438 00000020 3fe38e39 40400000 40100000 0020 3800 3800 0220 0000001b 000002c5 0000019b 000003e5 3800 3800 0220 000005e5 000002c5 00000765 000003e5
00000556 00000300 00000020 3fe3aaab 4008999a 3fccccce 0020 3800 3800 0220 00000013 000001f8 00000124 000002c5 3800 3800 0220 00000432 000001f8 00000543 000002c5
00000640 00000384 00000020 3fe38e39 40200000 3ff00001 0020 3800 3800 0220 00000016 0000024f 00000156 0000033f 3800 3800 0220 000004ea 0000024f 0000062a 0000033f
000005a0 00000384 00000020 3fcccccd 40100000 3ff00001 0020 3800 3800 0220 00000014 0000024f 00000134 0000033f 3800 3800 0220 0000046c 0000024f 0000058c 0000033f
00000a00 000005a0 00000020 3fe38e39 40800000 40400001 0020 3800 3800 0020 00000024 000003b1 00000224 00000531 3800 3800 0020 000007dc 000003b1 000009dc 00000531
00000f00 00000870 00000020 3fe38e39 40c00000 40900000 0020 3800 3800 0220 00000036 0000058a 00000336 000007ca 3800 3800 0220 00000bca 0000058a 00000eca 000007ca
000004d2 000002dd 0000000f 3fd77caf 3ff6cccd 3fc37778 0020 3800 3800 0020 00000011 000001e1 00000108 000002a4 3800 3800 0020 000003ca 000001e1 000004c1 000002a4
00000520 000001f0 00000020 40294a53 40033333 3f844445 0020 3800 3800 0220 00000012 00000146 00000119 000001ca 3800 3800 0220 00000407 00000146 0000050e 000001ca
000003c8 000002d0 00000008 3fac16c1 3fc1999a 3fc00001 0020 3800 3800 0220 0000000e 000001d9 000000cf 00000299 3800 3800 0220 000002f9 000001d9 000003ba 00000299
00000140 000000f0 00000008 3faaaaab 3f000000 3f000000 0020 3800 3800 0220 00000004 0000009e 00000044 000000de 3800 3800 0220 000000fc 0000009e 0000013c 000000de
00000000 00000000 00000000 ffc00000 00000000 00000000 0001 3800 3800 0000 00000000 00000000 00000000 00000000 3800 3800 0000 00000000 00000000 00000000 00000000
00000000 00000001 55555555 00000000 00000000 3b088889 0000 3800 3800 0220 00000000 00000001 00000000 00000001 3800 3800 0220 00000000 00000001 00000000 00000001
00000001 00000000 80000000 7f800000 3acccccd 00000000 0004 3800 3800 0020 00000000 00000000 00000000 00000000 3800 3800 0020 00000001 00000000 00000001 00000000
fffffd80 fffffe20 87654321 3faaaaab bf800000 bf800000 0020 3800 3800 0000 fffffff7 fffffec5 ffffff77 fffffe45 3800 3800 0000 fffffe09 fffffec5 fffffd89 fffffe45
7fffffff 80000000 ffffffff bf800000 4a4ccccd ca888889 0020 3800 3800 0020 01ccccce abffff80 1b666660 89dddd80 3800 3800 0020 64999980 abffff80 7e333380 89dddd80
80000000 ffffffff 22222222 4f000000 ca4ccccd bb088889 0000 3800 3800 0220 fe333332 ffffffff e49999a0 ffffffff 3800 3800 0220 9b666680 ffffffff 81cccc80 ffffffff
00000501 00000401 00000018 3f9ff802 4000199a 4008aaab 0020 3800 3800 0220 00000012 000002a1 00000112 000003b2 3800 3800 0220 000003ef 000002a1 000004ef 000003b2
0000029a 00000200 00000018 3fa68000 3f853333 3f888889 0020 3800 3800 0220 00000009 00000150 0000008f 000001d9 3800 3800 0220 0000020b 00000150 00000291 000001d9
00000309 00000370 00000018 3f62094f 3f9b6667 3feaaaab 0020 3800 3800 0020 0000000b 00000242 000000a6 0000032c 3800 3800 0020 00000263 00000242 000002fe 0000032c
00000bd0 00000510 00000020 40155555 40973333 402ccccd 0020 3800 3800 0020 0000002b 00000352 00000287 000004ac 3800 3800 0020 00000949 00000352 00000ba5 000004ac";
        for row in vectors.lines() {
            let words: Vec<u32> = row
                .split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect();
            let mode: [u32; 6] = words[..6].try_into().unwrap();
            let mut stack = X87Stack::EMPTY;
            let mut actual = [0; 6];
            let addr = actual.as_ptr();
            let result = crate::services::set_dimensions(
                &mut stack,
                &mut actual,
                mode[0] as i32,
                mode[1] as i32,
                mode[2],
            );
            assert_eq!(result.as_ptr(), addr, "{row}");
            assert_eq!(actual, mode, "{row}");
            assert_eq!(u32::from(stack.status), words[6], "{row}");
            assert_eq!(stack.tags, 0xffff, "{row}");
            assert_eq!(crate::services::width_4ab0(&actual), mode[0]);
            assert_eq!(crate::services::height_4ac0(&actual), mode[1]);
            assert_eq!(crate::services::bpp_4ad0(&actual), mode[2]);
            for side in 0..=2 {
                let start = if side == 0 { 7 } else { 14 };
                check_rect_vector(
                    &mode,
                    side,
                    &words[start..start + 3],
                    [mode[4], mode[5]],
                    &words[start + 3..start + 7],
                );
            }
        }
    }

    // Input scales, then two groups of getter SWs, final SW, stored scales, RECT.
    #[test]
    fn native_special_scale_vectors() {
        let vectors = r"00000000 80000000 3800 3800 0000 00000000 80000000 00000000 00000000 00000000 00000000 3800 3800 0000 00000000 80000000 00000000 00000000 00000000 00000000
00000001 80000001 3802 3802 0022 00000001 80000001 00000000 00000000 00000000 00000000 3802 3802 0022 00000001 80000001 00000000 00000000 00000000 00000000
7f7fffff ff7fffff 3800 3800 0021 7f7fffff ff7fffff 00000000 00000000 00000000 00000000 3800 3800 0021 7f7fffff ff7fffff 00000000 00000000 00000000 00000000
7f800000 ff800000 3800 3800 0001 7f800000 ff800000 00000000 00000000 00000000 00000000 3800 3800 0001 7f800000 ff800000 00000000 00000000 00000000 00000000
ff812345 7fc12345 3801 3801 0001 ffc12345 7fc12345 00000000 00000000 00000000 00000000 3801 3801 0001 ffc12345 7fc12345 00000000 00000000 00000000 00000000
7fc00000 7f800111 3800 3801 0001 7fc00000 7fc00111 00000000 00000000 00000000 00000000 3800 3801 0001 7fc00000 7fc00111 00000000 00000000 00000000 00000000
4b160001 47fffe11 3800 3800 0020 4b160001 47fffe11 05460008 0275fb3c 50460080 0375f950 3800 3800 0020 4b160001 47fffe11 26ba0200 0275fb3c 71ba0200 0375f950
3f000000 3f000000 3800 3800 0220 3f000000 3f000000 00000004 0000009e 00000044 000000de 3800 3800 0220 3f000000 3f000000 000000fc 0000009e 0000013c 000000de";
        for row in vectors.lines() {
            let words: Vec<u32> = row
                .split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect();
            let mode = [0, 0, 0, 0, words[0], words[1]];
            for side in 0..=2 {
                let start = if side == 0 { 2 } else { 11 };
                check_rect_vector(
                    &mode,
                    side,
                    &words[start..start + 3],
                    words[start + 3..start + 5].try_into().unwrap(),
                    &words[start + 5..start + 9],
                );
            }
        }
    }

    fn check_rect_vector(
        mode: &[u32; 6],
        side: u32,
        status: &[u32],
        scales: [u32; 2],
        rect: &[u32],
    ) {
        let mut stack = X87Stack::EMPTY;
        let getters = [scale_x_4a80, scale_y_4a90];
        for i in 0..2 {
            getters[i](&mut stack, mode);
            assert_eq!(
                u32::from(stack.status),
                status[i],
                "{mode:08x?} side {side}"
            );
            // FLD extends even a denormal m32 to a normal 80-bit value.
            let magnitude = scales[i] & 0x7fff_ffff;
            let tags = match magnitude {
                0 => 0x7fff,
                0x7f80_0000.. => 0xbfff,
                _ => 0x3fff,
            };
            assert_eq!(stack.tags, tags, "{mode:08x?} side {side}");
            assert_eq!(stack.fstp_m32(), scales[i], "{mode:08x?} side {side}");
            assert_eq!(stack.tags, 0xffff, "{mode:08x?} side {side}");
            assert_eq!(stack.status & 0x3800, 0, "{mode:08x?} side {side}");
        }
        stack = X87Stack::EMPTY;
        assert_eq!(
            instrument_rect_412a0(&mut stack, mode, side),
            rect,
            "{mode:08x?} side {side}"
        );
        assert_eq!(
            u32::from(stack.status),
            status[2],
            "{mode:08x?} side {side}"
        );
        assert_eq!(stack.tags, 0xffff, "{mode:08x?} side {side}");
    }

    #[test]
    fn native_pose_vectors() {
        let vectors = r"p 0000 1 00000004 3fcb2982 1fa0 43d863b8 43ee8b41 4161c301 3f7f699b bd8aaa98 00000000 : 1 0 0020 1fa0 3f7fffff 55555555 00 cccccccc cccccccc cccccccc 3f7f699b bd8aaa98 00000000 404b2982 3fa78d36 3f7f699b 3d8aaa98 00000000 43d6ce54 bd8aaa98 3f7f699b 00000000 43eea6c4 00000000 80000000 3f7fffff 4161c301 00000000 00000000 00000000 3f800000
p 0001 1 00000003 3fcb2982 1f80 43d863b8 43ee8b41 4161c301 3f7f699b bd8aaa98 00000000 : 1 0 0020 1fa0 3f7fffff 55555555 00 cccccccc cccccccc cccccccc 3f7f699b bd8aaa98 00000000 404b2982 3fa78d36 3f7f699b 3d8aaa98 00000000 43d6ce54 bd8aaa98 3f7f699b 00000000 43eea6c4 00000000 80000000 3f7fffff 4161c301 00000000 00000000 00000000 3f800000
p 0002 0 00000003 425871df 1f80 43d8e97a 443d8d53 3fafa501 43d863b8 43ee8b41 4161c301 : 1 2 0020 1fa0 3f7fb999 55555555 00 3b735c14 3f7fbc61 bd39672c 3b735c14 3f7fbc61 bd39672c 42d871df 3fa78d36 3b735c14 bf7ffc50 39306bae 43d8b60a 3f7fbc61 3b7398eb 3d396480 4422863d bd39672c 00000000 3f7fb99a 40c8aac5 00000000 00000000 00000000 3f800000
p 0003 0 00000003 3f800000 1f80 43d863b8 43ee8b41 4161c301 43d8e97a 443d8d53 3fafa501 : 1 2 0020 1fa0 3f7ffffe 55555555 00 bb735c14 bf7fbc61 00000000 bb739bfe bf7fff8b 00000000 40000000 3fa78d36 bb739bfe 3f7fff8b 00000000 43d864ac bf7fff8b bb739bfe 00000000 43ef8b41 00000000 00000000 3f7ffffe 4161c301 00000000 00000000 00000000 3f800000
p 0004 0 00000004 425871df 1f80 43d8e97a 443d8d53 3fafa501 43d863b8 43ee8b41 4161c301 : 1 2 0020 1fa0 3f7fb999 55555555 00 3b735c14 3f7fbc61 bd39672c 3b735c14 3f7fbc61 bd39672c 42d871df 3fa78d36 3b735c14 bf7ffc50 39306bae 43d8b60a 3f7fbc61 3b7398eb 3d396480 4422863d bd39672c 00000000 3f7fb99a 40c8aac5 00000000 00000000 00000000 3f800000
p 0005 0 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 43d8e97a 443d8d53 3fafa501 : 1 2 0020 1fa0 3f7fb999 55555555 00 bb735c14 bf7fbc61 3d39672c bb735c14 bf7fbc61 3d39672c 40000000 3fa78d36 bb735c14 3f7ffc50 39306bae 43d864ab bf7fbc61 bb7398eb 3d396480 43ef8afd 3d39672c 00000000 3f7fb99a 41605033 00000000 00000000 00000000 3f800000
p 0006 0 80000003 425871df 1f80 43d8e97a 443d8d53 3fafa501 43d863b8 43ee8b41 4161c301 : 1 2 0020 1fa0 3f7fb999 55555555 00 3b735c14 3f7fbc61 bd39672c 3b735c14 3f7fbc61 bd39672c 42d871df 3fa78d36 3b735c14 bf7ffc50 39306bae 43d8b60a 3f7fbc61 3b7398eb 3d396480 4422863d bd39672c 00000000 3f7fb99a 40c8aac5 00000000 00000000 00000000 3f800000
p 0007 0 80000003 3f800000 1f80 43d863b8 43ee8b41 4161c301 43d8e97a 443d8d53 3fafa501 : 1 2 0020 1fa0 3f7fb999 55555555 00 bb735c14 bf7fbc61 3d39672c bb735c14 bf7fbc61 3d39672c 40000000 3fa78d36 bb735c14 3f7ffc50 39306bae 43d864ab bf7fbc61 bb7398eb 3d396480 43ef8afd 3d39672c 00000000 3f7fb99a 41605033 00000000 00000000 00000000 3f800000
p 0008 0 00000003 3f800000 1f80 00000000 00000000 00000000 00000000 00000000 00000000 : 1 2 0020 1fa0 20ca6200 55555555 00 00000000 00000000 00000000 00000000 00000000 00000000 40000000 3fa78d36 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 3f800000
p 0009 0 00000004 3f800000 1f80 00000000 00000000 00000000 00000000 00000000 00000000 : 1 2 0020 1fa0 20ca6200 55555555 00 00000000 00000000 00000000 00000000 00000000 00000000 40000000 3fa78d36 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 3f800000
p 000a 0 00000003 3f800000 1f80 00000001 00000002 00000003 00000000 00000000 00000000 : 1 2 0022 1fb2 32e4fffb 55555555 00 13a1e89a 1421e89a 00000000 324cccca 32ccccca 00000000 40000000 3fa78d36 324cccca bf64fffd 00000000 b2ccccca 32ccccca 3ee4fffd 80000000 b34cccca 00000000 00000000 32e4fffa 00000003 00000000 00000000 00000000 3f800000
p 000b 0 00000004 3f800000 1f80 00000001 00000002 00000003 00000000 00000000 00000000 : 1 2 0022 1fb2 32e4fffb 55555555 00 13a1e89a 1421e89a 1472dce7 324cccca 32ccccca 33199998 40000000 3fa78d36 324cccca bf64fffd b2896663 b2ccccca 32ccccca 3ee4fffd b3096663 b34cccca 33199998 00000000 32e4fffa b3999998 00000000 00000000 00000000 3f800000
p 000c 0 00000003 3f800000 1f80 3f800000 3f800000 3f800000 00000000 00000000 00000000 : 1 2 0020 1fa0 3f7fffff 55555555 00 3f13cd3a 3f13cd3a 00000000 3f3504f3 3f3504f3 00000000 40000000 3fa78d36 3f3504f3 bf3504f3 00000000 bed413cc 3f3504f3 3f3504f3 80000000 bed413cc 00000000 00000000 3f7fffff 3f800000 00000000 00000000 00000000 3f800000
p 000d 0 00000004 3f800000 1f80 3f800000 3f800000 3f800000 00000000 00000000 00000000 : 1 2 0020 1fa0 3f510aaa 55555555 00 3f13cd3a 3f13cd3a 3f13cd3a 3f13cd3a 3f13cd3a 3f13cd3a 40000000 3fa78d36 3f13cd3a bf35090f bed10aaa be1e69d0 3f13cd3a 3f35090f bed10aaa be1e69d0 3f13cd3a 00000000 3f510aaa be1e69d0 00000000 00000000 00000000 3f800000
p 000e 0 00000003 3f800000 1f80 00000000 00000000 3f800000 00000000 00000000 00000000 : 1 2 0020 1fa0 20ca6200 55555555 00 00000000 00000000 00000000 00000000 00000000 00000000 40000000 3fa78d36 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 3f800000 00000000 00000000 00000000 3f800000
p 000f 0 00000004 3f800000 1f80 00000000 00000000 3f800000 00000000 00000000 00000000 : 1 2 0020 1fa0 20ca6200 55555555 00 00000000 00000000 3f800000 00000000 00000000 3f800000 40000000 3fa78d36 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 3f800000 00000000 00000000 bf800000 00000000 00000000 00000000 3f800000
p 0010 0 00000003 3f800000 1f80 3f800000 00000000 00000000 00000000 00000000 00000000 : 1 2 0020 1fa0 3f7ff800 55555555 00 3f800000 00000000 00000000 3f800000 00000000 00000000 40000000 3fa78d36 3f800000 00000000 00000000 bf800000 00000000 3f7ff800 00000000 00000000 00000000 00000000 3f7ff800 00000000 00000000 00000000 00000000 3f800000
p 0011 0 00000004 3f800000 1f80 3f800000 00000000 00000000 00000000 00000000 00000000 : 1 2 0020 1fa0 3f7ff800 55555555 00 3f800000 00000000 00000000 3f800000 00000000 00000000 40000000 3fa78d36 3f800000 00000000 00000000 bf800000 00000000 3f7ff800 00000000 00000000 00000000 00000000 3f7ff800 00000000 00000000 00000000 00000000 3f800000
p 0012 0 00000003 3f800000 1f80 3f800000 00000000 80000000 00000000 00000000 00000000 : 1 2 0020 1fa0 3f7ff800 55555555 00 3f800000 00000000 80000000 3f800000 00000000 80000000 40000000 3fa78d36 3f800000 80000000 00000000 bf800000 00000000 3f7ff800 00000000 00000000 80000000 00000000 3f7ff800 00000000 00000000 00000000 00000000 3f800000
p 0013 0 00000004 3f800000 1f80 3f800000 00000000 80000000 00000000 00000000 00000000 : 1 2 0020 1fa0 3f7ff800 55555555 00 3f800000 00000000 80000000 3f800000 00000000 80000000 40000000 3fa78d36 3f800000 80000000 00000000 bf800000 00000000 3f7ff800 00000000 00000000 80000000 00000000 3f7ff800 00000000 00000000 00000000 00000000 3f800000
p 0014 0 00000003 3f800000 1f80 41200000 3eaaaadc 40800000 00000000 00000000 00000000 : 1 2 0020 1fa0 3f7ff802 55555555 00 3f6d9387 3cfd6a73 00000000 3f7fdba0 3d087549 00000000 40000000 3fa78d36 3f7fdba0 bd087105 00000000 4100048c 3d087549 3f7fd3a1 80000000 3e888d8a 00000000 00000000 3f7ff802 40800000 00000000 00000000 00000000 3f800000
p 0015 0 00000004 3f800000 1f80 41200000 3eaaaadc 40800000 00000000 00000000 00000000 : 1 2 0020 1fa0 3f6db2b2 55555555 00 3f6d9387 3cfd6a73 3ebe0f9f 3f6d9387 3cfd6a73 3ebe0f9f 40000000 3fa78d36 3f6d9387 bd0873c9 bebdf286 41024d8f 3cfd6a73 3f7fd8cf bc4a9c85 3e8afd8e 3ebe0f9f 00000000 3f6db2b2 40507c18 00000000 00000000 00000000 3f800000
p 0016 0 00000003 3f800000 1f80 80000000 80000000 80000000 00000000 00000000 00000000 : 1 2 0020 1fa0 20ca6200 55555555 00 80000000 80000000 80000000 80000000 80000000 80000000 40000000 3fa78d36 80000000 00000000 00000000 00000000 80000000 00000000 00000000 00000000 80000000 00000000 00000000 00000000 00000000 00000000 00000000 3f800000
p 0017 0 00000004 3f800000 1f80 80000000 80000000 80000000 00000000 00000000 00000000 : 1 2 0020 1fa0 20ca6200 55555555 00 80000000 80000000 80000000 80000000 80000000 80000000 40000000 3fa78d36 80000000 00000000 00000000 00000000 80000000 00000000 00000000 00000000 80000000 00000000 00000000 00000000 00000000 00000000 00000000 3f800000
p 0018 0 00000003 3f800000 1f80 7f7fffff 00000000 00000000 00000000 00000000 00000000 : 1 2 0021 1fa9 20ca6200 55555555 00 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 40000000 3fa78d36 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 00000000 00000000 00000000 3f800000
p 0019 0 00000004 3f800000 1f80 7f7fffff 00000000 00000000 00000000 00000000 00000000 : 1 2 0020 1fa9 20ca6200 55555555 00 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 40000000 3fa78d36 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 ffc00000 00000000 00000000 00000000 3f800000
p 001a 0 00000003 3f800000 1f80 7fc12345 ff812345 3f800000 00000000 00000000 00000000 : 1 2 0021 1fa1 20ca6200 55555555 00 7fc12345 ffc12345 00000000 7fc12345 ffc12345 00000000 40000000 3fa78d36 7fc12345 ffc12345 7fc12345 7fc12345 ffc12345 7fc12345 7fc12345 ffc12345 00000000 7fc12345 7fc12345 3f800000 00000000 00000000 00000000 3f800000
p 001b 0 00000004 3f800000 1f80 7fc12345 ff812345 3f800000 00000000 00000000 00000000 : 1 2 0021 1fa1 20ca6200 55555555 00 7fc12345 ffc12345 5e21e89a 7fc12345 ffc12345 7cccccca 40000000 3fa78d36 7fc12345 ffc12345 7fc12345 7fc12345 ffc12345 7fc12345 7fc12345 ffc12345 7cccccca 7fc12345 7fc12345 fd4cccca 00000000 00000000 00000000 3f800000
p 001c 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 00000000 3f800000 00000000 : 1 0 0020 1f80 3f7ff800 55555555 00 cccccccc cccccccc cccccccc 00000000 3f800000 00000000 40000000 3fa78d36 00000000 bf7ff800 00000000 43d863b8 3f800000 00000000 80000000 43ed8b41 00000000 00000000 3f7ff800 4161c301 00000000 00000000 00000000 3f800000
p 001d 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 3f800000 00000000 00000000 : 1 0 0020 1f80 3f7ff800 55555555 00 cccccccc cccccccc cccccccc 3f800000 00000000 00000000 40000000 3fa78d36 3f800000 00000000 00000000 43d763b8 00000000 3f7ff800 00000000 43ee8b41 00000000 00000000 3f7ff800 4161c301 00000000 00000000 00000000 3f800000
p 001e 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 00000000 00000000 3f800000 : 1 0 0020 1f80 20ca6200 55555555 00 cccccccc cccccccc cccccccc 00000000 00000000 3f800000 40000000 3fa78d36 00000000 00000000 00000000 43d863b8 00000000 00000000 00000000 43ee8b41 3f800000 00000000 00000000 4141c301 00000000 00000000 00000000 3f800000
p 001f 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 00000000 00000000 bf800000 : 1 0 0020 1f80 20ca6200 55555555 00 cccccccc cccccccc cccccccc 00000000 00000000 bf800000 40000000 3fa78d36 00000000 80000000 00000000 43d863b8 00000000 00000000 00000000 43ee8b41 bf800000 00000000 00000000 4180e180 00000000 00000000 00000000 3f800000
p 0020 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 00000000 00000000 00000000 : 1 0 0020 1f80 20ca6200 55555555 00 cccccccc cccccccc cccccccc 00000000 00000000 00000000 40000000 3fa78d36 00000000 00000000 00000000 43d863b8 00000000 00000000 00000000 43ee8b41 00000000 00000000 00000000 4161c301 00000000 00000000 00000000 3f800000
p 0021 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 80000000 00000000 3f800000 : 1 0 0020 1f80 20ca6200 55555555 00 cccccccc cccccccc cccccccc 80000000 00000000 3f800000 40000000 3fa78d36 80000000 00000000 00000000 43d863b8 00000000 80000000 00000000 43ee8b41 3f800000 00000000 00000000 4141c301 00000000 00000000 00000000 3f800000
p 0022 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 00000000 7f7fffff 3f800000 : 1 0 4029 1fa9 ffc00000 55555555 00 cccccccc cccccccc cccccccc 00000000 7f7fffff 3f800000 40000000 3fa78d36 00000000 3f800000 00000000 43d863b8 7f7fffff 00000000 3f800000 ff800000 3f800000 00000000 ff7fffff 4141c301 00000000 00000000 00000000 3f800000
p 0023 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 7f7fffff 00000000 3f800000 : 1 0 4029 1fa9 ffc00000 55555555 00 cccccccc cccccccc cccccccc 7f7fffff 00000000 3f800000 40000000 3fa78d36 7f7fffff 00000000 bf800000 ff800000 00000000 3f800000 00000000 43ee8b41 3f800000 00000000 7f7fffff 4141c301 00000000 00000000 00000000 3f800000
p 0024 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 7f7fffff 3f800000 00000000 : 1 0 4229 1fa9 ffc00000 55555555 00 cccccccc cccccccc cccccccc 7f7fffff 3f800000 00000000 40000000 3fa78d36 7f7fffff bf800000 00000000 ff800000 3f800000 7f7fffff 80000000 43ed8b41 00000000 00000000 7f800000 4161c301 00000000 00000000 00000000 3f800000
p 0025 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 7f7fffff 3f800000 80000000 : 1 0 4229 1fa9 ffc00000 55555555 00 cccccccc cccccccc cccccccc 7f7fffff 3f800000 80000000 40000000 3fa78d36 7f7fffff bf800000 00000000 ff800000 3f800000 7f7fffff 00000000 43ed8b41 80000000 00000000 7f800000 4161c301 00000000 00000000 00000000 3f800000
p 0026 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 7f7fffff 3f800000 3f800000 : 1 0 0029 1fa9 ffc00000 55555555 58 cccccccc cccccccc cccccccc 7f7fffff 3f800000 3f800000 40000000 3fa78d36 7f7fffff 80000000 00000000 ff800000 3f800000 00000000 80000000 43ed8b41 3f800000 00000000 00000000 4141c301 00000000 00000000 00000000 3f800000
p 0027 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 7fc12345 3f800000 00000000 : 1 0 0020 1f81 20ca6200 55555555 00 cccccccc cccccccc cccccccc 7fc12345 3f800000 00000000 40000000 3fa78d36 7fc12345 de21e800 7fc12345 7fc12345 3f800000 7fc12345 7fc12345 43ed8b41 00000000 7fc12345 7fc12345 4161c301 00000000 00000000 00000000 3f800000
p 0028 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 3f800000 ff812345 3f800000 : 1 0 0021 1f81 20ca6200 55555555 00 cccccccc cccccccc cccccccc 3f800000 ffc12345 3f800000 40000000 3fa78d36 3f800000 ffc12345 ffc12345 43d763b8 ffc12345 5e21e800 ffc12345 ffc12345 3f800000 ffc12345 ffc12345 4141c301 00000000 00000000 00000000 3f800000
p 0029 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 3f800000 7f800000 00000000 : 1 0 0021 1f81 20ca6200 55555555 00 cccccccc cccccccc cccccccc 3f800000 7f800000 00000000 40000000 3fa78d36 3f800000 ff800000 ffc00000 43d763b8 7f800000 5e21e800 ffc00000 ff800000 00000000 ffc00000 7f800000 4161c301 00000000 00000000 00000000 3f800000
p 002a 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 7f800000 3f800000 00000000 : 1 0 0021 1f81 20ca6200 55555555 00 cccccccc cccccccc cccccccc 7f800000 3f800000 00000000 40000000 3fa78d36 7f800000 de21e800 ffc00000 ff800000 3f800000 7f800000 ffc00000 43ed8b41 00000000 ffc00000 7f800000 4161c301 00000000 00000000 00000000 3f800000
p 002b 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 7f800000 3f800000 7fc12345 : 1 0 0021 1f81 20ca6200 55555555 00 cccccccc cccccccc cccccccc 7f800000 3f800000 7fc12345 40000000 3fa78d36 7f800000 7fc12345 7fc12345 ff800000 3f800000 7fc12345 7fc12345 43ed8b41 7fc12345 ffc00000 7fc12345 7fc12345 00000000 00000000 00000000 3f800000
p 002c 1 00000004 3f800000 1f80 43d863b8 43ee8b41 4161c301 3f800000 bf800000 ff812345 : 1 0 0021 1f81 20ca6200 55555555 00 cccccccc cccccccc cccccccc 3f800000 bf800000 ffc12345 40000000 3fa78d36 3f800000 ffc12345 ffc12345 43d763b8 bf800000 ffc12345 ffc12345 43ef8b41 ffc12345 80000000 ffc12345 ffc12345 00000000 00000000 00000000 3f800000
p 002d 1 00000004 43af0000 1f80 43d863b8 43ee8b41 4161c301 3f7f699b bd8aaa98 00000000 : 0 0 0000 1f80 facebeef 55555555 00 cccccccc cccccccc cccccccc 3f7f699b bd8aaa98 00000000
p 002e 0 00000003 43af0000 1f80 43d8e97a 443d8d53 3fafa501 43d863b8 43ee8b41 4161c301 : 0 2 0020 1fa0 facebeef 55555555 00 3b735c14 3f7fbc61 bd39672c 3b735c14 3f7fbc61 bd39672c
p 002f 0 00000004 3e800000 9f85 43d8e97a 443d8d53 3fafa501 43d863b8 43ee8b41 4161c301 : 1 2 0020 9fa5 3f7fb999 55555555 00 3b735c14 3f7fbc61 bd39672c 3b735c14 3f7fbc61 bd39672c 3f400000 3f597ee0 3b735c14 bf7ffc50 39306bae 43d8e91f 3f7fbc61 3b7398eb 3d396480 443d5d60 bd39672c 00000000 3f7fb99a 3fb3fd6c 00000000 00000000 00000000 3f800000
p 0030 1 00000004 43aee000 1f80 43d863b8 43ee8b41 4161c301 3f7f699b bd8aaa98 00000000 : 1 0 0020 1fa0 3f7fffff 55555555 00 cccccccc cccccccc cccccccc 3f7f699b bd8aaa98 00000000 43af2000 4072c6f2 3f7f699b 3d8aaa98 00000000 42a6aa68 bd8aaa98 3f7f699b 00000000 43fa66bf 00000000 80000000 3f7fffff 4161c301 00000000 00000000 00000000 3f800000";
        let mut dispatch = [0; 197];
        dispatch[0x30 / 4] = 0x1001_d6f0;
        dispatch[0x34 / 4] = 0x1001_d7b0;
        dispatch[0x98 / 4] = 0x1001_df50;
        let mut axis_x = [0; 3];
        let mut axis_y = [0; 3];
        init_axis_x_44eb0(&mut axis_x);
        init_axis_y_44ed0(&mut axis_y);
        for line in vectors.lines() {
            let words: Vec<u32> = line
                .split_whitespace()
                .skip(1)
                .filter(|&word| word != ":")
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect();
            let index = words[0];
            let source: [u32; 3] = words[8..11].try_into().unwrap();
            let mut matrix = [0xcccc_cccc; 16];
            for (i, word) in [1, 5, 9].into_iter().zip(source) {
                matrix[i] = word;
            }
            let input = PoseInput {
                source: if words[1] == 1 {
                    PoseSource::Same(matrix)
                } else {
                    PoseSource::Other {
                        origin: source,
                        kind: words[2],
                    }
                },
                center: words[5..8].try_into().unwrap(),
                radius: words[3],
                inverse: 0x4000_0000,
                axis_x,
                axis_y,
            };
            let mut stack = X87Stack::EMPTY;
            let mut mxcsr = words[4];
            let mut cell = 0xface_beef;
            let mut errno = 0x5555_5555;
            let result = pose_412a0(
                &mut stack,
                &mut errno,
                &mut mxcsr,
                &mut cell,
                &dispatch,
                input,
                || Some([0x3f00_0000, 0x442f_0000]),
            )
            .unwrap();
            if words[11] == 1 {
                let pose = result.unwrap();
                assert_eq!(pose.forward, words[21..24], "vector {index:#x} forward");
                assert_eq!(pose.distance, words[24], "vector {index:#x} distance");
                assert_eq!(pose.fov, words[25], "vector {index:#x} fov");
                assert_eq!(pose.matrix, words[26..42], "vector {index:#x} matrix");
            } else {
                assert_eq!(result, None, "vector {index:#x} rejected");
            }
            assert_eq!(u32::from(stack.status), words[13], "vector {index:#x} SW");
            assert_eq!(mxcsr, words[14], "vector {index:#x} MXCSR");
            assert_eq!(cell, words[15], "vector {index:#x} cell");
            assert_eq!(errno, words[16], "vector {index:#x} errno");
        }
    }

    #[test]
    fn native_axis_initializers_overwrite_words() {
        for fill in [0, 0x5a5a_5a5a] {
            let mut x = [fill; 3];
            let mut y = [fill; 3];
            init_axis_x_44eb0(&mut x);
            assert_eq!(x, [0x3f80_0000, 0, 0]);
            assert_eq!(y, [fill; 3]);
            init_axis_y_44ed0(&mut y);
            assert_eq!(y, [0, 0x3f80_0000, 0]);
            assert_eq!(x, [0x3f80_0000, 0, 0]);
        }
    }

    #[test]
    fn native_cross_vectors() {
        let vectors = r"cross 9 3f800000 00000000 00000000 00000000 3f800000 00000000 0000 00000000 00000000 3f800000
cross 1 3f800000 00000000 00000000 00000000 3f800000 00000000 0000 00000000 00000000 3f800000
cross 5 3f800000 00000000 00000000 00000000 3f800000 00000000 0000 00000000 00000000 3f800000
cross 2 3f800000 00000000 00000000 00000000 3f800000 00000000 0000 00000000 00000000 3f800000
cross 6 3f800000 00000000 00000000 00000000 3f800000 00000000 0000 00000000 00000000 3f800000
cross 9 00000000 3f800000 00000000 3f800000 00000000 00000000 0000 00000000 00000000 bf800000
cross 9 3f800000 bf800000 3f800000 bf800000 3f800000 bf800000 0000 00000000 00000000 00000000
cross 1 80000000 80000000 00000000 00000000 3f800000 80000000 0000 00000000 00000000 00000000
cross 5 00000001 80000001 00000001 00000003 bf800000 3f800000 0022 00000000 80000001 80000001
cross 9 ff812345 7fc34567 3f800000 7fc34567 ff812345 bf800000 0001 7fc34567 7fc34567 7fc34567
cross 9 7f7fffff 7f7fffff 7f7fffff 7f7fffff 7f7fffff 7f7fffff 0020 00000000 00000000 00000000
cross 9 7f7fffff 7f7fffff 7f7fffff 00000000 7f7fffff 7f7fffff 0228 00000000 ff800000 7f800000
cross 2 3f7f699b bd8aaa98 00000000 3d8aaa98 3f7f699b 00000000 0020 80000000 00000000 3f7fffff";
        for line in vectors.lines() {
            let words: Vec<u32> = line
                .split_whitespace()
                .skip(1)
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect();
            let mut stack = X87Stack::EMPTY;
            let mut dst = [0xcccc_cccc; 3];
            let address = std::ptr::from_ref(&dst);
            let result = cross_32160(
                &mut stack,
                &mut dst,
                words[1..4].try_into().unwrap(),
                words[4..7].try_into().unwrap(),
            );
            assert!(std::ptr::eq(result, address));
            assert_eq!(dst, words[8..11], "{line}");
            assert_eq!(u32::from(stack.status), words[7], "{line}");
        }
    }

    #[test]
    fn native_matrix_constructor_vectors() {
        let vectors = r"matrix ff812345 3f800000 00000001 80000000 7f7fffff 7fc34567 00000000 ff800000 00000008 00000009 0000000a 0000000b 0000000c 0000000d 0000000e 0000000f
matrix 00000000 11111111 22222222 33333333 44444444 55555555 66666666 77777777 88888888 99999999 aaaaaaaa bbbbbbbb cccccccc dddddddd eeeeeeee ffffffff";
        for line in vectors.lines() {
            let words: Vec<u32> = line
                .split_whitespace()
                .skip(1)
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect();
            let mut dst = [0xcccc_cccc; 16];
            let address = std::ptr::from_ref(&dst);
            let result = matrix_441b0(&mut dst, words.clone().try_into().unwrap());
            assert!(std::ptr::eq(result, address));
            assert_eq!(dst, words.as_slice());
        }
    }

    #[test]
    fn inverse_sine_native_vectors() {
        let vectors = "\
3f000000 40000000 0000
3eaaaaab 40400000 0020
3f400000 3faaaaab 0020
40000000 3f000000 0000
bf800000 bf800000 0000
00000000 7f800000 0004
80000000 ff800000 0004
00000001 7f800000 022a
7f7fffff 00200000 0030
7f800000 00000000 0000
ff800000 80000000 0000
7fc12345 7fc12345 0000
ff812345 ffc12345 0001
";
        let mut count = 0;
        for row in vectors.lines() {
            let [sine, result, status]: [u32; 3] = row
                .split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let mut stack = X87Stack::EMPTY;
            assert_eq!(init_inverse_sine_41280(&mut stack, sine), result, "{row}");
            assert_eq!(u32::from(stack.status), status, "{row}");
            assert_eq!(stack.tags, 0xffff, "{row}");
            count += 1;
        }
        assert_eq!(count, 13);
    }

    #[test]
    fn sphere_fit_native_vectors() {
        // r, near, far, forward xyz, center xyz, keep, SW, tags, errno,
        // then (when keep = 1) distance, FOV, eye xyz.
        let vectors = "\
425871df 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 42d871df 3fa78d36 440192d4 444e7716 3fafa501
3e800000 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 3f400000 3f597ee0 43d93468 443dab55 3fafa501
437a0000 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000020 0000ffff 55555555 43e10000 3fbc7d6b 444443d2 4481f077 3fafa501
43aee000 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000020 0000ffff 55555555 43af2000 4072c6f2 4430ccf4 44744a21 3fafa501
43af0000 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000000 00000000 0000ffff 55555555
3effffff 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 3f800000 3fa78d35 43d94d62 443db555 3fafa501
3f000000 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 3f800000 3fa78d36 43d94d62 443db555 3fafa501
3f000001 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 3f800001 3fa78d36 43d94d62 443db555 3fafa501
43695554 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 43e95554 3fa78d36 44478460 44833ddd 3fafa501
43695555 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00004020 0000ffff 55555555 43e95555 3fa78d36 44478460 44833ddd 3fafa501
43695556 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00004020 0000ffff 55555555 43e95556 3fa78d36 44478460 44833dde 3fafa501
43aee001 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000000 00000000 0000ffff 55555555
43aedfff 3f000000 442f0000 bf47d065 bf200834 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000020 0000ffff 55555555 43af2001 4072c6cf 4430ccf5 44744a22 3fafa501
40000000 3f000000 442f0000 00000000 00000000 3f800000 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 40800000 3fa78d36 43d8e97a 443d8d53 c0282d80
40000000 3f000000 442f0000 00000000 00000000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 40800000 3fa78d36 43d8e97a 443d8d53 3fafa501
3f800000 3f000000 442f0000 3f6b588e bec2fc40 3dcaef79 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 40000000 3fa78d36 43d7fe21 443dbe12 3f964712
00000000 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000100 0000ffff 55555555 3f000000 00000000 43d8e97a 443d6d53 3fafa501
80000000 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000100 0000ffff 55555555 3f000000 00000000 43d8e97a 443d6d53 3fafa501
00000001 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000122 0000ffff 55555555 3f000000 00000000 43d8e97a 443d6d53 3fafa501
80000001 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000122 0000ffff 55555555 3f000000 00000000 43d8e97a 443d6d53 3fafa501
7f800000 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000000 00000000 0000ffff 55555555
ff800000 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000101 0000ffff 00000021 ff800000 ffc00000 ffc00000 7f800000 ffc00000
7fc12345 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00004501 0000ffff 00000021 7fc12345 7fc12345 7fc12345 7fc12345 7fc12345
ff812345 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00004501 0000ffff 00000021 ffc12345 ffc12345 ffc12345 ffc12345 ffc12345
bf800000 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000101 0000ffff 00000021 bf000000 ffc00000 43d8e97a 443dad53 3fafa501
c0000000 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000121 0000ffff 00000021 bfc00000 ffc00000 43d8e97a 443ded53 3fafa501
bf000000 3f000000 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000105 0000ffff 00000021 00000000 ffc00000 43d8e97a 443d8d53 3fafa501
3f800000 3fa00000 40500000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000120 0000ffff 55555555 40100000 3f936095 43d8e97a 443cfd53 3fafa501
3f800000 3fa00000 40400000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000000 00000000 0000ffff 55555555
3f800000 7fc12345 442f0000 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00000101 0000ffff 00000021 7fc12345 7fc12345 7fc12345 7fc12345 7fc12345
3f800000 3f000000 7fc12345 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00004501 0000ffff 00000021 7fc12345 7fc12345 7fc12345 7fc12345 7fc12345
3f800000 7fc12345 7fc12345 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00004501 0000ffff 00000021 7fc12345 7fc12345 7fc12345 7fc12345 7fc12345
7fc00001 7f812345 ffc00001 00000000 3f800000 00000000 43d8e97a 443d8d53 3fafa501 00000001 00004501 0000ffff 00000021 7fc00001 7fc00001 7fc00001 7fc00001 7fc00001
3f800000 3f800000 40400000 00000000 80000000 bf800000 43d8e97a 443d8d53 3fafa501 00000001 00004020 0000ffff 55555555 40000000 3fa78d36 43d8e97a 443d8d53 4057d280
437a0000 3f000000 442f0000 7f7fffff 7f7fffff 7f7fffff 7f7fffff 7f7fffff 7f7fffff 00000001 00000028 0000ffff 55555555 43e10000 3fbc7d6b ff800000 ff800000 ff800000
437a0000 3f000000 442f0000 7f7fffff 7f7fffff 7f7fffff 7f800000 ff800000 7f800000 00000001 00000029 0000ffff 55555555 43e10000 3fbc7d6b 7f800000 ff800000 ffc00000
425871df 3f000000 442f0000 00000001 80000001 00000001 00000002 00000003 00000004 00000001 00000132 0000ffff 55555555 42d871df 3fa78d36 8000006a 0000006f 80000068
00000001 00000000 442f0000 3e000000 bf000000 3d800000 00000000 00000000 00000000 00000001 00000132 0000ffff 55555555 00000002 3fa78d36 80000000 00000001 00000000
00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000001 00004020 0000ffff 55555555 00000000 3fa78d36 00000000 00000000 00000000
3f800000 7fc11111 40500000 3f800000 00000000 00000000 00000000 00000000 00000000 00000001 00000101 0000ffff 00000021 7fc11111 7fc11111 7fc11111 7fc11111 7fc11111
3f800000 7fc11111 3f800000 3f800000 00000000 00000000 00000000 00000000 00000000 00000001 00000005 0000ffff 00000021 00000000 ffc00000 00000000 00000000 00000000
40000000 c0000000 40000000 00000000 3f800000 00000000 3f800000 3f800000 3f800000 00000001 00000005 0000ffff 00000021 00000000 ffc00000 3f800000 3f800000 3f800000
3f800000 3f800001 40400000 00000000 3f800000 00000000 3f800000 3f800000 3f800000 00000000 00000000 0000ffff 55555555
7f7fffff ff7fffff 7f7fffff 00000001 00000000 00000001 00000000 00000000 00000000 00000001 00000027 0000ffff 00000021 00000000 ffc00000 00000000 00000000 00000000
3f800000 3f000000 442f0000 7f800000 ff800000 7fc02345 3f800000 3f800000 3f800000 00000001 00000120 0000ffff 55555555 40000000 3fa78d36 ff800000 7f800000 7fc02345
3f800000 3f000000 442f0000 00000000 80000000 3f800000 80000000 80000000 3fcccccd 00000001 00000120 0000ffff 55555555 40000000 3fa78d36 80000000 00000000 becccccc
3f800000 3f000000 442f0000 7fc01234 ff800001 7f80e23f 7fc05678 80000001 7fc05678 00000001 00000123 0000ffff 55555555 40000000 3fa78d36 7fc05678 ffc00001 7fc0e23f
bff00000 3f900000 3e000000 3f800000 3f800000 3f800000 00000001 00000002 00000003 00000001 00000123 0000ffff 00000021 bf400000 ffc00000 3f400000 3f400000 3f400000
42fffe00 42fffe08 43bffe80 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 0000ffff 55555555
";
        let mut sine = 0.0;
        super::super::init_sine(&mut sine);
        let mut startup_stack = X87Stack::EMPTY;
        let inverse = init_inverse_sine_41280(&mut startup_stack, sine.to_bits());
        assert_eq!(inverse, 0x40000000);
        let mut count = 0;
        for row in vectors.lines() {
            let words: Vec<_> = row
                .split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect();
            let expected = match words[9] {
                0 => {
                    assert_eq!(words.len(), 13);
                    None
                }
                1 => {
                    assert_eq!(words.len(), 18);
                    Some((words[13], words[14], words[15..18].try_into().unwrap()))
                }
                _ => unreachable!(),
            };
            let mut stack = X87Stack::EMPTY;
            let mut errno = 0x55555555;
            let result = fit_sphere_412a0(
                &mut stack,
                &mut errno,
                inverse,
                words[0],
                words[1..3].try_into().unwrap(),
                words[3..6].try_into().unwrap(),
                words[6..9].try_into().unwrap(),
            );
            assert_eq!(result, expected, "{row}");
            assert_eq!(u32::from(stack.status), words[10], "{row}");
            assert_eq!(u32::from(stack.tags), words[11], "{row}");
            assert_eq!(errno, words[12], "{row}");
            count += 1;
        }
        assert_eq!(count, 49);
    }
}
