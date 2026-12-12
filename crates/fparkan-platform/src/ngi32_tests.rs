use std::collections::BTreeSet;

use crate::ngi32::{init_dispatch, ngi_3d_now, ngi_katmai, ngi_mmx, ngi_ppro, ni_get_proc_address};

const IMAGE_BASE: u32 = 0x1000_0000;
const FLAG_SLOTS: [usize; 5] = [0x15c, 0x160, 0x164, 0x168, 0x16c];

// GOG Ngi32.dll, SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// RVA 0x2f90. EAX and FNV-1a over the complete 0x314-byte little-endian output.
// The index gives the five flag values in slot order, least significant bit first.
const FRESH: [(u32, u64); 32] = [
    (0x0000_0000, 0x2518_14dc_ec12_b44a),
    (0x0000_0000, 0x9bf5_8448_9006_4e63),
    (0x0000_0000, 0x3f79_c292_2b09_601e),
    (0x0000_0000, 0x249f_e235_f11c_797d),
    (0x0000_0000, 0x4e90_98a6_5279_4fa2),
    (0x0000_0000, 0x2876_bad0_eab2_fd33),
    (0x0000_0000, 0xecf4_d71c_8ab2_a4ff),
    (0x0000_0000, 0x631f_d0fb_17bf_d574),
    (0x1001_5d80, 0x3d34_5a68_63d5_74c3),
    (0x1001_5d80, 0x3007_f950_c231_0d15),
    (0x1001_5d80, 0x4c83_1b15_fc37_5bba),
    (0x1001_5d80, 0xade0_6c76_eb13_98d2),
    (0x1001_5d80, 0x374c_44f4_5bcb_3a2d),
    (0x1001_5d80, 0x677b_08b2_9044_7a3b),
    (0x1001_5d80, 0x45dd_e24e_e181_6a1b),
    (0x1001_5d80, 0x3eb0_3c5e_66aa_02bf),
    (0x0000_0000, 0x5148_c568_1cf5_139b),
    (0x0000_0000, 0xb6bb_c09b_2823_473e),
    (0x0000_0000, 0xc1cc_2091_866e_4453),
    (0x0000_0000, 0xe520_4648_7a60_7b50),
    (0x0000_0000, 0xca84_9778_8a08_10f3),
    (0x0000_0000, 0xf419_c79b_78d1_318e),
    (0x0000_0000, 0x2714_888d_6e6c_f83a),
    (0x0000_0000, 0x1807_95c1_0416_1d41),
    (0x1001_5d80, 0x2054_50f4_c379_eaa2),
    (0x1001_5d80, 0xe882_d64c_04f6_ec1c),
    (0x1001_5d80, 0xc0a1_b13c_4742_b467),
    (0x1001_5d80, 0x8519_873c_ffc5_65ab),
    (0x1001_5d80, 0x5f75_2667_67df_c70c),
    (0x1001_5d80, 0x20bf_c0be_81e8_cd2a),
    (0x1001_5d80, 0xcbd3_11cf_d1c0_d926),
    (0x1001_5d80, 0x65bf_1f96_e25a_fc4e),
];
const MAX_FLAGS: (u32, u64) = (0x1001_5d80, 0x2c66_0a44_432c_43c7);

// First and second flag masks, then EAX and the output fingerprint of the second call.
const REPEATED: [(usize, usize, (u32, u64)); 6] = [
    (31, 0, (0x0000_0000, 0x9841_3b68_a764_e78a)),
    (2, 4, (0x0000_0000, 0x63a8_93dc_bc5c_78ae)),
    (1, 16, (0x0000_0000, 0x6615_6565_3432_7f38)),
    (0, 31, (0x1001_5d80, 0x65bf_1f96_e25a_fc4e)),
    (8, 24, (0x1001_5d80, 0x2054_50f4_c379_eaa2)),
    (24, 8, (0x1001_5d80, 0x3d34_5a68_63d5_74c3)),
];

