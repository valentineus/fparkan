//! Control radar returns a cached scan. The world rebuilds each clan's contacts every frame.

use crate::{
    control_device_provider_value, Engine, MissionControlDeviceTableState,
    MissionControlDeviceTableStatus, HERO_UNIT_CLASS, UNIT_DAT_CONTROL_CLASS_HIGH_BIT,
};
use fparkan_world::{
    identity_metadata, registration_sequence, transform_state, ObjectHandle, OwnerId,
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Radar {
    scans: HashMap<ObjectHandle, Scan>,
    contacts: HashSet<(OwnerId, ObjectHandle)>,
}

#[derive(Default)]
struct Scan {
    deadline: Option<f32>,
    targets: Vec<ObjectHandle>,
}

impl Radar {
    pub(super) fn contains(&self, observer: OwnerId, target: ObjectHandle) -> bool {
        self.contacts.contains(&(observer, target))
    }
}

struct Actor<'a> {
    table: &'a MissionControlDeviceTableState,
    owner: OwnerId,
    class: u32,
    position: [f32; 3],
}

pub(super) fn tick(engine: &mut Engine, now_ms: u32) {
    let Some(mission) = &mut engine.loaded else {
        return;
    };
    let world = &engine.world;
    let passenger = mission.boarding.map(|boarding| boarding.hero.handle);
    let player_owner = mission
        .local_hero
        .and_then(|hero| identity_metadata(world, hero).ok()?.owner_id);
    let actors: Vec<_> = mission
        .control_device_tables
        .iter()
        .filter_map(|table| {
            if table.node_provider_depletion_marked || passenger == Some(table.handle) {
                return None;
            }
            let draft = mission.object_drafts.get(table.original_id?.0 as usize)?;
            let class = draft.unit_dat_header_flags?;
            // Terrain+0x17340 enumerates static and animated objects (mask 0x18).
            // iron3d+0x91de0 also drops the two fixed scenery classes.
            if !is_radar_actor(class) {
                return None;
            }
            registration_sequence(world, table.handle).ok()??;
            Some(Actor {
                table,
                owner: identity_metadata(world, table.handle).ok()?.owner_id?,
                class,
                position: transform_state(world, table.handle)
                    .ok()?
                    .position
                    .map(f32::from_bits),
            })
        })
        .collect();
    let radar = &mut mission.radar;
    radar.contacts.clear();
    radar.scans.retain(|handle, _| {
        registration_sequence(world, *handle)
            .ok()
            .flatten()
            .is_some()
    });
    for actor in &actors {
        let Some(antenna) = antenna(actor.table) else {
            continue;
        };
        let scan = radar.scans.entry(actor.table.handle).or_default();
        let now = now_ms as f32;
        if scan.deadline.is_none_or(|deadline| now > deadline) {
            scan.deadline = Some(now + antenna.period_ms);
            scan.targets.clear();
            for target in &actors {
                if actor.table.handle == target.table.handle {
                    continue;
                }
                if target.class == HERO_UNIT_CLASS && player_owner == Some(target.owner) {
                    continue;
                }
                let offset =
                    std::array::from_fn(|axis| target.position[axis] - actor.position[axis]);
                if falloff(offset, antenna.range).is_some_and(|loss| {
                    signature(target.table)
                        .is_some_and(|signal| received(loss, antenna.channels, signal))
                }) {
                    scan.targets.push(target.table.handle);
                }
            }
        }
        radar
            .contacts
            .extend(scan.targets.iter().map(|&target| (actor.owner, target)));
    }
}

fn is_radar_actor(class: u32) -> bool {
    class & (crate::autodemo::MOBILE_UNIT | UNIT_DAT_CONTROL_CLASS_HIGH_BIT) != 0
        && !matches!(class, 0x8000_1000 | 0x8000_2000)
        || class == crate::projectile::ANIMAL_UNIT_CLASS
}

struct Antenna {
    range: f32,
    period_ms: f32,
    channels: [f64; 3],
}

fn antenna(table: &MissionControlDeviceTableState) -> Option<Antenna> {
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        return None;
    };
    // Control+0x2d5cb stores the last device created by factory 8.
    let device = devices
        .iter()
        .rev()
        .find(|device| device.factory_tag == 8)?;
    let provider = control_device_provider_value(table, device).ok()?;
    if device.native_word_50_bits? == 0 || provider == 0.0 {
        return None;
    }
    let coeff = device.coefficient_bits?.map(f32::from_bits);
    let multiplier = f32::from_bits(device.multiplier_bits?);
    let [range, period_ms] = [coeff[3], coeff[4]];
    (range > 0.0 && range.is_finite() && period_ms.is_finite()).then_some(Antenna {
        range,
        period_ms,
        channels: [coeff[0], coeff[1], coeff[2]]
            .map(|gain| f64::from(gain) * f64::from(provider) * f64::from(multiplier)),
    })
}

