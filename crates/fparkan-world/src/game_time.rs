//! World3D.dll globals used by the three exported game clock operations.

/// Individual cells in the GOG image, grouped here for clock replay.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GameTime {
    /// RVA 0x2a470. Only 0xffffffff allows the clock to pause.
    pub mode: u32,
    /// RVA 0x32a38. The 32-bit value passed to object handlers.
    pub game_ms: u32,
    /// RVA 0x795148. Accumulated pause duration, subtracted by the queue.
    pub paused_ms: u64,
    /// RVA 0x795150. A zero start time means no pending pause.
    pub pause_start: u64,
    /// RVA 0x29c88. The 64-bit queue clock; its low dword is `game_ms`.
    pub clock_ms: u64,
    /// RVA 0x795140. The network time offset; zero without network.
    pub offset_ms: u64,
    /// RVA 0x795280. stdCalculateGame's last sweep time (0x13b54).
    pub last_sweep_ms: u32,
}

impl GameTime {
    // World3D.dll 0x5250 @0x526a..0x529d, 0x6bf0 @0x6c11..0x6c44,
    // 0x6fd0, 0x7480, 0x9e40: caller stand-in for their clock lines.
    fn clock_lines(&mut self, time_get_time: u32) {
        self.clock_ms =
            u64::from(time_get_time).wrapping_add(self.offset_ms.wrapping_sub(self.paused_ms));
        self.game_ms = self.clock_ms as u32;
    }

    /// World3D.dll stdInitGame @0x13eb6, before CreateQueue.
    pub fn prepare_game_13eb6(&mut self) {
        self.pause_start = 0;
    }

    /// World3D.dll queue constructor @0x525e..0x529d and mode store @0x53e7.
    pub fn apply_queue_init_5250(&mut self, time_get_time: u32, network_mode: u32) {
        self.paused_ms = 0;
        self.clock_lines(time_get_time);
        self.mode = network_mode;
    }

    /// Combined initialization for clock replay callers.
    pub fn init_game_13eb6(&mut self, time_get_time: u32, network_mode: u32) {
        self.prepare_game_13eb6();
        self.apply_queue_init_5250(time_get_time, network_mode);
    }

    /// World3D.dll RVA 0x6bf0 @0x6bf0..0x6c44, caller stand-in for the clock update
    /// of the queue's slot +0x10 before its traversal.
    pub fn queue_clock_6bf0(&mut self, time_get_time: u32) {
        assert_eq!(
            self.mode,
            u32::MAX,
            "World3D.dll RVA 0x6c09: the network time sync 0x6fd0 is not made"
        );
        self.clock_lines(time_get_time);
    }

    /// World3D.dll RVA 0x5140, SetGameTime. Returns the observed EAX.
    pub fn set_game_time(&mut self, value: u32) -> u32 {
        self.game_ms = value;
        value
    }

    /// World3D.dll RVA 0x7a30, the game clock returned in EAX.
    pub fn get_game_time_7a30(&self) -> u32 {
        self.game_ms
    }

    /// World3D.dll RVA 0x5160, PauseGameTime. Returns the observed EAX.
    pub fn pause_game_time(&mut self, time_get_time: impl FnOnce() -> u32) -> u32 {
        let eax = self.pause_start as u32 | (self.pause_start >> 32) as u32;
        if eax != 0 {
            return eax;
        }
        if self.mode != u32::MAX {
            return eax;
        }
        let now = time_get_time();
        self.pause_start = u64::from(now);
        now
    }

    /// World3D.dll RVA 0x5190, ResumeGameTime. The first exit preserves EAX.
    pub fn resume_game_time(
        &mut self,
        incoming_eax: u32,
        time_get_time: impl FnOnce() -> u32,
    ) -> u32 {
        if self.mode != u32::MAX {
            return incoming_eax;
        }
        let eax = self.pause_start as u32 | (self.pause_start >> 32) as u32;
        if eax == 0 {
            return eax;
        }
        // SUB/SBB runs on both halves even when the 32-bit timer has wrapped.
        let elapsed = u64::from(time_get_time()).wrapping_sub(self.pause_start);
        self.paused_ms = self.paused_ms.wrapping_add(elapsed);
        self.pause_start = 0;
        0
    }
}

#[cfg(test)]
mod tests;
