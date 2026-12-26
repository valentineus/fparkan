//! Wizard.dll RVA 0x2070 and 0x3890 project raw policy words onto device rows.

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WizardPolicyState {
    /// Eight policy words at +0x200 through +0x21c.
    pub words: [u32; 8],
    pub word_50: u32,
    /// Motion track at +0x1f0.
    pub motion_track: u32,
    /// Output byte at +0x1f5.
    pub enabled_mirror: u8,
    /// Projection gate at +0x1f6.
    pub gate: u8,
    /// Output byte at +0x1f7.
    pub mode_mirror: u8,
    /// Active behavior word at +0x1fc.
    pub behavior: u32,
}

pub trait ManualPolicyHost {
    type Error;
    fn has_provider(&self) -> bool;
    fn has_manual(&self) -> bool;
    fn set_provider(
        &mut self,
        state: &mut WizardPolicyState,
        row: u32,
        flags: u32,
    ) -> Result<(), Self::Error>;
    fn set_manual(
        &mut self,
        state: &mut WizardPolicyState,
        row: u32,
        flags: u32,
    ) -> Result<(), Self::Error>;
    fn device_count(&mut self, state: &mut WizardPolicyState) -> Result<u32, Self::Error>;
    fn category(&mut self, state: &mut WizardPolicyState, row: u32) -> Result<u32, Self::Error>;
    fn reset_motion(&mut self, state: &mut WizardPolicyState) -> Result<(), Self::Error>;
}

/// Wizard.dll RVA 0x2070. Store the requested policy words and publish immediately.
///
/// # Errors
/// Propagates the first error while publishing the updated policy.
pub fn set_manual_policy<H: ManualPolicyHost>(
    state: &mut WizardPolicyState,
    host: &mut H,
    mask: u32,
    policy: u32,
) -> Result<(), H::Error> {
    const BITS: [u32; 8] = [1, 2, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200];
    for (index, bit) in BITS.into_iter().enumerate() {
        if mask & bit != 0 {
            state.words[index] = policy;
        }
    }
    publish_manual_policy(state, host)
}

/// Wizard.dll RVA 0x3890. Publish the provider and MAN records in native order.
///
/// # Errors
/// Stops at the first failed callback. Earlier changes remain in place.
pub fn publish_manual_policy<H: ManualPolicyHost>(
    state: &mut WizardPolicyState,
    host: &mut H,
) -> Result<(), H::Error> {
    state.word_50 = (state.word_50 & !0xff) | 1;
    if host.has_provider() {
        let mut flags = 0;
        if state.gate == 0 {
            let behavior = state.behavior;
            if provider_active(state.words[0], behavior) {
                flags |= 2;
            }
            if provider_active(state.words[1], behavior) {
                flags |= 1;
            }
            if provider_active(state.words[3], behavior) {
                flags |= 0xc;
            }
        }
        host.set_provider(state, u32::MAX, flags)?;
        let mut row = host.device_count(state)?.wrapping_sub(1);
        while row != u32::MAX {
            let flags = row_flags(state, host, row, false)?;
            host.set_provider(state, row, flags)?;
            row = row.wrapping_sub(1);
        }
    }
    if host.has_manual() {
        let mut flags = 0;
        if state.gate == 0 {
            let behavior = state.behavior;
            if manual_active(state.words[0], behavior) {
                flags |= 1;
            }
            if manual_active(state.words[1], behavior) {
                flags |= 2;
            }
        }
        host.set_manual(state, u32::MAX, flags)?;
        let mut row = host.device_count(state)?.wrapping_sub(1);
        while row != u32::MAX {
            let flags = row_flags(state, host, row, true)?;
            host.set_manual(state, row, flags)?;
            row = row.wrapping_sub(1);
        }
    }
    if host.has_manual() && state.words[0] == 0 && state.behavior == 1 {
        host.reset_motion(state)?;
        state.motion_track = u32::MAX;
    }
    state.mode_mirror = u8::from(!manual_active(state.words[0], state.behavior));
    state.enabled_mirror = 1;
    Ok(())
}

fn provider_active(word: u32, behavior: u32) -> bool {
    word == 1 || (word == 0 && behavior == 0)
}

fn manual_active(word: u32, behavior: u32) -> bool {
    word == 3 || (word == 0 && behavior == 1)
}

