//! Per-instance time and owner values for Effect.dll phase modes.

/// Values read by Effect.dll +0x5C60 from the selected FX parameter and owner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxPhaseProvider {
    /// Per-effect value returned by the manager's parameter provider.
    pub effect_value: f32,
    /// Owner selector 0x21.
    pub linear_velocity: [f32; 3],
    /// Owner selector 0x11, float fields 6..=8.
    pub linear_velocity_limit: [f32; 3],
    /// Owner selector 0x24.
    pub angular_velocity: [f32; 3],
    /// Owner selector 0x11, float fields 9..=11.
    pub angular_velocity_limit: [f32; 3],
    /// Selected FML provider value, read in query mode one.
    pub control_value: f32,
    /// Owner selector 0x31.
    pub health: f32,
}

impl FxPhaseProvider {
    /// Supplies Control selector 0x31 from the owner's total remaining capacity.
    pub fn with_control_capacity(mut self, remaining: f32, capacity: f32) -> Option<Self> {
        let health = remaining / capacity;
        if !remaining.is_finite() || !capacity.is_finite() || capacity <= 0.0 || !health.is_finite()
        {
            return None;
        }
        self.health = health;
        Some(self)
    }

    /// Applies the instance's damage activation approximation before command jitter.
    pub fn control_effect_active(&self, time_mode: u32) -> bool {
        // shortcut: activate mode 14 on aggregate damage until the native activation path is wired.
        time_mode != 14 || self.health < 1.0
    }

    /// Explicit preview stub: stationary, healthy, with complementary values at one.
    /// Unit limits are neutral denominators until live owner data is connected.
    pub const fn idle() -> Self {
        Self {
            effect_value: 0.0,
            linear_velocity: [0.0; 3],
            linear_velocity_limit: [1.0; 3],
            angular_velocity: [0.0; 3],
            angular_velocity_limit: [1.0; 3],
            control_value: 1.0,
            health: 1.0,
        }
    }

    fn phase(&self, mode: u32, previous: f32) -> Option<f32> {
        let length = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        Some(match mode {
            4 => self.effect_value,
            5 => length(self.linear_velocity) / length(self.linear_velocity_limit),
            6..=8 => {
                let axis = (mode - 6) as usize;
                self.linear_velocity[axis] / self.linear_velocity_limit[axis]
            }
            9 => length(self.angular_velocity) / length(self.angular_velocity_limit),
            10..=12 => {
                let axis = (mode - 10) as usize;
                self.angular_velocity[axis] / self.angular_velocity_limit[axis]
            }
            13 => 1.0 - self.control_value,
            14 => 1.0 - self.health,
            15 => {
                let linear = length(self.linear_velocity) / length(self.linear_velocity_limit);
                let angular = length(self.angular_velocity) / length(self.angular_velocity_limit);
                if !linear.is_finite() || !angular.is_finite() {
                    return None;
                }
                linear.max(angular)
            }
            16 if self.effect_value < previous && self.effect_value != 0.0 => previous,
            17 if self.effect_value > previous && self.effect_value != 1.0 => previous,
            16 | 17 => self.effect_value,
            _ => return None,
        })
    }
}

/// Subset of Effect.dll instance state. The scheduling fields at +0x18/+0x1c
/// and the full flag word at +0xa0 are absent.
#[derive(Clone, Debug)]
pub struct FxInstanceClock {
    header_mode: u32,
    mode: u32,
    header_flags: u32,
    duration_ms: f32,
    origin_ms: f32,
    end_ms: f32,
    constant_phase: f32,
    previous_phase: f32,
    restart_requested: bool,
}

impl FxInstanceClock {
    /// Effect.dll RVA 0x7470 and 0x7650, clock initialization only.
    pub fn new(
        mode: u32,
        header_flags: u32,
        duration_seconds: f32,
        origin_ms: f32,
    ) -> Option<Self> {
        let duration_ms = duration_seconds * 1000.0;
        if mode > 17
            || !duration_ms.is_finite()
            || duration_ms < 0.0
            || !origin_ms.is_finite()
            || (matches!(mode, 1..=3) && duration_ms == 0.0)
            || !(origin_ms + duration_ms).is_finite()
        {
            return None;
        }
        Some(Self {
            header_mode: mode,
            mode,
            header_flags,
            duration_ms,
            origin_ms,
            end_ms: origin_ms + duration_ms,
            constant_phase: 0.0,
            previous_phase: 0.0,
            restart_requested: false,
        })
    }

