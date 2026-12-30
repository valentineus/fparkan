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

/// A write to the projection buffer would address unmapped memory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProjectionWriteFault {
    pub vertex: u32,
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
    project_with_world_checked(
        obj,
        rows,
        pixels,
        stack,
        points,
        allocation_va,
        color,
        matrix,
        read_world,
        mxcsr,
        read_vertex,
        stride,
        count,
        indices,
        index_count,
    )
    .unwrap_or_else(|fault| {
        panic!(
            "Ngi32.dll RVA 0x10920: null projection write at vertex {}",
            fault.vertex
        )
    })
}

// Ngi32.dll RVA 0x10820, the world transform is queried from obj[11] at 0x10872.
#[allow(clippy::too_many_arguments)]
pub fn project_with_world_checked<'a>(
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
) -> Result<u32, ProjectionWriteFault> {
    if obj[13] == 0 || obj[27] == 0 {
        return Ok(obj[13]);
    }

    if count > obj[26] {
        drop(std::mem::take(points));
        assert!(
            count.checked_mul(8).is_some(),
            "Ngi32.dll RVA 0x10820: projection buffer size overflow"
        );
        // 0x10866 and 0x10869 publish both fields even when new returned
        // null. The first store at 0x10920 then faults after the world getter.
        obj[24] = allocation_va;
        obj[26] = count;
        if allocation_va != 0 {
            points
                .try_reserve_exact(count as usize)
                .expect("Ngi32.dll RVA 0x10820: projection buffer allocation failed");
            points.resize(count as usize, [0.0; 2]);
        }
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
        let x = crate::projection_axis(stack, xyz, &matrix[..4], width);
        if obj[24] == 0 {
            return Err(ProjectionWriteFault { vertex: i });
        }
        let point = points
            .get_mut(i as usize)
            .expect("Ngi32.dll RVA 0x10820: projection write outside point buffer");
        point[0] = x;
        point[1] = crate::projection_axis(stack, xyz, &matrix[4..8], height);
    }

    let packed = ((color >> 16) & 0xf000)
        | ((color >> 12) & 0x0f00)
        | ((color >> 8) & 0x00f0)
        | ((color >> 4) & 0x000f);
    if index_count == 0 {
        return Ok(0);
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
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn null_projection_allocation_publishes_fields_before_the_first_write_fault() {
        let mut surface = [0; 34];
        surface[11] = 0x1234;
        surface[13] = 1;
        surface[24] = 0x1000;
        surface[26] = 1;
        surface[27] = 1;
        surface[30] = 32;
        surface[31] = 32;
        let mut points = vec![[7.0, 8.0]];
        let matrix = std::array::from_fn(|i| if i % 5 == 0 { 1.0 } else { 0.0 });
        let getters = Cell::new(0);
        let vertices = Cell::new(0);
        let result = project_with_world_checked(
            &mut surface,
            &mut [],
            &mut [],
            &mut X87Stack::EMPTY,
            &mut points,
            0,
            0,
            &matrix,
            |address| {
                assert_eq!(address, 0x1234);
                getters.set(getters.get() + 1);
                None
            },
            &mut 0x1f80,
            |_| {
                vertices.set(vertices.get() + 1);
                [0.0; 3]
            },
            12,
            3,
            &[],
            0,
        );
        assert_eq!(result, Err(ProjectionWriteFault { vertex: 0 }));
        assert_eq!((surface[24], surface[26]), (0, 3));
        assert_eq!((getters.get(), vertices.get()), (1, 1));
        assert!(points.is_empty());
    }
}
