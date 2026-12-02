//! The strategic card's delayed destruction of a friendly warbot.

use crate::{strategic_roster::warbot_rows, Engine, ObjectHandle, StartingCockpit};
use fparkan_world::transform_state;

#[derive(Clone, Copy)]
pub(crate) struct ArmedWarbot {
    handle: ObjectHandle,
    armed_at_ms: u32,
}

impl ArmedWarbot {
    fn due(self, now_ms: u32) -> bool {
        // iron3d+0x75b2c compares elapsed seconds strictly against 0.6f.
        now_ms.wrapping_sub(self.armed_at_ms) as i32 > 600
    }
}

/// Arms the selected friendly warbot. Repeated clicks leave its timer alone.
pub fn arm_warbot_self_destruct(
    engine: &mut Engine,
    cockpit: StartingCockpit,
    target: ObjectHandle,
    now_ms: u32,
) -> bool {
    if warbot_self_destruct_armed(engine, target)
        || !warbot_rows(engine, cockpit)
            .iter()
            .any(|row| row.handle == target && row.selectable)
    {
        return false;
    }
    let Some(mission) = &mut engine.loaded else {
        return false;
    };
    mission.self_destructs.push(ArmedWarbot {
        handle: target,
        armed_at_ms: now_ms,
    });
    true
}

/// Whether the card should show the armed button for this warbot.
pub fn warbot_self_destruct_armed(engine: &Engine, target: ObjectHandle) -> bool {
    engine.loaded.as_ref().is_some_and(|mission| {
        mission
            .self_destructs
            .iter()
            .any(|armed| armed.handle == target)
    })
}

pub(crate) fn tick(engine: &mut Engine, now_ms: u32) -> bool {
    let Some(mission) = &mut engine.loaded else {
        return false;
    };
    if mission.self_destructs.is_empty() {
        return false;
    }
    let mut armed_warbots = std::mem::take(&mut mission.self_destructs);
    let mut destroyed = false;
    armed_warbots.retain(|armed| {
        if transform_state(&engine.world, armed.handle).is_err() {
            return false;
        }
        if !armed.due(now_ms) {
            return true;
        }
        match super::destroy(engine, armed.handle) {
            Ok(()) => destroyed = true,
            Err(reason) => eprintln!(
                "warbot_self_destruct_failed object={:?} reason={reason:?}",
                armed.handle
            ),
        }
        false
    });
    if let Some(mission) = &mut engine.loaded {
        mission.self_destructs = armed_warbots;
    }
    destroyed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        collect_unit_destruction_effects, create, frame, load_gameplay_mission, starting_cockpit,
        take_unit_destruction_effects, EngineServices, MissionMode, MissionRequest,
        MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_fortresses_self_destructs_the_selected_warbot_after_600_ms() {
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
        collect_unit_destruction_effects(&mut engine);
        let hero = starting_cockpit(&engine).unwrap();
        let rows = warbot_rows(&engine, hero);
        let target = rows[0].handle;
        let next = rows[1].handle;
        assert!(arm_warbot_self_destruct(&mut engine, hero, target, 100));
        assert!(!arm_warbot_self_destruct(&mut engine, hero, target, 300));
        frame(&mut engine, 99).unwrap();
        frame(&mut engine, 700).unwrap();
        assert!(warbot_self_destruct_armed(&engine, target));
        assert_eq!(warbot_rows(&engine, hero)[0].handle, target);
        assert!(take_unit_destruction_effects(&mut engine).is_empty());

        let snapshot = frame(&mut engine, 701).unwrap().snapshot;
        assert!(!snapshot
            .transforms
            .iter()
            .any(|(handle, _)| *handle == target));
        assert_eq!(warbot_rows(&engine, hero)[0].handle, next);
        assert!(!warbot_self_destruct_armed(&engine, target));
        assert_eq!(take_unit_destruction_effects(&mut engine).len(), 1);
        frame(&mut engine, 800).unwrap();
        assert!(take_unit_destruction_effects(&mut engine).is_empty());
    }
}
