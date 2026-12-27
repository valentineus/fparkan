//! Control.dll's settings block, initialized by the DLL's CRT constructor.

/// The words at Control +0x42478 through +0x424b4.
pub(crate) struct ControlGlobals {
    words: [u32; 16],
}

// Control.dll RVA 0x6350. The first word identifies the table at RVA 0x3b418.
// The byte store at +0x424a0 leaves the other three bytes unchanged.
fn initialize_6350(words: &mut [u32; 16]) {
    words[0] = 0x3b418;
    words[1] = 0x437a_0000;
    words[2] = 0x437a_0000;
    words[3] = 0x437a_0000;
    words[4] = 0x443b_8000;
    words[5] = 0x3c23_d70a;
    words[6] = 0x3c23_d70a;
    words[7] = 0x42c8_0000;
    words[8] = 0x3dcc_cccd;
    words[9] = 0x3e4c_cccd;
    words[10] = (words[10] & 0xffff_ff00) | 1;
    words[11] = 0x453b_8000;
    words[12] = 0x3e4c_cccd;
    words[13] = 0x3e99_999a;
    words[14] = 0x3dcc_cccd;
    words[15] = 0x42c8_0000;
}

impl ControlGlobals {
    /// Construct once for the engine, retaining the block across missions.
    pub(crate) fn new() -> Self {
        let mut words = [0; 16];
        initialize_6350(&mut words);
        Self { words }
    }

    /// Control.dll +0x42480, read by +0xc756 and +0xc7b5.
    pub(crate) fn resource_period(&self) -> f32 {
        f32::from_bits(self.words[2])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(words: [u32; 16]) -> Vec<u8> {
        words.into_iter().flat_map(u32::to_le_bytes).collect()
    }

    #[test]
    fn initializes_all_words_and_preserves_the_byte_padding() {
        let mut words = [0xa5a5_a5a5; 16];
        initialize_6350(&mut words);
        assert_eq!(words[0], 0x3b418);
        assert_eq!(words[1], 250.0_f32.to_bits());
        assert_eq!(words[10], 0xa5a5_a501);
        assert_eq!(words[11], 3000.0_f32.to_bits());
        assert_eq!(ControlGlobals::new().resource_period(), 250.0);
    }

    #[test]
    fn resource_period_reads_42480() {
        let mut globals = ControlGlobals::new();
        globals.words[1] = 12.0_f32.to_bits();
        globals.words[2] = 34.0_f32.to_bits();
        assert_eq!(globals.resource_period().to_bits(), 34.0_f32.to_bits());
    }

    #[test]
    #[ignore = "requires the original 32-bit GOG Control.dll"]
    fn initializes_globals_like_original() {
        let inputs: Vec<_> = [0, u32::MAX, 0xa5a5_5a5a, 0x1234_5678]
            .into_iter()
            .map(|seed| packet(std::array::from_fn(|index| seed.rotate_left(index as u32))))
            .collect();
        crate::oracle::compare_abi(
            "Control.dll",
            0x6350,
            0x42478,
            "controlglobals",
            &inputs,
            |bytes| {
                let mut words = std::array::from_fn(|index| {
                    u32::from_le_bytes(bytes[4 * index..4 * index + 4].try_into().unwrap())
                });
                initialize_6350(&mut words);
                bytes.copy_from_slice(&packet(words));
                0
            },
        );
    }
}
