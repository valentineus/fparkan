//! Scene notifications for the AniMesh child-list owner.

use super::{SceneNotifications, SceneSubscriberSlot};
use crate::MshError;
use fparkan_x87::{
    animesh::child_links::{set_child_0b620, ChildLinksHost},
    ngi32::driver::Heap,
    X87Stack,
};
use std::cell::Cell;

/// Calls outside the child-list branch of the scene notification.
pub trait MeshChildNotificationHost: ChildLinksHost<Error = MshError> {
    /// Invoke the broadcaster's virtual invalidation slot +0x30.
    fn invalidate_scene(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        scene: u32,
    ) -> Result<(), MshError>;

    /// Dispatch a subscriber or event outside the supported child-list branch.
    fn notify_other(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        subscriber: u32,
        method: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<(), MshError>;

    /// Invoke invalidation and expose EAX when the host can supply it.
    fn invalidate_scene_eax(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        scene: u32,
    ) -> Result<Option<u32>, MshError> {
        self.invalidate_scene(heap, stack, scene)?;
        Ok(None)
    }

    /// Invoke another subscriber and expose EAX when the host can supply it.
    fn notify_other_eax(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        subscriber: u32,
        method: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<Option<u32>, MshError> {
        self.notify_other(heap, stack, subscriber, method, code, packet)?;
        Ok(None)
    }
}

/// AniMesh.dll RVA 0x6fc0, event 0x15, kinds 2 and 3.
/// The return is the EAX left by the child-list operation.
///
/// `query_out` is the address of the live, initially uninitialized local word
/// in the called +0xb620 frame. Nested calls require distinct live words.
///
/// # Errors
/// Returns an error for an event outside this branch or a failed child call.
pub fn mesh_child_event_6fc0<H: ChildLinksHost<Error = MshError>>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    owner: u32,
    code: u32,
    packet: &[u32; 2],
    query_out: u32,
    host: &mut H,
) -> Result<u32, MshError> {
    let flag = match (code, packet[0]) {
        (0x15, 2) => 1,
        (0x15, 3) => 0,
        _ => {
            return Err(MshError::InvalidGeometry(format!(
                "AniMesh.dll RVA 0x6fc0: event {code:#x}, kind {:#x} is outside the child-list branch",
                packet[0]
            )));
        }
    };
    set_child_0b620(heap, stack, owner, packet[1], flag, query_out, host)
}

/// AniMesh.dll RVA 0x75b0. The first interface is at owner +4.
///
/// # Errors
/// Propagates errors from the supported +0x6fc0 branch.
pub fn mesh_child_notify_75b0<H: ChildLinksHost<Error = MshError>>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    interface: u32,
    code: u32,
    packet: &[u32; 2],
    query_out: u32,
    host: &mut H,
) -> Result<u32, MshError> {
    mesh_child_event_6fc0(
        heap,
        stack,
        interface.wrapping_sub(4),
        code,
        packet,
        query_out,
        host,
    )
}

/// AniMesh.dll RVA 0x75e0. The second interface is at owner +8.
///
/// # Errors
/// Propagates errors from the supported +0x6fc0 branch.
pub fn mesh_child_notify_75e0<H: ChildLinksHost<Error = MshError>>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    interface: u32,
    code: u32,
    packet: &[u32; 2],
    query_out: u32,
    host: &mut H,
) -> Result<u32, MshError> {
    mesh_child_event_6fc0(
        heap,
        stack,
        interface.wrapping_sub(8),
        code,
        packet,
        query_out,
        host,
    )
}

/// Connect the scene's live subscriber fields to one mesh owner.
///
/// Use with [`super::scene_notify_1ba0`] for one dispatch with one confirmed
/// child subscription. Other subscribers and events are forwarded to the host.
/// The caller supplies the live +0xb620 output word for this dispatch.
pub struct MeshChildNotifications<'a, H> {
    heap: &'a mut Heap,
    stack: &'a mut X87Stack,
    host: &'a mut H,
    owner: u32,
    query_out: u32,
    module_base: u32,
    slot: Cell<SceneSubscriberSlot>,
    child_dispatched: bool,
}

