use super::ANGLES;
use crate::{oracle::compare_abi, terrain::camera::*};

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
const METHODS: [u32; 12] = [
    0x4f620, 0x4f640, 0x4f650, 0x4f680, 0x4f760, 0x4f770, 0x4f980, 0x4f9c0, 0x4fa20, 0x4fa60,
    0x4fae0, 0x4fb00,
];
const VTABLE: u32 = 0x665b4;
const OUT: usize = 0x1a4;
const STATUS: usize = 0x1b4;
const PACKET_LEN: usize = 0x1b8;
const RECT: [u32; 4] = [1, 2, 3, 4];
const POSITION_TAG: u32 = 0xaabb_ccdd;
const FLAGS: u32 = 0x81f3_2e45;
const PARAMETER: u32 = 0x0023_0001;
const MODE: u32 = 0x1234_5678;
const SCALAR_SEED: u32 = 0x0654_3210;

// ST(0) as a significand and sign/exponent, followed by the status before FSTP.
const SCALAR_LOADS: [(u64, u16, u16); 13] = [
    (0x0000_0000_0000_0000, 0x0000, 0x3800),
    (0x0000_0000_0000_0000, 0x8000, 0x3800),
    (0x8000_0000_0000_0000, 0x3fff, 0x3800),
    (0xc000_0000_0000_0000, 0xc000, 0x3800),
    (0x8000_0000_0000_0000, 0x4000, 0x3800),
    (0x8000_0000_0000_0000, 0xc000, 0x3800),
    (0x8000_0000_0000_0000, 0x3f81, 0x3800),
    (0xffff_ff00_0000_0000, 0x407e, 0x3800),
    (0x8100_0400_0000_0000, 0x3fff, 0x3800),
    (0xc000_0100_0000_0000, 0x7fff, 0x3801),
    (0x8000_0000_0000_0000, 0x3f6a, 0x3802),
    (0x8000_0000_0000_0000, 0x7fff, 0x3800),
    (0xaaaa_ab00_0000_0000, 0x3ffd, 0x3800),
];
const SCALAR_SEED_LOAD: (u64, u16, u16) = (0xd432_1000_0000_0000, 0x3f8c, 0x3800);

#[rustfmt::skip]
const EXTRA_ANGLES: [([u32; 3], [u32; 3]); 4] = [
    ([0x7f80_0001, 0xffc0_0123, 0x7fc4_5678], [0xffc0_0123, 0xffc0_0123, 0x7fc4_5678]),
    ([1, 0x8000_0001, 1], [0xbf49_0fdb, 0x4016_cbe4, 0x3f1d_9014]),
    ([0x7f80_0000, 0xff80_0000, 0x3f00_0000], [0xbf49_0fdb, 0x4016_cbe4, 0]),
    ([0x3eaa_aaab, 0x3f76_6666, 0xbf00_0000], [0x3f9e_633b, 0x3eaa_b27d, 0xbee9_a313]),
];
const ANGLE_STATUS: [u16; 13] = [
    0, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 1, 0x22, 0x20, 0x20,
];

fn words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..][..4].try_into().unwrap()))
}

fn write(bytes: &mut [u8], data: &[u32]) {
    for (offset, word) in data.iter().enumerate() {
        bytes[4 * offset..][..4].copy_from_slice(&word.to_le_bytes());
    }
}

fn input([x, y, z]: [u32; 3], dirty: bool) -> [u8; PACKET_LEN] {
    let mut bytes = [0xa5; PACKET_LEN];
    bytes[..OUT].fill(0x5a);
    write(&mut bytes, &[VTABLE, 0x66558, 0xaaaa_5555, 0, u32::MAX]);
    write(&mut bytes[0x120..], &[u32::from(dirty) << 31]);
    write(
        &mut bytes[0x15c..],
        &[
            POSITION_TAG,
            0,
            FLAGS,
            PARAMETER,
            MODE,
            RECT[0],
            RECT[1],
            RECT[2],
            RECT[3],
            if dirty { x } else { SCALAR_SEED },
        ],
    );

    let mut source: [u32; 16] = std::array::from_fn(|i| 0x1111_0000 + i as u32);
    let mut cached: [u32; 16] = std::array::from_fn(|i| 0x2222_0000 + i as u32);
    let angles_matrix = if dirty { &mut source } else { &mut cached };
    [angles_matrix[0], angles_matrix[4], angles_matrix[8]] = [x, y, z];
    [source[3], source[7], source[11]] = [z, y, x];
    write(&mut bytes[0x20..], &source);
    write(&mut bytes[0x60..], &cached);
    write(&mut bytes[OUT..], &[x, y, z, 0xface_abba]);
    bytes
}

