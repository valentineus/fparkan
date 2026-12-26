//! Control.dll body displacement in world and owner coordinates.

use super::velocity::transform_direction;
use crate::X87Stack;

/// Control.dll RVA 0x1160. Apply the lower and upper bounds in native
/// comparison and binary32 store order, including unordered operands.
pub fn limit_direction_1160(
    lower: [u32; 3],
    upper: [u32; 3],
    proposed: [u32; 3],
    stack: &mut X87Stack,
) -> [u32; 3] {
    let mut chosen = lower;
    for i in (0..3).rev() {
        stack.fld_m32(lower[i]);
        if stack.fcomp_m32(proposed[i]) & 0x4100 != 0 {
            chosen[i] = proposed[i];
        }
    }
    for word in &mut chosen {
        stack.fld_m32(*word);
        *word = stack.fstp_m32();
    }
    let mut selected = chosen;
    for i in (0..3).rev() {
        stack.fld_m32(upper[i]);
        if stack.fcomp_m32(chosen[i]) & 0x0100 != 0 {
            selected[i] = upper[i];
        }
    }
    for word in selected.into_iter().rev() {
        stack.fld_m32(word);
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

/// Control.dll RVA 0x14610. Limit the owner velocity, then transform it by
/// T2a4. Both limits are skipped when both owner flags are set.
pub fn prepare_body_direction_14610(
    velocity: &mut [u32; 3],
    caps: [u32; 3],
    lower: [u32; 3],
    upper: [u32; 3],
    matrix: &[u32; 16],
    bypass: u8,
    owner_mode: u8,
    scene_enabled: u8,
    stack: &mut X87Stack,
) -> [u32; 3] {
    let bypass_limits = owner_mode != 0 && scene_enabled != 0;
    if !bypass_limits && bypass == 0 {
        // This inline sequence has the same per-axis stores as 0x16810.
        super::velocity::clamp_symmetric_16810(velocity, caps, stack);
    }
    let direction = if bypass_limits {
        *velocity
    } else {
        limit_direction_1160(lower, upper, *velocity, stack)
    };
    transform_direction(matrix, direction, stack)
}

/// Control.dll RVA 0x15920. Store the input velocity verbatim and update the
/// translation lanes of the current pose using the elapsed time.
pub fn apply_world_displacement_15920(
    current: &mut [u32; 16],
    velocity: &mut [u32; 3],
    vector: [u32; 3],
    dt: u32,
    stack: &mut X87Stack,
) {
    stack.fld_m32(dt);
    *velocity = vector;
    stack.fmul_m32(vector[0]);
    stack.fld_m32(dt);
    stack.fmul_m32(vector[1]);
    let y = stack.fstp_m32();
    stack.fld_m32(dt);
    stack.fmul_m32(vector[2]);
    let z = stack.fstp_m32();
    stack.fadd_m32(current[3]);
    current[3] = stack.fstp_m32();
    stack.fld_m32(y);
    stack.fadd_m32(current[7]);
    current[7] = stack.fstp_m32();
    stack.fld_m32(z);
    stack.fadd_m32(current[11]);
    current[11] = stack.fstp_m32();
}

/// Control.dll RVA 0x15990. Transform the input direction by the current pose,
/// store its time-normalized velocity, then add the transformed displacement.
pub fn apply_local_displacement_15990(
    current: &mut [u32; 16],
    velocity: &mut [u32; 3],
    vector: [u32; 3],
    dt: u32,
    stack: &mut X87Stack,
) {
    let transformed = transform_direction(current, vector, stack);

    for i in 0..3 {
        stack.fld_m32(transformed[i]);
        stack.fdiv_m32(dt);
        velocity[i] = stack.fstp_m32();
    }
    for (component, index) in transformed.into_iter().zip([3, 7, 11]) {
        stack.fld_m32(component);
        stack.fadd_m32(current[index]);
        current[index] = stack.fstp_m32();
    }
}

#[cfg(test)]
mod tests;
