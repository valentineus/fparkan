//! Control.dll manual turret and view phase writes.

use crate::X87Stack;

/// The two turret fields reset after a changed manual phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurretAimReset {
    pub ec: u32,
    pub f0: u32,
}

/// The resolved device at the selected owner slot. `ready` is the same byte
/// used by the timeline scheduler.
pub enum ManualPhaseTarget<'a> {
    Turret {
        phase: &'a mut [u32; 3],
        ready: &'a mut u8,
        accumulator: &'a mut u32,
        aim: &'a mut TurretAimReset,
    },
    View {
        phase: &'a mut [u32; 3],
        ready: &'a mut u8,
    },
    Unsupported,
}

/// Control.dll RVA 0x28b90. The +0xf0 store precedes the +0xec store.
pub fn reset_28b90(aim: &mut TurretAimReset) {
    aim.f0 = 0;
    aim.ec = 3;
}

/// Control.dll RVA 0x2eb70. The caller resolves the physical device slot and
/// descriptor tag. Ordered inequality on any axis triggers the write.
pub fn write_phase_2eb70(
    target: ManualPhaseTarget<'_>,
    requested: [u32; 3],
    stack: &mut X87Stack,
    errno: &mut u32,
) {
    let old = match &target {
        ManualPhaseTarget::Turret { phase, .. } | ManualPhaseTarget::View { phase, .. } => **phase,
        ManualPhaseTarget::Unsupported => return,
    };
    let mut changed = false;
    for i in 0..3 {
        stack.fld_m32(old[i]);
        if stack.fcomp_m32(requested[i]) & 0x4000 == 0 {
            changed = true;
            break;
        }
    }
    if !changed {
        return;
    }

    match target {
        ManualPhaseTarget::Turret {
            phase,
            ready,
            accumulator,
            aim,
        } => {
            stack.fld_m32(requested[0]);
            stack.fsub_m32(old[0]);
            stack.fadd_m32(*accumulator);
            *accumulator = stack.fst_m32();
            let value = stack.fstp_m64();
            crate::crt::floor::floor_583b3(stack, errno, value);
            stack.fsubr_m32(*accumulator);
            *accumulator = stack.fstp_m32();
            *phase = requested;
            *ready = 0;
            reset_28b90(aim);
        }
        ManualPhaseTarget::View { phase, ready } => {
            *phase = requested;
            *ready = 0;
        }
        ManualPhaseTarget::Unsupported => unreachable!(),
    }
}

#[cfg(test)]
mod tests;
