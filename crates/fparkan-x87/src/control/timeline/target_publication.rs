//! Control.dll target publication through the turret and its physical children.

use crate::control::manual_phase::TurretAimReset;
use crate::X87Stack;

/// Borrowed words of the physical turret. The arrays are ordered by native offset.
pub struct TargetSetterView<'a> {
    pub flags: &'a mut u32,          // +0x34
    pub ready: &'a mut u8,           // +0x2c
    pub aim: &'a mut TurretAimReset, // +0xec, +0xf0
    pub current: [&'a mut u32; 2],   // +0x94, +0x98
}

pub struct PublicationView<'a> {
    pub mode: &'a u32,               // +0x50
    pub current: [&'a u32; 2],       // +0x94, +0x98
    pub published: [&'a mut u32; 2], // +0xb0, +0xb4
}

/// Borrowed words of a primary child, shared with the phase update.
pub struct AuxiliaryTargetView<'a> {
    pub target: [&'a mut u32; 2],     // +0x108, +0x10c
    pub cpt_b: &'a mut u32,           // +0x110
    pub cpt_a: &'a mut u32,           // +0x114
    pub state: &'a mut u32,           // +0x11c
    pub selector_sample: &'a mut u32, // +0x170
    pub indicator: &'a mut u32,       // +0x17c
}

/// The secondary Control device's target words at +0x98 and +0x9c.
pub struct SecondaryTargetView<'a> {
    pub target: [&'a mut u32; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChildAxis {
    First,
    Second,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CptColumn {
    A,
    B,
}

/// A by-value command or a physical pair that may change during callbacks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetPairSource<S> {
    Fixed([u32; 2]),
    Borrowed(S),
}

/// Access to live Control objects and the two virtual call boundaries.
/// Handles identify physical objects across callbacks. Views borrow only the
/// fields used by this routine and never keep a second copy of their state.
pub trait TurretTargetHost: Sized {
    type Error;
    type Turret: Copy;
    type Auxiliary: Copy;
    type SelectorReturn;
    fn publication_view(&mut self, turret: Self::Turret) -> Option<PublicationView<'_>>;
    fn auxiliary_count(&mut self, turret: Self::Turret) -> Result<u32, Self::Error>;
    fn auxiliary_at(
        &mut self,
        turret: Self::Turret,
        index: u32,
    ) -> Result<Option<Self::Auxiliary>, Self::Error>;
    fn auxiliary_view(&mut self, child: Self::Auxiliary) -> Option<AuxiliaryTargetView<'_>>;
    fn selector_9(
        &mut self,
        child: Self::Auxiliary,
        stack: &mut X87Stack,
    ) -> Result<Self::SelectorReturn, Self::Error>;
    fn axis_cpt(
        &mut self,
        turret: Self::Turret,
        axis: ChildAxis,
        column: CptColumn,
    ) -> Result<Option<u32>, Self::Error>;
}

pub trait TargetPublicationHost: TurretTargetHost {
    type Outer: Copy;
    type Owner: Copy;
    type Secondary: Copy;
    type Source: Copy;
    type OwnerReturn;

    /// Outer +0x30 and the inner IID 204 slot +0x40.
    fn inner_owner(&mut self, outer: Self::Outer) -> Result<Option<Self::Owner>, Self::Error>;
    fn send_owner_40(
        &mut self,
        owner: Self::Owner,
        pair: &mut [u32; 2],
        stack: &mut X87Stack,
    ) -> Result<Self::OwnerReturn, Self::Error>;
    /// Owner +0x5bc and +0x5cc are read separately.
    fn turret(&mut self, owner: Self::Owner) -> Result<Option<Self::Turret>, Self::Error>;
    fn secondary(&mut self, owner: Self::Owner) -> Result<Option<Self::Secondary>, Self::Error>;
    fn setter_view(&mut self, turret: Self::Turret) -> Option<TargetSetterView<'_>>;
    fn secondary_view(&mut self, secondary: Self::Secondary) -> Option<SecondaryTargetView<'_>>;
    fn source_word(&mut self, source: Self::Source, word: usize) -> Result<u32, Self::Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub enum TargetPublicationError<E> {
    Host(E),
    MissingOwner,
    MissingTurret,
    MissingSecondary,
    MissingAuxiliary { index: u32 },
    MissingAxis { axis: ChildAxis, column: CptColumn },
}

fn source_word<H: TargetPublicationHost>(
    host: &mut H,
    source: TargetPairSource<H::Source>,
    word: usize,
) -> Result<u32, TargetPublicationError<H::Error>> {
    match source {
        TargetPairSource::Fixed(pair) => Ok(pair[word]),
        TargetPairSource::Borrowed(source) => host
            .source_word(source, word)
            .map_err(TargetPublicationError::Host),
    }
}

/// Control.dll RVA 0x2a160. The selector's raw EAX survives the store.
pub fn sample_auxiliary_2a160<H: TurretTargetHost>(
    host: &mut H,
    child: H::Auxiliary,
    index: u32,
    stack: &mut X87Stack,
) -> Result<H::SelectorReturn, TargetPublicationError<H::Error>> {
    let missing = || TargetPublicationError::MissingAuxiliary { index };
    let view = host.auxiliary_view(child).ok_or_else(missing)?;
    *view.state = 2;
    *view.indicator = 0;
    let eax = host
        .selector_9(child, stack)
        .map_err(TargetPublicationError::Host)?;
    let sample = stack.fstp_m32();
    *host
        .auxiliary_view(child)
        .ok_or_else(missing)?
        .selector_sample = sample;
    Ok(eax)
}

/// Control.dll RVA 0x28130. Publish to every live primary child, then cache
/// the current pair. The final ID is the native EAX result.
pub fn publish_28130<H: TurretTargetHost>(
    host: &mut H,
    turret: H::Turret,
    stack: &mut X87Stack,
) -> Result<u32, TargetPublicationError<H::Error>> {
    let mut index = 0;
    while index
        < host
            .auxiliary_count(turret)
            .map_err(TargetPublicationError::Host)?
    {
        let missing = || TargetPublicationError::MissingAuxiliary { index };
        let child = host
            .auxiliary_at(turret, index)
            .map_err(TargetPublicationError::Host)?
            .ok_or_else(missing)?;
        host.selector_9(child, stack)
            .map_err(TargetPublicationError::Host)?;
        let status = stack.fcomp_m32(0);
        let view = host
            .publication_view(turret)
            .ok_or(TargetPublicationError::MissingTurret)?;
        let pair = if status & 0x0100 != 0 && *view.mode == 0x200 {
            [0, 0xffff_fffe]
        } else {
            [*view.current[0], *view.current[1]]
        };
        let view = host.auxiliary_view(child).ok_or_else(missing)?;
        *view.target[0] = pair[0];
        *view.target[1] = pair[1];

        let a = host
            .axis_cpt(turret, ChildAxis::First, CptColumn::A)
            .map_err(TargetPublicationError::Host)?
            .ok_or(TargetPublicationError::MissingAxis {
                axis: ChildAxis::First,
                column: CptColumn::A,
            })?;
        *host.auxiliary_view(child).ok_or_else(missing)?.cpt_a = a;
        let b = host
            .axis_cpt(turret, ChildAxis::Second, CptColumn::B)
            .map_err(TargetPublicationError::Host)?
            .ok_or(TargetPublicationError::MissingAxis {
                axis: ChildAxis::Second,
                column: CptColumn::B,
            })?;
        *host.auxiliary_view(child).ok_or_else(missing)?.cpt_b = b;
        sample_auxiliary_2a160(host, child, index, stack)?;
        index = index.wrapping_add(1);
    }
    let view = host
        .publication_view(turret)
        .ok_or(TargetPublicationError::MissingTurret)?;
    let id = *view.current[0];
    *view.published[0] = id;
    let node = *view.current[1];
    *view.published[1] = node;
    Ok(id)
}

/// Control.dll RVA 0x280d0. A matching pair leaves even a stale publication
/// untouched. The -1 node alone is normalized to zero.
pub fn set_target_280d0<H: TargetPublicationHost>(
    host: &mut H,
    turret: H::Turret,
    source: TargetPairSource<H::Source>,
    stack: &mut X87Stack,
) -> Result<u32, TargetPublicationError<H::Error>> {
    let id = source_word(host, source, 0)?;
    let raw_node = source_word(host, source, 1)?;
    let node = if raw_node == u32::MAX { 0 } else { raw_node };
    let view = host
        .setter_view(turret)
        .ok_or(TargetPublicationError::MissingTurret)?;
    if *view.current[0] == id && *view.current[1] == node {
        return Ok(node);
    }
    if *view.current[0] != id {
        *view.flags |= 0x0014_0000;
    }
    *view.current[0] = id;
    *view.current[1] = node;
    *view.ready = 0;
    view.aim.f0 = 0;
    view.aim.ec = 3;
    publish_28130(host, turret, stack)
}

/// Control.dll RVA 0x2cb00. The source may alias mutable physical storage.
/// The returned handle is the normalized identity of the native EAX pointer.
pub fn publish_owner_2cb00<H: TargetPublicationHost>(
    host: &mut H,
    owner: H::Owner,
    source: TargetPairSource<H::Source>,
    stack: &mut X87Stack,
) -> Result<Option<H::Secondary>, TargetPublicationError<H::Error>> {
    if let Some(turret) = host.turret(owner).map_err(TargetPublicationError::Host)? {
        set_target_280d0(host, turret, source, stack)?;
    }
    let secondary = host
        .secondary(owner)
        .map_err(TargetPublicationError::Host)?;
    if let Some(secondary) = secondary {
        let id = source_word(host, source, 0)?;
        *host
            .secondary_view(secondary)
            .ok_or(TargetPublicationError::MissingSecondary)?
            .target[0] = id;
        let node = source_word(host, source, 1)?;
        *host
            .secondary_view(secondary)
            .ok_or(TargetPublicationError::MissingSecondary)?
            .target[1] = node;
    }
    Ok(secondary)
}

/// Control.dll RVA 0x2edf0. The physical row is ignored. Preserve the return
/// from the inner virtual call, including pointer identity when applicable.
pub fn send_target_2edf0<H: TargetPublicationHost>(
    host: &mut H,
    outer: H::Outer,
    _physical_row: u32,
    id: u32,
    node: u32,
    stack: &mut X87Stack,
) -> Result<H::OwnerReturn, TargetPublicationError<H::Error>> {
    let owner = host
        .inner_owner(outer)
        .map_err(TargetPublicationError::Host)?
        .ok_or(TargetPublicationError::MissingOwner)?;
    let mut pair = [id, node];
    host.send_owner_40(owner, &mut pair, stack)
        .map_err(TargetPublicationError::Host)
}

#[cfg(test)]
mod tests;
