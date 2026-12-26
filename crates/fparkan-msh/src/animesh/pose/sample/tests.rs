use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::Path, process::Command};

const REQUEST: usize = 392;
const RESPONSE: usize = REQUEST + 8;
const AUTHORS: usize = 132;
const MAP: usize = 246;
const KEYS: usize = 296;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn half(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn put_word(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let (input, out) = packet.split_at_mut(REQUEST);
    let authors: [_; 3] = std::array::from_fn(|i| NodeSampleAuthor {
        map_start: half(input, AUTHORS + 38 * i + 4),
        last_key: half(input, AUTHORS + 38 * i + 6),
    });
    let map: [_; 24] = std::array::from_fn(|i| half(input, MAP + 2 * i));
    let keys: [_; 4] = std::array::from_fn(|i| {
        let at = KEYS + 24 * i;
        NodeSampleKey {
            position: std::array::from_fn(|j| word(input, at + 4 * j)),
            frame: word(input, at + 12),
            rotation: std::array::from_fn(|j| half(input, at + 16 + 2 * j) as i16),
        }
    });
    let source = NodeSampleSource {
        authors: &authors,
        frame_map: &map,
        keys: &keys,
        frame_count: word(input, 8),
    };
    let mut stack = X87Stack {
        status: half(input, 20),
        tags: half(input, 22),
        st: [[0; 10]; 8],
    };
    stack.st.as_flattened_mut().copy_from_slice(&input[24..104]);
    let mut q = std::array::from_fn(|i| word(input, 104 + i * 4));
    let mut p = std::array::from_fn(|i| word(input, 120 + i * 4));
    let mut cell = word(input, 12);
    let mut csr = word(input, 16);
    let eax = sample_node_12880(
        source,
        word(input, 0),
        word(input, 4),
        &mut q,
        &mut p,
        0x3800_0100,
        &mut stack,
        &mut cell,
        &mut csr,
    )
    .unwrap();
    let (kind, value) = match eax {
        NodeSampleEax::Quaternion => (0, 0),
        NodeSampleEax::Position => (1, 0),
        NodeSampleEax::PositionZ(z) => (2, z),
    };
    put_word(out, 0, kind);
    put_word(out, 4, value);
    let output = &mut out[8..];
    output.copy_from_slice(input);
    put_word(output, 12, cell);
    put_word(output, 16, csr);
    output[20..22].copy_from_slice(&stack.status.to_le_bytes());
    output[22..24].copy_from_slice(&stack.tags.to_le_bytes());
    output[24..104].copy_from_slice(stack.st.as_flattened());
    for (i, value) in q.into_iter().chain(p).enumerate() {
        put_word(output, 104 + i * 4, value);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_KEY_SAMPLE_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/animesh_key_sample.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("AniMesh.dll"))
        .arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[derive(Clone, Debug)]
struct Case {
    node: u32,
    time: u32,
    count: u32,
    start: u16,
    last: u16,
    map: [u16; 8],
    frames: [u32; 4],
    positions: [[u32; 3]; 4],
    rotations: [[i16; 4]; 4],
    live: bool,
    status: u16,
    csr: u32,
    cell: u32,
}

fn encode(c: Case) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in [c.node, c.time, c.count, c.cell, c.csr]
        .into_iter()
        .enumerate()
    {
        put_word(&mut bytes, 4 * i, value);
    }
    let status = (if c.live { 0x3800 } else { 0 }) | (c.status & 0x473f);
    bytes[20..22].copy_from_slice(&status.to_le_bytes());
    bytes[22..24].copy_from_slice(&(if c.live { 0x3fff_u16 } else { 0xffff }).to_le_bytes());
    if c.live {
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3f812345);
        bytes[24..34].copy_from_slice(&stack.st[0]);
    }
    for i in 0..7 {
        put_word(&mut bytes, 104 + i * 4, 0xa5531000 + i as u32);
    }
    for i in 0..3 {
        let at = AUTHORS + 38 * i;
        bytes[at + 4..at + 6].copy_from_slice(&c.start.to_le_bytes());
        bytes[at + 6..at + 8].copy_from_slice(&c.last.to_le_bytes());
    }
    for i in 0..24 {
        bytes[MAP + 2 * i..MAP + 2 * i + 2].copy_from_slice(&c.map[i % 8].to_le_bytes());
    }
    for i in 0..4 {
        let at = KEYS + 24 * i;
        for j in 0..3 {
            put_word(&mut bytes, at + 4 * j, c.positions[i][j]);
        }
        put_word(&mut bytes, at + 12, c.frames[i]);
        for j in 0..4 {
            bytes[at + 16 + 2 * j..at + 18 + 2 * j]
                .copy_from_slice(&c.rotations[i][j].to_le_bytes());
        }
    }
    bytes
}

fn word_strategy() -> impl Strategy<Value = u32> {
    const SPECIAL: [u32; 16] = [
        0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x00800000, 0x3e800000, 0x3f000000, 0x3f800000,
        0xbf800000, 0x7f800000, 0xff800000, 0x7fc12345, 0xffc54321, 0x7f812345, 0xff854321,
    ];
    prop_oneof![2 => any::<u32>(), 4 => proptest::sample::select(SPECIAL.to_vec())]
}

