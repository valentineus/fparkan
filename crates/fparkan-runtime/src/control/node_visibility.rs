//! Control.dll node visibility publication.

use fparkan_msh::node_property::NodePropertyAddress;
use fparkan_x87::X87Stack;

/// Owner aggregate words used by Control.dll RVA 0x11920.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisibilityTotal {
    Aggregate530,
    Aggregate534,
    Aggregate538,
    ProfileWord26,
}

/// Access to the live owner, its mesh and the shared AniMesh property cells.
/// Calls may re-enter visibility processing through the same context and stack.
pub trait NodeVisibilityContext {
    type Error;

    fn first_component_node(
        &mut self,
        stack: &mut X87Stack,
        component: u32,
    ) -> Result<u32, Self::Error>;
    fn count_component_nodes(
        &mut self,
        stack: &mut X87Stack,
        component: u32,
    ) -> Result<u32, Self::Error>;
    fn node_property(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        selector: u32,
    ) -> Result<NodePropertyAddress, Self::Error>;
    fn read_property(&mut self, address: NodePropertyAddress) -> Result<u32, Self::Error>;
    fn provider_flags(&mut self, ordinal: u32) -> Result<u32, Self::Error>;
    fn set_provider_flags(&mut self, ordinal: u32, flags: u32) -> Result<(), Self::Error>;
    fn change_node_flags(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        mode: u32,
        mask: u32,
    ) -> Result<(), Self::Error>;
    fn provider_row_20(&mut self, ordinal: u32) -> Result<u32, Self::Error>;
    fn provider_mobility(&mut self, ordinal: u32) -> Result<u32, Self::Error>;
    fn total(&mut self, field: VisibilityTotal) -> Result<u32, Self::Error>;
    fn set_total(&mut self, field: VisibilityTotal, bits: u32) -> Result<(), Self::Error>;
    fn recalculate_fca0(&mut self, stack: &mut X87Stack) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0x11920. `show` is tested through its low byte.
///
/// # Errors
/// Missing owner or mesh state stops the operation at the failing access.
/// Changes already published to the provider or mesh remain in effect.
pub fn change_node_visibility_11920<C: NodeVisibilityContext>(
    ctx: &mut C,
    stack: &mut X87Stack,
    ordinal: u32,
    show: u32,
) -> Result<(), C::Error> {
    use VisibilityTotal::{Aggregate530, Aggregate534, Aggregate538, ProfileWord26};

    let first = ctx.first_component_node(stack, 0)?;
    let count = ctx.count_component_nodes(stack, 0)?;
    let property_f = ctx.node_property(stack, ordinal, 0x0f)?;
    let property_10 = ctx.node_property(stack, ordinal, 0x10)?;
    let show = show as u8 != 0;
    let flags = ctx.provider_flags(ordinal)?;
    if (flags & 0x20 != 0) == show {
        let flags = ctx.provider_flags(ordinal)?;
        ctx.set_provider_flags(ordinal, if show { flags & !0x20 } else { flags | 0x20 })?;
        ctx.change_node_flags(
            stack,
            ordinal,
            if show { 0x101 } else { 0x100 },
            if show { 5 } else { 1 },
        )?;
        if show {
            stack.fld_m32(ctx.read_property(property_f)?);
            stack.fadd_m32(ctx.total(Aggregate530)?);
            ctx.set_total(Aggregate530, stack.fstp_m32())?;
            stack.fld_m32(ctx.read_property(property_10)?);
            stack.fadd_m32(ctx.total(Aggregate534)?);
            ctx.set_total(Aggregate534, stack.fstp_m32())?;
            stack.fld_m32(ctx.provider_row_20(ordinal)?);
            stack.fadd_m32(ctx.total(Aggregate538)?);
            ctx.set_total(Aggregate538, stack.fstp_m32())?;
            if ordinal >= first && ordinal < first.wrapping_add(count) {
                stack.fld_m32(ctx.provider_mobility(ordinal)?);
                stack.fmul_m32(ctx.read_property(property_10)?);
                stack.fsubr_m32(ctx.provider_row_20(ordinal)?);
                stack.fsubr_m32(ctx.total(ProfileWord26)?);
            } else {
                stack.fld_m32(ctx.total(ProfileWord26)?);
                stack.fsub_m32(ctx.provider_row_20(ordinal)?);
            }
        } else {
            stack.fld_m32(ctx.total(Aggregate530)?);
            stack.fsub_m32(ctx.read_property(property_f)?);
            ctx.set_total(Aggregate530, stack.fstp_m32())?;
            stack.fld_m32(ctx.total(Aggregate534)?);
            stack.fsub_m32(ctx.read_property(property_10)?);
            ctx.set_total(Aggregate534, stack.fstp_m32())?;
            stack.fld_m32(ctx.total(Aggregate538)?);
            stack.fsub_m32(ctx.provider_row_20(ordinal)?);
            ctx.set_total(Aggregate538, stack.fstp_m32())?;
            if ordinal >= first && ordinal < first.wrapping_add(count) {
                stack.fld_m32(ctx.provider_mobility(ordinal)?);
                stack.fmul_m32(ctx.read_property(property_10)?);
                stack.fsubr_m32(ctx.provider_row_20(ordinal)?);
                stack.fadd_m32(ctx.total(ProfileWord26)?);
            } else {
                stack.fld_m32(ctx.provider_row_20(ordinal)?);
                stack.fadd_m32(ctx.total(ProfileWord26)?);
            }
        }
        ctx.set_total(ProfileWord26, stack.fstp_m32())?;
    }
    ctx.recalculate_fca0(stack)
}

#[cfg(test)]
mod tests;
