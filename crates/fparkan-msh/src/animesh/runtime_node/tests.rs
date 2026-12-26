use super::*;
use crate::{oracle, property};
use std::process::Command;

const NODES: usize = 33;
const STEPS: usize = 8;
const REQUEST: usize = (9 + 3 * NODES + 3 * STEPS) * 4;
const STEP: usize = (5 + 3 * NODES) * 4;
const RESPONSE: usize = STEP * STEPS;

#[derive(Clone, Debug)]
struct Case {
    pose: [u32; 7],
    nodes: Vec<[u32; 3]>,      // parent, flags, bytes at +0x110
    operations: Vec<[u32; 3]>, // ordinal, mode, mask
}

impl Case {
    fn packet(&self) -> Vec<u8> {
        assert!((1..=NODES).contains(&self.nodes.len()));
        assert!((1..=STEPS).contains(&self.operations.len()));
        let mut words = [0u32; REQUEST / 4];
        words[0] = self.nodes.len() as u32;
        words[1] = self.operations.len() as u32;
        words[2..9].copy_from_slice(&self.pose);
        for (i, node) in self.nodes.iter().enumerate() {
            words[9 + i * 3..12 + i * 3].copy_from_slice(node);
        }
        for (i, op) in self.operations.iter().enumerate() {
            let start = 9 + 3 * NODES + i * 3;
            words[start..start + 3].copy_from_slice(op);
        }
        let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
        packet.extend(words.iter().flat_map(|word| word.to_le_bytes()));
        packet.resize(REQUEST + RESPONSE, 0);
        packet
    }
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let words: [u32; REQUEST / 4] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    let count = words[0] as usize;
    let steps = words[1] as usize;
    assert!((1..=NODES).contains(&count) && (1..=STEPS).contains(&steps));
    let mut pose = PoseInterpolation {
        phase_words: [[words[2], words[3]], [words[4], words[5]]],
        alpha: words[6],
        weight: words[7],
        dirty: words[8] as u8,
    };
    let original_pose = pose;
    let mut nodes = Vec::with_capacity(count);
    let mut caches = Vec::with_capacity(count);
    for i in 0..count {
        let [parent, flags, derived] = [words[9 + i * 3], words[10 + i * 3], words[11 + i * 3]];
        let f = flags.to_le_bytes();
        let d = derived.to_le_bytes();
        nodes.push(RuntimeNodeProperties {
            parent,
            flags_upper: [f[1], f[2], f[3]],
            hidden: d[1],
            own_phases: d[2],
            world_rotation: d[3],
            state: crate::animesh::node_state::MeshNodeState::default(),
        });
        caches.push(PoseNodeCache {
            flags: f[0],
            valid: d[0],
        });
    }
    let parents: Vec<_> = nodes.iter().map(|node| node.parent).collect();
    let mut visible = VisibleNodeTable::default();
    visible
        .rebuild_visible_nodes_93c0(nodes.iter().map(|node| node.hidden))
        .unwrap();
    for step in 0..steps {
        let start = 9 + 3 * NODES + step * 3;
        let ordinal = words[start] as usize;
        let before_flags = nodes[ordinal].node_flags_54e0(&caches[ordinal]);
        let result = change_node_flags_5500(
            &mut nodes,
            &mut caches,
            &mut pose,
            &mut visible,
            ordinal,
            words[start + 1],
            words[start + 2],
        )
        .unwrap();
        assert_eq!(
            nodes.iter().map(|node| node.parent).collect::<Vec<_>>(),
            parents
        );
        assert_eq!(pose.phase_words, original_pose.phase_words);
        assert_eq!(
            (pose.alpha, pose.weight),
            (original_pose.alpha, original_pose.weight)
        );
        let out = REQUEST + step * STEP;
        let mut put = |index: usize, value: u32| {
            bytes[out + index * 4..out + index * 4 + 4].copy_from_slice(&value.to_le_bytes());
        };
        put(0, result as u32);
        put(1, u32::from(pose.dirty));
        put(2, visible.active().len() as u32);
        put(3, visible.capacity() as u32);
        put(4, before_flags);
        for (i, (node, cache)) in nodes.iter().zip(&caches).enumerate() {
            put(5 + i, node.node_flags_54e0(cache));
            put(
                5 + NODES + i,
                u32::from_le_bytes([
                    cache.valid,
                    node.hidden,
                    node.own_phases,
                    node.world_rotation,
                ]),
            );
        }
        for (i, &ordinal) in visible.active().iter().enumerate() {
            put(5 + 2 * NODES + i, ordinal as u32);
        }
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe =
        std::env::var_os("FPARKAN_ANIMESH_FLAGS_ORACLE").expect("set flags oracle executable path");
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll).arg("--flags");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn vectors() -> Vec<Case> {
    let base = Case {
        pose: [
            0x12345678, 0x87654321, 0x3f800000, 0x80000000, 0x7fc12345, 0x3f000000, 0x53,
        ],
        nodes: vec![
            [u32::MAX, 0xaabbcce0, 0x00000066],
            [0, 0x123456e0, 0x00000055],
            [1, 0x800000e0, 0x00000044],
            [0, 0xff0011e0, 0x00000033],
        ],
        operations: Vec::new(),
    };
    let mut cases = Vec::new();
    for mask in [4, 8, 16, 0x1c, 0x80000000, u32::MAX] {
        let mut case = base.clone();
        case.operations = vec![[1, 0, mask], [1, 1, mask], [1, 1, mask]];
        cases.push(case);
    }
    let mut stale = base.clone();
    stale.nodes[1][2] = 0x01010166;
    stale.operations = vec![[1, 1, 0], [1, 1, 0]];
    cases.push(stale);
    let mut control = base.clone();
    control.nodes[1] = [0, 0x01000004, 0x00000155];
    control.operations = vec![[1, 0x100, 1], [1, 0x101, 5]];
    cases.push(control);
    let mut getter = base.clone();
    getter.nodes[1] = [0, 0x01001000, 0x0055];
    getter.operations = vec![[1, 0, 8], [1, 1, 0x0100100c]];
    cases.push(getter);
    let mut dfs = base.clone();
    dfs.nodes = vec![
        [u32::MAX, 0, 0x66],
        [0, 0, 0x55],
        [1, 0, 0x166],
        [0, 4, 0x33],
    ];
    dfs.operations = vec![[0, 0x200, 0]];
    cases.push(dfs);
    let mut forward = base.clone();
    forward.nodes = vec![
        [u32::MAX, 0, 0x66],
        [2, 0, 0x166],
        [0, 0, 0x55],
        [0, 4, 0x33],
    ];
    forward.operations = vec![[0, 0x200, 0]];
    cases.push(forward);
    let mut full = base.clone();
    full.nodes = (0..NODES)
        .map(|i| {
            let parent = if i == 0 { u32::MAX } else { 0 };
            let flags = if i % 3 == 0 { 4 } else { 0 };
            [parent, flags, 0x66 | ((flags >> 2) << 8)]
        })
        .collect();
    full.operations = vec![[0, 0x300, 0x1c], [0, 0x301, 0x1c], [32, 0, u32::MAX]];
    cases.push(full);
    let mut recursive = base;
    recursive.operations = vec![
        [0, 0x300, 1],
        [0, 0x301, 1],
        [0, 0x300, 0x1c],
        [0, 0x301, 0x1c],
    ];
    cases.push(recursive);
    cases
}

#[test]
fn recursive_changes_visit_grandchildren_before_siblings() {
    let cases: Vec<_> = vectors()
        .into_iter()
        .filter(|case| case.operations == [[0, 0x200, 0]])
        .collect();
    assert_eq!(cases.len(), 2);
    for case in cases {
        let mut packet = case.packet();
        run_packet(&mut packet);
        let word = |index: usize| {
            u32::from_le_bytes(
                packet[REQUEST + index * 4..REQUEST + index * 4 + 4]
                    .try_into()
                    .unwrap(),
            )
        };
        assert_eq!((word(0), word(2), word(3)), (4, 3, 5));
        assert_eq!(
            [
                word(5 + 2 * NODES),
                word(6 + 2 * NODES),
                word(7 + 2 * NODES)
            ],
            [0, 1, 2]
        );
    }
}

#[test]
fn control_hide_show_preserves_high_flags() {
    let case = vectors()
        .into_iter()
        .find(|case| case.operations == [[1, 0x100, 1], [1, 0x101, 5]])
        .unwrap();
    let mut packet = case.packet();
    run_packet(&mut packet);
    let word = |step: usize, index: usize| {
        let offset = REQUEST + step * STEP + index * 4;
        u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap())
    };
    assert_eq!(
        (word(0, 5 + 1), word(0, 5 + NODES + 1)),
        (0x01000005, 0x00000155)
    );
    assert_eq!(
        (word(1, 5 + 1), word(1, 5 + NODES + 1)),
        (0x01000000, 0x00000055)
    );
}

