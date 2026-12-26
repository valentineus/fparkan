//! World3D.dll scene deletion and deferred deletion at RVA 0x87e0.

pub mod drain;

/// The live World3D state and external calls used by scene deletion.
///
/// The count and indexed slots belong to the current owner state. Indices are
/// raw engine DWORD indices. No slot borrow is held across a call.
///
/// Virtual calls resolve their current target on each invocation. Implementations
/// may reenter the dispatcher through the same context during a call.
pub trait DeletionContext {
    fn pending_count(&mut self) -> u32;
    fn set_pending_count(&mut self, count: u32);
    fn pending(&mut self, index: u32) -> u32;
    fn set_pending(&mut self, index: u32, scene: u32);
    fn delay(&mut self) -> u32;
    fn handler(&mut self) -> u32;
    fn queue(&mut self) -> u32;

    /// Call the scene's current vtable slot +0x24.
    fn get_id(&mut self, scene: u32) -> u32;
    /// Call the scene's current vtable slot +0x0c.
    fn get_parent(&mut self, scene: u32) -> u32;
    fn parent_vtable(&mut self, parent: u32) -> u32;
    /// Call parent slot +0x14 with the observed entry ECX.
    fn detach(&mut self, parent: u32, scene: u32, entry_ecx: u32) -> u32;
    /// Invoke the handler using the cdecl convention.
    fn callback(&mut self, handler: u32, id: u32, event: u32) -> u32;
    /// Call queue slot +0x0c.
    fn unregister(&mut self, queue: u32, scene: u32) -> u32;
    /// Call the scene's current vtable slot +0x04.
    fn release(&mut self, scene: u32) -> u32;
}

/// World3D.dll RVA 0x87e0, stdcall. `scene` is the interface pointer.
/// The raw flag is tested for zero and is not passed to `release`.
pub fn delete_game_object_87e0(ctx: &mut impl DeletionContext, scene: u32, flag: u32) -> u32 {
    let count = ctx.pending_count();
    let mut index = 0u32;
    while (index as i32) < (count as i32) {
        if ctx.pending(index) == scene {
            if flag == 0 {
                return index;
            }
            ctx.set_pending(index, 0);
            break;
        }
        index = index.wrapping_add(1);
    }

    if flag == 0 {
        let delay = ctx.delay();
        if delay != 0 {
            ctx.set_pending(count, scene);
            ctx.set_pending_count(count.wrapping_add(1));
            return delay;
        }
    }

    if ctx.get_id(scene) != 0 && ctx.handler() != 0 {
        let id = ctx.get_id(scene);
        let handler = ctx.handler();
        ctx.callback(handler, id, 2);
    }

    let parent = ctx.get_parent(scene);
    if parent != 0 {
        let vtable = ctx.parent_vtable(parent);
        ctx.detach(parent, scene, vtable);
    }

    if ctx.get_id(scene) != 0 {
        let queue = ctx.queue();
        if queue == 0 {
            return 0;
        }
        ctx.unregister(queue, scene);
    }
    ctx.release(scene)
}

#[cfg(test)]
mod tests;
