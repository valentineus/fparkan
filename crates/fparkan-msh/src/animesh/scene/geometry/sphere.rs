use super::{
    maximum_scale, mesh_corners_f760, source, transform, GeometryHost, SceneArithmetic,
    FILTERED_OPTIONS,
};
use crate::MshError;
use fparkan_x87::control::detachment::matrix_column_d500;

/// The native return can contain a data word or the address of the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometrySphereEax {
    /// Raw bits left in EAX.
    Word(u32),
    /// EAX points to the supplied output buffer.
    Output,
}

/// AniMesh.dll RVA 0xf3b0. Returns the native EAX word where it is data.
///
/// # Errors
/// Returns an error for missing live backing or a failed virtual call.
pub fn mesh_sphere_f3b0(
    host: &mut impl GeometryHost,
    descriptor: [u32; 2],
    selector: u32,
    options: [u32; 4],
    output: &mut [u32; 4],
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<GeometrySphereEax, MshError> {
    if options[3] != 1 {
        if descriptor[1] == 0 {
            let matrix = host.scene_matrix(selector, arithmetic)?;
            let mut sphere = host.root_sphere(options == FILTERED_OPTIONS)?;
            let mut point = [[sphere[0], sphere[1], sphere[2]]];
            transform(&matrix, &mut point, arithmetic.stack);
            sphere[..3].copy_from_slice(&point[0]);
            *output = sphere;
            return Ok(GeometrySphereEax::Word(output[3]));
        }
        let mut corners = [[0; 3]; 8];
        mesh_corners_f760(
            host,
            descriptor,
            selector,
            options,
            &mut corners,
            arithmetic,
        )?;
        let stack = &mut *arithmetic.stack;
        stack.fld_m32(corners[7][0]);
        stack.fadd_m32(corners[0][0]);
        stack.fld_m32(corners[7][1]);
        stack.fadd_m32(corners[0][1]);
        let y_sum = stack.fstp_m32();
        stack.fld_m32(corners[7][2]);
        stack.fadd_m32(corners[0][2]);
        let z_sum = stack.fstp_m32();
        stack.fmul_m32(0x3f00_0000);
        output[0] = stack.fstp_m32();
        stack.fld_m32(y_sum);
        stack.fmul_m32(0x3f00_0000);
        output[1] = stack.fstp_m32();
        stack.fld_m32(z_sum);
        stack.fmul_m32(0x3f00_0000);
        output[2] = stack.fstp_m32();

        stack.fld_m32(output[0]);
        stack.fsub_m32(corners[0][0]);
        stack.fld_m32(output[1]);
        stack.fsub_m32(corners[0][1]);
        stack.fld_m32(output[2]);
        stack.fsub_m32(corners[0][2]);
        stack.fld_st(0);
        stack.fmul_st0_st1();
        stack.fld_st(2);
        stack.fmul_st0_st3();
        stack.faddp_st1();
        stack.fld_st(3);
        stack.fmul_st0_st4();
        stack.faddp_st1();
        stack.fsqrt();
        stack.fstp_st3();
        stack.fstp_st0();
        stack.fstp_st0();
        output[3] = stack.fstp_m32();
        // The native branch leaves the output pointer in EAX.
        return Ok(GeometrySphereEax::Output);
    }
    let (matrix, slot) = source(host, descriptor[1], selector, arithmetic, 0xf3b0)?;
    let Some(slot) = slot else {
        output[..3].copy_from_slice(&matrix_column_d500(arithmetic.stack, &matrix, 3));
        output[3] = 0;
        return Ok(GeometrySphereEax::Word(output[0]));
    };
    let mut sphere = slot.sphere;
    if let Some(scale) = host.scale() {
        for i in 0..3 {
            arithmetic.stack.fld_m32(scale[i]);
            arithmetic.stack.fmul_m32(sphere[i]);
            sphere[i] = arithmetic.stack.fstp_m32();
        }
        maximum_scale(arithmetic.stack, scale);
        arithmetic.stack.fmul_m32(sphere[3]);
        sphere[3] = arithmetic.stack.fstp_m32();
    }
    let mut point = [[sphere[0], sphere[1], sphere[2]]];
    transform(&matrix, &mut point, arithmetic.stack);
    sphere[..3].copy_from_slice(&point[0]);
    *output = sphere;
    Ok(GeometrySphereEax::Word(output[3]))
}
