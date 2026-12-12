use crate::{ngi32::segment_plane, oracle::compare_abi};

const UNWRITTEN: [u32; 3] = [0xa5a5_a5a5, 0xbbbb_bbbb, 0xcccc_cccc];
const X_PLANE: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
const Y_PLANE: [f32; 4] = [0.0, 1.0, 0.0, 0.0];
const NAN: f32 = f32::from_bits(0x7fc1_2345);
const MIN_SUBNORMAL: f32 = f32::from_bits(1);

type Input = ([f32; 4], [f32; 3], [f32; 3], f32);

// GOG Ngi32.dll RVA 0x1d560.
// SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
#[rustfmt::skip]
const CAPTURED: [(Input, u32, [u32; 3]); 17] = [
    // Plane, start, end, threshold, return value, output bits.
    ((Y_PLANE, [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], 0.0), 1, [0, 0x3380_0000, 0]),
    ((Y_PLANE, [0.0, -1.0, 0.0], [0.0, 1.0, 0.0], 0.0), 0, UNWRITTEN),
    ((Y_PLANE, [1.0, 1.0, 2.0], [3.0, 1.0, 4.0], 0.0), 0, UNWRITTEN),
    ((Y_PLANE, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0], 0.0), 0, UNWRITTEN),
    ((Y_PLANE, [0.0, -1.0, 0.0], [0.0, -2.0, 0.0], 0.0), 0, UNWRITTEN),
    ((Y_PLANE, [0.0, 2.0, 0.0], [0.0, 1.0, 0.0], 0.0), 0, UNWRITTEN),
    ((Y_PLANE, [1.0, 1.0, -2.0], [2.0, 0.0, 3.0], 0.0), 1, [0x4000_0000, 0x3380_0000, 0x403f_fffe]),
    (([0.0, 1.0, 0.0, -2.0], [1.0, 3.5, 2.0], [6.0, -7.25, -4.0], 0.0), 1, [0x3fd9_4d66, 0x3fff_ffff, 0x3f94_d653]),
    (([0.125, -0.5, 0.75, -1.0], [2.0, -2.0, 5.0], [-4.0, 5.0, -2.0], 0.0), 1, [0xbf06_bca0, 0x3f72_86bc, 0x4003_5e51]),
    (([1.0, 1.0, 1.0, -16_777_216.0], [16_777_216.0, 1.0, 0.0], [16_777_216.0, -1.0, 0.0], 0.0), 1, [0x4b80_0000, 0x3380_0000, 0]),
    ((X_PLANE, [1.0, 2.0, 3.0], [NAN, -1.0, -2.0], 0.0), 1, [0x7fc1_2345; 3]),
    ((X_PLANE, [NAN, 2.0, 3.0], [-1.0, -1.0, -2.0], 0.0), 0, UNWRITTEN),
    ((X_PLANE, [1.0, 2.0, 3.0], [0.5, -1.0, -2.0], 0.5), 1, [0x3380_0000, 0xc07f_fffe, 0xc0df_fffe]),
    ((X_PLANE, [1.0, 2.0, 3.0], [0.5, -1.0, -2.0], 0.25), 0, UNWRITTEN),
    ((X_PLANE, [1.0, 2.0, 3.0], [0.5, -1.0, -2.0], 1.0), 0, UNWRITTEN),
    ((X_PLANE, [MIN_SUBNORMAL, 2.0, 3.0], [0.0, -1.0, -2.0], 0.0), 1, [0xffc0_0000; 3]),
    ((Y_PLANE, [0.0, 2.0, 0.0], [0.0, -1.0, 0.0], 0.0), 1, [0; 3]),
];

fn packet((plane, start, end, threshold): Input) -> Vec<u8> {
    plane
        .into_iter()
        .chain(start)
        .chain(end)
        .map(f32::to_bits)
        .chain(UNWRITTEN)
        .chain([threshold.to_bits()])
        .flat_map(u32::to_le_bytes)
        .collect()
}

#[test]
fn segment_plane_matches_captured_results() {
    for (index, ((plane, start, end, threshold), expected_result, expected_out)) in
        CAPTURED.into_iter().enumerate()
    {
        let mut out = UNWRITTEN.map(f32::from_bits);
        let result = segment_plane(&plane, &start, &end, &mut out, threshold);
        assert_eq!(
            (result, out.map(f32::to_bits)),
            (expected_result, expected_out),
            "vector {}",
            index + 1,
        );
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn segment_plane_matches_original() {
    let mut state = 0x5197_1301_u32;
    let mut word = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    let mut packets: Vec<_> = CAPTURED
        .into_iter()
        .map(|(input, _, _)| packet(input))
        .collect();
    packets.extend((0..256).map(|index| {
        let mut sample = || {
            let bits = word();
            if index < 128 {
                (bits as i32 >> 16) as f32 / 256.0
            } else {
                f32::from_bits(bits)
            }
        };
        packet((
            std::array::from_fn(|_| sample()),
            std::array::from_fn(|_| sample()),
            std::array::from_fn(|_| sample()),
            sample(),
        ))
    }));
    compare_abi(
        "Ngi32.dll",
        0x1d560,
        0x37224,
        "segmentplane",
        &packets,
        |bytes| {
            let read = |offset| f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
            let plane = [0, 4, 8, 12].map(read);
            let start = [16, 20, 24].map(read);
            let end = [28, 32, 36].map(read);
            let mut out = [40, 44, 48].map(read);
            let result = segment_plane(&plane, &start, &end, &mut out, read(52));
            for (dst, value) in bytes[40..52].chunks_exact_mut(4).zip(out) {
                dst.copy_from_slice(&value.to_le_bytes());
            }
            result
        },
    );
}
