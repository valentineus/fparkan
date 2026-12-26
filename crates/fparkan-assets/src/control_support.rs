pub(crate) const STATE_BYTES: usize = 0x9c;
pub(crate) const CONTACT_BYTES: usize = 16;

/// The pose endpoints and contact rows of the CTLD state table used by
/// `Control.dll+0x19df0`. Contact IDs still belong to the owning component.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PreparedControlSupports {
    endpoints: Vec<[[u32; 2]; 2]>,
    rows: Vec<[u32; 4]>,
    rows_per_state: usize,
}

impl PreparedControlSupports {
    /// Authored state order, including states without any contact rows.
    pub fn states(&self) -> impl ExactSizeIterator<Item = ([[u32; 2]; 2], &[[u32; 4]])> + '_ {
        self.endpoints.iter().enumerate().map(|(index, &phase)| {
            let start = index * self.rows_per_state;
            (phase, &self.rows[start..start + self.rows_per_state])
        })
    }

    /// The contact count from the CTLD header shared by the authored states.
    pub fn rows_per_state(&self) -> usize {
        self.rows_per_state
    }
}

// Control.dll RVA 0x8b10 and 0x1730. The live root's fixed state records
// point to separate 16-byte contact rows copied from the authored payload.
pub(crate) fn decode(
    states: &[u8],
    stride: usize,
    rows_per_state: usize,
) -> PreparedControlSupports {
    let read = |bytes: &[u8], offset: usize| {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    };
    let count = states.len() / stride;
    let mut result = PreparedControlSupports {
        endpoints: Vec::with_capacity(count),
        rows: Vec::with_capacity(count * rows_per_state),
        rows_per_state,
    };
    for state in states.chunks_exact(stride) {
        result.endpoints.push([
            [read(state, 0x0c), read(state, 0x10)],
            [read(state, 0x14), read(state, 0x18)],
        ]);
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
        write(0, 0x14, 0x7fc0_4321);
        write(0, STATE_BYTES + 4, 0x125);
        write(0, STATE_BYTES + 16, 2);
        write(0, STATE_BYTES + 20, 0x205);
        write(1, 0x10, 0x3f80_0000);
        write(1, 0x18, 0xbf80_0000);
        write(1, STATE_BYTES, 2);
        write(1, STATE_BYTES + 28, 0x8000_0000);

        let decoded = decode(&payload, STRIDE, 2);
        assert_eq!(decoded.rows_per_state(), 2);
        assert_eq!(
            decoded.states().collect::<Vec<_>>(),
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
        let zero_rows = decode(&payload[..STATE_BYTES], STATE_BYTES, 0);
        assert!(zero_rows.states().next().unwrap().1.is_empty());
    }
}
