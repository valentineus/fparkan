use super::*;
use crate::{oracle, property};
use std::process::Command;

const NODES: usize = 33;
const STEPS: usize = 8;
const REQUEST: usize = 8 + NODES * STEPS;
const STEP: usize = (2 + NODES) * 4;
const RESPONSE: usize = STEP * STEPS;

fn packet(flags: &[Vec<u8>]) -> Vec<u8> {
    assert!(!flags.is_empty() && flags.len() <= STEPS);
    let nodes = flags[0].len();
    assert!(nodes <= NODES && flags.iter().all(|row| row.len() == nodes));
    let mut bytes = vec![0; REQUEST + RESPONSE];
    bytes[..4].copy_from_slice(&(nodes as u32).to_le_bytes());
    bytes[4..8].copy_from_slice(&(flags.len() as u32).to_le_bytes());
    for (step, row) in flags.iter().enumerate() {
        let start = 8 + step * NODES;
        bytes[start..start + nodes].copy_from_slice(row);
    }
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let word = |offset: usize| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    let nodes = word(0) as usize;
    let steps = word(4) as usize;
    assert!(nodes <= NODES && (1..=STEPS).contains(&steps));
    let mut table = VisibleNodeTable::default();
    for step in 0..steps {
        let start = 8 + step * NODES;
        table
            .rebuild_visible_nodes_93c0(bytes[start..start + nodes].iter().copied())
            .unwrap();
        let out = REQUEST + step * STEP;
        bytes[out..out + 4].copy_from_slice(&(table.active().len() as u32).to_le_bytes());
        bytes[out + 4..out + 8].copy_from_slice(&(table.capacity() as u32).to_le_bytes());
        for (i, &ordinal) in table.active().iter().enumerate() {
            let offset = out + 8 + i * 4;
            bytes[offset..offset + 4].copy_from_slice(&(ordinal as u32).to_le_bytes());
        }
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_VISIBILITY_ORACLE")
        .expect("set the x86 visibility oracle executable path");
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn vectors() -> Vec<Vec<Vec<u8>>> {
    vec![
        vec![vec![]],
        // All 33 nodes were visible in eight successive AutoDemo snapshots.
        vec![vec![0; 33]; 8],
        vec![vec![1, 1, 1], vec![1, 0, 0], vec![1, 1, 0], vec![0, 0, 0]],
        vec![
            vec![0, 0, 0],
            vec![0x80, 1, 0xff],
            vec![0, 0x80, 0],
            vec![1, 1, 1],
        ],
        vec![vec![0; NODES], vec![1; NODES], vec![0; NODES]],
        vec![vec![0x80; NODES], vec![0xff; NODES]],
        vec![vec![1, 0, 1, 0, 1, 0], vec![0, 1, 0, 1, 0, 1]],
    ]
}

#[test]
fn rebuild_retains_capacity_and_preserves_unused_cells() {
    let mut table = VisibleNodeTable::default();
    for (flags, active, capacity) in [
        ([1, 1, 1], vec![], 1),
        ([1, 0, 0], vec![1, 2], 3),
        ([1, 1, 0], vec![2], 3),
        ([0, 0, 0], vec![0, 1, 2], 4),
    ] {
        let old_capacity = table.capacity();
        let old_ptr = table.storage.as_ptr();
        let old_cells = table.storage.clone();
        table.rebuild_visible_nodes_93c0(flags).unwrap();
        assert_eq!(table.active(), active);
        assert_eq!(table.capacity(), capacity);
        if capacity == old_capacity {
            assert_eq!(table.storage.as_ptr(), old_ptr);
            assert_eq!(&table.storage[active.len()..], &old_cells[active.len()..]);
        }
    }
    table.storage[3] = 0x1234;
    table.rebuild_visible_nodes_93c0([0x80, 0, 0xff]).unwrap();
    assert_eq!(table.active(), [1]);
    assert_eq!(table.capacity(), 4);
    assert_eq!(table.storage[3], 0x1234);
    let before = table.storage.clone();
    assert!(table.grow(usize::MAX).is_err());
    assert_eq!(table.storage, before);
    assert_eq!(table.active(), [1]);
}

#[test]
fn latched_traversal_reads_only_previously_written_cells() {
    let mut table = VisibleNodeTable::default();
    table.rebuild_visible_nodes_93c0([0, 0, 0]).unwrap();
    assert_eq!(table.stored_ordinal(2), Some(2));
    assert_eq!(table.stored_ordinal(3), None);

    table.rebuild_visible_nodes_93c0([1, 0, 1]).unwrap();
    assert_eq!(table.active(), [1]);
    assert_eq!(table.stored_ordinal(2), Some(2));

    table.rebuild_visible_nodes_93c0([0, 0, 0, 0]).unwrap();
    assert_eq!(table.stored_ordinal(3), Some(3));
    assert_eq!(table.stored_ordinal(4), None);
}

#[test]
#[ignore = "requires the x86 AniMesh visibility oracle and GOG AniMesh.dll"]
fn visibility_vectors_match_original() {
    let inputs: Vec<_> = vectors().iter().map(|flags| packet(flags)).collect();
    for (input, (expected_return, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), expected_return);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the x86 AniMesh visibility oracle and GOG AniMesh.dll"]
fn visibility_sequences_match_original_property() {
    use proptest::prelude::*;

    let flag = prop_oneof![4 => Just(0u8), 2 => Just(1u8), 1 => Just(0x80u8), 1 => any::<u8>()];
    property::compare(
        "AniMesh.dll RVA 0x93c0",
        property::seed(0x93c0),
        1024,
        (
            0usize..=NODES,
            1usize..=STEPS,
            prop::collection::vec(prop::collection::vec(flag, NODES), STEPS),
        ),
        |(nodes, steps, rows)| {
            let flags: Vec<_> = rows
                .into_iter()
                .take(steps)
                .map(|row| row[..nodes].to_vec())
                .collect();
            packet(&flags)
        },
        original,
        run_packet,
    );
}
