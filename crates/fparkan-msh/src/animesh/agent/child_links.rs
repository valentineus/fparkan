//! The Agent primary interface's child removal.

use crate::{
    animesh::scene::links::{detach_scene_child_17680, dispatch_scene_dirty, SceneLinkHost},
    MshError,
};
use fparkan_x87::{ngi32::driver::Heap, X87Stack};

/// AniMesh.dll RVA 0x1f80. Detach the child, then invalidate it again on success.
///
/// `entry_ecx` is the incoming ECX of this frame. The detach routine uses it
/// as the initial word for its second interface query. The return retains the
/// detach result across the subsequent virtual call.
///
/// # Errors
/// Propagates failures from the detach and invalidation calls.
#[allow(clippy::too_many_arguments)]
pub fn remove_agent_child_1f80<H: SceneLinkHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut H,
    base: u32,
    mesh_owner: u32,
    query_words: [u32; 2],
    parent: u32,
    child: u32,
    entry_ecx: u32,
) -> Result<u32, MshError> {
    let eax = detach_scene_child_17680(
        heap,
        stack,
        host,
        base,
        mesh_owner,
        query_words,
        parent,
        child,
        entry_ecx,
    )?;
    if eax != 0 {
        dispatch_scene_dirty(heap, stack, host, base, child, eax, 0x1f9a)?;
    }
    Ok(eax)
}

/// Dispatch the current primary interface's slot +0x14 for an Agent owner.
///
/// # Errors
/// Returns an error if the slot does not name +0x1f80 or a called method fails.
#[allow(clippy::too_many_arguments)]
pub fn remove_agent_child_14<H: SceneLinkHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut H,
    base: u32,
    mesh_owner: u32,
    query_words: [u32; 2],
    parent: u32,
    child: u32,
    entry_ecx: u32,
    site: u32,
) -> Result<u32, MshError> {
    let table = heap.word(parent, site);
    let method = heap.word(table.wrapping_add(0x14), site);
    if method != base.wrapping_add(0x1f80) {
        return Err(MshError::InvalidGeometry(format!(
            "AniMesh.dll RVA {site:#x}: unknown Agent child removal method {method:#x}"
        )));
    }
    remove_agent_child_1f80(
        heap,
        stack,
        host,
        base,
        mesh_owner,
        query_words,
        parent,
        child,
        entry_ecx,
    )
}
