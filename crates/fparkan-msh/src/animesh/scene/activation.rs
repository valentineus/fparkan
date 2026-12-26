//! AniMesh scene activation and its synchronous receiver calls.

use super::setter::SceneArithmetic;

pub mod mesh;

/// A receiver field, in the order in which 0x1a80 reads the scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum SceneActivationSlot {
    At140 = 0x140,
    At174 = 0x174,
    At16c = 0x16c,
    At170 = 0x170,
    At158 = 0x158,
    At15c = 0x15c,
    At178 = 0x178,
    At184 = 0x184,
    At17c = 0x17c,
    At180 = 0x180,
    At150 = 0x150,
}

const SLOTS: [SceneActivationSlot; 11] = [
    SceneActivationSlot::At140,
    SceneActivationSlot::At174,
    SceneActivationSlot::At16c,
    SceneActivationSlot::At170,
    SceneActivationSlot::At158,
    SceneActivationSlot::At15c,
    SceneActivationSlot::At178,
    SceneActivationSlot::At184,
    SceneActivationSlot::At17c,
    SceneActivationSlot::At180,
    SceneActivationSlot::At150,
];

/// The scene and its live virtual receivers. A callback may change any
/// subsequent scene field, including replacing a receiver with an alias.
pub trait SceneActivationHost {
    type Receiver: Copy;
    type Error;

    /// Scene vtable slot 0, EDX=6, with the address of the live +0x138 field.
    /// The host owns that field and applies any writes made by the query.
    fn query_6(&mut self, arithmetic: &mut SceneArithmetic<'_>) -> Result<u32, Self::Error>;

    /// Read the current receiver at this offset.
    fn slot(&mut self, slot: SceneActivationSlot) -> Option<Self::Receiver>;

    /// Receiver vtable slot +8, EDX=4 and the original stack payload.
    fn activate_4(
        &mut self,
        receiver: Self::Receiver,
        payload: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, Self::Error>;
}

/// AniMesh.dll RVA 0x1a80. The bare 0x17df0 call preserves EAX and all
/// arithmetic state. With no virtual calls, the entry EAX survives unchanged.
///
/// # Errors
/// A failed host call stops the sequence with preceding effects retained.
pub fn activate_scene_1a80<H: SceneActivationHost>(
    payload: u32,
    entry_eax: u32,
    host: &mut H,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<u32, H::Error> {
    let mut eax = entry_eax;
    if payload == 0 {
        eax = host.query_6(arithmetic)?;
    }
    // AniMesh.dll RVA 0x17df0 returns with RET 8 and changes no state.
    for slot in SLOTS {
        if let Some(receiver) = host.slot(slot) {
            eax = host.activate_4(receiver, payload, arithmetic)?;
        }
    }
    Ok(eax)
}

#[cfg(test)]
mod tests;
