//! Compose +0x10030 with the same test owner and its AniMesh interface.

use super::{OwnerStageError, OwnerStageServices, Refresh};
use crate::node_stage::owner::adapter::OwnerPoseEvents;
use fparkan_msh::animesh_scene::setter::SceneArithmetic;
use fparkan_x87::{
    control::{
        owner_init::ControlInitImage, physical_refresh::PhysicalRefreshHost,
        pose::physical_impact::PhysicalImpactHost,
    },
    X87Stack,
};

pub(super) const MESH: u32 = 0x0300_0000;
pub(super) const COEFFICIENTS: u32 = 0x7000_0000;

impl<S: OwnerStageServices, W: PhysicalRefreshHost<Error = OwnerStageError>> PhysicalImpactHost
    for Refresh<'_, '_, S, W>
{
    type Error = OwnerStageError;

    fn read_byte(&mut self, owner: &ControlInitImage, address: u32) -> Result<u8, Self::Error> {
        let word = PhysicalImpactHost::read_word(self, owner, address & !3)?;
        Ok((word >> ((address & 3) * 8)) as u8)
    }

    fn read_word(&mut self, owner: &ControlInitImage, address: u32) -> Result<u32, Self::Error> {
        if let Some(offset) = address.checked_sub(COEFFICIENTS) {
            if offset == 4 || offset == 8 {
                return match &self.stage.owner.table.projectile_resistance {
                    Ok(Some(coefficients)) => Ok(coefficients[(offset / 4 - 1) as usize]),
                    Ok(None) => Err(OwnerStageError::Missing {
                        rva: 0x10218,
                        field: "null physical impact coefficient pointer",
                    }),
                    Err(reason) => Err(OwnerStageError::ProfileLoad {
                        rva: 0x10218,
                        reason: reason.clone(),
                    }),
                };
            }
        }
        PhysicalRefreshHost::read_word(self, owner, address)
    }

    fn identity(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<u32, Self::Error> {
        self.sync_in(owner)?;
        if receiver != owner[0x1c / 4] {
            return Err(OwnerStageError::Missing {
                rva: 0x17d60,
                field: "physical impact scene receiver",
            });
        }
        self.stage
            .scene
            .as_ref()
            .map(|scene| *scene.registered_id)
            .ok_or(OwnerStageError::Missing {
                rva: 0x17d60,
                field: "registered scene",
            })
    }

    fn query_sphere(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        scene_id: u32,
        ordinal: u32,
        sphere: &mut [u32; 4],
        filter_rva: u32,
        stack: &mut X87Stack,
        _: &mut u32,
    ) -> Result<(), Self::Error> {
        self.sync_in(owner)?;
        if receiver != MESH || filter_rva != 0x436e0 {
            return Err(OwnerStageError::Missing {
                rva: 0xf3b0,
                field: "physical impact sphere receiver",
            });
        }
        let stage = &mut *self.stage;
        let mut events = OwnerPoseEvents(&mut *stage.services);
        stage
            .owner
            .mesh
            .impact_sphere_f3b0(
                stage.owner.assets,
                stage.arithmetic.sample_scale,
                &mut events,
                scene_id,
                ordinal,
                self.globals,
                sphere,
                &mut SceneArithmetic {
                    stack,
                    mxcsr: stage.arithmetic.mxcsr,
                    cell: stage.arithmetic.cell,
                },
            )
            .map(|_| ())
            .map_err(|source| OwnerStageError::Mesh {
                rva: 0xf3b0,
                source,
            })
    }

    fn apply_delta(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error> {
        self.sync_in(owner)?;
        let result = self
            .stage
            .apply_node_delta(ordinal, delta, accumulate, stack, errno);
        self.sync_out(owner)?;
        result
    }
}
