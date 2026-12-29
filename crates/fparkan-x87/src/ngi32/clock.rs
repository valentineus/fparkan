//! The raw counter exported by Ngi32.dll as ordinal 52.

/// .data 0x3a158, set by DllMain 0x2e2e from 0x15a90.
pub const RDTSC_FEATURE: u32 = 0x0002_0000;

/// The two external time sources of Ngi32.dll 0x45b0.
pub trait ClockSource {
    fn query_performance_counter(&mut self) -> u64;
    fn read_timestamp_counter(&mut self) -> u64;
}

/// Ngi32.dll 0x45b0. EDX:EAX is the unscaled counter, with no frequency conversion.
pub fn get_clocks_45b0(features: u32, source: &mut impl ClockSource) -> u64 {
    if features & RDTSC_FEATURE != 0 {
        source.read_timestamp_counter()
    } else {
        source.query_performance_counter()
    }
}

/// Bare RDTSC, as at Ngi32.dll 0x45d6. This does not serialize the processor.
#[inline]
pub fn read_timestamp_counter() -> u64 {
    // SAFETY: RDTSC is available on the supported x86-64 and SSE2 x86 targets.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::x86_64::_rdtsc()
    }
    #[cfg(target_arch = "x86")]
    unsafe {
        core::arch::x86::_rdtsc()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Source(Vec<u8>);

    impl ClockSource for Source {
        fn query_performance_counter(&mut self) -> u64 {
            self.0.push(0);
            0x89ab_cdef_0123_4567
        }

        fn read_timestamp_counter(&mut self) -> u64 {
            self.0.push(1);
            0xfedc_ba98_7654_3210
        }
    }

    #[test]
    fn clock_selects_one_source_and_preserves_both_words() {
        for bit in 0..32 {
            for features in [0, u32::MAX, 1 << bit, !(1 << bit)] {
                let mut source = Source(Vec::new());
                let rdtsc = features & RDTSC_FEATURE != 0;
                let expected = if rdtsc {
                    0xfedc_ba98_7654_3210
                } else {
                    0x89ab_cdef_0123_4567
                };
                assert_eq!(get_clocks_45b0(features, &mut source), expected);
                assert_eq!(source.0, [u8::from(rdtsc)]);
            }
        }
    }
}
