use crate::ai::{math, prepare_control_word, restore_control_word};
use crate::oracle::compare_abi;
use crate::Real;

const SEED: u32 = 0xa1b2_c3d4;
const ONE: u128 = 0x3fff_8000_0000_0000_0000;

// ai.dll 0x23cc5 and 0x23d08. Both return the same EAX and condition
// flags. Only the loader can overwrite ECX and pushes a register.
#[rustfmt::skip]
const DOUBLES: &[(u64, u32, u32, u128, u16, u16)] = &[
    (0x0000000000000000, 0x00000000, 0xa1b2c3d4, 0x00000000000000000000, 0x3800, 0x0085),
    (0x8000000000000000, 0x00000000, 0xa1b2c3d4, 0x80000000000000000000, 0x3800, 0x0085),
    (0x0000000000000001, 0x00000000, 0xa1b2c3d4, 0x3bcd8000000000000000, 0x3802, 0x0085),
    (0x800fffffffffffff, 0x00000000, 0xa1b2c3d4, 0xbc00fffffffffffff000, 0x3802, 0x0085),
    (0x0010000000000000, 0x00100000, 0xa1b2c3d4, 0x3c018000000000000000, 0x3800, 0x0085),
    (0x3ff123456789abcd, 0x3ff00000, 0xa1b2c3d4, 0x3fff891a2b3c4d5e6800, 0x3800, 0x0085),
    (0xbfefffffffffffff, 0x3fe00000, 0xa1b2c3d4, 0xbffefffffffffffff800, 0x3800, 0x0085),
    (0x7fefffffffffffff, 0x7fe00000, 0xa1b2c3d4, 0x43fefffffffffffff800, 0x3800, 0x0085),
    (0x7ff0000000000000, 0x7ff00000, 0x00000000, 0x7fff8000000000000000, 0x3800, 0x0044),
    (0xfff0000000000000, 0xfff00000, 0x00000000, 0xffff8000000000000000, 0x3800, 0x0044),
    (0x7ff0000000000001, 0x7ff00000, 0x00000800, 0x7fff8000000000000800, 0x3800, 0x0044),
    (0xfff123456789abcd, 0xfff12345, 0x4d5e6800, 0xffff891a2b3c4d5e6800, 0x3800, 0x0044),
    (0x7ff8000000000000, 0x7ff80000, 0x00000000, 0x7fffc000000000000000, 0x3800, 0x0044),
    (0xfffabcdef1234567, 0xfffabcde, 0x1a2b3800, 0xffffd5e6f7891a2b3800, 0x3800, 0x0044),
    (0xffffffffffffffff, 0xffffffff, 0xfffff800, 0xfffffffffffffffff800, 0x3800, 0x0044),
];

// Saved DWORD, EDX, modified DWORD, CW.
#[rustfmt::skip]
const PREPARE: &[(u32, u32, u32, u16)] = &[
    (0xa55a007f, 0x0000007f, 0x007f007f, 0x007f),
    (0xdead017f, 0x0000017f, 0x017f017f, 0x017f),
    (0x0123027f, 0x0000027f, 0x027f027f, 0x027f),
    (0xc0de037f, 0x0000037f, 0x037f037f, 0x037f),
    (0x12340c7f, 0x0000007f, 0x007f0c7f, 0x007f),
    (0xffff0f7f, 0x0000037f, 0x037f0f7f, 0x037f),
    (0xabcdfc7f, 0x0000007f, 0x007ffc7f, 0x007f),
    (0x00000000, 0x0000007f, 0x007f0000, 0x007f),
    (0xffffffff, 0x0000037f, 0x037fffff, 0x037f),
];

// Saved DWORD, active CW, CW after the shared exit.
#[rustfmt::skip]
const RESTORE: &[(u32, u16, u16)] = &[
    (0xa55a007f, 0x007f, 0x007f),
    (0xa55a007f, 0x027f, 0x007f),
    (0xdead017f, 0x007f, 0x017f),
    (0xdead017f, 0x027f, 0x017f),
    (0x0123027f, 0x007f, 0x007f),
    (0x0123027f, 0x027f, 0x027f),
    (0xc0de037f, 0x007f, 0x037f),
    (0xc0de037f, 0x027f, 0x037f),
    (0x12340c7f, 0x007f, 0x0c7f),
    (0x12340c7f, 0x027f, 0x0c7f),
    (0xffff0f7f, 0x007f, 0x0f7f),
    (0xffff0f7f, 0x027f, 0x0f7f),
    (0xabcdfc7f, 0x007f, 0x1c7f),
    (0xabcdfc7f, 0x027f, 0x1c7f),
];

