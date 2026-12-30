//! Mobile Control device budgets and weapon charge snapshots.

use crate::{
    check_control_range_probe, checked_control_float, checked_control_ratio, checked_control_sum,
    control_budget_device, control_device_budget_active_provider_value,
    control_device_budget_coefficient, control_device_budget_descriptor_float,
    control_device_budget_provider_gate, control_device_budget_state, ControlResourceAccessError,
    EffectiveControlDevice, MissionAssets, MissionControlDeviceTableState,
    MissionControlDeviceTableStatus, TransformState,
};
use fparkan_assets::{ControlDriveStates, PreparedControlDrive};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct Charge {
    pub(super) capacity: f32,
    pub(super) cost: f32,
    pub(super) amount: f32,
}

impl Charge {
    pub(super) fn can_start(&self) -> bool {
        self.capacity <= 0.0 || self.cost <= self.amount
    }

    pub(super) fn finish_shot(&mut self) {
        if self.capacity > 0.0 && self.cost <= self.amount {
            self.amount -= self.cost;
        }
    }
}

/// Mobile budget steps, omitted motion inputs and energy waits, by original ID.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MobileBudgetReport {
    pub ticks: BTreeMap<u32, u64>,
    pub stubs: BTreeMap<(u32, String), u64>,
    pub weapon_waits: BTreeMap<u32, u64>,
}

impl MobileBudgetReport {
    pub(super) fn stub(&mut self, object: u32, reason: String) {
        let count = self.stubs.entry((object, reason.clone())).or_default();
        *count += 1;
        if *count == 1 {
            eprintln!("control_mobile_budget_stub object={object} reason={reason}");
        }
    }
}

// Control.dll RVA 0x29a40. The deficit is stored as binary32, while
// the interval product and subtraction remain on x87 until the caller stores.
fn charge_rate(
    amount: f32,
    capacity: f32,
    dt: f32,
    upkeep: f32,
    active: bool,
) -> Result<fparkan_x87::X87Stack, ControlResourceAccessError> {
    checked_control_float(2, "weapon charge", amount)?;
    checked_control_float(2, "weapon capacity", capacity)?;
    if active {
        checked_control_float(2, "weapon interval", dt)?;
        checked_control_float(2, "weapon upkeep", upkeep)?;
    }
    let mut stack = fparkan_x87::X87Stack::EMPTY;
    stack.fld_m32(capacity.to_bits());
    stack.fsubr_m32(amount.to_bits());
    let deficit = stack.fstp_m32();
    if active {
        stack.fld_m32(dt.to_bits());
        stack.fmul_m32(upkeep.to_bits());
        stack.fsubr_m32(deficit);
    } else {
        stack.fld_m32(deficit);
    }
    Ok(stack)
}

// Control.dll RVA 0x2d381 stores the rate with FST, then compares ST(0).
fn store_charge_rate(
    mut stack: fparkan_x87::X87Stack,
) -> Result<(f32, bool), ControlResourceAccessError> {
    let range_probe = fparkan_x87::fst64(stack.st[0]);
    let stored = stack.fst_m32();
    let positive = stack.fcomp_m32(0) & 0x4100 == 0;
    if stored & 0x7fff_ffff != 0 || !range_probe.is_finite() {
        check_control_range_probe(Some(2), "weapon charge and upkeep", range_probe)?;
    }
    let rate = checked_control_float(2, "weapon charge and upkeep", f32::from_bits(stored))?;
    Ok((rate, positive))
}

// Control.dll RVA 0x29a90. The two local stores precede the charge update.
fn charge_update(
    amount: f32,
    capacity: f32,
    dt: f32,
    upkeep: f32,
    active: bool,
    allocation: f32,
) -> Result<(f32, Option<f32>), ControlResourceAccessError> {
    checked_control_float(2, "weapon allocation", allocation)?;
    let mut stack = charge_rate(amount, capacity, dt, upkeep, active)?;
    stack.fmul_m32(allocation.to_bits());
    stack.fchs();
    let mut received = stack.fstp_m32();
    if active {
        stack.fld_m32(dt.to_bits());
        stack.fmul_m32(upkeep.to_bits());
        stack.fsubr_m32(received);
        received = stack.fstp_m32();
    }
    if capacity <= 0.0 {
        return Ok((amount, None));
    }
    let amount = checked_control_sum(2, "weapon updated charge", f32::from_bits(received), amount)?;
    Ok((
        amount,
        Some(checked_control_ratio(
            "weapon charge ratio",
            amount,
            capacity,
        )?),
    ))
}

fn weapon_amount(device: &EffectiveControlDevice) -> Result<f32, ControlResourceAccessError> {
    let bits = device
        .weapon_charge_bits
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: 2,
            field: "weapon charge +0x120",
        })?;
    checked_control_float(2, "weapon charge", f32::from_bits(bits))
}