fn case() -> impl Strategy<Value = Case> {
    let time = prop_oneof![
        4 => (0_u32..=16).prop_map(|i| (i as f32 * 0.25).to_bits()),
        2 => word_strategy(),
        2 => (0_u32..=8).prop_map(|i| (i as f32 * 0.5).to_bits()),
    ];
    let frames = prop_oneof![
        4 => Just([0, 0x3f800000, 0x40000000, 0x40400000]),
        2 => proptest::array::uniform4(word_strategy()),
        1 => word_strategy().prop_map(|v| [v; 4]),
    ];
    let route = (0_u32..=8, 0_u16..=16, 0_u16..=3, any::<bool>()).prop_flat_map(
        |(count, start, last, absent)| {
            (
                Just(count),
                Just(if absent { u16::MAX } else { start }),
                Just(last),
                proptest::array::uniform8(0_u16..4),
            )
        },
    );
    (
        0_u32..3,
        time,
        route,
        frames,
        proptest::array::uniform4(proptest::array::uniform3(word_strategy())),
        proptest::array::uniform4(proptest::array::uniform4(any::<i16>())),
        any::<bool>(),
        any::<u16>(),
        any::<u32>(),
        any::<u32>(),
    )
        .prop_map(
            |(
                node,
                time,
                (count, start, last, map),
                frames,
                positions,
                rotations,
                live,
                status,
                csr,
                cell,
            )| Case {
                node,
                time,
                count,
                start,
                last,
                map,
                frames,
                positions,
                rotations,
                live,
                status,
                csr: 0x1f80 | (csr & 0x803f),
                cell,
            },
        )
}

fn real(significand: u64, exponent: u16) -> [u8; 10] {
    let mut bytes = [0; 10];
    bytes[..8].copy_from_slice(&significand.to_le_bytes());
    bytes[8..].copy_from_slice(&exponent.to_le_bytes());
    bytes
}

// Captured with AniMesh+0x12880 and Ngi32+0x15d80. The first case
// preserves the NaN-time regression found by seed 75904, case 14.
#[test]
fn native_key_samples_preserve_results_and_x87_registers() {
    let authors = [NodeSampleAuthor {
        map_start: 0,
        last_key: 1,
    }];
    let keys = [
        NodeSampleKey {
            position: [0x7f812345, 0x3f800000, 0x1fc7852f],
            frame: 0,
            rotation: [-5119, 24503, 27809, -15482],
        },
        NodeSampleKey {
            position: [0x40400000, 0x40800000, 0x40a00000],
            frame: 0x3f800000,
            rotation: [0, -32768, 0, 1],
        },
    ];
    let source = NodeSampleSource {
        authors: &authors,
        frame_map: &[0],
        keys: &keys,
        frame_count: 1,
    };
    let mut stack = X87Stack::EMPTY;
    stack.status = 0x012d;
    let mut q = [0; 4];
    let mut p = [0; 3];
    let mut cell = 0x001c35e2;
    let mut csr = 0x9f85;
    let eax = sample_node_12880(
        source, 0, 0x7fc12345, &mut q, &mut p, 0x38000100, &mut stack, &mut cell, &mut csr,
    )
    .unwrap();
    assert_eq!(eax, NodeSampleEax::PositionZ(0x1fc7852f));
    assert_eq!(q, [0xbe1ff940, 0x3f3f6f7f, 0x3f5943b3, 0xbef1e9e4]);
    assert_eq!(p, keys[0].position);
    let mut expected = X87Stack::EMPTY;
    expected.status = 0x452d;
    expected.st[7] = real(0x9ff9400000000000, 0xbffc);
    assert_eq!(stack, expected);
    assert_eq!((cell, csr), (0x001c35e2, 0x9f85));

    let keys = [
        NodeSampleKey {
            position: [0x80000000, 0x3f800000, 0x40000000],
            frame: 0,
            rotation: [32767, 513, -517, 0],
        },
        keys[1],
    ];
    let source = NodeSampleSource {
        keys: &keys,
        ..source
    };
    let mut stack = X87Stack::EMPTY;
    let mut cell = 0x12345678;
    let mut csr = 0x1f80;
    let eax = sample_node_12880(
        source, 0, 0x3f400000, &mut q, &mut p, 0x38000100, &mut stack, &mut cell, &mut csr,
    )
    .unwrap();
    assert_eq!(eax, NodeSampleEax::Quaternion);
    assert_eq!(q, [0x3ec21a90, 0x3f6cee39, 0xbbc4015a, 0xb7eb693f]);
    assert_eq!(p, [0x40100000, 0x40500000, 0x40880000]);
    let mut expected = X87Stack::EMPTY;
    expected.status = 0x0020;
    expected.st[5] = real(0xfbfdf00000000000, 0x3ffe);
    expected.st[6] = real(0xeb67680000000000, 0xbffe);
    expected.st[7] = real(0xc21a900000000000, 0x3ffd);
    assert_eq!(stack, expected);
    assert_eq!((cell, csr), (0x3f800800, 0x1fa0));
}

#[test]
#[ignore = "requires the x86 key sample oracle and GOG DLLs"]
fn matches_original_properties() {
    property::compare(
        "AniMesh.dll RVA 0x12880",
        property::seed(0x12880),
        512,
        case(),
        encode,
        original,
        run,
    );
}
