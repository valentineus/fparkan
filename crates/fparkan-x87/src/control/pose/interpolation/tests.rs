use super::*;
use std::cell::Cell;

const REQUEST: usize = 380;
const RESPONSE: usize = 164;
const ONE: u32 = 0x3f80_0000;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn short(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + 4 * i))
}

fn put_words(bytes: &mut Vec<u8>, words: &[u32]) {
    for value in words {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

fn state_from_request(request: &[u8]) -> PoseInterpolationState {
    PoseInterpolationState {
        flags: word(request, 0),
        old_pivot: words(request, 344),
        new_pivot: words(request, 356),
        relative: words(request, 104),
        previous: words(request, 120),
        current: words(request, 136),
        prior: words(request, 152),
        base: words(request, 216),
        published: words(request, 280),
    }
}

fn evaluate(request: &[u8]) -> [u8; RESPONSE] {
    assert_eq!(request.len(), REQUEST);
    let mut stack = X87Stack {
        status: short(request, 20),
        tags: short(request, 22),
        st: std::array::from_fn(|i| request[24 + 10 * i..34 + 10 * i].try_into().unwrap()),
    };
    let mut state = state_from_request(request);
    let before = state;
    let mut cell = word(request, 12);
    let mut mxcsr = word(request, 16);
    let queried = Cell::new(None);
    interpolate_owner_pose_15a50(
        &mut state,
        word(request, 4),
        word(request, 8),
        &mut stack,
        &mut mxcsr,
        &mut cell,
        |pivot, stack, _, _| {
            assert_eq!(*pivot, [0; 3]);
            assert!(queried.replace(Some((stack.status, stack.tags))).is_none());
            *pivot = words(request, 368);
            Ok::<(), std::convert::Infallible>(())
        },
    )
    .unwrap();
    assert_eq!(
        state,
        PoseInterpolationState {
            published: state.published,
            ..before
        }
    );
    let pivot = queried.get();
    assert_eq!(pivot.is_some(), before.flags & 0x1_0000 == 0);
    let (pivot_status, pivot_tags) = pivot.unwrap_or((0, 0));
    let mut result = Vec::with_capacity(RESPONSE);
    put_words(&mut result, &state.published);
    put_words(&mut result, &[cell, mxcsr]);
    for value in [0x007f, stack.status, stack.tags, u16::from(pivot.is_some())] {
        result.extend_from_slice(&value.to_le_bytes());
    }
    result.extend_from_slice(stack.st.as_flattened());
    result.extend_from_slice(&pivot_status.to_le_bytes());
    result.extend_from_slice(&pivot_tags.to_le_bytes());
    result.try_into().unwrap()
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let result = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&result);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::{path::PathBuf, process::Command};
    let executable = std::env::var_os("FPARKAN_CONTROL_POSE_INTERPOLATION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-interpolation.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(executable);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the 32-bit control-pose-interpolation.exe and GOG DLLs"]
fn interpolation_generated_matches_original() {
    use crate::property;
    use proptest::{
        array::{uniform16, uniform3, uniform4},
        prelude::*,
    };

    let word = || {
        prop_oneof![
            4 => any::<u32>().prop_map(|bits| (bits & 0x807f_ffff) | 0x3f00_0000),
            2 => any::<u32>(),
            3 => proptest::sample::select(vec![
                0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
                0x3e80_0000, 0x3f00_0000, ONE, 0x7f7f_ffff, 0xff7f_ffff,
                0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xffc5_4321,
                0x7f81_2345, 0xff81_2345,
            ]),
        ]
        .boxed()
    };
    let phase = || {
        prop_oneof![
            5 => any::<u32>().prop_map(|bits| (bits & 0x007f_ffff) | 0x3f00_0000),
            2 => proptest::sample::select(vec![0, 0x8000_0000, 0x3e80_0000, ONE]),
            1 => word(),
        ]
        .boxed()
    };
    let strategy = (
        uniform3(uniform4(word())),
        uniform3(uniform16(word())),
        uniform3(uniform3(word())),
        (phase(), phase()),
        (any::<u32>(), any::<u32>(), any::<bool>(), any::<bool>()),
    );
    for seed in [property::seed(0x15a50), property::seed(0x15a51)] {
        property::compare(
            "Control.dll RVA 0x15a50",
            seed,
            1024,
            strategy.clone(),
            |(quats, matrices, pivots, (alpha, weight), (flags, cell, occupied, flush))| {
                let mut request = Vec::with_capacity(REQUEST + RESPONSE);
                put_words(
                    &mut request,
                    &[
                        flags,
                        alpha,
                        weight,
                        cell,
                        if flush { 0x9f80 } else { 0x1f80 },
                    ],
                );
                let (status, tags, registers) = if occupied {
                    let mut registers = [0_u8; 80];
                    registers[7..10].copy_from_slice(&[0x80, 0xff, 0x3f]);
                    (0x3800_u16, 0x3fff_u16, registers)
                } else {
                    (0, 0xffff, [0; 80])
                };
                request.extend_from_slice(&status.to_le_bytes());
                request.extend_from_slice(&tags.to_le_bytes());
                request.extend_from_slice(&registers);
                for quat in quats {
                    put_words(&mut request, &quat);
                }
                for matrix in matrices {
                    put_words(&mut request, &matrix);
                }
                for pivot in pivots {
                    put_words(&mut request, &pivot);
                }
                assert_eq!(request.len(), REQUEST);
                request.resize(REQUEST + RESPONSE, 0);
                request
            },
            original,
            run_packet,
        );
    }
}

fn unhex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

// Direct native Control.dll 0x15a50 vectors, with a fractional rotation and
// distinct base, prior and pivot coordinates.
fn fixed_request(case: usize) -> Vec<u8> {
    let mut request = Vec::with_capacity(REQUEST);
    let direct = matches!(case, 1 | 3);
    put_words(
        &mut request,
        &[
            if direct { 0x1_0000 } else { 0 },
            if case == 3 { 0x3f40_0000 } else { 0x3ec0_0000 },
            if case == 3 { 0x8000_0000 } else { 0x3e80_0000 },
            ONE,
            if case == 2 { 0x9f80 } else { 0x1f80 },
        ],
    );
    let (status, tags) = if case == 3 {
        (0x3820_u16, 0x3fff_u16)
    } else {
        (0, 0xffff)
    };
    request.extend_from_slice(&status.to_le_bytes());
    request.extend_from_slice(&tags.to_le_bytes());
    let mut registers = [0_u8; 80];
    if case == 3 {
        registers[7..10].copy_from_slice(&[0x80, 0xff, 0x3f]);
    }
    request.extend_from_slice(&registers);
    put_words(
        &mut request,
        &[
            0x3f6c_835e,
            0,
            0,
            0x3ec3_ef15,
            ONE,
            0,
            0,
            0,
            0x3f35_04f3,
            0x3f35_04f3,
            0,
            0,
        ],
    );
    put_words(
        &mut request,
        &[
            ONE,
            0,
            0,
            0x40a0_0000,
            0,
            ONE,
            0,
            ONE,
            0,
            0,
            ONE,
            0xbf80_0000,
            0,
            0,
            0,
            ONE,
        ],
    );
    put_words(
        &mut request,
        &[
            0,
            0xbf80_0000,
            0,
            0x4040_0000,
            ONE,
            0,
            0,
            0xc000_0000,
            0,
            0,
            ONE,
            0x3f00_0000,
            0,
            0,
            0,
            ONE,
        ],
    );
    put_words(&mut request, &[0x7fc0_def1; 16]);
    let pivots = if case == 2 {
        [
            [0x8000_0000, 1, 0x7fc1_2345],
            [0x8000_0001, 0x7f80_0000, 0x7fa5_4321],
            [0x8000_0000, 1, 0x7fc1_2345],
        ]
    } else {
        [
            [ONE, 0xbf00_0000, 0x3e80_0000],
            [0xbf00_0000, 0x3fc0_0000, ONE],
            [0x3e80_0000, 0x3f00_0000, 0xbf80_0000],
        ]
    };
    for pivot in pivots {
        put_words(&mut request, &pivot);
    }
    assert_eq!(request.len(), REQUEST);
    request
}

#[test]
fn interpolation_matches_native_vectors() {
    for (case, expected) in FIXED_RESPONSES.iter().enumerate() {
        assert_eq!(
            evaluate(&fixed_request(case)).as_slice(),
            unhex(expected),
            "case {case}"
        );
    }
}

#[test]
fn pivot_callback_preserves_shared_cell_through_linear_second_slerp() {
    let request = fixed_request(0);
    let mut state = state_from_request(&request);
    state.previous = [ONE, 0, 0, 0];
    state.current = state.previous;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = ONE;
    let queried = Cell::new(false);
    interpolate_owner_pose_15a50(
        &mut state,
        0x3ec0_0000,
        0x3e80_0000,
        &mut stack,
        &mut mxcsr,
        &mut cell,
        |pivot, _, _, shared_cell| {
            assert!(!queried.replace(true));
            assert_eq!(*pivot, [0; 3]);
            *pivot = [ONE, 0, 0];
            *shared_cell = 0x4f12_3456;
            Ok::<(), std::convert::Infallible>(())
        },
    )
    .unwrap();
    assert!(queried.get());
    assert_eq!(cell, 0x4f12_3456);
}

#[test]
fn failed_pivot_stops_before_matrix_publication() {
    let mut state = state_from_request(&fixed_request(0));
    assert_eq!(state.flags & 0x1_0000, 0);
    let before = state;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = ONE;
    let at_callback = Cell::new(None);
    let result = interpolate_owner_pose_15a50(
        &mut state,
        0x3ec0_0000,
        0x3e80_0000,
        &mut stack,
        &mut mxcsr,
        &mut cell,
        |pivot, stack, mxcsr, cell| {
            assert_eq!(*pivot, [0; 3]);
            *cell = 0x4f12_3456;
            *mxcsr = 0x9f80;
            at_callback.set(Some(*stack));
            Err(7_u32)
        },
    );
    assert_eq!(result, Err(7));
    assert_eq!(state, before);
    assert_eq!(Some(stack), at_callback.get());
    assert_eq!((mxcsr, cell), (0x9f80, 0x4f12_3456));
}

const FIXED_RESPONSES: [&str; 4] = [
    concat!(
        "76a294beccb24bbf261608bf67582840b5f9743f582e77bee42225be904120c0",
        "00000000f6350ebf8ddd543f000070bf0000000000000000000000000000803f",
        "0000b53fa01f00007f002000ffff010000000000000000000000000000000029",
        "118dfebf000000000076a294fcbf00000000007eaec0fb3f0000000000000000",
        "0080000000000000000000000000000000f6358efebf00000000000000f0febf",
        "2000ffff",
    ),
    concat!(
        "76a294beccb24bbf261608bf00007040b5f9743f582e77bee42225be000060bf",
        "00000000f6350ebf8ddd543f000080bd0000000000000000000000000000803f",
        "0000b53fa01f00007f002000ffff000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "0080000000000000000000000000000000f6358efebf0000000000000080fbbf",
        "00000000",
    ),
    concat!(
        "76a294beccb24bbf261608bf2143e57fb5f9743f582e77bee42225be2143e57f",
        "00000000f6350ebf8ddd543f2143e57f0000000000000000000000000000803f",
        "0000b53fa09f00007f003300ffff010000000000000000000000000000000045",
        "23c1ff7f000000000076a29468bf000000000076a29468bf0000000000000000",
        "0080000000000000000000000000000000f6358efebf00000000002143e5ff7f",
        "2000ffff",
    ),
    concat!(
        "053c0ebf1ef7a2beb4a044bf00009040e0d9543f50cc59beba6403bf0000803e",
        "00000000e77c6cbf5e00c43e000020bf0000000000000000000000000000803f",
        "0000b53fa01f00007f002038ff3f00000000000000000080ff3f000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "0080000000000000000000000000000000e77cecfebf00000000000000a0febf",
        "00000000",
    ),
];

#[test]
#[ignore = "requires FPARKAN_CONTROL_POSE_INTERPOLATION_REPLAY from a GOG capture"]
fn interpolation_replays_native_responses() {
    let path = std::env::var_os("FPARKAN_CONTROL_POSE_INTERPOLATION_REPLAY")
        .expect("path to native interpolation replay TSV");
    let content = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for line in content
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [label, request, expected] = fields.as_slice() else {
            panic!("invalid native interpolation replay row {count}");
        };
        assert_eq!(
            evaluate(&unhex(request)).as_slice(),
            unhex(expected),
            "{label}"
        );
        count += 1;
    }
    assert_ne!(count, 0);
}

#[test]
#[ignore = "requires FPARKAN_CONTROL_POSE_INTERPOLATION_LIVE_REPLAY from a GOG capture"]
fn interpolation_replays_live_matrices_and_x87() {
    let path = std::env::var_os("FPARKAN_CONTROL_POSE_INTERPOLATION_LIVE_REPLAY")
        .expect("path to live interpolation replay TSV");
    let content = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for line in content
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [label, request, expected] = fields.as_slice() else {
            panic!("invalid live interpolation replay row {count}");
        };
        let actual = evaluate(&unhex(request));
        let mut projected = Vec::with_capacity(70);
        projected.extend_from_slice(&actual[..64]);
        projected.extend_from_slice(&actual[72..78]);
        assert_eq!(projected, unhex(expected), "{label}");
        count += 1;
    }
    assert_ne!(count, 0);
}
