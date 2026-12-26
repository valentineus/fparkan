//! Live Control values used by the cockpit's unit instruments.

use crate::{
    control_device_provider_value,
    projectile::unit_sphere,
    projectile_parts::warbot_node_is_depleted,
    projectile_shield::{enclosing_sphere, world_sphere},
    query_control_device_table_resource, query_control_device_table_selector,
    strategic_map_readout::{contact_readout, ContactReadout},
    weapon_pose::WeaponPoses,
    Engine, MissionControlDeviceTableState, MissionControlDeviceTableStatus,
    MissionControlNodeProviderTableStatus, MissionObjectDraft, StartingCockpit, HERO_UNIT_CLASS,
};
use fparkan_assets::MissionAssets;
use fparkan_world::{identity_metadata, transform_state, ObjectHandle};

/// Data shared by the controlled object and the selected target instruments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstrumentReadout {
    pub object_index: usize,
    pub object: Option<ContactReadout>,
    pub native_kind: Option<u32>,
    pub status: Option<InstrumentStatus>,
    pub energy_percent: u8,
    pub shield: Option<[u8; 6]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstrumentStatus {
    Order(u32),
    Dangerous,
}

pub fn instrument_readout(
    engine: &Engine,
    cockpit: StartingCockpit,
    subject: ObjectHandle,
) -> Option<InstrumentReadout> {
    let identity = identity_metadata(&engine.world, subject).ok()?;
    let object = contact_readout(engine, cockpit, subject);
    let operator = identity_metadata(&engine.world, cockpit.handle).ok()?;
    let table = engine
        .loaded
        .as_ref()?
        .control_device_tables
        .iter()
        .find(|table| table.handle == subject)?;
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        return None;
    };
    let status = object
        .filter(|object| object.class != HERO_UNIT_CLASS && object.class & 0x8000_0000 == 0)
        .and_then(|object| {
            if identity.owner_id == operator.owner_id {
                return object.order_label.map(InstrumentStatus::Order);
            }
            // iron3d+0x76b40 checks the operational provider and selector 6.
            let dangerous = devices.iter().enumerate().any(|(index, device)| {
                device.descriptor.tag == 2
                    && control_device_provider_value(table, device)
                        .is_ok_and(|provider| provider > 0.0)
                    && query_control_device_table_selector(table, index, 6)
                        .is_ok_and(|value| value.is_some_and(|value| value > 10_000.0))
            });
            dangerous.then_some(InstrumentStatus::Dangerous)
        });
    let energy_percent = energy_percent(table)?;
    let shield = (|| {
        let field = devices.iter().rfind(|device| device.factory_tag == 9)?;
        let provider = devices.iter().rfind(|device| device.factory_tag == 21)?;
        let multiplier = f32::from_bits(provider.multiplier_bits?);
        let integrity = control_device_provider_value(table, provider).ok()?;
        Some(field.class9_values_bits?.map(|bits| {
            let ratio = f32::from_bits(bits) * multiplier * integrity;
            (f64::from(ratio) * 255.0)
                .round_ties_even()
                .clamp(0.0, 255.0) as u8
        }))
    })();
    Some(InstrumentReadout {
        object_index: identity.original_id?.0 as usize,
        object,
        native_kind: table.native_control_class.map(|class| class.class_id),
        status,
        energy_percent,
        shield,
    })
}

/// Initial local sphere used by AniMesh selector 2 with the targeter's node
/// filter. Changing a node's damage stage does not invalidate this sphere.
pub fn instrument_bounds(engine: &Engine, object_index: usize) -> Option<([f32; 3], f32)> {
    let mission = engine.loaded.as_ref()?;
    let draft = mission.object_drafts.get(object_index)?;
    instrument_asset_bounds(&mission.mission_assets, draft, object_index)
}

/// Computes the same sphere for a project being prepared for the scene.
pub fn instrument_asset_bounds(
    assets: &MissionAssets,
    draft: &MissionObjectDraft,
    asset_row: usize,
) -> Option<([f32; 3], f32)> {
    let poses = WeaponPoses::new(draft, assets, asset_row);
    enclosing_sphere(&poses.instrument_node_spheres(assets, asset_row))
}

