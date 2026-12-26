//! AniMesh bounding-volume arithmetic.

use crate::X87Stack;

/// AniMesh.dll RVA 0xaef0 is byte-identical to Control.dll RVA 0x3650.
/// The squared length remains in ST(0), with the original stack effects.
pub use crate::control::effect_basis::placement::length_squared_3650 as length_squared_0aef0;

/// AniMesh.dll RVA 0xc3b0. Expand the eight corners to include a point.
///
/// The point is the three-word snapshot read before any corner is written.
/// The return value is the native EAX after the last corner store.
pub fn expand_corners_0c3b0(
    corners: &mut [[u32; 3]; 8],
    point: [u32; 3],
    stack: &mut X87Stack,
) -> u32 {
    let mut minimum = corners[0];
    let mut maximum = corners[7];
    for i in 0..3 {
        stack.fld_m32(point[i]);
        if stack.fcomp_m32(minimum[i]) & 0x0100 != 0 {
            minimum[i] = point[i];
        }
    }
    for i in 0..3 {
        stack.fld_m32(point[i]);
        if stack.fcomp_m32(maximum[i]) & 0x4100 == 0 {
            maximum[i] = point[i];
        }
    }

    // Each selected binary32 coordinate passes through FLD/FSTP. In
    // particular, a signaling NaN becomes quiet when it is stored.
    for (corner, selection) in [
        (0, [false, false, false]),
        (1, [true, false, false]),
        (2, [true, true, false]),
        (7, [true, true, true]),
        (4, [false, true, true]),
        (5, [false, false, true]),
        (3, [false, true, false]),
        (6, [true, false, true]),
    ] {
        for (i, use_maximum) in selection.into_iter().enumerate() {
            stack.fld_m32(if use_maximum { maximum[i] } else { minimum[i] });
            corners[corner][i] = stack.fstp_m32();
        }
    }
    corners[6][1]
}

#[cfg(test)]
mod tests;
