//! Ngi32.dll processor feature detection 0x15a90.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//!
//! `captured_launch_gives_the_captured_feature_word` feeds the answers of the
//! windowed launch of the original on this machine (CDB log
//! `render-init-batch-20261213-103958/windowed-800x600x32/native.log`):
//! `==CPU SYSTEM_INFO` (dwProcessorType 0x24a), `==CPU CPUID0` (leaf 0 and
//! the leaf-1 EDX), `==CPU GetVersionExA` (BOOL 1, size 0x94, 6.2 build
//! 0x23f0, platform 2), `==CPU SSE_PROBE completed`, and checks `==CPU
//! RESULT esi=03028000`. The batch did not print the extended leaves; the
//! vector takes 0x80000000 EAX 0x80000027 and 0x80000001 EDX 0x2fd3fbff as
//! CPUID returns them on this processor (the captured result has bit
//! 0x800000 clear, which needs either of them to stop the 3DNow! branch).
//! `this_processor_gives_the_captured_feature_word` runs the real CPUID and
//! MOVLHPS with the captured OS answers and expects the same word when this
//! processor answers leaves 0 and 1 as captured.
//!
//! The synthetic vectors cover every branch of the ASM (their expected
//! values are written from the disassembly): processor types 486, 586,
//! above 586 and below 586, the leaf-0 EAX bit 1, MMX, SSE with each
//! GetVersionExA outcome (failure, Windows 95 before build 0x457, the 16-bit
//! build compare, each non-matching field), the probe completing and
//! faulting, and the vendor and extended-leaf tests. The faulting probe
//! (handler 0x15ba3) is not reachable on x86-64: covered by the synthetic
//! vector only.

use crate::ngi32::cpu::{
    cpu_features_15a90, CpuWin32, NativeProcessor, OsVersionInfoA, Processor, SystemInfo,
};

// ==CPU SYSTEM_INFO
const SYSTEM_INFO: SystemInfo = [
    0x0000_0000,
    0x0000_1000,
    0x0001_0000,
    0x7ffe_ffff,
    0x0000_0fff,
    0x0000_000c,
    0x0000_024a,
    0x0001_0000,
    0x6102_0019,
];
// ==CPU GetVersionExA=00000001: the five dwords the log dumped; szCSDVersion
// was not dumped (0x15a90 does not read it).
const VERSION: [u32; 5] = [0x94, 6, 2, 0x23f0, 2];
// ==CPU CPUID0 eax=0000000d ebx=68747541 edx=69746e65 ecx=444d4163
const LEAF0: [u32; 4] = [0xd, 0x6874_7541, 0x444d_4163, 0x6974_6e65];
// ==CPU CPUID0 ... CPUID1.edx=178bfbff
const LEAF1_EDX: u32 = 0x178b_fbff;
// ==CPU RESULT esi=03028000
const RESULT: u32 = 0x0302_8000;

struct Os {
    info: SystemInfo,
    version: Option<[u32; 5]>,
    log: Vec<String>,
}

impl Os {
    fn new(kind: u32, version: Option<[u32; 5]>) -> Self {
        let mut info = SYSTEM_INFO;
        info[6] = kind;
        Os {
            info,
            version,
            log: Vec::new(),
        }
    }
}

impl CpuWin32 for Os {
    fn get_system_info(&mut self, info: &mut SystemInfo) {
        self.log.push("GetSystemInfo".into());
        *info = self.info;
    }

    fn get_version_ex_a(&mut self, info: &mut OsVersionInfoA) -> u32 {
        self.log.push(format!("GetVersionExA {:#x}", info[0]));
        match self.version {
            Some(words) => {
                info[..5].copy_from_slice(&words);
                1
            }
            None => 0,
        }
    }
}

struct Cpu {
    leaves: Vec<(u32, [u32; 4])>,
    probe: bool,
    log: Vec<String>,
}

impl Cpu {
    fn new(leaf0: [u32; 4], edx: u32, extended: [u32; 2], probe: bool) -> Self {
        Cpu {
            leaves: vec![
                (0, leaf0),
                (1, [0, 0, 0, edx]),
                (0x8000_0000, [extended[0], 0, 0, 0]),
                (0x8000_0001, [0, 0, 0, extended[1]]),
            ],
            probe,
            log: Vec::new(),
        }
    }
}