    /// Effect.dll RVA 0x7b00, with extra input checks and no write to +0x1c.
    pub fn set_time(&mut self, now_ms: f32, mode: u32) -> Option<()> {
        if mode > 17
            || !now_ms.is_finite()
            || !(now_ms + self.duration_ms).is_finite()
            || (matches!(mode, 1..=3) && self.duration_ms == 0.0)
        {
            return None;
        }
        self.origin_ms = now_ms;
        self.end_ms = now_ms + self.duration_ms;
        self.mode = mode;
        Some(())
    }

    /// Effect.dll RVA 0x47b0, mode-zero value only, after instance lookup.
    pub fn set_constant_phase(&mut self, phase: f32) -> Option<()> {
        if !phase.is_finite() {
            return None;
        }
        self.constant_phase = phase;
        Some(())
    }

    /// Effect.dll RVA 0x7b40, bit 0x20 only, without the +0x1c deadline.
    pub fn request_restart(&mut self) {
        self.restart_requested = true;
    }

    /// Applies the restart portion of Effect.dll +0x8120 before phase sampling.
    /// The new lifetime starts at the update time rather than retaining overshoot.
    pub fn update(&mut self, now_ms: f32) -> Option<()> {
        if !now_ms.is_finite() {
            return None;
        }
        if self.restart_requested && self.end_ms <= now_ms {
            self.set_time(now_ms, self.header_mode)?;
            self.restart_requested = false;
        }
        Some(())
    }

    /// Elapsed instance time for command simulation, independent of app startup.
    pub fn elapsed_seconds(&self, now_ms: f32) -> Option<f32> {
        now_ms
            .is_finite()
            .then_some((now_ms - self.origin_ms) * 0.001)
    }

