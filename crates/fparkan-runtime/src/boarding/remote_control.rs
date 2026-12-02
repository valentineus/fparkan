//! The command-post link to a friendly warbot's cockpit.

use super::{has_working_pilot_control, start_warbot_control};
use crate::{
    component_cockpit,
    strategic_roster::warbot_rows,
    strategic_view::{command_post, CommandPost},
    Engine, PlayerWeapons, StartingCockpit,
};
use fparkan_world::{identity_metadata, ObjectHandle};

/// Which operator fires while the player drives from the command post.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RemoteWarbotControl {
    /// The player pilots the chassis and fires the weapons.
    Manual,
    /// The player drives while the automatic gunner aims and fires.
    AutoGunner,
}

fn remote_cockpit(
    engine: &Engine,
    hero: StartingCockpit,
    target: ObjectHandle,
) -> Option<StartingCockpit> {
    let mission = engine.loaded.as_ref()?;
    if mission.boarding.is_some()
        || !matches!(command_post(engine, hero), Some(CommandPost::Bunker(_)))
        || !warbot_rows(engine, hero)
            .iter()
            .any(|row| row.handle == target && row.selectable)
        || mission
            .unit_patrol
            .as_ref()
            .is_some_and(|patrol| patrol.is_leaving_factory(target))
    {
        return None;
    }
    let table = mission
        .control_device_tables
        .iter()
        .find(|table| table.handle == target)?;
    if !has_working_pilot_control(table) {
        return None;
    }
    let id = identity_metadata(&engine.world, target).ok()?.original_id?;
    component_cockpit(mission, id.0 as usize, target)
}

/// Whether the selected friendly warbot has a usable manual-control cockpit.
#[must_use]
pub fn can_control_warbot_remotely(
    engine: &Engine,
    hero: StartingCockpit,
    target: ObjectHandle,
) -> bool {
    remote_cockpit(engine, hero, target).is_some()
}

/// Lets the hero drive a warbot from the bunker in the chosen weapon mode.
pub fn control_warbot_remotely(
    engine: &mut Engine,
    hero: StartingCockpit,
    target: ObjectHandle,
    mode: RemoteWarbotControl,
) -> Option<StartingCockpit> {
    let cockpit = remote_cockpit(engine, hero, target)?;
    if let Some(patrol) = engine
        .loaded
        .as_mut()?
        .unit_patrol
        .as_mut()
        .filter(|_| mode == RemoteWarbotControl::Manual)
    {
        patrol.release_orders_for_manual_control(target);
    }
    start_warbot_control(engine, hero, cockpit, Some(mode));
    Some(cockpit)
}

/// The active remote gunner's ammunition, charge and firing phases.
#[must_use]
pub fn remote_auto_gunner_weapons(engine: &Engine) -> Option<&PlayerWeapons> {
    let boarding = engine.loaded.as_ref()?.boarding?;
    if boarding.controls_weapons() {
        return None;
    }
    engine
        .autodemo_combat
        .as_ref()?
        .weapons(boarding.cockpit.handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        create, disembark_warbot, frame, frame_with_player_motion, load_gameplay_mission,
        plan_player_motion, starting_cockpit, strategic_orders, AutoDemoCombatEvent,
        EngineServices, MissionMode, MissionRequest, MissionStartupInput, PlayerMotion,
    };
    use fparkan_vfs::DirectoryVfs;
    use fparkan_world::transform_state;
    use std::sync::Arc;

    fn stock_fortresses() -> Engine {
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
        engine
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_fortresses_drives_the_warbot_without_moving_the_hero() {
        let mut engine = stock_fortresses();
        let hero = starting_cockpit(&engine).unwrap();
        let actor = warbot_rows(&engine, hero)[0].handle;
        let hero_pose = transform_state(&engine.world, hero.handle).unwrap();
        let vehicle_pose = transform_state(&engine.world, actor).unwrap();
        assert!(crate::boarding::vehicle_interaction_distance_sq(
            hero_pose.position.map(f32::from_bits),
            vehicle_pose.position.map(f32::from_bits)
        )
        .is_none());
        assert!(strategic_orders::stand(&mut engine, hero, actor));
        let vehicle =
            control_warbot_remotely(&mut engine, hero, actor, RemoteWarbotControl::Manual).unwrap();
        assert_eq!(vehicle.handle, actor);
        assert_eq!(warbot_rows(&engine, hero)[0].order_label, 0x1824);
        for time in [100, 200, 300, 400, 500] {
            let motion = plan_player_motion(
                &engine,
                vehicle,
                PlayerMotion {
                    movement: [0.0, 1.0],
                    delta_seconds: 0.1,
                    ..PlayerMotion::default()
                },
            )
            .unwrap()
            .unwrap();
            frame_with_player_motion(&mut engine, time, vehicle, motion, false).unwrap();
        }
        assert_ne!(
            transform_state(&engine.world, actor).unwrap().position,
            vehicle_pose.position
        );
        assert_eq!(
            transform_state(&engine.world, hero.handle).unwrap(),
            hero_pose
        );
        assert_eq!(disembark_warbot(&mut engine).unwrap(), Some(hero));
        assert_eq!(
            transform_state(&engine.world, hero.handle).unwrap(),
            hero_pose
        );
        assert!(crate::player_vehicle(&engine).is_none());
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_fortresses_auto_gunner_uses_live_ammunition_and_retains_the_order() {
        let mut engine = stock_fortresses();
        let hero = starting_cockpit(&engine).unwrap();
        let actor = warbot_rows(&engine, hero)[0].handle;
        let initial = transform_state(&engine.world, actor).unwrap();
        assert!(strategic_orders::stand(&mut engine, hero, actor));
        assert!(
            control_warbot_remotely(&mut engine, hero, actor, RemoteWarbotControl::AutoGunner)
                .is_some()
        );
        let rounds = |engine: &Engine| -> u32 {
            remote_auto_gunner_weapons(engine)
                .unwrap()
                .indicators()
                .filter_map(|indicator| indicator.rounds)
                .sum()
        };
        let before = rounds(&engine);
        for tick in 0..=60 * 210 {
            let result = frame(&mut engine, tick * 1000 / 60).unwrap();
            if result.autodemo_combat_events.iter().any(|event| {
                matches!(event, AutoDemoCombatEvent::Shot { shooter, .. } if *shooter == actor)
            }) {
                assert!(rounds(&engine) < before);
                assert_eq!(warbot_rows(&engine, hero)[0].order_label, 0x1827);
                assert_eq!(transform_state(&engine.world, actor).unwrap(), initial);
                assert_eq!(disembark_warbot(&mut engine).unwrap(), Some(hero));
                assert!(remote_auto_gunner_weapons(&engine).is_none());
                return;
            }
        }
        panic!("the stock defenders never opened fire with the auto gunner active");
    }
}