pub(super) fn weapon_rate(
    table: &MissionControlDeviceTableState,
    device: &EffectiveControlDevice,
    dt: f32,
) -> Result<(f32, bool), ControlResourceAccessError> {
    let capacity = control_device_budget_coefficient(device, 1)?;
    let amount = weapon_amount(device)?;
    let active = control_device_budget_active_provider_value(table, device)?.is_some();
    let upkeep = if active {
        control_device_budget_descriptor_float(device, 8, "weapon upkeep")?
    } else {
        0.0
    };
    store_charge_rate(charge_rate(amount, capacity, dt, upkeep, active)?)
}

pub(super) fn weapon_update(
    table: &mut MissionControlDeviceTableState,
    index: usize,
    dt: f32,
    allocation: f32,
) -> Result<(), ControlResourceAccessError> {
    let device = control_budget_device(table, index)?;
    let capacity = control_device_budget_coefficient(device, 1)?;
    let amount = weapon_amount(device)?;
    let active = control_device_budget_active_provider_value(table, device)?.is_some();
    let upkeep = if active {
        control_device_budget_descriptor_float(device, 8, "weapon upkeep")?
    } else {
        0.0
    };
    let (amount, ratio) = charge_update(amount, capacity, dt, upkeep, active, allocation)?;
    let MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        unreachable!("checked table")
    };
    devices[index].weapon_charge_bits = Some(amount.to_bits());
    if let Some(ratio) = ratio {
        devices[index].multiplier_bits = Some(ratio.to_bits());
    }
    Ok(())
}

pub(super) fn unmodeled_motion_rate() -> f32 {
    // shortcut: omit demand where the live CTL state has not been recovered.
    0.0
}

#[derive(Default)]
pub(super) struct DriveStateSelection {
    current: usize,
    destination: Option<usize>,
}

impl DriveStateSelection {
    fn advance(&mut self, states: &ControlDriveStates, velocity: [f32; 6]) -> Option<f32> {
        if let Some(destination) = states.destination(self.current, velocity) {
            self.destination = Some(destination);
        }
        if let Some(destination) = self.destination {
            let next = states.next_state(self.current, destination);
            self.destination = next
                .filter(|&next| next != destination)
                .map(|_| destination);
            if let Some(next) = next {
                self.current = next;
            }
        }
        states.factor(self.current)
    }
}

#[derive(Clone, Copy)]
pub(super) struct DriveMotion {
    velocity_bits: [u32; 3],
    limit_bits: [u32; 3],
    state_factor: f32,
}

impl DriveMotion {
    pub(super) fn sample(
        table: &MissionControlDeviceTableState,
        assets: &MissionAssets,
        [previous, current]: [TransformState; 2],
        frame_seconds: f32,
        can_fly: bool,
        selection: &mut DriveStateSelection,
    ) -> Option<Self> {
        let object = table.original_id?.0 as usize;
        let profile = table.owner_profile.as_ref()?;
        let control = assets
            .object_component_controls
            .get(object)?
            .get(profile.unit_component_index)?
            .as_ref()?;
        let limit_bits: [u32; 3] = profile.original_words[6..9].try_into().ok()?;
        let limits = limit_bits.map(f32::from_bits);
        if !valid_drive_components(limits) {
            return None;
        }
        let [dx, dy, dz] = std::array::from_fn(|axis| {
            f32::from_bits(current.position[axis]) - f32::from_bits(previous.position[axis])
        });
        let (sin, cos) = f32::from_bits(current.orientation[2]).sin_cos();
        // shortcut: use the frame's realized displacement until native motion publishes its local vector.
        let local_velocity = [
            (cos * dx + sin * dy) / frame_seconds,
            (-sin * dx + cos * dy) / frame_seconds,
            if can_fly { dz / frame_seconds } else { 0.0 },
        ];
        if !valid_drive_components(local_velocity) {
            return None;
        }
        let state_factor = match &control.drive {
            PreparedControlDrive::Uniform(bits) => f32::from_bits(*bits),
            PreparedControlDrive::Automatic(states) => {
                let [x, y, z] = local_velocity;
                let [roll, pitch, yaw] = std::array::from_fn(|axis| {
                    let delta = f32::from_bits(current.orientation[axis])
                        - f32::from_bits(previous.orientation[axis]);
                    use std::f32::consts::{PI, TAU};
                    ((delta + PI).rem_euclid(TAU) - PI) / frame_seconds
                });
                selection.advance(states, [x, y, z, roll, pitch, yaw])?
            }
            PreparedControlDrive::Unavailable => return None,
        };
        (limits.into_iter().any(|value| value != 0.0)
            && state_factor.is_finite()
            && !state_factor.is_subnormal())
        .then_some(Self {
            velocity_bits: local_velocity.map(f32::to_bits),
            limit_bits,
            state_factor,
        })
    }

