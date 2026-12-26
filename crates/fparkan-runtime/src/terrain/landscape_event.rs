//! Typed receiver for Terrain.dll RVA 0x13530.

use fparkan_msh::animesh_pose::assembly::OwnedPoseMesh;
use fparkan_msh::animesh_scene::sphere::mesh_sphere_14580;
use fparkan_x87::{
    ngi32::driver::Heap, terrain::landscape::events::landscape_event_13530, X87Stack,
};
use std::num::NonZeroU32;

/// The interface returned for the selected secondary at the sphere call.
pub enum LandscapeSphereBinding<'a> {
    /// The actual AniMesh receiver and its current sphere field.
    AniMesh {
        mesh: &'a mut OwnedPoseMesh,
        sphere: &'a [u32; 4],
    },
    /// Another IID 0x18 provider, resolved by the owner of that object.
    External(&'a mut dyn LandscapeSphereProvider),
}

/// The sphere virtual call of an externally owned IID 0x18 interface.
pub trait LandscapeSphereProvider {
    fn sphere(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        secondary: NonZeroU32,
        mode: u32,
        output: &mut [u32; 4],
    );
}

/// Live calls made by the landscape receiver. Pointer words identify objects in
/// the caller's address map. Allocation can return zero on failure.
pub trait LandscapeEventHost {
    /// Area-map virtual call at Terrain.dll RVA 0x1354e.
    fn area_event(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        area: u32,
        child: u32,
        event: u32,
    ) -> u32;

    /// Child class virtual call at RVA 0x13575.
    fn child_class(&mut self, heap: &mut Heap, stack: &mut X87Stack, child: u32) -> u32;

    /// Child interface query at RVA 0x13598. Both words retain their native bits.
    fn query_interface(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        child: u32,
        iid: u32,
    ) -> (u32, u32);

    /// Child matrix virtual call at RVA 0x135a8.
    fn child_matrix(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        child: u32,
        selector: u32,
    ) -> [u32; 16];

    /// Resolve the actual secondary only when the sphere call is reached.
    fn sphere_binding(&mut self, secondary: NonZeroU32) -> LandscapeSphereBinding<'_>;

    /// Native allocation, including a possible null result.
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32;

    /// Native release. The host retains the original null-pointer behavior.
    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32);
}

/// Borrowed terrain storage and its live parent scene identity.
pub struct LandscapeReceiver<'a> {
    heap: &'a mut Heap,
    errno: &'a mut u32,
    parent: NonZeroU32,
}

impl<'a> LandscapeReceiver<'a> {
    /// Borrow the terrain heap and CRT errno cell for the receiver's lifetime.
    /// `parent` identifies the landscape object in the heap's address map.
    pub fn new(heap: &'a mut Heap, errno: &'a mut u32, parent: NonZeroU32) -> Self {
        Self {
            heap,
            errno,
            parent,
        }
    }

    /// Terrain.dll RVA 0x13530. The same heap, errno and x87 state remain live
    /// across repeated events and every synchronous callback.
    /// The return value is the native EAX word. Writes remain visible if a
    /// later call faults.
    ///
    /// # Panics
    /// Panics at the native RVA for an unmapped access or a null sphere
    /// receiver. The host must resolve each nonzero interface to its live object.
    pub fn event(
        &mut self,
        child: NonZeroU32,
        event: u32,
        stack: &mut X87Stack,
        host: &mut impl LandscapeEventHost,
    ) -> u32 {
        landscape_event_13530(
            self.heap,
            stack,
            self.errno,
            self.parent.get(),
            child.get(),
            event,
            host,
            |host, heap, stack, area, child, event| {
                host.area_event(heap, stack, area, child, event)
            },
            |host, heap, stack, child| host.child_class(heap, stack, child),
            |host, heap, stack, child, iid| host.query_interface(heap, stack, child, iid),
            |host, heap, stack, child, selector| host.child_matrix(heap, stack, child, selector),
            |host, heap, stack, secondary, mode, output| {
                let secondary = NonZeroU32::new(secondary)
                    .expect("Terrain.dll RVA 0x13616: null sphere receiver");
                match host.sphere_binding(secondary) {
                    LandscapeSphereBinding::AniMesh { mesh, sphere } => {
                        let view = mesh.view();
                        let _ = mesh_sphere_14580(sphere, view.root_world, mode, output, stack);
                    }
                    LandscapeSphereBinding::External(provider) => {
                        provider.sphere(heap, stack, secondary, mode, output);
                    }
                }
            },
            |host, heap, bytes, rva| host.allocate(heap, bytes, rva),
            |host, heap, address, rva| host.delete(heap, address, rva),
        )
    }
}

#[cfg(test)]
#[path = "landscape_event/tests.rs"]
pub(crate) mod tests;
