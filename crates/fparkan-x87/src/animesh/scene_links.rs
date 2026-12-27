//! AniMesh scene parent and child links.

use crate::{
    ngi32::driver::Heap,
    terrain::scene::links::{attach_child, detach_child, LinkSites},
};

const ANIMESH: LinkSites = LinkSites {
    module: "AniMesh.dll",
    attach: 0x17580,
    detach: 0x17680,
    already_parented: 0x22690,
    attach_query_failed: 0x22638,
    missing_child: 0x22730,
    detach_query_failed: 0x226d8,
};

/// AniMesh.dll RVA 0x17580. Insert a child and notify both scene objects.
#[allow(clippy::too_many_arguments)]
pub fn attach_child_17580<C, E>(
    heap: &mut Heap,
    parent: u32,
    child: u32,
    joint: u32,
    entry_ecx: u32,
    ctx: &mut C,
    get_parent: impl FnMut(&mut C, &mut Heap, u32) -> Result<u32, E>,
    allocate: impl FnMut(&mut C, &mut Heap, u32, u32) -> Result<u32, E>,
    delete: impl FnMut(&mut C, &mut Heap, u32, u32) -> Result<(), E>,
    query: impl FnMut(&mut C, &mut Heap, u32, u32, &mut u32) -> Result<u32, E>,
    set_parent: impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> Result<u32, E>,
    notify: impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> Result<u32, E>,
    report: impl FnMut(&mut C, &mut Heap, u32) -> Result<u32, E>,
) -> Result<u32, E> {
    attach_child(
        ANIMESH, heap, parent, child, joint, entry_ecx, ctx, get_parent, allocate, delete, query,
        set_parent, notify, report,
    )
}

/// AniMesh.dll RVA 0x17680. Unlink a child and mark it dirty.
#[allow(clippy::too_many_arguments)]
pub fn detach_child_17680<C, E>(
    heap: &mut Heap,
    parent: u32,
    child: u32,
    entry_ecx: u32,
    ctx: &mut C,
    allocate: impl FnMut(&mut C, &mut Heap, u32, u32) -> Result<u32, E>,
    query: impl FnMut(&mut C, &mut Heap, u32, u32, &mut u32) -> Result<u32, E>,
    set_parent: impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> Result<u32, E>,
    notify: impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> Result<u32, E>,
    mark_dirty: impl FnMut(&mut C, &mut Heap, u32) -> Result<u32, E>,
    report: impl FnMut(&mut C, &mut Heap, u32) -> Result<u32, E>,
) -> Result<u32, E> {
    detach_child(
        ANIMESH, heap, parent, child, entry_ecx, ctx, allocate, query, set_parent, notify,
        mark_dirty, report,
    )
}

#[cfg(test)]
mod tests;
