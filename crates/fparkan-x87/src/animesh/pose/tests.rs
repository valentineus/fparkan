use super::*;
use crate::Real;

const NORMAL: [[u32; 2]; 2] = [[0x3e80_0000, 0x3f00_0000], [0x3f40_0000, 0x3f80_0000]];
const EQUAL: [[u32; 2]; 2] = [[0x3e80_0000, 0x3e80_0000], [0x3f00_0000, 0x3f00_0000]];
const FIRST_DIFF: [[u32; 2]; 2] = [[0x3e80_0000, 0x3f00_0000], [0x3f00_0000, 0x3f00_0000]];
const SECOND_DIFF: [[u32; 2]; 2] = [[0x3e80_0000, 0x3e80_0000], [0x3f00_0000, 0x3f40_0000]];
const MIXED: [PoseNodeCache; 4] = [
    PoseNodeCache {
        flags: 0,
        valid: 0xa1,
    },
    PoseNodeCache {
        flags: 4,
        valid: 0xb2,
    },
    PoseNodeCache {
        flags: 8,
        valid: 0xc3,
    },
    PoseNodeCache {
        flags: 12,
        valid: 0xd4,
    },
];

fn real(significand: u64, exponent: u16) -> Real {
    let mut value = [0; 10];
    value[..8].copy_from_slice(&significand.to_le_bytes());
    value[8..].copy_from_slice(&exponent.to_le_bytes());
    value
}

fn initial_stack() -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f81_2345);
    assert_eq!((stack.status, stack.tags), (0x3800, 0x3fff));
    stack
}

// FNSAVE snapshots from the independent GOG fixture have one live register,
// six zeroed empty registers, and the last compared operand in the final slot.
fn assert_fpu(stack: X87Stack, status: u16, significand: u64, exponent: u16) {
    let mut expected = X87Stack::EMPTY;
    expected.status = status;
    expected.tags = 0x3fff;
    expected.st[0] = real(0x8123_4500_0000_0000, 0x3fff);
    expected.st[7] = real(significand, exponent);
    assert_eq!(stack, expected);
}

