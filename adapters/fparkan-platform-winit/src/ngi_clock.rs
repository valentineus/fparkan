//! Native source for Ngi32.dll's raw counter.

use std::fmt;

/// Failure to establish the original x86 clock environment on this host.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NgiClockError {
    UnsupportedPlatform,
    UnsupportedProcessor {
        architecture: u16,
        processor_type: u32,
    },
}

impl fmt::Display for NgiClockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UnsupportedPlatform => write!(f, "Ngi32 clock requires Windows x86-64"),
            Self::UnsupportedProcessor { architecture, processor_type } => write!(
                f,
                "Ngi32 x86 processor view is unestablished for architecture {architecture}, type {processor_type}"
            ),
        }
    }
}

impl std::error::Error for NgiClockError {}

/// Ngi32's unscaled counter, initialized once from the original CPU feature test.
#[derive(Clone, Copy, Debug)]
pub struct NgiClock {
    features: u32,
}

impl NgiClock {
    /// Establish the processor feature word used by DllMain 0x2e2e.
    pub fn new() -> Result<Self, NgiClockError> {
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            static FEATURES: std::sync::OnceLock<Result<u32, NgiClockError>> =
                std::sync::OnceLock::new();
            let features = *FEATURES.get_or_init(windows::initialize_features);
            features.map(|features| Self { features })
        }
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        {
            Err(NgiClockError::UnsupportedPlatform)
        }
    }

    /// One call to Ngi32 0x45b0. Units depend on the selected native counter.
    pub fn ticks(&self) -> u64 {
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            fparkan_x87::ngi32::clock::get_clocks_45b0(self.features, &mut windows::NativeSource)
        }
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        {
            let _ = self.features;
            unreachable!("NgiClock cannot be initialized on this platform")
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows {
    use super::NgiClockError;
    use fparkan_x87::ngi32::clock::{read_timestamp_counter, ClockSource};
    use fparkan_x87::ngi32::cpu::{
        cpu_features_15a90, CpuWin32, NativeProcessor, OsVersionInfoA, SystemInfo,
    };
    use windows_sys::Win32::System::Performance::QueryPerformanceCounter;
    use windows_sys::Win32::System::SystemInformation::{
        GetSystemInfo, GetVersionExA, OSVERSIONINFOA, PROCESSOR_ARCHITECTURE_AMD64, SYSTEM_INFO,
    };

    // GetSystemInfo in the original x86 process under WOW64 reports Intel
    // Pentium (586). The x64 view reports AMD64 (8664). The x86 oracle checks
    // this projection against both the API result and DllMain's feature word.
    fn wow64_processor_type(architecture: u16, processor_type: u32) -> Option<u32> {
        match (architecture, processor_type) {
            (PROCESSOR_ARCHITECTURE_AMD64, 8664) => Some(586),
            _ => None,
        }
    }

    struct WindowsCpu {
        processor_type: u32,
    }

    impl CpuWin32 for WindowsCpu {
        fn get_system_info(&mut self, info: &mut SystemInfo) {
            // 0x15a90 reads only dwProcessorType at x86 offset 0x18.
            info.fill(0);
            info[6] = self.processor_type;
        }

        fn get_version_ex_a(&mut self, info: &mut OsVersionInfoA) -> u32 {
            let mut version = OSVERSIONINFOA {
                dwOSVersionInfoSize: info[0],
                ..Default::default()
            };
            // SAFETY: version is a local OSVERSIONINFOA with its size set.
            let result = unsafe { GetVersionExA(&mut version) } as u32;
            info[1] = version.dwMajorVersion;
            info[2] = version.dwMinorVersion;
            info[3] = version.dwBuildNumber;
            info[4] = version.dwPlatformId;
            for (out, bytes) in info[5..]
                .iter_mut()
                .zip(version.szCSDVersion.chunks_exact(4))
            {
                *out = u32::from_le_bytes([
                    bytes[0] as u8,
                    bytes[1] as u8,
                    bytes[2] as u8,
                    bytes[3] as u8,
                ]);
            }
            result
        }
    }

    pub(super) fn initialize_features() -> Result<u32, NgiClockError> {
        let mut system = SYSTEM_INFO::default();
        // SAFETY: GetSystemInfo writes one local SYSTEM_INFO.
        unsafe { GetSystemInfo(&mut system) };
        // SAFETY: GetSystemInfo initialized the SYSTEM_INFO union.
        let architecture = unsafe { system.Anonymous.Anonymous.wProcessorArchitecture };
        let processor_type = wow64_processor_type(architecture, system.dwProcessorType).ok_or(
            NgiClockError::UnsupportedProcessor {
                architecture,
                processor_type: system.dwProcessorType,
            },
        )?;
        Ok(cpu_features_15a90(
            &mut WindowsCpu { processor_type },
            &mut NativeProcessor,
        ))
    }

    pub(super) struct NativeSource;

    impl ClockSource for NativeSource {
        fn query_performance_counter(&mut self) -> u64 {
            query_performance_counter_from(0, |value| {
                // SAFETY: value is a writable local LARGE_INTEGER.
                unsafe { QueryPerformanceCounter(value) }
            })
        }

        fn read_timestamp_counter(&mut self) -> u64 {
            read_timestamp_counter()
        }
    }

    fn query_performance_counter_from(initial: i64, call: impl FnOnce(&mut i64) -> i32) -> u64 {
        let mut value = initial;
        let _return_value = call(&mut value);
        value as u64
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::ngi_clock::NgiClock;

        #[test]
        fn processor_projection_is_limited_to_the_wow64_view() {
            assert_eq!(
                wow64_processor_type(PROCESSOR_ARCHITECTURE_AMD64, 8664),
                Some(586)
            );
            assert_eq!(
                wow64_processor_type(PROCESSOR_ARCHITECTURE_AMD64, 586),
                None
            );
            assert_eq!(wow64_processor_type(12, 8664), None);
        }

        #[test]
        fn native_clock_initializes_and_reads() {
            let clock = NgiClock::new().unwrap();
            assert_ne!(clock.features & fparkan_x87::ngi32::clock::RDTSC_FEATURE, 0);
            let first = clock.ticks();
            let second = clock.ticks();
            assert!(second >= first);
        }

        #[test]
        fn qpc_failure_return_is_ignored_and_written_buffer_is_returned() {
            let ticks = query_performance_counter_from(0, |out| {
                *out = 0x89ab_cdef_0123_4567_u64 as i64;
                0
            });
            assert_eq!(ticks, 0x89ab_cdef_0123_4567);
        }

        #[test]
        fn qpc_failure_without_a_write_preserves_the_supplied_buffer() {
            // The original +0x45bf does not initialize this stack slot.
            // Its no-write result is the caller's prior bytes and is therefore
            // unspecified. This seeded case tests buffer ordering only.
            let initial = 0x7654_3210_fedc_ba98_u64 as i64;
            let ticks = query_performance_counter_from(initial, |_| 0);
            assert_eq!(ticks, initial as u64);
        }

        #[test]
        #[ignore = "requires the built x86 Ngi32 oracle and the GOG DLL"]
        fn native_feature_word_matches_original_x86_dll() {
            use std::path::Path;
            use std::process::Command;
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let gog = std::env::var_os("FPARKAN_GOG_DIR")
                .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
            let output = Command::new(root.join("target/oracle/ngi_clock.exe"))
                .arg(Path::new(&gog).join("Ngi32.dll"))
                .output()
                .expect("run the x86 Ngi32 oracle");
            assert!(output.status.success(), "{output:?}");
            let stdout = String::from_utf8(output.stdout).unwrap();
            let word = stdout
                .split("initial_features=")
                .nth(1)
                .and_then(|line| line.split_whitespace().next())
                .expect("oracle feature word");
            assert_eq!(
                NgiClock::new().unwrap().features,
                u32::from_str_radix(word, 16).unwrap()
            );
            assert!(stdout.contains("qpc=32/32 rdtsc=32/32 checked=64"));
        }
    }
}
