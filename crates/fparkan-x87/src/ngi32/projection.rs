use super::rows::{Span, Surface};
use crate::X87Stack;

// Ngi32.dll RVA 0x8660
pub fn world_matrix(flag: u32, pointer: u32) -> u32 {
    if flag != 0 {
        pointer
    } else {
        0
    }
}

// Ngi32.dll RVA 0x10820
#[allow(clippy::too_many_arguments)]
pub fn project(
    obj: &mut Surface,
    rows: &mut [Span],
    pixels: &mut [u8],
    stack: &mut X87Stack,
    points: &mut Vec<[f32; 2]>,
    allocation_va: u32,
    color: u32,
    matrix: &[f32; 16],
    world_flag: u32,
    world_va: u32,
    world: &[f32; 16],
    mxcsr: &mut u32,
    read_vertex: impl FnMut(u32) -> [f32; 3],
    stride: u32,
    count: u32,
    indices: &[u16],
    index_count: u32,
) -> u32 {
    project_with_world(
        obj,
        rows,
        pixels,
        stack,
        points,
        allocation_va,
        color,
        matrix,
        |_| (world_matrix(world_flag, world_va) != 0).then_some(world),
        mxcsr,
        read_vertex,
        stride,
        count,
        indices,
        index_count,
    )
}

// Ngi32.dll RVA 0x10820, the world transform is queried from obj[11] at 0x10872.
#[allow(clippy::too_many_arguments)]
pub fn project_with_world<'a>(
    obj: &mut Surface,
    rows: &mut [Span],
    pixels: &mut [u8],
    stack: &mut X87Stack,
    points: &mut Vec<[f32; 2]>,
    allocation_va: u32,
    color: u32,
    matrix: &[f32; 16],
    read_world: impl FnOnce(u32) -> Option<&'a [f32; 16]>,
    mxcsr: &mut u32,
    mut read_vertex: impl FnMut(u32) -> [f32; 3],
    stride: u32,
    count: u32,
    indices: &[u16],
    index_count: u32,
) -> u32 {
    if obj[13] == 0 || obj[27] == 0 {
        return obj[13];
    }

    if count > obj[26] {
        drop(std::mem::take(points));
        assert!(
            count.checked_mul(8).is_some(),
            "Ngi32.dll RVA 0x10820: projection buffer size overflow"
        );
        assert!(
            allocation_va != 0,
            "Ngi32.dll RVA 0x10820: null projection buffer address"
        );
        points
            .try_reserve_exact(count as usize)
            .expect("Ngi32.dll RVA 0x10820: projection buffer allocation failed");
        points.resize(count as usize, [0.0; 2]);
        obj[24] = allocation_va;
        obj[26] = count;
    }

    let combined;
    let matrix = if let Some(world) = read_world(obj[11]) {
        combined = super::compose::product(matrix, world, mxcsr);
        &combined
    } else {
        matrix
    };
    let width = crate::projection_size(stack, obj[30]);
    let height = crate::projection_size(stack, obj[31]);
    for i in 0..count {
        let xyz = read_vertex(i.wrapping_mul(stride));
        let point = points
            .get_mut(i as usize)
            .expect("Ngi32.dll RVA 0x10820: projection write outside point buffer");
        point[0] = crate::projection_axis(stack, xyz, &matrix[..4], width);
        point[1] = crate::projection_axis(stack, xyz, &matrix[4..8], height);
    }

    let packed = ((color >> 16) & 0xf000)
        | ((color >> 12) & 0x0f00)
        | ((color >> 8) & 0x00f0)
        | ((color >> 4) & 0x000f);
    if index_count == 0 {
        return 0;
    }
    // The original consumes a whole index triple even if the count ends mid-triangle.
    for index in (0..index_count as usize).step_by(3) {
        let triangle_indices = indices
            .get(index..index + 3)
            .expect("Ngi32.dll RVA 0x10820: triangle read outside index buffer");
        let mut triangle = [[0.0; 2]; 3];
        for (point, &vertex) in triangle.iter_mut().zip(triangle_indices) {
            *point = *points
                .get(usize::from(vertex))
                .expect("Ngi32.dll RVA 0x10820: triangle vertex outside point buffer");
        }
        if crate::projection_front(stack, &triangle) {
            super::polygon::polygon(obj, rows, pixels, stack, packed, &triangle);
        }
    }
    0
}
