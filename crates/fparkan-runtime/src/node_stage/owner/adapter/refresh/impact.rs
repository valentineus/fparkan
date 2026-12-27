//! Test composition of the physical refresh and the detached-part receiver.

use super::{OwnerStage, OwnerStageError, RECORD_BYTES};
use crate::{
    control::globals::ControlGlobals,
    node_stage::{
        owner::{OwnerDamageState, OwnerStageData, OwnerStageServices, StageScene},
        update::{StageProviderField, StageUpdateError},
    },
};
use fparkan_msh::animesh_scene::setter::SceneArithmetic;
use fparkan_x87::{
    control::detached::{
        impact::{detach_102a0, ImpactError, ImpactHost},
        impulse::DetachedArithmetic,
        queue::DetachedQueue,
    },
    X87Stack,
};

use super::super::OwnerPoseEvents;

const BOUNDS: u32 = 0x0200_0000;
const MESH: u32 = 0x0300_0000;

struct Receiver<'a, 's, S> {
    owner: &'a mut OwnerStageData<'s>,
    damage: &'a mut OwnerDamageState,
    scene: Option<&'a mut StageScene<'s>>,
    services: &'a mut S,
    globals: &'a ControlGlobals,
    class: u32,
    provider_base: u32,
    provider_count: u32,
    queue_base: u32,
    sample_scale: u32,
}

fn missing(rva: u32, field: &'static str) -> OwnerStageError {
    OwnerStageError::Missing { rva, field }
}

impl<S: OwnerStageServices> Receiver<'_, '_, S> {
    fn provider_address(&self, address: u32) -> Result<(usize, u32), OwnerStageError> {
        let offset = address
            .checked_sub(self.provider_base)
            .ok_or_else(|| missing(0x102a0, "detached provider address"))?;
        let index = offset / 0x2c;
        if index >= self.provider_count {
            return Err(OwnerStageError::ProviderAddress {
                rva: 0x102a0,
                ordinal: index,
            });
        }
        Ok((index as usize, offset % 0x2c))
    }
}

impl<S: OwnerStageServices> ImpactHost for Receiver<'_, '_, S> {
    type Error = OwnerStageError;

    fn enabled(&mut self) -> u8 {
        self.globals.detached_settings().0
    }

    fn owner_class(&mut self) -> u32 {
        self.class
    }

    fn clock(&mut self) -> Result<u32, Self::Error> {
        self.owner
            .body_clock
            .map(|clock| clock.now)
            .ok_or_else(|| missing(0x105fa, "physical owner clock"))
    }

    fn duration(&mut self) -> u32 {
        self.globals.detached_settings().1
    }

    fn provider_base(&mut self) -> u32 {
        self.provider_base
    }

    fn provider_count(&mut self) -> u32 {
        self.provider_count
    }

    fn provider_read(&mut self, address: u32) -> Result<u32, Self::Error> {
        let (row, offset) = self.provider_address(address)?;
        match offset {
            4 => self.owner.read_provider(row, StageProviderField::Parent),
            0x20 => self.owner.row_20(row as u32),
            0x28 => self.owner.read_provider(row, StageProviderField::Flags),
            _ => Err(missing(0x102a0, "detached provider word")),
        }
    }

    fn provider_write(&mut self, address: u32, value: u32) -> Result<(), Self::Error> {
        let (row, offset) = self.provider_address(address)?;
        if offset != 0x28 {
            return Err(missing(0x102a0, "detached provider destination"));
        }
        self.owner
            .write_provider(row, StageProviderField::Flags, value)
    }

