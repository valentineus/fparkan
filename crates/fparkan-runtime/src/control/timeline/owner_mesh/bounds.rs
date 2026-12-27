//! Live AniMesh bounds prepass and its resource and virtual-call boundaries.

use super::matrix::{MatrixAccess, PoseEvents};
use fparkan_assets::PreparedModel;
use fparkan_msh::{
    animesh_pose::matrix::NodeMatrixTable,
    animesh_scene::{
        bounds::{
            mesh_bounds_9510, BoundsCall, MeshBounds, MeshBoundsHost, NodeBounds, PartBounds,
        },
        geometry::{mesh_corners_f760, mesh_sphere_f3b0, GeometryHost, GeometrySlot},
        setter::SceneArithmetic,
    },
    node38_metadata, ModelAsset, MshError, NodeId,
};

fn missing(rva: u32, field: &'static str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {rva:#x}: {field}"))
}

fn sphere(model: &ModelAsset) -> [u32; 4] {
    let [x, y, z] = model.bounding_sphere_center.map(f32::to_bits);
    [x, y, z, model.bounding_sphere_radius.to_bits()]
}

/// Initial A460 bounds copied from the root Res2 header.
pub(crate) fn initial_bounds(model: &PreparedModel) -> Result<MeshBounds, MshError> {
    let header = model
        .validated
        .res2_bounds
        .as_ref()
        .ok_or_else(|| missing(0xa460, "root Res2 header"))?;
    Ok(MeshBounds {
        corners: header.corners,
        filtered_corners: [[0; 3]; 8],
        sphere: sphere(&model.validated),
        filtered_sphere: [0; 4],
        extents: header.extents,
        dirty: 1,
    })
}

/// Res2 owner and first global node of an A460 part.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BoundsPart {
    pub(crate) component: u32,
    /// First global node of the part, when it has one.
    pub(crate) node: Option<u32>,
}

/// External calls made while the bounds prepass or a geometry query is active.
pub enum BoundsEvent<'a> {
    QueryIid17,
    SupportSphere {
        provider: u32,
        mode: u32,
        output: &'a mut [u32; 4],
    },
    SceneState,
    SceneMatrix {
        selector: u32,
        output: &'a mut Option<[u32; 16]>,
    },
}

pub trait BoundsEvents: PoseEvents {
    fn bounds_event(
        &mut self,
        event: BoundsEvent<'_>,
        mesh: &mut fparkan_msh::animesh_pose::cache::PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError>;
}

/// A temporary projection over the same live pose and bounds used by 8B30.
pub(crate) struct BoundsAccess<'b, 'a, N: BoundsEvents + ?Sized> {
    matrix: &'b mut MatrixAccess<'a, N>,
    parts: &'b [BoundsPart],
    filtered_ready: &'b mut bool,
    saw_query: bool,
}

impl<'b, 'a, N: BoundsEvents + ?Sized> BoundsAccess<'b, 'a, N> {
    pub(crate) fn new(
        matrix: &'b mut MatrixAccess<'a, N>,
        parts: &'b [BoundsPart],
        filtered_ready: &'b mut bool,
    ) -> Self {
        Self {
            matrix,
            parts,
            filtered_ready,
            saw_query: false,
        }
    }

    pub(crate) fn update(&mut self, arithmetic: &mut SceneArithmetic<'_>) -> Result<(), MshError> {
        self.saw_query = false;
        let result = mesh_bounds_9510(self, arithmetic);
        if result.is_ok() && self.saw_query {
            *self.filtered_ready = true;
        }
        result
    }

    fn event(
        &mut self,
        event: BoundsEvent<'_>,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        self.matrix.events.bounds_event(
            event,
            &mut self.matrix.mesh,
            self.matrix.bounds,
            arithmetic,
        )
    }

    fn model_node(&self, index: u32) -> Option<(&ModelAsset, NodeId)> {
        let node = self.matrix.mesh.matrices.get(index as usize)?;
        let model = &self.matrix.model(node.component)?.validated;
        Some((model, NodeId(node.authored_node)))
    }
}

