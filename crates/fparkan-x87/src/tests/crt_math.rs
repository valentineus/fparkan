use crate::{
    ai, arealmap, behavior, control, effect, iron3d, ngi32, services, terrain, wizard, world3d,
};
use crate::{oracle::compare_abi, Real};

type Allmul = fn(u64, u64) -> u64;
type Allshl = fn(u64, u32) -> (u64, u32);
type Exp2Stack = fn(Real) -> (Real, u16);

// GOG module hashes are recorded in docs/reference/original-binaries.md.
const ALLMUL_MODULES: [(&str, u32, Allmul); 8] = [
    ("ai.dll", 0x2b370, ai::allmul),
    ("ArealMap.dll", 0x30e90, arealmap::allmul),
    ("Behavior.dll", 0x4efe0, behavior::allmul),
    ("iron3d.dll", 0xb8f90, iron3d::allmul),
    ("services.dll", 0x13e40, services::allmul),
    ("Terrain.dll", 0x5e840, terrain::allmul),
    ("Wizard.dll", 0x9f50, wizard::allmul),
    ("World3D.dll", 0x1c970, world3d::allmul),
];

const ALLSHL_MODULES: [(&str, u32, Allshl); 6] = [
    ("ai.dll", 0x32c20, ai::allshl),
    ("ArealMap.dll", 0x35fc0, arealmap::allshl),
    ("Behavior.dll", 0x564f0, behavior::allshl),
    ("Terrain.dll", 0x603c0, terrain::allshl),
    ("Wizard.dll", 0x9f90, wizard::allshl),
    ("World3D.dll", 0x1e6a0, world3d::allshl),
];

const EXP2STACK_MODULES: [(&str, u32, Exp2Stack); 9] = [
    ("ai.dll", 0x23c80, ai::exp2stack),
    ("ArealMap.dll", 0x30b80, arealmap::exp2stack),
    ("Behavior.dll", 0x50800, behavior::exp2stack),
    ("Control.dll", 0x344e0, control::exp2stack),
    ("Effect.dll", 0x16420, effect::exp2stack),
    ("iron3d.dll", 0xbba30, iron3d::exp2stack),
    ("Ngi32.dll", 0x2ce60, ngi32::exp2stack),
    ("Terrain.dll", 0x5efb0, terrain::exp2stack),
    ("Wizard.dll", 0x6130, wizard::exp2stack),
];

// Operands and captured EDX:EAX, including products with nonzero high words.
#[rustfmt::skip]
const ALLMUL_VECTORS: [(u64, u64, u64); 11] = [
    (0x0000_0000_0000_0000, 0x0000_0000_0000_0000, 0x0000_0000_0000_0000),
    (0x0000_0000_0000_0001, 0x0000_0000_0000_002a, 0x0000_0000_0000_002a),
    (0x0000_0000_ffff_ffff, 0x0000_0000_ffff_ffff, 0xffff_fffe_0000_0001),
    (0x0000_0000_8000_0000, 0x0000_0000_4000_0003, 0x2000_0001_8000_0000),
    // At least one nonzero high word.
    (0x0000_0001_0000_0000, 0x0000_0000_0000_0003, 0x0000_0003_0000_0000),
    (0x0000_0000_0000_0007, 0x0000_0001_0000_0001, 0x0000_0007_0000_0007),
    (0x0000_0001_0000_0000, 0x0000_0001_0000_0000, 0x0000_0000_0000_0000),
    (0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff, 0x0000_0000_0000_0001),
    (0x8000_0000_0000_0000, 0x0000_0000_0000_0002, 0x0000_0000_0000_0000),
    (0x1234_5678_9abc_def0, 0xfedc_ba98_7654_3210, 0x236d_88fe_5618_cf00),
    (0x8000_0000_1234_abcd, 0x3000_0000_ffff_ffff, 0x0234_abcc_edcb_5433),
];

const SHIFT_VALUE: u64 = 0x89ab_cdef_0123_4567;

