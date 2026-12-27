//! Borrowed Control owner fields and the live AniMesh node storage.

use crate::{
    control::timeline::owner_mesh::OwnerMesh, MissionAssets, MissionControlDeviceTableState,
    MissionControlNodeProviderTableUnavailableReason,
    MissionControlOwnerProfileLoadProjectionUnavailableReason,
};
use fparkan_msh::{
    change_node_flags_5500,
    node_property::{
        node_property_51f0, NodePropertyAddress, NodePropertyScratch, NodePropertySource,
    },
    set_node_stage_5810, MshError,
};
use fparkan_x87::X87Stack;
use std::{collections::TryReserveError, fmt};

mod adapter;
mod provider;
mod scene;
mod state;

#[cfg(test)]
mod tests;

pub use adapter::{OwnerStage, OwnerStageArithmetic, OwnerStageMatrix, OwnerStageServices};
pub use provider::OwnerStageRow;
pub use scene::StageScene;
pub use state::{OwnerDamageState, OwnerNodeAmountState};

/// Access failures identify the native boundary and the missing backing field.
#[derive(Debug)]
pub enum OwnerStageError {
    StageUpdate(Box<super::update::StageUpdateError<OwnerStageError>>),
    Missing {
        rva: u32,
        field: &'static str,
    },
    ProviderAddress {
        rva: u32,
        ordinal: u32,
    },
    ProviderTable {
        rva: u32,
        reason: MissionControlNodeProviderTableUnavailableReason,
    },
    ProfileLoad {
        rva: u32,
        reason: MissionControlOwnerProfileLoadProjectionUnavailableReason,
    },
    Mesh {
        rva: u32,
        source: MshError,
    },
    Allocation {
        rva: u32,
        source: TryReserveError,
    },
}

impl fmt::Display for OwnerStageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StageUpdate(source) => write!(f, "Control.dll 0x11220: {source:?}"),
            Self::Missing { rva, field } => write!(f, "stage RVA {rva:#x}: missing {field}"),
            Self::ProviderAddress { rva, ordinal } => {
                write!(
                    f,
                    "Control.dll RVA {rva:#x}: invalid provider ordinal {ordinal}"
                )
            }
            Self::ProviderTable { rva, reason } => {
                write!(f, "Control.dll RVA {rva:#x}: provider table {reason:?}")
            }
            Self::ProfileLoad { rva, reason } => {
                write!(f, "Control.dll RVA {rva:#x}: profile load {reason:?}")
            }
            Self::Mesh { rva, source } => write!(f, "AniMesh.dll RVA {rva:#x}: {source}"),
            Self::Allocation { rva, source } => write!(f, "AniMesh.dll RVA {rva:#x}: {source}"),
        }
    }
}

impl std::error::Error for OwnerStageError {}

/// The provider rows and mesh remain owned by the loaded object.
pub struct OwnerStageData<'a> {
    pub(super) table: &'a mut MissionControlDeviceTableState,
    pub(super) mesh: &'a mut OwnerMesh,
    /// Control +0x548 in this physical owner's attached body.
    pub(super) scale_product: Option<&'a u32>,
    /// Control +0xe4 belongs to the same physical body's clock.
    #[cfg(test)]
    pub(super) body_clock: Option<&'a fparkan_x87::control::pose::clock::BodyClock>,
    pub(super) assets: &'a MissionAssets,
    pub(super) scratch: &'a mut NodePropertyScratch,
}

impl<'a> OwnerStageData<'a> {
    /// Borrow the provider rows and nodes from one live object generation.
    ///
    /// # Errors
    /// Rejects deleted owners and incomplete component loads before the first store.
    pub fn from_loaded(
        engine: &'a mut crate::Engine,
        handle: crate::ObjectHandle,
        scratch: &'a mut NodePropertyScratch,
    ) -> Result<Self, OwnerStageError> {
        Self::from_loaded_parts(engine, handle, scratch).map(|(owner, _)| owner)
    }

    /// Borrow the stage and damage storage of the same live generation.
    pub(super) fn from_loaded_parts(
        engine: &'a mut crate::Engine,
        handle: crate::ObjectHandle,
        scratch: &'a mut NodePropertyScratch,
    ) -> Result<(Self, &'a mut OwnerDamageState), OwnerStageError> {
        let missing = |field| OwnerStageError::Missing {
            rva: 0x11220,
            field,
        };
        fparkan_world::transform_state(&engine.world, handle)
            .map_err(|_| missing("live Control owner"))?;
        let mission = engine.loaded.as_mut().ok_or_else(|| missing("mission"))?;
        let table = mission
            .control_device_tables
            .iter_mut()
            .find(|table| table.handle == handle)
            .ok_or_else(|| missing("Control device table"))?;
        let physical = mission
            .control_meshes
            .get_mut(&handle)
            .ok_or_else(|| missing("owner mesh"))?
            .as_mut()
            .map_err(|_| missing("completed owner mesh"))?;
        let owner = Self {
            table,
            mesh: &mut physical.mesh,
            scale_product: physical.body.as_deref().map(|body| &body.scale.product),
            #[cfg(test)]
            body_clock: physical.body.as_deref().map(|body| &body.clock),
            assets: &mission.mission_assets,
            scratch,
        };
        Ok((owner, &mut physical.damage))
    }

