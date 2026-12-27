//! Stage callbacks connected to the loaded Control owner and its AniMesh pose.

use super::{OwnerDamageState, OwnerStageData, OwnerStageError, OwnerStageRow, StageScene};
use crate::{
    control::{
        node_visibility::{NodeVisibilityContext, VisibilityTotal},
        timeline::owner_mesh::matrix::PoseEvents,
    },
    node_stage::update::{
        EffectOwnerField, NodeCleanupHost, NodeStageHost, StageEffectAccess, StageEffectHost,
        StageEffectServices, StageProviderField,
    },
    MissionControlDeviceTableState, MissionControlNodeProviderRow,
};
use fparkan_msh::{
    animesh_pose::cache::PoseMatrixMesh,
    animesh_scene::{
        bounds::MeshBounds, scene_matrix_2470, setter::SceneArithmetic, SceneMatrixRequest,
        SceneMatrixSlot, SceneMatrixSource, SceneTransform,
    },
    node_property::NodePropertyAddress,
    MshError,
};
use fparkan_x87::{control::detached::queue::DetachedQueue, X87Stack};

mod amount;
#[cfg(test)]
mod refresh;

/// Arithmetic storage shared with pose notifications and effect placement.
pub struct OwnerStageArithmetic<'a> {
    pub cell: &'a mut u32,
    pub mxcsr: &'a mut u32,
    pub sample_scale: u32,
}

/// An address returned by the mesh or scene getter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerStageMatrix {
    Node(u32),
    Scene(SceneMatrixSlot),
}

/// Scene calls and resource bindings supplied by the loaded owner's services.
pub trait OwnerStageServices:
    StageEffectServices<Error = OwnerStageError> + NodeCleanupHost<Error = OwnerStageError>
{
    /// Owner +0x04 slot +0x0c, selector 3. The callback may mutate the table.
    fn node_maximum(
        &mut self,
        table: &mut MissionControlDeviceTableState,
        ordinal: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, OwnerStageError>;

    /// Control owner +0x34, used by the depletion notification.
    fn node_schedule_present(&self) -> bool;

    /// Call owner +0x34 slot +0x08 with selector 0x15 and payload [7, 0].
    fn schedule_node_depletion(
        &mut self,
        table: &mut MissionControlDeviceTableState,
        damage: &mut OwnerDamageState,
        stack: &mut X87Stack,
    ) -> Result<(), OwnerStageError>;

    fn provider_effect_index(
        &mut self,
        row: OwnerStageRow,
        provider: &MissionControlNodeProviderRow,
    ) -> Result<u32, OwnerStageError>;

    fn recalculate_owner_profile(
        &mut self,
        owner: &mut MissionControlDeviceTableState,
        stack: &mut X87Stack,
    ) -> Result<(), OwnerStageError>;

    fn notify_pose(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;

    fn scene_matrix_source(
        &mut self,
        scene: &mut SceneTransform,
        published: Option<SceneMatrixSlot>,
        request: SceneMatrixRequest,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<SceneMatrixSource, MshError>;
}

struct OwnerPoseEvents<'a, S>(&'a mut S);

impl<S: OwnerStageServices> PoseEvents for OwnerPoseEvents<'_, S> {
    fn notify(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.0.notify_pose(mesh, bounds, kind, changed, arithmetic)
    }
}

/// A single update's reborrow of the owner, queues and external interfaces.
pub struct OwnerStage<'a, S> {
    owner: OwnerStageData<'a>,
    damage: &'a mut OwnerDamageState,
    scene: Option<StageScene<'a>>,
    services: &'a mut S,
    arithmetic: OwnerStageArithmetic<'a>,
}

impl<'a, S> OwnerStage<'a, S> {
    pub fn new(
        owner: OwnerStageData<'a>,
        damage: &'a mut OwnerDamageState,
        scene: Option<StageScene<'a>>,
        services: &'a mut S,
        arithmetic: OwnerStageArithmetic<'a>,
    ) -> Self {
        Self {
            owner,
            damage,
            scene,
            services,
            arithmetic,
        }
    }
}

