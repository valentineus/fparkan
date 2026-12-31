//! A live mission clock projected from the World3D queue clock.

use fparkan_world::game_time::GameTime;

/// Projects the queue's current low DWORD without publishing a clock update.
/// This matches GameTime::clock_lines, including its pause and wrap arithmetic.
pub(super) fn project_game_ms(time: &GameTime, time_get_time: u32) -> Option<u32> {
    if time.mode != u32::MAX {
        return None;
    }
    let sample = if time.pause_start != 0 {
        time.pause_start as u32
    } else {
        time_get_time
    };
    let mut projected = *time;
    projected.queue_clock_6bf0(sample);
    Some(projected.game_ms)
}

/// Converts published World3D time to the mission-relative frame clock.
/// Deliberate UI pauses and zero-drawable intervals are excluded without
/// changing the World3D queue clock or its published game_ms.
#[derive(Clone, Debug)]
pub(super) struct MissionClock {
    origin_ms: u32,
    excluded_ms: u32,
    suspended_at_ms: Option<u32>,
    mission_pause_started_ms: Option<u32>,
    last_time_ms: u32,
}

impl MissionClock {
    pub(super) fn new(origin_ms: u32) -> Self {
        Self {
            origin_ms,
            excluded_ms: 0,
            suspended_at_ms: None,
            mission_pause_started_ms: None,
            last_time_ms: 0,
        }
    }

    pub(super) fn time_ms(&self, world_ms: u32) -> u32 {
        self.suspended_at_ms
            .unwrap_or(world_ms)
            .wrapping_sub(self.origin_ms)
            .wrapping_sub(self.excluded_ms)
    }

    pub(super) fn sample(&mut self, world_ms: u32) -> (u32, u32) {
        let time_ms = self.time_ms(world_ms);
        let delta_ms = time_ms.wrapping_sub(self.last_time_ms);
        self.last_time_ms = time_ms;
        (time_ms, delta_ms)
    }

    pub(super) fn suspend(&mut self, world_ms: u32) {
        self.suspended_at_ms.get_or_insert(world_ms);
    }

    pub(super) fn resume(&mut self, world_ms: u32) {
        if let Some(started_ms) = self.suspended_at_ms.take() {
            self.excluded_ms = self
                .excluded_ms
                .wrapping_add(world_ms.wrapping_sub(started_ms));
        }
    }

    pub(super) fn mission_pause_started(&mut self, world_ms: u32, raw_ms: u32) {
        self.mission_pause_started_ms.get_or_insert(raw_ms);
        self.suspend(world_ms);
    }

