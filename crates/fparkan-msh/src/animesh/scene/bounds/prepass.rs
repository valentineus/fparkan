//! AniMesh.dll mesh bounding-volume prepass.

use crate::animesh::scene::setter::SceneArithmetic;
use crate::MshError;
use fparkan_x87::{
    animesh::bounds::{expand_corners_0c3b0, length_squared_0aef0},
    control::detachment::matrix_column_d500,
    ngi32::point::transform_23fc0,
    X87Stack,
};

const HALF: u32 = 0x3f00_0000;
const ORDER: [usize; 8] = [0, 1, 2, 7, 4, 5, 3, 6];
const HIGH: u32 = 0x7f7f_ffff;
const LOW: u32 = 0xff7f_ffff;
const TEMPLATE: [[u32; 3]; 8] = [
    [HIGH, HIGH, HIGH],
    [LOW, HIGH, HIGH],
    [LOW, LOW, HIGH],
    [HIGH, LOW, HIGH],
    [HIGH, LOW, LOW],
    [HIGH, HIGH, LOW],
    [LOW, HIGH, LOW],
    [LOW, LOW, LOW],
];
const FLAGS: [u32; 4] = [0x0fff, 0, 0, 1];

/// The live bounds fields at mesh offsets +0x54 through +0x14f.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshBounds {
    pub corners: [[u32; 3]; 8],
    pub filtered_corners: [[u32; 3]; 8],
    pub sphere: [u32; 4],
    pub filtered_sphere: [u32; 4],
    /// Two midpoint triples and the radius at +0x134 through +0x14c.
    pub extents: [u32; 7],
    /// Dirty byte at +0x202.
    pub dirty: u8,
}

/// The Res2 part and its optional node ordinal.
#[derive(Clone, Copy, Debug)]
pub struct PartBounds<'a> {
    pub corners: &'a [[u32; 3]; 8],
    pub sphere: [u32; 4],
    pub node: Option<u32>,
}

/// The node's model matrix and optional parent ordinal.
#[derive(Clone, Copy, Debug)]
pub struct NodeBounds<'a> {
    pub model: &'a [u32; 16],
    pub parent: Option<u32>,
}

/// Synchronous calls made by the prepass. Output buffers start with the native
/// initial values. The host can change its live fields during any call.
pub enum BoundsCall<'a> {
    UpdatePose,
    QueryIid17,
    SupportSphere {
        provider: u32,
        mode: u32,
        output: &'a mut [u32; 4],
    },
    SceneState,
    NodeSphere {
        state: u32,
        node: u32,
        selector: u32,
        flags: [u32; 4],
        output: &'a mut [u32; 4],
    },
    NodeCorners {
        state: u32,
        node: u32,
        selector: u32,
        flags: [u32; 4],
        /// The callback must publish all eight corners.
        output: &'a mut Option<[[u32; 3]; 8]>,
    },
}