fn signature(table: &MissionControlDeviceTableState) -> Option<[f32; 3]> {
    let base = table
        .owner_profile
        .as_ref()?
        .load_projection
        .as_ref()
        .ok()?;
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        return None;
    };
    // The query order is Control selectors 0x45, 0x43, 0x44.
    let mut values = [
        f32::from_bits(base.aggregate_538_bits),
        f32::from_bits(base.aggregate_530_bits)
            * f32::from_bits(table.current_output_rate_5dc_bits),
        f32::from_bits(base.aggregate_534_bits)
            * f32::from_bits(table.current_output_rate_5e0_bits),
    ];
    for device in devices
        .iter()
        .rev()
        .filter(|device| device.descriptor.tag == 10)
    {
        let coefficients = device.coefficient_bits?.map(f32::from_bits);
        let state = f64::from(control_device_provider_value(table, device).ok()?);
        let multiplier = f64::from(f32::from_bits(device.multiplier_bits?));
        for (value, &gain) in values.iter_mut().zip(&coefficients[..3]) {
            if *value <= 0.0 {
                continue;
            }
            // Control+0x2bb40 attenuates each channel with the tag-10 getter.
            let mut factor = (1.0 - f64::from(gain) * state * multiplier).max(0.0) as f32;
            if device.native_word_50_bits == Some(0x1000) {
                factor *= (1.0 - coefficients[3]).max(0.0);
            }
            *value *= factor;
        }
    }
    Some(values)
}

fn falloff(offset: [f32; 3], range: f32) -> Option<f32> {
    let squared = offset
        .map(|d| f64::from(d).powi(2))
        .into_iter()
        .sum::<f64>();
    let range = f64::from(range);
    (squared.sqrt() < range).then(|| (1.0 - squared / (range * range)) as f32)
}

fn received(falloff: f32, gains: [f64; 3], signal: [f32; 3]) -> bool {
    gains
        .into_iter()
        .zip(signal)
        .any(|(gain, value)| gain * f64::from(value) * f64::from(falloff) >= 1.0)
}

#[cfg(test)]
mod tests {
    use super::{falloff, received};

    #[test]
    fn native_scan_uses_strict_3d_range_and_an_independent_threshold_per_channel() {
        assert_eq!(falloff([0.0, 0.0, 100.0], 100.0), None);
        let near = falloff([0.0, 0.0, 60.0], 100.0).unwrap();
        let far = falloff([0.0, 0.0, 80.0], 100.0).unwrap();
        assert!(received(near, [1.0; 3], [2.0, 0.0, 0.0]));
        assert!(!received(far, [1.0; 3], [2.0; 3]));
        assert!(received(far, [1.0; 3], [0.0, 3.0, 0.0]));
        assert!(received(far, [1.0; 3], [0.0, 0.0, 3.0]));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn stock_neutral_warbot_appears_and_expires_on_the_hero_radar_clock() {
        use crate::{
            create, frame, load_gameplay_mission, loaded_mission_control_device_tables,
            satellite_contacts::{landscape_extent, visible_units},
            starting_cockpit, EngineServices, MissionMode, MissionRequest, MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
        use fparkan_world::{
            handle_by_original_id, identity_metadata, set_transform, transform_state,
            OriginalObjectId,
        };
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        let hero = starting_cockpit(&engine).unwrap();
        let extent = landscape_extent(&engine).unwrap();
        let target = handle_by_original_id(&engine.world, OriginalObjectId(11)).unwrap();
        let original = transform_state(&engine.world, hero.handle).unwrap();
        let owner = identity_metadata(&engine.world, hero.handle)
            .unwrap()
            .owner_id
            .unwrap();
        let table = loaded_mission_control_device_tables(&engine)
            .unwrap()
            .iter()
            .find(|table| table.handle == hero.handle)
            .expect("hero Control table");
        let period = super::antenna(table).expect("stock hero radar").period_ms as u32;
        assert!(period > 0);
        let seen = |engine: &crate::Engine| {
            engine
                .loaded
                .as_ref()
                .unwrap()
                .radar
                .contains(owner, target)
        };
        frame(&mut engine, 0).unwrap();
        assert!(!seen(&engine));

        let mut near = original;
        near.position = transform_state(&engine.world, target).unwrap().position;
        near.position[0] = (f32::from_bits(near.position[0]) - 5.0).to_bits();
        set_transform(&mut engine.world, hero.handle, near).unwrap();
        frame(&mut engine, period).unwrap();
        assert!(!seen(&engine));
        frame(&mut engine, period + 1).unwrap();
        assert!(seen(&engine));
        assert!(visible_units(&engine, hero, extent, None).any(|mark| mark.tint == [160; 3]));

        set_transform(&mut engine.world, hero.handle, original).unwrap();
        frame(&mut engine, period * 2 + 1).unwrap();
        assert!(seen(&engine));
        frame(&mut engine, period * 2 + 2).unwrap();
        assert!(!seen(&engine));
    }
}