    fn scene(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, Self::Error> {
        self.scene
            .as_ref()
            .map(|scene| *scene.registered_id)
            .ok_or_else(|| missing(0x17d60, "registered scene"))
    }

    fn bounds_receiver(&mut self) -> u32 {
        BOUNDS
    }

    fn bounds(
        &mut self,
        receiver: u32,
        scene: u32,
        ordinal: u32,
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<[u32; 24], Self::Error> {
        if receiver != BOUNDS {
            return Err(missing(0x1079b, "owner bounds receiver"));
        }
        let mut corners = [[0; 3]; 8];
        let mut events = OwnerPoseEvents(&mut *self.services);
        self.owner
            .mesh
            .impact_corners_f760(
                self.owner.assets,
                self.sample_scale,
                &mut events,
                scene,
                ordinal,
                self.globals,
                &mut corners,
                &mut SceneArithmetic {
                    stack: fp.stack,
                    cell: fp.length_cell,
                    mxcsr: fp.mxcsr,
                },
            )
            .map_err(|source| OwnerStageError::Mesh {
                rva: 0xf760,
                source,
            })?;
        Ok(std::array::from_fn(|i| corners[i / 3][i % 3]))
    }

    fn mesh(&mut self) -> u32 {
        MESH
    }

    fn node_pose(
        &mut self,
        mesh: u32,
        ordinal: u32,
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<[u32; 16], Self::Error> {
        if mesh != MESH {
            return Err(missing(0x107f1, "owner mesh receiver"));
        }
        let map = |source| OwnerStageError::Mesh {
            rva: 0x5320,
            source,
        };
        let mut events = OwnerPoseEvents(&mut *self.services);
        let mut access = self
            .owner
            .mesh
            .matrix_access(self.owner.assets, self.sample_scale, &mut events)
            .map_err(map)?;
        access
            .node_matrix_5320(
                ordinal,
                2,
                &mut SceneArithmetic {
                    stack: fp.stack,
                    cell: fp.length_cell,
                    mxcsr: fp.mxcsr,
                },
            )
            .map_err(map)?
            .ok_or_else(|| missing(0x5320, "detached node matrix"))
    }

    fn damage_word(&mut self, damage: u32, offset: u32) -> Result<u32, Self::Error> {
        let address = damage
            .checked_add(offset)
            .and_then(|address| address.checked_sub(self.queue_base))
            .ok_or_else(|| missing(0x102a0, "damage record address"))?;
        let index = address / RECORD_BYTES;
        let byte = (address % RECORD_BYTES) as usize;
        let row = self
            .damage
            .damage
            .active_row(index)
            .filter(|_| byte <= RECORD_BYTES as usize - 4 && byte % 4 == 0)
            .ok_or_else(|| missing(0x102a0, "damage record word"))?;
        Ok(u32::from_le_bytes(row[byte..byte + 4].try_into().unwrap()))
    }

    fn damage_kind(&mut self, damage: u32) -> Result<u32, Self::Error> {
        let descriptor = self.damage_word(damage, 0)?;
        self.services.descriptor_word(descriptor, 0)
    }

    fn motion_queue(&mut self) -> &mut DetachedQueue<0x88> {
        &mut self.damage.motion
    }

    fn change_flags(
        &mut self,
        mesh: u32,
        ordinal: u32,
        mode: u32,
        mask: u32,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        if mesh != MESH {
            return Err(missing(0x5500, "owner mesh receiver"));
        }
        self.owner.change_flags(ordinal, mode, mask)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn detach<S: OwnerStageServices>(
    stage: &mut OwnerStage<'_, S>,
    globals: &ControlGlobals,
    class: u32,
    provider_base: u32,
    provider_count: u32,
    queue_base: u32,
    ordinal: u32,
    record: u32,
    stack: &mut X87Stack,
) -> Result<(), OwnerStageError> {
    let OwnerStage {
        owner,
        damage,
        scene,
        services,
        arithmetic,
    } = stage;
    let mut receiver = Receiver {
        owner,
        damage,
        scene: scene.as_mut(),
        services: &mut **services,
        globals,
        class,
        provider_base,
        provider_count,
        queue_base,
        sample_scale: arithmetic.sample_scale,
    };
    let mut fp = DetachedArithmetic {
        stack,
        mxcsr: arithmetic.mxcsr,
        length_cell: arithmetic.cell,
    };
    detach_102a0(&mut receiver, ordinal, record, &mut fp)
        .map(|_| ())
        .map_err(|error| match error {
            ImpactError::Host(error) => error,
            ImpactError::Queue(error) => {
                OwnerStageError::StageUpdate(Box::new(StageUpdateError::Queue(error)))
            }
        })
}
