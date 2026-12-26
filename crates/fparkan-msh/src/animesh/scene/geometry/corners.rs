use super::{source, transform, GeometryHost, SceneArithmetic, FILTERED_OPTIONS};
use crate::MshError;
use fparkan_x87::{
    animesh::bounds::expand_corners_0c3b0, control::detachment::matrix_column_d500, X87Stack,
};

/// A geometry argument stored separately or within the 24-word output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerArgument<const N: usize> {
    Words([u32; N]),
    /// DWORD offset from the first output coordinate.
    OutputOffset(usize),
}

impl<const N: usize> CornerArgument<N> {
    fn validate(self) -> Result<(), MshError> {
        match self {
            Self::OutputOffset(offset) if offset > 24 - N => {
                Err(super::missing(0xf760, "geometry argument exceeds output"))
            }
            _ => Ok(()),
        }
    }

    fn read(self, output: &[[u32; 3]; 8]) -> [u32; N] {
        match self {
            Self::Words(words) => words,
            Self::OutputOffset(offset) => output.as_flattened()[offset..offset + N]
                .try_into()
                .unwrap(),
        }
    }
}

/// AniMesh.dll RVA 0x11850. The parent passes two distinct endpoint buffers.
pub(super) fn box_corners_11850(
    minimum: [u32; 3],
    maximum: [u32; 3],
    stack: &mut X87Stack,
) -> [[u32; 3]; 8] {
    let masks = [0u8, 1, 3, 2, 6, 4, 5, 7];
    let mut corners = [[0; 3]; 8];
    for index in [0, 1, 2, 7, 4, 5, 3, 6] {
        for axis in 0..3 {
            stack.fld_m32(if masks[index] & (1 << axis) == 0 {
                minimum[axis]
            } else {
                maximum[axis]
            });
            corners[index][axis] = stack.fstp_m32();
        }
    }
    corners
}

/// AniMesh.dll RVA 0xf760. Publish the selected bounds, then visit matching
/// children when the options request aggregation.
///
/// # Errors
/// Returns an error for missing live backing or a failed virtual call.
pub fn mesh_corners_f760(
    host: &mut impl GeometryHost,
    descriptor: [u32; 2],
    selector: u32,
    options: [u32; 4],
    output: &mut [[u32; 3]; 8],
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<(), MshError> {
    corners_f760(
        host,
        CornerArgument::Words(descriptor),
        selector,
        CornerArgument::Words(options),
        output,
        arithmetic,
    )
}

/// AniMesh.dll RVA 0xf760 with arguments that may overlap the output.
///
/// # Errors
/// Returns an error when an argument extends outside the output, live backing
/// is missing, or a virtual call fails.
pub fn mesh_corners_overlapping_f760(
    host: &mut impl GeometryHost,
    descriptor: CornerArgument<2>,
    selector: u32,
    options: CornerArgument<4>,
    output: &mut [[u32; 3]; 8],
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<(), MshError> {
    descriptor.validate()?;
    options.validate()?;
    corners_f760(host, descriptor, selector, options, output, arithmetic)
}

fn corners_f760(
    host: &mut impl GeometryHost,
    descriptor: CornerArgument<2>,
    selector: u32,
    options: CornerArgument<4>,
    output: &mut [[u32; 3]; 8],
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<(), MshError> {
    let node = descriptor.read(output)[1];
    let (matrix, slot) = source(host, node, selector, arithmetic, 0xf760)?;
    *output = if let Some(slot) = slot {
        let mut minimum = slot.minimum;
        let mut maximum = slot.maximum;
        if let Some(scale) = host.scale() {
            for i in (0..3).rev() {
                arithmetic.stack.fld_m32(minimum[i]);
                arithmetic.stack.fmul_m32(scale[i]);
                minimum[i] = arithmetic.stack.fstp_m32();
            }
            for i in (0..3).rev() {
                if i == 0 {
                    arithmetic.stack.fld_m32(scale[i]);
                    arithmetic.stack.fmul_m32(maximum[i]);
                } else {
                    arithmetic.stack.fld_m32(maximum[i]);
                    arithmetic.stack.fmul_m32(scale[i]);
                }
                maximum[i] = arithmetic.stack.fstp_m32();
            }
        }
        let mut local = box_corners_11850(minimum, maximum, arithmetic.stack);
        transform(&matrix, &mut local, arithmetic.stack);
        local
    } else {
        let first = matrix_column_d500(arithmetic.stack, &matrix, 3);
        let second = matrix_column_d500(arithmetic.stack, &matrix, 3);
        let mut local = [first; 8];
        local[7] = second;
        local
    };
    if options.read(output)[3] == 1 {
        return Ok(());
    }
    let node = descriptor.read(output)[1];
    if node == 0 {
        let scene_matrix = host.scene_matrix(selector, arithmetic)?;
        let mut local = host.root_corners(options.read(output) == FILTERED_OPTIONS)?;
        transform(&scene_matrix, &mut local, arithmetic.stack);
        *output = local;
        return Ok(());
    }
    if host.node_flags(node)? & 0x10 != 0 {
        return Ok(());
    }
    let mut index = 0_u32;
    while index < host.matrix_table().count {
        let flags = u32::from(host.node_flags(index)?);
        let [state, parent] = descriptor.read(output);
        let settings = options.read(output);
        if settings[3] == 0 && flags & 4 != 0 {
            return Ok(());
        }
        if host.node_parent(index)? == parent
            && flags & settings[1] == settings[1]
            && flags & settings[2] == 0
        {
            let mut child = [[0; 3]; 8];
            mesh_corners_f760(
                host,
                [state, index],
                selector,
                settings,
                &mut child,
                arithmetic,
            )?;
            merge_corners_119c0(output, &child, arithmetic.stack);
        }
        index = index.wrapping_add(1);
    }
    Ok(())
}

/// AniMesh.dll RVA 0x119c0 with disjoint parent and child scratch corners.
fn merge_corners_119c0(parent: &mut [[u32; 3]; 8], child: &[[u32; 3]; 8], stack: &mut X87Stack) {
    for i in [0, 1, 2, 7, 4, 5, 3, 6] {
        expand_corners_0c3b0(parent, child[i], stack);
    }
}
