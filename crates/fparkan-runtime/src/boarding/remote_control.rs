//! The command-post link to a friendly warbot's cockpit.

use super::{has_working_pilot_control, start_player_control};
use crate::{
    component_cockpit,
    hero_look::HeroLook,
    strategic_roster::warbot_rows,
    strategic_view::{command_post, CommandPost},
    Engine, EngineError, PlayerWeapons, StartingCockpit,
};
use fparkan_world::{identity_metadata, ObjectHandle};

/// Which systems the player operates from a warbot cockpit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RemoteWarbotControl {
    /// The player pilots the chassis and fires the weapons.
    Manual,
    /// The player drives while the automatic gunner aims and fires.
    AutoGunner,
    /// The player watches while the autonomous controller drives and fires.
    Autopilot,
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

/// Opens a warbot cockpit from the bunker in the chosen control mode.
pub fn control_warbot_remotely(
    engine: &mut Engine,
    hero: StartingCockpit,
    target: ObjectHandle,
    mode: RemoteWarbotControl,
) -> Result<Option<StartingCockpit>, EngineError> {
    let Some(cockpit) = remote_cockpit(engine, hero, target) else {
        return Ok(None);
    };
    let look = HeroLook::for_cockpit(engine, cockpit, hero)?;
    if let Some(patrol) = engine
        .loaded
        .as_mut()
        .and_then(|mission| mission.unit_patrol.as_mut())
        .filter(|_| mode == RemoteWarbotControl::Manual)
    {
        patrol.release_orders_for_manual_control(target);
    }
    start_player_control(engine, hero, cockpit, Some(mode), None, look);
    Ok(Some(cockpit))
}

/// The active control mode of a warbot linked to the command post.
#[must_use]
pub fn remote_warbot_control(engine: &Engine) -> Option<RemoteWarbotControl> {
    let boarding = engine.loaded.as_ref()?.boarding?;
    (boarding.remote && boarding.turret.is_none()).then_some(boarding.control_mode)
}

/// The active control mode of a warbot, aboard or through a remote link.
#[must_use]
pub fn warbot_control_mode(engine: &Engine) -> Option<RemoteWarbotControl> {
    let boarding = engine.loaded.as_ref()?.boarding?;
    boarding.turret.is_none().then_some(boarding.control_mode)
}

/// Switches the current warbot without re-entering its cockpit or replacing its order.
pub fn cycle_warbot_control(
    engine: &mut Engine,
    manual_weapons: Option<&mut PlayerWeapons>,
) -> Option<RemoteWarbotControl> {
    use RemoteWarbotControl::{AutoGunner, Autopilot, Manual};

    let boarding = engine.loaded.as_mut()?.boarding.as_mut()?;
    if boarding.turret.is_some() {
        return None;
    }
    let mode = match boarding.control_mode {
        Manual => AutoGunner,
        AutoGunner => Autopilot,
        Autopilot => Manual,
    };
    if let Some((manual, automatic)) = manual_weapons.zip(
        engine
            .autodemo_combat
            .as_mut()
            .and_then(|combat| combat.weapons_mut(boarding.cockpit.handle)),
    ) {
        if boarding.control_mode == Manual {
            automatic.adopt_cycle_from(manual);
        } else if mode == Manual {
            manual.adopt_cycle_from(automatic);
        }
    }
    boarding.control_mode = mode;
    Some(mode)
}

