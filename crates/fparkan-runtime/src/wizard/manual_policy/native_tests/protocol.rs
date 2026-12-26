use crate::wizard::manual_policy::{
    publish_manual_policy, set_manual_policy, ManualPolicyHost, WizardPolicyState,
};
use std::convert::Infallible;

pub(crate) const REQUEST_BYTES: usize = 144;
pub(crate) const REPLY_BYTES: usize = 13236;
const STEP_BYTES: usize = 4412;
const EVENT_BYTES: usize = 68;
const MAX_STEPS: usize = 3;
const MAX_EVENTS: usize = 64;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn store(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

pub(crate) fn encode(words: [u32; 36]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(REQUEST_BYTES + REPLY_BYTES);
    for word in words {
        packet.extend(word.to_le_bytes());
    }
    packet.resize(REQUEST_BYTES + REPLY_BYTES, 0);
    packet
}

fn state_words(state: &WizardPolicyState) -> [u32; 14] {
    let mut words = [0; 14];
    words[..8].copy_from_slice(&state.words);
    words[8..].copy_from_slice(&[
        state.word_50,
        state.motion_track,
        u32::from(state.enabled_mirror),
        u32::from(state.gate),
        u32::from(state.mode_mirror),
        state.behavior,
    ]);
    words
}

fn write_state(output: &mut [u8], state: &WizardPolicyState) {
    for (index, word) in state_words(state).into_iter().enumerate() {
        store(output, index * 4, word);
    }
}

struct Host {
    provider: bool,
    manual: bool,
    count: u32,
    source: u32,
    tags: [u32; 4],
    categories: [u32; 4],
    events: [[u32; 17]; MAX_EVENTS],
    event_count: usize,
}

impl Host {
    fn record(&mut self, state: &WizardPolicyState, kind: u32, row: u32, value: u32) {
        assert!(self.event_count < MAX_EVENTS);
        let event = &mut self.events[self.event_count];
        event[..3].copy_from_slice(&[kind, row, value]);
        event[3..].copy_from_slice(&state_words(state));
        self.event_count += 1;
    }
}

impl ManualPolicyHost for Host {
    type Error = Infallible;
    fn has_provider(&self) -> bool {
        self.provider
    }
    fn has_manual(&self) -> bool {
        self.manual
    }
    fn set_provider(
        &mut self,
        state: &mut WizardPolicyState,
        row: u32,
        flags: u32,
    ) -> Result<(), Self::Error> {
        self.record(state, 1, row, flags);
        Ok(())
    }
    fn set_manual(
        &mut self,
        state: &mut WizardPolicyState,
        row: u32,
        flags: u32,
    ) -> Result<(), Self::Error> {
        self.record(state, 2, row, flags);
        Ok(())
    }
    fn device_count(&mut self, state: &mut WizardPolicyState) -> Result<u32, Self::Error> {
        self.record(state, 3, 0, self.count);
        Ok(self.count)
    }
    fn category(&mut self, state: &mut WizardPolicyState, row: u32) -> Result<u32, Self::Error> {
        assert!(row < self.count);
        let index = row as usize;
        let category = if self.source == 0 {
            self.categories[index]
        } else {
            crate::control::category_word(0x3ccc8 + self.tags[index] * 4).unwrap()
        };
        self.record(state, 4, row, category);
        Ok(category)
    }
    fn reset_motion(&mut self, state: &mut WizardPolicyState) -> Result<(), Self::Error> {
        self.record(state, 5, 0, 0);
        Ok(())
    }
}

pub(crate) fn execute(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(REQUEST_BYTES);
    assert_eq!(output.len(), REPLY_BYTES);
    let get = |index: usize| word(input, index * 4);
    assert!(get(16) <= 4 && get(17) <= 1 && (1..=MAX_STEPS as u32).contains(&get(26)));
    assert!(get(10) <= 255 && get(11) <= 255 && get(12) <= 255);
    let mut state = WizardPolicyState {
        words: std::array::from_fn(get),
        word_50: get(8),
        motion_track: get(9),
        enabled_mirror: get(10) as u8,
        gate: get(11) as u8,
        mode_mirror: get(12) as u8,
        behavior: get(13),
    };
    let mut host = Host {
        provider: get(14) != 0,
        manual: get(15) != 0,
        count: get(16),
        source: get(17),
        tags: std::array::from_fn(|i| get(18 + i)),
        categories: std::array::from_fn(|i| get(22 + i)),
        events: [[0; 17]; MAX_EVENTS],
        event_count: 0,
    };
    output.fill(0);
    for step in 0..get(26) as usize {
        host.events.fill([0; 17]);
        host.event_count = 0;
        match get(27 + step * 3) {
            0 => set_manual_policy(
                &mut state,
                &mut host,
                get(28 + step * 3),
                get(29 + step * 3),
            ),
            1 => publish_manual_policy(&mut state, &mut host),
            entry => panic!("invalid wizard entry {entry}"),
        }
        .unwrap();
        let reply = &mut output[step * STEP_BYTES..(step + 1) * STEP_BYTES];
        write_state(reply, &state);
        store(reply, 56, host.event_count as u32);
        for (index, event) in host.events.iter().enumerate() {
            for (field, value) in event.iter().enumerate() {
                store(reply, 60 + index * EVENT_BYTES + field * 4, *value);
            }
        }
    }
    0
}
