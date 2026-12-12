//! World3D.dll globals used by the three exported game clock operations.

/// Individual cells in the GOG image, grouped here for clock replay.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameTime {
    /// RVA 0x2a470. Only 0xffffffff allows the clock to pause.
    pub mode: u32,
    /// RVA 0x32a38. The 32-bit value passed to object handlers.
    pub game_ms: u32,
    /// RVA 0x795148. Accumulated pause duration, subtracted by the queue.
    pub paused_ms: u64,
    /// RVA 0x795150. A zero start time means no pending pause.
    pub pause_start: u64,
}

impl GameTime {
    /// World3D.dll RVA 0x5140, SetGameTime. Returns the observed EAX.
    pub fn set_game_time(&mut self, value: u32) -> u32 {
        self.game_ms = value;
        value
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
