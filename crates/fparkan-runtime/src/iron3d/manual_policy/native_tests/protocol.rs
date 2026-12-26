use crate::iron3d::manual_policy::{apply_manual_policy, ManualOwnerHost, ManualPolicyState};

pub(crate) const REQUEST_BYTES: usize = 36;
pub(crate) const REPLY_BYTES: usize = 420;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn store(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

pub(crate) fn encode(words: [u32; 9]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(REQUEST_BYTES + REPLY_BYTES);
    for word in words {
        packet.extend(word.to_le_bytes());
    }
    packet.resize(REQUEST_BYTES + REPLY_BYTES, 0);
    packet
}

struct Trace {
    input: [u32; 9],
    count: usize,
    events: [[u32; 7]; 8],
}

impl Trace {
    fn record(&mut self, state: &mut ManualPolicyState, event: [u32; 4]) {
        let trace = self;
        let index = trace.count;
        trace.count += 1;
        trace.events[index] = [
            event[0],
            event[1],
            event[2],
            event[3],
            state.kind,
            state.mode,
            u32::from(state.status),
        ];
        if index as u32 == trace.input[4] {
            let mask = trace.input[5];
            if mask & 1 != 0 {
                state.mode = trace.input[7];
            }
            if mask & 2 != 0 {
                state.kind = trace.input[6];
            }
            if mask & 4 != 0 {
                state.status = trace.input[8] as u8;
            }
        }
    }
}

impl ManualOwnerHost for Trace {
    type Error = std::convert::Infallible;
    fn set_policy(
        &mut self,
        state: &mut ManualPolicyState,
        mask: u32,
        policy: u32,
    ) -> Result<(), Self::Error> {
        self.record(state, [1, mask, policy, 0]);
        Ok(())
    }

    fn set_actor(
        &mut self,
        state: &mut ManualPolicyState,
        group: u32,
        selector: u32,
        value: u32,
    ) -> Result<(), Self::Error> {
        self.record(state, [2, group, selector, value]);
        Ok(())
    }

    fn command(
        &mut self,
        state: &mut ManualPolicyState,
        command: u32,
        value: u32,
    ) -> Result<(), Self::Error> {
        self.record(state, [3, command, value, 0]);
        Ok(())
    }
}

pub(crate) fn execute(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(REQUEST_BYTES);
    assert_eq!(output.len(), REPLY_BYTES);
    let words = std::array::from_fn(|index| word(input, index * 4));
    let mut state = ManualPolicyState {
        kind: words[0],
        mode: words[1],
        status: words[3] as u8,
    };
    let mut trace = Trace {
        input: words,
        count: 0,
        events: [[0; 7]; 8],
    };
    apply_manual_policy(&mut state, words[2], &mut trace).unwrap();
    output.fill(0);
    output[..0xc0].fill(0xa5);
    store(output, 0x2c, state.kind);
    store(output, 0x3c, 0);
    store(output, 0x48, 0);
    store(output, 0x54, 0);
    store(output, 0x9c, state.mode);
    output[0xa2] = state.status;
    store(output, 0xc0, trace.count as u32);
    for (index, event) in trace.events.iter().enumerate() {
        for (field, value) in event.iter().enumerate() {
            store(output, 0xc4 + index * 28 + field * 4, *value);
        }
    }
    0
}