    pub(super) fn mission_pause_ended(
        &mut self,
        world_ms: u32,
        raw_ms: u32,
        zero_extent: bool,
    ) -> u32 {
        let elapsed = self
            .mission_pause_started_ms
            .take()
            .map_or(0, |started_ms| raw_ms.wrapping_sub(started_ms));
        if !zero_extent {
            self.resume(world_ms);
        }
        elapsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_wall_samples_use_the_integer_world3d_clock() {
        // The independent Instant path yields 67 ms for these fractional
        // intervals. World3D's WinMM samples yield 68 ms.
        let mut world = GameTime::default();
        world.init_game_13eb6(1_000, u32::MAX);
        let origin = project_game_ms(&world, 1_000).unwrap();
        let mut clock = MissionClock::new(origin);
        world.queue_clock_6bf0(1_051);
        let (_, first_delta) = clock.sample(world.game_ms);
        assert_eq!(first_delta, 51);
        world.pause_game_time(|| 1_052);
        clock.mission_pause_started(project_game_ms(&world, 1_052).unwrap(), 1_052);
        world.resume_game_time(0, || 21_000);
        let paused =
            clock.mission_pause_ended(project_game_ms(&world, 21_000).unwrap(), 21_000, false);
        assert_eq!(paused, 19_948);
        world.queue_clock_6bf0(21_016);
        let (time_ms, delta_ms) = clock.sample(world.game_ms);
        assert_eq!((time_ms, delta_ms), (68, 17));
    }

    #[test]
    fn origin_and_elapsed_wrap_use_the_world_clock_low_dword() {
        let mut world = GameTime::default();
        world.init_game_13eb6(u32::MAX - 4, u32::MAX);
        let origin = project_game_ms(&world, u32::MAX - 4).unwrap();
        let mut clock = MissionClock::new(origin);
        world.queue_clock_6bf0(3);
        let (time_ms, delta_ms) = clock.sample(world.game_ms);
        assert_eq!((time_ms, delta_ms), (8, 8));
    }

    #[test]
    fn overlapping_mission_pause_and_zero_extent_count_the_union_once() {
        let mut world = GameTime::default();
        world.init_game_13eb6(1_000, u32::MAX);
        let mut clock = MissionClock::new(project_game_ms(&world, 1_000).unwrap());
        world.queue_clock_6bf0(1_100);
        assert_eq!(clock.sample(world.game_ms), (100, 100));

        let zero_start = project_game_ms(&world, 1_200).unwrap();
        clock.suspend(zero_start);
        world.pause_game_time(|| 1_300);
        clock.mission_pause_started(project_game_ms(&world, 1_300).unwrap(), 1_300);
        world.resume_game_time(0, || 1_800);
        let pause_end = project_game_ms(&world, 1_800).unwrap();
        assert_eq!(clock.mission_pause_ended(pause_end, 1_800, true), 500);
        let zero_end = project_game_ms(&world, 2_100).unwrap();
        clock.resume(zero_end);
        world.queue_clock_6bf0(2_100);
        assert_eq!(clock.sample(world.game_ms), (200, 100));
    }

    #[test]
    fn pause_at_zero_sentinel_is_still_excluded_from_mission_time() {
        let mut world = GameTime::default();
        world.init_game_13eb6(u32::MAX - 999, u32::MAX);
        let mut clock = MissionClock::new(project_game_ms(&world, u32::MAX - 999).unwrap());
        world.queue_clock_6bf0(u32::MAX - 99);
        assert_eq!(clock.sample(world.game_ms), (900, 900));
        let started = project_game_ms(&world, 0).unwrap();
        clock.mission_pause_started(started, 0);
        world.pause_game_time(|| 0);
        world.resume_game_time(0, || 500);
        let ended = project_game_ms(&world, 500).unwrap();
        assert_eq!(clock.mission_pause_ended(ended, 500, false), 500);
        world.queue_clock_6bf0(600);
        assert_eq!(clock.sample(world.game_ms), (1_100, 200));
    }

    #[test]
    fn project_and_order_progress_cross_only_on_integer_millisecond_boundaries() {
        let mut world = GameTime::default();
        world.init_game_13eb6(9_000, u32::MAX);
        let mut clock = MissionClock::new(project_game_ms(&world, 9_000).unwrap());
        world.queue_clock_6bf0(9_999);
        assert_eq!(clock.sample(world.game_ms).0, 999);
        world.queue_clock_6bf0(10_000);
        assert_eq!(clock.sample(world.game_ms).0, 1_000);
    }

    #[test]
    fn app_reuses_pending_clock_and_keeps_replay_independent() {
        let (mut app, _) = crate::tests::clock_test_app(None);
        app.game_time.init_game_13eb6(1_000, u32::MAX);
        app.live_mission_clock = Some(MissionClock::new(
            project_game_ms(&app.game_time, 1_000).unwrap(),
        ));
        app.game_time.queue_clock_6bf0(1_050);
        let first = app.sample_frame_clock();
        assert_eq!(first.time_ms, 50);
        app.prepare_scene_update(first, [1_280.0, 720.0]).unwrap();

        app.game_time.queue_clock_6bf0(1_068);
        let generation = app.simulation_update_generation;
        assert_eq!(app.pending_or_sample_frame_clock(), first);
        assert_eq!(app.simulation_update_generation, generation);
        app.record_presented_scene_frame();
        let next = app.pending_or_sample_frame_clock();
        assert_eq!((next.time_ms, next.delta_seconds), (68, 0.018));

        app.control_clock_target_ms = Some(5_000);
        app.target_frames = 2;
        let replay = app.sample_frame_clock();
        assert_eq!(replay.id, crate::SceneSampleId::Replay(1));
        assert_eq!(replay.time_ms, 5_000);
        assert_eq!(app.simulation_update_generation, generation + 1);
    }

    #[test]
    fn app_excludes_overlapping_pause_and_zero_extent_from_world_samples() {
        use std::time::{Duration, Instant};

        let (mut app, _) = crate::tests::clock_test_app(None);
        let start = Instant::now();
        app.game_time.init_game_13eb6(1_000, u32::MAX);
        app.live_mission_clock = Some(MissionClock::new(
            project_game_ms(&app.game_time, 1_000).unwrap(),
        ));
        app.game_time.queue_clock_6bf0(1_100);
        assert_eq!(app.sample_frame_clock().time_ms, 100);

        app.pause_live_clock_at_with_clock(start + Duration::from_millis(200), || 1_200);
        app.set_mission_paused_at_with_clock(true, start + Duration::from_millis(300), || 1_300);
        app.set_mission_paused_at_with_clock(false, start + Duration::from_millis(800), || 1_800);
        app.resume_live_clock_at_with_clock(start + Duration::from_millis(1_100), || 2_100);
        app.game_time.queue_clock_6bf0(2_100);
        let next = app.sample_frame_clock();
        assert_eq!((next.time_ms, next.delta_seconds), (200, 0.1));
    }

    #[test]
    fn app_restores_drawable_during_pause_before_resuming_mission() {
        use std::time::{Duration, Instant};

        let (mut app, _) = crate::tests::clock_test_app(None);
        let start = Instant::now();
        app.game_time.init_game_13eb6(1_000, u32::MAX);
        app.live_mission_clock = Some(MissionClock::new(
            project_game_ms(&app.game_time, 1_000).unwrap(),
        ));
        app.game_time.queue_clock_6bf0(1_100);
        assert_eq!(app.sample_frame_clock().time_ms, 100);

        app.set_mission_paused_at_with_clock(true, start + Duration::from_millis(300), || 1_300);
        app.update_drawable_clock_at_with_clock(false, start + Duration::from_millis(400), || {
            panic!("the mission clock is already suspended")
        });
        assert!(app.live_clock_paused_for_zero_extent);
        app.update_drawable_clock_at_with_clock(true, start + Duration::from_millis(500), || {
            panic!("the mission remains paused")
        });
        assert!(!app.live_clock_paused_for_zero_extent);
        app.set_mission_paused_at_with_clock(false, start + Duration::from_millis(800), || 1_800);
        app.update_drawable_clock_at_with_clock(true, start + Duration::from_millis(810), || {
            panic!("the drawable was already restored")
        });
        app.game_time.queue_clock_6bf0(1_810);
        let next = app.sample_frame_clock();
        assert_eq!((next.time_ms, next.delta_seconds), (310, 0.210));
    }
    #[test]
    #[ignore = "requires licensed mission resources"]
    fn factory_order_completes_at_the_mapped_integer_clock_threshold() {
        use fparkan_runtime::{factory_panel_plants, order_clan_factory_scheme, starting_cockpit};
        use std::{path::PathBuf, sync::Arc};

        let root = PathBuf::from(std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").unwrap());
        let args = crate::Args::parse(&[
            "--root".into(),
            root.to_string_lossy().into_owned(),
            "--mission".into(),
            "MISSIONS/Single.01/data.tma".into(),
            "--no-audio".into(),
        ])
        .unwrap();
        // Each boundary starts with an identical fresh order. A prior frame
        // arms the owner's TaskClock, which can defer the next observation.
        for at_boundary in [false, true] {
            let mut engine = crate::create(crate::EngineServices::new(Arc::new(
                crate::DirectoryVfs::new(root.clone()),
            )))
            .unwrap();
            crate::load_requested_mission(&mut engine, &args).unwrap();
            let cockpit = starting_cockpit(&engine).unwrap();
            let plant = factory_panel_plants(&engine, cockpit, 0)
                .into_iter()
                .find(|plant| plant.free_build && !plant.projects.is_empty())
                .expect("a free starting factory with a configured project");
            let scheme = plant.projects[0];
            let duration =
                order_clan_factory_scheme(&mut engine, cockpit, plant.handle, scheme, 0).unwrap();
            assert!(duration > 0);

            let mut world = GameTime::default();
            world.init_game_13eb6(10_000, u32::MAX);
            let mut clock = MissionClock::new(project_game_ms(&world, 10_000).unwrap());
            let elapsed = duration - u32::from(!at_boundary);
            world.queue_clock_6bf0(10_000 + elapsed);
            let (time_ms, _) = clock.sample(world.game_ms);
            assert_eq!(time_ms, elapsed);
            let frame = fparkan_runtime::frame(&mut engine, time_ms).unwrap();
            assert!(
                frame.production_failure.is_none(),
                "{:?}",
                frame.production_failure
            );
            assert_eq!(
                frame.produced_unit.is_some(),
                at_boundary,
                "elapsed={elapsed}, duration={duration}"
            );
        }
    }
}
