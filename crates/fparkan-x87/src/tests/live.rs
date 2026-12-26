//! Original DLL adapters. Each buffer starts with the inputs followed by
//! the writable fields, including padding where the DLL must leave it alone.
use super::*;
use oracle::compare_abi;
use proptest::prelude::*;

fn words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..][..4].try_into().unwrap()))
}

fn packet(input: &[u32], len: usize) -> Vec<u8> {
    let mut bytes = vec![0xa5; len];
    write(&mut bytes, input);
    bytes
}

fn write(bytes: &mut [u8], data: &[u32]) {
    for (offset, word) in data.iter().enumerate() {
        bytes[4 * offset..][..4].copy_from_slice(&word.to_le_bytes());
    }
}

// GOG iron3d.dll RVA 0x7eda0, SHA-256
// d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa.
// This isolates FMUL and FISTP from the runtime's node capacity calculation.
#[rustfmt::skip]
const DURABILITY: &[(u32, u32)] = &[
    (0, 0), (0x8000_0000, 0), (1, 0),
    (0x3c75_c28f, 2), (0x3ccc_cccd, 2),
    (0x3e47_ae13, 19), (0x3e47_ae14, 20), (0x3e47_ae15, 20),
    (0x3f4b_851e, 79), (0x3f4b_851f, 80), (0x3f4b_8520, 80),
    (0x3f80_0000, 100), (0x3fc0_0000, 150), (0xbe47_ae14, 0xffff_ffec),
    (0x4c00_0000, 0xc800_0000), (0x7f80_0000, 0), (0x7fc0_0001, 0), (0x7f7f_ffff, 0),
];

fn run_durability_7eda0(bytes: &mut [u8]) -> u32 {
    let [bits, count, _] = words(bytes);
    crate::iron3d::instrument::durability_percent_7eda0(|selector| {
        write(&mut bytes[4..], &[count.wrapping_add(1), selector]);
        bits
    }) as u32
}

