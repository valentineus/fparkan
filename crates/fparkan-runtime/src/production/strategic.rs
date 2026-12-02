use super::{
    batch::factory_depleted, clear_factory_demand, loaded_production, owned_factories,
    player_owner, production_error, recent_schemes_for_plant, schemes_for_plant,
};
use crate::{
    factory_project_root,
    warbot_stats::{stats_from_table, WarbotStats},
    Engine, EngineError, StartingCockpit,
};
use fparkan_world::{identity_metadata, registration_sequence, ObjectHandle};

/// Stops the active order and ends any repeating production at the factory.
pub fn cancel_clan_factory_order(
    engine: &mut Engine,
    cockpit: StartingCockpit,
    plant: ObjectHandle,
) -> Result<(), EngineError> {
    let owner = player_owner(&engine.world, cockpit)?;
    if !identity_metadata(&engine.world, plant).is_ok_and(|meta| meta.owner_id == Some(owner)) {
        return Err(production_error(
            "selected factory no longer belongs to the player's clan",
        ));
    }
    let (Some(mission), Some(production)) = (&mut engine.loaded, &mut engine.production) else {
        return Err(production_error("mission has no factory production"));
    };
    let order = production
        .pending
        .iter()
        .position(|order| order.plant == plant && order.owner == owner);
    let batch = production
        .batches
        .iter()
        .position(|batch| batch.plant == plant && batch.owner == owner);
    if order.is_none() && batch.is_none() {
        return Err(production_error("factory has no active order to cancel"));
    }
    if let Some(index) = order {
        if production.pending[index].paid.is_some() {
            clear_factory_demand(mission, plant)?.current_ore_bits = 0;
        }
        production.pending.remove(index);
    }
    if let Some(index) = batch {
        production.batches.remove(index);
    }
    Ok(())
}

