//! AniMesh scene links and their live virtual calls.

use super::{
    mesh_child_notification::{MeshChildNotificationHost, MeshChildNotifications},
    query::query_interface_1320,
    scene_notify_1ba0_eax,
};
use crate::MshError;
use fparkan_x87::{
    animesh::{
        child_links::ChildLinksHost,
        children::MeshChildrenHost,
        scene_links::{attach_child_17580, detach_child_17680},
    },
    ngi32::driver::Heap,
    X87Stack,
};

/// The output argument of a scene query. Field outputs remain aliased to the heap.
pub enum LinkQueryOutput<'a> {
    Local(&'a mut u32),
    Field(u32),
}

impl LinkQueryOutput<'_> {
    /// Write the query result to the original destination.
    pub fn write(&mut self, heap: &mut Heap, value: u32, site: u32) {
        match self {
            Self::Local(out) => **out = value,
            Self::Field(address) => heap.set_word(*address, value, site),
        }
    }
}

fn missing(site: u32, operation: &str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {site:#x}: {operation}"))
}

/// External calls and virtual methods outside the scene implementations below.
pub trait SceneLinkHost: MeshChildNotificationHost {
    /// Report the original diagnostic. Returning resumes the native path.
    fn link_report(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        site: u32,
    ) -> Result<u32, MshError>;
    /// Dispatch an unrecognized query method.
    fn query_other(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: LinkQueryOutput<'_>,
        site: u32,
    ) -> Result<u32, MshError> {
        Err(missing(site, "unknown scene query"))
    }
    /// Dispatch an unrecognized parent getter.
    fn parent_other(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        Err(missing(site, "unknown scene parent getter"))
    }
    /// Dispatch an unrecognized parent setter.
    fn set_parent_other(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        Err(missing(site, "unknown scene parent setter"))
    }
    /// Dispatch an unrecognized scene notification, preserving its EAX.
    fn notify_scene_other(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        Err(missing(site, "unknown scene notification"))
    }
    /// Dispatch an unrecognized dirty method.
    fn dirty_other(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        Err(missing(site, "unknown scene invalidation"))
    }

    /// Invoke an unrecognized invalidation slot with the incoming EAX.
    fn dirty_other_eax(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        scene: u32,
        method: u32,
        _entry_eax: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        self.dirty_other(heap, stack, scene, method, site)
    }
}

struct Calls<'a, H> {
    host: &'a mut H,
    stack: &'a mut X87Stack,
    base: u32,
    owner: u32,
    query_words: [u32; 2],
    query_index: usize,
    notify_index: usize,
    last_notify_eax: u32,
    attaching: bool,
}

fn method_at(heap: &Heap, object: u32, offset: u32, site: u32) -> u32 {
    let table = heap.word(object, site);
    heap.word(table.wrapping_add(offset), site)
}

fn scene_query<H: SceneLinkHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut H,
    base: u32,
    object: u32,
    id: u32,
    out: LinkQueryOutput<'_>,
    site: u32,
) -> Result<u32, MshError> {
    let method = method_at(heap, object, 0, site);
    scene_query_method(heap, stack, host, base, object, method, id, out, site)
}

#[allow(clippy::too_many_arguments)]
fn scene_query_method<H: SceneLinkHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut H,
    base: u32,
    object: u32,
    method: u32,
    id: u32,
    mut out: LinkQueryOutput<'_>,
    site: u32,
) -> Result<u32, MshError> {
    if method == base.wrapping_add(0x174c0) || method == base.wrapping_add(0x1320) {
        let delegate = heap.word(
            object.wrapping_add(4),
            if method == base.wrapping_add(0x174c0) {
                0x174c0
            } else {
                0x1320
            },
        );
        if delegate != 0 && (method != base.wrapping_add(0x1320) || id != 0x15) {
            return scene_query(
                heap,
                stack,
                host,
                base,
                delegate,
                id,
                out,
                if method == base.wrapping_add(0x174c0) {
                    0x174d1
                } else {
                    0x1336
                },
            );
        }
        // AniMesh.dll +0x174c0 returns this scene for interface 0 or 6.
        if method == base.wrapping_add(0x174c0) {
            if id != 0 && id != 6 {
                return Ok(0);
            }
            out.write(heap, object, 0x174ee);
            return Ok(1);
        }
        let mut value = 0;
        let eax = query_interface_1320(
            0,
            id,
            &mut value,
            |offset| Ok::<_, MshError>(heap.word(object.wrapping_add(offset), 0x1351)),
            |_, _, _| unreachable!("the outer was already handled"),
        )?;
        out.write(heap, value, 0x1361);
        return Ok(eax);
    }
    host.query_other(heap, stack, object, method, id, out, site)
}