// Input ST(0), high word of the double, EAX, output ST(0), SW.
#[rustfmt::skip]
const NAN_CODE: &[(u128, u32, u32, u128, u16)] = &[
    (0x7fff8000000000000800, 0x7ff00000, 0x00000001, 0x7fffc000000000000800, 0x3801),
    (0xffff891a2b3c4d5e6800, 0xfff12345, 0x00000001, 0xffffc91a2b3c4d5e6800, 0x3801),
    (0x7fffc000000000000000, 0x7ff80000, 0x00000007, 0x7fffc000000000000000, 0x3800),
    (0xffffd5e6f7891a2b3800, 0xfffabcde, 0x00000007, 0xffffd5e6f7891a2b3800, 0x3800),
    (0x3fff8000000000000000, 0x00000000, 0x00000001, 0x40008000000000000000, 0x3800),
    (0x3fff8000000000000000, 0x00080000, 0x00000007, 0x3fff8000000000000000, 0x3800),
];

// Exponent, last comparison AX, ECX, final SW. The base is 1.0.
#[rustfmt::skip]
const PARITY: &[(u128, u16, u32, u16)] = &[
    (0x00000000000000000000, 0x7800, 0xa1b2c302, 0x7800),
    (0x80000000000000000000, 0x7800, 0xa1b2c302, 0x7800),
    (0x00000000000000000001, 0x3122, 0xa1b2c300, 0x3922),
    (0x3ffe8000000000000000, 0x3120, 0xa1b2c300, 0x3920),
    (0x3fff8000000000000000, 0x3920, 0xa1b2c301, 0x3920),
    (0x40008000000000000000, 0x7800, 0xa1b2c302, 0x7800),
    (0xc000c000000000000000, 0x3920, 0xa1b2c301, 0x3920),
    (0x4001a000000000000000, 0x3920, 0xa1b2c301, 0x3920),
    (0x4001a000000000000001, 0x3120, 0xa1b2c300, 0x3920),
    (0x40178000008000000000, 0x7820, 0xa1b2c302, 0x7820),
    (0x40178000008000000001, 0x3120, 0xa1b2c300, 0x3920),
    (0x403effffffffffffffff, 0x7820, 0xa1b2c302, 0x7820),
    (0x403f8000000000000000, 0x7800, 0xa1b2c302, 0x7800),
    (0x7fff8000000000000000, 0x7800, 0xa1b2c302, 0x7800),
    (0xffff8000000000000001, 0x7d01, 0xa1b2c302, 0x7d01),
    (0x7fffc123456789abcdef, 0x7d01, 0xa1b2c302, 0x7d01),
];

fn real(value: u128) -> Real {
    value.to_le_bytes()[..10].try_into().unwrap()
}

#[test]
fn captured_load_and_classification() {
    for &(bits, eax, ecx, value, status, flags) in DOUBLES {
        assert_eq!(
            math::load_with_flags(bits, SEED),
            (eax, ecx, real(value), status, flags),
            "{bits:016x}"
        );
        assert_eq!(math::classify_double(bits), (eax, flags), "{bits:016x}");
    }
}

#[test]
fn captured_control_words() {
    for &(saved, edx, stack, control) in PREPARE {
        assert_eq!(prepare_control_word(saved), (edx, stack, control));
    }
    for &(saved, active, control) in RESTORE {
        assert_eq!(restore_control_word(saved, active), (saved, control));
    }
}

#[test]
fn captured_nan_codes_and_parity() {
    for &(input, high, eax, output, status) in NAN_CODE {
        assert_eq!(
            math::nan_code(real(input), high),
            (eax, real(output), status),
            "{input:020x}"
        );
    }
    for &(input, ax, ecx, status) in PARITY {
        assert_eq!(
            math::exponent_parity(real(input), real(ONE), SEED),
            (ax, ecx, real(ONE), status),
            "{input:020x}"
        );
    }
}

