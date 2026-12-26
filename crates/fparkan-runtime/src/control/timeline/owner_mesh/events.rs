//! AniMesh scene child notifications and live scene state.

pub use super::{
    bounds::{BoundsEvent, BoundsEvents},
    matrix::PoseEvents,
};
use fparkan_msh::{
    animesh_pose::cache::PoseMatrixMesh,
    animesh_scene::{bounds::MeshBounds, setter::SceneArithmetic},
    MshError,
};

/// Native 0xae10 selection. An empty changed list still queries every joint.
#[derive(Clone, Copy, Debug)]
pub enum PoseChildSelection<'a> {
    Changed(&'a [u32]),
    Joint(u32),
    All,
}

/// The live scene and its child virtual slots. A backing handle identifies the
/// array returned by 0x17760 even if a callback replaces the scene's array.
pub trait SceneEventSlots {
    type Backing: Copy;

    fn latch_children_17760(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(Option<Self::Backing>, u32), MshError>;
    /// Read the latched slot. `Some(0)` is a null child, `None` an unreadable slot.
    fn child_at(&self, backing: Self::Backing, index: u32) -> Option<u32>;
    /// Child virtual slot +0x40, including AniMesh 0x17ea0 and Terrain 0x55380.
    fn child_joint(
        &mut self,
        child: u32,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
    /// Child virtual slot +0x50. The source is the receiver itself.
    fn notify_child(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    /// Route the original bounds virtual calls through the same scene.
    fn bounds_event(
        &mut self,
        event: BoundsEvent<'_>,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError>;
}

fn child<S: SceneEventSlots + ?Sized>(
    scene: &S,
    backing: Option<S::Backing>,
    index: u32,
    read_rva: u32,
    call_rva: u32,
) -> Result<u32, MshError> {
    let missing = |rva| {
        MshError::InvalidGeometry(format!(
            "AniMesh.dll RVA {rva:#x}: missing scene child at {index}"
        ))
    };
    let child = backing
        .and_then(|backing| scene.child_at(backing, index))
        .ok_or_else(|| missing(read_rva))?;
    if child == 0 {
        return Err(missing(call_rva));
    }
    Ok(child)
}

/// AniMesh.dll RVA 0xae10. Latch the array and count once, and reread the
/// selected entry after its joint getter before notifying it.
pub fn notify_pose_children_ae10<S: SceneEventSlots + ?Sized>(
    scene: &mut S,
    selection: PoseChildSelection<'_>,
    kind: u32,
    mesh: &mut PoseMatrixMesh<'_>,
    bounds: &mut MeshBounds,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<(), MshError> {
    let (backing, count) = scene.latch_children_17760(mesh, bounds, arithmetic)?;
    for index in 0..count {
        let receiver = match selection {
            PoseChildSelection::All => child(scene, backing, index, 0xae9b, 0xaea0)?,
            PoseChildSelection::Joint(joint) => {
                let first = child(scene, backing, index, 0xaec0, 0xaec4)?;
                if scene.child_joint(first, mesh, bounds, arithmetic)? != joint {
                    continue;
                }
                child(scene, backing, index, 0xaed2, 0xaed7)?
            }
            PoseChildSelection::Changed(changed) => {
                let first = child(scene, backing, index, 0xae3b, 0xae3f)?;
                let joint = scene.child_joint(first, mesh, bounds, arithmetic)?;
                if !changed.contains(&joint) {
                    continue;
                }
                child(scene, backing, index, 0xae67, 0xae70)?
            }
        };
        scene.notify_child(receiver, receiver, kind, mesh, bounds, arithmetic)?;
    }
    Ok(())
}

/// The same scene supplies pose notifications and bounds virtual calls.
pub struct OwnerMeshEvents<'a, S: SceneEventSlots + ?Sized> {
    pub scene: &'a mut S,
}

impl<S: SceneEventSlots + ?Sized> PoseEvents for OwnerMeshEvents<'_, S> {
    fn notify(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        notify_pose_children_ae10(
            self.scene,
            PoseChildSelection::Changed(changed),
            kind,
            mesh,
            bounds,
            arithmetic,
        )
    }
}

impl<S: SceneEventSlots + ?Sized> BoundsEvents for OwnerMeshEvents<'_, S> {
    fn bounds_event(
        &mut self,
        event: BoundsEvent<'_>,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        self.scene.bounds_event(event, mesh, bounds, arithmetic)
    }
}

/// The word at scene +0x120 is initially unknown until a native write or a
/// captured state supplies it. Its bits may represent any value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneStateWord(Option<u32>);

impl SceneStateWord {
    /// AniMesh.dll RVA 0x17d60.
    pub fn get_17d60(&self) -> Result<u32, MshError> {
        self.0.ok_or_else(|| {
            MshError::InvalidGeometry("AniMesh.dll RVA 0x17d60: unknown scene word".into())
        })
    }

    /// AniMesh.dll RVA 0x17d70.
    pub fn set_17d70(&mut self, value: u32) {
        self.0 = Some(value);
    }
}

#[cfg(test)]
mod tests;
