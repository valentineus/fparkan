//! The physical refresh and stage publication share the same damage queue.

use super::{OwnerStage, OwnerStageError, OwnerStageServices};
use crate::node_stage::update::StageProviderField;
use fparkan_x87::{
    control::{
        owner_init::ControlInitImage,
        physical_refresh::{update_physical_12ce0, PhysicalOwnerCall, PhysicalRefreshHost},
    },
    X87Stack,
};
use std::num::NonZeroU32;

mod impact;
mod physical_impact;

// Tokens for the live allocations during this call. No scene or row data is copied.
const OWNER: u32 = 0x0100_0000;
const FIRST_QUEUE: u32 = 0x2000_0000;
const PROVIDERS: u32 = 0x6000_0000;
const RECORD_BYTES: u32 = 0x48;
const PROVIDER_BYTES: u32 = 0x2c;

/// Guest identities of the owner's scene, queue and terrain interfaces.
#[derive(Clone, Copy)]
pub(crate) struct RefreshInterfaces {
    pub scene: u32,
    pub queue: u32,
    pub terrain: u32,
}

struct Refresh<'a, 's, S, W> {
    stage: &'a mut OwnerStage<'s, S>,
    world: &'a mut W,
    errno: &'a mut u32,
    queue_base: u32,
    allocation: *const (),
    provider_base: u32,
    provider_allocation: *const (),
    globals: &'a crate::control::globals::ControlGlobals,
}

fn missing(field: &'static str) -> OwnerStageError {
    OwnerStageError::Missing {
        rva: 0x12ce0,
        field,
    }
}

impl<S: OwnerStageServices, W> Refresh<'_, '_, S, W> {
    fn sync_in(&mut self, image: &ControlInitImage) -> Result<(), OwnerStageError> {
        if image[0x55c / 4] != self.provider_base
            || image[0x560 / 4] != self.stage.provider_count()?
        {
            return Err(missing("physical provider allocation"));
        }
        let queue = &mut self.stage.damage.damage;
        if image[0x57c / 4] != self.queue_base || image[0x584 / 4] != queue.capacity() {
            return Err(missing("physical queue allocation"));
        }
        let count = image[0x580 / 4];
        if count != queue.count() {
            queue
                .truncate_active(count)
                .map_err(|_| missing("physical queue count"))?;
        }
        self.stage.owner.table.node_provider_dirty = image[0x598 / 4] as u8 != 0;
        Ok(())
    }

    fn sync_out(&mut self, image: &mut ControlInitImage) -> Result<(), OwnerStageError> {
        let queue = &self.stage.damage.damage;
        let allocation = queue.allocation_identity();
        if allocation != self.allocation {
            self.allocation = allocation;
            self.queue_base = self
                .queue_base
                .checked_add(0x1000_0000)
                .filter(|base| *base < PROVIDERS)
                .ok_or_else(|| missing("physical queue address space"))?;
        }
        let provider_allocation = self.stage.provider_allocation()?;
        if provider_allocation != self.provider_allocation {
            self.provider_allocation = provider_allocation;
            self.provider_base = self
                .provider_base
                .checked_add(0x1000_0000)
                .ok_or_else(|| missing("physical provider address space"))?;
        }
        image[0x55c / 4] = self.provider_base;
        image[0x560 / 4] = self.stage.provider_count()?;
        image[0x57c / 4] = self.queue_base;
        image[0x580 / 4] = queue.count();
        image[0x584 / 4] = queue.capacity();
        image[0x598 / 4] = u32::from(self.stage.owner.table.node_provider_dirty);
        Ok(())
    }

    fn queue_word(&self, address: u32) -> Option<(u32, usize)> {
        let offset = address.checked_sub(self.queue_base)?;
        let bytes = u64::from(self.stage.damage.damage.capacity()) * u64::from(RECORD_BYTES);
        (offset & 3 == 0 && u64::from(offset) < bytes)
            .then_some((offset / RECORD_BYTES, (offset % RECORD_BYTES) as usize))
    }

