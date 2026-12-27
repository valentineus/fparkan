//! Control.dll's settings block, initialized by the DLL's CRT constructor.

/// Control.dll's settings and the geometry options under test.
pub(crate) struct ControlGlobals {
    /// Words at +0x42478 through +0x424b4.
    words: [u32; 16],
    /// The live block at +0x436e0 through +0x436ec.
    #[cfg(test)]
    impact_options: [u32; 4],
}

// Read-only words at Control.dll +0x3bbf0 through +0x3bc1c.
#[cfg(test)]
const IMPACT_FLAG_WORDS: [u32; 12] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048];

// Control.dll 0x12680. CRT writes the OR of the read-only words to +0x435f8.
#[cfg(test)]
fn initialize_12680(source: &mut u32) {
    let mut value = IMPACT_FLAG_WORDS[10];
    for index in (1..=9).rev() {
        value |= IMPACT_FLAG_WORDS[index];
    }
    value |= IMPACT_FLAG_WORDS[11];
    value |= IMPACT_FLAG_WORDS[0];
    *source = value;
}

// Control.dll 0x126f0. The source is read from +0x435f8.
#[cfg(test)]
fn initialize_126f0(source: u32, options: &mut [u32; 4]) {
    options[3] = 1;
    options[0] = source;
    options[1] = 0;
    options[2] = 0;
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
        #[cfg(test)]
        let impact_options = {
            // The CRT table invokes +0x12680 immediately before +0x126f0.
            let mut source = 0;
            initialize_12680(&mut source);
            let mut options = [0; 4];
            initialize_126f0(source, &mut options);
            options
        };
        Self {
            words,
            #[cfg(test)]
            impact_options,
        }
    }

    /// Control.dll +0x42480, read by +0xc756 and +0xc7b5.
    pub(crate) fn resource_period(&self) -> f32 {
        f32::from_bits(self.words[2])
    }

    /// Control +0x424a0 and +0x424a4, used by the detached impact test path.
    #[cfg(test)]
    pub(crate) fn detached_settings(&self) -> (u8, u32) {
        (self.words[10] as u8, self.words[11])
    }

    /// Control.dll +0x436e0, passed to AniMesh +0xf760.
    #[cfg(test)]
    pub(super) fn impact_options(&self) -> &[u32; 4] {
        &self.impact_options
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
    fn impact_options_snapshot_the_source() {
        let mut source = 0xdead_beef;
        initialize_12680(&mut source);
        assert_eq!(source, 0xfff);
        let mut options = [u32::MAX; 4];
        initialize_126f0(source, &mut options);
        source = 0x1234_5678;
        assert_eq!(source, 0x1234_5678);
        assert_eq!(options, [0xfff, 0, 0, 1]);
        assert_eq!(ControlGlobals::new().impact_options(), &options);
    }

    fn read_word(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    fn write_word(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    #[ignore = "requires the GOG Control.dll and the x86 global options oracle"]
    fn native_12680_126f0_startup_and_snapshots() {
        const MEMORY: usize = 0x120;
        const REQUEST: usize = 4 + MEMORY;
        const SOURCE: usize = 0x18;
        const OPTIONS: usize = 0x100;
        let executable =
            std::env::var_os("FPARKAN_CONTROL_GLOBAL_OPTIONS_ORACLE").expect("oracle executable");
        let dll = std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll path");
        let mut command = std::process::Command::new(executable);
        command.arg(dll);
        let mut startup = vec![0; REQUEST + MEMORY];
        write_word(&mut startup, 0, 2);
        let mut inputs = vec![startup];
        for mode in [0, 1] {
            for seed in 0..128_u32 {
                let mut state = seed;
                let mut packet = vec![0; REQUEST + MEMORY];
                write_word(&mut packet, 0, mode);
                for byte in &mut packet[4..REQUEST] {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    *byte = (state >> 24) as u8;
                }
                write_word(
                    &mut packet,
                    4 + SOURCE,
                    [0, u32::MAX, state][seed as usize % 3],
                );
                inputs.push(packet);
            }
        }
        let results = crate::oracle::standalone_results(command, REQUEST, MEMORY, &inputs);
        for (case, (input, (_, expected))) in inputs.iter().zip(results).enumerate() {
            let native = &expected[REQUEST..];
            if read_word(input, 0) == 2 {
                assert_eq!(read_word(native, SOURCE), 0xfff);
                assert_eq!(
                    std::array::from_fn::<_, 4, _>(|i| read_word(native, OPTIONS + i * 4)),
                    [0xfff, 0, 0, 1]
                );
                continue;
            }
            let mut memory = input[4..REQUEST].to_vec();
            let mut source = read_word(&memory, SOURCE);
            if read_word(input, 0) == 1 {
                initialize_12680(&mut source);
                write_word(&mut memory, SOURCE, source);
            }
            let mut options = std::array::from_fn(|i| read_word(&memory, OPTIONS + i * 4));
            initialize_126f0(source, &mut options);
            for (i, word) in options.into_iter().enumerate() {
                write_word(&mut memory, OPTIONS + i * 4, word);
            }
            assert_eq!(memory, native, "Control.dll +0x12680/+0x126f0 case {case}");
        }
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
