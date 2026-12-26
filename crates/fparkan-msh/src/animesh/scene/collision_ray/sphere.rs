use super::{slot, MeshScanHost, MeshScanNodeEvent};
use crate::{animesh::scene::geometry, MshError};
use fparkan_x87::X87Stack;

/// Native sphere visitor fields at +0x78 through +0x98.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeSphereQuery {
    /// Scale vector. Its active flag is determined before the scan.
    pub scale: [u32; 3],
    /// Whether the scale differs from the unit vector by 0xe3e0.
    pub scale_active: bool,
    /// Query center in the native coordinate frame.
    pub origin: [u32; 3],
    /// Omitted coordinate, selecting the two projected axes.
    pub axis: u32,
}

/// AniMesh.dll RVA 0xe3e0. The three FCOMP results test C3, including unordered.
/// This returns the SETZ value used by the callers for the scale-active byte.
pub fn sphere_scale_active_0e3e0(scale: [u32; 3], stack: &mut X87Stack) -> bool {
    for word in scale {
        stack.fld_m32(word);
        if stack.fcomp_m32(0x3f80_0000) & 0x4000 == 0 {
            return true;
        }
    }
    false
}

/// AniMesh.dll RVA 0x15b60. Test a node's transformed sphere on two axes.
///
/// # Errors
/// Returns an error for missing backing or an axis outside the native table.
pub fn node_sphere_15b60(
    host: &impl MeshScanHost,
    event: MeshScanNodeEvent,
    query: &NodeSphereQuery,
    stack: &mut X87Stack,
) -> Result<bool, MshError> {
    let node = host.node(event.ordinal)?;
    if node.flags14 & 1 != 0 {
        return Ok(false);
    }
    let selected = slot(host, event)?;
    let mut center = selected.sphere_center.map(f32::to_bits);
    let mut radius = selected.sphere_radius.to_bits();
    if query.scale_active {
        for (word, scale) in center.iter_mut().zip(query.scale) {
            stack.fld_m32(*word);
            stack.fmul_m32(scale);
            *word = stack.fstp_m32();
        }
        geometry::maximum_scale(stack, query.scale);
        stack.fmul_m32(radius);
    } else {
        stack.fld_m32(radius);
    }
    radius = stack.fstp_m32();
    let world = node
        .world
        .ok_or_else(|| super::missing("node world matrix"))?;
    geometry::transform(world, std::slice::from_mut(&mut center), stack);
    let (a, b) = match query.axis {
        0 => (1, 2),
        1 => (2, 0),
        2 => (0, 1),
        _ => return Err(super::missing("sphere axis table entry")),
    };
    stack.fld_m32(query.origin[a]);
    stack.fsub_m32(center[a]);
    stack.fld_m32(query.origin[b]);
    stack.fsub_m32(center[b]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_m32(radius);
    stack.fmul_m32(radius);
    let status = stack.fcompp();
    stack.fstp_st0();
    stack.fstp_st0();
    Ok(status & 0x0100 == 0)
}

#[cfg(test)]
mod tests;