/// The active warbot's automatic weapons, ammunition, charge and firing phases.
#[must_use]
pub fn remote_automatic_weapons(engine: &Engine) -> Option<&PlayerWeapons> {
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
pub(super) mod tests {
    use super::*;
    use crate::{
        create, disembark_warbot, frame, frame_with_player_motion, load_gameplay_mission,
        plan_player_motion, starting_cockpit, strategic_orders, AutoDemoCombatEvent,
        EngineServices, MissionMode, MissionRequest, MissionStartupInput, PlayerMotion,
    };
    use fparkan_vfs::DirectoryVfs;
    use fparkan_world::transform_state;
    use std::sync::Arc;

    pub(in crate::boarding) fn stock_fortresses() -> Engine {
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
    fn licensed_fortresses_camera_uses_the_control_row_without_point_names() {
        let mut engine = stock_fortresses();
        let mission = engine.loaded.as_mut().unwrap();
        for (object, origin, direction, x) in [(17, 11, 8, 0), (19, 8, 7, 0x8000_0000)] {
            let table = &mission.control_device_tables[object];
            let handle = table.handle;
            let camera = component_cockpit(mission, object, handle).unwrap();
            assert_eq!((camera.component_index, camera.node_index), (7, origin));
            assert_eq!(camera.node_point.map(f32::to_bits), [x, 0, 0]);
            let controls = &mut mission.mission_assets.object_component_controls[object];
            let control = controls[7].as_mut().unwrap();
            let points = &control.point_list.as_ref().unwrap().points;
            assert_eq!(control.timeline_rows[1].raw_parameters[..2], [2, 3]);
            assert_eq!(points[3].raw_signed_field_04, direction);
            // CPT names live in a separate array. The two records and the
            // device binding are still the same after stripping these labels.
            for control in controls.iter_mut().flatten() {
                if let Some(list) = &mut control.point_list {
                    for point in &mut list.points {
                        point.name.fill(0);
                    }
                }
            }
            assert_eq!(component_cockpit(mission, object, handle), Some(camera));
        }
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
            control_warbot_remotely(&mut engine, hero, actor, RemoteWarbotControl::Manual)
                .unwrap()
                .unwrap();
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
                .unwrap()
                .is_some()
        );
        let rounds = |engine: &Engine| -> u32 {
            remote_automatic_weapons(engine)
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
                assert!(remote_automatic_weapons(&engine).is_none());
                return;
            }
        }
        panic!("the stock defenders never opened fire with the auto gunner active");
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_fortresses_autopilot_keeps_the_route_and_ignores_manual_drive() {
        let mut engine = stock_fortresses();
        let hero = starting_cockpit(&engine).unwrap();
        let actor = warbot_rows(&engine, hero)[0].handle;
        let hero_start = transform_state(&engine.world, hero.handle).unwrap();
        let start = transform_state(&engine.world, actor).unwrap();
        let extent = crate::satellite_contacts::landscape_extent(&engine).unwrap();
        // The left valley waypoint on the stock satellite map.
        let waypoint = [34.0, 62.0].map(|axis| axis * extent / 256.0);
        assert!(strategic_orders::follow_route(
            &mut engine,
            hero,
            actor,
            &[waypoint]
        ));
        let cockpit =
            control_warbot_remotely(&mut engine, hero, actor, RemoteWarbotControl::Autopilot)
                .unwrap()
                .unwrap();
        assert_eq!(warbot_rows(&engine, hero)[0].order_label, 0x1828);
        assert!(remote_automatic_weapons(&engine).is_some());
        for time in (0..=12_000).step_by(100) {
            assert!(plan_player_motion(
                &engine,
                cockpit,
                PlayerMotion {
                    movement: [-1.0, -1.0],
                    climb: 1.0,
                    mouse_x: 100.0,
                    mouse_y: 100.0,
                    delta_seconds: 0.1,
                    ..PlayerMotion::default()
                },
            )
            .unwrap()
            .is_none());
            frame(&mut engine, time).unwrap();
        }
        let from_waypoint = |position: [u32; 3]| {
            let [x, y, _] = position.map(f32::from_bits);
            (x - waypoint[0]).hypot(y - waypoint[1])
        };
        let current = transform_state(&engine.world, actor).unwrap();
        assert!(from_waypoint(current.position) < from_waypoint(start.position));
        let mut manual = crate::prepared_warbot_weapons(&engine)
            .find(|(index, _)| *index == cockpit.object_index)
            .unwrap()
            .1;
        let automatic_readout: Vec<_> = remote_automatic_weapons(&engine)
            .unwrap()
            .indicators()
            .collect();
        assert_eq!(
            cycle_warbot_control(&mut engine, Some(&mut manual)),
            Some(RemoteWarbotControl::Manual)
        );
        assert_eq!(manual.indicators().collect::<Vec<_>>(), automatic_readout);
        assert!(remote_automatic_weapons(&engine).is_none());
        assert!(plan_player_motion(
            &engine,
            cockpit,
            PlayerMotion {
                movement: [0.0, 1.0],
                delta_seconds: 0.1,
                ..PlayerMotion::default()
            },
        )
        .unwrap()
        .is_some());
        assert_eq!(warbot_rows(&engine, hero)[0].order_label, 0x1828);
        assert_eq!(
            cycle_warbot_control(&mut engine, Some(&mut manual)),
            Some(RemoteWarbotControl::AutoGunner)
        );
        assert_eq!(
            cycle_warbot_control(&mut engine, Some(&mut manual)),
            Some(RemoteWarbotControl::Autopilot)
        );
        assert_eq!(
            remote_warbot_control(&engine),
            Some(RemoteWarbotControl::Autopilot)
        );
        assert_eq!(disembark_warbot(&mut engine).unwrap(), Some(hero));
        assert_eq!(
            transform_state(&engine.world, hero.handle).unwrap(),
            hero_start
        );
        assert_eq!(warbot_rows(&engine, hero)[0].order_label, 0x1828);
    }
}