// Input ECX, captured EDX:EAX and final ECX. Nonzero upper bytes check
// that the shift branches inspect and mask CL alone.
const ALLSHL_VECTORS: [(u32, u64, u32); 15] = [
    (0xabcd_9800, 0x89ab_cdef_0123_4567, 0xabcd_9800),
    (0xabcd_9801, 0x1357_9bde_0246_8ace, 0xabcd_9801),
    (0xabcd_9807, 0xd5e6_f780_91a2_b380, 0xabcd_9807),
    (0xabcd_980f, 0xe6f7_8091_a2b3_8000, 0xabcd_980f),
    (0xabcd_9810, 0xcdef_0123_4567_0000, 0xabcd_9810),
    (0xabcd_981f, 0x8091_a2b3_8000_0000, 0xabcd_981f),
    (0xabcd_9820, 0x0123_4567_0000_0000, 0xabcd_9800),
    (0xabcd_9821, 0x0246_8ace_0000_0000, 0xabcd_9801),
    (0xabcd_982f, 0xa2b3_8000_0000_0000, 0xabcd_980f),
    (0xabcd_983f, 0x8000_0000_0000_0000, 0xabcd_981f),
    (0xabcd_9840, 0x0000_0000_0000_0000, 0xabcd_9840),
    (0xabcd_9841, 0x0000_0000_0000_0000, 0xabcd_9841),
    (0xabcd_987f, 0x0000_0000_0000_0000, 0xabcd_987f),
    (0xabcd_9880, 0x0000_0000_0000_0000, 0xabcd_9880),
    (0xabcd_98ff, 0x0000_0000_0000_0000, 0xabcd_98ff),
];

// Input and captured ST(0) bits, then the x87 status word before storing ST(0).
#[rustfmt::skip]
const EXP2STACK_VECTORS: [(u128, u128, u16); 24] = [
    (0x0000_0000_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0x3800),
    (0x8000_0000_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0x3800),
    (0x3fff_8000_0000_0000_0000, 0x4000_8000_0000_0000_0000, 0x3800),
    (0xbfff_8000_0000_0000_0000, 0x3ffe_8000_0000_0000_0000, 0x3800),
    // Fractions, including inputs adjacent to rounding boundaries.
    (0x3ffe_8000_0000_0000_0000, 0x3fff_b504_f300_0000_0000, 0x3820),
    (0xbffe_8000_0000_0000_0000, 0x3ffe_b504_f300_0000_0000, 0x3820),
    (0x3ffd_8000_0000_0000_0000, 0x3fff_9837_f000_0000_0000, 0x3820),
    (0x3ffe_ffff_ffff_ffff_ffff, 0x4000_8000_0000_0000_0000, 0x3820),
    (0x3ffe_8000_0000_0000_0001, 0x3fff_b504_f300_0000_0000, 0x3820),
    (0x4000_a000_0000_0000_0000, 0x4001_b504_f300_0000_0000, 0x3820),
    (0xc000_e000_0000_0000_0000, 0x3ffb_b504_f300_0000_0000, 0x3820),
    (0x4001_cccc_cccc_cccc_cccd, 0x4005_a8e5_a300_0000_0000, 0x3820),
    // Finite scaling, overflow and underflow.
    (0x4006_fe00_0000_0000_0000, 0x40fd_8000_0000_0000_0000, 0x3800),
    (0x400d_8000_0000_0000_0000, 0x7fff_8000_0000_0000_0000, 0x3828),
    (0xc00d_8000_0000_0000_0000, 0x0000_2000_0000_0000_0000, 0x3800),
    (0xc00e_8000_0000_0000_0000, 0x0000_0000_0000_0000_0000, 0x3830),
    // Smallest subnormal and normal, then the largest finite input.
    (0x0000_0000_0000_0000_0001, 0x3fff_8000_0000_0000_0000, 0x3832),
    (0x0001_8000_0000_0000_0000, 0x3fff_8000_0000_0000_0000, 0x3832),
    (0x7ffe_ffff_ffff_ffff_ffff, 0x7fff_8000_0000_0000_0000, 0x3828),
    // Infinities, NaNs and an unsupported extended-precision encoding.
    (0x7fff_8000_0000_0000_0000, 0x7fff_c000_0000_0000_0000, 0x3801),
    (0xffff_8000_0000_0000_0000, 0x7fff_c000_0000_0000_0000, 0x3801),
    (0x7fff_c123_4567_89ab_cdef, 0x7fff_c123_4567_89ab_cdef, 0x3800),
    (0x7fff_8123_4567_89ab_cdef, 0x7fff_c123_4567_89ab_cdef, 0x3801),
    (0x3fff_4000_0000_0000_0000, 0x7fff_c000_0000_0000_0000, 0x3801),
];

