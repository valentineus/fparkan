//! World3D.dll RVA 0x13a6c..0x13b26, deferred scene deletion sweep.

use super::DeletionContext;

/// Additional live state used by the sweep. Calls may change any slots, the
/// count, and the clocks before control returns.
pub trait DrainContext: DeletionContext {
    fn set_delay(&mut self, delay: u32);
    /// Resolve the current parent slot +0x14 once and call it with ECX=scene.
    fn detach_pending(&mut self, parent: u32, scene: u32) -> u32;
    fn last_sweep_word(&mut self) -> i32;
    fn clock_lo(&mut self) -> u32;
    fn clock_hi(&mut self) -> u32;
}

/// Raw subtraction result and the overflow flag of the high SBB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SweepDelta {
    pub low: u32,
    pub high: u32,
    pub high_overflow: bool,
}

impl SweepDelta {
    /// Subtract the sign-extended last sweep word from the two clock words.
    pub fn since_last_sweep(last: i32, low: u32, high: u32) -> Self {
        let (low, borrow) = low.overflowing_sub(last as u32);
        let rhs = (last >> 31) + i32::from(borrow);
        let (high, high_overflow) = (high as i32).overflowing_sub(rhs);
        Self {
            low,
            high: high as u32,
            high_overflow,
        }
    }

    /// World3D.dll RVA 0x13b30..0x13b3e, whether to run the texture sweep.
    pub fn due_13b30(self) -> bool {
        // JS takes precedence over the signed comparison, including on overflow.
        if (self.high as i32) < 0 {
            return false;
        }
        // JG uses the high SBB's ZF and SF=OF. SF is already clear here.
        (self.high != 0 && !self.high_overflow) || self.low > 0x4e20
    }
}

/// Continue after the queue call at World3D.dll RVA 0x13a69.
pub fn drain_pending_13a6c(ctx: &mut impl DrainContext) -> SweepDelta {
    let mut count = ctx.pending_count();
    ctx.set_delay(0);
    let mut index = 0u32;
    while (index as i32) < (count as i32) {
        let scene = ctx.pending(index);
        if scene != 0 {
            if ctx.get_id(scene) != 0 && ctx.handler() != 0 {
                let scene = ctx.pending(index);
                let id = ctx.get_id(scene);
                let handler = ctx.handler();
                ctx.callback(handler, id, 2);
            }
            let scene = ctx.pending(index);
            let parent = ctx.get_parent(scene);
            if parent != 0 {
                let scene = ctx.pending(index);
                ctx.detach_pending(parent, scene);
            }
            let scene = ctx.pending(index);
            if ctx.get_id(scene) != 0 {
                let queue = ctx.queue();
                let scene = ctx.pending(index);
                assert_ne!(
                    queue, 0,
                    "World3D.dll RVA 0x13af2: access to unmapped read address 0x0"
                );
                ctx.unregister(queue, scene);
            }
            let scene = ctx.pending(index);
            ctx.release(scene);
        }
        count = ctx.pending_count();
        index = index.wrapping_add(1);
    }

    let last = ctx.last_sweep_word();
    let clock_lo = ctx.clock_lo();
    let clock_hi = ctx.clock_hi();
    let delta = SweepDelta::since_last_sweep(last, clock_lo, clock_hi);
    ctx.set_pending_count(0);
    delta
}

#[cfg(test)]
mod tests;
