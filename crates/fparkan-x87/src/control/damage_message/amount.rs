//! Control.dll +0xe980 selector 0x31, followed by the shared +0x10ba0 pass.

use crate::{
    control::{
        owner_init::ControlInitImage,
        pose::physical_distribution::{distribute_physical_amount_10ba0, PhysicalDistributionHost},
    },
    X87Stack,
};
use std::num::NonZeroU32;

/// The input pointer may address the owner, its provider rows or external storage.
pub trait DamageAmountHost: PhysicalDistributionHost {
    fn read_amount_input(&mut self, owner: &ControlInitImage) -> Result<u32, Self::Error>;
}

/// Control.dll +0xe980 selector 0x31. The product remains in x87 until the
/// subtraction and the single binary32 store of the delta. The distribution
/// pass receives the same owner, stack and errno.
///
/// # Errors
/// Propagates the first inaccessible input or distribution operation.
pub fn damage_amount_31_e980<H: DamageAmountHost>(
    owner: &mut ControlInitImage,
    base: NonZeroU32,
    host: &mut H,
    stack: &mut X87Stack,
    errno: &mut u32,
) -> Result<u32, H::Error> {
    stack.fld_m32(owner[0x58c / 4]);
    stack.fmul_m32(host.read_amount_input(owner)?);
    stack.fsub_m32(owner[0x590 / 4]);
    let delta = stack.fstp_m32();
    distribute_physical_amount_10ba0(owner, base, delta, 1, 1, host, stack, errno)?;
    Ok(1)
}