    pub(super) fn rate(
        self,
        table: &MissionControlDeviceTableState,
        device: &EffectiveControlDevice,
        seconds: f32,
    ) -> Result<(f32, bool), ControlResourceAccessError> {
        let state = control_device_budget_state(device)?;
        let result = fparkan_x87::control::drive_rate(
            state,
            self.velocity_bits,
            self.limit_bits,
            self.state_factor.to_bits(),
            seconds.to_bits(),
            || control_device_budget_provider_gate(table, device).map(|(eax, sw, _)| (eax, sw)),
            || control_device_budget_descriptor_float(device, 8, "drive rate").map(f32::to_bits),
        )?;
        let range_probe = fparkan_x87::fst64(result.st[0]);
        let (stored, positive) = store_drive_rate(result);
        // A nonzero extended result can round to signed binary32 zero.
        // Its stored value is safe for the sums, while the branch still
        // uses the extended result. Other unsupported ranges remain errors.
        if stored & 0x7fff_ffff != 0 || !range_probe.is_finite() {
            check_control_range_probe(Some(5), "drive interval demand", range_probe)?;
        }
        let stored = checked_control_float(5, "drive interval demand", f32::from_bits(stored))?;
        Ok((stored, positive))
    }
}

// Control.dll RVA 0x2d381. FST m32 does not replace ST(0).
fn store_drive_rate(mut stack: fparkan_x87::X87Stack) -> (u32, bool) {
    let stored = stack.fst_m32();
    let positive = stack.fcomp_m32(0) & 0x4100 == 0;
    (stored, positive)
}

fn valid_drive_components(values: [f32; 3]) -> bool {
    values
        .into_iter()
        .all(|value| value.is_finite() && !value.is_subnormal())
}

pub(super) fn read(
    mission: &crate::LoadedMissionState,
    handle: crate::ObjectHandle,
    weapons: &mut [crate::player_weapon::PlayerWeapon],
) {
    let table = mission
        .control_device_tables
        .iter()
        .find(|table| table.handle == handle);
    let devices = table.and_then(|table| match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => Some(devices),
        _ => None,
    });
    for weapon in weapons {
        let device = devices
            .and_then(|devices| devices.iter().find(|device| matches_weapon(device, weapon)));
        if let Some(device) = device {
            weapon.rounds_remaining = device.weapon_rounds();
        }
        weapon.destroyed = device
            .and_then(|device| crate::control_node_provider_row(table?, device.key).ok())
            .is_some_and(|row| row.current_flags.is_some_and(|flags| flags & 0x10 != 0));
        weapon.charge = if !weapon.destroyed && mission.control_resources.energy_available(handle) {
            device.and_then(|device| {
                let coefficients = device.coefficient_bits?;
                let charge = Charge {
                    capacity: f32::from_bits(coefficients[1]),
                    cost: f32::from_bits(coefficients[2]),
                    amount: f32::from_bits(device.weapon_charge_bits?),
                };
                [charge.capacity, charge.cost, charge.amount]
                    .into_iter()
                    .all(|value| value.is_finite() && !value.is_subnormal())
                    .then_some(charge)
            })
        } else {
            None
        };
    }
}

fn matches_weapon(
    device: &EffectiveControlDevice,
    weapon: &crate::player_weapon::PlayerWeapon,
) -> bool {
    device.factory_tag == 2
        && device.factory_provenance.unit_component_index == weapon.component_index
        && device.factory_provenance.typed_record_index == weapon.control_record_index
}