/// Current MSH state by component and local node. A detached warbot part has
/// no visible state. A node with no Control provider uses its initial slot.
pub fn instrument_node_states(
    engine: &Engine,
    subject: ObjectHandle,
) -> impl Iterator<Item = ((usize, usize), Option<u32>)> + '_ {
    engine
        .loaded
        .iter()
        .filter_map(move |mission| {
            let table = mission
                .control_device_tables
                .iter()
                .find(|table| table.handle == subject)?;
            let MissionControlNodeProviderTableStatus::Available(rows) =
                &table.node_provider_status
            else {
                return None;
            };
            let draft = mission.object_drafts.get(table.original_id?.0 as usize)?;
            let warbot = draft.unit_dat_header_flags == Some(crate::boarding::WARBOT_CLASS);
            Some((rows.as_slice(), warbot))
        })
        .flat_map(|(rows, warbot)| {
            rows.iter().enumerate().map(move |(index, row)| {
                let state = if warbot && index != 0 && warbot_node_is_depleted(row) {
                    None
                } else {
                    Some(row.mesh_state.map_or(0, |state| state.visible_stage))
                };
                ((row.unit_component_index, row.source_row_index), state)
            })
        })
}

/// Places the sphere in the object's current world pose.
pub fn instrument_sphere(
    engine: &Engine,
    subject: ObjectHandle,
    object_index: usize,
    bounds: Option<([f32; 3], f32)>,
) -> Option<([f32; 3], f32)> {
    let mission = engine.loaded.as_ref()?;
    let pose = transform_state(&engine.world, subject).ok()?;
    bounds.map_or_else(
        || unit_sphere(&mission.mission_assets, object_index, pose),
        |bounds| world_sphere(bounds, pose),
    )
}

/// Targeter distance is the 3D separation of the two centers in world units.
pub fn instrument_distance(origin: [f32; 3], target: [f32; 3]) -> Option<u32> {
    let distance = origin
        .into_iter()
        .zip(target)
        .map(|(a, b)| (f64::from(a) - f64::from(b)).powi(2))
        .sum::<f64>()
        .sqrt() as f32;
    (distance.is_finite() && distance > 0.0).then(|| distance.round_ties_even() as u32)
}

// iron3d.dll RVA 0x42210 @0x42414..0x4242b, Control property 0x73 and percent.
fn energy_percent(table: &MissionControlDeviceTableState) -> Option<u8> {
    let ratio = query_control_device_table_resource(table, 1)
        .ok()?
        .unwrap_or(0.0);
    let percent = fparkan_x87::fistp64(fparkan_x87::fmul(
        fparkan_x87::fld32(ratio),
        fparkan_x87::fld32(100.0),
    )) as i32;
    Some(percent.clamp(0, 100) as u8)
}

#[cfg(test)]
fn battery_device(coefficient: f32, multiplier: Option<u32>) -> crate::EffectiveControlDevice {
    crate::tests::synthetic_effective_control_device(
        19,
        19,
        coefficient.to_bits(),
        multiplier,
        None,
    )
}

#[cfg(test)]
fn energy_table(devices: Vec<crate::EffectiveControlDevice>) -> MissionControlDeviceTableState {
    crate::tests::synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(devices),
        MissionControlNodeProviderTableStatus::Available(Vec::new()),
    )
}

#[cfg(test)]
#[test]
fn energy_percent_rounds_the_charge_fraction_to_even() {
    let half = energy_table(vec![battery_device(8.0, Some(0.125_f32.to_bits()))]);
    assert_eq!(energy_percent(&half), Some(12));
}

#[cfg(test)]
#[test]
fn energy_percent_weights_batteries_by_capacity() {
    let table = energy_table(vec![
        battery_device(40.0, Some(0.375_f32.to_bits())),
        battery_device(160.0, Some(0.15_f32.to_bits())),
    ]);
    assert_eq!(energy_percent(&table), Some(20));

    let reversed = energy_table(vec![
        battery_device(40.0, Some(0.15_f32.to_bits())),
        battery_device(160.0, Some(0.375_f32.to_bits())),
    ]);
    assert_eq!(energy_percent(&reversed), Some(33));
}