impl<'a, H: MeshChildNotificationHost> MeshChildNotifications<'a, H> {
    /// Bind one owner, the +0xb620 frame's live output word and the loaded
    /// AniMesh image base. Construct a new adapter for each scene dispatch.
    pub fn new(
        heap: &'a mut Heap,
        stack: &'a mut X87Stack,
        host: &'a mut H,
        owner: u32,
        query_out: u32,
        module_base: u32,
    ) -> Self {
        Self {
            heap,
            stack,
            host,
            owner,
            query_out,
            module_base,
            slot: Cell::new(SceneSubscriberSlot::First),
            child_dispatched: false,
        }
    }
}

impl<H: MeshChildNotificationHost> SceneNotifications for MeshChildNotifications<'_, H> {
    fn invalidate(&mut self, scene: u32) -> Result<(), MshError> {
        self.host.invalidate_scene(self.heap, self.stack, scene)
    }

    fn invalidate_eax(&mut self, scene: u32) -> Result<Option<u32>, MshError> {
        self.host.invalidate_scene_eax(self.heap, self.stack, scene)
    }

    fn subscriber(&self, scene: u32, slot: SceneSubscriberSlot) -> Option<u32> {
        self.slot.set(slot);
        let (offset, site) = match slot {
            SceneSubscriberSlot::First => (0x140, 0x1bc9),
            SceneSubscriberSlot::Second => (0x158, 0x1be2),
            SceneSubscriberSlot::Third => (0x170, 0x1bfb),
        };
        assert_ne!(scene, 0, "AniMesh.dll RVA {site:#x}: null scene");
        let address = scene.wrapping_add(offset);
        let value = u32::from_le_bytes(std::array::from_fn(|i| {
            self.heap.byte(address.wrapping_add(i as u32), site)
        }));
        (value != 0).then_some(value)
    }

    fn notify(
        &mut self,
        subscriber: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<(), MshError> {
        self.notify_eax(subscriber, code, packet).map(|_| ())
    }

    fn notify_eax(
        &mut self,
        subscriber: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<Option<u32>, MshError> {
        let (table_site, method_site) = match self.slot.get() {
            SceneSubscriberSlot::First => (0x1bd3, 0x1bdf),
            SceneSubscriberSlot::Second => (0x1bec, 0x1bf8),
            SceneSubscriberSlot::Third => (0x1c07, 0x1c13),
        };
        let read = |address: u32, site: u32| {
            assert_ne!(address, 0, "AniMesh.dll RVA {site:#x}: null virtual call");
            u32::from_le_bytes(std::array::from_fn(|i| {
                self.heap.byte(address.wrapping_add(i as u32), site)
            }))
        };
        let table = read(subscriber, table_site);
        let method = read(table.wrapping_add(8), method_site);
        if code == 0x15 && matches!(packet[0], 2 | 3) {
            let first = subscriber == self.owner.wrapping_add(4)
                && method == self.module_base.wrapping_add(0x75b0);
            let second = subscriber == self.owner.wrapping_add(8)
                && method == self.module_base.wrapping_add(0x75e0);
            if (first || second) && self.child_dispatched {
                return Err(MshError::InvalidGeometry(
                    "AniMesh.dll RVA 0x1ba0: multiple child subscriptions need separate frame words"
                        .into(),
                ));
            }
            if first {
                self.child_dispatched = true;
                let eax = mesh_child_notify_75b0(
                    self.heap,
                    self.stack,
                    subscriber,
                    code,
                    packet,
                    self.query_out,
                    self.host,
                )?;
                return Ok(Some(eax));
            }
            if second {
                self.child_dispatched = true;
                let eax = mesh_child_notify_75e0(
                    self.heap,
                    self.stack,
                    subscriber,
                    code,
                    packet,
                    self.query_out,
                    self.host,
                )?;
                return Ok(Some(eax));
            }
        }
        self.host
            .notify_other_eax(self.heap, self.stack, subscriber, method, code, packet)
    }
}

#[cfg(test)]
mod tests;