fn row_flags<H: ManualPolicyHost>(
    state: &mut WizardPolicyState,
    host: &mut H,
    row: u32,
    manual: bool,
) -> Result<u32, H::Error> {
    let mut flags = 0;
    if state.gate == 0 {
        // Each comparison invokes Control again, even after a match.
        for (category, slot) in [(4, 3), (5, 2), (2, 4), (0, 5), (3, 6), (1, 7)] {
            if host.category(state, row)? == category {
                let active = if manual {
                    manual_active(state.words[slot], state.behavior)
                } else {
                    provider_active(state.words[slot], state.behavior)
                };
                if active {
                    flags = 3;
                }
            }
        }
    }
    Ok(flags)
}

#[cfg(test)]
mod native_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::convert::Infallible;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Event {
        Provider(u32, u32),
        Manual(u32, u32),
        Count,
        Category(u32),
        Reset,
    }

    struct Probe {
        provider: bool,
        manual: bool,
        categories: Vec<u32>,
        counts: VecDeque<u32>,
        category_script: VecDeque<u32>,
        events: Vec<Event>,
    }

    impl Probe {
        fn new(provider: bool, manual: bool, categories: Vec<u32>) -> Self {
            Self {
                provider,
                manual,
                categories,
                counts: VecDeque::new(),
                category_script: VecDeque::new(),
                events: Vec::new(),
            }
        }
    }

    impl ManualPolicyHost for Probe {
        type Error = Infallible;
        fn has_provider(&self) -> bool {
            self.provider
        }
        fn has_manual(&self) -> bool {
            self.manual
        }
        fn set_provider(
            &mut self,
            _: &mut WizardPolicyState,
            row: u32,
            flags: u32,
        ) -> Result<(), Self::Error> {
            self.events.push(Event::Provider(row, flags));
            Ok(())
        }
        fn set_manual(
            &mut self,
            _: &mut WizardPolicyState,
            row: u32,
            flags: u32,
        ) -> Result<(), Self::Error> {
            self.events.push(Event::Manual(row, flags));
            Ok(())
        }
        fn device_count(&mut self, _: &mut WizardPolicyState) -> Result<u32, Self::Error> {
            self.events.push(Event::Count);
            Ok(self
                .counts
                .pop_front()
                .unwrap_or(self.categories.len() as u32))
        }
        fn category(&mut self, _: &mut WizardPolicyState, row: u32) -> Result<u32, Self::Error> {
            self.events.push(Event::Category(row));
            Ok(self
                .category_script
                .pop_front()
                .unwrap_or(self.categories[row as usize]))
        }
        fn reset_motion(&mut self, _: &mut WizardPolicyState) -> Result<(), Self::Error> {
            self.events.push(Event::Reset);
            Ok(())
        }
    }

    fn initial(behavior: u32, gate: u8) -> WizardPolicyState {
        WizardPolicyState {
            words: [0; 8],
            word_50: 0x1234_5678,
            motion_track: 0x6655_4433,
            enabled_mirror: 0xa5,
            gate,
            mode_mirror: 0xb6,
            behavior,
        }
    }

    #[test]
    fn native_projection_vectors() {
        use Event::{Category as C, Count as N, Manual as M, Provider as P, Reset as R};
        let max = u32::MAX;
        let cases = [
            (0, 0, 0, 15, 3, 0, 0, false, true),
            (1, 0, 0, 0, 0, 3, 3, true, false),
            (1, 1, 0, 0, 0, 0, 0, true, false),
            (2, 0, 3, 0, 0, 3, 3, false, false),
        ];
        for (behavior, gate, policy, ps, pr, ms, mr, reset, mode) in cases {
            let mut state = initial(behavior, gate);
            let mut host = Probe::new(true, true, vec![4]);
            set_manual_policy(&mut state, &mut host, 0xfff, policy).unwrap();
            let mut expected = vec![P(max, ps), N];
            if gate == 0 {
                expected.extend([C(0); 6]);
            }
            expected.extend([P(0, pr), M(max, ms), N]);
            if gate == 0 {
                expected.extend([C(0); 6]);
            }
            expected.push(M(0, mr));
            if reset {
                expected.push(R);
            }
            assert_eq!(
                host.events, expected,
                "behavior={behavior} gate={gate} policy={policy}"
            );
            assert_eq!(state.words, [policy; 8]);
            assert_eq!(state.word_50, 0x1234_5601);
            assert_eq!(state.motion_track, if reset { max } else { 0x6655_4433 });
            assert_eq!(
                (state.mode_mirror, state.enabled_mirror),
                (u8::from(mode), 1)
            );
        }
    }

    #[test]
    fn descending_rows_and_separate_counts() {
        use Event::{Category as C, Count as N, Manual as M, Provider as P};
        let mut state = initial(0, 0);
        state.words = [0, 1, 3, 1, 1, 3, 1, 3];
        let mut host = Probe::new(true, true, vec![4, 5, 2, 0, 3, 1, 99]);
        host.counts.extend([7, 6]);
        publish_manual_policy(&mut state, &mut host).unwrap();
        let mut expected = vec![P(u32::MAX, 15), N];
        for (row, flags) in [(6, 0), (5, 0), (4, 3), (3, 0), (2, 3), (1, 0), (0, 3)] {
            expected.extend([C(row); 6]);
            expected.push(P(row, flags));
        }
        expected.extend([M(u32::MAX, 0), N]);
        for (row, flags) in [(5, 3), (4, 0), (3, 3), (2, 0), (1, 3), (0, 0)] {
            expected.extend([C(row); 6]);
            expected.push(M(row, flags));
        }
        assert_eq!(host.events, expected);
    }

    #[test]
    fn repeated_categories_can_preserve_a_previous_match() {
        let mut state = initial(0, 0);
        state.words[3] = 1;
        let mut host = Probe::new(true, false, vec![99]);
        host.category_script.extend([4, 5, 2, 0, 3, 1]);
        publish_manual_policy(&mut state, &mut host).unwrap();
        assert_eq!(host.events.last(), Some(&Event::Provider(0, 3)));
        assert!(host.category_script.is_empty());
    }

    #[derive(Default)]
    struct NoDevices;

    impl ManualPolicyHost for NoDevices {
        type Error = Infallible;
        fn has_provider(&self) -> bool {
            false
        }
        fn has_manual(&self) -> bool {
            false
        }
        fn set_provider(
            &mut self,
            _: &mut WizardPolicyState,
            _: u32,
            _: u32,
        ) -> Result<(), Self::Error> {
            unreachable!()
        }
        fn set_manual(
            &mut self,
            _: &mut WizardPolicyState,
            _: u32,
            _: u32,
        ) -> Result<(), Self::Error> {
            unreachable!()
        }
        fn device_count(&mut self, _: &mut WizardPolicyState) -> Result<u32, Self::Error> {
            unreachable!()
        }
        fn category(&mut self, _: &mut WizardPolicyState, _: u32) -> Result<u32, Self::Error> {
            unreachable!()
        }
        fn reset_motion(&mut self, _: &mut WizardPolicyState) -> Result<(), Self::Error> {
            unreachable!()
        }
    }

    #[test]
    fn masks_store_raw_words_and_publish() {
        const BITS: [u32; 8] = [1, 2, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200];
        for (before, policy) in [
            ([3, 0, 2, 3, 0, 3, 0, 2], 31),
            (
                [0x100, 0x101, 0x102, 0x103, 0x104, 0x105, 0x106, 0x107],
                0xdead_beef,
            ),
        ] {
            for mask in 0..0x400 {
                let mut state = initial(0, 1);
                state.words = before;
                set_manual_policy(&mut state, &mut NoDevices, mask, policy).unwrap();
                for (index, bit) in BITS.into_iter().enumerate() {
                    assert_eq!(
                        state.words[index],
                        if mask & bit != 0 {
                            policy
                        } else {
                            before[index]
                        },
                        "mask={mask:x} index={index}"
                    );
                }
                assert_eq!(
                    (
                        state.word_50,
                        state.motion_track,
                        state.enabled_mirror,
                        state.gate,
                        state.mode_mirror
                    ),
                    (
                        0x1234_5601,
                        0x6655_4433,
                        1,
                        1,
                        u8::from(if mask & 1 != 0 { policy } else { before[0] } != 3),
                    )
                );
            }
        }
    }
}