const fn slot(offset: usize) -> usize {
    (offset - 0x058) / 4
}

fn set_flags(words: &mut [u32; 197], mask: usize, enabled: u32) {
    for (bit, offset) in FLAG_SLOTS.into_iter().enumerate() {
        words[slot(offset)] = ((mask >> bit) & 1) as u32 * enabled;
    }
}

fn fresh_input(mask: usize, enabled: u32) -> [u32; 197] {
    let mut words = std::array::from_fn(|index| 0xd000_0058 + index as u32 * 4);
    set_flags(&mut words, mask, enabled);
    words
}

fn repeated_input(first: usize, second: usize) -> [u32; 197] {
    let mut words = fresh_input(first, 1);
    init_dispatch(&mut words, IMAGE_BASE);
    set_flags(&mut words, second, 1);
    words
}

fn fingerprint(words: &[u32; 197]) -> u64 {
    words
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

#[test]
fn dispatch_matches_captured_initialization() {
    for (mask, (eax, memory)) in FRESH.into_iter().enumerate() {
        let mut words = fresh_input(mask, 1);
        assert_eq!(
            init_dispatch(&mut words, IMAGE_BASE),
            eax,
            "mask {mask:#x}, EAX"
        );
        assert_eq!(fingerprint(&words), memory, "mask {mask:#x}, memory");
    }

    let mut words = fresh_input(31, u32::MAX);
    assert_eq!(init_dispatch(&mut words, IMAGE_BASE), MAX_FLAGS.0);
    assert_eq!(fingerprint(&words), MAX_FLAGS.1);
}

#[test]
fn dispatch_matches_captured_reinitialization() {
    for (first, second, (eax, memory)) in REPEATED {
        let mut words = repeated_input(first, second);
        assert_eq!(
            init_dispatch(&mut words, IMAGE_BASE),
            eax,
            "masks {first:#x} -> {second:#x}, EAX"
        );
        assert_eq!(
            fingerprint(&words),
            memory,
            "masks {first:#x} -> {second:#x}, memory"
        );
    }

    let mut fresh = fresh_input(0, 1);
    init_dispatch(&mut fresh, IMAGE_BASE);
    assert_eq!(fresh[slot(0x220)], 0xd000_0220);

    let mut repeated = repeated_input(31, 0);
    init_dispatch(&mut repeated, IMAGE_BASE);
    assert_eq!(repeated[slot(0x220)], 0x1001_f3e0);
    assert_eq!(repeated[slot(0x234)], 0x1001_4260);
    assert_eq!(repeated[slot(0x238)], 0x1002_08e0);
    assert_eq!(repeated[slot(0x354)], 0x1002_3d60);
}

#[test]
fn dispatch_targets_are_listed_in_the_ledger() {
    let ledger: BTreeSet<_> = include_str!("../../../docs/reference/ledger/Ngi32.dll.tsv")
        .lines()
        .skip(1)
        .map(|row| {
            let (rva, _) = row.split_once('\t').unwrap();
            u32::from_str_radix(rva.strip_prefix("0x").unwrap(), 16).unwrap()
        })
        .collect();
    let mut targets = BTreeSet::new();
    for mask in 0..FRESH.len() {
        let mut words = fresh_input(mask, 1);
        init_dispatch(&mut words, IMAGE_BASE);
        targets.extend(
            words
                .into_iter()
                .map(|address| address.wrapping_sub(IMAGE_BASE))
                .filter(|rva| (0x1000..0x31000).contains(rva)),
        );
    }
    assert_eq!(targets.len(), 403);
    let missing: Vec<_> = targets.difference(&ledger).collect();
    assert!(
        missing.is_empty(),
        "dispatch RVAs missing from ledger: {missing:#x?}"
    );
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn dispatch_matches_original_dll() {
    let inputs: Vec<_> = (0..FRESH.len())
        .map(|mask| fresh_input(mask, 1))
        .chain([fresh_input(31, u32::MAX)])
        .chain(REPEATED.map(|(first, second, _)| repeated_input(first, second)))
        .map(|words| words.into_iter().flat_map(u32::to_le_bytes).collect())
        .collect();
    crate::oracle::compare_abi(
        "Ngi32.dll",
        0x2f90,
        0x3a058,
        "ngidispatch",
        &inputs,
        |packet| {
            assert_eq!(packet.len(), 0x314);
            let chunks = packet.as_chunks_mut::<4>().0;
            let mut words = std::array::from_fn(|index| u32::from_le_bytes(chunks[index]));
            let eax = init_dispatch(&mut words, IMAGE_BASE);
            for (chunk, word) in chunks.iter_mut().zip(words) {
                *chunk = word.to_le_bytes();
            }
            eax
        },
    );
}

type DispatchSetter = fn(&mut [u32; 197], u32, u32) -> u32;

// Entry RVA, CPU capability mask and the corresponding function.
const SETTERS: [(u32, u32, DispatchSetter); 4] = [
    (0x4470, 0x0000_8000, ngi_mmx),
    (0x4510, 0x0004_0000, ngi_ppro),
    (0x4560, 0x0080_0000, ngi_3d_now),
    (0x44c0, 0x0100_0000, ngi_katmai),
];

// EAX and selected flag captured from each setter for the same 16 inputs.
const SETTER_RESULTS: [(u32, u32); 16] = [
    (0, 0),
    (0, 0),
    (1, 0),
    (1, 1),
    (0, 0),
    (0, 0),
    (1, 0),
    (1, 0),
    (0, 0),
    (0, 0),
    (1, 0),
    (1, 1),
    (0, 2),
    (0, 2),
    (1, 2),
    (1, 2),
];

fn setter_input(case: usize, flag_slot: usize, capability: u32) -> (u32, [u32; 197]) {
    let mut words = fresh_input(0, 1);
    let enabled = if case & 1 != 0 { u32::MAX } else { 0 };
    words[slot(0x158)] = if case & 2 != 0 {
        capability
    } else {
        !capability
    };
    words[slot(0x170)] = if case & 4 != 0 { u32::MAX } else { 0 };
    words[flag_slot] = if case & 8 != 0 { 2 } else { 0 };
    (enabled, words)
}

#[test]
fn dispatch_setters_match_captured_results() {
    for ((rva, capability, setter), flag_offset) in SETTERS.into_iter().zip(FLAG_SLOTS) {
        let flag_slot = slot(flag_offset);
        for (case, (eax, flag)) in SETTER_RESULTS.into_iter().enumerate() {
            let (enabled, mut words) = setter_input(case, flag_slot, capability);
            let mut expected = words;
            expected[flag_slot] = flag;
            init_dispatch(&mut expected, IMAGE_BASE);

            let result = setter(&mut words, IMAGE_BASE, enabled);
            assert_eq!(result, eax, "RVA {rva:#x}, case {case:#x}, EAX");
            assert_eq!(
                words[flag_slot], flag,
                "RVA {rva:#x}, case {case:#x}, selected flag"
            );
            for (i, (actual, expected)) in words.into_iter().zip(expected).enumerate() {
                let offset = 0x058 + i * 4;
                assert_eq!(
                    actual, expected,
                    "RVA {rva:#x}, case {case:#x}, slot {offset:#05x}"
                );
            }
        }
    }
}

fn proc_address_indices() -> impl Iterator<Item = (u32, usize)> {
    (0..197).map(|index| (index as u32, index)).chain([
        (0x4000_0000, 0),
        (0x8000_0001, 1),
        (0xc000_00c4, 196),
    ])
}

#[test]
fn proc_address_matches_captured_indices() {
    let words = fresh_input(0, 1);
    for (argument, index) in proc_address_indices() {
        assert_eq!(
            ni_get_proc_address(&words, argument),
            words[index],
            "index {argument:#010x}"
        );
    }
}

fn compare_dispatch_export(
    entry: u32,
    vectors: impl Iterator<Item = (u32, [u32; 197])>,
    run: impl Fn(&mut [u32; 197], u32) -> u32,
) {
    let inputs: Vec<_> = vectors
        .map(|(arg, words)| {
            std::iter::once(arg)
                .chain(words)
                .flat_map(u32::to_le_bytes)
                .collect()
        })
        .collect();
    crate::oracle::compare_abi(
        "Ngi32.dll",
        entry,
        0x3a058,
        "ngidispatch",
        &inputs,
        |packet| {
            assert_eq!(packet.len(), 0x318);
            let (arg, memory) = packet.split_first_chunk_mut::<4>().unwrap();
            let chunks = memory.as_chunks_mut::<4>().0;
            let mut words = std::array::from_fn(|index| u32::from_le_bytes(chunks[index]));
            let eax = run(&mut words, u32::from_le_bytes(*arg));
            for (chunk, word) in chunks.iter_mut().zip(words) {
                *chunk = word.to_le_bytes();
            }
            eax
        },
    );
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn dispatch_setters_match_original_dll() {
    for ((rva, capability, setter), flag_offset) in SETTERS.into_iter().zip(FLAG_SLOTS) {
        let inputs =
            (0..SETTER_RESULTS.len()).map(|case| setter_input(case, slot(flag_offset), capability));
        compare_dispatch_export(rva, inputs, |words, enabled| {
            setter(words, IMAGE_BASE, enabled)
        });
    }
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn proc_address_matches_original_dll() {
    let inputs = proc_address_indices().map(|(arg, _)| (arg, fresh_input(0, 1)));
    compare_dispatch_export(0x45f0, inputs, |words, index| {
        ni_get_proc_address(words, index)
    });
}

fn bit_inputs() -> impl Iterator<Item = u32> {
    (0..512).flat_map(|low| [low, low | 0xffff_fe00])
}

#[test]
fn bit_scan_matches_captured_results() {
    // GOG Ngi32.dll 0x1b6b0. Every group of 32 inputs returned the same EAX.
    let results = [
        5, 4, 3, 3, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0,
    ];
    for (i, input) in bit_inputs().enumerate() {
        assert_eq!(
            crate::ngi32::leading_zeros_bits_8_to_4(input),
            results[i / 32],
            "input {input:#010x}"
        );
    }
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn bit_scan_matches_original_dll() {
    let inputs: Vec<_> = bit_inputs().map(|v| v.to_le_bytes().to_vec()).collect();
    crate::oracle::compare_abi("Ngi32.dll", 0x1b6b0, 0, "ngibits", &inputs, |packet| {
        crate::ngi32::leading_zeros_bits_8_to_4(u32::from_le_bytes(packet.try_into().unwrap()))
    });
}

use crate::ngi32;

const RETURN_INPUT_EAX: [u32; 4] = [0, 0x1234_5678, u32::MAX, 0x8000_0000];
const RETURN_ZERO_EAX: [u32; 4] = [0; 4];
const RETURN_ONE_EAX: [u32; 4] = [1; 4];

type ReturnCase = (u32, u32, [u32; 4], fn(&mut [u8]) -> u32);

// GOG Ngi32.dll, SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// Entry RVA, captured stack bytes popped, captured EAX for each input, Rust call.
#[rustfmt::skip]
const RETURN_CASES: [ReturnCase; 32] = [
    (0x23d0,  0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_23d0)),
    (0x2590,  8, RETURN_ZERO_EAX,  |packet| run_return(packet, ngi32::ngi_tune_direct_draw)),
    (0x25a0,  8, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::vrt_set_view_pos)),
    (0x25b0, 12, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::vrt_set_origin)),
    (0x25c0, 20, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::vrt_redraw_rect)),
    (0x25d0, 16, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::vrt_put_pixel)),
    (0x25e0, 24, RETURN_ZERO_EAX,  |packet| run_return(packet, ngi32::vrt_bind)),
    (0x25f0, 16, RETURN_ZERO_EAX,  |packet| run_return(packet, ngi32::vrt_browse)),
    (0x2600, 24, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::vrt_set_fade_table)),
    (0x2610, 12, RETURN_ZERO_EAX,  |packet| run_return(packet, ngi32::ngi_str_length)),
    (0x2620, 32, RETURN_ZERO_EAX,  |packet| run_return(packet, ngi32::n3d_get_portal_clip_rect)),
    (0x2630, 20, RETURN_ZERO_EAX,  |packet| run_return(packet, ngi32::vrt_set_clip_rect)),
    (0x2640, 28, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::vrt_line)),
    (0x2650, 32, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::vrt_rotate_image_old)),
    (0x2660,  4, RETURN_ZERO_EAX,  |packet| run_return(packet, ngi32::vrt_get_cmp)),
    (0x2990,  0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::ngi_profile_start)),
    (0x2a00,  0, RETURN_ZERO_EAX,  |packet| run_return(packet, ngi32::ngi_fixed_mem_max_block)),
    (0x47d0,  0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_47d0)),
    (0x8300,  0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_8300)),
    (0xd290,  4, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::vrt_unbind)),
    (0xf210,  0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_f210)),
    (0x12910, 0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_12910)),
    (0x15850, 0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_15850)),
    (0x169e0, 0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_169e0)),
    (0x19260, 0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_19260)),
    (0x20120, 0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_20120)),
    (0x208d0, 4, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_208d0)),
    (0x2a52b, 0, RETURN_INPUT_EAX, |packet| run_return(packet, ngi32::return_2a52b)),
    (0x2f221, 0, RETURN_ONE_EAX,   |packet| run_return(packet, ngi32::return_2f221)),
    (0x2f381, 0, RETURN_ONE_EAX,   |packet| run_return(packet, ngi32::return_2f381)),
    (0x2f435, 0, RETURN_ONE_EAX,   |packet| run_return(packet, ngi32::return_2f435)),
    (0x30381, 0, RETURN_ZERO_EAX,  |packet| run_return(packet, ngi32::return_30381)),
];

