use crate::{oracle::compare_abi, world3d::interpolate_material};

type Material = [u32; 18];

// GOG World3D.dll RVA 0x3030, SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
#[rustfmt::skip]
const LEFT: Material = [
    0x1111_1111, 0x3dcc_cccd, 0x8000_0000, 0x3f80_0000,
    0x1122_3344, 0x7f7f_ffff, 0x0000_0001, 0x8000_0001,
    0xbf40_0000, 0x7f80_0000, 0x7fc1_2345, 0xff80_0000,
    0x2222_2222, 0x7f81_0001, 0x3f00_0000, 0x3eaa_aaab,
    0x3333_3333, 0xdead_beef,
];

#[rustfmt::skip]
const RIGHT: Material = [
    0x9999_9999, 0x3f80_0000, 0x8000_0000, 0x3f80_0001,
    0xabcd_dcba, 0xff7f_ffff, 0x0000_0002, 0x8000_0000,
    0x3f40_0000, 0x7f80_0000, 0x7fc5_4321, 0x3f80_0000,
    0xaabb_ccdd, 0x4000_0000, 0xbf00_0000, 0x3f40_0000,
    0x4444_4444, 0x7654_3210,
];

const FRACTION: u32 = 0x3eaa_aaab;
const EXPECTED_EAX: u32 = 0xdead_beef;

#[rustfmt::skip]
const OUTPUT_MASK_0: Material = [
    0xa5a5_0000, 0x3dcc_cccd, 0x8000_0000, 0x3f80_0000,
    0xa5a5_0004, 0x7f7f_ffff, 0x0000_0001, 0x8000_0001,
    0xbf40_0000, 0x7f80_0000, 0x7fc1_2345, 0xff80_0000,
    0xa5a5_000c, 0x7f81_0001, 0x3f00_0000, 0x3eaa_aaab,
    0xa5a5_0010, 0xdead_beef,
];

#[rustfmt::skip]
const OUTPUT_MASK_31: Material = [
    0xa5a5_0000, 0x3ecc_cccd, 0x0000_0000, 0x3f80_0000,
    0xa5a5_0004, 0x7eaa_aaaa, 0x0000_0001, 0x8000_0001,
    0xbe80_0000, 0xffc0_0000, 0x7fc5_4321, 0xffc0_0000,
    0xa5a5_000c, 0x7fc1_0001, 0x3e2a_aaaa, 0x3ef1_c71d,
    0xa5a5_0010, 0xdead_beef,
];

// Recorded statuses in mask order. The output words of these captures can be
// reconstructed from the captures for masks 0 and 31.
#[rustfmt::skip]
const STATUS_BY_MASK: [u16; 32] = [
    0x0000, 0x0232, 0x0020, 0x0232, 0x0001, 0x0033, 0x0021, 0x0033,
    0x0021, 0x0033, 0x0021, 0x0033, 0x0021, 0x0033, 0x0021, 0x0033,
    0x0020, 0x0032, 0x0020, 0x0032, 0x0021, 0x0033, 0x0021, 0x0033,
    0x0021, 0x0033, 0x0021, 0x0033, 0x0021, 0x0033, 0x0021, 0x0033,
];
const MASK_BIT_BY_WORD: Material = [0, 2, 2, 2, 0, 1, 1, 1, 16, 4, 4, 4, 0, 8, 8, 8, 0, 0];

struct Case {
    mask: u32,
    fraction: u32,
    status: u16,
    output: Material,
}