#[test]
#[ignore = "requires the x86 AniMesh flags oracle and GOG AniMesh.dll"]
fn flag_vectors_match_original() {
    let inputs: Vec<_> = vectors().iter().map(Case::packet).collect();
    for (input, (expected_return, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), expected_return);
        assert_eq!(actual, expected, "input {:02x?}", &input[..REQUEST]);
    }
}

#[test]
#[ignore = "requires the x86 AniMesh flags oracle and GOG AniMesh.dll"]
fn flag_sequences_match_original_property() {
    use proptest::prelude::*;
    let word = prop_oneof![
        4 => any::<u32>(),
        2 => prop::sample::select(vec![0, 1, 4, 8, 16, 0x1c, 0x200, 0x300, 0x301, 0x80000000, u32::MAX]),
    ];
    let node = (any::<u32>(), word.clone(), any::<u32>(), any::<bool>());
    let op = (any::<u32>(), word.clone(), word.clone());
    property::compare(
        "AniMesh.dll RVA 0x5500",
        property::seed(0x5500),
        1024,
        (
            1usize..=NODES,
            1usize..=STEPS,
            prop::collection::vec(node, NODES),
            prop::collection::vec(op, STEPS),
            any::<u8>(),
        ),
        |(count, steps, node_values, operations, dirty)| {
            let values: Vec<_> = node_values.into_iter().take(count).collect();
            let mut order: Vec<_> = (0..count).collect();
            order.sort_by_key(|&i| values[i].0);
            let mut parents = vec![u32::MAX; count];
            for (rank, &index) in order.iter().enumerate() {
                let p = values[index].0 as usize % (rank + 1);
                if p < rank {
                    parents[index] = order[p] as u32;
                }
            }
            let nodes = values
                .into_iter()
                .enumerate()
                .map(|(i, (_, flags, raw, stale))| {
                    let parent = parents[i];
                    let derived = if stale {
                        raw
                    } else {
                        let f = flags.to_le_bytes()[0];
                        u32::from_le_bytes([raw as u8, (f >> 2) & 1, (f >> 3) & 1, (f >> 4) & 1])
                    };
                    [parent, flags, derived]
                })
                .collect();
            let operations = operations
                .into_iter()
                .take(steps)
                .map(|(ordinal, mode, mask)| [(ordinal as usize % count) as u32, mode, mask])
                .collect();
            Case {
                pose: [0, 0, 0, 0, 0, 0, u32::from(dirty)],
                nodes,
                operations,
            }
            .packet()
        },
        original,
        run_packet,
    );
}