fn real(bits: u128) -> Real {
    bits.to_le_bytes()[..10].try_into().unwrap()
}

#[test]
fn allmul_matches_captured_results() {
    for (module, rva, allmul) in ALLMUL_MODULES {
        for (index, (left, right, expected)) in ALLMUL_VECTORS.into_iter().enumerate() {
            assert_eq!(
                allmul(left, right),
                expected,
                "{module} RVA {rva:#x}, vector {index}"
            );
        }
    }
}

#[test]
fn allshl_matches_captured_results() {
    for (module, rva, allshl) in ALLSHL_MODULES {
        for (ecx, result, final_ecx) in ALLSHL_VECTORS {
            assert_eq!(
                allshl(SHIFT_VALUE, ecx),
                (result, final_ecx),
                "{module} RVA {rva:#x}, ECX {ecx:#010x}",
            );
        }
    }
}

#[test]
fn exp2stack_matches_captured_results() {
    for (module, rva, exp2stack) in EXP2STACK_MODULES {
        for (input, output, status) in EXP2STACK_VECTORS {
            assert_eq!(
                exp2stack(real(input)),
                (real(output), status),
                "{module} RVA {rva:#x}, ST(0) {input:#022x}",
            );
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn allmul_matches_original() {
    let inputs: Vec<_> = ALLMUL_VECTORS
        .into_iter()
        .map(|(left, right, _)| {
            let mut packet = vec![0xa5; 24];
            packet[..8].copy_from_slice(&left.to_le_bytes());
            packet[8..16].copy_from_slice(&right.to_le_bytes());
            packet
        })
        .collect();
    for (module, rva, allmul) in ALLMUL_MODULES {
        compare_abi(module, rva, 0, "allmul", &inputs, |bytes| {
            let left = u64::from_le_bytes(bytes[..8].try_into().unwrap());
            let right = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
            let result = allmul(left, right);
            bytes[16..24].copy_from_slice(&result.to_le_bytes());
            result as u32
        });
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn allshl_matches_original() {
    let inputs: Vec<_> = ALLSHL_VECTORS
        .into_iter()
        .map(|(ecx, _, _)| {
            let mut packet = vec![0xa5; 20];
            packet[..8].copy_from_slice(&SHIFT_VALUE.to_le_bytes());
            packet[8..12].copy_from_slice(&ecx.to_le_bytes());
            packet
        })
        .collect();
    for (module, rva, allshl) in ALLSHL_MODULES {
        compare_abi(module, rva, 0, "allshl", &inputs, |bytes| {
            let value = u64::from_le_bytes(bytes[..8].try_into().unwrap());
            let ecx = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
            let (result, final_ecx) = allshl(value, ecx);
            bytes[12..16].copy_from_slice(&((result >> 32) as u32).to_le_bytes());
            bytes[16..20].copy_from_slice(&final_ecx.to_le_bytes());
            result as u32
        });
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn exp2stack_matches_original() {
    let inputs: Vec<_> = EXP2STACK_VECTORS
        .into_iter()
        .map(|(value, _, _)| {
            let mut packet = vec![0xa5; 22];
            packet[..10].copy_from_slice(&real(value));
            packet
        })
        .collect();
    for (module, rva, exp2stack) in EXP2STACK_MODULES {
        compare_abi(module, rva, 0, "exp2stack", &inputs, |bytes| {
            let (result, status) = exp2stack(bytes[..10].try_into().unwrap());
            bytes[10..20].copy_from_slice(&result);
            bytes[20..22].copy_from_slice(&status.to_le_bytes());
            0
        });
    }
}
