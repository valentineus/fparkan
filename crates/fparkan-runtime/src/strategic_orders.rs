//! Orders issued by the player from the strategic warbot panel.

use crate::{strategic_roster::warbot_rows, unit_patrol::UnitPatrol, Engine, StartingCockpit};
use fparkan_world::ObjectHandle;

/// Stops the selected warbot and clears its outstanding movement orders.
pub fn stand(engine: &mut Engine, cockpit: StartingCockpit, actor: ObjectHandle) -> bool {
    issue(engine, cockpit, actor, None)
}

/// Replaces the selected warbot's order with the confirmed sequence of world points.
pub fn follow_route(
    engine: &mut Engine,
    cockpit: StartingCockpit,
    actor: ObjectHandle,
    points: &[[f32; 2]],
) -> bool {
    if points.is_empty() || !points.iter().flatten().all(|value| value.is_finite()) {
        return false;
    }
    issue(engine, cockpit, actor, Some(points.to_vec()))
}

fn issue(
    engine: &mut Engine,
    cockpit: StartingCockpit,
    actor: ObjectHandle,
    route: Option<Vec<[f32; 2]>>,
) -> bool {
    if !warbot_rows(engine, cockpit)
        .iter()
        .any(|row| row.handle == actor && row.selectable)
    {
        return false;
    }
    let Some(mission) = engine.loaded.as_mut() else {
        return false;
    };
    mission
        .unit_patrol
        .get_or_insert_with(UnitPatrol::scripted)
        .command_order(&engine.world, actor, route);
    true
}
