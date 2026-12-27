//! AniMesh scene transforms and notifications.

use crate::MshError;
use fparkan_x87::{ngi32::fast::matrix_product_1c540, X87Stack};

pub mod activation;
pub mod bounds;
pub mod collision_ray;
mod construct;
pub mod geometry;
pub mod links;
pub mod manual_event;
pub mod mesh_child_notification;
pub mod query;
pub mod setter;
pub mod sphere;
pub mod state;

pub use construct::{
    initialize_scene_base_173d0, initialize_scene_image_1000, initialize_scene_image_173d0,
    initialize_scene_transform_1000,
};
pub use state::SceneStateWord;

/// Matrix addresses returned by the scene getter at RVA 0x2470.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum SceneMatrixSlot {
    /// Local matrix at +0x6f8.
    Local = 0x6f8,
    /// Relative matrix at +0x738.
    Relative = 0x738,
    /// World matrix at +0x778.
    World = 0x778,
}

/// Source returned by a scene or joint provider. A slot aliases this scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneMatrixSource {
    /// The provider returned an address within the receiving scene.
    SceneSlot(SceneMatrixSlot),
    /// The provider returned a matrix outside the receiving scene.
    Words([u32; 16]),
}

/// The scene getter's synchronous virtual call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneMatrixRequest {
    /// Parent scene, virtual slot +0x20.
    Parent { parent: u32, selector: u32 },
    /// Joint provider, virtual slot +0x10.
    Joint {
        provider: u32,
        joint: i32,
        selector: u32,
    },
}

/// Scene fields used by the matrix getter and invalidation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneTransform {
    /// Parent at +0x08, represented by a nonzero object identity.
    pub parent: Option<u32>,
    /// Joint index at +0x0c. The native sentinel is -1.
    pub joint: i32,
    /// Joint provider at +0x12c.
    pub provider: Option<u32>,
    /// Raw local, relative and world matrices.
    pub local: [u32; 16],
    pub relative: [u32; 16],
    pub world: [u32; 16],
    /// Bytes at +0x7b8, +0x7b9 and +0x7ba.
    pub local_ready: u8,
    pub relative_ready: u8,
    pub world_ready: u8,
}

impl SceneTransform {
    /// Reads a published matrix address.
    #[must_use]
    pub fn matrix(&self, slot: SceneMatrixSlot) -> &[u32; 16] {
        match slot {
            SceneMatrixSlot::Local => &self.local,
            SceneMatrixSlot::Relative => &self.relative,
            SceneMatrixSlot::World => &self.world,
        }
    }

    fn matrix_mut(&mut self, slot: SceneMatrixSlot) -> &mut [u32; 16] {
        match slot {
            SceneMatrixSlot::Local => &mut self.local,
            SceneMatrixSlot::Relative => &mut self.relative,
            SceneMatrixSlot::World => &mut self.world,
        }
    }
}

fn missing(rva: u32, field: &'static str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {rva:#x}: {field}"))
}

fn matrix_offset(slot: SceneMatrixSlot) -> u32 {
    match slot {
        SceneMatrixSlot::Local => 8,
        SceneMatrixSlot::Relative => 72,
        SceneMatrixSlot::World => 136,
    }
}

