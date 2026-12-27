//! Control.dll's terrain alignment of the owner mesh.

use super::{interpolation::PoseInterpolationState, supports::SupportState};
use crate::{
    control::{
        camera::points::{
            try_evaluate_point_1b4f0, CameraPoint, PointArithmetic, PointError, PointOutputs,
        },
        detachment::matrix_column_d500,
        support::{surface_support_195a0, SupportError, SupportHost},
    },
    crt::ci_asin,
    ngi32::{
        fast::{
            matrix_product_1c540, normalize_length_1df50, quaternion_matrix_1d830,
            rotate_vector_1ca00,
        },
        ngi_get_sin_cos,
        normal::normalize_1d7b0,
        point::{transform_1cef0_mxcsr, transform_point_23fc0},
    },
    X87Stack,
};

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;
const DEFAULT_KEY: [u32; 5] = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX];
const UP: [u32; 3] = [ZERO, ZERO, ONE];
const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

/// The live result of the world's surface lookup at slot +0x18.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlignmentSurface {
    pub normal: [u32; 3],
    pub point: [u32; 3],
}

/// Native mesh, world and scene receivers used by Control.dll RVA 0x18800.
/// Matrix handles remain valid across calls and are read again at each use.
pub trait AlignmentHost: SupportHost {
    type Matrix: Copy;