struct LinkMeshHost<'a, H> {
    host: &'a mut H,
    base: u32,
}

impl<H: SceneLinkHost> MeshChildrenHost for LinkMeshHost<'_, H> {
    type Error = MshError;
    fn register_cleanup(
        &mut self,
        h: &mut Heap,
        s: &mut X87Stack,
        callback: u32,
    ) -> Result<u32, MshError> {
        self.host.register_cleanup(h, s, callback)
    }
    fn allocate(&mut self, h: &mut Heap, s: &mut X87Stack, bytes: u32) -> Result<u32, MshError> {
        self.host.allocate(h, s, bytes)
    }
    fn release(&mut self, h: &mut Heap, s: &mut X87Stack, p: u32) -> Result<(), MshError> {
        self.host.release(h, s, p)
    }
    fn sphere(
        &mut self,
        h: &mut Heap,
        s: &mut X87Stack,
        p: u32,
        mode: u32,
        out: &mut [u32; 4],
    ) -> Result<u32, MshError> {
        self.host.sphere(h, s, p, mode, out)
    }
}

impl<H: SceneLinkHost> ChildLinksHost for LinkMeshHost<'_, H> {
    fn query_child(
        &mut self,
        h: &mut Heap,
        s: &mut X87Stack,
        scene: u32,
        method: u32,
        id: u32,
        out: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        if method == self.base.wrapping_add(0x174c0) || method == self.base.wrapping_add(0x1320) {
            scene_query_method(
                h,
                s,
                self.host,
                self.base,
                scene,
                method,
                id,
                LinkQueryOutput::Field(out),
                site,
            )
        } else {
            self.host.query_child(h, s, scene, method, id, out, site)
        }
    }
}

impl<H: SceneLinkHost> MeshChildNotificationHost for LinkMeshHost<'_, H> {
    fn invalidate_scene(
        &mut self,
        h: &mut Heap,
        s: &mut X87Stack,
        scene: u32,
    ) -> Result<(), MshError> {
        self.host.invalidate_scene(h, s, scene)
    }
    fn invalidate_scene_eax(
        &mut self,
        h: &mut Heap,
        s: &mut X87Stack,
        scene: u32,
    ) -> Result<Option<u32>, MshError> {
        self.host.invalidate_scene_eax(h, s, scene)
    }
    fn notify_other(
        &mut self,
        h: &mut Heap,
        s: &mut X87Stack,
        subscriber: u32,
        method: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<(), MshError> {
        self.host
            .notify_other(h, s, subscriber, method, code, packet)
    }
    fn notify_other_eax(
        &mut self,
        h: &mut Heap,
        s: &mut X87Stack,
        subscriber: u32,
        method: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<Option<u32>, MshError> {
        self.host
            .notify_other_eax(h, s, subscriber, method, code, packet)
    }
}

/// AniMesh.dll RVA 0x17570. Return the scene's parent field.
/// The receiver is the live primary scene interface.
pub fn parent_17570(heap: &Heap, child: u32) -> u32 {
    heap.word(child.wrapping_add(8), 0x17574)
}

/// AniMesh.dll RVA 0x17510. Set the parent and joint and query the provider.
/// `eax` is the live incoming EAX at the virtual call.
///
/// # Errors
/// Propagates query and diagnostic failures.
#[allow(clippy::too_many_arguments)]
pub fn set_parent_17510<H: SceneLinkHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut H,
    base: u32,
    child: u32,
    parent: u32,
    joint: u32,
    mut eax: u32,
) -> Result<u32, MshError> {
    heap.set_word(child.wrapping_add(8), parent, 0x1751c);
    if parent != 0 {
        eax = scene_query(
            heap,
            stack,
            host,
            base,
            parent,
            0xb,
            LinkQueryOutput::Field(child.wrapping_add(0x12c)),
            0x1752f,
        )?;
        heap.set_word(child.wrapping_add(0x128), eax, 0x17531);
    } else {
        heap.set_word(child.wrapping_add(0x128), 0, 0x17539);
    }
    if joint != u32::MAX {
        eax = heap.word(child.wrapping_add(0x128), 0x1754c);
        if eax == 0 {
            eax = host.link_report(heap, stack, 0x225f8)?;
        }
    }
    heap.set_word(child.wrapping_add(0xc), joint, 0x17560);
    Ok(eax)
}