#[test]
fn durability_multiply_then_round() {
    for &(bits, expected) in DURABILITY {
        let mut bytes = packet(&[bits, u32::MAX, 0x5555_5555], 12);
        assert_eq!(run_durability_7eda0(&mut bytes), expected, "{bits:08x}");
        assert_eq!(words::<3>(&bytes), [bits, 0, 0x31], "{bits:08x}");
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn durability_multiply_then_round_matches_original() {
    let inputs: Vec<_> = DURABILITY
        .iter()
        .map(|&(bits, _)| packet(&[bits, 0, 0x5555_5555], 12))
        .collect();
    compare_abi(
        "iron3d.dll",
        0x7eda0,
        0xe4374,
        "commandlink",
        &inputs,
        run_durability_7eda0,
    );
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn durability_generated_matches_original() {
    let specials = prop::sample::select(vec![
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x807f_ffff,
        0x0080_0000,
        0x8080_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x7f7f_ffff,
        0xff7f_ffff,
        0x7f80_0000,
        0xff80_0000,
        0x7fc0_0001,
        0xffc0_0001,
        0x7f80_0001,
        0xff80_0001,
        0x3e47_ae13,
        0x3e47_ae14,
        0x3f4b_851e,
        0x3f4b_851f,
    ]);
    let near_half = |(n, offset): (u32, i32)| {
        let center = (((f64::from(n) + 0.5) / 100.0) as f32).to_bits();
        center.wrapping_add_signed(offset)
    };
    let bits = prop_oneof![
        3 => any::<u32>(),
        3 => specials,
        6 => (0_u32..100, -2_i32..=2).prop_map(near_half),
        4 => (prop::sample::select(vec![19_u32, 79]), -2_i32..=2).prop_map(near_half),
    ];
    property::compare(
        "iron3d.dll RVA 0x7eda0",
        property::seed(0x7eda0),
        512,
        (bits, any::<u32>(), any::<u32>()),
        |(bits, count, selector)| packet(&[bits, count, selector], 12),
        |inputs| oracle::original_results("iron3d.dll", 0x7eda0, 0xe4374, "commandlink", inputs),
        run_durability_7eda0,
    );
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn sincos_status_and_pair() {
    let inputs: Vec<_> = SINCOS
        .iter()
        .map(|&(angle, _, _)| {
            let mut bytes = vec![0xa5; 18];
            bytes[..8].copy_from_slice(&angle.to_le_bytes());
            bytes
        })
        .collect();
    compare_abi("Ngi32.dll", 0x1b6e0, 0, "sincos", &inputs, |bytes| {
        let angle = f64::from_le_bytes(bytes[..8].try_into().unwrap());
        let mut pair = words(&bytes[8..]).map(f32::from_bits);
        let mut stack = crate::X87Stack::EMPTY;
        ngi32::ngi_get_sin_cos(&mut stack, angle, &mut pair);
        let sw = stack.status;
        write(&mut bytes[8..], &pair.map(f32::to_bits));
        bytes[16..].copy_from_slice(&sw.to_le_bytes());
        0
    });
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn integer_conversions() {
    let inputs: Vec<_> = INTEGERS
        .iter()
        .map(|&(bits, _, _)| fld64(f64::from_bits(bits)))
        .chain(extended_rounding_inputs().map(|(real, _)| real))
        .map(|real| {
            let mut bytes = vec![0xa5; 18];
            bytes[..10].copy_from_slice(&real);
            bytes
        })
        .collect();
    let operand = |bytes: &[u8]| -> Real { bytes[..10].try_into().unwrap() };
    compare_abi("Terrain.dll", 0x58e14, 0, "ftol", &inputs, |bytes| {
        let result = terrain::ftol(operand(bytes));
        bytes[10..].copy_from_slice(&result.to_le_bytes());
        result as u32
    });
    for (module, dst, round) in [
        (
            "Behavior.dll",
            0x5d0e0,
            behavior::round_to_word as fn(Real, &mut i64) -> u32,
        ),
        ("ArealMap.dll", 0x3d0c0, crate::arealmap::round_to_word),
        ("Wizard.dll", 0xd090, wizard::round_to_word),
    ] {
        compare_abi(module, 0x1000, dst, "round", &inputs, |bytes| {
            let mut scratch = i64::from_le_bytes(bytes[10..].try_into().unwrap());
            let ret = round(operand(bytes), &mut scratch);
            bytes[10..].copy_from_slice(&scratch.to_le_bytes());
            ret
        });
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn unsigned_coordinates() {
    let inputs: Vec<_> = COORDINATES
        .iter()
        .map(|&(word, _, _)| packet(&[word, !word, 0xabad1dea], 20))
        .collect();
    compare_abi("ai.dll", 0x5c70, 0, "uintpair", &inputs, |bytes| {
        let [x, y] = words(bytes);
        let mut record = words(&bytes[8..]);
        ai::store_coordinates(&mut record, x, y);
        write(&mut bytes[8..], &record);
        0
    });
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn dimensions() {
    let inputs: Vec<_> = DIMENSIONS
        .iter()
        .map(|&(w, h, _)| packet(&[w as u32, h as u32, 0x80001234], 36))
        .collect();
    compare_abi("services.dll", 0x4610, 0, "dimensions", &inputs, |bytes| {
        let [w, h, flags] = words(bytes);
        let mut record = words(&bytes[12..]);
        let address = record.as_ptr();
        let mut stack = X87Stack::EMPTY;
        let result = services::set_dimensions(&mut stack, &mut record, w as i32, h as i32, flags);
        write(&mut bytes[12..], result);
        u32::from(address == result.as_ptr())
    });
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn global_initializers() {
    let inputs = [0_u32, u32::MAX, 0x12345678].map(|bits| bits.to_le_bytes().to_vec());
    for (module, entry, dst, init) in [
        (
            "iron3d.dll",
            0x41270,
            0x10918c,
            iron3d::init_sine as fn(&mut f32),
        ),
        ("Terrain.dll", 0x6210, 0x718f0, terrain::init_cosine),
        ("Terrain.dll", 0x44c80, 0x73030, terrain::init_sqrt_two),
    ] {
        compare_abi(module, entry, dst, "global", &inputs, |bytes| {
            let mut v = f32::from_le_bytes(bytes.try_into().unwrap());
            init(&mut v);
            bytes.copy_from_slice(&v.to_le_bytes());
            0
        });
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn atan_and_sqrt() {
    let inputs: Vec<_> = ANGLES.iter().map(|(xyz, _)| packet(xyz, 24)).collect();
    compare_abi("Terrain.dll", 0x4f9c0, 0, "angles", &inputs, |bytes| {
        let output = angles(words(bytes));
        write(&mut bytes[12..], &output);
        0
    });
}