pub(super) fn publish(
    mission: &mut crate::LoadedMissionState,
    handle: crate::ObjectHandle,
    weapons: &mut [crate::player_weapon::PlayerWeapon],
) {
    if weapons.is_empty() {
        return;
    }
    let available = mission.control_resources.energy_available(handle);
    let Some(table) = mission
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)
    else {
        mission
            .control_resources
            .mobile
            .stub(handle.slot, "weapon_owner_table".into());
        return;
    };
    let object = table.original_id.map_or(handle.slot, |id| id.0);
    let waits: u64 = weapons.iter().map(|weapon| weapon.energy_waits).sum();
    let total = mission
        .control_resources
        .mobile
        .weapon_waits
        .entry(object)
        .or_default();
    let previous = *total;
    *total += waits;
    if previous == 0 && waits > 0 {
        eprintln!("weapon_energy_wait object={object} samples={waits}");
    }
    for weapon in weapons {
        weapon.energy_waits = 0;
        if weapon.destroyed {
            continue;
        }
        let device = match &mut table.status {
            MissionControlDeviceTableStatus::Available(devices) => devices
                .iter_mut()
                .find(|device| matches_weapon(device, weapon)),
            _ => None,
        };
        if let Some(device) = device {
            if let Some(rounds) = weapon.rounds_remaining {
                let stored = device.set_weapon_rounds(rounds);
                debug_assert!(
                    stored,
                    "weapon ammo must come from the signed Control readout"
                );
            }
            if let Some(charge) = &weapon.charge {
                device.weapon_charge_bits = Some(charge.amount.to_bits());
                if charge.capacity > 0.0 {
                    device.multiplier_bits = Some((charge.amount / charge.capacity).to_bits());
                }
                continue;
            }
        }
        if available {
            mission.control_resources.mobile.stub(
                object,
                format!(
                    "weapon_link_{}_{}",
                    weapon.component_index, weapon.control_record_index
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive_fixture(rate: f32) -> (MissionControlDeviceTableState, EffectiveControlDevice) {
        use crate::tests::{
            synthetic_control_device_table_with_providers, synthetic_effective_control_device,
            synthetic_node_provider_row,
        };
        use crate::MissionControlNodeProviderTableStatus;

        let mut device = synthetic_effective_control_device(5, 5, 0, None, None);
        device.key = 0;
        device.native_word_50_bits = Some(1);
        device.descriptor.fixed_words[8] = rate.to_bits();
        let provider = synthetic_node_provider_row(0, 0, 1.0_f32.to_bits());
        let table = synthetic_control_device_table_with_providers(
            MissionControlDeviceTableStatus::Available(vec![device.clone()]),
            MissionControlNodeProviderTableStatus::Available(vec![provider]),
        );
        (table, device)
    }

    fn drive_demand(
        motion: DriveMotion,
        rate: f32,
        dt: f32,
    ) -> Result<f32, ControlResourceAccessError> {
        let (table, device) = drive_fixture(rate);
        motion.rate(&table, &device, dt).map(|(stored, _)| stored)
    }

    #[test]
    fn drive_rate_store_preserves_extended_comparison_at_zero() {
        // Control.dll RVA 0x265c0 and caller 0x2d381.
        // Captured in target/oracle/drive-budget-20261226/leaf-native.log.
        for (rate, stored, positive) in [
            (0x0000_0000, 0x8000_0000, false),
            (0x8000_0000, 0x0000_0000, false),
            (0x3380_0000, 0x8000_0000, false),
            (0xb380_0000, 0x0000_0000, true),
            (0x3400_0000, 0x8000_0001, false),
            (0xb400_0000, 0x0000_0001, true),
        ] {
            let one = 1.0_f32.to_bits();
            let result = fparkan_x87::control::drive_rate(
                5,
                [0x0080_0000, 0, 0],
                [one, 0, 0],
                one,
                one,
                || Ok::<_, ()>((0, 0)),
                || Ok(rate),
            )
            .unwrap();
            assert_eq!(
                store_drive_rate(result),
                (stored, positive),
                "rate {rate:08x}"
            );
        }
    }

    #[test]
    fn drive_budget_accepts_zero_rounded_extended_rates() {
        // GOG Control.dll 0x265c0 / 0x2d340, drive-budget-20261226/budget-native.log.
        // The original stores signed zero for the half-subnormal rates.
        let one = 1.0_f32.to_bits();
        let motion = DriveMotion {
            velocity_bits: [0x0080_0000, 0, 0],
            limit_bits: [one, 0, 0],
            state_factor: 1.0,
        };
        for (rate, stored, positive) in [
            (0x3380_0000, 0x8000_0000, false),
            (0xb380_0000, 0x0000_0000, true),
        ] {
            let (mut table, device) = drive_fixture(f32::from_bits(rate));
            let (actual, actual_positive) = motion.rate(&table, &device, 1.0).unwrap();
            assert_eq!((actual.to_bits(), actual_positive), (stored, positive));
            crate::control_resource_budget_pass_with_motion(&mut table, 1.0, Some(motion))
                .expect("zero-rounded drive rate must reach the budget pass");
            assert_eq!(table.current_output_rate_5dc_bits, 0x8000_0000);
            assert_eq!(table.current_output_rate_5e0_bits, 0x8000_0000);
        }
        for rate in [0x3400_0000, 0xb400_0000] {
            let (mut table, _) = drive_fixture(f32::from_bits(rate));
            assert_eq!(
                crate::control_resource_budget_pass_with_motion(&mut table, 1.0, Some(motion)),
                Err(ControlResourceAccessError::UnsupportedFloatRange {
                    factory_tag: Some(5),
                    field: "drive interval demand",
                }),
            );
        }
    }

    #[test]
    fn drive_demand_rejects_out_of_range_binary32_results_at_the_device_boundary() {
        let motion = DriveMotion {
            velocity_bits: [1.0_f32.to_bits(), 0, 0],
            limit_bits: [1.0_f32.to_bits(), 0, 0],
            state_factor: 1.0,
        };
        for (rate, dt) in [
            (f32::MAX, 2.0),
            (-f32::MAX, 2.0),
            (f32::MIN_POSITIVE, 0.5),
            (-f32::MIN_POSITIVE, 0.5),
        ] {
            assert_eq!(
                drive_demand(motion, rate, dt),
                Err(ControlResourceAccessError::UnsupportedFloatRange {
                    factory_tag: Some(5),
                    field: "drive interval demand",
                })
            );
        }
    }

    #[test]
    fn drive_demand_zero_rounding_preserves_extended_sign() {
        let motion = DriveMotion {
            velocity_bits: [1.0_f32.to_bits(), 0, 0],
            limit_bits: [1.0_f32.to_bits(), 0, 0],
            state_factor: 1.0,
        };
        // The captured half-subnormal cases above establish the sign and
        // comparison rule. These smaller products also round to signed zero.
        for (rate, stored, positive) in [
            (f32::MIN_POSITIVE, 0x8000_0000, false),
            (-f32::MIN_POSITIVE, 0x0000_0000, true),
        ] {
            let (table, device) = drive_fixture(rate);
            let (value, branch) = motion.rate(&table, &device, f32::MIN_POSITIVE).unwrap();
            assert_eq!((value.to_bits(), branch), (stored, positive));
        }
    }

    #[test]
    fn drive_demand_signed_zero_matches_control_265c0() {
        let motion = DriveMotion {
            velocity_bits: [-0.0_f32, 0.0, 0.0].map(f32::to_bits),
            limit_bits: [5.0_f32, 14.0, 7.0].map(f32::to_bits),
            state_factor: 1.0,
        };
        assert_eq!(drive_demand(motion, 1.0, 1.0).unwrap().to_bits(), 0);
    }

    #[test]
    fn drive_demand_extended_intermediate_matches_control_265c0() {
        let motion = DriveMotion {
            velocity_bits: [0x7180_0000, 0, 0],
            limit_bits: [0x2680_0000, 0, 0],
            state_factor: 1.0,
        };
        assert_eq!(
            drive_demand(
                motion,
                f32::from_bits(0x2680_0000),
                f32::from_bits(0x3300_0000)
            )
            .unwrap()
            .to_bits(),
            0xe500_0000
        );
    }

    #[test]
    fn drive_demand_uses_largest_local_axis_and_the_ctl_factor() {
        let limit_bits = [5.0_f32, 14.0, 7.0].map(f32::to_bits);
        for (velocity, state_factor, seconds, expected) in [
            ([0.0, -7.0, 2.0], 0.8, 0.25, 0xbe80_0000),
            ([-14.0, 1.0, 2.0], 1.0, 0.5, 0xbfa0_0000),
            ([1.0, 2.0, -7.0], 1.0, 1.0, 0xbfa0_0000),
            ([0.0, -7.0, 2.0], 0.0, 0.25, 0x8000_0000),
        ] {
            let motion = DriveMotion {
                velocity_bits: velocity.map(f32::to_bits),
                limit_bits,
                state_factor,
            };
            assert_eq!(
                drive_demand(motion, 2.5, seconds).unwrap().to_bits(),
                expected
            );
        }
    }

    #[test]
    fn weapon_update_stores_both_adjustments_before_changing_charge() {
        // Control.dll 0x29a40 / 0x29a90. Replay the FSTP boundaries independently.
        // Capacity is 2^-124 and upkeep is 2^-126, with allocation 1/2.
        let capacity = 0x0180_0000;
        let upkeep = 0x0080_0000;
        let mut trace = fparkan_x87::X87Stack::EMPTY;
        trace.fld_m32(capacity);
        trace.fsubr_m32(capacity);
        let deficit = trace.fstp_m32();
        assert_eq!(deficit, 0);
        trace.fld_m32(1.0_f32.to_bits());
        trace.fmul_m32(upkeep);
        trace.fsubr_m32(deficit);
        trace.fmul_m32(0.5_f32.to_bits());
        trace.fchs();
        let allocated = trace.fstp_m32(); // 0x29aaa, +2^-127.
        assert_eq!(allocated, 0x0040_0000);
        trace.fld_m32(1.0_f32.to_bits());
        trace.fmul_m32(upkeep);
        trace.fsubr_m32(allocated);
        let adjustment = trace.fstp_m32(); // 0x29aca, -2^-127.
        assert_eq!(adjustment, 0x8040_0000);
        trace.fld_m32(adjustment);
        trace.fadd_m32(capacity);
        let expected_charge = trace.fstp_m32(); // 0x29af4.
        assert_eq!(expected_charge, 0x0160_0000);
        trace.fld_m32(capacity);
        trace.fdivr_m32(expected_charge);
        let expected_multiplier = trace.fstp_m32(); // 0x29b03.
        assert_eq!(expected_multiplier, 0x3f60_0000);

        let amount = f32::from_bits(capacity);
        let (charge, multiplier) =
            charge_update(amount, amount, 1.0, f32::from_bits(upkeep), true, 0.5).unwrap();
        assert_eq!(charge.to_bits(), expected_charge);
        assert_eq!(multiplier.map(f32::to_bits), Some(expected_multiplier));
    }

    // Reference for 0x29a40 / 0x29a90. Each store can be omitted independently.
    fn weapon_update_reference(
        [amount, capacity, dt, upkeep, allocation]: [u32; 5],
        store_allocated: bool,
        store_adjustment: bool,
    ) -> (u32, u32) {
        let mut rate = fparkan_x87::X87Stack::EMPTY;
        rate.fld_m32(capacity);
        rate.fsubr_m32(amount);
        let deficit = rate.fstp_m32();
        rate.fld_m32(dt);
        rate.fmul_m32(upkeep);
        rate.fsubr_m32(deficit);
        rate.fmul_m32(allocation);
        rate.fchs();
        let allocated = if store_allocated {
            let bits = rate.fstp_m32();
            rate.fld_m32(bits);
            rate.st[0]
        } else {
            rate.st[0]
        };

        let mut adjustment = fparkan_x87::X87Stack::EMPTY;
        adjustment.fld_m32(dt);
        adjustment.fmul_m32(upkeep);
        adjustment.fld_m80(allocated);
        adjustment.fsub_st0_st(1);
        let correction = if store_adjustment {
            let bits = adjustment.fstp_m32();
            adjustment.fld_m32(bits);
            adjustment.st[0]
        } else {
            adjustment.st[0]
        };

        let mut total = fparkan_x87::X87Stack::EMPTY;
        total.fld_m80(correction);
        total.fadd_m32(amount);
        let charge = total.fstp_m32();
        total.fld_m32(capacity);
        total.fdivr_m32(charge);
        (charge, total.fstp_m32())
    }

    fn assert_weapon_store_vector(
        input: [u32; 5],
        expected: (u32, u32),
        omitted: (u32, u32),
        omit_first: bool,
    ) {
        assert_eq!(weapon_update_reference(input, true, true), expected);
        let without_store = weapon_update_reference(input, !omit_first, omit_first);
        assert_eq!(without_store, omitted);
        assert_ne!(without_store, expected);

        let [amount, capacity, dt, upkeep, allocation] = input.map(f32::from_bits);
        let (charge, multiplier) =
            charge_update(amount, capacity, dt, upkeep, true, allocation).unwrap();
        assert_eq!((charge.to_bits(), multiplier.unwrap().to_bits()), expected);
    }

    #[test]
    fn weapon_update_first_fstp_changes_the_result() {
        // The first FSTP rounds +4194304.5 subnormal units to +4194304.
        assert_weapon_store_vector(
            [
                0x0100_0000,
                0x0100_0000,
                0x3f80_0000,
                0x0080_0001,
                0x3f00_0000,
            ],
            (0x00bf_ffff, 0x3f3f_ffff),
            (0x00c0_0000, 0x3f40_0000),
            true,
        );
    }

    #[test]
    fn weapon_update_second_fstp_changes_the_result() {
        // The second FSTP rounds -2^-150 to -0 before the charge is added.
        assert_weapon_store_vector(
            [0x0080_0001, 0x0180_0000, 0x0080_0000, 0x3380_0000, 0],
            (0x0080_0001, 0x3e80_0001),
            (0x0080_0000, 0x3e80_0000),
            false,
        );
    }

    #[test]
    fn weapon_rate_comparison_uses_the_register_after_the_binary32_store() {
        // Control.dll 0x29a40 / 0x2d381, instruction-derived half-subnormal.
        let rate = charge_rate(
            1.0,
            1.0,
            f32::MIN_POSITIVE,
            f32::from_bits(0xb380_0000),
            true,
        )
        .unwrap();
        let (stored, positive) = store_charge_rate(rate).unwrap();
        assert_eq!((stored.to_bits(), positive), (0, true));
    }

    #[test]
    fn weapon_budget_ignores_unread_upkeep_and_keeps_x87_intermediates() {
        use crate::tests::{
            synthetic_control_device_table_with_providers, synthetic_effective_control_device,
            synthetic_node_provider_row,
        };
        use crate::MissionControlNodeProviderTableStatus;

        for tag in [2, 30] {
            for (state, upkeep) in [(0, 0x7fc1_2345), (0x200, 0x0080_0000)] {
                let mut device = synthetic_effective_control_device(tag, tag, 0, None, None);
                device.key = 0;
                device.native_word_50_bits = Some(state);
                device.coefficient_bits.as_mut().unwrap()[1] = 4.0_f32.to_bits();
                device.weapon_charge_bits = Some(2.0_f32.to_bits());
                device.descriptor.fixed_words[8] = upkeep;
                let provider = synthetic_node_provider_row(0, 0, 1.0_f32.to_bits());
                let mut table = synthetic_control_device_table_with_providers(
                    MissionControlDeviceTableStatus::Available(vec![device]),
                    MissionControlNodeProviderTableStatus::Available(vec![provider]),
                );
                // The active case retains 2^-127 on x87 until the native stores.
                crate::control_resource_budget_pass(&mut table, 0.5).unwrap();
                let device = crate::control_budget_device(&table, 0).unwrap();
                assert_eq!(device.weapon_charge_bits, Some(2.0_f32.to_bits()));
                assert_eq!(device.multiplier_bits, Some(0.5_f32.to_bits()));
            }
        }
    }

    #[test]
    fn native_weapon_budget_refills_disabled_devices_and_can_go_negative() {
        // GOG Control.dll +0x29a40 / +0x29a90, x87 CW 0x007f.
        for (capacity, amount, dt, upkeep, allocation, active, rate, charge, multiplier) in [
            (
                10.0, 3.0, 0.25, 4.0, 0.5, true, 0xc1000000, 0x40c00000, 0x3f19999a,
            ),
            (
                10.0, 10.0, 0.25, 4.0, 0.5, true, 0xbf800000, 0x41180000, 0x3f733333,
            ),
            (
                10.0, 3.0, 0.25, 4.0, 0.5, false, 0xc0e00000, 0x40d00000, 0x3f266666,
            ),
            (
                10.0, 3.0, 0.25, 4.0, 0.0, true, 0xc1000000, 0x40000000, 0x3e4ccccd,
            ),
            (0.0, 0.0, 0.25, 4.0, 1.0, true, 0xbf800000, 0, 0x3e800000),
            (
                10.0, 0.5, 0.25, 4.0, 0.0, true, 0xc1280000, 0xbf000000, 0xbd4ccccd,
            ),
            (
                19.81, 0.23, 0.375491, 17.258, 0.234267, true, 0xc1d07b56, 0xbe14a841, 0xbbf02203,
            ),
        ] {
            let rate_value = charge_rate(amount, capacity, dt, upkeep, active)
                .unwrap()
                .fstp_m32();
            assert_eq!(rate_value, rate);
            let (amount, ratio) =
                charge_update(amount, capacity, dt, upkeep, active, allocation).unwrap();
            assert_eq!(amount.to_bits(), charge);
            assert_eq!(ratio.unwrap_or(0.25).to_bits(), multiplier);
        }
    }

    #[test]
    fn charge_allows_equality_and_is_spent_after_a_completed_shot() {
        let mut charge = Charge {
            capacity: 10.0,
            cost: 4.0,
            amount: 8.0,
        };
        assert!(charge.can_start());
        charge.finish_shot();
        assert!(charge.can_start());
        charge.finish_shot();
        assert!(!charge.can_start());
        let unlimited = Charge {
            capacity: 0.0,
            cost: 4.0,
            amount: 0.0,
        };
        assert!(unlimited.can_start());
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_spider_drive_uses_the_authored_gait_and_resource_budget() {
        use crate::{
            create, frame, load_gameplay_mission, EngineServices, MissionMode, MissionRequest,
            MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
        use fparkan_world::OriginalObjectId;
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").unwrap();
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Single.01/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        let mission = engine.loaded.as_ref().unwrap();
        let control = mission.mission_assets.object_component_controls[58][0]
            .as_ref()
            .expect("stock 12spd1 chassis CTL");
        let PreparedControlDrive::Automatic(states) = &control.drive else {
            panic!("stock spider selects its drive state using velocity");
        };
        let mut selection = DriveStateSelection::default();
        // Consecutive 0x51c0 calls on the GOG profile, applying the first
        // queued state after each call as in 0xc317–0xc37a.
        for (forward, yaw, expected) in [
            (0.0, 0.0, &[0, 0][..]),
            (0.5, 0.0, &[0, 0]),
            (6.0, 0.0, &[15, 16, 15, 16, 15]),
            (6.0, 0.25, &[16, 15, 16, 15, 16]),
            (13.0, 0.0, &[19, 20, 21, 22, 19]),
            (0.0, 0.0, &[20, 21, 22, 0, 0, 0]),
            (-6.0, 0.0, &[17, 18, 17, 18, 17]),
            (0.0, 0.0, &[18, 0, 0, 0, 0, 0]),
            (0.0, 0.25, &[8, 9, 10, 11, 12]),
            (0.0, 0.0, &[13, 14, 0, 0, 0, 0]),
        ] {
            let velocity = [0.0, forward, 0.0, 0.0, 0.0, yaw];
            for &state in expected {
                let factor = selection.advance(states, velocity).unwrap();
                assert_eq!(selection.current, state, "{velocity:?}");
                assert_eq!(factor, if state == 0 { 0.0 } else { 1.0 });
            }
        }

        let mut first_position = None;
        let mut moving_budget = false;
        for now in (0..=40_000).step_by(100) {
            frame(&mut engine, now).unwrap();
            let mission = engine.loaded.as_ref().unwrap();
            if let Some(table) = mission.control_device_tables.iter().find(|table| {
                table.original_id == Some(OriginalObjectId(58))
                    && fparkan_world::transform_state(&engine.world, table.handle).is_ok()
            }) {
                let position = fparkan_world::transform_state(&engine.world, table.handle)
                    .unwrap()
                    .position;
                let initial = first_position.get_or_insert(position);
                let horizontal_move = position[..2] != initial[..2];
                moving_budget |=
                    horizontal_move && f32::from_bits(table.current_output_rate_5e0_bits) > 0.0;
            }
        }
        let report = &engine.loaded.as_ref().unwrap().control_resources.mobile;
        assert!(!report.stubs.contains_key(&(58, "motion_factory_5".into())));
        assert!(
            moving_budget,
            "the first released spider must spend power while walking"
        );
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_autodemo_flyer_uses_its_drive_budget_in_motion() {
        use crate::{
            create, frame, load_gameplay_mission, EngineServices, MissionMode, MissionRequest,
            MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").unwrap();
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".into(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        engine.autodemo_combat = None;
        let mission = engine.loaded.as_ref().unwrap();
        let flyer = mission
            .control_device_tables
            .iter()
            .position(|table| table.original_id == Some(fparkan_world::OriginalObjectId(2)))
            .unwrap();
        let handle = mission.control_device_tables[flyer].handle;
        let start = fparkan_world::transform_state(&engine.world, handle)
            .unwrap()
            .position;
        let mut drive_spent = false;
        for now in (0..=6_000).step_by(100) {
            frame(&mut engine, now).unwrap();
            let mission = engine.loaded.as_ref().unwrap();
            drive_spent |=
                f32::from_bits(mission.control_device_tables[flyer].current_output_rate_5e0_bits)
                    > 0.0;
        }
        let end = fparkan_world::transform_state(&engine.world, handle)
            .unwrap()
            .position;
        assert_ne!(start, end);
        let stubs = &engine
            .loaded
            .as_ref()
            .unwrap()
            .control_resources
            .mobile
            .stubs;
        assert!(!stubs.contains_key(&(2, "motion_factory_5".into())));
        assert!(drive_spent, "motion must draw from the budget");

        let mut at_rest = engine.loaded.as_ref().unwrap().control_device_tables[flyer].clone();
        let MissionControlDeviceTableStatus::Available(devices) = &mut at_rest.status else {
            panic!("stock flyer has a complete Control table");
        };
        for device in devices.iter_mut().filter(|device| device.factory_tag == 2) {
            device.weapon_charge_bits = Some(0);
        }
        let mut in_motion = at_rest.clone();
        crate::control_resource_budget_pass(&mut at_rest, 0.5).unwrap();
        crate::control_resource_budget_pass_with_motion(
            &mut in_motion,
            0.5,
            Some(DriveMotion {
                velocity_bits: [10.0_f32, 0.0, 0.0].map(f32::to_bits),
                limit_bits: [10.0_f32, 0.0, 0.0].map(f32::to_bits),
                state_factor: 1.0,
            }),
        )
        .unwrap();
        let charge = |table: &MissionControlDeviceTableState| {
            let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
                panic!("stock flyer has a complete Control table");
            };
            let weapon = devices
                .iter()
                .find(|device| device.factory_tag == 2)
                .unwrap();
            f32::from_bits(weapon.weapon_charge_bits.unwrap())
        };
        assert!(charge(&in_motion) < charge(&at_rest));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_stock_lasers_wait_for_charge_and_recover_from_the_unit_budget() {
        use crate::{
            create, frame, load_gameplay_mission, EngineServices, MissionMode, MissionRequest,
            MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
        use std::sync::Arc;
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").unwrap();
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/Autodemo.00/data.tma".into(),
                mode: MissionMode::AutoDemo,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        // Isolate a held trigger on an unchanged stock unit; this is not mission acceptance.
        engine.autodemo_combat = None;
        let mission = engine.loaded.as_ref().unwrap();
        let handle = mission.control_device_tables[1].handle;
        let mut weapons = crate::player_weapon::prepare_unit_weapons(
            &mission.mission_assets.object_component_controls[1],
        );
        let mut idle_bank = weapons.clone();
        assert_eq!(weapons.weapons().len(), 2);
        assert!(weapons
            .weapons()
            .iter()
            .all(|weapon| weapon.rounds_remaining().is_none()));
        let mut shots = 0;
        frame(&mut engine, 0).unwrap();
        for now in (50..=120_000).step_by(50) {
            frame(&mut engine, now).unwrap();
            weapons.read_control_energy(&engine, handle);
            shots += weapons.fire(true, now).count();
            weapons.publish_control_energy(&mut engine, handle);
            idle_bank.read_control_energy(&engine, handle);
            idle_bank.publish_control_energy(&mut engine, handle);
        }
        let report = &engine.loaded.as_ref().unwrap().control_resources.mobile;
        assert!(shots > 0);
        assert!(
            report.weapon_waits[&1] > 0,
            "expected depleted laser charge"
        );
        assert!(
            !report.stubs.keys().any(|(object, reason)| *object == 1
                && (reason.starts_with("budget_") || reason.starts_with("weapon_link"))),
            "{:?}",
            report.stubs
        );
        for now in (120_050..=140_000).step_by(50) {
            frame(&mut engine, now).unwrap();
            weapons.read_control_energy(&engine, handle);
            weapons.fire(false, now).count();
            weapons.publish_control_energy(&mut engine, handle);
        }
        let mut resumed = 0;
        for now in (140_050..=142_000).step_by(50) {
            frame(&mut engine, now).unwrap();
            weapons.read_control_energy(&engine, handle);
            resumed += weapons.fire(true, now).count();
            weapons.publish_control_energy(&mut engine, handle);
        }
        assert!(resumed > 0, "laser must resume after regeneration");
    }
}
