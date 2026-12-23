//! Ngi32.dll renderer SetView (vtable RVA 0x315e0 slot +0x64, RVA 0x7170)
//! and the camera basis 0x9500 it calls.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The renderer object is a [`Renderer`] whose address is `this`; its word
//! +0x840 points to the 16-float camera basis inside the object. The view
//! descriptor is the 0x64-byte record get_camera 0x73f0 writes; its word
//! +0x14 is the address of an optional 16-float camera matrix, read from
//! [`Heap`]. IDirect3DDevice7 SetViewport and SetTransform go through
//! [`CtorCom`] with the original arguments in the original order. Every x87
//! instruction runs on the caller's [`X87Stack`].

use super::construct::{byte, set_byte, CtorCom, CtorData, MATRIX_DIFFERS, MATRIX_DIFFERS_SSE};
use super::create::RENDERER_BYTES;
use super::driver::Heap;
use super::fast::matrix_differs_1dff0;
use super::render::{Globals, Renderer};
use super::{projection_matrix, view_matrix};
use crate::X87Stack;

// FNSTSW AX; TEST AH, 0x44; JNP: C3 and C2 have odd parity, the compare
// found the operands equal (an unordered compare sets both).
fn jnp(ax: u16) -> bool {
    ((ax >> 8) as u8 & 0x44).count_ones() & 1 != 0
}

// [this + 0x840] as the word index of the camera basis in the object. The
// constructor points it at this + 0x850 rounded down to 16; the port keeps
// the basis inside the object and stops with `rva` otherwise.
fn basis_index(renderer: &Renderer, this: u32, rva: u32) -> usize {
    let offset = renderer[0x840 / 4].wrapping_sub(this);
    if !offset.is_multiple_of(4) || offset > RENDERER_BYTES - 0x40 {
        panic!("Ngi32.dll RVA {rva:#x}: camera basis at +0x840 is not a matrix of the object");
    }
    (offset / 4) as usize
}