fn packet(value: &[u8], extra: u32) -> Vec<u8> {
    let mut bytes = vec![0xa5; 36];
    bytes[..12].fill(0xaa);
    bytes[..value.len()].copy_from_slice(value);
    bytes[12..16].copy_from_slice(&extra.to_le_bytes());
    bytes
}

fn word(bytes: &[u8], start: usize) -> u32 {
    u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap())
}

fn environment(bytes: &mut [u8], sw: u16, cw: u16) {
    bytes[20..22].copy_from_slice(&sw.to_le_bytes());
    bytes[22..24].copy_from_slice(&cw.to_le_bytes());
}

#[test]
#[ignore = "requires GOG ai.dll and the x86 oracle"]
fn original_load_and_classification() {
    let inputs: Vec<_> = DOUBLES
        .iter()
        .map(|v| packet(&v.0.to_le_bytes(), SEED))
        .collect();
    compare_abi("ai.dll", 0x23cc5, 0, "aifload", &inputs, |bytes| {
        let bits = u64::from_le_bytes(bytes[..8].try_into().unwrap());
        let (eax, ecx, value, status, flags) = math::load_with_flags(bits, word(bytes, 12));
        bytes[16..20].copy_from_slice(&ecx.to_le_bytes());
        environment(bytes, status, 0x007f);
        bytes[24..34].copy_from_slice(&value);
        bytes[34..].copy_from_slice(&flags.to_le_bytes());
        eax
    });
    compare_abi("ai.dll", 0x23d08, 0, "aifclass", &inputs, |bytes| {
        let bits = u64::from_le_bytes(bytes[..8].try_into().unwrap());
        let (eax, flags) = math::classify_double(bits);
        environment(bytes, 0, 0x007f);
        bytes[34..].copy_from_slice(&flags.to_le_bytes());
        eax
    });
}

#[test]
#[ignore = "requires GOG ai.dll and the x86 oracle"]
fn original_control_words() {
    let inputs: Vec<_> = PREPARE
        .iter()
        .map(|v| packet(&v.0.to_le_bytes(), SEED))
        .collect();
    compare_abi("ai.dll", 0x23c95, 0, "aicw", &inputs, |bytes| {
        let (edx, stack, control) = prepare_control_word(word(bytes, 0));
        bytes[16..20].copy_from_slice(&stack.to_le_bytes());
        environment(bytes, 0, control);
        edx
    });
    let inputs: Vec<_> = RESTORE
        .iter()
        .map(|v| packet(&v.0.to_le_bytes(), u32::from(v.1)))
        .collect();
    compare_abi("ai.dll", 0x23d1e, 0, "airestore", &inputs, |bytes| {
        let (edx, control) = restore_control_word(word(bytes, 0), word(bytes, 12) as u16);
        environment(bytes, 0, control);
        edx
    });
}

#[test]
#[ignore = "requires GOG ai.dll and the x86 oracle"]
fn original_nan_codes_and_parity() {
    let inputs: Vec<_> = NAN_CODE.iter().map(|v| packet(&real(v.0), v.1)).collect();
    compare_abi("ai.dll", 0x23cac, 0, "ainancode", &inputs, |bytes| {
        let (eax, value, status) = math::nan_code(bytes[..10].try_into().unwrap(), word(bytes, 12));
        environment(bytes, status, 0x007f);
        bytes[24..34].copy_from_slice(&value);
        eax
    });
    let inputs: Vec<_> = PARITY.iter().map(|v| packet(&real(v.0), SEED)).collect();
    compare_abi("ai.dll", 0x21225, 0, "aiparity", &inputs, |bytes| {
        let (ax, ecx, value, status) =
            math::exponent_parity(bytes[..10].try_into().unwrap(), real(ONE), word(bytes, 12));
        bytes[16..20].copy_from_slice(&ecx.to_le_bytes());
        environment(bytes, status, 0x007f);
        bytes[24..34].copy_from_slice(&value);
        u32::from(ax)
    });
}
