use super::{error, MeshRayHost};
use crate::{animesh::scene::setter::SceneArithmetic, MshError};
use fparkan_x87::{
    ngi32::{fast::transform_points_1d280, point::transform_direction_240a0},
    vector::projected_cross_m32,
    X87Stack,
};

use super::super::MeshScanTriangleEvent;

// AniMesh.dll RVA 0xc650. Preserve the integer loads and the two m32 spills
// before multiplying by the shared scale.
fn decode_normal(packed: [i16; 3], scale: u32, stack: &mut X87Stack) -> [u32; 3] {
    stack.fild_m32(i32::from(packed[0]));
    stack.fild_m32(i32::from(packed[1]));
    let y = stack.fstp_m32();
    stack.fild_m32(i32::from(packed[2]));
    let z = stack.fstp_m32();
    stack.fld_m32(scale);
    stack.fmul_st0_st1();
    let x = stack.fstp_m32();
    stack.fstp_st0();
    stack.fld_m32(y);
    stack.fmul_m32(scale);
    let y = stack.fstp_m32();
    stack.fld_m32(z);
    stack.fmul_m32(scale);
    let z = stack.fstp_m32();
    [x, y, z]
}

// AniMesh.dll RVA 0xc020. The ray visitor passes disjoint normal buffers.
fn transform_normal_c020(
    matrix: &[u32; 12],
    source: [u32; 3],
    procedure: u32,
    stack: &mut X87Stack,
) -> Result<[u32; 3], MshError> {
    let mut normal = source;
    if procedure != 0x240a0 {
        return Err(error(0xc043, "unsupported Ngi32 FastProc +0x1c"));
    }
    transform_direction_240a0(matrix, &mut normal, stack);
    Ok(normal)
}

// AniMesh.dll RVA 0x15ca0. Only AL is consumed by the scanner.
pub(super) fn triangle_15ca0(
    host: &impl MeshRayHost,
    event: MeshScanTriangleEvent,
    origin: [u32; 3],
    mode: u32,
    hit: &mut [u32; 9],
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<bool, MshError> {
    let node = host.node(event.batch.node.ordinal)?;
    let indices = event.indices(node.model)?;
    let mut vertices = [[0; 3]; 3];
    for (vertex, index) in vertices.iter_mut().zip(indices) {
        let index = event.batch.base_vertex.wrapping_add(u32::from(index));
        let position = node
            .model
            .positions
            .get(index as usize)
            .ok_or_else(|| error(0x15cc7, "vertex position"))?;
        *vertex = position.map(f32::to_bits);
    }
    let world = node
        .world
        .ok_or_else(|| error(0x15d26, "node world matrix"))?;
    let dispatch = host.ray_dispatch();
    if dispatch[0] != 0x1d280 {
        return Err(error(0x15d2e, "unsupported Ngi32 FastProc +0x78"));
    }
    transform_points_1d280(
        world[..12].try_into().unwrap(),
        &mut vertices,
        arithmetic.mxcsr,
    );

    let packed = node
        .model
        .triangle_descriptors
        .as_ref()
        .and_then(|d| d.get(event.descriptor as usize))
        .ok_or_else(|| error(0x15d3c, "type-7 normal"))?
        .normal;
    let local = decode_normal(packed, host.normal_scale(), arithmetic.stack);
    let normal = transform_normal_c020(
        world[..12].try_into().unwrap(),
        local,
        dispatch[1],
        arithmetic.stack,
    )?;

    let axis = (mode & !0xc) as usize;
    if axis >= 3 {
        return Err(error(0x15d70, "triangle axis table entry"));
    }
    arithmetic.stack.fld_m32(normal[axis]);
    if arithmetic.stack.fcomp_m32(0) & 0x4000 != 0 {
        return Ok(false);
    }
    let a = [1, 2, 0][axis];
    let b = [2, 0, 1][axis];
    let projected = [origin[a], origin[b]];
    let mut positive = true;
    let mut negative = true;
    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
        projected_cross_m32(
            [vertices[i][a], vertices[i][b]],
            [vertices[j][a], vertices[j][b]],
            projected,
            arithmetic.stack,
        );
        positive &= arithmetic.stack.fcom_m32(0) & 0x0100 == 0;
        negative &= arithmetic.stack.fcomp_m32(0) & 0x4100 != 0;
        if !positive && !negative {
            return Ok(false);
        }
    }

    let stack = &mut *arithmetic.stack;
    stack.fld_m32(normal[2]);
    stack.fmul_m32(vertices[0][2]);
    stack.fld_m32(normal[1]);
    stack.fmul_m32(vertices[0][1]);
    stack.faddp_st1();
    stack.fld_m32(normal[0]);
    stack.fmul_m32(vertices[0][0]);
    stack.faddp_st1();
    stack.fld_m32(origin[a]);
    stack.fmul_m32(normal[a]);
    stack.fsubp_st1();
    stack.fld_m32(origin[b]);
    stack.fmul_m32(normal[b]);
    stack.fsubp_st1();
    stack.fdiv_m32(normal[axis]);
    let mut position = origin;
    position[axis] = stack.fst_m32();
    stack.fsub_m32(origin[axis]);
    let delta = stack.fstp_m32();
    if mode & 8 != 0 {
        stack.fld_m32(delta);
        if stack.fcomp_m32(0) & 0x4100 == 0 {
            return Ok(false);
        }
    }
    if mode & 4 != 0 {
        stack.fld_m32(delta);
        if stack.fcomp_m32(0) & 0x0100 != 0 {
            return Ok(false);
        }
    }
    stack.fld_m32(delta);
    stack.fmul_m32(delta);
    if stack.fcom_m32(hit[8]) & 0x0100 == 0 {
        stack.fstp_st0();
        return Ok(false);
    }
    let distance = stack.fstp_m32();
    *hit = [
        0,
        event.batch.node.ordinal,
        event.batch.batch,
        event.triangle,
        event.descriptor,
        position[0],
        position[1],
        position[2],
        distance,
    ];
    Ok(true)
}

#[cfg(test)]
#[path = "triangle/tests.rs"]
mod tests;
