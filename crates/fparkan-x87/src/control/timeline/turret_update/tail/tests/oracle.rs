use super::*;
use crate::property;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 24 * 4;
const RESPONSE: usize = 119 * 4;

fn packet(input: [u32; 24]) -> Vec<u8> {
    let mut bytes: Vec<_> = input.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let input =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..(i + 1) * 4].try_into().unwrap()));
    for (dst, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(words(input)) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_TIMELINE_TAIL_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_timeline_tail.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the GOG Control.dll, AniMesh.dll and the timeline tail oracle"]
fn fixed_tail_packets_match_original() {
    let cases: &[&[(usize, u32)]] = &[
        &[],
        &[(4, 1)],
        &[(0, 0x777), (1, 0)],
        &[(0, 0x200), (2, 2), (5, 1)],
        &[(1, 1), (2, 3), (5, 1)],
        &[(3, 1), (6, 7)],
        &[(6, 8)],
        &[(3, 1), (6, 15)],
        &[(0, 0x200), (19, 0x3f00_0000)],
        &[(0, 0x100), (2, 3), (6, 4), (8, 0)],
        &[(6, 0x70)],
        &[(3, 1), (6, 0xf0)],
        &[
            (0, 0x200),
            (16, 0x8000_0000),
            (17, 0x7f80_4321),
            (19, 0x7f80_1432),
        ],
        &[(1, 1), (2, 3), (6, 1), (22, 1), (23, 0x3f00_0000)],
        &[(7, 0x7fc0_1234), (9, 0x7fc0_5678), (22, 1), (23, 1)],
        &[
            (7, 0),
            (10, 0),
            (11, 0),
            (12, 0),
            (22, 1),
            (23, 0x8000_0000),
        ],
    ];
    let inputs: Vec<_> = cases
        .iter()
        .map(|changes| {
            let mut input = baseline();
            for &(index, value) in *changes {
                input[index] = value;
            }
            packet(input)
        })
        .chain(std::iter::once(packet(IDLE)))
        .collect();
    for (index, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), code);
        for (word, (actual, expected)) in actual[REQUEST..]
            .chunks_exact(4)
            .zip(expected[REQUEST..].chunks_exact(4))
            .enumerate()
        {
            assert_eq!(
                actual,
                expected,
                "tail case {} result word {word}",
                index + 1
            );
        }
    }
}

#[test]
#[ignore = "requires the GOG Control.dll, AniMesh.dll and the timeline tail oracle"]
fn generated_tail_packets_match_original() {
    let scalar = prop_oneof![
        2 => any::<u32>(),
        4 => (-40.0_f32..40.0).prop_map(f32::to_bits),
        3 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x807f_ffff, ONE, 0xbf80_0000, 0x3f00_0000,
            0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_4321, 0x7f7f_ffff,
        ]),
    ];
    let strategy =
        (any::<u32>(), proptest::collection::vec(scalar, 24)).prop_map(|(flags, values)| {
            let mut p: [u32; 24] = values.try_into().unwrap();
            p[0] = [0x100, 0x200, 0x400, 0x777][(flags & 3) as usize];
            p[2] = 2 + ((flags >> 2) & 3);
            p[3] = (flags >> 4) & 1;
            p[4] = (flags >> 5) & 1;
            p[5] = (flags >> 6) & 1;
            p[6] = ((flags >> 7) & 15) | (((flags >> 16) & 15) << 4);
            let normal_rows = u32::from(p[2] > 2 && p[6] & 5 == 0)
                + u32::from(p[2] > 3 && p[6] & 2 == 0)
                + u32::from(p[2] > 4);
            let requested_count = (flags >> 11) & 3;
            p[1] = if requested_count == 0 {
                0
            } else {
                requested_count.max(normal_rows)
            };
            p[8] = (flags >> 13) & 1;
            p[22] = (flags >> 14) & 1;
            p
        });
    for seed in [property::seed(0x27470), 0, u64::MAX] {
        property::compare(
            "Control.dll RVA 0x27470 common tail",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run,
        );
    }
}
