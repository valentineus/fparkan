use fparkan_x87::terrain::{
    buffering_camera::{self, BufferingCamera},
    camera::{self, Camera},
};
use fparkan_x87::X87Stack;

use crate::camera_layer::camera_rect_4efc0;

// Terrain.dll RVA 0x4fa70. Returns the scale in ST(0), with EAX, ECX, EDX
// and the intermediate m32 width.
pub fn scale_4fa70(
    stack: &mut X87Stack,
    component_address: u32,
    component: &BufferingCamera,
) -> (u32, u32, u32, u32) {
    assert!(
        component_address != 0 && component[0] == 0x10066344,
        "Terrain.dll RVA 0x4fa7e: unknown camera component"
    );
    let mut report = |_: &mut (), method, _| {
        panic!("Terrain.dll RVA 0x4fe60 (method {method:#x}): Camera component was not properly initialized in CBufferingCamera, TERRAIN.DLL")
    };
    let rect = buffering_camera::rect_4d900(component, &mut (), &mut report);
    let width = rect[2].wrapping_sub(rect[0]);
    stack.fild_m32(width as i32);
    let width_bits = stack.fstp_m32();
    buffering_camera::fov_4d960(component, stack, &mut (), &mut report);
    stack.fdivr_m32(width_bits);
    (
        (width & !255) | (component[0x288 / 4] & 255),
        component_address,
        component[0],
        width_bits,
    )
}

// Terrain.dll RVA 0x2b6b0. Returns EAX, ECX, EDX and projected pixel bits.
pub fn lod_2b6b0(
    stack: &mut X87Stack,
    this: u32,
    owner: &mut Camera,
    component: &BufferingCamera,
    sphere_address: u32,
    sphere: [u32; 4],
    kind: u32,
    settings: [u32; 4],
) -> Result<(u32, u32, u32, u32), &'static str> {
    if owner[0] != 0x100665b4 {
        return Err("Terrain.dll RVA 0x2b6bc: unknown camera owner vtable");
    }
    let component_address = owner[0x19c / 4];
    if component_address == 0 {
        return Err("Terrain.dll RVA 0x4efc4: null camera component");
    }
    if component[0] != 0x10066344 {
        return Err("Terrain.dll RVA 0x4efca: unknown camera component vtable");
    }
    let child_rect = buffering_camera::rect_4d900(component, &mut (), &mut |_, method, _| {
        panic!("Terrain.dll RVA 0x4fe60 (method {method:#x}): Camera component was not properly initialized in CBufferingCamera, TERRAIN.DLL")
    }).map(|word| word as i32);
    let mut rect = [0; 4];
    camera_rect_4efc0(|| &child_rect, &mut rect);
    stack.fild_m32(rect[2].wrapping_sub(rect[0]));
    let mut pixels = stack.fstp_m32();

    if owner[1] != 0x10066558 {
        return Err("Terrain.dll RVA 0x4fa2f: unknown matrix provider vtable");
    }
    let index = (camera::matrix(owner)? / 4) as usize;
    let matrix = &owner[index..index + 16];
    stack.fld_m32(matrix[3]);
    stack.fld_m32(matrix[7]);
    let y = stack.fstp_m32();
    stack.fld_m32(matrix[11]);
    let z = stack.fstp_m32();
    stack.fsub_m32(sphere[0]);
    stack.fld_m32(y);
    stack.fsub_m32(sphere[1]);
    stack.fld_m32(z);
    stack.fsub_m32(sphere[2]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fstp_st3();
    stack.fstp_st0();
    stack.fstp_st0();
    stack.fld_m32(sphere[3]);
    stack.fld_st(0);
    stack.fmulp_st(1);
    stack.fld_st(1);
    let (ecx, edx);
    if stack.fcomp_st1() & 0x0100 != 0 {
        stack.fstp_st0();
        stack.fstp_st0();
        ecx = sphere_address;
        edx = pixels;
    } else {
        stack.fld_m32(sphere[3]);
        stack.fxch(2);
        stack.fsub_st0_st(1);
        stack.fsqrt();
        stack.fxch(2);
        stack.fxch(1);
        stack.fxch(2);
        stack.fpatan();
        stack.fxch(1);
        stack.fstp_st0();
        let angle = stack.fstp_m32();
        let (_, scale_ecx, scale_edx, _) = scale_4fa70(stack, component_address, component);
        ecx = scale_ecx;
        edx = scale_edx;
        stack.fmul_m32(angle);
        pixels = stack.fstp_m32();
    }
    if kind == 4 {
        let mut ecx = 0;
        stack.fld_m32(pixels);
        if stack.fcomp_m32(0x40800000) & 0x0100 != 0 {
            ecx = 8;
        } else {
            stack.fld_m32(pixels);
            if stack.fcomp_m32(0x428c0000) & 0x0100 != 0 {
                stack.fld_m32(pixels);
                stack.fmul_m32(settings[1]);
                if stack.fcom_m32(0x41000000) & 0x0100 != 0 {
                    stack.fstp_st0();
                    ecx = 3;
                } else if stack.fcom_m32(0x41f00000) & 0x0100 != 0 {
                    stack.fstp_st0();
                    ecx = 2;
                } else if stack.fcomp_m32(0x428c0000) & 0x0100 != 0 {
                    ecx = 1;
                }
            }
        }
        let eax = if ecx >= settings[0] { ecx } else { settings[0] };
        Ok((eax, ecx, this, pixels))
    } else if kind == 3 {
        let mut ecx = 1;
        stack.fld_m32(pixels);
        if stack.fcomp_m32(0x41200000) & 0x0100 != 0 {
            ecx = 8;
        } else {
            stack.fld_m32(pixels);
            if stack.fcomp_m32(0x42f00000) & 0x0100 != 0 {
                stack.fld_m32(pixels);
                stack.fmul_m32(settings[3]);
                if stack.fcom_m32(0x42200000) & 0x0100 != 0 {
                    stack.fstp_st0();
                    ecx = 3;
                } else if stack.fcom_m32(0x42a00000) & 0x0100 != 0 {
                    stack.fstp_st0();
                    ecx = 2;
                } else if stack.fcomp_m32(0x42f00000) & 0x0100 != 0 {
                    ecx = 1;
                }
            }
        }
        let eax = if ecx >= settings[2] { ecx } else { settings[2] };
        Ok((eax, ecx, this, pixels))
    } else {
        Ok((this, ecx, edx, pixels))
    }
}

#[cfg(test)]
mod tests;
