//! World3D.dll manual mouse accumulation and filtering.

use super::InputSnapshot;
use fparkan_x87::X87Stack;

/// Persistent cells used by the mouse portion of World3D.dll RVA 0xf100.
/// Floating-point fields retain their binary32 words.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ManualMouseState {
    /// Last WinMM timeGetTime sample, RVA 0x795268.
    pub last_ms: u32,
    /// Accumulating signed axes, RVA 0x795258.
    pub pending: [i32; 3],
    /// Published signed axes, RVA 0x79524c.
    pub committed: [i32; 3],
    /// Alternating publication flag, RVA 0x23528.
    pub publish_flag: u32,
    /// Whether the previous sample contained XY motion, RVA 0x795248.
    pub had_xy_motion: u32,
    /// Previous filter outputs, RVA 0x795224 and 0x795228.
    pub history: [u32; 2],
    /// Visible filter outputs, RVA 0x79521c and 0x795220.
    pub filtered: [u32; 2],
}

/// World3D.dll RVA 0xf16c through 0xf2b1.
///
/// `now_ms` is the recorded WinMM timeGetTime word. It is independent of the
/// simulation step duration. `sensitivity` is the binary32 word at RVA 0x234d0.
pub fn manual_mouse_cadence_f100(
    input: &mut InputSnapshot,
    state: &mut ManualMouseState,
    now_ms: u32,
    sensitivity: u32,
    stack: &mut X87Stack,
) {
    if input.active == 0 {
        return;
    }

    let elapsed = now_ms.wrapping_sub(state.last_ms);
    let publish = elapsed > 25 || state.publish_flag != 0;
    state.last_ms = now_ms;
    for (pending, raw) in state.pending.iter_mut().zip(input.mouse_shift) {
        *pending = pending.wrapping_add(raw);
    }
    if publish {
        state.committed = state.pending;
        state.pending = [0; 3];
    }
    state.publish_flag = u32::from(!publish);

    let [x, y, _] = state.committed;
    if x == 0 && y == 0 {
        if state.had_xy_motion != 0 {
            state.filtered = [0; 2];
            state.history = [0; 2];
            state.had_xy_motion = 0;
            input.mouse_state = 1;
        } else {
            input.mouse_state = 0;
        }
        return;
    }

    state.had_xy_motion = 1;
    const DAMPING: u32 = 0x3f73_3333;
    const HISTORY: u32 = 0x3d4c_cccd;
    const Y_SCALE: u32 = 0x3f99_999a;
    stack.fild_m32(x);
    stack.fmul_m32(sensitivity);
    stack.fmul_m32(DAMPING);
    stack.fld_m32(state.history[0]);
    stack.fmul_m32(HISTORY);
    stack.faddp_st1();
    state.filtered[0] = stack.fst_m32();
    stack.fild_m32(y);
    stack.fmul_m32(sensitivity);
    stack.fmul_m32(Y_SCALE);
    stack.fmul_m32(DAMPING);
    stack.fld_m32(state.history[1]);
    stack.fmul_m32(HISTORY);
    stack.faddp_st1();
    state.filtered[1] = stack.fst_m32();
    stack.fxch(1);
    state.history[0] = stack.fstp_m32();
    state.history[1] = stack.fstp_m32();
    input.mouse_state = 1;
}

#[cfg(test)]
mod tests;
