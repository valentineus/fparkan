use super::*;
use crate::{oracle, property};
use std::process::Command;

const REQUEST: usize = 66 * 4;
const RESPONSE: usize = 2 * 4;

fn packet(component: u32, ids: &[u32]) -> Vec<u8> {
    assert!(ids.len() <= 64);
    let mut bytes = vec![0xcd; REQUEST + RESPONSE];
    bytes[..4].copy_from_slice(&(ids.len() as u32).to_le_bytes());
    bytes[4..8].copy_from_slice(&component.to_le_bytes());
    for (index, id) in ids.iter().enumerate() {
        bytes[8 + index * 4..12 + index * 4].copy_from_slice(&id.to_le_bytes());
    }
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let word = |offset: usize| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    let len = word(0) as usize;
    assert!(len <= 64);
    let component = word(4);
    let mut ids = [0; 64];
    for (index, id) in ids[..len].iter_mut().enumerate() {
        *id = word(8 + index * 4);
    }
    let first = first_component_node_5780(&ids[..len], component)
        .map_or(u32::MAX, |ordinal| ordinal as u32);
    let count = count_component_nodes_57c0(&ids[..len], component) as u32;
    bytes[REQUEST..REQUEST + 4].copy_from_slice(&first.to_le_bytes());
    bytes[REQUEST + 4..].copy_from_slice(&count.to_le_bytes());
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_NODE_PROPERTY_ORACLE")
        .expect("set oracle executable path");
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll).arg("--component-nodes");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn vectors() -> Vec<(u32, Vec<u32>, Option<usize>, usize)> {
    let mut cases = vec![
        (0, vec![], None, 0),
        (42, vec![42], Some(0), 1),
        (42, vec![42, 7, 42], Some(0), 2),
        (42, vec![7, 42, 9, 42], Some(1), 2),
        (42, vec![7, 9, 42], Some(2), 1),
        (42, vec![7, 9, 7], None, 0),
        (u32::MAX, vec![0, u32::MAX, 0, u32::MAX], Some(1), 2),
        (0, vec![0; 64], Some(0), 64),
        (
            1,
            (0..64).map(|i| u32::from(i == 63)).collect(),
            Some(63),
            1,
        ),
        (0x8000_0000, vec![0x7fff_ffff, 0x8000_0000], Some(1), 1),
    ];
    // Component order and counts observed in AutoDemo w_m_wlk2.
    let ids: Vec<_> = [(0, 16), (7, 9), (0xa, 3), (0xc, 3), (0xe, 1), (0x10, 1)]
        .into_iter()
        .flat_map(|(component, count)| std::iter::repeat(component).take(count))
        .collect();
    cases.extend(
        [
            (0, 0, 16),
            (7, 16, 9),
            (0xa, 25, 3),
            (0xc, 28, 3),
            (0xe, 31, 1),
            (0x10, 32, 1),
        ]
        .map(|(component, first, count)| (component, ids.clone(), Some(first), count)),
    );
    cases
}

#[test]
fn component_query_vectors() {
    for (component, ids, first, count) in vectors() {
        assert_eq!(first_component_node_5780(&ids, component), first);
        assert_eq!(count_component_nodes_57c0(&ids, component), count);
    }
}

#[test]
#[ignore = "requires the x86 AniMesh node property oracle and GOG AniMesh.dll"]
fn component_query_vectors_match_original() {
    let inputs: Vec<_> = vectors()
        .into_iter()
        .map(|(component, ids, _, _)| packet(component, &ids))
        .collect();
    let results = original(&inputs);
    for (input, (expected_return, expected)) in inputs.iter().zip(results) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), expected_return);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the x86 AniMesh node property oracle and GOG AniMesh.dll"]
fn component_queries_match_original_property() {
    use proptest::prelude::*;

    let component = prop_oneof![
        3 => any::<u32>(),
        1 => prop::sample::select(vec![0, 1, 42, 0x8000_0000, u32::MAX]),
    ];
    let node = prop_oneof![2 => Just(None), 3 => any::<u32>().prop_map(Some)];
    property::compare(
        "AniMesh.dll RVA 0x5780/0x57c0",
        property::seed(0x5780_57c0),
        1024,
        (component, prop::collection::vec(node, 0..=64)),
        |(component, nodes)| {
            let ids: Vec<_> = nodes
                .into_iter()
                .map(|id| id.unwrap_or(component))
                .collect();
            packet(component, &ids)
        },
        original,
        run_packet,
    );
}