impl<H: SceneLinkHost> Calls<'_, H> {
    fn parent(&mut self, heap: &mut Heap, child: u32) -> Result<u32, MshError> {
        let method = method_at(heap, child, 0xc, 0x1758a);
        if method == self.base.wrapping_add(0x17570) {
            return Ok(parent_17570(heap, child));
        }
        self.host
            .parent_other(heap, self.stack, child, method, 0x1758a)
    }

    fn set_parent(
        &mut self,
        heap: &mut Heap,
        child: u32,
        parent: u32,
        joint: u32,
    ) -> Result<u32, MshError> {
        let site = if self.attaching { 0x17635 } else { 0x176cc };
        let method = method_at(heap, child, 8, site);
        let eax = if self.attaching {
            joint
        } else {
            heap.word(child, 0x176c5)
        };
        if method != self.base.wrapping_add(0x17510) {
            return self
                .host
                .set_parent_other(heap, self.stack, child, method, parent, joint, eax, site);
        }
        set_parent_17510(
            heap, self.stack, self.host, self.base, child, parent, joint, eax,
        )
    }

    fn notify(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        source: u32,
        kind: u32,
    ) -> Result<u32, MshError> {
        let site = match kind {
            2 => 0x17662,
            6 => 0x17670,
            3 => 0x176f9,
            7 => 0x17716,
            _ => unreachable!(),
        };
        let table = heap.word(receiver, site);
        let method = heap.word(table.wrapping_add(0x50), site);
        let entry_eax = match kind {
            2 | 3 => receiver,
            6 => table,
            7 => source,
            _ => unreachable!(),
        };
        let word = self.query_words[self.notify_index];
        self.notify_index += 1;
        let eax = if method != self.base.wrapping_add(0x1ba0) {
            self.host.notify_scene_other(
                heap, self.stack, receiver, method, source, kind, entry_eax, site,
            )?
        } else {
            let mut host = LinkMeshHost {
                host: self.host,
                base: self.base,
            };
            let mut calls = MeshChildNotifications::new(
                heap, self.stack, &mut host, self.owner, word, self.base,
            );
            scene_notify_1ba0_eax(receiver, source, kind, entry_eax, &mut calls)?
        };
        self.last_notify_eax = eax;
        Ok(eax)
    }

    fn dirty(&mut self, heap: &mut Heap, scene: u32) -> Result<u32, MshError> {
        dispatch_scene_dirty(
            heap,
            self.stack,
            self.host,
            self.base,
            scene,
            self.last_notify_eax,
            0x1771c,
        )
    }
}

/// Dispatch the live invalidation slot, preserving the incoming EAX.
pub(crate) fn dispatch_scene_dirty<H: SceneLinkHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut H,
    base: u32,
    scene: u32,
    entry_eax: u32,
    site: u32,
) -> Result<u32, MshError> {
    let method = method_at(heap, scene, 0x30, site);
    if method != base.wrapping_add(0x25a0) {
        return host.dirty_other_eax(heap, stack, scene, method, entry_eax, site);
    }
    invalidate_scene_25a0(heap, stack, host, base, scene)
}

