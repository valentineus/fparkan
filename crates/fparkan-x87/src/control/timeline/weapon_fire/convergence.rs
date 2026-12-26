//! Control.dll sight-ray convergence for a weapon.

use crate::{ngi32::fast::normalize_length_1df50, X87Stack};

/// CPT selectors in a factory-2 or factory-30 weapon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeaponSightAxis {
    Direction, // +0x110
    Origin,    // +0x114
}

/// The two native point evaluations and the world ray query used by 0x2a610.
pub trait WeaponSightHost {
    type Error;

    fn sight_cpt(&mut self, axis: WeaponSightAxis) -> Result<u32, Self::Error>;
    fn ray_filter(&mut self) -> Result<u32, Self::Error>;
    fn minimum_range(&mut self) -> Result<u32, Self::Error>;

    fn point(
        &mut self,
        cpt: u32,
        mode: u32,
        position: Option<&mut [u32; 3]>,
        direction: Option<&mut [u32; 3]>,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<(), Self::Error>;

    /// `start` is the near point and `end` is the far point. The first five
    /// hit words are initialized by Control. A successful query supplies XYZ
    /// in words 5 through 7. The native return is tested as a full EAX.
    fn ray(
        &mut self,
        start: &[u32; 3],
        end: &[u32; 3],
        rect: &[u32; 4],
        hit: &mut [u32; 8],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<i32, Self::Error>;
}

/// Ngi32.dll length-returning normalizer. ST(0) remains live for the caller.
pub(super) fn normalize_direction_on_stack(
    vector: &mut [u32; 3],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
) {
    let mut memory = [0; 12];
    for (bytes, word) in memory.chunks_exact_mut(4).zip(*vector) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    normalize_length_1df50(&mut memory, 0, cell, mxcsr, stack);
    for (word, bytes) in vector.iter_mut().zip(memory.chunks_exact(4)) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
}

// Control.dll RVA 0x2a610 keeps the X product extended while Y and Z
// are rounded to m32. The far additions put the origin on ST(0), whereas
// the near additions load the product first.
fn ray_endpoint(
    origin: [u32; 3],
    direction: [u32; 3],
    distance: u32,
    origin_first: bool,
    stack: &mut X87Stack,
) -> [u32; 3] {
    stack.fld_m32(direction[0]);
    stack.fmul_m32(distance);
    stack.fld_m32(direction[1]);
    stack.fmul_m32(distance);
    let y = stack.fstp_m32();
    stack.fld_m32(direction[2]);
    stack.fmul_m32(distance);
    let z = stack.fstp_m32();

    let x = if origin_first {
        stack.fld_m32(origin[0]);
        stack.fadd_st0_st(1);
        let x = stack.fstp_m32();
        stack.fstp_st0();
        x
    } else {
        stack.fadd_m32(origin[0]);
        stack.fstp_m32()
    };
    let mut result = [x, 0, 0];
    for (i, product) in [(1, y), (2, z)] {
        if origin_first {
            stack.fld_m32(origin[i]);
            stack.fadd_m32(product);
        } else {
            stack.fld_m32(product);
            stack.fadd_m32(origin[i]);
        }
        result[i] = stack.fstp_m32();
    }
    result
}

// The native difference is stored in Z, Y, X order before its length is
// calculated. Each subtraction is rounded to m32 independently.
fn difference(left: [u32; 3], right: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    let mut result = [0; 3];
    for i in (0..3).rev() {
        stack.fld_m32(left[i]);
        stack.fsub_m32(right[i]);
        result[i] = stack.fstp_m32();
    }
    result
}

/// Control.dll RVA 0x2a610. The boolean is the native AL result. A miss leaves
/// `direction` untouched. On a hit, the final normalizer updates it in place.
pub fn convergence_2a610<H: WeaponSightHost>(
    host: &mut H,
    stack: &mut X87Stack,
    muzzle: [u32; 3],
    direction: &mut [u32; 3],
    mxcsr: &mut u32,
    normalize_cell: &mut u32,
) -> Result<bool, H::Error> {
    let mut origin = [0; 3];
    let mut sight = [0; 3];
    let origin_cpt = host.sight_cpt(WeaponSightAxis::Origin)?;
    host.point(origin_cpt, 2, Some(&mut origin), None, stack, mxcsr)?;
    let direction_cpt = host.sight_cpt(WeaponSightAxis::Direction)?;
    host.point(direction_cpt, 2, None, Some(&mut sight), stack, mxcsr)?;
    normalize_direction_on_stack(&mut sight, stack, mxcsr, normalize_cell);
    let filter = host.ray_filter()?;
    stack.fstp_st0();

    let end = ray_endpoint(origin, sight, 0x4974_2400, true, stack);
    let start = ray_endpoint(origin, sight, 0x40a0_0000, false, stack);
    let rect = [filter, 0, 0, 0];
    // The native XYZ fields are uninitialized until the ray writes a hit.
    let mut hit = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX, 0, 0, 0];
    if host.ray(&start, &end, &rect, &mut hit, stack, mxcsr)? == 0 {
        return Ok(false);
    }

    let mut impact = [hit[5], hit[6], hit[7]];
    let delta = difference(impact, origin, stack);
    stack.fld_m32(delta[2]);
    stack.fmul_m32(delta[2]);
    stack.fld_m32(delta[1]);
    stack.fmul_m32(delta[1]);
    stack.faddp_st1();
    stack.fld_m32(delta[0]);
    stack.fmul_m32(delta[0]);
    stack.faddp_st1();
    let minimum = host.minimum_range()?;
    stack.fld_m32(minimum);
    stack.fmul_m32(minimum);
    if stack.fcompp() & 0x4100 == 0 {
        // A strictly shorter hit is moved to the minimum distance. The
        // minimum remains live while the three products are stored Z,Y,X.
        stack.fld_m32(minimum);
        let mut product = [0; 3];
        for i in (0..3).rev() {
            stack.fld_m32(sight[i]);
            stack.fmul_st0_st1();
            product[i] = stack.fstp_m32();
        }
        stack.fstp_st0();
        for i in (0..3).rev() {
            stack.fld_m32(product[i]);
            stack.fadd_m32(origin[i]);
            impact[i] = stack.fstp_m32();
        }
    }

    *direction = difference(impact, muzzle, stack);
    normalize_direction_on_stack(direction, stack, mxcsr, normalize_cell);
    stack.fstp_st0();
    Ok(true)
}

#[cfg(test)]
mod tests;
