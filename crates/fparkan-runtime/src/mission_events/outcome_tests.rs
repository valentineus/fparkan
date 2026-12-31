use crate::{
    create, frame, load_gameplay_mission, loaded_mission_script_outcome, starting_cockpit,
    AutoDemoCombatEvent, EngineServices, MissionMode, MissionNotice, MissionRequest,
    MissionScriptOutcome, MissionStartupInput,
};
use fparkan_vfs::DirectoryVfs;
use fparkan_world::{identity_metadata, transform_state, OriginalObjectId};
use std::sync::Arc;

#[test]
#[ignore = "requires licensed corpus"]
fn licensed_campaign_3_2_reports_loss_when_combat_removes_local_hero() {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/CAMPAIGN/CAMPAIGN.03/Mission.02/data.tma".into(),
            mode: MissionMode::SingleMission,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .unwrap();
    let hero = starting_cockpit(&engine).expect("local hero");
    let id = identity_metadata(&engine.world, hero.handle)
        .unwrap()
        .original_id;
    assert_eq!(id, Some(OriginalObjectId(17)));

    let mut destroyed_at = None;
    let mut failed_at = None;
    for tick in 1..=600 {
        let now = tick * 1000 / 60;
        let result = frame(&mut engine, now).unwrap();
        for event in &result.autodemo_combat_events {
            if matches!(event, AutoDemoCombatEvent::Destroyed { target, .. } if *target == hero.handle)
            {
                assert!(destroyed_at.replace(now).is_none(), "duplicate destruction");
            }
        }
        let failures = result.mission_event.as_ref().map_or(0, |event| {
            event
                .notices
                .iter()
                .filter(|&&notice| notice == MissionNotice::Failed)
                .count()
        });
        for _ in 0..failures {
            assert!(failed_at.replace(now).is_none(), "duplicate failure");
            assert!(transform_state(&engine.world, hero.handle).is_err());
            assert!(destroyed_at.is_some_and(|time| time <= now));
        }
    }
    assert!(destroyed_at.is_some(), "local hero was not destroyed");
    assert!(failed_at.is_some(), "mission did not report the loss");
    assert_eq!(
        loaded_mission_script_outcome(&engine),
        Some(MissionScriptOutcome::Failed)
    );
}
