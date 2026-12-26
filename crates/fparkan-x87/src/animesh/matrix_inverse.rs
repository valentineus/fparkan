//! AniMesh's four-row factorization and substitution routines.

use crate::X87Stack;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const SMALL_PIVOT: u32 = 0x1e3c_e508;

/// A native pivot address cannot be represented by the supplied four-row arrays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixInverseError {
    /// The first column never initialized the native stack's pivot index.
    UnselectedPivot { column: u32 },
    /// A pivot index points outside the four entries.
    InvalidPivot { rva: u32, column: u32, pivot: u32 },
}

impl std::fmt::Display for MatrixInverseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::UnselectedPivot { column } => write!(
                f,
                "AniMesh.dll RVA 0x1801a: uninitialized pivot in column {column}"
            ),
            Self::InvalidPivot { rva, column, pivot } => write!(
                f,
                "AniMesh.dll RVA {rva:#x}: pivot {pivot} outside four rows in column {column}"
            ),
        }
    }
}

impl std::error::Error for MatrixInverseError {}

fn pivot_index(pivot: u32, column: usize, rva: u32) -> Result<usize, MatrixInverseError> {
    if pivot < 4 {
        Ok(pivot as usize)
    } else {
        Err(MatrixInverseError::InvalidPivot {
            rva,
            column: column as u32,
            pivot,
        })
    }
}

// The accumulator stays in extended precision through the ascending products.
fn residual(matrix: &[u32; 16], row: usize, column: usize, terms: usize, stack: &mut X87Stack) {
    stack.fld_m32(matrix[row * 4 + column]);
    for term in 0..terms {
        stack.fld_m32(matrix[row * 4 + term]);
        stack.fmul_m32(matrix[term * 4 + column]);
        stack.fsubp_st1();
    }
}

/// AniMesh.dll RVA 0x17ee0. Factor a row-major matrix in place.
/// The determinant field holds the row-swap sign. Pivots are written in column order.
///
/// # Errors
/// Returns an error when the native pivot scratch was never initialized.
/// Earlier writes and x87 effects are preserved.
pub fn factor_17ee0(
    matrix: &mut [u32; 16],
    pivots: &mut [u32; 4],
    determinant_sign: &mut u32,
    stack: &mut X87Stack,
) -> Result<(), MatrixInverseError> {
    *determinant_sign = ONE;
    let mut scales = [0; 4];
    for row in 0..4 {
        stack.fld_m32(ZERO);
        for column in 0..4 {
            stack.fld_m32(matrix[row * 4 + column]);
            stack.fabs();
            let candidate = stack.fst_m32();
            let status = stack.fcomp_st1();
            if status & 0x4100 == 0 {
                stack.fstp_st0();
                stack.fld_m32(candidate);
            }
        }
        stack.fld_m32(ONE);
        stack.fdiv_st0_st1();
        scales[row] = stack.fstp_m32();
        stack.fstp_st0();
    }

    // The native stack slot survives column iterations.
    let mut selected = None;
    for column in 0..4 {
        for row in 0..column {
            residual(matrix, row, column, row, stack);
            matrix[row * 4 + column] = stack.fstp_m32();
        }

        let mut biggest = ZERO;
        for row in column..4 {
            residual(matrix, row, column, column, stack);
            matrix[row * 4 + column] = stack.fst_m32();
            stack.fabs();
            stack.fmul_m32(scales[row]);
            stack.fld_st(0);
            let status = stack.fcomp_m32(biggest);
            if status & 0x0100 == 0 {
                biggest = stack.fstp_m32();
                selected = Some(row);
            } else {
                stack.fstp_st0();
            }
        }

        let pivot = selected.ok_or(MatrixInverseError::UnselectedPivot {
            column: column as u32,
        })?;
        if pivot != column {
            for word in 0..4 {
                stack.fld_m32(matrix[pivot * 4 + word]);
                let current = matrix[column * 4 + word];
                matrix[pivot * 4 + word] = current;
                matrix[column * 4 + word] = stack.fstp_m32();
            }
            stack.fld_m32(*determinant_sign);
            stack.fchs();
            *determinant_sign = stack.fstp_m32();
            scales[pivot] = scales[column];
        }
        pivots[column] = pivot as u32;

        stack.fld_m32(matrix[column * 4 + column]);
        let status = stack.fcomp_m32(ZERO);
        if status & 0x4000 != 0 {
            matrix[column * 4 + column] = SMALL_PIVOT;
        }
        if column != 3 {
            stack.fld_m32(ONE);
            stack.fdiv_m32(matrix[column * 4 + column]);
            let reciprocal = stack.fstp_m32();
            for row in column + 1..4 {
                stack.fld_m32(reciprocal);
                stack.fmul_m32(matrix[row * 4 + column]);
                matrix[row * 4 + column] = stack.fstp_m32();
            }
        }
    }
    Ok(())
}

/// AniMesh.dll RVA 0x26a0. Solve using the in-place factors and pivot indices.
///
/// # Errors
/// Returns an error at the first out-of-range pivot. Earlier RHS writes remain.
pub fn solve_26a0(
    matrix: &[u32; 16],
    pivots: &[u32; 4],
    rhs: &mut [u32; 4],
    stack: &mut X87Stack,
) -> Result<(), MatrixInverseError> {
    let mut first_active = None;
    for row in 0..4 {
        let pivot = pivot_index(pivots[row], row, 0x26ba)?;
        stack.fld_m32(rhs[pivot]);
        rhs[pivot] = rhs[row];
        if let Some(first) = first_active {
            for column in first..row {
                stack.fld_m32(matrix[row * 4 + column]);
                stack.fmul_m32(rhs[column]);
                stack.fsubp_st1();
            }
        } else {
            // FCOM leaves the loaded RHS in ST(0), including for unordered values.
            let status = stack.fcom_m64(0);
            if status & 0x4000 == 0 {
                first_active = Some(row);
            }
        }
        rhs[row] = stack.fstp_m32();
    }

    for row in (0..4).rev() {
        stack.fld_m32(rhs[row]);
        for column in row + 1..4 {
            stack.fld_m32(matrix[row * 4 + column]);
            stack.fmul_m32(rhs[column]);
            stack.fsubp_st1();
        }
        stack.fdiv_m32(matrix[row * 4 + row]);
        rhs[row] = stack.fstp_m32();
    }
    Ok(())
}

/// Form each inverse column by solving for the corresponding unit vector.
/// AniMesh uses 0x17ee0/0x26a0 and Effect uses their 0x5140/0x5070 copies.
pub fn inverse_4x4(
    mut factors: [u32; 16],
    stack: &mut X87Stack,
) -> Result<[u32; 16], MatrixInverseError> {
    let mut pivots = [0; 4];
    let mut sign = 0;
    factor_17ee0(&mut factors, &mut pivots, &mut sign, stack)?;
    let mut result = [0; 16];
    for column in 0..4 {
        let mut rhs = [0; 4];
        rhs[column] = ONE;
        solve_26a0(&factors, &pivots, &mut rhs, stack)?;
        for row in 0..4 {
            result[row * 4 + column] = rhs[row];
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