fn pose(phases: [[u32; 2]; 2], alpha: u32) -> PoseInterpolation {
    PoseInterpolation {
        phase_words: phases,
        alpha,
        weight: 0x3eaa_aaab,
        dirty: 0x53,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    None,
    Store,
    Invalidate,
}

#[test]
fn sample_matches_native_words_and_full_x87() {
    const QUARTER: u64 = 0x8000_0000_0000_0000;
    struct Case {
        phases: [[u32; 2]; 2],
        old: u32,
        next: u32,
        weight: u32,
        change: Change,
        status: u16,
        sig: u64,
        exponent: u16,
        plain: bool,
        empty: bool,
    }
    let cases = [
        Case {
            phases: FIRST_DIFF,
            old: 0x3e80_0000,
            next: 0x3e80_0000,
            weight: 0x3f60_0000,
            change: Change::None,
            status: 0x7800,
            sig: QUARTER,
            exponent: 0x3ffd,
            plain: false,
            empty: false,
        },
        Case {
            phases: FIRST_DIFF,
            old: 0,
            next: 0x8000_0000,
            weight: 0x3f60_0000,
            change: Change::None,
            status: 0x7800,
            sig: 0,
            exponent: 0,
            plain: false,
            empty: false,
        },
        Case {
            phases: FIRST_DIFF,
            old: 0x8000_0000,
            next: 0,
            weight: 0x3f60_0000,
            change: Change::None,
            status: 0x7800,
            sig: 0,
            exponent: 0x8000,
            plain: false,
            empty: false,
        },
        Case {
            phases: FIRST_DIFF,
            old: 0x3e80_0000,
            next: 0x7fc1_2345,
            weight: 0x3f60_0000,
            change: Change::None,
            status: 0x7d01,
            sig: QUARTER,
            exponent: 0x3ffd,
            plain: false,
            empty: false,
        },
        Case {
            phases: FIRST_DIFF,
            old: 0x3e80_0000,
            next: 0x7f81_2345,
            weight: 0x3f60_0000,
            change: Change::None,
            status: 0x7d01,
            sig: QUARTER,
            exponent: 0x3ffd,
            plain: false,
            empty: false,
        },
        Case {
            phases: FIRST_DIFF,
            old: 0x7fc5_4321,
            next: 0x3e80_0000,
            weight: 0x3f60_0000,
            change: Change::None,
            status: 0x7d01,
            sig: 0xc543_2100_0000_0000,
            exponent: 0x7fff,
            plain: false,
            empty: false,
        },
        Case {
            phases: FIRST_DIFF,
            old: 0x7f85_4321,
            next: 0x3e80_0000,
            weight: 0x3f60_0000,
            change: Change::None,
            status: 0x7d01,
            sig: 0xc543_2100_0000_0000,
            exponent: 0x7fff,
            plain: false,
            empty: false,
        },
        Case {
            phases: EQUAL,
            old: 0x3e80_0000,
            next: 0x3e80_0001,
            weight: 0x3f60_0000,
            change: Change::Store,
            status: 0x7800,
            sig: QUARTER,
            exponent: 0x3ffe,
            plain: false,
            empty: false,
        },
        Case {
            phases: EQUAL,
            old: 0,
            next: 1,
            weight: 0x3f60_0000,
            change: Change::Store,
            status: 0x7802,
            sig: QUARTER,
            exponent: 0x3ffe,
            plain: false,
            empty: false,
        },
        Case {
            phases: EQUAL,
            old: 0,
            next: 0x8000_0001,
            weight: 0x3f60_0000,
            change: Change::Store,
            status: 0x7802,
            sig: QUARTER,
            exponent: 0x3ffe,
            plain: false,
            empty: false,
        },
        Case {
            phases: FIRST_DIFF,
            old: 0x3f80_0000,
            next: 0,
            weight: 0,
            change: Change::Invalidate,
            status: 0x3900,
            sig: QUARTER,
            exponent: 0x3ffd,
            plain: false,
            empty: false,
        },
        Case {
            phases: SECOND_DIFF,
            old: 0,
            next: 0x3f80_0000,
            weight: 0x3f80_0000,
            change: Change::Invalidate,
            status: 0x3900,
            sig: QUARTER,
            exponent: 0x3ffe,
            plain: true,
            empty: false,
        },
        Case {
            phases: EQUAL,
            old: 0,
            next: 0x3f00_0000,
            weight: 0x3f80_0000,
            change: Change::Store,
            status: 0x7800,
            sig: QUARTER,
            exponent: 0x3ffe,
            plain: false,
            empty: false,
        },
        Case {
            phases: [[0x7fc1_2345, 0x3e80_0000], [0x3f00_0000, 0x3f40_0000]],
            old: 0,
            next: 0x3f00_0000,
            weight: 0x3f80_0000,
            change: Change::Invalidate,
            status: 0x3901,
            sig: QUARTER,
            exponent: 0x3ffe,
            plain: false,
            empty: false,
        },
        Case {
            phases: [[0x3e80_0000, 0x3f00_0000], [0x7f81_2345, 0x3f40_0000]],
            old: 0,
            next: 0x3f00_0000,
            weight: 0x3f80_0000,
            change: Change::Invalidate,
            status: 0x3900,
            sig: QUARTER,
            exponent: 0x3ffd,
            plain: false,
            empty: false,
        },
        Case {
            phases: FIRST_DIFF,
            old: 0,
            next: 0x3f00_0000,
            weight: 0x3f80_0000,
            change: Change::Invalidate,
            status: 0x3900,
            sig: QUARTER,
            exponent: 0x3ffd,
            plain: false,
            empty: true,
        },
    ];
    for (i, c) in cases.into_iter().enumerate() {
        let mut p = pose(c.phases, c.old);
        let mut nodes = MIXED;
        if c.plain {
            for n in &mut nodes {
                n.flags &= !0x0c;
            }
        }
        let mut expected = p;
        let mut expected_nodes = nodes;
        if c.change != Change::None {
            expected.alpha = c.next;
            expected.weight = c.weight;
        }
        if c.change == Change::Invalidate {
            expected.dirty = 1;
            if !c.empty {
                for n in &mut expected_nodes {
                    if n.flags & 12 == 0 {
                        n.valid = 0;
                    }
                }
            }
        }
        let mut stack = initial_stack();
        let len = if c.empty { 0 } else { nodes.len() };
        set_pose_sample_5890(&mut p, &mut nodes[..len], &mut stack, c.next, c.weight);
        assert_eq!((p, nodes), (expected, expected_nodes), "case {i}");
        assert_fpu(stack, c.status, c.sig, c.exponent);
    }
}

#[test]
fn endpoints_match_native_words_and_short_circuit() {
    const QUARTER: u64 = 0x8000_0000_0000_0000;
    let mut cases = Vec::new();
    for i in 0..4 {
        let mut next = NORMAL;
        next[i / 2][i % 2] ^= 0x0080_0000;
        let (status, sig, exponent) = match i {
            0 => (0x3800, QUARTER, 0x3ffd),
            1 => (0x3900, QUARTER, 0x3ffe),
            2 => (0x3900, 0xc000_0000_0000_0000, 0x3ffe),
            _ => (0x3800, QUARTER, 0x3fff),
        };
        cases.push((NORMAL, next, true, status, sig, exponent));
    }
    let unordered = [[0x7fc1_2345, 0x7f81_2345], [0x7fc5_4321, 0x7f85_4321]];
    let zeros = [[0, 0x8000_0000], [0, 0x8000_0000]];
    let opposite = [[0x8000_0000, 0], [0x8000_0000, 0]];
    cases.extend([
        (NORMAL, NORMAL, false, 0x7800, QUARTER, 0x3fff),
        (NORMAL, unordered, false, 0x7d01, QUARTER, 0x3fff),
        (
            unordered,
            NORMAL,
            false,
            0x7d01,
            0xc543_2100_0000_0000,
            0x7fff,
        ),
        (
            NORMAL,
            [[0x3f00_0000, 0x7f81_2345], [0x7fc1_2345, 0x3f80_0000]],
            true,
            0x3900,
            QUARTER,
            0x3ffd,
        ),
        (zeros, opposite, false, 0x7800, 0, 0x8000),
    ]);
    for (old, next, changed, status, sig, exponent) in cases {
        let mut p = pose(old, 0x3e80_0000);
        let mut nodes = MIXED;
        let mut expected = p;
        let mut expected_nodes = nodes;
        if changed {
            expected.phase_words = next;
            expected.dirty = 1;
            expected_nodes[0].valid = 0;
        }
        let mut stack = initial_stack();
        set_pose_endpoints_58f0(&mut p, &mut nodes, &mut stack, next);
        assert_eq!((p, nodes), (expected, expected_nodes));
        assert_fpu(stack, status, sig, exponent);
    }
}

#[test]
fn linked_setters_and_invalidation_match_native() {
    let mut p = pose(NORMAL, 0x3e80_0000);
    let mut nodes = MIXED;
    let mut stack = initial_stack();
    set_pose_endpoints_58f0(&mut p, &mut nodes, &mut stack, EQUAL);
    assert_eq!(
        p,
        PoseInterpolation {
            phase_words: EQUAL,
            dirty: 1,
            ..pose(NORMAL, 0x3e80_0000)
        }
    );
    assert_eq!(nodes[0].valid, 0);
    assert_fpu(stack, 0x3800, 0x8000_0000_0000_0000, 0x3ffe);
    set_pose_sample_5890(&mut p, &mut nodes, &mut stack, 0x3f00_0000, 0x3f40_0000);
    assert_eq!((p.alpha, p.weight, p.dirty), (0x3f00_0000, 0x3f40_0000, 1));
    assert_eq!(
        nodes,
        [
            PoseNodeCache {
                valid: 0,
                ..MIXED[0]
            },
            MIXED[1],
            MIXED[2],
            MIXED[3]
        ]
    );
    assert_fpu(stack, 0x7800, 0x8000_0000_0000_0000, 0x3ffe);

    let mut plain = MIXED.map(|n| PoseNodeCache {
        flags: n.flags << 2,
        ..n
    });
    let mut mixed = MIXED;
    for index in 0..4 {
        let mut single = MIXED;
        let mut state = pose(NORMAL, 0x3e80_0000);
        invalidate_0a2a0(&mut state, &mut single, Some(index));
        let mut expected = MIXED;
        expected[index].valid = 0;
        assert_eq!(single, expected);
        assert_eq!(state.dirty, 1);
    }
    let mut state = pose(NORMAL, 0x3e80_0000);
    invalidate_0a2a0(&mut state, &mut mixed, None);
    assert_eq!(
        mixed,
        [
            PoseNodeCache {
                valid: 0,
                ..MIXED[0]
            },
            MIXED[1],
            MIXED[2],
            MIXED[3]
        ]
    );
    invalidate_0a2a0(&mut state, &mut plain, None);
    assert!(plain.iter().all(|node| node.valid == 0));
    state.dirty = 0x53;
    invalidate_0a2a0(&mut state, &mut [], None);
    assert_eq!(state.dirty, 1);

    let unchanged = initial_stack();
    let before = unchanged;
    invalidate_0a2a0(&mut state, &mut [], None);
    assert_eq!(unchanged, before);
    assert_fpu(unchanged, 0x3800, 0, 0);
}

mod generated {
    use super::*;
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::path::Path;
    use std::process::Command;

    const REQUEST: usize = 0x738;
    const RESPONSE: usize = 0x728;
    const MESH: usize = 0x68;
    const MESH_SIZE: usize = 0x210;
    const ROW: usize = 0x130;
    const REPLY_MESH: usize = 88;

    fn word() -> impl Strategy<Value = u32> {
        const SPECIAL: [u32; 20] = [
            0,
            0x8000_0000,
            1,
            0x8000_0001,
            0x007f_ffff,
            0x0080_0000,
            0x3e7f_ffff,
            0x3e80_0000,
            0x3e80_0001,
            0x3eff_ffff,
            0x3f00_0000,
            0x3f00_0001,
            0x3f7f_ffff,
            0x3f80_0000,
            0xbf80_0000,
            0x7f80_0000,
            0xff80_0000,
            0x7fc1_2345,
            0xffc5_4321,
            0x7f81_2345,
        ];
        prop_oneof![
            3 => any::<u32>(),
            5 => proptest::sample::select(SPECIAL.to_vec()),
            3 => (any::<u32>(), 0x7b_u32..=0x84).prop_map(|(v, e)| (v & 0x807f_ffff) | (e << 23)),
        ]
    }

    fn pair() -> impl Strategy<Value = (u32, u32)> {
        prop_oneof![
            4 => word().prop_map(|v| (v, v)),
            3 => proptest::sample::select(vec![(0, 0x8000_0000), (0x8000_0000, 0),
                (0x3f00_0000, 0x7fc1_2345), (0x7f81_2345, 0x3f00_0000)]),
            4 => (word(), -8_i32..=8).prop_map(|(v, d)| (v, v.wrapping_add(d as u32))),
            3 => (word(), word()),
        ]
    }

    fn endpoints() -> impl Strategy<Value = [(u32, u32); 4]> {
        prop_oneof![
            4 => proptest::array::uniform4(pair()),
            5 => (proptest::array::uniform4(word()), 0_usize..=4, pair()).prop_map(|(old, first, p)| {
                let mut result = old.map(|v| (v, v));
                if first < 4 { result[first] = p; }
                result
            }),
        ]
    }

    fn flags() -> impl Strategy<Value = u32> {
        prop_oneof![
            3 => any::<u32>(),
            5 => (any::<u32>(), proptest::sample::select(vec![0, 4, 8, 12]))
                .prop_map(|(v, mask)| (v & !12) | mask),
        ]
    }

    fn put32(bytes: &mut [u8], offset: usize, value: u32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn get32(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }
    fn put16(bytes: &mut [u8], offset: usize, value: u16) {
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    fn get16(bytes: &[u8], offset: usize) -> u16 {
        u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
    }

    struct Input {
        op: u32,
        args: [u32; 4],
        phases: [[u32; 2]; 2],
        alpha: u32,
        weight: u32,
        count: u32,
        flags: [u32; 4],
        salt: u32,
        live: bool,
        status: u16,
    }

    fn packet(input: Input) -> Vec<u8> {
        let mut bytes = vec![0; REQUEST + RESPONSE];
        put32(&mut bytes, 0, input.op);
        for (i, arg) in input.args.into_iter().enumerate() {
            put32(&mut bytes, 4 + i * 4, arg);
        }
        let mut salt = input.salt;
        let mut next = || {
            salt ^= salt << 13;
            salt ^= salt >> 17;
            salt ^= salt << 5;
            salt
        };
        let mut st = std::array::from_fn::<_, 8, _>(|_| {
            let n = next();
            real(
                0x8000_0000_0000_0000 | (u64::from(n & 0x007f_ffff) << 40),
                0x3fff | ((n >> 16) as u16 & 0x8000),
            )
        });
        if input.live {
            let n = next();
            st[0] = real(
                0x8000_0000_0000_0000 | (u64::from(n & 0x007f_ffff) << 40),
                0x3ffe | ((n >> 16) as u16 & 0x8000),
            );
        }
        put16(
            &mut bytes,
            20,
            (if input.live { 0x3800 } else { 0 }) | (input.status & 0x473f),
        );
        put16(&mut bytes, 22, if input.live { 0x3fff } else { 0xffff });
        for (i, reg) in st.into_iter().enumerate() {
            bytes[24 + i * 10..34 + i * 10].copy_from_slice(&reg);
        }
        for byte in &mut bytes[MESH..REQUEST] {
            *byte = next() as u8;
        }
        let mesh = &mut bytes[MESH..MESH + MESH_SIZE];
        put32(mesh, 0x1a8, 0);
        put32(mesh, 0x1ac, input.count);
        for (i, value) in input.phases.into_iter().flatten().enumerate() {
            put32(mesh, 0x1e4 + i * 4, value);
        }
        put32(mesh, 0x1f4, input.alpha);
        put32(mesh, 0x1f8, input.weight);
        for (i, flags) in input.flags.into_iter().enumerate() {
            put32(&mut bytes, MESH + MESH_SIZE + i * ROW + 0x14, flags);
        }
        bytes
    }

    fn run(bytes: &mut [u8]) -> u32 {
        assert_eq!(bytes.len(), REQUEST + RESPONSE);
        let (request, response) = bytes.split_at_mut(REQUEST);
        let mut stack = X87Stack {
            status: get16(request, 20),
            tags: get16(request, 22),
            st: [[0; 10]; 8],
        };
        for (reg, chunk) in stack.st.iter_mut().zip(request[24..MESH].chunks_exact(10)) {
            reg.copy_from_slice(chunk);
        }
        let mesh = &request[MESH..MESH + MESH_SIZE];
        let mut pose = PoseInterpolation {
            phase_words: std::array::from_fn(|i| {
                std::array::from_fn(|j| get32(mesh, 0x1e4 + (i * 2 + j) * 4))
            }),
            alpha: get32(mesh, 0x1f4),
            weight: get32(mesh, 0x1f8),
            dirty: mesh[0x1fc],
        };
        assert_eq!(get32(mesh, 0x1a8), 0);
        let count = get32(mesh, 0x1ac) as usize;
        assert!(count <= 4);
        let mut nodes: [PoseNodeCache; 4] = std::array::from_fn(|i| {
            let row = MESH + MESH_SIZE + i * ROW;
            PoseNodeCache {
                flags: get32(request, row + 0x14) as u8,
                valid: request[row + 0x110],
            }
        });
        match get32(request, 0) {
            0 => set_pose_sample_5890(
                &mut pose,
                &mut nodes[..count],
                &mut stack,
                get32(request, 4),
                get32(request, 8),
            ),
            1 => set_pose_endpoints_58f0(
                &mut pose,
                &mut nodes[..count],
                &mut stack,
                std::array::from_fn(|i| {
                    std::array::from_fn(|j| get32(request, 4 + (i * 2 + j) * 4))
                }),
            ),
            op => panic!("unknown pose operation {op}"),
        }
        response.fill(0);
        put16(response, 0, 0x007f);
        put16(response, 2, stack.status);
        put16(response, 4, stack.tags);
        for (chunk, reg) in response[8..REPLY_MESH].chunks_exact_mut(10).zip(stack.st) {
            chunk.copy_from_slice(&reg);
        }
        response[REPLY_MESH..].copy_from_slice(&request[MESH..]);
        let out_mesh = &mut response[REPLY_MESH..REPLY_MESH + MESH_SIZE];
        for (i, value) in pose.phase_words.into_iter().flatten().enumerate() {
            put32(out_mesh, 0x1e4 + i * 4, value);
        }
        put32(out_mesh, 0x1f4, pose.alpha);
        put32(out_mesh, 0x1f8, pose.weight);
        out_mesh[0x1fc] = pose.dirty;
        for (i, node) in nodes.into_iter().enumerate() {
            response[REPLY_MESH + MESH_SIZE + i * ROW + 0x110] = node.valid;
        }
        0
    }

    fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
        let exe = std::env::var_os("FPARKAN_ANIMESH_POSE_ORACLE").unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_pose.exe")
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

    fn counts() -> impl Strategy<Value = u32> {
        prop_oneof![4 => 0_u32..=4, 2 => Just(0), 2 => Just(4)]
    }
    fn statuses() -> impl Strategy<Value = u16> {
        prop_oneof![3 => Just(0), 3 => any::<u16>().prop_map(|v| v & 0x473f)]
    }

    #[test]
    #[ignore = "requires GOG AniMesh.dll and the standalone x86 pose fixture"]
    fn sample_generated_matches_original() {
        property::compare(
            "AniMesh.dll RVA 0x5890",
            property::seed(0x5890),
            1024,
            (
                pair(),
                proptest::array::uniform2(pair()),
                word(),
                word(),
                counts(),
                proptest::array::uniform4(flags()),
                any::<u32>(),
                any::<bool>(),
                statuses(),
            ),
            |((old, next), phases, old_weight, weight, count, flags, salt, live, status)| {
                packet(Input {
                    op: 0,
                    args: [next, weight, 0, 0],
                    phases: phases.map(|(a, b)| [a, b]),
                    alpha: old,
                    weight: old_weight,
                    count,
                    flags,
                    salt,
                    live,
                    status,
                })
            },
            original,
            run,
        );
    }

    #[test]
    #[ignore = "requires GOG AniMesh.dll and the standalone x86 pose fixture"]
    fn endpoints_generated_matches_original() {
        property::compare(
            "AniMesh.dll RVA 0x58f0",
            property::seed(0x58f0),
            1024,
            (
                endpoints(),
                word(),
                word(),
                counts(),
                proptest::array::uniform4(flags()),
                any::<u32>(),
                any::<bool>(),
                statuses(),
            ),
            |(pairs, alpha, weight, count, flags, salt, live, status)| {
                let phases = [[pairs[0].0, pairs[1].0], [pairs[2].0, pairs[3].0]];
                packet(Input {
                    op: 1,
                    args: pairs.map(|p| p.1),
                    phases,
                    alpha,
                    weight,
                    count,
                    flags,
                    salt,
                    live,
                    status,
                })
            },
            original,
            run,
        );
    }
}
