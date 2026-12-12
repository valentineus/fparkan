//! Control device flags and control mode shown at the base of the cockpit dial.

use crate::{
    control, Engine, MissionControlDeviceTableStatus, RemoteWarbotControl, StartingCockpit,
};

/// iron3d.dll RVA 0x77260. Slot +0x14 returns the complete state word.
pub(super) fn repair_indicator(
    find: impl FnOnce(u32, u32) -> u32,
    read: impl FnOnce(u32) -> u32,
) -> bool {
    let index = find(0, 15);
    if index == u32::MAX {
        return false;
    }
    read(index) == 0x20
}

/// iron3d.dll RVA 0x77290. Index zero is valid for this lookup.
pub(super) fn camouflage_indicator(
    find: impl FnOnce(u32, u32) -> u32,
    read: impl FnOnce(u32) -> u32,
) -> bool {
    let index = find(0, 10);
    if index == u32::MAX {
        return false;
    }
    read(index) == 0x1000
}

/// The live device flags and control mode of an active cockpit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CockpitIndicators {
    pub self_repair: bool,
    pub camouflage: bool,
    pub onsite: bool,
    pub control: RemoteWarbotControl,
}

/// Reads the occupied cockpit instead of the hero left at a remote console.
pub fn cockpit_indicators(engine: &Engine, cockpit: StartingCockpit) -> Option<CockpitIndicators> {
    let mission = engine.loaded.as_ref()?;
    let (onsite, control) = match mission.boarding {
        Some(board) if board.cockpit.handle == cockpit.handle => {
            (!board.remote, board.control_mode)
        }
        None if mission.local_hero == Some(cockpit.handle) => (true, RemoteWarbotControl::Manual),
        _ => return None,
    };
    let devices = mission
        .control_device_tables
        .iter()
        .find(|table| table.handle == cockpit.handle)
        .and_then(|table| match &table.status {
            MissionControlDeviceTableStatus::Available(devices) => Some(devices.as_slice()),
            _ => None,
        })
        .unwrap_or_default();
    let find = |start, tag| control::search_devices(devices, start, tag);
    let read = |index| {
        control::device_state(index, |index, selector| {
            debug_assert_eq!(selector, 0x600);
            control::read_device_state(devices, index)
        })
    };
    let self_repair = repair_indicator(find, read);
    let camouflage = camouflage_indicator(find, read);
    Some(CockpitIndicators {
        self_repair,
        camouflage,
        onsite,
        control,
    })
}