#[test]
fn updates_derived_bytes_even_when_flags_are_unchanged() {
    let mut nodes = [RuntimeNodeProperties {
        parent: u32::MAX,
        flags_upper: [0x12, 0x34, 0x56],
        hidden: 0,
        own_phases: 0,
        world_rotation: 0,
        state: crate::animesh::node_state::MeshNodeState::default(),
    }];
    let mut caches = [PoseNodeCache {
        flags: 0x1c,
        valid: 0x66,
    }];
    let mut pose = PoseInterpolation {
        phase_words: [[0; 2]; 2],
        alpha: 0,
        weight: 0,
        dirty: 0,
    };
    let mut visible = VisibleNodeTable::default();
    assert_eq!(
        change_node_flags_5500(&mut nodes, &mut caches, &mut pose, &mut visible, 0, 1, 0).unwrap(),
        1
    );
    assert_eq!(
        (
            nodes[0].hidden,
            nodes[0].own_phases,
            nodes[0].world_rotation
        ),
        (1, 1, 1)
    );
    assert_eq!((caches[0].valid, pose.dirty), (0, 1));
    assert!(visible.active().is_empty());
}

#[test]
fn flags_getter_preserves_full_word_and_state() {
    let mut nodes = [RuntimeNodeProperties {
        parent: u32::MAX,
        flags_upper: [0x10, 0, 1],
        hidden: 0,
        own_phases: 0,
        world_rotation: 0,
        state: crate::animesh::node_state::MeshNodeState::default(),
    }];
    let mut caches = [PoseNodeCache {
        flags: 0,
        valid: 0x66,
    }];
    let mut pose = PoseInterpolation {
        phase_words: [[1, 2], [3, 4]],
        alpha: 5,
        weight: 6,
        dirty: 0x53,
    };
    let before = (nodes, caches, pose);
    assert_eq!(nodes[0].node_flags_54e0(&caches[0]), 0x01001000);
    assert_eq!((nodes, caches, pose), before);
    let mut visible = VisibleNodeTable::default();
    change_node_flags_5500(&mut nodes, &mut caches, &mut pose, &mut visible, 0, 0, 8).unwrap();
    assert_eq!(nodes[0].node_flags_54e0(&caches[0]), 0x01001008);
    change_node_flags_5500(
        &mut nodes,
        &mut caches,
        &mut pose,
        &mut visible,
        0,
        1,
        0x01001008,
    )
    .unwrap();
    assert_eq!(nodes[0].node_flags_54e0(&caches[0]), 0);
}
