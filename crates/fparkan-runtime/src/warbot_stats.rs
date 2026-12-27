//! Live Control readings requested by the strategic warbot card.

use crate::{
    control_device_selector_zero, Engine, MissionControlDeviceTableState,
    MissionControlDeviceTableStatus, MissionControlNodeProviderTableStatus,
};
use fparkan_assets::PreparedModel;
use fparkan_msh::node_property::NodePropertyScratch;
use fparkan_world::ObjectHandle;
use fparkan_x87::X87Stack;

/// Measurements for the current selection before applying UI units and scales.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WarbotStats {
    /// Loaded weight and available weight limit in Control's native units.
    pub weight: Option<[f32; 2]>,
    /// Current forward speed limit in metres per second.
    pub speed: Option<f32>,
    /// Protection returned by Control selector 0xb1.
    pub defence: Option<f32>,
    /// Weapon rating returned by Control selector 0xb2.
    pub offence: Option<f32>,
    /// Range of the installed sensor in metres.
    pub radar: Option<f32>,
}

/// Reads the selected unit's current Control state for the strategic card.
pub fn warbot_stats(engine: &Engine, handle: ObjectHandle) -> Option<WarbotStats> {
    let table = engine
        .loaded
        .as_ref()?
        .control_device_tables
        .iter()
        .find(|table| table.handle == handle)?;
    Some(stats_from_table(table))
}

pub(super) fn stats_from_table(table: &MissionControlDeviceTableState) -> WarbotStats {
    let profile = table.owner_profile.as_ref();
    let weight = profile.and_then(|profile| {
        let load = profile.load_projection.as_ref().ok()?;
        let weight = [load.aggregate_538_bits, profile.current_words[26]].map(f32::from_bits);
        weight
            .iter()
            .all(|value| value.is_finite())
            .then_some(weight)
    });
    let speed = profile.and_then(|profile| finite(profile.current_words[7]));
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        return WarbotStats {
            weight,
            speed,
            ..WarbotStats::default()
        };
    };
    let weapons = devices
        .iter()
        .filter(|device| device.descriptor.tag == 2)
        .map(|device| {
            (device.factory_tag == 2).then_some(())?;
            Some((
                finite(device.device174_bits?)?,
                finite(device.coefficient_bits?[3])?,
            ))
        });
    let radar = crate::radar::radar_device(table)
        .map_or(Some(0.0), |device| finite(device.coefficient_bits?[3]));
    WarbotStats {
        weight,
        speed,
        defence: defence(table, devices),
        offence: offence(weapons),
        radar,
    }
}

pub(super) fn durability_percent(table: &MissionControlDeviceTableState) -> Option<i32> {
    let capacity = finite(table.node_provider_maximum_amount_bits?)?;
    let amount = finite(table.node_provider_amount_bits?)?;
    (capacity > 0.0).then(|| {
        let fraction = (amount / capacity).to_bits();
        fparkan_x87::iron3d::instrument::durability_percent_7eda0(|selector| {
            debug_assert_eq!(selector, 0x31);
            fraction
        })
    })
}

pub(super) fn armored_stages(model: &PreparedModel, node: usize, scale: [f32; 3]) -> Option<u8> {
    let mut stages = 0;
    let mut stack = X87Stack::EMPTY;
    let mut scratch = NodePropertyScratch::default();
    let mut source = crate::control_profile::node_property_source(
        &model.validated,
        node,
        0,
        scale.map(f32::to_bits),
    )?;
    for stage in 0..3 {
        source.current_stage = stage;
        let geometry =
            crate::control_profile::node_geometry(source, 0x0f, &mut stack, &mut scratch)?;
        stack.fld_m32(geometry);
        // C3 is set for equality and unordered comparisons.
        if stack.fcomp_m32(0) & 0x4000 == 0 {
            stages |= 1 << stage;
        }
    }
    Some(stages)
}

fn defence(
    table: &MissionControlDeviceTableState,
    devices: &[crate::EffectiveControlDevice],
) -> Option<f32> {
    let MissionControlNodeProviderTableStatus::Available(nodes) = &table.node_provider_status
    else {
        return None;
    };
    let mut volume = 0.0;
    for node in nodes {
        let stage = node.mesh_state?.visible_stage;
        if node.armored_mesh_stages?.checked_shr(stage).unwrap_or(0) & 1 != 0 {
            // Control+0xdc40 reads the descriptor capacity, which survives damage to the node.
            volume = node.source_row.max_volume;
            break;
        }
    }
    if let Some([divisor, _]) = table.projectile_resistance_bits() {
        let divisor = finite(divisor)?;
        if divisor == 0.0 {
            return Some(f32::MAX);
        }
        volume /= divisor;
    }
    let shield = devices.iter().rfind(|device| device.factory_tag == 9);
    let binding = devices.iter().rfind(|device| device.factory_tag == 21);
    if let Some((shield, binding)) = shield.zip(binding) {
        volume +=
            control_device_selector_zero(shield).ok()? * finite(binding.coefficient_bits?[0])?;
    }
    volume.is_finite().then_some(volume)
}

