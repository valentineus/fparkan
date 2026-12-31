//! Queue-clock schedules on the Rust clan clock and gameplay entry point.
//! No original-game timing is asserted here.

use super::ClanClocks;

#[test]
fn initial_queue_sample_shifts_the_next_clan_admission() {
    let (mut at_zero, mut at_sixteen) = (ClanClocks::default(), ClanClocks::default());
    let (mut zero_rng, mut sixteen_rng) = (1, 1);
    assert_eq!(at_zero.tick(0, 0, &mut zero_rng), Some(7));
    assert_eq!(at_sixteen.tick(0, 16, &mut sixteen_rng), Some(7));
    assert_eq!(zero_rng, sixteen_rng, "the initial jitter is identical");
    assert_eq!(
        at_zero.ticks().collect::<Vec<_>>(),
        at_sixteen.ticks().collect::<Vec<_>>()
    );
    assert_eq!(at_zero.clans[&0].deadline_ms, 7_041);
    assert_eq!(at_sixteen.clans[&0].deadline_ms, 7_057);

    let initial_rng = zero_rng;
    assert_eq!(at_zero.tick(0, 7_041, &mut zero_rng), None);
    assert_eq!(at_sixteen.tick(0, 7_041, &mut sixteen_rng), None);
    assert_eq!((zero_rng, sixteen_rng), (initial_rng, initial_rng));
    assert_eq!(at_zero.tick(0, 7_042, &mut zero_rng), Some(14));
    assert_eq!(at_sixteen.tick(0, 7_042, &mut sixteen_rng), None);
    assert_ne!(zero_rng, sixteen_rng);
    assert_eq!(at_sixteen.tick(0, 7_057, &mut sixteen_rng), None);
    assert_eq!(at_sixteen.tick(0, 7_058, &mut sixteen_rng), Some(14));
}

#[test]
#[ignore = "requires licensed mission resources (FPARKAN_CORPUS_PART1_ROOT)"]
fn licensed_gameplay_first_queue_sample_changes_next_clan_admission() {
    use crate::{
        create, frame, load_gameplay_mission, Engine, EngineServices, MissionMode, MissionRequest,
        MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;

    fn load() -> Engine {
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus root");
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

    fn ticks(engine: &Engine, clan: usize) -> (u64, u64) {
        engine
            .loaded
            .as_ref()
            .unwrap()
            .clan_ai_events
            .clock_ticks()
            .find_map(|(index, ticks, registrations)| {
                (index == clan).then_some((ticks, registrations))
            })
            .expect("clan clock exists")
    }

    let (mut at_zero, mut at_sixteen) = (load(), load());
    for engine in [&at_zero, &at_sixteen] {
        let loaded = engine.loaded.as_ref().unwrap();
        assert_eq!(loaded.mission_events.start_ms, 0);
        assert_eq!(
            loaded
                .script_bundles
                .iter()
                .find(|bundle| bundle.behavior_warm_start.is_some())
                .map(|bundle| bundle.clan_index),
            Some(0),
            "clan 0 must receive the first jitter"
        );
        assert_eq!(engine.ai_rng_state, 1);
    }
    frame(&mut at_zero, 0).unwrap();
    frame(&mut at_sixteen, 16).unwrap();
    assert_eq!(ticks(&at_zero, 0), ticks(&at_sixteen, 0));
    assert_eq!(ticks(&at_zero, 0).0, 1);
    assert_eq!(at_zero.ai_rng_state, at_sixteen.ai_rng_state);

    frame(&mut at_zero, 7_042).unwrap();
    frame(&mut at_sixteen, 7_042).unwrap();
    assert_eq!(ticks(&at_zero, 0).0, 2, "initial frame at 0");
    assert_eq!(ticks(&at_sixteen, 0).0, 1, "initial frame at 16");
}
