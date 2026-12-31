use super::{Instant, StaticVulkanApp};

impl StaticVulkanApp {
    pub(super) fn set_mission_paused_at(&mut self, paused: bool, now: Instant) {
        self.set_mission_paused_at_with_clock(paused, now, fparkan_platform_winit::time_get_time);
    }

    pub(super) fn set_mission_paused_at_with_clock(
        &mut self,
        paused: bool,
        now: Instant,
        clock: impl FnOnce() -> u32,
    ) {
        let mut clock = Some(clock);
        let live_transition = self.live_mission_clock.is_some() && paused != self.mission_paused;
        let raw_ms = live_transition.then(|| clock.take().unwrap()());
        let elapsed = if paused {
            self.mission_pause_started.get_or_insert(now);
            None
        } else {
            self.mission_pause_started.take().map(|start| {
                let elapsed = now.saturating_duration_since(start);
                // Keep the fallback clock's fractional time before the pause.
                self.simulation_last_tick = self
                    .simulation_last_tick
                    .checked_add(elapsed)
                    .unwrap_or(now)
                    .min(now);
                elapsed
            })
        };
        if let Some(raw_ms) = raw_ms.filter(|_| paused) {
            let world_ms = super::mission_clock::project_game_ms(&self.game_time, raw_ms)
                .expect("live mission requires the World3D queue clock");
            self.live_mission_clock
                .as_mut()
                .expect("live mission clock")
                .mission_pause_started(world_ms, raw_ms);
        }
        // iron3d.dll RVA 0x5fb10, caller stand-in for PauseGameTime / ResumeGameTime
        // by the pause flag; [this+0xe4] test and +0xe8 flag are not made here.
        if self.live_mission_clock.is_none() || live_transition {
            if paused {
                self.game_time
                    .pause_game_time(|| raw_ms.unwrap_or_else(|| clock.take().unwrap()()));
            } else {
                self.game_time
                    .resume_game_time(0, || raw_ms.unwrap_or_else(|| clock.take().unwrap()()));
            }
        }
        let paused_ms = if let Some(raw_ms) = raw_ms.filter(|_| !paused) {
            let world_ms = super::mission_clock::project_game_ms(&self.game_time, raw_ms)
                .expect("live mission requires the World3D queue clock");
            Some(
                self.live_mission_clock
                    .as_mut()
                    .expect("live mission clock")
                    .mission_pause_ended(world_ms, raw_ms, self.live_clock_paused_for_zero_extent),
            )
        } else {
            elapsed.map(|duration| duration.as_millis() as u32)
        };
        if let Some((engine, paused_ms)) = self.mission_engine.as_mut().zip(paused_ms) {
            fparkan_runtime::note_mission_pause_elapsed(engine, paused_ms);
        }
        self.mission_paused = paused;
        self.player_mouse = [0.0; 2];
        self.player_move_pressed = Default::default();
        self.player_capture_pressed = false;
        self.player_build_pressed = false;
        self.player_service_pressed = false;
        self.player_mine_pressed = false;
        self.player_disembark_pressed = false;
        if self.cockpit.is_some() && self.demo_camera.is_none() {
            self.set_mouse_look(self.window_focused && !paused);
        }
        eprintln!(
            "mission_pause paused={paused} queue_time_ms={}",
            self.simulation_time_ms
        );
        if let Some(audio) = self.audio.as_mut() {
            audio.set_paused(paused || !self.window_focused);
        }
    }
}

#[cfg(test)]
mod tests;