impl Processor for Cpu {
    fn cpuid(&mut self, leaf: u32) -> [u32; 4] {
        self.log.push(format!("CPUID {leaf:#x}"));
        self.leaves
            .iter()
            .find(|(l, _)| *l == leaf)
            .expect("a leaf answer")
            .1
    }

    fn movlhps_probe(&mut self) -> bool {
        self.log.push("MOVLHPS".into());
        self.probe
    }
}

const AMD: [u32; 4] = LEAF0;
const INTEL: [u32; 4] = [0xd, 0x756e_6547, 0x6c65_746e, 0x4965_6e69];
const NT: Option<[u32; 5]> = Some([0x94, 5, 1, 2600, 2]);

fn run(os: &mut Os, cpu: &mut Cpu) -> u32 {
    cpu_features_15a90(os, cpu)
}

#[test]
fn captured_launch_gives_the_captured_feature_word() {
    let mut os = Os::new(0x24a, Some(VERSION));
    let mut cpu = Cpu::new(LEAF0, LEAF1_EDX, [0x8000_0027, 0x2fd3_fbff], true);
    assert_eq!(run(&mut os, &mut cpu), RESULT);
    assert_eq!(os.log, ["GetSystemInfo", "GetVersionExA 0x94"]);
    assert_eq!(
        cpu.log,
        [
            "CPUID 0x0",
            "CPUID 0x1",
            "MOVLHPS",
            "CPUID 0x80000000",
            "CPUID 0x80000001"
        ]
    );
}

#[test]
fn this_processor_gives_the_captured_feature_word() {
    let mut native = NativeProcessor;
    let leaf0 = native.cpuid(0);
    let leaf1 = native.cpuid(1);
    if leaf0 != LEAF0 || leaf1[3] != LEAF1_EDX {
        // Another processor: the captured word does not apply.
        return;
    }
    let mut os = Os::new(0x24a, Some(VERSION));
    assert_eq!(cpu_features_15a90(&mut os, &mut native), RESULT);
}

#[test]
fn processor_types_below_586_skip_cpuid() {
    for (kind, expected) in [(0x1e6, 0x1_0000), (0x182, 0), (0x249, 0), (0, 0)] {
        let mut os = Os::new(kind, NT);
        let mut cpu = Cpu::new(AMD, u32::MAX, [1, u32::MAX], true);
        assert_eq!(run(&mut os, &mut cpu), expected, "type {kind:#x}");
        assert!(cpu.log.is_empty(), "type {kind:#x}");
        assert_eq!(os.log, ["GetSystemInfo"]);
    }
}

#[test]
fn processor_type_586_and_above() {
    // Only 586 sets 0x20000; any type above it runs CPUID without it.
    for (kind, base) in [(0x24a, 0x2_0000), (0x24b, 0), (0x21d8, 0)] {
        let mut os = Os::new(kind, NT);
        let mut cpu = Cpu::new(INTEL, 0, [0, 0], true);
        assert_eq!(run(&mut os, &mut cpu), base, "type {kind:#x}");
        assert_eq!(cpu.log, ["CPUID 0x0", "CPUID 0x1"]);
    }
}

#[test]
fn leaf0_eax_bit_1_and_mmx() {
    let mut leaf0 = INTEL;
    leaf0[0] = 2;
    let mut cpu = Cpu::new(leaf0, 0x80_0000, [0, 0], true);
    assert_eq!(
        run(&mut Os::new(0x24a, NT), &mut cpu),
        0x2_0000 | 0x4_0000 | 0x8000
    );
    // Bit 1 of a leaf-0 EAX of 0xd (the captured maximum leaf) is clear.
    let mut cpu = Cpu::new(INTEL, 0x80_0000, [0, 0], true);
    assert_eq!(run(&mut Os::new(0x24a, NT), &mut cpu), 0x2_0000 | 0x8000);
    // Only the low byte is tested: 0x200 does not set the flag.
    leaf0[0] = 0x200;
    let mut cpu = Cpu::new(leaf0, 0, [0, 0], true);
    assert_eq!(run(&mut Os::new(0x24a, NT), &mut cpu), 0x2_0000);
}

