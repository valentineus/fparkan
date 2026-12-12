use crate::behavior::values::{
    field_bool, inline_int_30, inline_int_34, inline_real_30, inline_real_34, read_bool,
};
use crate::oracle::compare_abi;

const RVAS: [u32; 6] = [0x45e30, 0x466f0, 0x46760, 0x46890, 0x468e0, 0x46930];
const SCRATCH: std::ops::Range<usize> = 68..76;
const STATUS: std::ops::Range<usize> = 76..78;
const REAL: std::ops::Range<usize> = 78..88;

type Vector = ([u32; 4], (u32, u16), u128, (u32, u16, u64));

// GOG Behavior.dll SHA-256 ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99.
// [type, operand offset, next word, operand bits], (bool EAX, status),
// real status/sign and exponent/significand, (int EAX, status, scratch bits).
#[rustfmt::skip]
const VECTORS: [Vector; 31] = [
    ([         0, 56,    0, 0x45555254], (0x00000001, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         4, 56,    0, 0x45555254], (0x00000001, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         0, 56, 0x21, 0x45555254], (0x00000000, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         4, 56,    0, 0x65757274], (0x00000000, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         0, 48,    0, 0x45555254], (0x00000000, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         4, 52,    0, 0x45555254], (0x00000000, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         1, 56,    0, 0x00000000], (0x00000000, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         1, 56,    0, 0x80000000], (0x00000001, 0x0000), 0x3800_c01e_8000000000000000, (0x80000000, 0x0000, 0xa5000012a5000011)),
    ([         1, 56,    0, 0x01000001], (0x00000001, 0x0000), 0x3800_4017_8000008000000000, (0x01000001, 0x0000, 0xa5000012a5000011)),
    ([         2, 56,    0, 0x00000000], (0x00000000, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         2, 56,    0, 0x00000002], (0x00000002, 0x0000), 0x3800_3fff_8000000000000000, (0x00000001, 0x0000, 0xa5000012a5000011)),
    ([         2, 56,    0, 0x80000000], (0x80000000, 0x0000), 0x3800_3fff_8000000000000000, (0x00000001, 0x0000, 0xa5000012a5000011)),
    ([         3, 56,    0, 0x00000000], (0x00000000, 0x4000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0x0000000000000000)),
    ([         3, 56,    0, 0x80000000], (0x00000000, 0x4000), 0x3800_8000_0000000000000000, (0x00000000, 0x0000, 0x0000000000000000)),
    ([         3, 56,    0, 0x00000001], (0x00000001, 0x0002), 0x3802_3f6a_8000000000000000, (0x00000000, 0x0022, 0x0000000000000000)),
    ([         3, 56,    0, 0x3f000000], (0x00000001, 0x0000), 0x3800_3ffe_8000000000000000, (0x00000000, 0x0020, 0x0000000000000000)),
    ([         3, 56,    0, 0x3fc00000], (0x00000001, 0x0000), 0x3800_3fff_c000000000000000, (0x00000002, 0x0220, 0x0000000000000002)),
    ([         3, 56,    0, 0x40200000], (0x00000001, 0x0000), 0x3800_4000_a000000000000000, (0x00000002, 0x0020, 0x0000000000000002)),
    ([         3, 56,    0, 0xbfc00000], (0x00000001, 0x0100), 0x3800_bfff_c000000000000000, (0xfffffffe, 0x0220, 0xfffffffffffffffe)),
    ([         3, 56,    0, 0x4f800000], (0x00000001, 0x0000), 0x3800_401f_8000000000000000, (0x00000000, 0x0000, 0x0000000100000000)),
    ([         3, 56,    0, 0xdf000000], (0x00000001, 0x0100), 0x3800_c03e_8000000000000000, (0x00000000, 0x0000, 0x8000000000000000)),
    ([         3, 56,    0, 0x7f800000], (0x00000001, 0x0000), 0x3800_7fff_8000000000000000, (0x00000000, 0x0001, 0x8000000000000000)),
    ([         3, 56,    0, 0x7f800001], (0x00000001, 0x4501), 0x3801_7fff_c000010000000000, (0x00000000, 0x0001, 0x8000000000000000)),
    ([         3, 56,    0, 0xffc12345], (0x00000001, 0x4501), 0x3800_ffff_c123450000000000, (0x00000000, 0x0001, 0x8000000000000000)),
    ([         5, 56,    0, 0x00000000], (0x00000000, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         5, 56,    0, 0xffffffff], (0x00000001, 0x0000), 0x3800_401e_ffffffff00000000, (0xffffffff, 0x0000, 0xa5000012a5000011)),
    ([         5, 56,    0, 0x80000000], (0x00000001, 0x0000), 0x3800_401e_8000000000000000, (0x80000000, 0x0000, 0xa5000012a5000011)),
    ([         6, 56,    0, 0x40000000], (0x00000000, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([0xffffffff, 56,    0, 0x00000001], (0x00000000, 0x0000), 0x3800_0000_0000000000000000, (0x00000000, 0x0000, 0xa5000012a5000011)),
    ([         1, 48,    0, 0x7fffffff], (0x00000001, 0x0000), 0x3800_401d_fffffffe00000000, (0x7fffffff, 0x0000, 0xa5000012a5000011)),
    ([         3, 52,    0, 0xbf800000], (0x00000001, 0x0100), 0x3800_bfff_8000000000000000, (0xffffffff, 0x0000, 0xffffffffffffffff)),
];

fn packet(rva: u32, [kind, offset, next, operand]: [u32; 4]) -> Vec<u8> {
    let mut words: [u32; 24] = std::array::from_fn(|index| 0xa500_0000 + index as u32);
    words[2] = kind;
    words[10] = if rva == 0x46930 { offset } else { 48 };
    words[11] = 52;
    words[15] = next;
    words[16] = if rva == 0x45e30 { offset } else { 52 };
    let operand_word = match rva {
        0x466f0 | 0x46890 => 12,
        0x46760 | 0x468e0 => 13,
        0x45e30 | 0x46930 => offset as usize / 4,
        _ => unreachable!(),
    };
    words[operand_word] = operand;
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn run(rva: u32, packet: &mut [u8]) -> u32 {
    let (eax, status) = match rva {
        0x45e30 => {
            let offset = u32::from_le_bytes(packet[64..68].try_into().unwrap());
            read_bool(packet, offset)
        }
        0x46930 => field_bool(packet),
        0x466f0 | 0x46760 => {
            let (real, status) = if rva == 0x466f0 {
                inline_real_30(packet)
            } else {
                inline_real_34(packet)
            };
            packet[REAL].copy_from_slice(&real);
            (0, status)
        }
        0x46890 | 0x468e0 => {
            let mut scratch = i64::from_le_bytes(packet[SCRATCH].try_into().unwrap());
            let result = if rva == 0x46890 {
                inline_int_30(packet, &mut scratch)
            } else {
                inline_int_34(packet, &mut scratch)
            };
            packet[SCRATCH].copy_from_slice(&scratch.to_le_bytes());
            result
        }
        _ => unreachable!(),
    };
    packet[STATUS].copy_from_slice(&status.to_le_bytes());
    eax
}

#[test]
fn matches_captured_packets() {
    for rva in RVAS {
        for (index, (input, boolean, real, integer)) in VECTORS.into_iter().enumerate() {
            let mut actual = packet(rva, input);
            let mut expected = actual.clone();
            let (expected_eax, expected_status) = match rva {
                0x45e30 | 0x46930 => boolean,
                0x466f0 | 0x46760 => {
                    expected[REAL].copy_from_slice(&real.to_le_bytes()[..10]);
                    (0, (real >> 80) as u16)
                }
                0x46890 | 0x468e0 => {
                    let (eax, status, scratch) = integer;
                    expected[SCRATCH].copy_from_slice(&scratch.to_le_bytes());
                    (eax, status)
                }
                _ => unreachable!(),
            };
            expected[STATUS].copy_from_slice(&expected_status.to_le_bytes());
            let actual_eax = run(rva, &mut actual);
            assert_eq!(
                actual_eax, expected_eax,
                "RVA {rva:#x}, vector {index}, EAX"
            );
            for (offset, (actual_byte, expected_byte)) in
                actual.into_iter().zip(expected).enumerate()
            {
                assert_eq!(
                    actual_byte, expected_byte,
                    "RVA {rva:#x}, vector {index}, packet offset {offset:#x}"
                );
            }
        }
    }
}

#[test]
#[ignore = "requires GOG Behavior.dll and the x86 oracle"]
fn matches_original() {
    for rva in RVAS {
        let packets: Vec<_> = VECTORS
            .iter()
            .map(|&(input, ..)| packet(rva, input))
            .collect();
        compare_abi("Behavior.dll", rva, 0x5d0e0, "bvalue", &packets, |bytes| {
            run(rva, bytes)
        });
    }
}