#[rustfmt::skip]
const EXTRA_CASES: [Case; 7] = [
    Case { mask: 0xffff_ffe0, fraction: 0x7f80_0001, status: 0x0000, output: OUTPUT_MASK_0 },
    Case { mask: 0xffff_ffff, fraction: FRACTION, status: 0x0033, output: OUTPUT_MASK_31 },
    Case { mask: 31, fraction: 0x0000_0000, status: 0x0023, output: [
        0xa5a5_0000, 0x3dcc_cccd, 0x0000_0000, 0x3f80_0000,
        0xa5a5_0004, 0x7f7f_ffff, 0x0000_0001, 0x8000_0001,
        0xbf40_0000, 0xffc0_0000, 0x7fc5_4321, 0xffc0_0000,
        0xa5a5_000c, 0x7fc1_0001, 0x3f00_0000, 0x3eaa_aaab,
        0xa5a5_0010, 0xdead_beef,
    ] },
    Case { mask: 31, fraction: 0x3f80_0000, status: 0x0023, output: [
        0xa5a5_0000, 0x3f80_0000, 0x0000_0000, 0x3f80_0001,
        0xa5a5_0004, 0xff7f_ffff, 0x0000_0002, 0x0000_0000,
        0x3f40_0000, 0xffc0_0000, 0x7fc5_4321, 0xffc0_0000,
        0xa5a5_000c, 0x7fc1_0001, 0xbf00_0000, 0x3f40_0000,
        0xa5a5_0010, 0xdead_beef,
    ] },
    Case { mask: 31, fraction: 0xbf00_0000, status: 0x003b, output: [
        0xa5a5_0000, 0xbeb3_3333, 0x8000_0000, 0x3f7f_ffff,
        0xa5a5_0004, 0x7f80_0000, 0x0000_0000, 0x8000_0002,
        0xbfc0_0000, 0xffc0_0000, 0x7fc5_4321, 0xff80_0000,
        0xa5a5_000c, 0x7fc1_0001, 0x3f80_0000, 0x3e00_0001,
        0xa5a5_0010, 0xdead_beef,
    ] },
    Case { mask: 31, fraction: 0x7f80_0001, status: 0x0023, output: [
        0xa5a5_0000, 0x7fc0_0001, 0x7fc0_0001, 0x7fc0_0001,
        0xa5a5_0004, 0x7fc0_0001, 0x7fc0_0001, 0x7fc0_0001,
        0x7fc0_0001, 0xffc0_0000, 0x7fc5_4321, 0x7fc0_0001,
        0xa5a5_000c, 0x7fc1_0001, 0x7fc0_0001, 0x7fc0_0001,
        0xa5a5_0010, 0xdead_beef,
    ] },
    Case { mask: 31, fraction: 0x7f7f_ffff, status: 0x022b, output: [
        0xa5a5_0000, 0x7f66_6665, 0x0000_0000, 0x73ff_ffff,
        0xa5a5_0004, 0xff80_0000, 0x34ff_ffff, 0x34ff_ffff,
        0x7f80_0000, 0xffc0_0000, 0x7fc5_4321, 0xffc0_0000,
        0xa5a5_000c, 0x7fc1_0001, 0xff7f_ffff, 0x7ed5_5554,
        0xa5a5_0010, 0xdead_beef,
    ] },
];

fn captured_cases() -> impl Iterator<Item = Case> {
    (0u32..32)
        .zip(STATUS_BY_MASK)
        .map(|(mask, status)| Case {
            mask,
            fraction: FRACTION,
            status,
            output: std::array::from_fn(|word| {
                if mask & MASK_BIT_BY_WORD[word] == 0 {
                    OUTPUT_MASK_0[word]
                } else {
                    OUTPUT_MASK_31[word]
                }
            }),
        })
        .chain(EXTRA_CASES)
}

fn seeded_output() -> Material {
    std::array::from_fn(|word| 0xa5a5_0000 | word as u32)
}

#[test]
fn material_matches_captured_results() {
    for case in captured_cases() {
        let Case {
            mask,
            fraction,
            status,
            output: expected,
        } = case;
        let mut output = seeded_output();
        let (eax, sw) = interpolate_material(&LEFT, &RIGHT, fraction, &mut output, mask);
        assert_eq!(
            eax, EXPECTED_EAX,
            "EAX, mask {mask:#010x}, fraction {fraction:#010x}"
        );
        assert_eq!(
            sw, status,
            "x87 status, mask {mask:#010x}, fraction {fraction:#010x}"
        );
        assert!(
            output == expected,
            "mask {mask:#010x}, fraction {fraction:#010x}\nactual {output:08x?}\nexpected {expected:08x?}",
        );
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn material_matches_original() {
    let mut inputs: Vec<Vec<u8>> = captured_cases()
        .map(|case| {
            [case.mask, case.fraction]
                .into_iter()
                .chain(LEFT)
                .chain(RIGHT)
                .chain(seeded_output())
                .flat_map(u32::to_le_bytes)
                .chain(0xffffu16.to_le_bytes())
                .collect()
        })
        .collect();

    // Also vary every word independently, including EAX and the previous
    // contents of the destination. Pass signaling NaNs as raw words.
    let mut seed = 0x1000_3030u32;
    for mask in 0..=255u32 {
        let mut packet = mask.to_le_bytes().to_vec();
        for _ in 0..55 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            packet.extend(seed.to_le_bytes());
        }
        packet.extend(0xffffu16.to_le_bytes());
        inputs.push(packet);
    }

    compare_abi("World3D.dll", 0x3030, 0, "material", &inputs, |packet| {
        let word = |offset| u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap());
        let material = |start| std::array::from_fn(|index| word(start + index * 4));
        let (mask, fraction) = (word(0), word(4));
        let left = material(8);
        let right = material(80);
        let mut output = material(152);
        let (eax, sw) = interpolate_material(&left, &right, fraction, &mut output, mask);
        for (slot, bits) in packet[152..224].chunks_exact_mut(4).zip(output) {
            slot.copy_from_slice(&bits.to_le_bytes());
        }
        packet[224..226].copy_from_slice(&sw.to_le_bytes());
        eax
    });
}
