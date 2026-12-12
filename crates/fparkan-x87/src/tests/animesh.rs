use crate::{
    animesh::{normal_scale, plane, scale_vector, vector},
    oracle::compare_abi,
};

// GOG AniMesh.dll SHA-256 65659bf67f20e5be77d67a5b2f59968f61b94293143807fa59ca451c560c4f7e.
const MODULE: &str = "AniMesh.dll";
const NORMAL_SCALE: u32 = 0x3800_0100;
const GLOBAL_INPUTS: [u32; 2] = [0, u32::MAX];
const DESTINATION: [u32; 4] = [0xa5a5_a5a5, 0xbbbb_bbbb, 0xcccc_cccc, 0xdddd_dddd];
const ONE: u32 = 0x3f80_0000;

struct Case {
    normal: [u32; 3],
    factor: u32,
    scaled: [u32; 3],
    anchor: [u32; 3],
    plane: [u32; 4],
}

// All words are raw f32 bits. The vector constructor returned the input
// words unchanged for each case, including the signaling NaN.
const CASES: [Case; 7] = [
    Case {
        normal: [0; 3],
        factor: NORMAL_SCALE,
        scaled: [0; 3],
        anchor: [ONE; 3],
        plane: [0, 0, 0, 0x8000_0000],
    },
    Case {
        normal: [0x8000_0000, ONE, 0],
        factor: ONE,
        scaled: [0x8000_0000, ONE, 0],
        anchor: [0xbf80_0000, 0x4040_0000, 0xc000_0000],
        plane: [0x8000_0000, ONE, 0, 0xc040_0000],
    },
    Case {
        normal: [0x3f00_0000, 0x3e80_0000, 0xbf40_0000],
        factor: NORMAL_SCALE,
        scaled: [0x3780_0100, 0x3700_0100, 0xb7c0_0180],
        anchor: [0x4040_0000, 0x40a0_0000, 0x40e0_0000],
        plane: [0x3f00_0000, 0x3e80_0000, 0xbf40_0000, 0x4020_0000],
    },
    // Cancellation distinguishes the original addition order at x87 precision.
    Case {
        normal: [ONE; 3],
        factor: NORMAL_SCALE,
        scaled: [NORMAL_SCALE; 3],
        anchor: [ONE, 0x4b80_0000, 0xcb80_0000],
        plane: [ONE, ONE, ONE, 0xbf80_0000],
    },
    Case {
        normal: [ONE; 3],
        factor: NORMAL_SCALE,
        scaled: [NORMAL_SCALE; 3],
        anchor: [0x4b80_0000, ONE, 0xcb80_0000],
        plane: [ONE, ONE, ONE, 0xbf80_0000],
    },
    Case {
        normal: [1, 0x7f7f_ffff, 0],
        factor: NORMAL_SCALE,
        scaled: [0, 0x7800_00ff, 0],
        anchor: [0xc000_0000, 0x4000_0000, ONE],
        plane: [1, 0x7f7f_ffff, 0, 0xff80_0000],
    },
    Case {
        normal: [0x7fc0_00aa, 0x8000_0000, 0x7f80_0001],
        factor: NORMAL_SCALE,
        scaled: [0x7fc0_00aa, 0x8000_0000, 0x7fc0_0001],
        anchor: [0xbf80_0000, 0, ONE],
        plane: [0x7fc0_00aa, 0x8000_0000, 0x7fc0_0001, 0xffc0_00aa],
    },
];

fn read_float(bytes: &[u8]) -> f32 {
    f32::from_le_bytes(bytes[..4].try_into().unwrap())
}

fn read_vector(bytes: &[u8]) -> [f32; 3] {
    [
        read_float(bytes),
        read_float(&bytes[4..]),
        read_float(&bytes[8..]),
    ]
}

fn write_floats(bytes: &mut [u8], values: &[f32]) {
    for (slot, value) in bytes.chunks_exact_mut(4).zip(values) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn packet(words: impl IntoIterator<Item = u32>) -> Vec<u8> {
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

#[test]
fn normal_scale_bits() {
    assert_eq!(normal_scale().to_bits(), NORMAL_SCALE);
}

#[test]
fn vector_bits() {
    for (index, case) in CASES.iter().enumerate() {
        let [x, y, z] = case.normal.map(f32::from_bits);
        assert_eq!(
            vector(x, y, z).map(f32::to_bits),
            case.normal,
            "case {index}"
        );
    }
}

#[test]
fn scaled_vector_bits() {
    for (index, case) in CASES.iter().enumerate() {
        let normal = case.normal.map(f32::from_bits);
        let factor = f32::from_bits(case.factor);
        assert_eq!(
            scale_vector(&normal, factor).map(f32::to_bits),
            case.scaled,
            "case {index}"
        );
    }
}

#[test]
fn plane_bits() {
    for (index, case) in CASES.iter().enumerate() {
        let normal = case.normal.map(f32::from_bits);
        let anchor = case.anchor.map(f32::from_bits);
        assert_eq!(
            plane(&normal, &anchor).map(f32::to_bits),
            case.plane,
            "case {index}"
        );
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn normal_scale_matches_original() {
    let inputs = GLOBAL_INPUTS.map(|word| packet([word]));
    compare_abi(MODULE, 0x11eb0, 0x269c0, "global", &inputs, |bytes| {
        bytes.copy_from_slice(&normal_scale().to_le_bytes());
        0
    });
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn vector_matches_original() {
    let inputs = CASES.map(|case| {
        packet(
            case.normal
                .into_iter()
                .chain(DESTINATION[..3].iter().copied()),
        )
    });
    compare_abi(MODULE, 0xee40, 0, "anivector", &inputs, |bytes| {
        let [x, y, z] = read_vector(bytes);
        write_floats(&mut bytes[12..], &vector(x, y, z));
        12
    });
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn scaled_vector_matches_original() {
    let inputs = CASES.map(|case| {
        packet(
            case.normal
                .into_iter()
                .chain([case.factor])
                .chain(DESTINATION[..3].iter().copied()),
        )
    });
    compare_abi(MODULE, 0xe3b0, 0, "aniscale", &inputs, |bytes| {
        let normal = read_vector(bytes);
        let factor = read_float(&bytes[12..]);
        write_floats(&mut bytes[16..], &scale_vector(&normal, factor));
        16
    });
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn plane_matches_original() {
    let inputs = CASES.map(|case| {
        packet(
            case.normal
                .into_iter()
                .chain(case.anchor)
                .chain(DESTINATION),
        )
    });
    compare_abi(MODULE, 0xf260, 0, "aniplane", &inputs, |bytes| {
        let normal = read_vector(bytes);
        let anchor = read_vector(&bytes[12..]);
        write_floats(&mut bytes[24..], &plane(&normal, &anchor));
        0
    });
}
