//! Ngi32.dll processor feature detection 0x15a90, called once by DllMain
//! 0x2d70 at 0x2e29; DllMain stores the result in .data 0x3a158 and derives
//! the dispatch flags 0x3a15c..0x3a168 from it.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! GetSystemInfo and GetVersionExA are reached through [`CpuWin32`] with the
//! original arguments. CPUID and the SSE probe are processor instructions,
//! not outside calls; [`Processor`] carries them so that the branch vectors
//! can feed any answer, and [`NativeProcessor`] executes them on this
//! processor through `core::arch`.
//!
//! Result bits: 0x10000 processor type 486, 0x20000 processor type 586,
//! 0x40000 bit 1 of the CPUID leaf-0 EAX (the maximum basic leaf, not a
//! feature bit: an original quirk), 0x8000 MMX, 0x1000000 SSE allowed by
//! the OS version, 0x2000000 the SSE probe completed, 0x800000 AMD 3DNow!.

/// SYSTEM_INFO (0x24 bytes) as dwords; 0x15a90 reads only dwProcessorType [6].
pub type SystemInfo = [u32; 0x24 / 4];
/// OSVERSIONINFOA (0x94 bytes) as dwords: [0] size, [1] major, [2] minor,
/// [3] build, [4] platform, [5..] szCSDVersion.
pub type OsVersionInfoA = [u32; 0x94 / 4];

/// The Win32 calls of 0x15a90.
pub trait CpuWin32 {
    /// GetSystemInfo (IAT 0x3108c).
    fn get_system_info(&mut self, info: &mut SystemInfo);
    /// GetVersionExA (IAT 0x31088): BOOL. `info[0]` holds the size 0x94 on entry.
    fn get_version_ex_a(&mut self, info: &mut OsVersionInfoA) -> u32;
}

/// The processor instructions of 0x15a90.
pub trait Processor {
    /// CPUID with EAX = `leaf`: [EAX, EBX, ECX, EDX].
    fn cpuid(&mut self, leaf: u32) -> [u32; 4];
    /// MOVLHPS XMM0, XMM0 inside the __try of 0x15b8a..0x15b94: true when the
    /// instruction completes, false when it raises an exception and the
    /// handler 0x15ba3 (filter 0x15b9d returns 1) resumes the function.
    fn movlhps_probe(&mut self) -> bool;
}

/// CPUID and MOVLHPS executed on this processor.
pub struct NativeProcessor;

impl Processor for NativeProcessor {
    fn cpuid(&mut self, leaf: u32) -> [u32; 4] {
        #[cfg(target_arch = "x86")]
        use core::arch::x86::__cpuid;
        #[cfg(target_arch = "x86_64")]
        use core::arch::x86_64::__cpuid;
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            let r = __cpuid(leaf);
            [r.eax, r.ebx, r.ecx, r.edx]
        }
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
        panic!("Ngi32.dll RVA 0x15aef: CPUID leaf {leaf:#x} needs an x86 processor")
    }

    fn movlhps_probe(&mut self) -> bool {
        // SSE is part of the x86-64 baseline and every x86-64 operating
        // system saves the XMM state, so the instruction cannot fault here:
        // the branch through handler 0x15ba3 is not reachable on x86-64.
        #[cfg(target_arch = "x86_64")]
        {
            // SAFETY: MOVLHPS reads and writes only XMM0, declared clobbered.
            unsafe { core::arch::asm!("movlhps xmm0, xmm0", out("xmm0") _) };
            true
        }
        #[cfg(not(target_arch = "x86_64"))]
        panic!("Ngi32.dll RVA 0x15b91: the SSE probe is only answered on x86-64")
    }
}

// Ngi32.dll RVA 0x15a90
pub fn cpu_features_15a90(win32: &mut impl CpuWin32, cpu: &mut impl Processor) -> u32 {
    let mut esi = 0_u32;
    // The stack buffer [EBP-0x3c] is not initialised; GetSystemInfo fills it.
    let mut info: SystemInfo = [0; 9];
    win32.get_system_info(&mut info);
    let kind = info[0x18 / 4];
    if kind == 0x24a {
        esi = 0x2_0000;
    }
    if kind == 0x1e6 {
        esi |= 0x1_0000;
    }
    // CMP EAX, 0x24a; JC
    if kind < 0x24a {
        return esi;
    }
    // [EBP-0x4c] EAX, [EBP-0x40] EBX, [EBP-0x48] ECX, [EBP-0x44] EDX.
    let [max_leaf, vendor_ebx, vendor_ecx, vendor_edx] = cpu.cpuid(0);
    // No maximum-leaf check before leaf 1.
    let features = cpu.cpuid(1)[3];
    // TEST byte ptr [EBP-0x4c], 2
    if max_leaf & 2 != 0 {
        esi |= 0x4_0000;
    }
    if features & 0x80_0000 != 0 {
        esi |= 0x8000;
    }
    if features & 0x200_0000 != 0 {
        // OSVERSIONINFOA at [EBP-0xe4]; only the size is set before the call.
        let mut version: OsVersionInfoA = [0; 0x25];
        version[0] = 0x94;
        let mut windows_95 = false;
        if win32.get_version_ex_a(&mut version) != 0
            && version[4] == 1
            && version[1] == 4
            && version[2] == 0
            // CMP word ptr [EBP-0xd8], 0x457; JNC
            && (version[3] as u16) < 0x457
        {
            windows_95 = true;
        }
        if !windows_95 {
            esi |= 0x100_0000;
            // [EBP-0xe8], reloaded by the handler 0x15ba3.
            let saved = esi;
            // EAX = 1 before the probe; the handler sets EAX = 0.
            let eax = u32::from(cpu.movlhps_probe());
            if eax == 0 {
                esi = saved;
            }
            if eax != 0 {
                esi |= 0x200_0000;
            }
        }
    }
    // "AuthenticAMD"
    if vendor_ebx == 0x6874_7541 && vendor_edx == 0x6974_6e65 && vendor_ecx == 0x444d_4163 {
        // No range check: only EAX != 0 is tested.
        if cpu.cpuid(0x8000_0000)[0] != 0 {
            // TEST EAX, EAX; JGE: bit 31 of EDX.
            if (cpu.cpuid(0x8000_0001)[3] as i32) < 0 {
                esi |= 0x80_0000;
            }
        }
    }
    esi
}