fn store(memory: &mut [u8], offset: u32, words: &[u32; 16]) {
    for (word, bytes) in words
        .iter()
        .zip(memory[offset as usize..].chunks_exact_mut(4))
    {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
}

fn product(
    scene: &mut SceneTransform,
    dst: SceneMatrixSlot,
    source: SceneMatrixSource,
    mxcsr: &mut u32,
    stack: &mut X87Stack,
) {
    // Preserve aliasing when the virtual call returns one of this scene's slots.
    // The offsets select the MOVUPS implementation of the same native product.
    let mut memory = [0; 264];
    store(
        &mut memory,
        matrix_offset(SceneMatrixSlot::Local),
        &scene.local,
    );
    store(&mut memory, matrix_offset(dst), scene.matrix(dst));
    let source_offset = match source {
        SceneMatrixSource::SceneSlot(slot) => {
            if slot != SceneMatrixSlot::Local && slot != dst {
                store(&mut memory, matrix_offset(slot), scene.matrix(slot));
            }
            matrix_offset(slot)
        }
        SceneMatrixSource::Words(words) => {
            store(&mut memory, 200, &words);
            200
        }
    };
    let dst_offset = matrix_offset(dst);
    matrix_product_1c540(
        &mut memory,
        dst_offset,
        source_offset,
        matrix_offset(SceneMatrixSlot::Local),
        mxcsr,
        stack,
    );
    *scene.matrix_mut(dst) = std::array::from_fn(|index| {
        let at = dst_offset as usize + index * 4;
        u32::from_le_bytes(memory[at..at + 4].try_into().unwrap())
    });
}

/// AniMesh.dll RVA 0x2470. Publishes the selected address before any virtual call.
/// The callback may change scene fields and can observe the published address.
///
/// # Errors
/// Returns an error for a missing provider or an error from the virtual call.
pub fn scene_matrix_2470(
    scene: &mut SceneTransform,
    selector: u32,
    output: &mut Option<SceneMatrixSlot>,
    mxcsr: &mut u32,
    stack: &mut X87Stack,
    mut query: impl FnMut(
        &mut SceneTransform,
        Option<SceneMatrixSlot>,
        SceneMatrixRequest,
        &mut u32,
        &mut X87Stack,
    ) -> Result<SceneMatrixSource, MshError>,
) -> Result<(), MshError> {
    let slot = match selector {
        0 => SceneMatrixSlot::Relative,
        1 => SceneMatrixSlot::Local,
        2 => SceneMatrixSlot::World,
        _ => return Ok(()),
    };
    *output = Some(slot);
    match slot {
        SceneMatrixSlot::Local => {}
        SceneMatrixSlot::Relative => {
            if scene.relative_ready == 0 {
                if scene.joint == -1 {
                    scene.relative = scene.local;
                } else {
                    let provider = scene
                        .provider
                        .filter(|id| *id != 0)
                        .ok_or_else(|| missing(0x2579, "null joint provider"))?;
                    let request = SceneMatrixRequest::Joint {
                        provider,
                        joint: scene.joint,
                        selector: 0,
                    };
                    let source = query(scene, *output, request, mxcsr, stack)?;
                    product(scene, slot, source, mxcsr, stack);
                }
                scene.relative_ready = 1;
            }
        }
        SceneMatrixSlot::World => {
            if scene.world_ready == 0 {
                if let Some(parent) = scene.parent.filter(|id| *id != 0) {
                    let request = if scene.joint == -1 {
                        SceneMatrixRequest::Parent {
                            parent,
                            selector: 2,
                        }
                    } else {
                        let provider = scene
                            .provider
                            .filter(|id| *id != 0)
                            .ok_or_else(|| missing(0x24f8, "null joint provider"))?;
                        SceneMatrixRequest::Joint {
                            provider,
                            joint: scene.joint,
                            selector: 2,
                        }
                    };
                    let source = query(scene, *output, request, mxcsr, stack)?;
                    product(scene, slot, source, mxcsr, stack);
                }
            }
        }
    }
    Ok(())
}

/// Live child table and virtual invalidation for RVA 0x25a0.
pub trait SceneChildren {
    /// Signed count at +0x14.
    fn child_count(&self) -> i32;
    /// Identity at the current +0x10 array entry.
    fn child_at(&self, index: usize) -> Option<u32>;
    /// Invoke the child's virtual slot +0x30.
    fn invalidate_child(&mut self, scene: &mut SceneTransform, child: u32) -> Result<(), MshError>;
}

/// AniMesh.dll RVA 0x25a0. Reads the count and array again after each child call.
///
/// # Errors
/// Returns an error for an invalid child entry or a failed virtual call.
pub fn scene_invalidate_25a0(
    scene: &mut SceneTransform,
    children: &mut impl SceneChildren,
) -> Result<(), MshError> {
    if scene.joint != -1 {
        scene.relative_ready = 0;
        scene.local_ready = 0;
    }
    let mut index = 0_i32;
    while index < children.child_count() {
        let child = children
            .child_at(index as usize)
            .filter(|id| *id != 0)
            .ok_or_else(|| missing(0x25c6, "missing child entry"))?;
        children.invalidate_child(scene, child)?;
        index = index.wrapping_add(1);
    }
    Ok(())
}

/// Subscriber fields read in native order by RVA 0x1ba0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum SceneSubscriberSlot {
    /// +0x140.
    First = 0x140,
    /// +0x158.
    Second = 0x158,
    /// +0x170.
    Third = 0x170,
}

