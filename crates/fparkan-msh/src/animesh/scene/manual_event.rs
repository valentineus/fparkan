//! AniMesh's primary scene event for the MAN interface.

/// The three raw words of the primary AniMesh scene event at RVA 0x1370.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualScenePacket {
    pub event: u32,
    pub selector: u32,
    pub argument: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManualSceneResult {
    Handled,
    /// Another scene event branch belongs to the caller.
    Unhandled,
}

/// AniMesh.dll RVA 0x1370, event 0x19. Call slot +8 on the published
/// interface at scene +0x184 with the raw selector and argument.
/// An absent interface leaves the event handled without a call.
pub fn dispatch_manual_scene_event_1370<Owner, E>(
    packet: ManualScenePacket,
    owner: Option<Owner>,
    dispatch: impl FnOnce(Owner, u32, u32) -> Result<(), E>,
) -> Result<ManualSceneResult, E> {
    if packet.event != 0x19 {
        return Ok(ManualSceneResult::Unhandled);
    }
    if let Some(owner) = owner {
        dispatch(owner, packet.selector, packet.argument)?;
    }
    Ok(ManualSceneResult::Handled)
}

#[cfg(test)]
mod tests;