impl<N: BoundsEvents + ?Sized> MeshBoundsHost for BoundsAccess<'_, '_, N> {
    fn bounds(&self) -> &MeshBounds {
        self.matrix.bounds
    }
    fn bounds_mut(&mut self) -> &mut MeshBounds {
        self.matrix.bounds
    }
    fn scale(&self) -> Option<[u32; 3]> {
        self.matrix.mesh.scale
    }
    fn part_count(&self) -> u32 {
        self.parts.len() as u32
    }
    fn part(&self, index: u32) -> Option<PartBounds<'_>> {
        let part = self.parts.get(index as usize)?;
        let model = &self.matrix.model(part.component)?.validated;
        let header = model.res2_bounds.as_ref()?;
        Some(PartBounds {
            corners: &header.corners,
            sphere: sphere(model),
            node: part.node,
        })
    }
    fn node_count(&self) -> u32 {
        self.matrix.mesh.matrices.len() as u32
    }
    fn node(&self, index: u32) -> Option<NodeBounds<'_>> {
        let node = self.matrix.mesh.matrices.get(index as usize)?;
        let parent = self.matrix.mesh.properties.get(index as usize)?.parent;
        Some(NodeBounds {
            model: &node.model,
            parent: (parent != u32::MAX).then_some(parent),
        })
    }
    fn node_flag_word(&self, index: u32) -> Option<u16> {
        let (model, authored) = self.model_node(index)?;
        Some(node38_metadata(model, authored)?.header_flags)
    }
    fn call(
        &mut self,
        call: BoundsCall<'_>,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        match call {
            BoundsCall::UpdatePose => {
                let mut table = self.matrix.table();
                self.matrix.refresh(&mut table, arithmetic)?;
                Ok(None)
            }
            BoundsCall::QueryIid17 => {
                self.saw_query = true;
                self.event(BoundsEvent::QueryIid17, arithmetic)
            }
            BoundsCall::SupportSphere {
                provider,
                mode,
                output,
            } => self.event(
                BoundsEvent::SupportSphere {
                    provider,
                    mode,
                    output,
                },
                arithmetic,
            ),
            BoundsCall::SceneState => {
                // 0x9510 has published its entire filtered corner template
                // before the first scene call in the filtered node pass.
                *self.filtered_ready = true;
                self.event(BoundsEvent::SceneState, arithmetic)
            }
            BoundsCall::NodeSphere {
                state,
                node,
                selector,
                flags,
                output,
            } => {
                mesh_sphere_f3b0(self, [state, node], selector, flags, output, arithmetic)?;
                Ok(None)
            }
            BoundsCall::NodeCorners {
                state,
                node,
                selector,
                flags,
                output,
            } => {
                let mut corners = [[0; 3]; 8];
                mesh_corners_f760(
                    self,
                    [state, node],
                    selector,
                    flags,
                    &mut corners,
                    arithmetic,
                )?;
                *output = Some(corners);
                Ok(None)
            }
        }
    }
}

impl<N: BoundsEvents + ?Sized> GeometryHost for BoundsAccess<'_, '_, N> {
    fn matrix_table(&self) -> NodeMatrixTable {
        self.matrix.table()
    }
    fn refresh_pose(
        &mut self,
        table: &mut NodeMatrixTable,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.matrix.refresh(table, arithmetic)
    }
    fn matrix(&self, address: u32) -> Option<&[u32; 16]> {
        self.matrix.matrix(address)
    }
    fn slot(&self, node: u32) -> Result<Option<GeometrySlot>, MshError> {
        let (model, authored) = self
            .model_node(node)
            .ok_or_else(|| missing(0x124d0, "node model"))?;
        let stage = self
            .matrix
            .mesh
            .properties
            .get(node as usize)
            .ok_or_else(|| missing(0x124d0, "node stage"))?
            .state
            .visible_stage as i32;
        model
            .geometry_slot_124d0(authored, stage)
            .map(|slot| slot.map(GeometrySlot::from))
    }
    fn scale(&self) -> Option<[u32; 3]> {
        self.matrix.mesh.scale
    }
    fn scene_matrix(
        &mut self,
        selector: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<[u32; 16], MshError> {
        let mut output = None;
        self.event(
            BoundsEvent::SceneMatrix {
                selector,
                output: &mut output,
            },
            arithmetic,
        )?;
        output.ok_or_else(|| missing(0x2470, "scene matrix output"))
    }
    fn root_sphere(&self, filtered: bool) -> Result<[u32; 4], MshError> {
        Ok(if filtered {
            self.matrix.bounds.filtered_sphere
        } else {
            self.matrix.bounds.sphere
        })
    }
    fn root_corners(&self, filtered: bool) -> Result<[[u32; 3]; 8], MshError> {
        match (filtered, *self.filtered_ready) {
            (true, false) => Err(missing(
                0xf760,
                "filtered corners have not been initialized",
            )),
            (true, true) => Ok(self.matrix.bounds.filtered_corners),
            (false, _) => Ok(self.matrix.bounds.corners),
        }
    }
    fn node_flags(&self, node: u32) -> Result<u16, MshError> {
        self.node_flag_word(node)
            .ok_or_else(|| missing(0xf760, "authored node flags"))
    }
    fn node_parent(&self, node: u32) -> Result<u32, MshError> {
        self.matrix
            .mesh
            .properties
            .get(node as usize)
            .map(|p| p.parent)
            .ok_or_else(|| missing(0xf760, "node parent"))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
impl super::OwnerMesh {
    /// Exercise the live +0x14580 receiver from a Control test.
    pub(crate) fn root_sphere_14580_for_test(
        &mut self,
        mode: u32,
        output: &mut [u32; 4],
        stack: &mut fparkan_x87::X87Stack,
    ) -> Result<u32, MshError> {
        let bounds = self
            .bounds
            .as_ref()
            .ok_or_else(|| missing(0x14580, "root bounds"))?;
        let pose = self.pose.view();
        Ok(fparkan_msh::animesh_scene::sphere::mesh_sphere_14580(
            &bounds.sphere,
            pose.root_world,
            mode,
            output,
            stack,
        ))
    }
}