    /// Effect.dll RVA 0x5c60, phase before command clamping and random jitter.
    /// `manager_flag_a8` is the native owner bit tested by header gates 0x80/0x100.
    pub fn phase(
        &mut self,
        now_ms: f32,
        manager_flag_a8: bool,
        provider: Option<&FxPhaseProvider>,
    ) -> Option<f32> {
        if !now_ms.is_finite() {
            return None;
        }
        if (self.header_flags & 0x80 != 0 && !manager_flag_a8)
            || (self.header_flags & 0x100 != 0 && manager_flag_a8)
        {
            return Some(0.0);
        }
        let ratio = (now_ms - self.origin_ms) / (self.end_ms - self.origin_ms);
        let mut phase = match self.mode {
            0 => self.constant_phase,
            1 => ratio,
            2 => ratio - ratio.floor(),
            3 => 1.0 - ratio,
            4..=17 => provider?.phase(self.mode, self.previous_phase)?,
            _ => return None,
        };
        if self.header_flags & 0x200 != 0 {
            phase *= ratio;
        }
        if self.header_flags & 0x20 != 0 {
            if phase >= 0.5 {
                phase = 1.0 - phase;
            }
            phase *= 2.0;
        }
        if !phase.is_finite() {
            return None;
        }
        self.previous_phase = phase;
        Some(phase)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // GOG Effect.dll, CW 0x007f. Compare the DLL with captured memory writes,
    // independently of the partial FxInstanceClock representation.
    #[test]
    #[ignore = "requires GOG Effect.dll, 32-bit Windows PowerShell and tools/oracle/build-x87.ps1"]
    fn original_clock_writes() {
        // now, duration, mode, flags, deadline, end, flags after restart
        #[rustfmt::skip]
        let cases: [[u32; 7]; 5] = [
            [0x42fa0000, 0x3fc00000, 3, 0x81234540, 0x432f0000, 0x44cb2000, 0x81234560],
            [0x80000000, 0, 18, 0xffffffff, 0x42480000, 0, 0xffffffff],
            [0x4d000000, 0x3eaaaaab, 1, 0x80000000, 0x4d000003, 0x4d000015, 0x80000020],
            [0x7f7fffff, 0x7f7fffff, 0xffffffff, 0x20, 0x7f7fffff, 0x7f800000, 0x20],
            [0x3e99999a, 0x3b83126f, 2, 0x41, 0x42493333, 0x4089999a, 0x61],
        ];
        let put = |p: &mut [u8], at: usize, word: u32| {
            p[at..at + 4].copy_from_slice(&word.to_le_bytes());
        };
        let inputs = cases.map(|[now, duration, mode, flags, ..]| {
            let mut input = vec![0xa5; 0x190];
            put(&mut input, 4, 0x14c);
            put(&mut input, 0xa0, flags);
            put(&mut input, 0x14c + 8, duration);
            put(&mut input, 0x188, now);
            put(&mut input, 0x18c, mode);
            input
        });
        let captured = |p: &[u8]| cases[inputs.iter().position(|v| v == p).unwrap()];
        crate::oracle::compare_abi("Effect.dll", 0x7b00, 0, "fxepoch", &inputs, |p| {
            let [now, _, mode, _, deadline, end, _] = captured(p);
            put(p, 0x14, mode);
            put(p, 0x1c, deadline);
            put(p, 0x20, now);
            put(p, 0x24, end);
            mode
        });
        crate::oracle::compare_abi("Effect.dll", 0x7b40, 0, "fxrestart", &inputs, |p| {
            let [_, _, _, _, deadline, _, restarted] = captured(p);
            put(p, 0x1c, deadline);
            put(p, 0xa0, restarted);
            restarted
        });
    }

    #[test]
    fn restart_at_end_includes_equality() {
        // Effect.dll 0x8120..0x8174, now = last update = 125, instance flags 0x21.
        for (end, restarted) in [(0x42f9ffff, true), (0x42fa0000, true), (0x42fa0001, false)] {
            let mut clock = FxInstanceClock::new(2, 0, 1.5, 0.0).unwrap();
            clock.mode = 3;
            clock.end_ms = f32::from_bits(end);
            clock.request_restart();
            clock.update(125.0).unwrap();
            assert_eq!(clock.restart_requested, !restarted);
            assert_eq!(clock.mode, if restarted { 2 } else { 3 });
            assert_eq!(
                clock.origin_ms.to_bits(),
                if restarted { 0x42fa0000 } else { 0 }
            );
            assert_eq!(
                clock.end_ms.to_bits(),
                if restarted { 0x44cb2000 } else { end }
            );
        }
    }

    #[test]
    fn owner_phase_modes_have_clocks_even_without_a_time_duration() {
        for mode in 4..=17 {
            assert!(
                FxInstanceClock::new(mode, 0, 0.0, 0.0).is_some(),
                "mode {mode}"
            );
        }
    }

    #[test]
    fn native_owner_phase_vectors_and_idle_defaults() {
        // Effect.dll GOG +0x5C60, x87 CW 007F; callbacks expose these values.
        let provider = FxPhaseProvider {
            effect_value: 0.375,
            linear_velocity: [3.0, -4.0, 12.0],
            linear_velocity_limit: [6.0, 8.0, 24.0],
            angular_velocity: [2.0, -3.0, 6.0],
            angular_velocity_limit: [4.0, 6.0, 12.0],
            control_value: 0.25,
            health: 0.4,
        };
        let expected = [
            0.375, 0.5, 0.5, -0.5, 0.5, 0.5, 0.5, -0.5, 0.5, 0.75, 0.6, 0.5, 0.375, 0.0,
        ];
        for (mode, expected) in (4..=17).zip(expected) {
            let mut clock = FxInstanceClock::new(mode, 0, 4.0, 1_000.0).unwrap();
            assert_eq!(clock.phase(3_000.0, false, None), None);
            assert_eq!(clock.phase(3_000.0, false, Some(&provider)), Some(expected));
            let mut clock = FxInstanceClock::new(mode, 0x200, 4.0, 1_000.0).unwrap();
            assert_eq!(
                clock.phase(3_000.0, false, Some(&provider)),
                Some(expected * 0.5)
            );
            for flags in [0x20, 0x220] {
                let mut clock = FxInstanceClock::new(mode, flags, 4.0, 1_000.0).unwrap();
                let value = if flags & 0x200 != 0 {
                    expected * 0.5
                } else {
                    expected
                };
                let folded = if value >= 0.5 { 1.0 - value } else { value } * 2.0;
                assert_eq!(clock.phase(3_000.0, false, Some(&provider)), Some(folded));
            }
            let mut clock = FxInstanceClock::new(mode, 0, 0.0, 0.0).unwrap();
            assert_eq!(
                clock.phase(0.0, false, Some(&FxPhaseProvider::idle())),
                Some(0.0)
            );
        }
        let mut clock = FxInstanceClock::new(15, 0, 4.0, 0.0).unwrap();
        let mut faster_turn = provider;
        faster_turn.angular_velocity = [3.0, -4.5, 9.0];
        assert_eq!(clock.phase(0.0, false, Some(&faster_turn)), Some(0.75));
        faster_turn.angular_velocity_limit = [0.0; 3];
        assert_eq!(clock.phase(0.0, false, Some(&faster_turn)), None);
    }

    #[test]
    fn native_owner_holds_reset_endpoints_and_retains_phase_across_set_time() {
        for (mode, expected) in [
            (16, [0.6, 0.6, 0.0, 0.3, 0.9, 1.0, 1.0]),
            (17, [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.4]),
        ] {
            let mut clock = FxInstanceClock::new(mode, 0, 4.0, 0.0).unwrap();
            for (value, expected) in [0.6, 0.2, 0.0, 0.3, 0.9, 1.0, 0.4]
                .into_iter()
                .zip(expected)
            {
                clock.set_time(1_000.0, mode).unwrap();
                let provider = FxPhaseProvider {
                    effect_value: value,
                    ..FxPhaseProvider::idle()
                };
                assert_eq!(clock.phase(1_000.0, false, Some(&provider)), Some(expected));
            }
        }
        let mut clock = FxInstanceClock::new(16, 0x80, 4.0, 0.0).unwrap();
        let mut provider = FxPhaseProvider {
            effect_value: 0.8,
            ..FxPhaseProvider::idle()
        };
        assert_eq!(clock.phase(0.0, true, Some(&provider)), Some(0.8));
        provider.effect_value = 0.2;
        assert_eq!(clock.phase(0.0, false, Some(&provider)), Some(0.0));
        assert_eq!(clock.phase(0.0, true, Some(&provider)), Some(0.8));
    }

    #[test]
    fn native_epoch_modes_and_unclamped_header_transforms() {
        // Effect.dll GOG +0x5C60, x87 CW 007F; native oracle uses these epochs.
        for (mode, expected) in [
            (0, [0.375, 0.375, 0.375, 0.375, 0.375]),
            (1, [0.0, 0.25, 0.5, 1.0, 1.25]),
            (2, [0.0, 0.25, 0.5, 0.0, 0.25]),
            (3, [1.0, 0.75, 0.5, 0.0, -0.25]),
        ] {
            let mut clock = FxInstanceClock::new(mode, 0, 4.0, 135_000.0).unwrap();
            clock.set_constant_phase(0.375).unwrap();
            for (now, phase) in [135_000.0, 136_000.0, 137_000.0, 139_000.0, 140_000.0]
                .into_iter()
                .zip(expected)
            {
                assert_eq!(clock.phase(now, false, None), Some(phase));
            }
        }
        for (flags, expected) in [(0x200, 2.25), (0x20, -1.0), (0x220, -2.5)] {
            let mut clock = FxInstanceClock::new(1, flags, 4.0, 135_000.0).unwrap();
            assert_eq!(clock.phase(141_000.0, false, None), Some(expected));
        }
    }

    #[test]
    fn caller_mode_and_deferred_restart_use_the_instance_origin() {
        let mut clock = FxInstanceClock::new(2, 0, 4.0, 135_000.0).unwrap();
        clock.set_time(136_000.0, 3).unwrap();
        clock.request_restart();
        clock.update(139_999.0).unwrap();
        assert!(clock.phase(139_999.0, false, None).unwrap() < 0.001);
        clock.update(140_250.0).unwrap();
        assert_eq!(clock.phase(140_250.0, false, None), Some(0.0));
        assert_eq!(clock.elapsed_seconds(140_750.0), Some(0.5));
        assert_eq!(clock.phase(141_250.0, false, None), Some(0.25));
    }

    #[test]
    fn manager_header_gates_precede_phase_transforms() {
        for (flags, manager, expected) in [
            (0x80, false, 0.0),
            (0x80, true, 0.5),
            (0x100, false, 0.5),
            (0x100, true, 0.0),
        ] {
            let mut clock = FxInstanceClock::new(1, flags, 2.0, 20_000.0).unwrap();
            assert_eq!(clock.phase(21_000.0, manager, None), Some(expected));
        }
        assert_eq!(
            FxInstanceClock::new(0, 0, 0.0, 0.0)
                .unwrap()
                .phase(100.0, false, None),
            Some(0.0)
        );
        assert!(FxInstanceClock::new(1, 0, 0.0, 0.0).is_none());
        assert!(FxInstanceClock::new(0, 0, f32::MAX, 0.0).is_none());
        assert!(FxInstanceClock::new(18, 0, 2.0, 0.0).is_none());
    }
}