    // AniMesh uses a wrapping 0x130-byte global node address.
    fn mesh_ordinal(ordinal: u32, rva: u32) -> Result<usize, OwnerStageError> {
        let offset = ordinal.wrapping_mul(0x130);
        if offset % 0x130 != 0 {
            return Err(OwnerStageError::Missing {
                rva,
                field: "unaligned node record",
            });
        }
        Ok((offset / 0x130) as usize)
    }

    /// AniMesh.dll 0x5780, including its all-ones miss result.
    pub(super) fn first_component(&mut self, component: u32) -> u32 {
        self.mesh
            .pose
            .view()
            .matrices
            .iter()
            .position(|n| n.component == component)
            .map_or(u32::MAX, |i| i as u32)
    }

    /// AniMesh.dll 0x57c0 counts all matching global nodes.
    pub(super) fn count_component(&mut self, component: u32) -> u32 {
        self.mesh
            .pose
            .view()
            .matrices
            .iter()
            .filter(|n| n.component == component)
            .count() as u32
    }

    /// AniMesh.dll 0x5500 operates on the live node, cache and visible list.
    pub(super) fn change_flags(
        &mut self,
        ordinal: u32,
        mode: u32,
        mask: u32,
    ) -> Result<(), OwnerStageError> {
        let index = Self::mesh_ordinal(ordinal, 0x5500)?;
        let view = self.mesh.pose.view();
        if index >= view.properties.len() || index >= view.caches.len() {
            return Err(OwnerStageError::Missing {
                rva: 0x5500,
                field: "node flags",
            });
        }
        if mode & 0x200 != 0 && index as u32 != ordinal {
            return Err(OwnerStageError::Missing {
                rva: 0x5500,
                field: "recursive wrapped node linkage",
            });
        }
        change_node_flags_5500(
            view.properties,
            view.caches,
            view.interpolation,
            view.visible,
            index,
            mode,
            mask,
        )
        .map(|_| ())
        .map_err(|source| OwnerStageError::Allocation {
            rva: 0x5500,
            source,
        })
    }

    /// AniMesh.dll 0x5810 stores the stage on the live node.
    pub(super) fn set_mesh_stage(
        &mut self,
        ordinal: u32,
        stage: u32,
    ) -> Result<(), OwnerStageError> {
        set_node_stage_5810(self.mesh.pose.view().properties, ordinal, stage)
            .map(|_| ())
            .map_err(|source| OwnerStageError::Mesh {
                rva: 0x5810,
                source,
            })
    }

    /// AniMesh.dll 0x51f0 leaves the output unchanged for unsupported selectors.
    pub(super) fn node_property(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        selector: u32,
        out: &mut Option<NodePropertyAddress>,
    ) -> Result<bool, OwnerStageError> {
        if !matches!(selector, 0x0a | 0x0d | 0x0e | 0x0f | 0x10) {
            return Ok(false);
        }
        let index = Self::mesh_ordinal(ordinal, 0x51f0)?;
        let (component, authored, flags, link, stage) = {
            let view = self.mesh.pose.view();
            let missing = || OwnerStageError::Missing {
                rva: 0x51f0,
                field: "node property",
            };
            let matrix = view.matrices.get(index).ok_or_else(missing)?;
            let node = view.properties.get(index).ok_or_else(missing)?;
            let cache = view.caches.get(index).ok_or_else(missing)?;
            (
                matrix.component,
                matrix.authored_node,
                node.node_flags_54e0(cache),
                node.parent,
                node.state.visible_stage,
            )
        };
        let scale = self.mesh.pose.scale_words().1;
        let source = if matches!(selector, 0x0a | 0x0d) {
            NodePropertySource {
                flags_14: flags,
                link_18: link,
                model_node: authored,
                current_stage: stage as i32,
                scale,
                model_nodes: None,
                model_slots: &[],
            }
        } else {
            let model =
                self.mesh
                    .model(self.assets, component)
                    .ok_or(OwnerStageError::Missing {
                        rva: 0x51f0,
                        field: "component model",
                    })?;
            crate::control_profile::node_property_source(
                &model.validated,
                authored as usize,
                stage as i32,
                scale,
            )
            .ok_or(OwnerStageError::Missing {
                rva: 0x51f0,
                field: "authored node",
            })?
        };
        let source = NodePropertySource {
            flags_14: flags,
            link_18: link,
            ..source
        };
        node_property_51f0(stack, self.scratch, source, selector, out).map_err(|source| {
            OwnerStageError::Mesh {
                rva: 0x51f0,
                source,
            }
        })
    }

    pub(super) fn read_property(&self, address: NodePropertyAddress) -> u32 {
        self.scratch.read(address)
    }
}
