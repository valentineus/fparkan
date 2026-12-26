use super::*;
use crate::animesh::pose::sample::{NodeSampleAuthor, NodeSampleKey, NodeSampleSource};
use crate::{oracle, property};
use proptest::{
    array::{uniform2, uniform3, uniform4},
    prelude::*,
};
use std::{path::PathBuf, process::Command};

mod body_phase;
mod body_step;
mod live;

const REQUEST: usize = 184;
const RESPONSE: usize = 112;
const ONE: u32 = 0x3f80_0000;
const FOUR: u32 = 0x4080_0000;
const SCALE: [u32; 3] = [0x4000_0000, 0xbf00_0000, 0x3f40_0000];
const SPECIAL_SCALE: [u32; 3] = [0x8000_0000, 1, 0x7f81_2345];
const KEY0: NodeSampleKey = NodeSampleKey {
    position: [0x8000_0000, 0x3f8d_5678, 0x4043_2101],
    frame: 0,
    rotation: [32767, 513, -517, 0],
};
const KEY1: NodeSampleKey = NodeSampleKey {
    position: [0x40a8_7f01, 0xc090_1223, 0x3e1c_0d33],
    frame: FOUR,
    rotation: [11585, -315, 699, 30580],
};

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn short(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + i * 4))
}

