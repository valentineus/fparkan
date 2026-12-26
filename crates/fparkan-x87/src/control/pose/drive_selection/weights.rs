//! Control.dll's authored transition-weight initialization.

use crate::{control::pose::body_step::maximum_component_1af0, X87Stack};

const C0: u16 = 0x0100;
const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;

/// The inaccessible input or output at the first native read or write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriveWeightError {
    pub rva: u32,
    pub kind: DriveWeightErrorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveWeightErrorKind {
    MissingState { index: u32 },
    MissingAuthored { index: u32 },
    MissingOutput { index: u32 },
}

// FLD, FSUB, FCOM +0 and conditional FCHS leave the absolute difference
// in ST(0). An unordered comparison also sets C0.
fn absolute_difference(midpoint: u32, lower: u32, stack: &mut X87Stack) {
    stack.fld_m32(midpoint);
    stack.fsub_m32(lower);
    if stack.fcom_m32(ZERO) & C0 != 0 {
        stack.fchs();
    }
}

/// Control.dll RVA 0x1790. Prepare the live row-major transition weights.
/// Each record contains the 39 physical-state words before its contact pointer.
///
/// # Errors
/// Stops at the first inaccessible state, authored weight or output word.
/// Earlier stores and the x87 stack at that instruction remain visible.
pub fn initialize_transition_weights_1790<'a>(
    count: u32,
    source: impl Fn(u32) -> Option<&'a [u32; 39]>,
    authored: &[u32],
    output: &mut [u32],
    stack: &mut X87Stack,
) -> Result<(), DriveWeightError> {
    for row in 0..count {
        for column in 0..count {
            let outer = source(row).ok_or(DriveWeightError {
                rva: 0x17cd,
                kind: DriveWeightErrorKind::MissingState { index: row },
            })?;
            stack.fld_m32(outer[0x24 / 4]);
            stack.fadd_m32(outer[0x30 / 4]);
            stack.fld_m32(outer[0x28 / 4]);
            stack.fadd_m32(outer[0x34 / 4]);
            let inner = source(column).ok_or(DriveWeightError {
                rva: 0x17dd,
                kind: DriveWeightErrorKind::MissingState { index: column },
            })?;
            let mask = inner[0];
            // X remains extended through multiplication. Y and Z first
            // pass through binary32 stores.
            let linear_y_sum = stack.fstp_m32();
            stack.fld_m32(outer[0x2c / 4]);
            stack.fadd_m32(outer[0x38 / 4]);
            let linear_z_sum = stack.fstp_m32();
            stack.fmul_m32(HALF);
            let linear_x = stack.fstp_m32();
            stack.fld_m32(linear_y_sum);
            stack.fmul_m32(HALF);
            let linear_y = stack.fstp_m32();
            stack.fld_m32(linear_z_sum);
            stack.fmul_m32(HALF);
            let linear_z = stack.fstp_m32();

            stack.fld_m32(ZERO);
            if mask & 1 != 0 {
                stack.fstp_st0();
                absolute_difference(linear_x, inner[0x24 / 4], stack);
            }
            let mut y = ZERO;
            if mask & 2 != 0 {
                absolute_difference(linear_y, inner[0x28 / 4], stack);
                y = stack.fstp_m32();
            }
            let mut z = ZERO;
            if mask & 4 != 0 {
                absolute_difference(linear_z, inner[0x2c / 4], stack);
                z = stack.fstp_m32();
            }
            let mut linear_max = stack.fst_m32();
            if stack.fcomp_m32(y) & C0 != 0 {
                linear_max = y;
            }
            stack.fld_m32(linear_max);
            if stack.fcomp_m32(z) & C0 != 0 {
                linear_max = z;
            }

            stack.fld_m32(outer[0x3c / 4]);
            stack.fadd_m32(outer[0x48 / 4]);
            stack.fld_m32(outer[0x40 / 4]);
            stack.fadd_m32(outer[0x4c / 4]);
            let angular_y_sum = stack.fstp_m32();
            stack.fld_m32(outer[0x44 / 4]);
            stack.fadd_m32(outer[0x50 / 4]);
            let angular_z_sum = stack.fstp_m32();
            // Angular X stays extended through the subtraction.
            stack.fmul_m32(HALF);
            stack.fld_m32(angular_y_sum);
            stack.fmul_m32(HALF);
            let angular_y = stack.fstp_m32();
            stack.fld_m32(angular_z_sum);
            stack.fmul_m32(HALF);
            let angular_z = stack.fstp_m32();

            let mut angular = [ZERO; 3];
            if mask & 0x10 != 0 {
                stack.fsub_m32(inner[0x3c / 4]);
                if stack.fcom_m32(ZERO) & C0 != 0 {
                    stack.fchs();
                }
                angular[0] = stack.fstp_m32();
            } else {
                stack.fstp_st0();
            }
            if mask & 0x20 != 0 {
                absolute_difference(angular_y, inner[0x40 / 4], stack);
                angular[1] = stack.fstp_m32();
            }
            if mask & 0x40 != 0 {
                absolute_difference(angular_z, inner[0x44 / 4], stack);
                angular[2] = stack.fstp_m32();
            }
            maximum_component_1af0(angular, stack);
            stack.fadd_m32(linear_max);
            stack.fadd_m32(ONE);
            let index = row.wrapping_mul(count).wrapping_add(column);
            let weight = *authored.get(index as usize).ok_or(DriveWeightError {
                rva: 0x198c,
                kind: DriveWeightErrorKind::MissingAuthored { index },
            })?;
            stack.fmul_m32(weight);
            let destination = output.get_mut(index as usize).ok_or(DriveWeightError {
                rva: 0x1999,
                kind: DriveWeightErrorKind::MissingOutput { index },
            })?;
            *destination = stack.fstp_m32();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