// Ngi32.dll RVA 0x7170, __fastcall (ECX this, EDX flags, one stack word:
// the view descriptor), RET 4. Flag 8: the viewport and depth range
// (SetViewport when they change or flag 0x10000000 is set); 1: near, far
// and field of view with the perspective byte +0x118 = 1; 0x10: the
// projection window with +0x118 = 0. A new viewport size, a copy for flag
// 1 or 0x10, or flag 0x10000000 rebuilds the projection 0x7030
// (SetTransform PROJECTION). 2: the camera matrix at descriptor +0x14
// (SetTransform VIEW when it differs); 4: the camera basis 0x9500. Flag
// 0x10000000 also forces the copy of flag 1 and enables the matrix step.
// Returns the machine value in EAX, including status and intermediate
// register values on paths that do not issue SetTransform.
#[allow(clippy::too_many_arguments)]
pub fn set_view_7170(
    x87: &mut X87Stack,
    renderer: &mut Renderer,
    globals: &mut Globals,
    data: &CtorData,
    heap: &Heap,
    com: &mut impl CtorCom,
    this: u32,
    mxcsr: &mut u32,
    flags: u32,
    desc: &[u32; 25],
) -> u32 {
    // [ESP + 0x13]: SHR EDX, 0x1c; AND DL, 1.
    let mut changed = (flags >> 28) & 1 != 0;
    // ECX: [0x3a488] as loaded at 0x7216 or 0x7248.
    let device;
    if flags & 8 != 0 {
        let left = renderer[0x18 / 4];
        let width = desc[0x44 / 4];
        let unchanged = if width == renderer[0x20 / 4].wrapping_sub(left)
            && desc[0x48 / 4] == renderer[0x24 / 4].wrapping_sub(renderer[0x1c / 4])
        {
            let top = renderer[0x1c / 4];
            !changed
                && desc[0x3c / 4] == left
                && desc[0x40 / 4] == top
                && {
                    x87.fld_m32(desc[0x4c / 4]);
                    jnp(x87.fcomp_m32(renderer[0x30 / 4]))
                }
                && {
                    x87.fld_m32(desc[0x50 / 4]);
                    jnp(x87.fcomp_m32(renderer[0x34 / 4]))
                }
        } else {
            changed = true;
            false
        };
        if unchanged {
            device = globals.device;
        } else {
            // 0x71e7
            let top = desc[0x40 / 4];
            x87.fld_m32(desc[0x4c / 4]);
            let left = desc[0x3c / 4];
            renderer[0x30 / 4] = x87.fst_m32();
            let mut bottom = desc[0x48 / 4];
            x87.fld_m32(desc[0x50 / 4]);
            bottom = bottom.wrapping_add(top);
            renderer[0x34 / 4] = x87.fst_m32();
            let mut right = width.wrapping_add(left);
            x87.fxch(1);
            renderer[0x24 / 4] = bottom;
            let min_z = x87.fstp_m32();
            let height = bottom.wrapping_sub(top);
            renderer[0x1c / 4] = top;
            let max_z = x87.fstp_m32();
            let loaded = globals.device;
            renderer[0x20 / 4] = right;
            right = right.wrapping_sub(left);
            renderer[0x18 / 4] = left;
            // D3DVIEWPORT7 {dwX, dwY, dwWidth, dwHeight, dvMinZ, dvMaxZ}
            let viewport = [left, top, right, height, min_z, max_z];
            if loaded != 0 {
                let hr = com.device_set_viewport(loaded, &viewport);
                globals.hresult = hr;
                device = globals.device;
            } else {
                device = loaded;
            }
        }
    } else {
        device = globals.device;
    }

    // 0x724e
    if flags & 0x1000_0001 != 0 {
        let same = {
            x87.fld_m32(renderer[0x3c / 4]);
            jnp(x87.fcomp_m32(desc[0x08 / 4]))
        } && {
            x87.fld_m32(renderer[0x38 / 4]);
            jnp(x87.fcomp_m32(desc[1]))
        } && {
            x87.fld_m32(renderer[0x54 / 4]);
            jnp(x87.fcomp_m32(desc[0x0c / 4]))
        } && flags & 0x1000_0000 == 0;
        if !same {
            renderer[0x3c / 4] = desc[0x08 / 4];
            changed = true;
            renderer[0x38 / 4] = desc[1];
            renderer[0x54 / 4] = desc[0x0c / 4];
            set_byte(renderer, 0x118, 1);
        }
    }

    // 0x72ab
    let mut eax = flags & 0x10;
    let mut project = changed;
    if eax != 0 {
        let same = [
            (0x40, 0x54),
            (0x44, 0x58),
            (0x48, 0x5c),
            (0x4c, 0x60),
            (0x50, 0x0c),
            (0x3c, 0x08),
            (0x38, 0x04),
        ]
        .into_iter()
        .all(|(r, d)| {
            x87.fld_m32(renderer[r / 4]);
            let ax = x87.fcomp_m32(desc[d / 4]);
            eax = u32::from(ax);
            jnp(ax)
        });
        if !same {
            renderer[0x40 / 4] = desc[0x54 / 4];
            renderer[0x44 / 4] = desc[0x58 / 4];
            renderer[0x48 / 4] = desc[0x5c / 4];
            renderer[0x4c / 4] = desc[0x60 / 4];
            renderer[0x50 / 4] = desc[0x0c / 4];
            eax = desc[0x08 / 4];
            renderer[0x3c / 4] = eax;
            renderer[0x38 / 4] = desc[1];
            set_byte(renderer, 0x118, 0);
            // JMP 0x734c past the TEST DL, DL.
            project = true;
        }
    }
    if project && device != 0 {
        // CALL 0x7030 (thiscall this, &local)
        let viewport = [
            renderer[0x18 / 4] as i32,
            renderer[0x1c / 4] as i32,
            renderer[0x20 / 4] as i32,
            renderer[0x24 / 4] as i32,
        ];
        let params: [f32; 8] = std::array::from_fn(|k| f32::from_bits(renderer[0x38 / 4 + k]));
        let mut inverse_far = f32::from_bits(renderer[0x58 / 4]);
        let mut projection = [0.0_f32; 16];
        projection_matrix(
            x87,
            viewport,
            &params,
            byte(renderer, 0x118),
            &mut inverse_far,
            &mut projection,
        );
        renderer[0x58 / 4] = inverse_far.to_bits();
        // MOV EAX, [0x3a488]; MOV ECX, [EAX]: 0x7030 does not touch it.
        eax = com.device_set_transform(globals.device, 3, &projection.map(f32::to_bits));
        globals.hresult = eax;
    }

    // 0x7373
    let source = desc[0x14 / 4];
    if flags & 0x1000_0002 != 0 && source != 0 {
        let basis = basis_index(renderer, this, 0x738c);
        if data.dispatch[MATRIX_DIFFERS] != MATRIX_DIFFERS_SSE {
            panic!(
                "Ngi32.dll RVA 0x738c: FastProc {:#x} at .data 0x3a110 is not ported",
                data.dispatch[MATRIX_DIFFERS]
            );
        }
        // CALL [0x3a110] (fastcall ECX [this + 0x840], EDX source): the
        // object's bytes with the source matrix after them. Every path of
        // 0x1dff0 that returns, or the REP MOVSD after it, reads all of the
        // source, so its words are read here first (0x1dff6 is the first read).
        let matrix: [u32; 16] =
            std::array::from_fn(|k| heap.word(source.wrapping_add(4 * k as u32), 0x1dff6));
        let mut memory: Vec<u8> = renderer.iter().flat_map(|w| w.to_le_bytes()).collect();
        memory.extend(matrix.iter().flat_map(|w| w.to_le_bytes()));
        eax = matrix_differs_1dff0(&mut memory, (basis * 4) as u32, RENDERER_BYTES, mxcsr);
        if eax != 0 {
            // REP MOVSD of 16 dwords to [this + 0x840].
            renderer[basis..basis + 16].copy_from_slice(&matrix);
            let camera: [f32; 16] = std::array::from_fn(|k| f32::from_bits(renderer[basis + k]));
            let mut view = [0.0_f32; 16];
            // CALL 0x9450 (thiscall this, &local)
            view_matrix(x87, &camera, &mut view);
            eax = globals.device;
            if eax != 0 {
                eax = com.device_set_transform(eax, 2, &view.map(f32::to_bits));
                globals.hresult = eax;
            }
        }
    }

    // 0x73ca
    if flags & 4 != 0 {
        let at =
            |offset: usize| -> [u32; 3] { desc[offset / 4..offset / 4 + 3].try_into().unwrap() };
        eax = camera_basis_9500(
            x87,
            renderer,
            globals,
            com,
            this,
            &at(0x18),
            &at(0x24),
            &at(0x30),
        );
    }
    eax
}