/// Virtual calls and live subscriber fields of the broadcaster.
pub trait SceneNotifications {
    /// Invoke the broadcaster's virtual slot +0x30.
    fn invalidate(&mut self, scene: u32) -> Result<(), MshError>;
    /// Read a subscriber from the indicated field of the broadcaster.
    fn subscriber(&self, scene: u32, slot: SceneSubscriberSlot) -> Option<u32>;
    /// Invoke the subscriber's virtual slot +8 with EDX=0x15 and the shared packet.
    fn notify(&mut self, subscriber: u32, code: u32, packet: &mut [u32; 2])
        -> Result<(), MshError>;

    /// Invoke +0x30 and return its EAX when the host exposes it.
    fn invalidate_eax(&mut self, scene: u32) -> Result<Option<u32>, MshError> {
        self.invalidate(scene)?;
        Ok(None)
    }

    /// Invoke +8 and return its EAX when the host exposes it.
    fn notify_eax(
        &mut self,
        subscriber: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<Option<u32>, MshError> {
        self.notify(subscriber, code, packet)?;
        Ok(None)
    }
}

/// AniMesh.dll RVA 0x1ba0. A single mutable packet is shared by all callbacks.
///
/// # Errors
/// Returns an error from a virtual call.
pub fn scene_notify_1ba0(
    scene: u32,
    source: u32,
    kind: u32,
    calls: &mut impl SceneNotifications,
) -> Result<(), MshError> {
    scene_notify_1ba0_run(scene, source, kind, None, calls).map(|_| ())
}

/// AniMesh.dll RVA 0x1ba0, preserving the EAX left by the last virtual call.
/// With no calls, the entry EAX is preserved.
///
/// # Errors
/// Returns an error from a virtual call or when its final EAX is unavailable.
pub fn scene_notify_1ba0_eax(
    scene: u32,
    source: u32,
    kind: u32,
    entry_eax: u32,
    calls: &mut impl SceneNotifications,
) -> Result<u32, MshError> {
    scene_notify_1ba0_run(scene, source, kind, Some(entry_eax), calls)?.ok_or_else(|| {
        MshError::InvalidGeometry(
            "AniMesh.dll RVA 0x1ba0: final virtual-call EAX unavailable".into(),
        )
    })
}

fn scene_notify_1ba0_run(
    scene: u32,
    source: u32,
    kind: u32,
    mut eax: Option<u32>,
    calls: &mut impl SceneNotifications,
) -> Result<Option<u32>, MshError> {
    if kind == 5 || kind == 4 {
        eax = calls.invalidate_eax(scene)?;
    }
    let mut packet = [kind, source];
    for slot in [
        SceneSubscriberSlot::First,
        SceneSubscriberSlot::Second,
        SceneSubscriberSlot::Third,
    ] {
        if let Some(subscriber) = calls.subscriber(scene, slot).filter(|id| *id != 0) {
            eax = calls.notify_eax(subscriber, 0x15, &mut packet)?;
        }
    }
    Ok(eax)
}

/// The event 0x15, kinds 5/9 branch of AniMesh.dll RVA 0x6fc0 (tail 0x72bd).
/// `scene` is the mesh's stored scene at +0x1c. The getter returns its selector-2
/// matrix. Other kinds leave these fields untouched.
///
/// # Errors
/// Returns an error for a missing stored scene or a failed getter.
pub fn mesh_scene_changed_72bd(
    kind: u32,
    scene: Option<u32>,
    root_world: &mut [u32; 16],
    world_dirty: &mut u8,
    getter: impl FnOnce(u32, u32) -> Result<[u32; 16], MshError>,
) -> Result<(), MshError> {
    if kind == 5 || kind == 9 {
        let scene = scene
            .filter(|id| *id != 0)
            .ok_or_else(|| missing(0x72bd, "null stored scene"))?;
        *root_world = getter(scene, 2)?;
        *world_dirty = 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