fn put_words(bytes: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

fn evaluate(request: &[u8], root_author: u32) -> [u8; RESPONSE] {
    assert_eq!(request.len(), REQUEST);
    let keys = std::array::from_fn::<_, 2, _>(|i| {
        let at = 44 + 24 * i;
        NodeSampleKey {
            position: words(request, at),
            frame: word(request, at + 12),
            rotation: std::array::from_fn(|j| short(request, at + 16 + j * 2) as i16),
        }
    });
    // The native fixture uses authored row zero. A second row allows the
    // forwarding test to exercise the physical root's authored index.
    let mut authors = [NodeSampleAuthor {
        map_start: u16::MAX,
        last_key: 0,
    }; 2];
    authors[root_author as usize] = NodeSampleAuthor {
        map_start: 0,
        last_key: 1,
    };
    let source = NodeSampleSource {
        authors: &authors,
        frame_map: &[0, 0, 0, 0, 1, 1, 1, 1],
        keys: &keys,
        frame_count: 8,
    };
    let pose = PoseInterpolation {
        phase_words: [words(request, 16), words(request, 24)],
        alpha: word(request, 4),
        weight: word(request, 8),
        dirty: 0,
    };
    let mut stack = X87Stack {
        status: short(request, 100),
        tags: short(request, 102),
        st: std::array::from_fn(|i| request[104 + 10 * i..114 + 10 * i].try_into().unwrap()),
    };
    let mut cell = word(request, 92);
    let mut mxcsr = word(request, 96);
    let pivot = root_node_pivot_5df0(
        source,
        root_author,
        pose,
        word(request, 12) as u8,
        words(request, 32),
        &mut stack,
        &mut cell,
        &mut mxcsr,
    )
    .unwrap();
    let mut response = Vec::with_capacity(RESPONSE);
    put_words(&mut response, &pivot);
    put_words(&mut response, &[cell, mxcsr, ROTATION_DECODE_SCALE]);
    for value in [0x007f, stack.status, stack.tags, 0] {
        response.extend_from_slice(&value.to_le_bytes());
    }
    response.extend_from_slice(stack.st.as_flattened());
    response.try_into().unwrap()
}

fn packet(
    selector: u32,
    alpha: u32,
    weight: u32,
    enabled: u32,
    scale: [u32; 3],
    keys: [NodeSampleKey; 2],
    cell: u32,
    mxcsr: u32,
    stack: X87Stack,
    endpoints: [u32; 4],
) -> Vec<u8> {
    let mut request = Vec::with_capacity(REQUEST + RESPONSE);
    put_words(&mut request, &[selector, alpha, weight, enabled]);
    put_words(&mut request, &endpoints);
    put_words(&mut request, &scale);
    for key in keys {
        put_words(&mut request, &key.position);
        put_words(&mut request, &[key.frame]);
        for component in key.rotation {
            request.extend_from_slice(&component.to_le_bytes());
        }
    }
    put_words(&mut request, &[cell, mxcsr]);
    request.extend_from_slice(&stack.status.to_le_bytes());
    request.extend_from_slice(&stack.tags.to_le_bytes());
    request.extend_from_slice(stack.st.as_flattened());
    assert_eq!(request.len(), REQUEST);
    request.resize(REQUEST + RESPONSE, 0);
    request
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let response = evaluate(&packet[..REQUEST], 0);
    packet[REQUEST..].copy_from_slice(&response);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_POSE_PIVOT_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/animesh-pose-pivot.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(PathBuf::from(root).join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn fixed(case: usize) -> Vec<u8> {
    let (selector, alpha, weight, enabled, scale, occupied, csr) = match case {
        0 => (0, 0, 0, 0, SCALE, false, 0x1f80),
        1 => (0, 0x3f00_0000, ONE, 0, SCALE, false, 0x1f80),
        2 => (0, 0x3f00_0000, 0x3ec0_0000, 0, SCALE, false, 0x1f80),
        3 => (
            0xfedc_9876,
            0x3f00_0000,
            0x3ec0_0000,
            0,
            SCALE,
            false,
            0x1f80,
        ),
        4 => (0, 0x3f00_0000, 0x3ec0_0000, 0x80, SCALE, false, 0x1f80),
        5 => (0, 0x3f00_0000, 0x3ec0_0000, 0x100, SCALE, false, 0x1f80),
        6 => (0, 0x3f00_0000, 0x3ec0_0000, 1, SPECIAL_SCALE, true, 0x9f80),
        7 => (0, ONE, 0x3f00_0000, 1, SCALE, false, 0x1f80),
        _ => panic!("unknown fixed case"),
    };
    let mut stack = X87Stack::EMPTY;
    if occupied {
        stack.status = 0x3820;
        stack.tags = 0x3fff;
        stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
    }
    packet(
        selector,
        alpha,
        weight,
        enabled,
        scale,
        [KEY0, KEY1],
        0x1234_5678,
        csr,
        stack,
        [0, FOUR, ONE, FOUR],
    )
}

fn unhex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn root_pivots_match_native_vectors() {
    for (case, expected) in FIXED_RESPONSES.iter().enumerate() {
        let request = fixed(case);
        assert_eq!(
            evaluate(&request[..REQUEST], 0).as_slice(),
            unhex(expected),
            "case {case}"
        );
    }
}

#[test]
fn root_pivot_uses_the_first_physical_nodes_authored_row() {
    let request = fixed(2);
    assert_eq!(
        evaluate(&request[..REQUEST], 1),
        evaluate(&request[..REQUEST], 0)
    );
}

fn word_strategy() -> impl Strategy<Value = u32> {
    prop_oneof![
        3 => any::<u32>(),
        2 => any::<u32>().prop_map(|bits| (bits & 0x807f_ffff) | 0x3f00_0000),
        3 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3e80_0000, 0x3f00_0000, ONE, 0xbf80_0000, 0x7f7f_ffff,
            0xff7f_ffff, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345,
            0xffc5_4321, 0x7f81_2345, 0xff81_2345,
        ]),
    ]
}

fn fraction() -> impl Strategy<Value = u32> {
    prop_oneof![
        3 => (0_u32..=16).prop_map(|n| ((n as f32) * 0.0625).to_bits()),
        2 => any::<u32>().prop_map(|n| 0x3f00_0000 | (n & 0x007f_ffff)),
        1 => proptest::sample::select(vec![0, 0x8000_0000, ONE]),
    ]
}

fn phase() -> impl Strategy<Value = u32> {
    prop_oneof![
        3 => (0_u32..=16).prop_map(|n| ((n as f32) * 0.25).to_bits()),
        2 => any::<u32>().prop_map(|n| 0x3f00_0000 | (n & 0x007f_ffff)),
        2 => any::<u32>().prop_map(|n| 0x3f80_0000 | (n & 0x007f_ffff)),
        2 => any::<u32>().prop_map(|n| 0x4000_0000 | (n & 0x007f_ffff)),
    ]
}

#[test]
#[ignore = "requires the 32-bit animesh-pose-pivot.exe and GOG DLLs"]
fn root_pivot_generated_matches_original() {
    let strategy = || {
        (
            (any::<u32>(), fraction(), fraction()),
            uniform4(phase()),
            prop_oneof![2 => any::<u32>(), 2 => proptest::sample::select(vec![0, 1, 0x80, 0x100])],
            uniform3(word_strategy()),
            uniform2(uniform3(word_strategy())),
            uniform2(uniform4(any::<i16>())),
            (any::<u32>(), any::<u32>(), any::<u16>(), any::<bool>()),
        )
    };
    for seed in [property::seed(0x5df0), property::seed(0x5df1)] {
        property::compare(
            "AniMesh.dll RVA 0x5df0",
            seed,
            1024,
            strategy(),
            |(
                (selector, alpha, weight),
                endpoints,
                enabled,
                scale,
                positions,
                rotations,
                (cell, csr, status, occupied),
            )| {
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.tags = 0x3fff;
                    stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
                }
                stack.status = (if occupied { 0x3800 } else { 0 }) | (status & 0x473f);
                let keys = std::array::from_fn(|i| NodeSampleKey {
                    position: positions[i],
                    frame: if i == 0 { 0 } else { FOUR },
                    rotation: rotations[i],
                });
                packet(
                    selector,
                    alpha,
                    weight,
                    enabled,
                    scale,
                    keys,
                    cell,
                    0x1f80 | (csr & 0x803f),
                    stack,
                    endpoints,
                )
            },
            original,
            run,
        );
    }
}

