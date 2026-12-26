//! Control.dll rate-limited timeline target updates.

use super::{
    binding_at, TimelineBinding, TimelineError, TimelineTrack, C0, C3, HALF, MINUS_ONE, ONE, ZERO,
};
use crate::X87Stack;

// The native sign selection reloads the saved displacement for its second
// comparison. An unordered comparison takes the C3 path.
fn displacement_sign(displacement: u32, stack: &mut X87Stack) {
    stack.fld_m32(displacement);
    if stack.fcomp_m32(ZERO) & C3 != 0 {
        stack.fld_m32(ZERO);
    } else {
        stack.fld_m32(displacement);
        let status = stack.fcomp_m32(ZERO);
        stack.fld_m32(if status & (C0 | C3) != 0 {
            MINUS_ONE
        } else {
            ONE
        });
    }
}

/// Control.dll RVA 0x289f0. Limit the requested target using the authored
/// rate and signed elapsed seconds, then apply the track's own wrapping mode.
pub fn limit_target_289f0(
    bindings: &[TimelineBinding],
    rows: &mut [TimelineTrack],
    row_position: u32,
    target: u32,
    seconds: u32,
    stack: &mut X87Stack,
) -> Result<(), TimelineError> {
    let row = rows
        .get_mut(row_position as usize)
        .ok_or(TimelineError::MissingRow { row_position })?;
    let binding = binding_at(bindings, row, row_position as usize)?;
    let current = row.current;

    stack.fld_m32(target);
    stack.fsub_m32(current);
    let status = stack.fcom_m32(ZERO);
    let mut displacement = stack.fst_m32();
    if status & C0 != 0 {
        stack.fchs();
    }
    if binding.binding_flags & 1 != 0 && stack.fcom_m32(HALF) & (C0 | C3) == 0 {
        displacement_sign(displacement, stack);
        stack.fxch(1);
        stack.fsub_m32(ONE);
        stack.fmul_st0_st1();
        displacement = stack.fst_m32();
        stack.fxch(1);
        stack.fstp_st0();
        if stack.fcom_m32(ZERO) & C0 != 0 {
            stack.fchs();
        }
    }

    stack.fld_m32(seconds);
    stack.fmul_m32(binding.rate);
    stack.fxch(1);
    let status = stack.fcompp();
    let selected = if status & (C0 | C3) == 0 {
        displacement_sign(displacement, stack);
        stack.fmul_m32(binding.rate);
        stack.fmul_m32(seconds);
        stack.fadd_m32(current);
        stack.fstp_m32()
    } else {
        target
    };
    row.set_target_2b370(selected, stack);
    Ok(())
}

#[cfg(test)]
mod tests;