fn apply(rva: u32, bytes: &mut [u8]) -> u32 {
    let mut camera: Camera = words(bytes);
    let out = &mut bytes[OUT..STATUS];
    let args = words::<4>(out);
    let mut sw = 0;
    let eax = match rva {
        0x4f620 => {
            set_mode(&mut camera, args[0]);
            0
        }
        0x4f640 => mode(&camera),
        0x4f650 => {
            set_rect(&mut camera, args);
            0x170
        }
        0x4f680 => {
            write(out, &rect(&camera));
            OUT as u32
        }
        0x4f760 => flags(&camera),
        0x4f770 => {
            set_callback(&mut camera, args[0]);
            0
        }
        0x4f980 => {
            let position = position(&mut camera).unwrap();
            write(out, &position);
            position[2]
        }
        0x4f9c0 => {
            let (result, status) = angles(&mut camera).unwrap();
            write(out, &result);
            sw = status;
            OUT as u32
        }
        0x4fa20 => {
            write(out, &[matrix(&mut camera).unwrap()]);
            0
        }
        0x4fa60 => parameter(&camera, args[0], args[1]),
        0x4fae0 => {
            sw = set_scalar(&mut camera, args[0]);
            0
        }
        0x4fb00 => {
            let (result, status) = scalar(&camera);
            out[..10].copy_from_slice(&result);
            sw = status;
            0
        }
        _ => unreachable!("unexpected camera RVA {rva:#x}"),
    };
    write(&mut bytes[..OUT], &camera);
    bytes[STATUS..STATUS + 2].copy_from_slice(&sw.to_le_bytes());
    eax
}

fn angle_vectors() -> impl Iterator<Item = ([u32; 3], [u32; 3])> {
    ANGLES.iter().copied().chain(EXTRA_ANGLES)
}

#[test]
fn camera_calls_match_captured_results() {
    for (index, (xyz, expected_angles)) in angle_vectors().enumerate() {
        let [x, y, z] = xyz;
        for dirty in [false, true] {
            let input = input(xyz, dirty);
            for rva in METHODS {
                let mut actual = input;
                let eax = apply(rva, &mut actual);
                let mut expected = input;
                let mut expected_sw = 0;
                let expected_eax = match rva {
                    0x4f620 => {
                        write(&mut expected[0x16c..], &[x]);
                        0
                    }
                    0x4f640 => MODE,
                    0x4f650 => {
                        expected.copy_within(OUT..STATUS, 0x170);
                        0x170
                    }
                    0x4f680 => {
                        write(&mut expected[OUT..], &RECT);
                        OUT as u32
                    }
                    0x4f760 => FLAGS,
                    0x4f770 => {
                        write(&mut expected[0x160..], &[x]);
                        0
                    }
                    0x4f980 => {
                        write(&mut expected[OUT..], &[z, y, x, POSITION_TAG]);
                        x
                    }
                    0x4f9c0 => {
                        write(&mut expected[OUT..], &expected_angles);
                        expected_sw = ANGLE_STATUS[index];
                        OUT as u32
                    }
                    0x4fa20 => {
                        write(&mut expected[OUT..], &[0x60]);
                        0
                    }
                    0x4fa60 => PARAMETER,
                    0x4fae0 => {
                        let (stored, status) = match x {
                            0x7f80_0001 => (0x7fc0_0001, 1),
                            1 => (1, 2),
                            _ => (x, 0),
                        };
                        write(&mut expected[0x180..], &[stored]);
                        expected_sw = status;
                        0
                    }
                    0x4fb00 => {
                        let (significand, sign_exponent, status) = if dirty {
                            SCALAR_LOADS[index]
                        } else {
                            SCALAR_SEED_LOAD
                        };
                        expected[OUT..OUT + 8].copy_from_slice(&significand.to_le_bytes());
                        expected[OUT + 8..OUT + 10].copy_from_slice(&sign_exponent.to_le_bytes());
                        expected_sw = status;
                        0
                    }
                    _ => unreachable!(),
                };
                if dirty && matches!(rva, 0x4f9c0 | 0x4fa20) {
                    expected.copy_within(0x20..0x60, 0x60);
                    write(&mut expected[0x120..], &[0]);
                }
                expected[STATUS..STATUS + 2].copy_from_slice(&expected_sw.to_le_bytes());

                let context = || format!("Terrain.dll RVA {rva:#x}, vector {index}, dirty={dirty}");
                assert_eq!(eax, expected_eax, "{}, EAX", context());
                if let Some(offset) = actual.iter().zip(expected).position(|(&a, b)| a != b) {
                    assert_eq!(
                        actual[offset],
                        expected[offset],
                        "{}, packet byte {offset:#x}",
                        context(),
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn camera_calls_match_original() {
    let inputs: Vec<_> = angle_vectors()
        .flat_map(|(xyz, _)| [false, true].map(|dirty| input(xyz, dirty).to_vec()))
        .collect();
    for rva in METHODS {
        compare_abi("Terrain.dll", rva, VTABLE, "camera", &inputs, |bytes| {
            apply(rva, bytes)
        });
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn sky_heading_rounding_matches_original() {
    let inputs = [[0xbd75_2dc6, 0x3f7f_8a7d, 0], [0xbd6e_15ad, 0x3f7f_9132, 0]]
        .map(|xyz| input(xyz, false).to_vec());
    compare_abi("Terrain.dll", 0x4f9c0, VTABLE, "camera", &inputs, |bytes| {
        apply(0x4f9c0, bytes)
    });
}
