/// Native Behavior timer deadline, in 64 ms base/jitter units.
pub(super) fn next_deadline(now_ms: u32, base: u16, jitter: u16, rng: &mut u32) -> u32 {
    let random = next_crt_rand(rng) & 0xff;
    let delay = (u32::from(base) << 6) + ((random * (u32::from(jitter) << 6)) >> 8);
    now_ms.wrapping_add(delay)
}

/// Behavior.dll RVA 0x4ce3c, state at RVA 0x63c1c.
pub(super) fn next_crt_rand(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    (*state >> 16) & 0x7fff
}

/// The owner task timer initialized with native words 1/1.
#[derive(Default)]
pub(super) struct TaskClock {
    deadline_ms: u32,
}

impl TaskClock {
    pub(super) fn due(&mut self, now_ms: u32, rng: &mut u32) -> bool {
        if self.deadline_ms != 0 && now_ms <= self.deadline_ms {
            return false;
        }
        self.deadline_ms = next_deadline(now_ms, 1, 1, rng);
        true
    }
}

#[cfg(test)]
#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

#[cfg(test)]
mod tests {
    use super::*;

    // (initial DWORD, EAX, final DWORD), read from the GOG DLL.
    const RAND_VECTORS: [(u32, u32, u32); 10] = [
        (0, 0x26, 0x0026_9ec3),
        (1, 0x29, 0x0029_e2c0),
        (0x7fff_ffff, 0x23, 0x8023_5ac6),
        (0x8000_0000, 0x26, 0x8026_9ec3),
        (u32::MAX, 0x23, 0x0023_5ac6),
        (0x1234_5678, 0x33e9, 0xb3e9_7b5b),
        (0x0029_e2c0, 0x4823, 0xc823_f683),
        (0xcafe_babe, 0x78fe, 0x78fe_e689),
        (0xdead_beef, 0x47a1, 0xc7a1_ddf6),
        (0x41a7, 0x568b, 0xd68b_35ce),
    ];

    #[test]
    fn crt_rand_matches_eax_and_state() {
        for (mut state, eax, after) in RAND_VECTORS {
            assert_eq!((next_crt_rand(&mut state), state), (eax, after));
        }
    }

    #[test]
    #[ignore = "requires the GOG DLL and 32-bit Windows PowerShell"]
    fn compare_gog_crt_rand() {
        let seeds = RAND_VECTORS.map(|(seed, _, _)| seed.to_le_bytes().to_vec());
        oracle::compare("Behavior.dll", 0x4ce3c, 0x63c1c, &seeds, |bytes| {
            let mut state = u32::from_le_bytes(bytes.try_into().unwrap());
            let result = next_crt_rand(&mut state);
            bytes.copy_from_slice(&state.to_le_bytes());
            result
        });
    }

    // (Initial state, call count, last EAX, final state), from the GOG DLL.
    const AUTODEMO_RNG_SPANS: [(u32, u32, u32, u32); 8] = [
        (1, 167_696, 0x7342, 0xf342_ecd1),
        (0xf342_ecd1, 128, 0x45f4, 0xc5f4_cb51),
        (0xc5f4_cb51, 243, 0x4cad, 0xccad_ffba),
        (0xccad_ffba, 821, 0x5450, 0xd450_dd59),
        (0xd450_dd59, 519, 0x321c, 0xb21c_bd56),
        (0xc5f4_cb51, 1583, 0x321c, 0xb21c_bd56),
        (1, 2, 0x4823, 0xc823_f683),
        (0xc823_f683, 218, 0x3807, 0x3807_d88d),
    ];

    fn run_autodemo_rng_span(state: &mut u32, calls: u32) -> u32 {
        let mut eax = 0;
        for _ in 0..calls {
            eax = next_crt_rand(state);
        }
        eax
    }

    #[test]
    fn autodemo_rng_spans_match_gog_vectors() {
        for (initial, calls, eax, final_state) in AUTODEMO_RNG_SPANS {
            let mut state = initial;
            let result = run_autodemo_rng_span(&mut state, calls);
            assert_eq!(
                (result, state),
                (eax, final_state),
                "{initial:#010x}, {calls} calls"
            );
        }
    }

    #[test]
    #[ignore = "requires the GOG DLL and 32-bit Windows PowerShell"]
    fn compare_gog_autodemo_rng_spans() {
        let inputs = AUTODEMO_RNG_SPANS
            .map(|(state, calls, _, _)| [state.to_le_bytes(), calls.to_le_bytes()].concat());
        oracle::compare_abi(
            "Behavior.dll",
            0x4ce3c,
            0x63c1c,
            "rngspan",
            &inputs,
            |bytes| {
                let (state_bytes, calls_bytes) = bytes.split_at_mut(4);
                let mut state = u32::from_le_bytes(state_bytes.try_into().unwrap());
                let calls = u32::from_le_bytes(calls_bytes.try_into().unwrap());
                let result = run_autodemo_rng_span(&mut state, calls);
                state_bytes.copy_from_slice(&state.to_le_bytes());
                result
            },
        );
    }

    #[test]
    fn native_task_timer_requires_a_strictly_later_clock_and_consumes_rng_only_when_due() {
        let mut clock = TaskClock::default();
        let mut rng = 1;
        assert!(clock.due(100, &mut rng));
        assert_eq!((clock.deadline_ms, rng), (174, 2_745_024));
        assert!(!clock.due(174, &mut rng));
        assert_eq!((clock.deadline_ms, rng), (174, 2_745_024));
        assert!(clock.due(175, &mut rng));
        assert_eq!((clock.deadline_ms, rng), (247, 3_357_800_067));
        assert!(clock.due(1000, &mut rng));
        assert_eq!((clock.deadline_ms, rng), (1111, 415_139_642));
    }
}