    fn mesh_matrix_20(
        &mut self,
        selector: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<Option<Self::Matrix>, Self::Error>;

    fn node_matrix_10(
        &mut self,
        node: u32,
        selector: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<Option<Self::Matrix>, Self::Error>;

    fn read_matrix(&self, matrix: Self::Matrix) -> Result<[u32; 16], Self::Error>;

    fn point(&mut self, index: u32) -> Result<Option<CameraPoint>, Self::Error>;

    fn surface_18(
        &mut self,
        key: &[u32; 5],
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<AlignmentSurface>, Self::Error>;

    fn publish_mesh_1c(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error>;

    fn mesh_available_c(&mut self, stack: &mut X87Stack) -> Result<bool, Self::Error>;

    fn notify_world_2c(&mut self, key: &[u32; 5], stack: &mut X87Stack) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum AlignmentError<E> {
    Host(E),
    Support(SupportError<E>),
    Point(PointError),
    MissingGroup,
    MissingMember(u32),
    MissingPoint(u32),
    MissingMatrix,
    MissingSurface,
    Allocation(u32),
}

impl<E> From<PointError> for AlignmentError<E> {
    fn from(error: PointError) -> Self {
        Self::Point(error)
    }
}

fn put<const N: usize>(memory: &mut [u8], offset: usize, words: [u32; N]) {
    for (slot, word) in memory[offset..offset + N * 4]
        .chunks_exact_mut(4)
        .zip(words)
    {
        slot.copy_from_slice(&word.to_le_bytes());
    }
}

fn get<const N: usize>(memory: &[u8], offset: usize) -> [u32; N] {
    std::array::from_fn(|i| {
        let at = offset + i * 4;
        u32::from_le_bytes(memory[at..at + 4].try_into().unwrap())
    })
}

fn root_matrix<H: AlignmentHost>(
    host: &H,
    root: Option<H::Matrix>,
) -> Result<[u32; 16], AlignmentError<H::Error>> {
    host.read_matrix(root.ok_or(AlignmentError::MissingMatrix)?)
        .map_err(AlignmentError::Host)
}

// Control.dll RVA 0x1b4f0, position-only call through the live mesh.
fn point_position<H: AlignmentHost>(
    host: &mut H,
    index: u32,
    scale: [u32; 3],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
) -> Result<[u32; 3], AlignmentError<H::Error>> {
    let point = host
        .point(index)
        .map_err(AlignmentError::Host)?
        .ok_or(AlignmentError::MissingPoint(index))?;
    let mut memory = [0_u8; 76];
    try_evaluate_point_1b4f0(
        point,
        scale,
        0,
        PointOutputs {
            position: Some(64),
            direction: None,
        },
        &mut memory,
        PointArithmetic { stack, mxcsr },
        |node, selector, memory, stack, mxcsr| {
            let matrix = host
                .node_matrix_10(node, selector, stack, mxcsr, cell)
                .map_err(AlignmentError::Host)?;
            if let Some(matrix) = matrix {
                let words = host.read_matrix(matrix).map_err(AlignmentError::Host)?;
                put(memory, 0, words);
                Ok::<Option<u32>, AlignmentError<H::Error>>(Some(0))
            } else {
                Ok(None)
            }
        },
    )?;
    Ok(get(&memory, 64))
}

fn add(stack: &mut X87Stack, left: u32, right: u32) -> u32 {
    stack.fld_m32(left);
    stack.fadd_m32(right);
    stack.fstp_m32()
}

fn multiply(stack: &mut X87Stack, left: u32, right: u32) -> u32 {
    stack.fld_m32(left);
    stack.fmul_m32(right);
    stack.fstp_m32()
}

fn cross(stack: &mut X87Stack, left: [u32; 3], right: [u32; 3]) -> [u32; 3] {
    std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        stack.fld_m32(left[j]);
        stack.fmul_m32(right[k]);
        stack.fld_m32(left[k]);
        stack.fmul_m32(right[j]);
        stack.fsubp_st1();
        stack.fstp_m32()
    })
}

fn normalize(vector: &mut [u32; 3], mxcsr: &mut u32) {
    normalize_1d7b0(vector, &mut 0, &[0; 128], mxcsr);
}

// Ngi32.dll RVA 0x1df50 leaves the length on the x87 stack.
fn normalize_length(vector: &mut [u32; 3], stack: &mut X87Stack, mxcsr: &mut u32, cell: &mut u32) {
    let mut memory = [0_u8; 12];
    put(&mut memory, 0, *vector);
    normalize_length_1df50(&mut memory, 0, cell, mxcsr, stack);
    *vector = get(&memory, 0);
}

fn valid_key(key: &[u32; 5]) -> bool {
    key[0] != 0 && key[1] != 0xffff_fffe && key[2..].iter().all(|&word| word != u32::MAX)
}

fn find_surface<H: AlignmentHost>(
    host: &mut H,
    point: &[u32; 3],
    stack: &mut X87Stack,
) -> Result<Option<AlignmentSurface>, AlignmentError<H::Error>> {
    let mut key = DEFAULT_KEY;
    surface_support_195a0(stack, host, point, &mut key).map_err(AlignmentError::Support)?;
    if !valid_key(&key) {
        return Ok(None);
    }
    host.surface_18(&key, 3, stack)
        .map_err(AlignmentError::Host)?
        .map(Some)
        .ok_or(AlignmentError::MissingSurface)
}

// The projection at +0x18a93 and +0x18e56 keeps all three differences live.
fn projected_distance(stack: &mut X87Stack, hit: [u32; 3], point: [u32; 3], normal: [u32; 3]) {
    for i in 0..3 {
        stack.fld_m32(hit[i]);
        stack.fsub_m32(point[i]);
    }
    stack.fmul_m32(normal[2]);
    stack.fxch(1);
    stack.fmul_m32(normal[1]);
    stack.faddp_st1();
    stack.fxch(1);
    stack.fmul_m32(normal[0]);
    stack.faddp_st1();
    stack.fdiv_m32(normal[2]);
}

fn transform_point(matrix: [u32; 16], point: &mut [u32; 3], stack: &mut X87Stack) {
    transform_point_23fc0((&matrix[..12]).try_into().unwrap(), point, stack);
}

fn matrix_product(
    left: [u32; 16],
    right: [u32; 16],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) -> [u32; 16] {
    let mut memory = [0_u8; 192];
    put(&mut memory, 64, left);
    put(&mut memory, 128, right);
    matrix_product_1c540(&mut memory, 0, 64, 128, mxcsr, stack);
    get(&memory, 0)
}

fn quaternion_matrix(quaternion: [u32; 4], stack: &mut X87Stack, mxcsr: &mut u32) -> [u32; 16] {
    let mut memory = [0_u8; 80];
    put(&mut memory, 0, quaternion);
    quaternion_matrix_1d830(&mut memory, 0, 16, mxcsr, stack);
    get(&memory, 16)
}

// Control.dll RVA 0x13a60, with the products stored X, Y, Z.
fn scale(stack: &mut X87Stack, vector: [u32; 3], factor: u32) -> [u32; 3] {
    for i in (0..3).rev() {
        stack.fld_m32(factor);
        stack.fmul_m32(vector[i]);
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

// Apply the rotation about the contact centroid at +0x19384..+0x19478.
fn finish_matrix(
    mut base: [u32; 16],
    delta: [u32; 3],
    pivot: [u32; 3],
    axis: [u32; 3],
    angle: u32,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) -> [u32; 16] {
    base[3] = add(stack, base[3], delta[0]);
    for i in 1..3 {
        base[4 * i + 3] = add(stack, delta[i], base[4 * i + 3]);
    }
    stack.fld_m32(angle);
    if stack.fcomp_m32(0x3c23_d70a) & C0 != 0 {
        return base;
    }
    stack.fld_m32(angle);
    stack.fmul_m32(HALF);
    let half_angle = stack.fstp_m64();
    let mut pair = [0.0; 2];
    ngi_get_sin_cos(stack, f64::from_bits(half_angle), &mut pair);
    let rotation_axis = scale(stack, axis, pair[0].to_bits());
    let rotation = quaternion_matrix(
        [
            pair[1].to_bits(),
            rotation_axis[0],
            rotation_axis[1],
            rotation_axis[2],
        ],
        stack,
        mxcsr,
    );

    // The squared centroid is compared in Z, Y, X order.
    stack.fld_m32(pivot[2]);
    stack.fmul_m32(pivot[2]);
    stack.fld_m32(pivot[1]);
    stack.fmul_m32(pivot[1]);
    stack.faddp_st1();
    stack.fld_m32(pivot[0]);
    stack.fmul_m32(pivot[0]);
    stack.faddp_st1();
    let close = stack.fcomp_m32(0x38d1_b717) & C0 != 0;
    let rotation = if close {
        rotation
    } else {
        let mut negative = [0; 3];
        for i in 0..3 {
            stack.fld_m32(pivot[i]);
            stack.fchs();
            negative[i] = stack.fstp_m32();
        }
        let mut minus = IDENTITY;
        let mut plus = IDENTITY;
        for i in 0..3 {
            minus[4 * i + 3] = negative[i];
            plus[4 * i + 3] = pivot[i];
        }
        let temp = matrix_product(rotation, minus, stack, mxcsr);
        matrix_product(plus, temp, stack, mxcsr)
    };
    matrix_product(base, rotation, stack, mxcsr)
}
fn subtract(stack: &mut X87Stack, left: [u32; 3], right: [u32; 3]) -> [u32; 3] {
    std::array::from_fn(|i| {
        stack.fld_m32(left[i]);
        stack.fsub_m32(right[i]);
        stack.fstp_m32()
    })
}

fn dot(stack: &mut X87Stack, left: [u32; 3], right: [u32; 3]) {
    stack.fld_m32(left[2]);
    stack.fmul_m32(right[2]);
    stack.fld_m32(left[1]);
    stack.fmul_m32(right[1]);
    stack.faddp_st1();
    stack.fld_m32(left[0]);
    stack.fmul_m32(right[0]);
    stack.faddp_st1();
}

fn reciprocal_count(stack: &mut X87Stack, count: u32) -> u32 {
    stack.fild_m64(i64::from(count));
    stack.fdivr_m32(ONE);
    stack.fstp_m32()
}

// +0x18fd9..+0x1904a. The difference and length stay extended
// through FPATAN. The first two axis products are stored before addition.
fn accumulate_angle(
    stack: &mut X87Stack,
    position: [u32; 3],
    distance: u32,
    average: u32,
    axis: [u32; 3],
    total: &mut [u32; 3],
) {
    stack.fld_m32(distance);
    stack.fsub_m32(average);
    let _ = stack.fst_m32();
    stack.fld_m32(position[2]);
    stack.fld_m32(position[1]);
    stack.fld_m32(position[0]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fsqrt();
    stack.fxch(4);
    stack.fxch(1);
    stack.fxch(4);
    stack.fpatan();
    stack.fxch(3);
    stack.fstp_st0();
    stack.fstp_st0();
    stack.fstp_st0();
    let mut products = [0; 2];
    for i in 0..2 {
        stack.fld_m32(axis[i]);
        stack.fmul_st0_st1();
        products[i] = stack.fstp_m32();
    }
    stack.fmul_m32(axis[2]);
    stack.fld_m32(products[0]);
    stack.fadd_m32(total[0]);
    total[0] = stack.fstp_m32();
    stack.fld_m32(total[1]);
    stack.fadd_m32(products[1]);
    total[1] = stack.fstp_m32();
    stack.fld_m32(total[2]);
    stack.fadd_st0_st(1);
    total[2] = stack.fstp_m32();
    stack.fstp_st0();
}

// Control.dll RVA 0x18800. Root mesh, surface and scene calls are made through
// the host in native order. All binary32 stores retain the original rounding.
#[allow(clippy::too_many_arguments)]
pub fn align_owner_to_surface_18800<H: AlignmentHost>(
    support: &SupportState,
    pose: &mut PoseInterpolationState,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    errno: &mut u32,
    host: &mut H,
) -> Result<(), AlignmentError<H::Error>> {
    let root = host
        .mesh_matrix_20(2, stack, mxcsr, cell)
        .map_err(AlignmentError::Host)?;
    let count = support.contact_count.max(1);
    let mut points = Vec::new();
    points
        .try_reserve_exact(count as usize)
        .map_err(|_| AlignmentError::Allocation(count.wrapping_mul(12)))?;
    let mut center = [0; 3];
    for i in 0..count {
        let point = if support.contact_count == 0 {
            [0; 3]
        } else {
            let group = if support.physical_group_count == 0 {
                &support.fallback
            } else {
                support.groups.first().ok_or(AlignmentError::MissingGroup)?
            };
            let member = group
                .members
                .get(i as usize)
                .ok_or(AlignmentError::MissingMember(i))?;
            point_position(host, member.words[0], support.scale, stack, mxcsr, cell)?
        };
        for j in 0..3 {
            center[j] = add(stack, center[j], point[j]);
        }
        points.push(point);
    }
    let inverse_count = reciprocal_count(stack, count);
    for component in &mut center {
        *component = multiply(stack, *component, inverse_count);
    }
    let group = if support.physical_group_count == 0 {
        &support.fallback
    } else {
        support.groups.first().ok_or(AlignmentError::MissingGroup)?
    };
    let flags = group.words[1];
    let mut delta = [0; 3];
    let mut axis = [0; 3];
    let mut angle = 0;

    if flags & 0xc0 != 0 {
        let mut distance_sum = 0;
        for point in &points {
            let mut world_point = *point;
            transform_point(root_matrix(host, root)?, &mut world_point, stack);
            if let Some(surface) = find_surface(host, &world_point, stack)? {
                stack.fld_m32(surface.normal[2]);
                if stack.fcomp_m32(0) & C3 == 0 {
                    projected_distance(stack, surface.point, world_point, surface.normal);
                    stack.fadd_m32(distance_sum);
                    distance_sum = stack.fstp_m32();
                }
            }
        }
        let average = multiply(stack, distance_sum, inverse_count);
        delta = scale(stack, UP, average);
        let up = matrix_column_d500(stack, &root_matrix(host, root)?, 2);
        axis = cross(stack, up, UP);
        normalize_length(&mut axis, stack, mxcsr, cell);
        ci_asin(stack, errno);
        angle = stack.fstp_m32();
    } else if flags & 0x30 != 0 {
        let mut normals = vec![[0; 3]; count as usize];
        let mut distances = vec![0; count as usize];
        let mut distance_sum = 0;
        for (i, point) in points.iter().enumerate() {
            let mut world_point = *point;
            transform_point(root_matrix(host, root)?, &mut world_point, stack);
            if let Some(mut surface) = find_surface(host, &world_point, stack)? {
                let matrix = root_matrix(host, root)?;
                transform_1cef0_mxcsr(
                    (&matrix[..12]).try_into().unwrap(),
                    &mut surface.point,
                    mxcsr,
                );
                normals[i] = rotate_vector_1ca00(&matrix, surface.normal, mxcsr);
                stack.fld_m32(normals[i][2]);
                if stack.fcomp_m32(0) & C3 == 0 {
                    projected_distance(stack, surface.point, *point, normals[i]);
                    // FST retains the extended value for the following FADD.
                    distances[i] = stack.fst_m32();
                    stack.fadd_m32(distance_sum);
                    distance_sum = stack.fstp_m32();
                }
            }
        }
        let average = multiply(stack, distance_sum, inverse_count);
        let matrix = root_matrix(host, root)?;
        let up = matrix_column_d500(stack, &matrix, 2);
        delta = scale(stack, up, average);
        let mut total = [0; 3];
        for (point, distance) in points.iter_mut().zip(distances) {
            *point = subtract(stack, *point, center);
            let mut normal = cross(stack, UP, *point);
            normalize(&mut normal, mxcsr);
            accumulate_angle(stack, *point, distance, average, normal, &mut total);
        }
        for component in &mut total {
            *component = multiply(stack, *component, inverse_count);
        }
        if count < 3 {
            let normal = if count == 1 {
                normals[0]
            } else {
                // +0x190d0 stores Z, Y and X individually on the stack.
                let mut line = [0; 3];
                for i in (0..3).rev() {
                    stack.fld_m32(points[0][i]);
                    stack.fsub_m32(points[1][i]);
                    line[i] = stack.fstp_m32();
                }
                normalize(&mut line, mxcsr);
                let sum = std::array::from_fn(|i| add(stack, normals[0][i], normals[1][i]));
                dot(stack, sum, line);
                let mut along = [0; 3];
                for i in 0..3 {
                    stack.fld_m32(line[i]);
                    stack.fmul_st0_st1();
                    along[i] = stack.fstp_m32();
                }
                stack.fstp_st0();
                let mut result = subtract(stack, sum, along);
                normalize(&mut result, mxcsr);
                result
            };
            let mut correction = cross(stack, normal, UP);
            normalize_length(&mut correction, stack, mxcsr, cell);
            ci_asin(stack, errno);
            let mut restored = [0; 3];
            for i in (0..3).rev() {
                stack.fld_m32(correction[i]);
                stack.fmul_st0_st1();
                restored[i] = stack.fstp_m32();
            }
            stack.fstp_st0();
            total[0] = add(stack, restored[0], total[0]);
            for i in 1..3 {
                total[i] = add(stack, total[i], restored[i]);
            }
        }
        axis = total;
        normalize_length(&mut axis, stack, mxcsr, cell);
        angle = stack.fstp_m32();
    }

    let result = finish_matrix(
        root_matrix(host, root)?,
        delta,
        center,
        axis,
        angle,
        stack,
        mxcsr,
    );
    pose.base = result;
    pose.prior = result;
    pose.published = result;
    host.publish_mesh_1c(2, &result, stack, mxcsr, cell)
        .map_err(AlignmentError::Host)?;
    if host.mesh_available_c(stack).map_err(AlignmentError::Host)? {
        let mut world_center = center;
        transform_point(result, &mut world_center, stack);
        let mut key = DEFAULT_KEY;
        surface_support_195a0(stack, host, &world_center, &mut key)
            .map_err(AlignmentError::Support)?;
        host.notify_world_2c(&key, stack)
            .map_err(AlignmentError::Host)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
