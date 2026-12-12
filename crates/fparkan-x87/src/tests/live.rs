//! Original DLL adapters. Each buffer starts with the inputs followed by
//! the writable fields, including padding where the DLL must leave it alone.
use super::*;
use oracle::compare_abi;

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
        let sw = ngi32::ngi_get_sin_cos(angle, &mut pair);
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
        let result = services::set_dimensions(&mut record, w as i32, h as i32, flags);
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
