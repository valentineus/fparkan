use super::*;
use crate::property;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 28 * 4;
const RESPONSE: usize = 42 * 4;

fn packet(words: [u32; 28]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let p: [u32; 28] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = p[2];
    if p[3] != 0 {
        stack.fld_m32(p[4]);
    }
    let body: &[u32; 16] = p[9..25].try_into().unwrap();
    let matrix = if p[0] == 2 {
        *body
    } else {
        pose_matrix_15f20(p[5..9].try_into().unwrap(), body, &mut mxcsr, &mut stack)
    };
    let mut point = p[25..28].try_into().unwrap();
    if p[0] != 0 {
        point_in_pose_space(&matrix, &mut point, &mut mxcsr);
    }
    let result = &mut bytes[REQUEST..];
    let values = matrix
        .into_iter()
        .chain(point)
        .chain([0x007f_0000 | u32::from(stack.status), u32::from(stack.tags)]);
    for (dst, word) in result[..84].chunks_exact_mut(4).zip(values) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    for (dst, register) in result[84..164].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&register);
    }
    result[164..].copy_from_slice(&mxcsr.to_le_bytes());
    0
}

fn native(input: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_POSE_MATRIX_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_pose_matrix.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, input)
}

#[test]
#[ignore = "requires the GOG Control.dll, Ngi32.dll and x86 control_pose_matrix oracle"]
fn pose_matrix_and_inverse_point_match_original() {
    const ONE: u32 = 0x3f80_0000;
    let mut identity = [0u32; 28];
    identity[8] = ONE;
    identity[9..25].copy_from_slice(&[ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE]);
    identity[25..28].copy_from_slice(&[0x0000_0001, 0x8000_0000, 0x7f80_1234]);
    let inputs: Vec<_> = (0..3)
        .flat_map(|operation| {
            [0x1f80, 0x5f81, 0x9f80, 0xff80]
                .into_iter()
                .flat_map(move |mxcsr| {
                    [0, 8].into_iter().map(move |alignment| {
                        let mut p = identity;
                        p[0] = operation;
                        p[1] = alignment;
                        p[2] = mxcsr;
                        p[3] = 1;
                        p[4] = 0xbf40_0000;
                        packet(p)
                    })
                })
        })
        .collect();
    for (input, (code, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), code);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the GOG Control.dll, Ngi32.dll and x86 control_pose_matrix oracle"]
fn generated_pose_matrices_and_points_match_original() {
    let scalar = prop_oneof![
        2 => any::<u32>(),
        4 => (-16.0_f32..16.0).prop_map(f32::to_bits),
        3 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x807f_ffff, 0x3f80_0000, 0xbf80_0000,
            0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_5678, 0x7f7f_ffff,
        ]),
    ];
    let strategy = (
        0..=2_u32,
        any::<u32>(),
        proptest::collection::vec(scalar, 28),
    )
        .prop_map(|(operation, flags, words)| {
            let mut p: [u32; 28] = words.try_into().unwrap();
            p[0] = operation;
            p[1] = (flags & 1) * 8;
            p[2] = 0x1f80 | (flags & 0xe03f);
            p[3] = (flags >> 1) & 1;
            p
        });
    for seed in [property::seed(0x15f20), 0, u64::MAX] {
        property::compare(
            "Control.dll RVA 0x15f20 / Ngi32.dll RVA 0x1cef0",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run,
        );
    }
}
