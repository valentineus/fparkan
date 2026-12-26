use std::sync::Arc;

pub(crate) const STATE_BYTES: usize = 0x9c;
pub(crate) const CONTACT_BYTES: usize = 16;

/// The pose endpoints and contact rows of the CTLD state table used by
/// `Control.dll+0x19df0`. Contact IDs still belong to the owning component.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PreparedControlSupports {
    states: Vec<PreparedControlSupportState>,
    rows: Vec<[u32; 4]>,
    rows_per_state: usize,
    transition_weights: Arc<[u32]>,
}

/// Fixed words copied into a live Control state by RVA 0x1730.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PreparedControlSupportState {
    /// Authored DWORDs at +0x00..+0x98. The live +0x9c contact pointer is separate.
    pub words: [u32; STATE_BYTES / 4],
    /// Raw +0x9c left by the 40-word copy only when contact count is zero.
    pub empty_contact_word: Option<u32>,
}

impl PreparedControlSupportState {
    /// AniMesh phase endpoint pairs at state offsets +0x0c and +0x14.
    #[must_use]
    pub fn endpoints(&self) -> [[u32; 2]; 2] {
        let words = &self.words;
        [[words[3], words[4]], [words[5], words[6]]]
    }

    /// Entry values of the fields at +0x58..+0x8c that 0x19df0 updates.
    #[must_use]
    pub fn result(&self) -> [u32; 14] {
        self.words[0x58 / 4..0x90 / 4].try_into().unwrap()
    }
}

impl PreparedControlSupports {
    /// Authored state order, including states without any contact rows.
    pub fn states(
        &self,
    ) -> impl ExactSizeIterator<Item = (&PreparedControlSupportState, &[[u32; 4]])> + '_ {
        self.states.iter().enumerate().map(|(index, state)| {
            let start = index * self.rows_per_state;
            (state, &self.rows[start..start + self.rows_per_state])
        })
    }

    /// The contact count from the CTLD header shared by the authored states.
    pub fn rows_per_state(&self) -> usize {
        self.rows_per_state
    }

    /// The unmodified CTLD matrix passed to Control.dll RVA 0x1790.
    /// Each row holds the incoming weights for one destination state.
    #[must_use]
    pub fn authored_transition_weights(&self) -> &[u32] {
        &self.transition_weights
    }

    /// Fixed portion of the authored state by its original ordinal.
    #[must_use]
    pub fn state(&self, index: u32) -> Option<&PreparedControlSupportState> {
        self.states.get(index as usize)
    }
}

// Control.dll RVA 0x8b10 and 0x1730. The live root's fixed state records
// point to separate 16-byte contact rows copied from the authored payload.
pub(crate) fn decode(
    states: &[u8],
    stride: usize,
    rows_per_state: usize,
    transition_bytes: &[u8],
    next_word: Option<u32>,
) -> PreparedControlSupports {
    let read = |bytes: &[u8], offset: usize| {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    };
    let count = states.len() / stride;
    let mut result = PreparedControlSupports {
        states: Vec::with_capacity(count),
        rows: Vec::with_capacity(count * rows_per_state),
        rows_per_state,
        transition_weights: transition_bytes
            .chunks_exact(4)
            .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
            .collect(),
    };
    for (index, state) in states.chunks_exact(stride).enumerate() {
        let empty_contact_word = if rows_per_state != 0 {
            None
        } else if index + 1 == count {
            next_word
        } else {
            Some(read(states, (index + 1) * stride))
        };
        result.states.push(PreparedControlSupportState {
            words: std::array::from_fn(|index| read(state, index * 4)),
            empty_contact_word,
        });
        result.rows.extend(
            state[STATE_BYTES..]
                .chunks_exact(CONTACT_BYTES)
                .map(|row| std::array::from_fn(|index| read(row, index * 4))),
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_state_order_and_raw_endpoint_and_contact_words() {
        const STRIDE: usize = STATE_BYTES + 2 * CONTACT_BYTES;
        let mut payload = [0_u8; STRIDE * 2];
        let mut write = |state: usize, offset: usize, value: u32| {
            let at = state * STRIDE + offset;
            payload[at..at + 4].copy_from_slice(&value.to_le_bytes());
        };
        write(0, 0x0c, 0x8000_0000);
        write(0, 0x04, 0x0008_50c7);
        write(0, 0x14, 0x7fc0_4321);
        write(0, 0x58, 0x8000_0000);
        write(0, STATE_BYTES + 4, 0x125);
        write(0, STATE_BYTES + 16, 2);
        write(0, STATE_BYTES + 20, 0x205);
        write(1, 0x10, 0x3f80_0000);
        write(1, 0x18, 0xbf80_0000);
        write(1, 0x8c, 0x7fc0_9876);
        write(1, 0x98, 0x7654_3210);
        write(1, STATE_BYTES, 2);
        write(1, STATE_BYTES + 28, 0x8000_0000);

        let weights = [0x8000_0000u32, 2, 0x7fc0_0001, 4];
        let transition_bytes = weights.map(u32::to_le_bytes);
        let decoded = decode(&payload, STRIDE, 2, transition_bytes.as_flattened(), None);
        assert_eq!(decoded.authored_transition_weights(), weights);
        assert_eq!(decoded.rows_per_state(), 2);
        let groups: Vec<_> = decoded.states().collect();
        assert_eq!(
            groups
                .iter()
                .map(|(state, rows)| (state.endpoints(), *rows))
                .collect::<Vec<_>>(),
            [
                (
                    [[0x8000_0000, 0], [0x7fc0_4321, 0]],
                    &[[0, 0x125, 0, 0], [2, 0x205, 0, 0]][..],
                ),
                (
                    [[0, 0x3f80_0000], [0, 0xbf80_0000]],
                    &[[2, 0, 0, 0], [0, 0, 0, 0x8000_0000]][..],
                ),
            ],
        );
        assert_eq!(groups[0].0.words[1], 0x0008_50c7);
        assert_eq!(groups[1].0.words[38], 0x7654_3210);
        assert_eq!(groups[0].0.empty_contact_word, None);
        assert_eq!(groups[0].0.result()[0], 0x8000_0000);
        assert_eq!(groups[1].0.result()[13], 0x7fc0_9876);
        assert!(groups[0].0.result()[1..].iter().all(|&word| word == 0));
        assert!(groups[1].0.result()[..13].iter().all(|&word| word == 0));
        let zero_rows = decode(
            &payload[..2 * STATE_BYTES],
            STATE_BYTES,
            0,
            transition_bytes.as_flattened(),
            Some(0x1234_5678),
        );
        assert!(zero_rows.states().next().unwrap().1.is_empty());
        assert_eq!(zero_rows.state(0).unwrap().empty_contact_word, Some(0));
        assert_eq!(
            zero_rows.state(1).unwrap().empty_contact_word,
            Some(0x1234_5678),
        );
    }
}
