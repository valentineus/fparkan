//! Effect.dll's Op4 command initialization.

use super::initialize_command_103b0;
use crate::manager::{
    resources::material::MaterialHost,
    transforms::{read_word, store_stack, EffectArithmetic, TransformError},
};
use fparkan_x87::ngi32::driver::Heap;

/// Effect.dll RVA 0x108c0. Initialize an Op4 command and its reciprocal scale.
/// The shared initializer may change the command's descriptor pointer before
/// the divisor is read. Both calls use the caller's live arithmetic state.
///
/// # Errors
/// Returns the first inaccessible operand or material callback error. A fault
/// leaves preceding writes and x87 effects visible.
pub fn initialize_op4_108c0(
    heap: &mut Heap,
    image: u32,
    command: u32,
    manager: u32,
    instance: u32,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl MaterialHost,
) -> Result<(), TransformError> {
    initialize_command_103b0(heap, image, command, manager, instance, arithmetic, host)?;
    let descriptor = read_word(heap, command.wrapping_add(0xfc), 0x108cd)?;
    arithmetic.stack.fld_m32(0x3f80_0000);
    let divisor = read_word(heap, descriptor.wrapping_add(0xc8), 0x108d9)?;
    arithmetic.stack.fdiv_m32(divisor);
    store_stack(heap, arithmetic.stack, command.wrapping_add(0x100), 0x108df)
}

#[cfg(test)]
mod tests;
