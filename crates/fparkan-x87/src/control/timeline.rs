//! Control.dll timeline sampling, initialization, target updates and clock timing.

use crate::X87Stack;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
const MINUS_ONE: u32 = 0xbf80_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Device +0x0c, +0x10 and +0x14. Start and end are milliseconds,
/// and inverse is the reciprocal interval in 1/ms. All are binary32 words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineClock {
    pub start_ms: u32,
    pub end_ms: u32,
    pub inverse_ms: u32,
}

impl TimelineClock {
    /// Control.dll RVA 0x22120. Extend the shared deadline by the selected
    /// track's travel time. The authored rate and the effective binding's
    /// cyclic flag are independent of the track's runtime wrap byte.
    pub fn extend_end_22120(
        &mut self,
        bindings: &[TimelineBinding],
        rows: &[TimelineTrack],
        row_position: u32,
        multiplier: u32,
        stack: &mut X87Stack,
    ) -> Result<(), TimelineError> {
        let row = rows
            .get(row_position as usize)
            .ok_or(TimelineError::MissingRow { row_position })?;
        let binding = binding_at(bindings, row, row_position as usize)?;

        stack.fld_m32(row.target);
        stack.fsub_m32(row.previous);
        stack.fcom_m32(ZERO);
        if stack.status & C0 != 0 {
            stack.fchs();
        }
        if binding.binding_flags & 1 != 0 {
            stack.fcom_m32(HALF);
            if stack.status & (C0 | C3) == 0 {
                stack.fsubr_m32(ONE);
            }
        }
        stack.fld_m32(0x447a_0000); // 1000 milliseconds per second
        stack.fmul_st0_st1();
        stack.fld_m32(multiplier);
        stack.fmul_m32(binding.rate);
        stack.fdivp_st1();
        stack.fadd_m32(self.start_ms);
        let candidate = stack.fstp_m32();
        stack.fstp_st0();

        stack.fld_m32(self.end_ms);
        if stack.fcomp_m32(candidate) & (C0 | C3) != 0 {
            self.end_ms = candidate;
        }
        Ok(())
    }

    /// Control.dll RVA 0x221b0. The difference stays live on x87 through
    /// division, including when it exceeds the binary32 exponent range.
    pub fn update_inverse_221b0(&mut self, stack: &mut X87Stack) {
        stack.fld_m32(self.end_ms);
        stack.fsub_m32(self.start_ms);
        if stack.fcom_m32(ZERO) & (C0 | C3) != 0 {
            stack.fstp_st0();
            self.inverse_ms = ONE;
        } else {
            stack.fld_m32(ONE);
            stack.fdiv_st0_st1();
            self.inverse_ms = stack.fstp_m32();
            stack.fstp_st0();
        }
    }
}

/// Binding data shared by source tracks. The flag words belong to separate
/// native objects and remain unchanged during sampling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineBinding {
    pub node: u32,
    pub binding_flags: u32,
    pub authored_flags: u32,
    pub initial: u32,
    /// Authored track rate at +0x18, as a binary32 word.
    pub rate: u32,
}

/// One source track. The binding index addresses the owner's binding table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineTrack {
    pub binding: u32,
    pub current: u32,
    pub previous: u32,
    pub target: u32,
    pub wrap: u8,
}

impl TimelineTrack {
    /// Control.dll RVA 0x2b370. The current and target words are copied
    /// before the target is wrapped or clamped.
    pub fn set_target_2b370(&mut self, target: u32, stack: &mut X87Stack) {
        self.previous = self.current;
        self.target = target;
        if self.wrap != 0 {
            stack.fld_m32(target);
            if stack.fcomp_m32(ONE) & (C0 | C3) == 0 {
                stack.fld_m32(target);
                stack.fsub_m32(ONE);
                self.target = stack.fstp_m32();
            }
            stack.fld_m32(self.target);
            if stack.fcomp_m32(ZERO) & C0 != 0 {
                stack.fld_m32(self.target);
                stack.fadd_m32(ONE);
                self.target = stack.fstp_m32();
            }
        } else {
            stack.fld_m32(ONE);
            let selected = if stack.fcomp_m32(target) & C0 != 0 {
                ONE
            } else {
                target
            };
            stack.fld_m32(ZERO);
            self.target = if stack.fcomp_m32(selected) & (C0 | C3) != 0 {
                selected
            } else {
                ZERO
            };
        }
    }
}

/// Calls made to the device or its AniMesh provider, in native order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineCall {
    Raw { node: u32, current: u32 },
    Offset,
    Pose { node: u32, phase: u32, weight: u32 },
    Event { node: u32, code: u32, mask: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineError {
    /// A linked first row would read before the native track array.
    FirstRowLinked,
    /// The requested track position is outside the device's track array.
    MissingRow { row_position: u32 },
    /// The source track refers outside the owner's binding table.
    MissingBinding { row: usize, binding: u32 },
}

fn binding_at<'a>(
    bindings: &'a [TimelineBinding],
    row: &TimelineTrack,
    index: usize,
) -> Result<&'a TimelineBinding, TimelineError> {
    bindings
        .get(row.binding as usize)
        .ok_or(TimelineError::MissingBinding {
            row: index,
            binding: row.binding,
        })
}

