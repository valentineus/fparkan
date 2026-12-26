use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::Path;
use std::process::Command;

const REQUEST: usize = 0x10c68;
const RESPONSE: usize = REQUEST + 4;
const MESH: usize = 0x68;
const NODES: usize = 0x268;
const ROW: usize = 0x130;
const COUNT: usize = 224;

fn read32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn write32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn read_phase(bytes: &[u8], row: usize) -> NodePosePhase {
    NodePosePhase {
        phase_words: std::array::from_fn(|a| {
            std::array::from_fn(|b| read32(bytes, row + 0x100 + (2 * a + b) * 4))
        }),
        alpha: read32(bytes, row + 0x114),
        weight: read32(bytes, row + 0x118),
        metric_128: read32(bytes, row + 0x128),
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let (input, out) = bytes.split_at_mut(REQUEST);
    let mut stack = X87Stack {
        status: u16::from_le_bytes(input[20..22].try_into().unwrap()),
        tags: u16::from_le_bytes(input[22..24].try_into().unwrap()),
        st: [[0; 10]; 8],
    };
    stack
        .st
        .as_flattened_mut()
        .copy_from_slice(&input[24..MESH]);
    assert_eq!(read32(input, MESH + 0x1a8), 0);
    let mut pose = PoseInterpolation {
        phase_words: [[0; 2]; 2],
        alpha: 0,
        weight: 0,
        dirty: input[MESH + 0x1fc],
    };
    let mut phases: Vec<_> = (0..COUNT)
        .map(|i| read_phase(input, NODES + i * ROW))
        .collect();
    let mut caches: Vec<_> = (0..COUNT)
        .map(|i| {
            let row = NODES + i * ROW;
            PoseNodeCache {
                flags: input[row + 0x14],
                valid: input[row + 0x110],
            }
        })
        .collect();
    let index = read32(input, 4);
    let alpha = read32(input, 8);
    let eax = match read32(input, 0) {
        0 => set_node_sample_5630(
            &mut pose,
            &mut caches,
            &mut phases,
            &mut stack,
            index,
            alpha,
            read32(input, 12),
        ),
        1 => set_node_metric_56a0(&mut phases, &mut stack, index, alpha, read32(input, 16)),
        op => panic!("unknown node operation {op}"),
    }
    .unwrap();

    write32(out, 0, eax);
    let packet = &mut out[4..];
    packet.copy_from_slice(input);
    packet[20..22].copy_from_slice(&stack.status.to_le_bytes());
    packet[22..24].copy_from_slice(&stack.tags.to_le_bytes());
    packet[24..MESH].copy_from_slice(stack.st.as_flattened());
    packet[MESH + 0x1fc] = pose.dirty;
    for (i, (phase, cache)) in phases.into_iter().zip(caches).enumerate() {
        let row = NODES + i * ROW;
        for (j, value) in phase.phase_words.into_iter().flatten().enumerate() {
            write32(packet, row + 0x100 + 4 * j, value);
        }
        write32(packet, row + 0x114, phase.alpha);
        write32(packet, row + 0x118, phase.weight);
        write32(packet, row + 0x128, phase.metric_128);
        packet[row + 0x14] = cache.flags;
        packet[row + 0x110] = cache.valid;
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_NODE_PHASE_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/animesh_node_phase.exe")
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
    metric: bool,
    index: u32,
    pairs: [[u32; 2]; 2],
    old: u32,
    alpha: u32,
    weight: u32,
    base: u32,
    flags: u8,
    salt: u32,
    live: bool,
    status: u16,
}

fn encode(c: Case) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    for (i, value) in [u32::from(c.metric), c.index, c.alpha, c.weight, c.base]
        .into_iter()
        .enumerate()
    {
        write32(&mut packet, i * 4, value);
    }
    let status = (if c.live { 0x3800 } else { 0 }) | (c.status & 0x473f);
    packet[20..22].copy_from_slice(&status.to_le_bytes());
    packet[22..24].copy_from_slice(&(if c.live { 0x3fff_u16 } else { 0xffff }).to_le_bytes());
    let mut salt = c.salt | 1;
    let mut next = || {
        salt ^= salt << 13;
        salt ^= salt >> 17;
        salt ^= salt << 5;
        salt
    };
    for reg in packet[24..MESH].chunks_exact_mut(10) {
        let n = next();
        reg.copy_from_slice(&real(
            0x8000000000000000 | (u64::from(n & 0x007fffff) << 40),
            0x3ffe | ((n >> 16) as u16 & 0x8000),
        ));
    }
    for byte in &mut packet[MESH..REQUEST] {
        *byte = next() as u8;
    }
    write32(&mut packet, MESH + 0x1a8, 0);
    let row = NODES + c.index as usize * ROW;
    for (j, value) in c.pairs.into_iter().flatten().enumerate() {
        write32(&mut packet, row + 0x100 + j * 4, value);
    }
    write32(&mut packet, row + 0x114, c.old);
    packet[row + 0x14] = c.flags;
    packet
}

fn word() -> impl Strategy<Value = u32> {
    const SPECIAL: [u32; 19] = [
        0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x00800000, 0x3e800000, 0x3e800001, 0x3f000000,
        0x3f400000, 0x3f800000, 0xbf800000, 0x7f800000, 0xff800000, 0x7fc12345, 0xffc54321,
        0x7f812345, 0xff854321, 0x3f7fffff,
    ];
    prop_oneof![3 => any::<u32>(), 5 => proptest::sample::select(SPECIAL.to_vec())]
}

fn pair() -> impl Strategy<Value = [u32; 2]> {
    prop_oneof![
        4 => word().prop_map(|v| [v, v]),
        3 => (word(), -3_i32..=3).prop_map(|(v, delta)| [v, v.wrapping_add(delta as u32)]),
        3 => (word(), word()).prop_map(|(a, b)| [a, b]),
        1 => Just([0, 0x80000000]),
    ]
}

fn case() -> impl Strategy<Value = Case> {
    let index = prop_oneof![5 => 0_u32..COUNT as u32, 2 => Just(0), 2 => Just(216), 1 => Just(223)];
    let values = (word(), word()).prop_flat_map(|(old, alpha)| {
        prop_oneof![
            3 => Just((old, old)),
            3 => Just((old, alpha)),
            3 => (-3_i32..=3).prop_map(move |d| (old, old.wrapping_add(d as u32))),
            1 => Just((old, 0x7fc12345)),
        ]
    });
    let pairs = prop_oneof![
        4 => (pair(), pair()),
        3 => (word(), pair()).prop_map(|(a, p)| ([a, a], p)),
        3 => (word(), word()).prop_map(|(a, b)| ([a, a], [b, b])),
    ];
    (
        any::<bool>(),
        index,
        values,
        pairs,
        word(),
        any::<u32>(),
        any::<u8>(),
        any::<u32>(),
        any::<bool>(),
        any::<u16>(),
    )
        .prop_map(
            |(metric, index, (old, alpha), (a, b), weight, base, flags, salt, live, status)| Case {
                metric,
                index,
                pairs: [a, b],
                old,
                alpha,
                weight,
                base,
                flags,
                salt,
                live,
                status,
            },
        )
}

#[test]
#[ignore = "requires the x86 node phase oracle and GOG AniMesh.dll"]
fn matches_original_properties() {
    property::compare(
        "AniMesh.dll RVA 0x5630/0x56a0",
        property::seed(0x5630_56a0),
        128,
        case(),
        encode,
        original,
        run,
    );
}