const FIXED_RESPONSES: [&str; 8] = [
    // first-terminal
    concat!(
        "0000008078568d3f0121434078563412a01f0000000100387f002040ffff0000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000024181fa3f0000000000a58281f4bf0000000000004180fa3f00000000",
        "00004180fabf00000000000121c30040",
    ),
    // second-interpolated
    concat!(
        "c19e5240769619c0c9899e3f00d0883fa01f0000000100387f002000ffff0000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000ca76bef8bf0000000000280dfffebf0000000000b2e4bff83f00000000",
        "007657b2f83f0000000000c9899eff3f",
    ),
    // both-interpolated
    concat!(
        "e94a38407e1cfbbfd080bb3f0080c840a01f0000000100387f002000ffff0000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000dc71adf7bf000000000041d8f7febf0000000000d080bbff3f00000000",
        "00e94ab800400000000000d080bbff3f",
    ),
    // both-interpolated-selector
    concat!(
        "e94a38407e1cfbbfd080bb3f0080c840a01f0000000100387f002000ffff0000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000dc71adf7bf000000000041d8f7febf0000000000d080bbff3f00000000",
        "00e94ab800400000000000d080bbff3f",
    ),
    // scaled
    concat!(
        "e94ab8407e1c7b3f9ca08c3f0080c840a01f0000000100387f002000ffff0000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000dc71adf7bf000000000041d8f7febf0000000000d080bbff3f00000000",
        "00e94ab8004000000000009ca08cff3f",
    ),
    // scale-byte-clear
    concat!(
        "e94a38407e1cfbbfd080bb3f0080c840a01f0000000100387f002000ffff0000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000dc71adf7bf000000000041d8f7febf0000000000d080bbff3f00000000",
        "00e94ab800400000000000d080bbff3f",
    ),
    // scale-special-occupied
    concat!(
        "00000080020000804523c17f0080c840a09f0000000100387f003338ff3f0000",
        "0000000000000080ff3f00000000000000000000000000000000000000000000",
        "000000dc71adf7bf000000000041d8f7febf0000000000d080bbff3f00000000",
        "00e94ab8004000000000004523c1ff7f",
    ),
    // end-fraction
    concat!(
        "017f284123121040cc13ea3d00d83f41a01f0000000100387f002000ffff0000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000a28487fabf0000000000c556a9febf0000000000330d9cfc3f00000000",
        "00017fa801400000000000cc13eafb3f",
    ),
];