/// Control.dll RVA 0x219b0. Each track retains nonnegative phase words and
/// receives the low wrap byte from its effective binding flags.
pub fn initialize_tracks_219b0(
    bindings: &[TimelineBinding],
    rows: &mut [TimelineTrack],
    stack: &mut X87Stack,
) -> Result<(), TimelineError> {
    for (index, row) in rows.iter_mut().enumerate() {
        let binding = binding_at(bindings, row, index)?;
        stack.fld_m32(binding.initial);
        stack.fld_m32(row.current);
        if stack.fcomp_m32(ZERO) & C0 != 0 {
            row.current = stack.fst_m32();
        }
        stack.fld_m32(row.previous);
        if stack.fcomp_m32(ZERO) & C0 != 0 {
            row.previous = stack.fst_m32();
        }
        stack.fld_m32(row.target);
        if stack.fcomp_m32(ZERO) & C0 != 0 {
            row.target = stack.fstp_m32();
        } else {
            stack.fstp_st0();
        }
        row.wrap = (binding.binding_flags & 1) as u8;
    }
    Ok(())
}

/// Control.dll RVA 0x21a30. The callback returns the device offset word for
/// `Offset`; its return value is ignored for all other calls.
pub fn timeline_sample_21a30(
    clock: TimelineClock,
    bindings: &[TimelineBinding],
    rows: &mut [TimelineTrack],
    now_ms: u32,
    stack: &mut X87Stack,
    mut call: impl FnMut(TimelineCall) -> u32,
) -> Result<(), TimelineError> {
    if let Some(row) = rows.first() {
        if binding_at(bindings, row, 0)?.binding_flags & 0x40 != 0 {
            return Err(TimelineError::FirstRowLinked);
        }
    }

    stack.fld_m32(now_ms);
    let factor = if stack.fcomp_m32(clock.end_ms) & C0 != 0 {
        stack.fld_m32(now_ms);
        stack.fsub_m32(clock.start_ms);
        stack.fmul_m32(clock.inverse_ms);
        stack.fstp_m32()
    } else {
        ONE
    };

    for i in 0..rows.len() {
        let row = rows[i];
        let binding = binding_at(bindings, &row, i)?;
        let current = if binding.binding_flags & 0x40 != 0 {
            rows[i - 1].current
        } else {
            stack.fld_m32(row.target);
            stack.fsub_m32(row.previous);
            if binding.binding_flags & 1 != 0 {
                stack.fcom_m32(ZERO);
                stack.fld_st(0);
                if stack.status & C0 != 0 {
                    stack.fchs();
                }
                if stack.fcomp_m32(HALF) & C0 == 0 {
                    let correction = if stack.fcom_m32(ZERO) & C3 != 0 {
                        ZERO
                    } else if stack.fcom_m32(ZERO) & (C0 | C3) != 0 {
                        MINUS_ONE
                    } else {
                        ONE
                    };
                    stack.fld_m32(correction);
                    stack.fxch(1);
                    stack.fsub_st0_st(1);
                    stack.fxch(1);
                    stack.fstp_st0();
                }
                stack.fmul_m32(factor);
                stack.fadd_m32(row.previous);
                let mut value = stack.fst_m32();
                // The upper test uses the live sum. The lower test reloads
                // the stored binary32 value.
                if stack.fcomp_m32(ONE) & (C0 | C3) == 0 {
                    stack.fld_m32(value);
                    stack.fsub_m32(ONE);
                    value = stack.fstp_m32();
                }
                stack.fld_m32(value);
                if stack.fcomp_m32(ZERO) & C0 != 0 {
                    stack.fld_m32(value);
                    stack.fadd_m32(ONE);
                    value = stack.fstp_m32();
                }
                value
            } else {
                stack.fmul_m32(factor);
                stack.fadd_m32(row.previous);
                let value = stack.fstp_m32();
                stack.fld_m32(ZERO);
                let selected = if stack.fcomp_m32(value) & (C0 | C3) != 0 {
                    value
                } else {
                    ZERO
                };
                stack.fld_m32(ONE);
                if stack.fcomp_m32(selected) & C0 != 0 {
                    ONE
                } else {
                    selected
                }
            }
        };
        rows[i].current = current;
        if binding.binding_flags & 0x10 != 0 {
            call(TimelineCall::Raw {
                node: binding.node,
                current,
            });
        }

        if binding.binding_flags & 4 == 0 {
            stack.fld_m32(ZERO);
            if i == 0 {
                stack.fstp_st0();
                stack.fld_m32(call(TimelineCall::Offset));
            }
            stack.fadd_m32(current);
            let mut rendered = stack.fstp_m32();
            if binding.authored_flags & 1 != 0 {
                stack.fld_m32(rendered);
                if stack.fcomp_m32(ONE) & (C0 | C3) == 0 {
                    stack.fld_m32(rendered);
                    stack.fsub_m32(ONE);
                    rendered = stack.fstp_m32();
                }
                stack.fld_m32(rendered);
                if stack.fcomp_m32(ZERO) & C0 != 0 {
                    stack.fld_m32(rendered);
                    stack.fadd_m32(ONE);
                    rendered = stack.fstp_m32();
                }
            } else {
                stack.fld_m32(ONE);
                let selected = if stack.fcomp_m32(rendered) & C0 != 0 {
                    ONE
                } else {
                    rendered
                };
                stack.fld_m32(ZERO);
                rendered = if stack.fcomp_m32(selected) & (C0 | C3) != 0 {
                    selected
                } else {
                    ZERO
                };
            }
            if binding.authored_flags & 2 != 0 {
                stack.fld_m32(ONE);
                stack.fsub_m32(rendered);
                rendered = stack.fstp_m32();
            }
            call(TimelineCall::Pose {
                node: binding.node,
                phase: rendered,
                weight: ONE,
            });
        }

        if binding.binding_flags & 0x100 != 0 {
            stack.fld_m32(current);
            let code = if stack.fcomp_m32(ZERO) & C3 != 0 {
                0x100
            } else {
                0x101
            };
            call(TimelineCall::Event {
                node: binding.node,
                code,
                mask: 0x20,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