    fn provider_word(&self, address: u32) -> Option<(usize, StageProviderField)> {
        let offset = address.checked_sub(self.provider_base)?;
        let field = match offset % PROVIDER_BYTES {
            4 => StageProviderField::Parent,
            8 => StageProviderField::Amount,
            0x28 => StageProviderField::Flags,
            _ => return None,
        };
        let index = offset / PROVIDER_BYTES;
        (index < self.stage.provider_count().ok()?).then_some((index as usize, field))
    }
}

impl<S: OwnerStageServices, W: PhysicalRefreshHost<Error = OwnerStageError>> PhysicalRefreshHost
    for Refresh<'_, '_, S, W>
{
    type Error = OwnerStageError;

    fn read_word(&mut self, image: &ControlInitImage, address: u32) -> Result<u32, Self::Error> {
        self.sync_in(image)?;
        if let Some((index, offset)) = self.queue_word(address) {
            let row = self
                .stage
                .damage
                .damage
                .active_row(index)
                .ok_or_else(|| missing("physical queue row"))?;
            return Ok(u32::from_le_bytes(
                row[offset..offset + 4].try_into().unwrap(),
            ));
        }
        if let Some((index, field)) = self.provider_word(address) {
            return self.stage.owner.read_provider(index, field);
        }
        self.world.read_word(image, address)
    }

    fn write_word(
        &mut self,
        image: &mut ControlInitImage,
        address: u32,
        value: u32,
    ) -> Result<(), Self::Error> {
        self.sync_in(image)?;
        if let Some((index, offset)) = self.queue_word(address) {
            let row = self
                .stage
                .damage
                .damage
                .active_row_mut(index)
                .ok_or_else(|| missing("physical queue row"))?;
            row[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            return Ok(());
        }
        let result = self.world.write_word(image, address, value);
        self.sync_in(image)?;
        result
    }

    fn collect(
        &mut self,
        image: &mut ControlInitImage,
        terrain: u32,
        sphere: &mut [u32; 4],
        mask: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<(u32, u32), Self::Error> {
        self.sync_in(image)?;
        let result = self.world.collect(image, terrain, sphere, mask, stack);
        self.sync_in(image)?;
        result
    }

    fn find(
        &mut self,
        image: &mut ControlInitImage,
        queue: u32,
        key: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        self.sync_in(image)?;
        let result = self.world.find(image, queue, key, stack);
        self.sync_in(image)?;
        result
    }

    fn identity(
        &mut self,
        image: &mut ControlInitImage,
        receiver: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        self.sync_in(image)?;
        let result = self.world.identity(image, receiver, stack);
        self.sync_in(image)?;
        result
    }

    fn query_action(
        &mut self,
        image: &mut ControlInitImage,
        object: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<u32>, Self::Error> {
        self.sync_in(image)?;
        let result = self.world.query_action(image, object, stack);
        self.sync_in(image)?;
        result
    }

    fn apply_action(
        &mut self,
        image: &mut ControlInitImage,
        object: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.sync_in(image)?;
        let result = self.world.apply_action(image, object, record, stack);
        self.sync_in(image)?;
        result
    }

    fn owner_call(
        &mut self,
        image: &mut ControlInitImage,
        call: PhysicalOwnerCall,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.sync_in(image)?;
        let result = match call {
            PhysicalOwnerCall::ApplyDelta { ordinal, delta } => self
                .stage
                .apply_node_delta(ordinal, delta, 0, stack, self.errno),
            PhysicalOwnerCall::ApplyRecord { ordinal, record } => {
                let mut errno = *self.errno;
                let result =
                    fparkan_x87::control::pose::physical_impact::apply_physical_impact_10030(
                        image,
                        NonZeroU32::new(OWNER).unwrap(),
                        ordinal,
                        record,
                        self,
                        stack,
                        &mut errno,
                    );
                *self.errno = errno;
                result
            }
            // +0x13131 pushes 1 before the root ordinal and calls +0x11130.
            PhysicalOwnerCall::Cascade { ordinal } => {
                self.stage.cascade_physical(ordinal, 1, stack, self.errno)
            }
        };
        self.sync_out(image)?;
        result
    }

    fn update_provider(
        &mut self,
        image: &mut ControlInitImage,
        ordinal: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.sync_in(image)?;
        // LoadControlSystem selects +0x7330 for owner class 9 and +0x31490
        // for every other class. The corresponding +0x64 slots are +0xbcd0
        // (RET 8) and +0x102a0. The nested device factory tag is unrelated.
        let result = match self.stage.owner.table.native_control_class {
            Some(class) if class.class_id == 9 => Ok(()),
            Some(class) => impact::detach(
                self.stage,
                self.globals,
                class.class_id,
                self.provider_base,
                image[0x560 / 4],
                self.queue_base,
                ordinal,
                record,
                stack,
            ),
            None => Err(OwnerStageError::Missing {
                rva: 0x12fe2,
                field: "Control owner constructor class",
            }),
        };
        // +0x102a0 writes the shared motion queue, provider flags and mesh
        // directly. Refresh the image's damage/provider headers on return.
        self.sync_out(image)?;
        result
    }

    fn allocate(
        &mut self,
        _: &ControlInitImage,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        // A valid live queue has count <= capacity. This pass only removes rows.
        Err(missing("physical queue growth"))
    }

    fn release(
        &mut self,
        _: &ControlInitImage,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        Err(missing("physical queue release"))
    }
}

impl<S: OwnerStageServices> OwnerStage<'_, S> {
    fn provider_allocation(&self) -> Result<*const (), OwnerStageError> {
        match &self.owner.table.node_provider_status {
            crate::MissionControlNodeProviderTableStatus::Available(rows) => {
                Ok(rows.as_ptr().cast())
            }
            crate::MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                Err(OwnerStageError::ProviderTable {
                    rva: 0x12ce0,
                    reason: reason.clone(),
                })
            }
        }
    }

    fn provider_count(&self) -> Result<u32, OwnerStageError> {
        match &self.owner.table.node_provider_status {
            crate::MissionControlNodeProviderTableStatus::Available(rows) => {
                u32::try_from(rows.len()).map_err(|_| missing("physical provider count"))
            }
            crate::MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                Err(OwnerStageError::ProviderTable {
                    rva: 0x12ce0,
                    reason: reason.clone(),
                })
            }
        }
    }

    /// Control.dll +0x12ce0 on the queue populated by +0x11220.
    ///
    /// Unresolved record, cascade and virtual-slot calls return their native boundary.
    pub(crate) fn refresh_physical(
        &mut self,
        interfaces: RefreshInterfaces,
        globals: &crate::control::globals::ControlGlobals,
        world: &mut impl PhysicalRefreshHost<Error = OwnerStageError>,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), OwnerStageError> {
        let queue = &self.damage.damage;
        drop(
            queue
                .active_rows()
                .map_err(|_| missing("initialized physical queue"))?,
        );
        let queue_base = if queue.capacity() == 0 {
            0
        } else {
            FIRST_QUEUE
        };
        let allocation = queue.allocation_identity();
        let provider_allocation = self.provider_allocation()?;
        let mut image = [0; std::mem::size_of::<ControlInitImage>() / 4];
        image[0x1c / 4] = interfaces.scene;
        image[0x28 / 4] = physical_impact::MESH;
        image[0x40 / 4] = interfaces.queue;
        image[0x44 / 4] = interfaces.terrain;
        image[0x55c / 4] = PROVIDERS;
        image[0x560 / 4] = self.provider_count()?;
        image[0x57c / 4] = queue_base;
        image[0x580 / 4] = queue.count();
        image[0x584 / 4] = queue.capacity();
        image[0x598 / 4] = u32::from(self.owner.table.node_provider_dirty);
        // A known null skips +0x10218. An unavailable projection retains a
        // token and reports its error only when the native code reads it.
        image[0x5b4 / 4] = if matches!(&self.owner.table.projectile_resistance, Ok(None)) {
            0
        } else {
            physical_impact::COEFFICIENTS
        };
        let mut refresh = Refresh {
            stage: self,
            world,
            errno,
            queue_base,
            allocation,
            provider_base: PROVIDERS,
            provider_allocation,
            globals,
        };
        let result = update_physical_12ce0(
            &mut image,
            NonZeroU32::new(OWNER).unwrap(),
            &mut refresh,
            stack,
        );
        refresh.sync_in(&image)?;
        result
    }
}

#[cfg(test)]
mod tests;
