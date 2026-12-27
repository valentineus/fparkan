//! Control.dll tag 2 timeline device completion.

use super::{C0, C3, ONE, ZERO};
use crate::X87Stack;

mod update;
pub use update::*;

/// The physical device words read or written by 0x29be0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag2FinishState {
    pub mode: u32,       // +0x11c
    pub start_ms: u32,   // +0x0c
    pub inverse_ms: u32, // +0x14
    pub charge: u32,     // +0x170
    pub indicator: u32,  // +0x17c
}

/// The callback uses this same physical device and may change its fields.
pub trait Tag2FinishHost {
    type Error;

    fn finish_state(&mut self) -> &mut Tag2FinishState;

    /// Device slot +0x10 leaves the selector value in ST(0).
    fn resource_value(&mut self, selector: u32, stack: &mut X87Stack) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0x29be0. The final clamp copies the selected word directly,
/// preserving an in-range negative zero. An unordered value becomes 1.0.
pub fn finish_29be0<H: Tag2FinishHost>(
    host: &mut H,
    now_ms: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    match host.finish_state().mode {
        4 => {
            stack.fld_m32(now_ms);
            stack.fsub_m32(host.finish_state().start_ms);
            stack.fmul_m32(host.finish_state().inverse_ms);
            host.finish_state().indicator = stack.fstp_m32();
        }
        1 => {
            host.resource_value(9, stack)?;
            if stack.fcom_m32(ZERO) & (C0 | C3) != 0 {
                stack.fstp_st0();
                host.finish_state().indicator = ONE;
            } else {
                stack.fld_m32(host.finish_state().charge);
                stack.fdiv_st0_st1();
                stack.fsubr_m32(ONE);
                host.finish_state().indicator = stack.fstp_m32();
                stack.fstp_st0();
            }
        }
        _ => {}
    }

    stack.fld_m32(ZERO);
    let indicator = host.finish_state().indicator;
    let selected = if stack.fcomp_m32(indicator) & (C0 | C3) != 0 {
        indicator
    } else {
        ZERO
    };
    stack.fld_m32(ONE);
    host.finish_state().indicator = if stack.fcomp_m32(selected) & C0 != 0 {
        ONE
    } else {
        selected
    };
    Ok(())
}

#[cfg(test)]
mod tests;
