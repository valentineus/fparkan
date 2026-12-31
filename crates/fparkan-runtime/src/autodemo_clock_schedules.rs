//! Compares the Rust AutoDemo path under different queue-clock schedules.
//! These observations do not establish the GOG clock schedule.

use crate::{
    create, frame, load_gameplay_mission, CombatObject, Engine, EngineServices, MissionMode,
    MissionRequest, MissionStartupInput, UnitMotionSample, WorldSnapshot,
};
use fparkan_vfs::DirectoryVfs;
use fparkan_world::identity_metadata;
use std::sync::Arc;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Observation {
    world_tick: u64,
    identities: Vec<(u32, u32, Option<u32>)>,
    xy: Vec<((u32, u32), [u32; 2])>,
    orders: Vec<(u32, u32, u32)>,
    order_counts: Vec<(u32, u32, u64)>,
    motion: Vec<(CombatObject, UnitMotionSample)>,
    clan_ticks: Vec<(usize, u64, u64)>,
}

impl Observation {
    fn read(engine: &Engine, snapshot: &WorldSnapshot) -> Self {
        let loaded = engine.loaded.as_ref().expect("loaded AutoDemo");
        let patrol = loaded.unit_patrol.as_ref().expect("AutoDemo patrol");
        let mut identities: Vec<_> = snapshot
            .objects
            .iter()
            .map(|&handle| {
                let id = identity_metadata(&engine.world, handle)
                    .expect("live object identity")
                    .original_id
                    .map(|id| id.0);
                (handle.slot, handle.generation, id)
            })
            .collect();
        identities.sort_unstable();
        let mut orders: Vec<_> = snapshot
            .objects
            .iter()
            .map(|&handle| {
                (
                    handle.slot,
                    handle.generation,
                    patrol.active_order_code(handle),
                )
            })
            .collect();
        orders.sort_unstable();
        let mut xy: Vec<_> = snapshot
            .transforms
            .iter()
            .map(|(handle, pose)| {
                (
                    (handle.slot, handle.generation),
                    [pose.position[0], pose.position[1]],
                )
            })
            .collect();
        xy.sort_unstable();
        Self {
            world_tick: snapshot.tick.0,
            identities,
            xy,
            orders,
            order_counts: patrol.script_order_counts().collect(),
            motion: patrol
                .motion_report
                .objects
                .iter()
                .map(|(&object, sample)| (object, sample.clone()))
                .collect(),
            clan_ticks: loaded.clan_ai_events.clock_ticks().collect(),
        }
    }

    // The extra initial frame changes the world tick by construction. Compare
    // gameplay observations separately from that bookkeeping difference.
    fn first_game_difference(&self, other: &Self) -> Option<String> {
        macro_rules! compare {
            ($field:ident) => {
                if self.$field != other.$field {
                    let index = (0..self.$field.len().max(other.$field.len()))
                        .find(|&index| self.$field.get(index) != other.$field.get(index))
                        .expect("different field has a differing entry");
                    return Some(format!(
                        "{}[{index}]: left={:?}, right={:?}",
                        stringify!($field),
                        self.$field.get(index),
                        other.$field.get(index)
                    ));
                }
            };
        }
        compare!(identities);
        compare!(xy);
        compare!(orders);
        compare!(order_counts);
        compare!(motion);
        compare!(clan_ticks);
        None
    }
}

struct Run {
    initial: Observation,
    steps: Vec<Observation>,
    repeated: Option<Observation>,
}

fn run(initial_zero: bool, repeat_final: bool) -> Run {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus root");
    let mut engine =
        create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).expect("create engine");
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .expect("load AutoDemo through gameplay loader");
    let initial = Observation::read(
        &engine,
        &fparkan_world::world_snapshot(&engine.world, Vec::new()),
    );
    if initial_zero {
        let _ = frame(&mut engine, 0).expect("initial frame");
    }
    let mut steps = Vec::with_capacity(300);
    for tick in 1..=300 {
        let result = frame(&mut engine, tick * 1_000 / 60).expect("AutoDemo frame");
        steps.push(Observation::read(&engine, &result.snapshot));
    }
    let repeated = repeat_final.then(|| {
        let result = frame(&mut engine, 5_000).expect("repeated final frame");
        Observation::read(&engine, &result.snapshot)
    });
    Run {
        initial,
        steps,
        repeated,
    }
}

fn first_schedule_difference(left: &Run, right: &Run) -> Option<(u32, String)> {
    left.steps
        .iter()
        .zip(&right.steps)
        .enumerate()
        .find_map(|(index, (a, b))| {
            a.first_game_difference(b)
                .map(|difference| (((index as u32 + 1) * 1_000 / 60), difference))
        })
}

#[test]
#[ignore = "requires licensed AutoDemo corpus (FPARKAN_CORPUS_PART1_ROOT)"]
fn licensed_autodemo_compares_queue_clock_schedules() {
    let no_zero = run(false, false);
    let with_zero = run(true, false);
    let repeated = run(true, true);
    assert_eq!(no_zero.initial, with_zero.initial, "fresh starts differ");
    assert_eq!(with_zero.initial, repeated.initial, "fresh starts differ");
    assert_eq!(no_zero.steps.len(), 300);
    assert_eq!(with_zero.steps.len(), 300);
    assert_eq!(repeated.steps.len(), 300);
    for (index, (a, b)) in with_zero.steps.iter().zip(&repeated.steps).enumerate() {
        assert_eq!(a, b, "identical schedule diverged at step {}", index + 1);
    }

    for (label, run) in [
        ("no zero", &no_zero),
        ("with zero", &with_zero),
        ("repeat", &repeated),
    ] {
        let last = run.steps.last().expect("300 steps");
        let moved = run
            .initial
            .xy
            .iter()
            .filter(|entry| {
                last.xy
                    .iter()
                    .any(|after| after.0 == entry.0 && after.1 != entry.1)
            })
            .count();
        assert_eq!(moved, 6, "{label}: expected six moving starting robots");
        assert!(!last.motion.is_empty(), "{label}: no route updates");
        assert!(!last.clan_ticks.is_empty(), "{label}: no clan clock ticks");
    }
    eprintln!(
        "AutoDemo Rust schedules: no zero vs initial zero, first gameplay difference: {:?}",
        first_schedule_difference(&no_zero, &with_zero)
    );

    let before = repeated.steps.last().expect("step at 5000");
    let after = repeated.repeated.as_ref().expect("second call at 5000");
    assert_eq!(
        after.world_tick,
        before.world_tick + 1,
        "repeated frame still steps the world"
    );
    eprintln!(
        "AutoDemo Rust schedules: repeated 5000, first gameplay difference: {:?}",
        before.first_game_difference(after)
    );
}

#[test]
fn comparison_separates_world_ticks_from_gameplay_fields() {
    let before = Observation {
        world_tick: 1,
        identities: vec![(4, 2, Some(9))],
        xy: vec![((4, 2), [1, 2])],
        orders: Vec::new(),
        order_counts: Vec::new(),
        motion: Vec::new(),
        clan_ticks: Vec::new(),
    };
    let mut after = before.clone();
    after.world_tick += 1;
    assert!(before.first_game_difference(&after).is_none());
    after.xy[0].1[0] = 3;
    assert!(before
        .first_game_difference(&after)
        .unwrap()
        .starts_with("xy[0]:"));
}