impl<S: OwnerStageServices> NodeVisibilityContext for OwnerStage<'_, S> {
    type Error = OwnerStageError;

    fn first_component_node(
        &mut self,
        _: &mut X87Stack,
        component: u32,
    ) -> Result<u32, Self::Error> {
        Ok(self.owner.first_component(component))
    }

    fn count_component_nodes(
        &mut self,
        _: &mut X87Stack,
        component: u32,
    ) -> Result<u32, Self::Error> {
        Ok(self.owner.count_component(component))
    }

    fn node_property(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        selector: u32,
    ) -> Result<NodePropertyAddress, Self::Error> {
        let mut out = None;
        self.owner
            .node_property(stack, ordinal, selector, &mut out)?;
        out.ok_or(OwnerStageError::Missing {
            rva: 0x51f0,
            field: "node property output",
        })
    }

    fn read_property(&mut self, address: NodePropertyAddress) -> Result<u32, Self::Error> {
        Ok(self.owner.read_property(address))
    }

    fn provider_flags(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        let row = self.owner.resolve_provider(ordinal)?;
        self.owner.read_provider(row, StageProviderField::Flags)
    }

    fn set_provider_flags(&mut self, ordinal: u32, flags: u32) -> Result<(), Self::Error> {
        let row = self.owner.resolve_provider(ordinal)?;
        self.owner
            .write_provider(row, StageProviderField::Flags, flags)
    }

    fn change_node_flags(
        &mut self,
        _: &mut X87Stack,
        ordinal: u32,
        mode: u32,
        mask: u32,
    ) -> Result<(), Self::Error> {
        self.owner.change_flags(ordinal, mode, mask)
    }

    fn provider_row_20(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.owner.row_20(ordinal)
    }

    fn provider_mobility(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.owner.mobility(ordinal)
    }

    fn total(&mut self, field: VisibilityTotal) -> Result<u32, Self::Error> {
        self.owner.load_total(field)
    }

    fn set_total(&mut self, field: VisibilityTotal, bits: u32) -> Result<(), Self::Error> {
        self.owner.set_load_total(field, bits)
    }

    fn recalculate_fca0(&mut self, stack: &mut X87Stack) -> Result<(), Self::Error> {
        self.services
            .recalculate_owner_profile(self.owner.table, stack)
    }
}

impl<S: OwnerStageServices> NodeCleanupHost for OwnerStage<'_, S> {
    type List = S::List;
    type Listener = S::Listener;
    type Interface = S::Interface;
    type Error = OwnerStageError;

    fn scene_listener_list(
        &mut self,
        stack: &mut X87Stack,
    ) -> Result<(Self::List, u32), Self::Error> {
        if self.scene.is_none() {
            return Err(OwnerStageError::Missing {
                rva: 0x11afe,
                field: "owner scene",
            });
        }
        self.services.scene_listener_list(stack)
    }

    fn load_listener(
        &mut self,
        list: Self::List,
        index: u32,
        stack: &mut X87Stack,
    ) -> Result<Self::Listener, Self::Error> {
        self.services.load_listener(list, index, stack)
    }

    fn listener_ordinal(
        &mut self,
        listener: Self::Listener,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        self.services.listener_ordinal(listener, stack)
    }

    fn query_interface(
        &mut self,
        listener: Self::Listener,
        iid: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<Self::Interface>, Self::Error> {
        self.services.query_interface(listener, iid, stack)
    }

    fn release(
        &mut self,
        interface: Self::Interface,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.services.release(interface, stack)
    }
}

impl<S: OwnerStageServices> NodeStageHost for OwnerStage<'_, S> {
    type ProviderRow = OwnerStageRow;

    fn resolve_stage_provider(
        &mut self,
        ordinal: u32,
    ) -> Result<Self::ProviderRow, OwnerStageError> {
        self.owner.bind_provider(ordinal)
    }

    fn read_stage_provider(
        &mut self,
        row: Self::ProviderRow,
        field: StageProviderField,
    ) -> Result<u32, OwnerStageError> {
        let provider = self.owner.borrowed_provider(row)?;
        if field == StageProviderField::EffectIndex {
            self.services.provider_effect_index(row, provider)
        } else {
            self.owner.read_provider(row.index(), field)
        }
    }

    fn write_stage_provider(
        &mut self,
        row: Self::ProviderRow,
        field: StageProviderField,
        value: u32,
    ) -> Result<(), OwnerStageError> {
        self.owner.borrowed_provider(row)?;
        self.owner.write_provider(row.index(), field, value)
    }

    fn motion_queue(&mut self) -> Result<&mut DetachedQueue<0x88>, OwnerStageError> {
        Ok(&mut self.damage.motion)
    }

    fn set_mesh_stage(
        &mut self,
        _: &mut X87Stack,
        ordinal: u32,
        stage: u32,
    ) -> Result<(), OwnerStageError> {
        self.owner.set_mesh_stage(ordinal, stage)
    }
}