#[cfg(test)]
#[test]
fn energy_percent_handles_sentinels_and_missing_values() {
    assert_eq!(energy_percent(&energy_table(Vec::new())), Some(0));
    assert_eq!(
        energy_percent(&energy_table(vec![battery_device(
            0.0,
            Some(1.0_f32.to_bits())
        )])),
        Some(0)
    );
    assert_eq!(
        energy_percent(&energy_table(vec![battery_device(-1.0, None)])),
        Some(100)
    );
    assert_eq!(
        energy_percent(&energy_table(vec![battery_device(200.0, None)])),
        None
    );
    assert_eq!(
        energy_percent(&energy_table(vec![battery_device(
            200.0,
            Some(0xbe47_ae14)
        )])),
        Some(0)
    );
    assert_eq!(
        energy_percent(&energy_table(vec![battery_device(
            200.0,
            Some(1.25_f32.to_bits())
        )])),
        Some(100)
    );
}

#[cfg(test)]
#[test]
fn energy_percent_rounds_at_display_thresholds() {
    for (coefficient, multiplier_bits, property_bits, percent) in [
        (1.0, 0xbf80_0000, 0xbf80_0000, 0),
        (1.0, 0x3e47_ae13, 0x3e47_ae13, 19),
        (200.0, 0x3e47_ae14, 0x3e47_ae14, 20),
        (1.0, 0x3f4b_851e, 0x3f4b_851e, 79),
        (200.0, 0x3f4b_851f, 0x3f4b_851f, 80),
    ] {
        let table = energy_table(vec![battery_device(coefficient, Some(multiplier_bits))]);
        assert_eq!(
            query_control_device_table_resource(&table, 1)
                .unwrap()
                .map(f32::to_bits),
            Some(property_bits),
            "C0={coefficient}, multiplier={multiplier_bits:08x}"
        );
        assert_eq!(energy_percent(&table), Some(percent));
    }
}

#[cfg(test)]
#[test]
fn energy_percent_rounds_each_row_and_filters_the_descriptor() {
    let table = energy_table(vec![
        battery_device(1.0, Some(16_777_216.0_f32.to_bits())),
        battery_device(1.0, Some(1.0_f32.to_bits())),
        battery_device(1.0, Some((-16_777_216.0_f32).to_bits())),
    ]);
    assert_eq!(
        query_control_device_table_resource(&table, 1)
            .unwrap()
            .map(f32::to_bits),
        Some(0)
    );
    assert_eq!(energy_percent(&table), Some(0));

    let mut other_descriptor = battery_device(200.0, Some(0x3e47_ae14));
    other_descriptor.descriptor.tag = 9;
    let table = energy_table(vec![other_descriptor]);
    assert_eq!(
        query_control_device_table_resource(&table, 1).unwrap(),
        None
    );
    assert_eq!(energy_percent(&table), Some(0));
}

#[cfg(test)]
#[test]
fn targeter_distance_includes_height_and_rounds_to_even() {
    assert_eq!(instrument_distance([0.0; 3], [3.0, 0.0, 4.0]), Some(5));
    assert_eq!(instrument_distance([0.0; 3], [0.0, 0.0, 4.5]), Some(4));
    assert_eq!(instrument_distance([0.0; 3], [0.0; 3]), None);
}

#[cfg(test)]
#[test]
#[ignore = "requires licensed corpus"]
fn licensed_targeter_bounds_match_the_original_hero_and_bunker() {
    use crate::{
        create, load_gameplay_mission, starting_cockpit, EngineServices, MissionMode,
        MissionRequest, MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;

    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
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

    // Local bounds observed on the stock start, AniMesh+0xf3b0.
    let hero = starting_cockpit(&engine).unwrap();
    for (index, expected_center, expected_radius) in [
        (
            hero.object_index,
            [-0.001875045, -0.17754595, 0.0161541],
            1.5871644,
        ),
        (0, [-0.00038418506, -0.036218945, 5.9308352], 54.111202),
    ] {
        let (center, radius) = instrument_bounds(&engine, index).unwrap();
        for (actual, expected) in center.into_iter().zip(expected_center) {
            assert!((actual - expected).abs() < 0.0001, "{center:?}");
        }
        assert!((radius - expected_radius).abs() < 0.0001, "{radius}");
    }

    let table = engine
        .loaded
        .as_mut()
        .unwrap()
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == hero.handle)
        .unwrap();
    table.status =
        MissionControlDeviceTableStatus::Available(vec![battery_device(200.0, Some(0x3e47_ae14))]);
    assert_eq!(
        instrument_readout(&engine, hero, hero.handle)
            .unwrap()
            .energy_percent,
        20
    );
}