// Ngi32.dll RVA 0x9500, __thiscall (ECX this; a, b, c: three floats
// each), RET 0xc. Stores the camera basis at [this + 0x840]: `a` in column
// 3, `b` in row 0, b x c in row 1, `c` in row 2 and (0, 0, 0, 1) in row 3;
// then SetTransform(VIEW) of its view matrix 0x9450. Returns EAX: the
// HRESULT, or 0 without a device.
#[allow(clippy::too_many_arguments)]
pub fn camera_basis_9500(
    x87: &mut X87Stack,
    renderer: &mut Renderer,
    globals: &mut Globals,
    com: &mut impl CtorCom,
    this: u32,
    a: &[u32; 3],
    b: &[u32; 3],
    c: &[u32; 3],
) -> u32 {
    let m = basis_index(renderer, this, 0x9510);
    renderer[m + 3] = a[0];
    renderer[m + 7] = a[1];
    renderer[m + 11] = a[2];
    renderer[m] = b[0];
    renderer[m + 1] = b[1];
    renderer[m + 2] = b[2];
    let mut cross = [0_u32; 3];
    x87!(@stack x87;
        "fld dword ptr [{c} + 8]",
        "fmul dword ptr [{b} + 4]",
        "fld dword ptr [{c} + 4]",
        "fmul dword ptr [{b} + 8]",
        "fsubp st(1), st(0)",
        "fstp dword ptr [{m}]",
        "fld dword ptr [{b} + 8]",
        "fmul dword ptr [{c}]",
        "fld dword ptr [{c} + 8]",
        "fmul dword ptr [{b}]",
        "fsubp st(1), st(0)",
        "fstp dword ptr [{m} + 4]",
        "fld dword ptr [{c} + 4]",
        "fmul dword ptr [{b}]",
        "fld dword ptr [{c}]",
        "fmul dword ptr [{b} + 4]",
        "fsubp st(1), st(0)",
        "fstp dword ptr [{m} + 8]";
        b = in(reg) b.as_ptr(), c = in(reg) c.as_ptr(), m = in(reg) cross.as_mut_ptr()
    );
    renderer[m + 4..m + 7].copy_from_slice(&cross);
    renderer[m + 8] = c[0];
    renderer[m + 9] = c[1];
    renderer[m + 10] = c[2];
    renderer[m + 15] = 0x3f80_0000;
    renderer[m + 14] = 0;
    renderer[m + 13] = 0;
    renderer[m + 12] = 0;
    let camera: [f32; 16] = std::array::from_fn(|k| f32::from_bits(renderer[m + k]));
    let mut view = [0.0_f32; 16];
    // CALL 0x9450 (thiscall this, &local)
    view_matrix(x87, &camera, &mut view);
    let device = globals.device;
    if device == 0 {
        return device;
    }
    let hr = com.device_set_transform(device, 2, &view.map(f32::to_bits));
    globals.hresult = hr;
    hr
}