impl<S: OwnerStageServices> StageEffectHost for OwnerStage<'_, S> {
    type Services = S;
    type Matrix = OwnerStageMatrix;

    fn stage_effect_access(&mut self) -> StageEffectAccess<'_, S> {
        StageEffectAccess {
            calls: self.services,
            mxcsr: self.arithmetic.mxcsr,
            cell: self.arithmetic.cell,
        }
    }

    fn effect_owner_word(&mut self, field: EffectOwnerField) -> Result<u32, OwnerStageError> {
        Ok(match field {
            EffectOwnerField::Class => {
                self.owner
                    .table
                    .native_control_class
                    .ok_or(OwnerStageError::Missing {
                        rva: 0x1173d,
                        field: "Control class",
                    })?
                    .class_id
            }
            EffectOwnerField::TargetOverride => self.damage.target_override,
            EffectOwnerField::Counter => self.damage.effect_counter,
            EffectOwnerField::DamageMultiplier => self.damage.damage_multiplier,
        })
    }

    fn set_effect_counter(&mut self, counter: u32) -> Result<(), OwnerStageError> {
        self.damage.effect_counter = counter;
        Ok(())
    }

    fn effect_scene_id(&mut self, _: &mut X87Stack) -> Result<u32, OwnerStageError> {
        self.scene
            .as_ref()
            .map(|scene| *scene.registered_id)
            .ok_or(OwnerStageError::Missing {
                rva: 0x17d60,
                field: "registered scene",
            })
    }

    fn effect_node_matrix(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        selector: u32,
    ) -> Result<Self::Matrix, OwnerStageError> {
        let mesh_error = |source| OwnerStageError::Mesh {
            rva: 0x5320,
            source,
        };
        let mut events = OwnerPoseEvents(&mut *self.services);
        let mut matrix = self
            .owner
            .mesh
            .matrix_access(self.owner.assets, self.arithmetic.sample_scale, &mut events)
            .map_err(mesh_error)?;
        let mut arithmetic = SceneArithmetic {
            stack,
            cell: self.arithmetic.cell,
            mxcsr: self.arithmetic.mxcsr,
        };
        matrix
            .node_matrix_address_5320(ordinal, selector, &mut arithmetic)
            .map_err(mesh_error)?
            .map(OwnerStageMatrix::Node)
            .ok_or(OwnerStageError::Missing {
                rva: 0x5320,
                field: "node matrix address",
            })
    }

    fn effect_scene_matrix(
        &mut self,
        stack: &mut X87Stack,
        selector: u32,
    ) -> Result<Self::Matrix, OwnerStageError> {
        let scene = self.scene.as_mut().ok_or(OwnerStageError::Missing {
            rva: 0x2470,
            field: "owner scene",
        })?;
        let mut out = None;
        let services = &mut *self.services;
        let cell = &mut *self.arithmetic.cell;
        scene_matrix_2470(
            scene.transform,
            selector,
            &mut out,
            self.arithmetic.mxcsr,
            stack,
            |scene, published, request, mxcsr, stack| {
                services.scene_matrix_source(
                    scene,
                    published,
                    request,
                    &mut SceneArithmetic { stack, cell, mxcsr },
                )
            },
        )
        .map_err(|source| OwnerStageError::Mesh {
            rva: 0x2470,
            source,
        })?;
        out.map(OwnerStageMatrix::Scene)
            .ok_or(OwnerStageError::Missing {
                rva: 0x2470,
                field: "scene matrix address",
            })
    }

    fn effect_matrix(&mut self, address: Self::Matrix) -> Result<&[u32; 16], OwnerStageError> {
        match address {
            OwnerStageMatrix::Node(address) => self
                .owner
                .mesh
                .read_node_matrix_address_5320(address)
                .ok_or(OwnerStageError::Missing {
                    rva: 0x5320,
                    field: "captured node matrix",
                }),
            OwnerStageMatrix::Scene(slot) => self
                .scene
                .as_ref()
                .map(|scene| scene.transform.matrix(slot))
                .ok_or(OwnerStageError::Missing {
                    rva: 0x2470,
                    field: "captured scene matrix",
                }),
        }
    }

    fn damage_queue(&mut self) -> Result<&mut DetachedQueue<0x48>, OwnerStageError> {
        Ok(&mut self.damage.damage)
    }
}
