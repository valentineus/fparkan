use super::{AuxiliaryTargetFields, TargetDeviceState, TurretTargetFields};
use crate::control::device_mode::{
    loaded::loaded_device_table_mut,
    turret::children::{child_axis_point_28130, TurretChildrenError},
    DeviceModeFields,
};
use crate::control::timeline::OwnerTimeline;
use crate::{
    ControlResourceAccessError, EffectiveControlDevice, Engine, MissionControlDeviceTableState,
    MissionControlDeviceTableStatus, ObjectHandle,
};
use fparkan_x87::control::timeline::target_publication::{
    publish_owner_2cb00, send_target_2edf0, AuxiliaryTargetView, ChildAxis, CptColumn,
    PublicationView, SecondaryTargetView, TargetPairSource, TargetPublicationError,
    TargetPublicationHost, TargetSetterView, TurretTargetHost,
};
use fparkan_x87::X87Stack;
use std::convert::Infallible;

#[derive(Debug, Eq, PartialEq)]
pub enum LoadedTargetError {
    Access(ControlResourceAccessError),
    MissingControlOwner,
    MissingTurret,
    MissingSecondary,
    MissingAuxiliary {
        index: u32,
    },
    MissingAxis {
        axis: ChildAxis,
        column: CptColumn,
    },
    MissingDevice {
        physical: u32,
    },
    UnboundTurret {
        physical: u32,
    },
    MissingCoefficients {
        physical: u32,
    },
    MissingBindingSource {
        physical: u32,
        axis: ChildAxis,
        column: CptColumn,
    },
    Children(TurretChildrenError<Infallible>),
}

impl From<TargetPublicationError<Self>> for LoadedTargetError {
    fn from(error: TargetPublicationError<Self>) -> Self {
        match error {
            TargetPublicationError::Host(error) => error,
            TargetPublicationError::MissingOwner => Self::MissingControlOwner,
            TargetPublicationError::MissingTurret => Self::MissingTurret,
            TargetPublicationError::MissingSecondary => Self::MissingSecondary,
            TargetPublicationError::MissingAuxiliary { index } => Self::MissingAuxiliary { index },
            TargetPublicationError::MissingAxis { axis, column } => {
                Self::MissingAxis { axis, column }
            }
        }
    }
}

/// Send Control.dll RVA 0x2edf0 to the current live generation of `owner`.
/// The virtual return is the secondary device's physical ordinal, if present.
pub fn send_loaded_target(
    engine: &mut Engine,
    owner: ObjectHandle,
    physical_row: u32,
    pair: [u32; 2],
    stack: &mut X87Stack,
) -> Result<Option<u32>, LoadedTargetError> {
    let table = loaded_device_table_mut(engine, owner).map_err(LoadedTargetError::Access)?;
    send_table_target(table, physical_row, pair, stack)
}

pub(in crate::control) fn send_table_target(
    table: &mut MissionControlDeviceTableState,
    physical_row: u32,
    pair: [u32; 2],
    stack: &mut X87Stack,
) -> Result<Option<u32>, LoadedTargetError> {
    let devices = match &mut table.status {
        MissionControlDeviceTableStatus::Available(devices) => devices,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(LoadedTargetError::Access(
                ControlResourceAccessError::TableUnavailable(reason.clone()),
            ));
        }
    };
    let mut host = TableTargetHost {
        devices,
        owner: table.handle,
        timeline: &table.timeline,
    };
    send_target_2edf0(
        &mut host,
        table.handle,
        physical_row,
        pair[0],
        pair[1],
        stack,
    )
    .map_err(LoadedTargetError::from)
}

struct TableTargetHost<'a> {
    devices: &'a mut [EffectiveControlDevice],
    owner: ObjectHandle,
    timeline: &'a OwnerTimeline,
}

impl TableTargetHost<'_> {
    fn device(&self, physical: u32) -> Result<&EffectiveControlDevice, LoadedTargetError> {
        self.devices
            .get(physical as usize)
            .ok_or(LoadedTargetError::MissingDevice { physical })
    }

    fn turret_fields(&self, physical: u32) -> Result<&TurretTargetFields, LoadedTargetError> {
        match self.device(physical)?.target.as_ref() {
            Some(TargetDeviceState::Turret(fields)) => Ok(fields),
            _ => Err(LoadedTargetError::MissingTurret),
        }
    }
}