/// Places a compatible prepared project in the selected factory's recent list.
pub fn remember_strategic_factory_project(
    engine: &mut Engine,
    cockpit: StartingCockpit,
    plant: ObjectHandle,
    scheme: usize,
) -> Result<(), EngineError> {
    let index = super::player_factory_index(engine, cockpit, Some(plant))?;
    let owner = player_owner(&engine.world, cockpit)?;
    let (mission, production) = loaded_production(engine)?;
    if !production.player_project(scheme)
        || !schemes_for_plant(mission, production, index).any(|(id, _)| id == scheme)
    {
        return Err(production_error(
            "project is incompatible with the selected factory",
        ));
    }
    let production = engine.production.as_mut().expect("loaded production");
    let history = production
        .transferred_projects
        .entry((index, owner.0))
        .or_default();
    history.retain(|&id| id != scheme);
    history.insert(0, scheme);
    history.truncate(fparkan_assets::factory_projects::PROJECT_SLOTS);
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactoryPanelPlant {
    pub handle: ObjectHandle,
    pub label_id: u32,
    pub free_minds: u32,
    pub progress: Option<u8>,
    pub batch: bool,
    pub active_project: Option<usize>,
    pub free_build: bool,
    pub projects: Vec<usize>,
}

pub fn factory_panel_plants(
    engine: &Engine,
    cockpit: StartingCockpit,
    now_ms: u32,
) -> Vec<FactoryPanelPlant> {
    let Ok((mission, production)) = loaded_production(engine) else {
        return Vec::new();
    };
    let Ok(owner) = player_owner(&engine.world, cockpit) else {
        return Vec::new();
    };
    let free_minds = production.free_minds(&engine.world, mission, owner);
    let mut plants: Vec<_> = owned_factories(&engine.world, mission, production, owner)
        .filter_map(|(index, handle, free_build)| {
            if factory_depleted(mission, handle) {
                return None;
            }
            let sequence = registration_sequence(&engine.world, handle).ok()??;
            let root = &mission.object_drafts[index]
                .unit_components
                .first()?
                .resource_raw;
            let size = crate::unit_size_class::classify(3, root);
            let label = crate::strategic_map_readout::building_label(super::PLANT_CLASS, size);
            let order = production
                .pending
                .iter()
                .find(|order| order.plant == handle && order.owner == owner);
            let batch = production
                .batches
                .iter()
                .find(|batch| batch.plant == handle && batch.owner == owner);
            let active_project = order
                .map(|order| order.scheme)
                .or_else(|| batch.map(|batch| batch.scheme))
                .filter(|&scheme| production.player_project(scheme));
            let progress = order.map(|order| {
                let time = ratio(
                    now_ms.wrapping_sub(order.start_ms) as f32,
                    order.duration_ms as f32,
                );
                let collected = order.paid.as_ref().map_or(1.0, |paid| {
                    ratio(paid.collected.ore, paid.cost.ore)
                        .min(ratio(paid.collected.power, paid.cost.power))
                });
                (time.min(collected) * 100.0).round_ties_even() as u8
            });
            let projects = recent_schemes_for_plant(mission, production, index, owner)
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            Some((
                sequence,
                FactoryPanelPlant {
                    handle,
                    label_id: label,
                    free_minds,
                    progress,
                    batch: batch.is_some(),
                    active_project,
                    free_build,
                    projects,
                },
            ))
        })
        .collect();
    plants.sort_unstable_by_key(|(sequence, _)| *sequence);
    plants.into_iter().map(|(_, plant)| plant).collect()
}

fn ratio(amount: f32, target: f32) -> f32 {
    if target <= 0.0 {
        1.0
    } else {
        (amount / target).clamp(0.0, 1.0)
    }
}

pub struct FactoryPanelProject {
    pub prefix: [char; 3],
    pub label_id: u32,
    pub stats: WarbotStats,
}

pub fn factory_panel_project(
    engine: &Engine,
    scheme: usize,
    current_factory: Option<ObjectHandle>,
) -> Option<FactoryPanelProject> {
    let (mission, production) = loaded_production(engine).ok()?;
    let root = factory_project_root(engine, scheme)?;
    let draft = &mission.object_drafts[root];
    let (role, label_id) = match draft.unit_dat_header_flags? {
        0x0100_2000 => ('T', 0x1838),
        0x0100_4000 => ('B', 0x1839),
        0x0100_8000 => ('W', 0x183a),
        0x0101_0000 => ('C', 0x183b),
        _ => return None,
    };
    let size = crate::unit_size_class::classify(4, &draft.unit_components.first()?.resource_raw);
    let chassis = mission
        .unit_chassis_flags
        .get(&(root as u32))
        .and_then(|flags| flags.chassis_type)
        .unwrap_or(0);
    let prefix = crate::strategic_roster::unit_prefix(size, chassis, role);
    let order_controls = current_factory.and_then(|plant| {
        let order = production
            .pending
            .iter()
            .find(|order| order.plant == plant && order.scheme == scheme)?;
        order.design.as_ref().map(|(_, controls)| controls)
    });
    let stats = stats_from_table(order_controls.or_else(|| production.controls.get(&root))?);
    Some(FactoryPanelProject {
        prefix,
        label_id,
        stats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires licensed mission resources"]
    fn stock_factory_panel_tracks_player_order_and_reserved_mind() {
        use crate::{
            create, load_gameplay_mission, order_clan_factory_scheme, starting_cockpit,
            EngineServices, MissionMode, MissionRequest, MissionStartupInput,
        };
        use fparkan_vfs::DirectoryVfs;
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
        let cockpit = starting_cockpit(&engine).unwrap();
        let plants = factory_panel_plants(&engine, cockpit, 0);
        assert_eq!(plants.len(), 1);
        let plant = &plants[0];
        assert_eq!(plant.label_id, 0x17a3);
        assert_eq!(plant.free_minds, 3);
        assert!(plant.progress.is_none());
        let scheme = plant.projects[0];
        assert!(factory_panel_project(&engine, scheme, None).is_some());
        let duration =
            order_clan_factory_scheme(&mut engine, cockpit, plant.handle, scheme, 100).unwrap();
        let pending = factory_panel_plants(&engine, cockpit, 100 + duration / 2);
        assert_eq!(pending[0].free_minds, 2);
        assert_eq!(pending[0].progress, Some(50));
        assert_eq!(pending[0].active_project, Some(scheme));
        let production = engine.production.as_mut().unwrap();
        let order = production.pending.front_mut().unwrap();
        let mut controls = production.controls[&order.slot].clone();
        let speed = 12.5_f32;
        controls.owner_profile.as_mut().unwrap().current_words[7] = speed.to_bits();
        order.design = Some((Vec::new(), controls));
        assert_eq!(
            factory_panel_project(&engine, scheme, Some(plant.handle))
                .unwrap()
                .stats
                .speed,
            Some(speed)
        );
        assert_ne!(
            factory_panel_project(&engine, scheme, None)
                .unwrap()
                .stats
                .speed,
            Some(speed)
        );

        cancel_clan_factory_order(&mut engine, cockpit, plant.handle).unwrap();
        let idle = factory_panel_plants(&engine, cockpit, 100 + duration / 2);
        assert_eq!(idle[0], *plant);
        assert!(cancel_clan_factory_order(&mut engine, cockpit, plant.handle).is_err());
        assert_eq!(
            order_clan_factory_scheme(&mut engine, cockpit, plant.handle, scheme, 100 + duration)
                .unwrap(),
            duration
        );
        let other = plant.projects[1];
        remember_strategic_factory_project(&mut engine, cockpit, plant.handle, other).unwrap();
        let after_transfer = factory_panel_plants(&engine, cockpit, 100 + duration);
        assert_eq!(after_transfer[0].projects, [other, scheme]);
        assert_eq!(after_transfer[0].free_minds, 2);
        assert_eq!(after_transfer[0].active_project, Some(scheme));
        assert!(engine
            .production
            .as_ref()
            .unwrap()
            .pending
            .iter()
            .all(|order| {
                order.slot == engine.production.as_ref().unwrap().slot_starts[scheme]
            }));

        cancel_clan_factory_order(&mut engine, cockpit, plant.handle).unwrap();
        let states = &mut engine.loaded.as_mut().unwrap().ai_startup_states;
        let ai_index = states
            .iter()
            .position(|state| state.clan_index == 0)
            .unwrap();
        let startup = &mut states[ai_index];
        let capacity = startup.record_slots.len();
        let extra_slots = startup.record_slots.split_off(capacity - 2);
        let started = 100 + duration;
        let time = super::super::start_clan_factory_batch(
            &mut engine,
            cockpit,
            plant.handle,
            scheme,
            started,
        )
        .unwrap();
        assert!(factory_panel_plants(&engine, cockpit, started)[0].batch);
        assert!(
            order_clan_factory_scheme(&mut engine, cockpit, plant.handle, other, started).is_err()
        );

        let completed_at = (started..=started + time + 1_000)
            .step_by(100)
            .find(|&now| {
                super::super::tick_production(&mut engine, now)
                    .unwrap()
                    .is_some()
            })
            .expect("initial batch order releases its machine");
        let full = &factory_panel_plants(&engine, cockpit, completed_at)[0];
        assert!(full.batch);
        assert_eq!(full.active_project, Some(scheme));
        assert_eq!(full.free_minds, 0);
        assert_eq!(full.progress, None);

        engine.loaded.as_mut().unwrap().ai_startup_states[ai_index]
            .record_slots
            .extend(extra_slots);
        super::super::tick_production(&mut engine, completed_at + 100).unwrap();
        let queue = engine.production.as_ref().unwrap();
        assert_eq!(queue.pending.len(), 1);
        let start_slot = queue.slot_starts[scheme];
        assert!(
            (start_slot..start_slot + super::super::RESERVE_SLOTS).contains(&queue.pending[0].slot)
        );
        assert_eq!(queue.pending[0].owner, fparkan_world::OwnerId(0));
        assert!(factory_panel_plants(&engine, cockpit, completed_at + 100)[0].batch);

        cancel_clan_factory_order(&mut engine, cockpit, plant.handle).unwrap();
        super::super::tick_production(&mut engine, completed_at + 200).unwrap();
        let stopped = &factory_panel_plants(&engine, cockpit, completed_at + 200)[0];
        assert!(!stopped.batch);
        assert_eq!(stopped.active_project, None);
        assert_eq!(stopped.progress, None);
    }
}