fn offence(weapons: impl Iterator<Item = Option<(f32, f32)>>) -> Option<f32> {
    let mut value = 0.0_f32;
    for weapon in weapons {
        let (damage, period) = weapon?;
        // Control+0x2b62b divides, multiplies and adds under x87 single precision.
        value += 1000.0 / period.max(1.0) * damage;
    }
    value.is_finite().then_some(value)
}

fn finite(bits: u32) -> Option<f32> {
    let value = f32::from_bits(bits);
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armored_stage_uses_native_extended_precision_before_comparison() {
        use crate::tests::{synthetic_model_asset, synthetic_node38, synthetic_resource_key};
        use fparkan_assets::AssetId;

        let mut validated =
            synthetic_model_asset(&[synthetic_node38(0, 0xffff, [true, false, false])]);
        validated.slots[0].opaque[0] = 0x3f80_0000;
        let model = PreparedModel {
            id: AssetId::new(1),
            source: synthetic_resource_key(1),
            validated,
            mesh_dependencies: Vec::new(),
        };
        let scale = [0x19ff_ffff, 0x1a00_0001, 0x3f80_0000].map(f32::from_bits);
        // AniMesh 0x51f0 selector F stores +0, with SW=0030.
        assert_eq!(armored_stages(&model, 0, scale), Some(0));
    }

    #[test]
    fn armored_stages_use_draft_scale_and_skip_unordered_geometry() {
        use crate::tests::{synthetic_model_asset, synthetic_node38, synthetic_resource_key};
        use fparkan_assets::AssetId;

        let mut validated = synthetic_model_asset(&[synthetic_node38(0, 0xffff, [true; 3])]);
        for (stage, value) in [1.0_f32.to_bits(), (-1.0_f32).to_bits(), 0x7fc1_2345]
            .into_iter()
            .enumerate()
        {
            let mut slot = validated.slots[0].clone();
            slot.opaque[0] = value;
            if stage == 0 {
                validated.slots[0] = slot;
            } else {
                validated.slots.push(slot);
            }
            let offset = 8 + stage * 10;
            validated.nodes_raw[offset..offset + 2].copy_from_slice(&(stage as u16).to_le_bytes());
        }
        let model = PreparedModel {
            id: AssetId::new(1),
            source: synthetic_resource_key(1),
            validated,
            mesh_dependencies: Vec::new(),
        };
        assert_eq!(armored_stages(&model, 0, [2.0, 3.0, 4.0]), Some(3));
        assert_eq!(armored_stages(&model, 1, [2.0, 3.0, 4.0]), None);
    }

    #[test]
    fn durability_percent_rounds_the_stored_fraction_with_x87_precision() {
        let mut table = crate::tests::behavior_tick_test_control_table(
            1,
            ObjectHandle {
                generation: 0,
                slot: 1,
            },
        );
        for (amount, expected) in [
            (38.0_f32, 19),
            (39.0, 20),
            (40.0, 20),
            (158.0, 79),
            (159.0, 80),
            (160.0, 80),
        ] {
            table.node_provider_amount_bits = Some(amount.to_bits());
            table.node_provider_maximum_amount_bits = Some(200.0_f32.to_bits());
            assert_eq!(durability_percent(&table), Some(expected), "{amount}/200");
        }
        table.node_provider_maximum_amount_bits = None;
        assert_eq!(durability_percent(&table), None);
        table.node_provider_maximum_amount_bits = Some(0);
        assert_eq!(durability_percent(&table), None);
    }

    #[test]
    fn weapon_rating_uses_each_weapon_reload_and_limits_the_minimum_period() {
        let weapons = [
            (1900.0, 1500.0),
            (1900.0, 1500.0),
            (900.0, 2000.0),
            (900.0, 2000.0),
        ];
        assert_eq!(
            offence(weapons.into_iter().map(Some)).unwrap().to_bits(),
            0x4556_9556
        );
        assert_eq!(offence([Some((2.0, 0.5))].into_iter()), Some(2000.0));
    }
}
