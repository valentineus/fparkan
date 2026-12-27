//! Shared MSVC math runtime, the masked-exception GOG path at CW 0x007f.

use crate::X87Stack;

mod dosmaperr;
pub mod floor;
mod inverse_trig;

pub use dosmaperr::dosmaperr;
pub use inverse_trig::{ci_acos, ci_asin};

/// Shared 21-byte CRT routine. The entry receives its exponent in ST(0).
/// ai.dll 0x23c80, ArealMap.dll 0x30b80, Behavior.dll 0x50800,
/// Control.dll 0x344e0, Effect.dll 0x16420, iron3d.dll 0xbba30,
/// Ngi32.dll 0x2ce60, Terrain.dll 0x5efb0 and Wizard.dll 0x6130.
pub(crate) fn exp2_in_place(stack: &mut X87Stack) {
    x87!(@stack stack;
        "fld st(0)", "frndint", "fsubr st(1), st(0)", "fxch st(1)", "fchs",
        "f2xm1", "fld1", "faddp st(1), st(0)", "fscale", "fstp st(1)";
    );
}

/// Isolated entry, with the result and status taken before the caller pops ST(0).
pub fn exp2stack(value: crate::Real) -> (crate::Real, u16) {
    let mut stack = X87Stack::EMPTY;
    stack.fld_m80(value);
    exp2_in_place(&mut stack);
    (stack.st[0], stack.status)
}
