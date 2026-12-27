//! The Control interface returned to the scene loader and queried during initialization.

use super::{AgentLoadImage, AgentLoadReply};
use crate::animesh::scene::query::query_interface_1320;
use fparkan_x87::{
    control::{
        owner_dispatch::query_owner_77f0, owner_init::ControlInitImage,
        owner_query::query_owner_76f0,
    },
    X87Stack,
};

/// The loader or scene query addressed storage outside the supplied image.
#[derive(Debug, PartialEq, Eq)]
enum ControlLinkError<E> {
    SceneSlot(u32),
    External(E),
}

/// The local Control interface returned by LoadControlSystem answers the
/// loader's query directly. `control_address` is the address of its owner.
/// The destination is the live scene word, including when the query leaves it intact.
fn assign_control_interface_2ff0(
    scene: &mut AgentLoadImage,
    control: &ControlInitImage,
    control_address: u32,
    selector: u32,
    destination: u32,
) -> Option<AgentLoadReply> {
    if destination & 3 != 0 {
        return None;
    }
    let output = scene.words.get_mut(destination as usize / 4)?;
    let eax = query_owner_76f0(
        control_address.wrapping_add(0x14),
        selector,
        control[0x4c / 4],
        output,
    );
    Some(AgentLoadReply {
        eax,
        output: *output,
    })
}

/// The same scene can be the Control owner's outer even when the scene has no
/// outer of its own. A different outer is forwarded to the supplied caller.
struct ControlSceneLink<'a> {
    scene: &'a AgentLoadImage,
    scene_address: u32,
    control_address: u32,
}

impl ControlSceneLink<'_> {
    /// Dispatch a Control owner query through its current outer, or its local
    /// interface when the outer is null. Scene queries use this live scene.
    fn query_77f0<E>(
        &self,
        outer: u32,
        field: u32,
        selector: u32,
        output: &mut u32,
        stack: &mut X87Stack,
        external: impl FnOnce(u32, u32, &mut u32, &mut X87Stack) -> Result<u32, E>,
    ) -> Result<u32, ControlLinkError<E>> {
        query_owner_77f0(
            self.control_address,
            outer,
            selector,
            output,
            stack,
            |receiver, selector, output, stack| {
                if outer == 0 {
                    return Ok(query_owner_76f0(receiver, selector, field, output));
                }
                if receiver != self.scene_address {
                    return external(receiver, selector, output, stack)
                        .map_err(ControlLinkError::External);
                }
                query_interface_1320(
                    self.scene.words[1],
                    selector,
                    output,
                    |offset| {
                        self.scene
                            .words
                            .get(offset as usize / 4)
                            .copied()
                            .ok_or(ControlLinkError::SceneSlot(offset))
                    },
                    |receiver, selector, output| {
                        external(receiver, selector, output, stack)
                            .map_err(ControlLinkError::External)
                    },
                )
            },
        )
    }
}

#[cfg(test)]
mod tests;
