//! World3D.dll manual input values and relative axis transitions.

use fparkan_x87::X87Stack;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const MINUS_ONE: u32 = 0xbf80_0000;
const LIMIT: u32 = 0x3f7f_be77;
const NEGATIVE_LIMIT: u32 = 0xbf7f_be77;
const CENT: u32 = 0x3c23_d70a;
const MOUSE_SCALE: u32 = 0x3bc4_9ba6;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Fields of the mutable control row read by World3D.dll RVA 0x10a50.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualAxisRow {
    pub scan: u32,
    pub transition_kind: u32,
    pub command: u32,
    pub value: u32,
    pub baseline: u32,
    pub duration: u32,
    pub active: u32,
    pub started: u32,
}

/// One manager override. Floating-point fields contain binary32 words.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualAxisOverride {
    pub enabled: u8,
    pub baseline: u32,
    pub magnitude: u32,
    pub duration: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualAxisManager {
    /// Native fields +0x3d, +0x44, +0x4c and +0x50.
    pub command_19_20: ManualAxisOverride,
    /// Native fields +0x3e, +0x40, +0x48 and +0x54.
    pub command_4: ManualAxisOverride,
}

/// World3D globals consumed by the value function. The clock is the game
/// epoch word at RVA 0x32a38. Floating-point fields retain their raw bits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualAxisSources {
    pub now_ms: u32,
    pub filtered: [u32; 2],
    pub mouse_sign: [u32; 2],
    pub joystick: [i32; 6],
    pub joystick_sign: [u32; 2],
    pub joystick_sensitivity: u32,
}

// The comparisons use FCOM's ordered strict bounds. Unordered remains live.
fn saturate(stack: &mut X87Stack) {
    if stack.fcom_m32(LIMIT) & (C0 | C3) == 0 {
        stack.fstp_st0();
        stack.fld_m32(ONE);
    } else if stack.fcom_m32(NEGATIVE_LIMIT) & (C0 | C3) == C0 {
        stack.fstp_st0();
        stack.fld_m32(MINUS_ONE);
    }
}

fn override_target(
    row_value: u32,
    selected: ManualAxisOverride,
    stack: &mut X87Stack,
) -> (u32, u32) {
    stack.fld_m32(selected.baseline);
    stack.fld_m32(row_value);
    let target = if stack.fcomp_m32(ZERO) & C0 != 0 {
        stack.fld_m32(selected.magnitude);
        stack.fchs();
        stack.fstp_m32()
    } else {
        selected.magnitude
    };
    (target, selected.duration)
}

/// World3D.dll RVA 0x10a50. Returns the value live in ST(0). A completed
/// timed transition may clear the row's active word at +0x80.
pub fn manual_axis_value_10a50(
    row: &mut ManualAxisRow,
    previous: u32,
    manager: &ManualAxisManager,
    sources: &ManualAxisSources,
    stack: &mut X87Stack,
) {
    if (0x1fe..=0x1ff).contains(&row.scan) {
        let axis = (row.scan - 0x1fe) as usize;
        stack.fld_m32(sources.filtered[axis]);
        stack.fmul_m32(MOUSE_SCALE);
        saturate(stack);
        stack.fmul_m32(sources.mouse_sign[axis]);
        stack.fmul_m32(row.value);
        return;
    }
    if (0x24e..=0x253).contains(&row.scan) {
        let axis = (row.scan - 0x24e) as usize;
        let sample = if axis == 3 {
            (sources.joystick[axis] as u32).wrapping_add(0xffff_0001) as i32
        } else {
            sources.joystick[axis]
        };
        stack.fild_m32(sample);
        if axis < 2 {
            stack.fmul_m32(sources.joystick_sign[axis]);
        }
        stack.fmul_m32(sources.joystick_sensitivity);
        stack.fmul_m32(CENT);
        stack.fmul_m32(row.value);
        saturate(stack);
        return;
    }

    let (target, duration) = if manager.command_19_20.enabled != 0
        && row.transition_kind == 1
        && matches!(row.command, 19 | 20)
    {
        override_target(row.value, manager.command_19_20, stack)
    } else if manager.command_4.enabled != 0 && row.transition_kind == 1 && row.command == 4 {
        override_target(row.value, manager.command_4, stack)
    } else {
        stack.fld_m32(row.baseline);
        (row.value, row.duration)
    };

    if duration == 0 {
        stack.fstp_st0();
        stack.fld_m32(target);
    } else {
        let elapsed = sources.now_ms.wrapping_sub(row.started);
        stack.fild_m64(i64::from(elapsed));
        stack.fidiv_m32(duration as i32);
        if stack.fcom_m32(LIMIT) & (C0 | C3) == 0 {
            stack.fstp_st0();
            stack.fld_m32(ONE);
        }
        if row.transition_kind == 0 {
            stack.fsubr_m32(ONE);
            if stack.fcom_m32(CENT) & (C0 | C3) == C0 {
                stack.fstp_st0();
                stack.fstp_st0();
                stack.fld_m32(target);
                row.active = 0;
                return;
            }
        }

        stack.fld_m32(previous);
        let direction = stack.fcomp_m32(target) & (C0 | C3);
        stack.fmulp_st(1);
        if direction == C0 {
            stack.fadd_m32(previous);
        } else {
            stack.fsubr_m32(previous);
        }

        stack.fld_m32(target);
        stack.fsub_m32(previous);
        if stack.fcom_m32(ZERO) & C0 != 0 {
            stack.fchs();
        }
        stack.fld_st(1);
        stack.fsub_m32(previous);
        if stack.fcom_m32(ZERO) & C0 != 0 {
            stack.fchs();
        }
        stack.fxch(1);
        let distance = stack.fcompp() & (C0 | C3);
        if distance == C0 || distance == C3 {
            stack.fstp_st0();
            stack.fld_m32(target);
            if row.transition_kind == 0 {
                row.active = 0;
            }
        }
    }
    saturate(stack);
}

