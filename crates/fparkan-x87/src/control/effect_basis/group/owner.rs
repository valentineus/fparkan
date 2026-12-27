//! Control.dll +2800 owner scheduling and link release.

use super::EffectArithmetic;

/// The owner fields used by effect group types 15 and 17.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectGroupOwnerState {
    /// Owner +0x04, the link vtable passed by address to slot +0x1c.
    pub link: u32,
    /// Owner +0x50.
    pub class: u32,
    /// Owner +0x104.
    pub flags: u32,
    /// Owner +0xe4, binary32 offset added to the clock.
    pub clock_offset: u32,
    /// Owner +0x4b8, unsigned clock word.
    pub clock: u32,
    /// Owner +0x550, scheduling selector.
    pub selector: u32,
    /// Owner +0x59c, binary32 scheduled clock.
    pub scheduled_clock: u32,
    /// Owner +0x5b0.
    pub link_active: u8,
}

// Control.dll +0x2800 type 15. A true result permits the caller to notify
// owner +0x34 through slot +0x08 after checking that interface.
pub(super) fn schedule_2800(
    owner: &mut EffectGroupOwnerState,
    fp: &mut EffectArithmetic<'_>,
) -> bool {
    if owner.selector == 0xfffe {
        return false;
    }
    owner.selector = 0xfffe;
    if owner.flags & 0x1000_0000 != 0 || owner.class == 3 {
        return false;
    }
    fp.stack.fild_m64(i64::from(owner.clock));
    fp.stack.fadd_m32(owner.clock_offset);
    owner.scheduled_clock = fp.stack.fstp_m32();
    true
}

// Control.dll +0x2800 type 17. The caller then invokes the link's slot +0x1c
// with the address of owner +0x04.
pub(super) fn clear_link_2800(owner: &mut EffectGroupOwnerState) {
    owner.link_active = 0;
}