/// AniMesh.dll +0x25a0. Invalidate the scene and its live children.
///
/// # Errors
/// Propagates an error from a child's virtual invalidation.
pub fn invalidate_scene_25a0<H: SceneLinkHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut H,
    base: u32,
    scene: u32,
) -> Result<u32, MshError> {
    if heap.word(scene.wrapping_add(0xc), 0x25a8) != u32::MAX {
        heap.set_byte(scene.wrapping_add(0x7b9), 0, 0x25ae);
        heap.set_byte(scene.wrapping_add(0x7b8), 0, 0x25b4);
    }
    let mut count = heap.word(scene.wrapping_add(0x14), 0x25ba);
    let mut index = 0u32;
    let mut eax = 0;
    while (index as i32) < (count as i32) {
        let list = heap.word(scene.wrapping_add(0x10), 0x25c3);
        let child = heap.word(list.wrapping_add(index.wrapping_mul(4)), 0x25c6);
        dispatch_scene_dirty(heap, stack, host, base, child, child, 0x25cc)?;
        count = heap.word(scene.wrapping_add(0x14), 0x25cf);
        eax = count;
        index = index.wrapping_add(1);
    }
    Ok(eax)
}

/// AniMesh.dll +0x17580. Query words identify the live +0xb620 frames for the
/// two sequential notifications. The owner identifies the mesh subscription.
///
/// # Errors
/// Propagates failures from virtual calls and external allocation or reporting.
pub fn attach_scene_child_17580<H: SceneLinkHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut H,
    base: u32,
    owner: u32,
    query_words: [u32; 2],
    parent: u32,
    child: u32,
    joint: u32,
    entry_ecx: u32,
) -> Result<u32, MshError> {
    let mut calls = Calls {
        host,
        stack,
        base,
        owner,
        query_words,
        query_index: 0,
        notify_index: 0,
        last_notify_eax: 0,
        attaching: true,
    };
    attach_child_17580(
        heap,
        parent,
        child,
        joint,
        entry_ecx,
        &mut calls,
        |c, h, child| c.parent(h, child),
        |c, h, bytes, _| c.host.allocate(h, c.stack, bytes),
        |c, h, address, _| c.host.release(h, c.stack, address),
        |c, h, scene, id, out| {
            let site = [0x17625, 0x17646][c.query_index];
            c.query_index += 1;
            scene_query(
                h,
                c.stack,
                c.host,
                c.base,
                scene,
                id,
                LinkQueryOutput::Local(out),
                site,
            )
        },
        |c, h, child, parent, joint| c.set_parent(h, child, parent, joint),
        |c, h, receiver, source, kind| c.notify(h, receiver, source, kind),
        |c, h, site| c.host.link_report(h, c.stack, site),
    )
}

/// AniMesh.dll +0x17680. The two query words identify the notification frames.
///
/// # Errors
/// Propagates failures from virtual calls and external allocation or reporting.
pub fn detach_scene_child_17680<H: SceneLinkHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut H,
    base: u32,
    owner: u32,
    query_words: [u32; 2],
    parent: u32,
    child: u32,
    entry_ecx: u32,
) -> Result<u32, MshError> {
    let mut calls = Calls {
        host,
        stack,
        base,
        owner,
        query_words,
        query_index: 0,
        notify_index: 0,
        last_notify_eax: 0,
        attaching: false,
    };
    detach_child_17680(
        heap,
        parent,
        child,
        entry_ecx,
        &mut calls,
        |c, h, bytes, _| c.host.allocate(h, c.stack, bytes),
        |c, h, scene, id, out| {
            let site = [0x176dd, 0x1770a][c.query_index];
            c.query_index += 1;
            scene_query(
                h,
                c.stack,
                c.host,
                c.base,
                scene,
                id,
                LinkQueryOutput::Local(out),
                site,
            )
        },
        |c, h, child, parent, joint| c.set_parent(h, child, parent, joint),
        |c, h, receiver, source, kind| c.notify(h, receiver, source, kind),
        |c, h, child| c.dirty(h, child),
        |c, h, site| c.host.link_report(h, c.stack, site),
    )
}

#[cfg(test)]
pub(crate) mod tests;