#[test]
fn sse_without_the_feature_bit_does_not_ask_the_os() {
    let mut os = Os::new(0x24a, NT);
    let mut cpu = Cpu::new(INTEL, 0x80_0000, [0, 0], true);
    assert_eq!(run(&mut os, &mut cpu), 0x2_8000);
    assert_eq!(os.log, ["GetSystemInfo"]);
    assert!(!cpu.log.contains(&"MOVLHPS".to_string()));
}

#[test]
fn sse_and_the_os_version() {
    let sse = 0x200_0000;
    let both = 0x300_0000;
    for (version, expected) in [
        // GetVersionExA fails: SSE allowed.
        (None, both),
        // Windows 95 (platform 1, 4.0) before build 0x457: SSE refused.
        (Some([0x94, 4, 0, 0x3b6, 1]), 0),
        (Some([0x94, 4, 0, 0x456, 1]), 0),
        // Build 0x457 and above.
        (Some([0x94, 4, 0, 0x457, 1]), both),
        // Only the low word of the build is compared.
        (Some([0x94, 4, 0, 0x0400_03b6, 1]), 0),
        (Some([0x94, 4, 0, 0x0000_1457, 1]), both),
        // Each other field differs.
        (Some([0x94, 4, 10, 0x3b6, 1]), both),
        (Some([0x94, 5, 0, 0x3b6, 1]), both),
        (Some([0x94, 4, 0, 0x3b6, 2]), both),
        (NT, both),
    ] {
        let mut os = Os::new(0x24b, version);
        let mut cpu = Cpu::new(INTEL, sse, [0, 0], true);
        assert_eq!(run(&mut os, &mut cpu), expected, "{version:x?}");
        assert_eq!(os.log, ["GetSystemInfo", "GetVersionExA 0x94"]);
        assert_eq!(
            cpu.log.contains(&"MOVLHPS".to_string()),
            expected != 0,
            "{version:x?}"
        );
    }
}

#[test]
fn faulting_sse_probe_keeps_only_the_os_bit() {
    // Handler 0x15ba3: EAX = 0, ESI reloaded from [EBP-0xe8]. Not reachable on x86-64.
    let mut cpu = Cpu::new(INTEL, 0x280_0000, [0, 0], false);
    assert_eq!(
        run(&mut Os::new(0x24a, NT), &mut cpu),
        0x2_0000 | 0x8000 | 0x100_0000
    );
}

#[test]
fn vendor_and_extended_leaves() {
    // AMD, 0x80000000 EAX = 0: leaf 0x80000001 is not asked.
    let mut cpu = Cpu::new(AMD, 0, [0, u32::MAX], true);
    assert_eq!(run(&mut Os::new(0x24b, NT), &mut cpu), 0);
    assert_eq!(cpu.log, ["CPUID 0x0", "CPUID 0x1", "CPUID 0x80000000"]);
    // Any non-zero EAX passes, even below 0x80000001.
    let mut cpu = Cpu::new(AMD, 0, [1, 0x8000_0000], true);
    assert_eq!(run(&mut Os::new(0x24b, NT), &mut cpu), 0x80_0000);
    // EDX bit 31 clear.
    let mut cpu = Cpu::new(AMD, 0, [0x8000_0001, 0x7fff_ffff], true);
    assert_eq!(run(&mut Os::new(0x24b, NT), &mut cpu), 0);
    assert_eq!(cpu.log.len(), 4);
    // Each vendor word differs.
    for k in 1..4 {
        let mut leaf0 = AMD;
        leaf0[k] ^= 1;
        let mut cpu = Cpu::new(leaf0, 0, [1, u32::MAX], true);
        assert_eq!(run(&mut Os::new(0x24b, NT), &mut cpu), 0, "word {k}");
        assert_eq!(cpu.log, ["CPUID 0x0", "CPUID 0x1"], "word {k}");
    }
}