/// Fields of the FB40 action row outside the value leaf.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualAxisAction {
    /// Row +0 selects relative input for mouse and joystick axes.
    pub source: u32,
    /// Descriptor tag at +0x64, currently turret 1 or view 4.
    pub tag: u32,
    /// Signed matching-descriptor ordinal at +0x70.
    pub ordinal: i32,
    /// Nonzero at +0x74 selects clamping.
    pub clamp: u32,
    pub row: ManualAxisRow,
}

/// The current Control owner and World3D manager gates used by FB40.
/// Physical slots are shared with the other manual command handlers.
pub trait ManualAxisHost {
    type Error;

    /// Manager byte +0x32.
    fn dispatch_enabled(&self) -> u8;
    /// Manager byte +0x58 + 4 * physical.
    fn slot_enabled(&self, physical: u32) -> Result<u8, Self::Error>;
    /// Manager byte +0x31.
    fn axis_enabled(&self) -> u8;
    /// Control outer +0x24, inclusive physical start. A negative result is a miss.
    fn find(&mut self, start: u32, tag: u32) -> Result<i32, Self::Error>;
    /// Control outer +0x0c, selector 1. `None` supplies three positive zeros.
    /// The nonpositive ordinal path can pass the physical sentinel 0xffffffff.
    fn read_phase(
        &mut self,
        physical: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<[u32; 3]>, Self::Error>;
    /// Control outer +0x38. Receives all three words, including unchanged ones.
    fn write_phase(
        &mut self,
        physical: u32,
        phase: [u32; 3],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub enum ManualAxisDispatchError<E> {
    Host(E),
    UnsupportedCommand { command: u32 },
    UnsupportedRootTag,
}

fn phase_word(stack: &mut X87Stack, clamp: u32) -> u32 {
    let upper = stack.fcom_m32(ONE);
    if clamp == 0 {
        if upper & C0 == 0 {
            stack.fsub_m32(ONE);
        } else {
            let lower = stack.fcom_m32(ZERO) & (C0 | C3);
            if lower == C0 || lower == C3 {
                stack.fadd_m32(ONE);
            }
        }
    } else if upper & (C0 | C3) == 0 {
        stack.fstp_st0();
        stack.fld_m32(ONE);
    } else if stack.fcom_m32(ZERO) & (C0 | C3) == C0 {
        stack.fstp_st0();
        stack.fld_m32(ZERO);
    }
    stack.fstp_m32()
}

/// World3D.dll RVA 0xfb40, commands 5 and 6 for Control tags 1 and 4.
/// The host owns physical lookup and the Control phase setter. The value leaf
/// and all phase arithmetic share the caller's x87 state with that setter.
pub fn manual_axis_dispatch_fb40<H: ManualAxisHost>(
    action: &mut ManualAxisAction,
    manager: &ManualAxisManager,
    sources: &ManualAxisSources,
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<(), ManualAxisDispatchError<H::Error>> {
    if host.dispatch_enabled() == 0 || action.row.active == 0 {
        return Ok(());
    }
    let axis = match action.row.command {
        5 => 0,
        6 => 1,
        command => return Err(ManualAxisDispatchError::UnsupportedCommand { command }),
    };
    if action.tag == 0 {
        return Err(ManualAxisDispatchError::UnsupportedRootTag);
    }

    let mut physical = u32::MAX;
    if action.ordinal > 0 {
        let mut start = 0;
        for _ in 0..action.ordinal {
            let found = host
                .find(start, action.tag)
                .map_err(ManualAxisDispatchError::Host)?;
            if found < 0 {
                action.row.active = 0;
                return Ok(());
            }
            physical = found as u32;
            start = physical.wrapping_add(1);
        }
    }

    if action.ordinal != -1 {
        let mut phase = host
            .read_phase(physical, stack)
            .map_err(ManualAxisDispatchError::Host)?
            .unwrap_or([0; 3]);
        if physical != u32::MAX
            && host
                .slot_enabled(physical)
                .map_err(ManualAxisDispatchError::Host)?
                != 0
            && host.axis_enabled() != 0
        {
            manual_axis_value_10a50(&mut action.row, phase[axis], manager, sources, stack);
            let scan = action.row.scan;
            if action.source != 0
                && ((0x1fe..=0x1ff).contains(&scan) || (0x24e..=0x253).contains(&scan))
            {
                stack.fadd_m32(phase[axis]);
            }
            phase[axis] = phase_word(stack, action.clamp);
            host.write_phase(physical, phase, stack)
                .map_err(ManualAxisDispatchError::Host)?;
        }
    }

    if action.row.active != 2 && action.row.duration == 0 {
        action.row.active = 0;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