/// Live mesh and resource fields read by RVA 0x9510.
pub trait MeshBoundsHost {
    fn bounds(&self) -> &MeshBounds;
    fn bounds_mut(&mut self) -> &mut MeshBounds;
    fn scale(&self) -> Option<[u32; 3]>;
    fn part_count(&self) -> u32;
    fn part(&self, index: u32) -> Option<PartBounds<'_>>;
    fn node_count(&self) -> u32;
    fn node(&self, index: u32) -> Option<NodeBounds<'_>>;
    /// The Res1 word addressed by the global node's authored index at +8.
    fn node_flag_word(&self, index: u32) -> Option<u16>;
    /// QueryIid17 returns None on failure and Some(provider) on success.
    /// SceneState returns the virtual call's EAX. Other calls return None.
    fn call(
        &mut self,
        call: BoundsCall<'_>,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError>;
}

fn missing(field: &'static str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x9510: {field}"))
}

fn part_matrix(
    host: &impl MeshBoundsHost,
    ordinal: u32,
    stack: &mut X87Stack,
) -> Result<[u32; 16], MshError> {
    let node = host.node(ordinal).ok_or_else(|| missing("part node"))?;
    let mut model = *node.model;
    if let Some(parent) = node.parent {
        let parent = host.node(parent).ok_or_else(|| missing("parent node"))?;
        let translation = matrix_column_d500(stack, parent.model, 3);
        [model[3], model[7], model[11]] = translation;
    }
    Ok(model)
}

fn transform_points(model: &[u32; 16], points: &mut [[u32; 3]], stack: &mut X87Stack) {
    let mut memory = [0u8; 60];
    for (word, bytes) in model[..12].iter().zip(memory[..48].chunks_exact_mut(4)) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    for point in points {
        for (word, bytes) in point.iter().zip(memory[48..].chunks_exact_mut(4)) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
        transform_23fc0(&mut memory, 0, 48, stack);
        *point = std::array::from_fn(|i| {
            u32::from_le_bytes(memory[48 + i * 4..52 + i * 4].try_into().unwrap())
        });
    }
}

fn part_sphere(
    host: &impl MeshBoundsHost,
    index: u32,
    stack: &mut X87Stack,
) -> Result<[u32; 4], MshError> {
    let part = host.part(index).ok_or_else(|| missing("part"))?;
    let mut sphere = part.sphere;
    if let Some(node) = part.node {
        let model = part_matrix(host, node, stack)?;
        let mut point = [[sphere[0], sphere[1], sphere[2]]];
        transform_points(&model, &mut point, stack);
        sphere[..3].copy_from_slice(&point[0]);
    }
    Ok(sphere)
}

fn part_corners(
    host: &impl MeshBoundsHost,
    index: u32,
    stack: &mut X87Stack,
) -> Result<[[u32; 3]; 8], MshError> {
    let part = host.part(index).ok_or_else(|| missing("part"))?;
    let mut corners = *part.corners;
    if let Some(node) = part.node {
        let model = part_matrix(host, node, stack)?;
        transform_points(&model, &mut corners, stack);
    }
    Ok(corners)
}

fn accumulate(bounds: &mut [u32; 4], sphere: [u32; 4], stack: &mut X87Stack, filtered: bool) {
    let radius = sphere[3];
    let mut products = [0; 3];
    if filtered {
        stack.fld_m32(sphere[0]);
        stack.fmul_m32(radius);
        for i in 1..3 {
            stack.fld_m32(sphere[i]);
            stack.fmul_m32(radius);
            products[i] = stack.fstp_m32();
        }
        stack.fadd_m32(bounds[0]);
        bounds[0] = stack.fstp_m32();
    } else {
        for i in (0..3).rev() {
            stack.fld_m32(sphere[i]);
            stack.fmul_m32(radius);
            products[i] = stack.fstp_m32();
        }
        stack.fld_m32(products[0]);
        stack.fadd_m32(bounds[0]);
        bounds[0] = stack.fstp_m32();
    }
    for i in 1..3 {
        stack.fld_m32(products[i]);
        stack.fadd_m32(bounds[i]);
        bounds[i] = stack.fstp_m32();
    }
    stack.fld_m32(radius);
    stack.fadd_m32(bounds[3]);
    bounds[3] = stack.fstp_m32();
}

fn normalize(bounds: &mut [u32; 4], stack: &mut X87Stack) -> bool {
    stack.fld_m32(bounds[3]);
    if stack.fcomp_m32(0) & 0x4100 != 0 {
        return false;
    }
    stack.fld_m32(bounds[3]);
    for i in 0..3 {
        stack.fld_m32(bounds[i]);
        stack.fdiv_st0_st1();
        bounds[i] = stack.fstp_m32();
    }
    bounds[3] = 0;
    stack.fstp_st0();
    true
}

fn spilled_difference(center: [u32; 4], sphere: [u32; 4], stack: &mut X87Stack) -> [u32; 3] {
    let mut delta = [0; 3];
    for i in (0..3).rev() {
        stack.fld_m32(center[i]);
        stack.fsub_m32(sphere[i]);
        delta[i] = stack.fstp_m32();
    }
    delta
}

fn unspilled_distance(center: [u32; 4], sphere: [u32; 4], stack: &mut X87Stack) {
    for i in 0..3 {
        stack.fld_m32(center[i]);
        stack.fsub_m32(sphere[i]);
    }
    distance_x_suffix(stack);
}

fn distance_x_suffix(stack: &mut X87Stack) {
    stack.fld_st(2);
    stack.fmulp_st(3);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.faddp_st3();
    stack.fld_st(1);
    stack.fmul_st0_st2();
    stack.faddp_st3();
    stack.fxch(2);
    stack.fsqrt();
    stack.fxch(2);
    stack.fstp_st0();
    stack.fstp_st0();
}

fn extend_sphere(
    host: &mut impl MeshBoundsHost,
    sphere: [u32; 4],
    filtered: bool,
    stack: &mut X87Stack,
) {
    let center = if filtered {
        host.bounds().filtered_sphere
    } else {
        host.bounds().sphere
    };
    if filtered {
        unspilled_distance(center, sphere, stack);
    } else {
        let delta = spilled_difference(center, sphere, stack);
        length_squared_0aef0(stack, delta);
        stack.fsqrt();
    }
    stack.fadd_m32(sphere[3]);
    if stack.fcom_m32(center[3]) & 0x4100 == 0 {
        let radius = stack.fstp_m32();
        if filtered {
            host.bounds_mut().filtered_sphere[3] = radius;
        } else {
            host.bounds_mut().sphere[3] = radius;
        }
    } else {
        stack.fstp_st0();
    }
}

fn expand(bounds: &mut [[u32; 3]; 8], corners: [[u32; 3]; 8], stack: &mut X87Stack) {
    for index in ORDER {
        expand_corners_0c3b0(bounds, corners[index], stack);
    }
}

fn midpoint(a: [u32; 3], b: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    stack.fld_m32(a[0]);
    stack.fadd_m32(b[0]);
    stack.fld_m32(a[1]);
    stack.fadd_m32(b[1]);
    let y = stack.fstp_m32();
    stack.fld_m32(a[2]);
    stack.fadd_m32(b[2]);
    let z = stack.fstp_m32();
    stack.fmul_m32(HALF);
    let x = stack.fstp_m32();
    stack.fld_m32(y);
    stack.fmul_m32(HALF);
    let y = stack.fstp_m32();
    stack.fld_m32(z);
    stack.fmul_m32(HALF);
    [x, y, stack.fstp_m32()]
}

fn primary_extents(bounds: &mut MeshBounds, stack: &mut X87Stack) {
    let lo = bounds.corners[0];
    let hi = bounds.corners[7];
    for i in 0..3 {
        stack.fld_m32(hi[i]);
        stack.fsub_m32(lo[i]);
    }
    let z_less_x = stack.fcom_st2() & 0x0100 != 0;
    let axis = if z_less_x {
        stack.fstp_st0();
        stack.fxch(1);
        let x_less_y = stack.fcomp_st1() & 0x0100 != 0;
        stack.fstp_st0();
        if x_less_y {
            1
        } else {
            0
        }
    } else if stack.fcomp_st1() & 0x0100 != 0 {
        stack.fxch(1);
        let x_less_y = stack.fcomp_st1() & 0x0100 != 0;
        stack.fstp_st0();
        if x_less_y {
            1
        } else {
            0
        }
    } else {
        stack.fstp_st0();
        stack.fstp_st0();
        2
    };
    let (first_a, first_b, second_a, second_b) = match axis {
        0 => (1, 7, 4, 0),
        1 => (7, 3, 6, 0),
        _ => (7, 5, 2, 0),
    };
    let mut a = bounds.corners[first_a];
    let mut b = bounds.corners[first_b];
    if axis == 0 {
        // The first X sum loads corner 1 before corner 7. Y and Z load 7 first.
        std::mem::swap(&mut a[1], &mut b[1]);
        std::mem::swap(&mut a[2], &mut b[2]);
    }
    let first = midpoint(a, b, stack);
    let second = midpoint(bounds.corners[second_a], bounds.corners[second_b], stack);
    bounds.extents[..3].copy_from_slice(&first);
    bounds.extents[3..6].copy_from_slice(&second);
    if axis == 1 {
        let mut delta = [0; 3];
        for i in 0..3 {
            stack.fld_m32(first[i]);
            stack.fsub_m32(hi[i]);
            delta[i] = stack.fstp_m32();
        }
        length_squared_0aef0(stack, delta);
        stack.fsqrt();
    } else {
        for i in 0..3 {
            stack.fld_m32(first[i]);
            stack.fsub_m32(hi[i]);
        }
        if axis == 0 {
            distance_x_suffix(stack);
        } else {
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
        }
    }
    // The filtered-sphere reset precedes this store in the original.
}

fn call_state(
    host: &mut impl MeshBoundsHost,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<u32, MshError> {
    host.call(BoundsCall::SceneState, arithmetic)?
        .ok_or_else(|| missing("scene state"))
}

fn included(host: &impl MeshBoundsHost, index: u32) -> Result<bool, MshError> {
    let flags = host
        .node_flag_word(index)
        .ok_or_else(|| missing("node resource flags"))?;
    Ok(flags & 1 == 0)
}

fn node_sphere(
    host: &mut impl MeshBoundsHost,
    index: u32,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<[u32; 4], MshError> {
    let state = call_state(host, arithmetic)?;
    let node = index;
    let mut output = [0; 4];
    host.call(
        BoundsCall::NodeSphere {
            state,
            node,
            selector: 0,
            flags: FLAGS,
            output: &mut output,
        },
        arithmetic,
    )?;
    Ok(output)
}

fn node_corners(
    host: &mut impl MeshBoundsHost,
    index: u32,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<[[u32; 3]; 8], MshError> {
    let state = call_state(host, arithmetic)?;
    let node = index;
    let mut output = None;
    host.call(
        BoundsCall::NodeCorners {
            state,
            node,
            selector: 0,
            flags: FLAGS,
            output: &mut output,
        },
        arithmetic,
    )?;
    output.ok_or_else(|| missing("node corners output"))
}

fn scale_bounds(bounds: &mut MeshBounds, scale: [u32; 3], stack: &mut X87Stack) {
    for corner in &mut bounds.corners {
        stack.fld_m32(scale[0]);
        stack.fmul_m32(corner[0]);
        corner[0] = stack.fstp_m32();
        for i in 1..3 {
            stack.fld_m32(corner[i]);
            stack.fmul_m32(scale[i]);
            corner[i] = stack.fstp_m32();
        }
    }
    stack.fld_m32(scale[0]);
    if stack.fcom_m32(scale[1]) & 0x0100 != 0 {
        stack.fstp_st0();
        stack.fld_m32(scale[1]);
    }
    if stack.fcom_m32(scale[2]) & 0x0100 != 0 {
        stack.fstp_st0();
        stack.fld_m32(scale[2]);
    }
    for (i, factor) in scale.into_iter().enumerate() {
        stack.fld_m32(factor);
        stack.fmul_m32(bounds.sphere[i]);
        bounds.sphere[i] = stack.fstp_m32();
    }
    stack.fld_st(0);
    stack.fmul_m32(bounds.sphere[3]);
    bounds.sphere[3] = stack.fstp_m32();
    for i in 0..6 {
        stack.fld_m32(scale[i % 3]);
        stack.fmul_m32(bounds.extents[i]);
        bounds.extents[i] = stack.fstp_m32();
    }
    stack.fmul_m32(bounds.extents[6]);
    bounds.extents[6] = stack.fstp_m32();
}

/// AniMesh.dll RVA 0x9510. Refreshes pose, then recomputes the bounds when
/// the live dirty byte is set. Virtual calls may change the fields read later.
///
/// # Errors
/// Returns an error for an invalid resource reference or a failed virtual call.
pub fn mesh_bounds_9510(
    host: &mut impl MeshBoundsHost,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<(), MshError> {
    host.call(BoundsCall::UpdatePose, arithmetic)?;
    if host.bounds().dirty == 0 {
        return Ok(());
    }
    host.bounds_mut().sphere = [0; 4];
    let mut i = 0;
    while i < host.part_count() {
        let sphere = part_sphere(host, i, arithmetic.stack)?;
        accumulate(
            &mut host.bounds_mut().sphere,
            sphere,
            arithmetic.stack,
            false,
        );
        i += 1;
    }
    if normalize(&mut host.bounds_mut().sphere, arithmetic.stack) {
        i = 0;
        while i < host.part_count() {
            let sphere = part_sphere(host, i, arithmetic.stack)?;
            extend_sphere(host, sphere, false, arithmetic.stack);
            i += 1;
        }
    }
    if let Some(provider) = host.call(BoundsCall::QueryIid17, arithmetic)? {
        if provider == 0 {
            return Err(missing("null support provider"));
        }
        let mut sphere = [0; 4];
        host.call(
            BoundsCall::SupportSphere {
                provider,
                mode: 0,
                output: &mut sphere,
            },
            arithmetic,
        )?;
        let center = host.bounds().sphere;
        let delta = spilled_difference(center, sphere, arithmetic.stack);
        length_squared_0aef0(arithmetic.stack, delta);
        arithmetic.stack.fsqrt();
        arithmetic.stack.fadd_m32(sphere[3]);
        let candidate = arithmetic.stack.fstp_m32();
        arithmetic.stack.fld_m32(center[3]);
        if arithmetic.stack.fcomp_m32(candidate) & 0x4100 != 0 {
            host.bounds_mut().sphere[3] = candidate;
        }
    }
    host.bounds_mut().corners = TEMPLATE;
    i = 0;
    while i < host.part_count() {
        let corners = part_corners(host, i, arithmetic.stack)?;
        expand(&mut host.bounds_mut().corners, corners, arithmetic.stack);
        i += 1;
    }
    primary_extents(host.bounds_mut(), arithmetic.stack);
    host.bounds_mut().filtered_sphere = [0; 4];
    host.bounds_mut().extents[6] = arithmetic.stack.fstp_m32();
    host.bounds_mut().filtered_corners = TEMPLATE;
    i = 0;
    while i < host.node_count() {
        if included(host, i)? {
            let sphere = node_sphere(host, i, arithmetic)?;
            accumulate(
                &mut host.bounds_mut().filtered_sphere,
                sphere,
                arithmetic.stack,
                true,
            );
            let corners = node_corners(host, i, arithmetic)?;
            expand(
                &mut host.bounds_mut().filtered_corners,
                corners,
                arithmetic.stack,
            );
        }
        i += 1;
    }
    if normalize(&mut host.bounds_mut().filtered_sphere, arithmetic.stack) {
        i = 0;
        while i < host.node_count() {
            if included(host, i)? {
                let sphere = node_sphere(host, i, arithmetic)?;
                extend_sphere(host, sphere, true, arithmetic.stack);
            }
            i += 1;
        }
    }
    if let Some(scale) = host.scale() {
        scale_bounds(host.bounds_mut(), scale, arithmetic.stack);
    }
    host.bounds_mut().dirty = 0;
    Ok(())
}

#[cfg(test)]
mod tests;
