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

fn read32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn read16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn write32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let (input, out) = bytes.split_at_mut(REQUEST);
    let mut stack = X87Stack {
        status: read16(input, 20),
        tags: read16(input, 22),
        st: [[0; 10]; 8],
    };
    stack
        .st
        .as_flattened_mut()
        .copy_from_slice(&input[24..MESH]);
    assert_eq!(read32(input, MESH + 0x1a8), 0);
    let mut pose = PoseInterpolation {
        phase_words: std::array::from_fn(|a| {
            std::array::from_fn(|b| read32(input, MESH + 0x1e4 + (2 * a + b) * 4))
        }),
        alpha: read32(input, MESH + 0x1f4),
        weight: read32(input, MESH + 0x1f8),
        dirty: input[MESH + 0x1fc],
    };
    let mut phases: Vec<_> = (0..COUNT)
        .map(|i| {
            let row = NODES + i * ROW;
            NodePosePhase {
                phase_words: std::array::from_fn(|a| {
                    std::array::from_fn(|b| read32(input, row + 0x100 + (2 * a + b) * 4))
                }),
                alpha: read32(input, row + 0x114),
                weight: read32(input, row + 0x118),
                metric_128: read32(input, row + 0x128),
            }
        })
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
    let endpoints =
        std::array::from_fn(|a| std::array::from_fn(|b| read32(input, 4 + (2 * a + b) * 4)));
    let eax = set_node_endpoints_56c0(
        &mut pose,
        &mut caches,
        &mut phases,
        &mut stack,
        read32(input, 0),
        endpoints,
    )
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
            write32(packet, row + 0x100 + j * 4, value);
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
    let exe = std::env::var_os("FPARKAN_ANIMESH_NODE_ENDPOINTS_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/animesh_node_endpoints.exe")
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
    index: u32,
    old: [u32; 4],
    new: [u32; 4],
    salt: u32,
    live: bool,
    status: u16,
}

fn encode(c: Case) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    write32(&mut packet, 0, c.index);
    for (j, value) in c.new.into_iter().enumerate() {
        write32(&mut packet, 4 + j * 4, value);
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
    for (j, value) in c.old.into_iter().enumerate() {
        write32(&mut packet, row + 0x100 + j * 4, value);
    }
    packet
}

fn word() -> impl Strategy<Value = u32> {
    const SPECIAL: [u32; 17] = [
        0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x00800000, 0x3f000000, 0x3f800000, 0xbf800000,
        0x41400000, 0x41600000, 0x7f800000, 0xff800000, 0x7fc12345, 0xffc54321, 0x7f812345,
        0xff854321,
    ];
    prop_oneof![3 => any::<u32>(), 5 => proptest::sample::select(SPECIAL.to_vec())]
}

fn case() -> impl Strategy<Value = Case> {
    let index =
        prop_oneof![5 => 0_u32..COUNT as u32, 2 => Just(24), 2 => Just(216), 1 => Just(223)];
    let words = (word(), word(), word(), word()).prop_map(|(a, b, c, d)| [a, b, c, d]);
    let transitions = words.prop_flat_map(|old| {
        let changed = (0_usize..4, word()).prop_map(move |(slot, value)| {
            let mut new = old;
            new[slot] = value;
            (old, new)
        });
        prop_oneof![
            3 => Just((old, old)),
            5 => changed,
            2 => (word(), word(), word(), word()).prop_map(move |(a,b,c,d)| (old, [a,b,c,d])),
        ]
    });
    (
        index,
        transitions,
        any::<u32>(),
        any::<bool>(),
        any::<u16>(),
    )
        .prop_map(|(index, (old, new), salt, live, status)| Case {
            index,
            old,
            new,
            salt,
            live,
            status,
        })
}

#[test]
#[ignore = "requires the x86 node endpoints oracle and GOG AniMesh.dll"]
fn matches_original_properties() {
    property::compare(
        "AniMesh.dll RVA 0x56c0",
        property::seed(0x56c0),
        128,
        case(),
        encode,
        original,
        run,
    );
}

#[test]
#[ignore = "requires the x86 node endpoints oracle and GOG AniMesh.dll"]
fn turret_input_matches_original() {
    let inputs = vec![encode(Case {
        index: 24,
        old: [0x3f800000, 0x40000000, 0x40400000, 0x40800000],
        new: [0xbf800000, 0xbf800000, 0x41400000, 0x41600000],
        salt: 1,
        live: true,
        status: 0,
    })];
    let (_, packet) = original(&inputs).remove(0);
    let mut actual = inputs[0].clone();
    assert_eq!(run(&mut actual), 0);
    assert_eq!(actual[..REQUEST], inputs[0][..REQUEST]);
    assert_eq!(actual[REQUEST..], packet[REQUEST..]);
}