fn return_input(eax: u32) -> [u8; 40] {
    let mut packet = [0xa5; 40];
    packet[..4].copy_from_slice(&eax.to_le_bytes());
    for (byte, value) in packet[8..].iter_mut().zip(1..=32) {
        *byte = value;
    }
    packet
}

fn run_return<const N: usize>(packet: &mut [u8], function: fn(u32, [u32; N]) -> u32) -> u32 {
    assert_eq!(packet.len(), 40);
    let words = packet.as_chunks_mut::<4>().0;
    let eax = u32::from_le_bytes(words[0]);
    let args = std::array::from_fn(|index| u32::from_le_bytes(words[2 + index]));
    let result = function(eax, args);
    words[1] = (std::mem::size_of_val(&args) as u32).to_le_bytes();
    result
}

#[test]
fn returns_match_captured_results() {
    for (rva, popped, outputs, run) in RETURN_CASES {
        for (eax, expected_eax) in RETURN_INPUT_EAX.into_iter().zip(outputs) {
            let mut packet = return_input(eax);
            let mut expected = packet;
            expected[4..8].copy_from_slice(&popped.to_le_bytes());
            assert_eq!(run(&mut packet), expected_eax, "RVA {rva:#x}, EAX {eax:#x}");
            assert_eq!(packet, expected, "RVA {rva:#x}, EAX {eax:#x}, packet");
        }
    }
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn returns_match_original_dll() {
    let inputs: Vec<_> = RETURN_INPUT_EAX
        .map(|eax| return_input(eax).to_vec())
        .into();
    for (rva, _, _, run) in RETURN_CASES {
        crate::oracle::compare_abi("Ngi32.dll", rva, 0, "ngireturn", &inputs, run);
    }
}
