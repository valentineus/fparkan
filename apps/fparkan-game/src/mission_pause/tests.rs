use crate::tests::clock_test_app;
use fparkan_world::game_time::GameTime;
use std::time::{Duration, Instant};

#[test]
fn pause_excludes_only_paused_time_like_the_world_queue() {
    let (mut app, _) = clock_test_app(None);
    let start = Instant::now();
    app.simulation_last_tick = start;
    let first = app.sample_live_frame_clock_at(start + Duration::from_micros(50_500));
    assert_eq!(first.time_ms, 50);

    let mut world = GameTime::default();
    world.init_game_13eb6(1000, u32::MAX);
    world.queue_clock_6bf0(1050);
    world.pause_game_time(|| 1051);
    app.set_mission_paused_at(true, start + Duration::from_micros(51_750));
    app.set_mission_paused_at(true, start + Duration::from_secs(1));
    world.resume_game_time(0, || 21000);
    app.set_mission_paused_at(false, start + Duration::from_secs(20));
    app.set_mission_paused_at(false, start + Duration::from_millis(20002));
    world.queue_clock_6bf0(21016);

    let next = app.sample_live_frame_clock_at(start + Duration::from_millis(20016));
    assert_eq!(next.time_ms, world.game_ms - 1000);
    assert_eq!(next.time_ms, 67);
    assert_eq!(
        next.delta_seconds,
        Duration::from_micros(17_250).as_secs_f32()
    );
}

#[test]
fn zero_and_consecutive_pauses_preserve_elapsed_time() {
    let (mut app, _) = clock_test_app(None);
    let start = Instant::now();
    app.simulation_last_tick = start;
    app.sample_live_frame_clock_at(start + Duration::from_millis(10));
    app.set_mission_paused_at(true, start + Duration::from_millis(12));
    app.set_mission_paused_at(false, start + Duration::from_millis(112));
    app.set_mission_paused_at(true, start + Duration::from_millis(115));
    app.set_mission_paused_at(false, start + Duration::from_millis(315));
    app.set_mission_paused_at(true, start + Duration::from_millis(315));
    app.set_mission_paused_at(false, start + Duration::from_millis(315));
    let next = app.sample_live_frame_clock_at(start + Duration::from_millis(318));
    assert_eq!(next.time_ms, 18);
    assert_eq!(next.delta_seconds, Duration::from_millis(8).as_secs_f32());
}