impl TurretTargetHost for TableTargetHost<'_> {
    type Error = LoadedTargetError;
    type Turret = u32;
    type Auxiliary = u32;
    type SelectorReturn = ();

    fn publication_view(&mut self, turret: u32) -> Option<PublicationView<'_>> {
        let device = self.devices.get_mut(turret as usize)?;
        let TargetDeviceState::Turret(fields) = device.target.as_mut()? else {
            return None;
        };
        let [current_id, current_node] = &fields.current;
        let [published_id, published_node] = &mut fields.published;
        Some(PublicationView {
            mode: device.native_word_50_bits.as_ref()?,
            current: [current_id, current_node],
            published: [published_id, published_node],
        })
    }

    fn auxiliary_count(&mut self, turret: u32) -> Result<u32, Self::Error> {
        let fields = self.turret_fields(turret)?;
        fields
            .children
            .as_deref()
            .map(|children| children.primary().len() as u32)
            .ok_or(LoadedTargetError::UnboundTurret { physical: turret })
    }

    fn auxiliary_at(&mut self, turret: u32, index: u32) -> Result<Option<u32>, Self::Error> {
        let fields = self.turret_fields(turret)?;
        let children = fields
            .children
            .as_deref()
            .ok_or(LoadedTargetError::UnboundTurret { physical: turret })?;
        Ok(children.primary().get(index as usize).copied().flatten())
    }

    fn auxiliary_view(&mut self, child: u32) -> Option<AuxiliaryTargetView<'_>> {
        let device = self.devices.get_mut(child as usize)?;
        let TargetDeviceState::Auxiliary(AuxiliaryTargetFields { pair, cpt_a, cpt_b }) =
            device.target.as_mut()?
        else {
            return None;
        };
        let DeviceModeFields::Weapon(mode) = device.device_mode_fields.as_mut()? else {
            return None;
        };
        let [id, node] = pair;
        Some(AuxiliaryTargetView {
            target: [id, node],
            cpt_a,
            cpt_b,
            state: &mut mode.activation_state,
            selector_sample: &mut mode.prime_value_bits,
            indicator: &mut mode.step_word,
        })
    }

    fn selector_9(&mut self, child: u32, stack: &mut X87Stack) -> Result<(), Self::Error> {
        let device = self.device(child)?;
        if !matches!(device.factory_tag, 2 | 30) {
            return Err(LoadedTargetError::Access(
                ControlResourceAccessError::UnsupportedFactoryTag {
                    factory_tag: device.factory_tag,
                },
            ));
        }
        let coefficients = device
            .coefficient_bits
            .as_ref()
            .ok_or(LoadedTargetError::MissingCoefficients { physical: child })?;
        fparkan_x87::control::resource_value_on_stack(
            stack,
            device.key,
            9,
            coefficients,
            0,
            |_, _, _, _| unreachable!("selector 9 does not invoke a resource provider"),
        );
        Ok(())
    }

    fn axis_cpt(
        &mut self,
        turret: u32,
        axis: ChildAxis,
        column: CptColumn,
    ) -> Result<Option<u32>, Self::Error> {
        let turret_device = self.device(turret)?;
        child_axis_point_28130(self.timeline, &turret_device.timeline_tracks, axis, column)
            .map(Some)
            .map_err(|_| LoadedTargetError::MissingBindingSource {
                physical: turret,
                axis,
                column,
            })
    }
}

impl TargetPublicationHost for TableTargetHost<'_> {
    type Outer = ObjectHandle;
    type Owner = ObjectHandle;
    type Secondary = u32;
    type Source = Infallible;
    type OwnerReturn = Option<u32>;

    fn inner_owner(&mut self, outer: ObjectHandle) -> Result<Option<ObjectHandle>, Self::Error> {
        Ok((outer == self.owner).then_some(self.owner))
    }

    fn send_owner_40(
        &mut self,
        owner: ObjectHandle,
        pair: &mut [u32; 2],
        stack: &mut X87Stack,
    ) -> Result<Option<u32>, Self::Error> {
        publish_owner_2cb00(self, owner, TargetPairSource::Fixed(*pair), stack).map_err(Into::into)
    }

    fn turret(&mut self, owner: ObjectHandle) -> Result<Option<u32>, Self::Error> {
        if owner != self.owner {
            return Err(LoadedTargetError::MissingControlOwner);
        }
        Ok(self.timeline.physical_turret_5c8())
    }

    fn secondary(&mut self, owner: ObjectHandle) -> Result<Option<u32>, Self::Error> {
        if owner != self.owner {
            return Err(LoadedTargetError::MissingControlOwner);
        }
        Ok(self.timeline.physical_secondary_5d8())
    }

    fn setter_view(&mut self, turret: u32) -> Option<TargetSetterView<'_>> {
        let device = self.devices.get_mut(turret as usize)?;
        let TargetDeviceState::Turret(target) = device.target.as_mut()? else {
            return None;
        };
        let DeviceModeFields::Turret(mode) = device.device_mode_fields.as_mut()? else {
            return None;
        };
        let [id, node] = &mut target.current;
        Some(TargetSetterView {
            flags: &mut mode.flags,
            ready: &mut device.timeline_schedule.ready,
            aim: &mut mode.aim,
            current: [id, node],
        })
    }

    fn secondary_view(&mut self, secondary: u32) -> Option<SecondaryTargetView<'_>> {
        let device = self.devices.get_mut(secondary as usize)?;
        let TargetDeviceState::Secondary { pair: [id, node] } = device.target.as_mut()? else {
            return None;
        };
        Some(SecondaryTargetView { target: [id, node] })
    }

    fn source_word(&mut self, source: Infallible, _: usize) -> Result<u32, Self::Error> {
        match source {}
    }
}
