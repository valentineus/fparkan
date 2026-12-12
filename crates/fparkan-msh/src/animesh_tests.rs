use crate::animesh::slot_address;

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

fn slot_packet(
    nodes: Option<&[u8]>,
    slot_base: u32,
    node: u32,
    current_state: i32,
    lod: u32,
    state: i32,
) -> Vec<u8> {
    let mut bytes = vec![0; 0x144];
    let nodes_offset = if nodes.is_some() { 0x144 } else { 0 };
    for (offset, value) in [
        (0x00, lod),
        (0x04, state as u32),
        (0x10, node),
        (0x24, current_state as u32),
        (0x134, 0x138),
        (0x138, nodes_offset),
        (0x140, slot_base),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    if let Some(nodes) = nodes {
        bytes.extend_from_slice(nodes);
    }
    bytes
}

fn slot_from_packet(bytes: &[u8]) -> u32 {
    let read_u32 =
        |offset: usize| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    let model_offset = read_u32(0x134) as usize;
    let nodes_offset = read_u32(model_offset) as usize;
    let nodes = (nodes_offset != 0).then(|| &bytes[nodes_offset..]);
    slot_address(
        nodes,
        read_u32(model_offset + 8),
        read_u32(0x10),
        read_u32(0x24) as i32,
        read_u32(0x00),
        read_u32(0x04) as i32,
    )
    .unwrap()
}

fn slot_vectors() -> Vec<(Vec<u8>, u32)> {
    // EAX функции AniMesh.dll по RVA 0x124d0. Строки идут по state -1, 0, 1, 2.
    let eax_by_node_state_lod = [
        [
            [0x12345920, 0x12345964, 0x123459a8, 0x123459ec, 0x12345a30],
            [0x12345678, 0x123456bc, 0x12345700, 0x12345744, 0x12345788],
            [0x123457cc, 0x12345810, 0x12345854, 0x12345898, 0x123458dc],
            [0x12345920, 0x12345964, 0x123459a8, 0x123459ec, 0x12345a30],
        ],
        [
            [0x12345d1c, 0x12345d60, 0x12345da4, 0x127855f0, 0],
            [0x12345a74, 0x12345ab8, 0x12345afc, 0x12345b40, 0x12345b84],
            [0x12345bc8, 0x12345c0c, 0x12345c50, 0x12345c94, 0x12345cd8],
            [0x12345d1c, 0x12345d60, 0x12345da4, 0x127855f0, 0],
        ],
    ];
    let mut raw = [0_u8; 76];
    let mut slots = (0_u16..28).chain([0xfffe, 0xffff]);
    for node in raw.as_chunks_mut::<38>().0 {
        for word in node[8..].as_chunks_mut::<2>().0 {
            *word = slots.next().unwrap().to_le_bytes();
        }
    }
    let nodes = Some(raw.as_slice());
    let slot_base = 0x12345678;
    let mut vectors = vec![(slot_packet(None, slot_base, 0, 0, 0, 0), 0)];
    for (node, eax_by_state_lod) in eax_by_node_state_lod.into_iter().enumerate() {
        for (state, eax_by_lod) in [-1, 0, 1, 2].into_iter().zip(eax_by_state_lod) {
            for (lod, eax) in eax_by_lod.into_iter().enumerate() {
                vectors.push((
                    slot_packet(nodes, slot_base, node as u32, 2, lod as u32, state),
                    eax,
                ));
            }
        }
    }
    vectors.push((slot_packet(nodes, 0xffffffe0, 1, 2, 0, 0), 0x3dc));
    for (current_state, eax) in [(0, 0x12345744), (1, 0x12345898), (2, 0x123459ec)] {
        vectors.push((slot_packet(nodes, slot_base, 0, current_state, 3, -1), eax));
    }
    for (node, lod, state, eax) in [
        (0, 5, 0, 0x123457cc),
        (0, u32::MAX, 1, 0x12345788),
        (0, 0x80000001, 0, 0x123456bc),
        (0, 2, i32::MIN, 0x12345700),
        (0x80000001, 1, 0, 0x12345ab8),
    ] {
        vectors.push((slot_packet(nodes, slot_base, node, 2, lod, state), eax));
    }
    vectors.push((slot_packet(nodes, 0xffffffbc, 0, 2, 1, 0), 0));
    vectors
}

#[test]
fn slot_address_matches_saved_gog_vectors() {
    let vectors = slot_vectors();
    assert_eq!(vectors.len(), 51);
    for (index, (packet, eax)) in vectors.into_iter().enumerate() {
        assert_eq!(
            slot_from_packet(&packet),
            eax,
            "vector {index}, EAX {eax:#010x}"
        );
    }
}

#[test]
#[ignore = "requires GOG AniMesh.dll"]
fn slot_address_matches_live_gog_dll() {
    let inputs: Vec<_> = slot_vectors()
        .into_iter()
        .map(|(packet, _)| packet)
        .collect();
    oracle::compare_abi("AniMesh.dll", 0x124d0, 0, "anislot", &inputs, |bytes| {
        slot_from_packet(bytes)
    });
}

#[test]
#[ignore = "requires GOG AniMesh.dll and licensed Part 1 model archives"]
fn all_gog_node38_slots_match_dll() {
    use crate::{selected_slot, Group, Lod, NodeId};

    let mut inputs = Vec::new();
    let mut models = 0;
    crate::tests::validate_licensed_corpus_msh_assets("IS", 435, |model| {
        if model.node_stride != 38 {
            return;
        }
        models += 1;
        for node in 0..model.node_count as u32 {
            for state in 0..3 {
                for lod in 0..5 {
                    let packet = slot_packet(Some(&model.nodes_raw), 0x8c, node, state, lod, -1);
                    let slot =
                        selected_slot(model, NodeId(node), Lod(state as u8), Group(lod as u8));
                    assert_eq!(
                        slot.map_or(0, |id| 0x8c + 68 * id.0),
                        slot_from_packet(&packet),
                        "model {models}, node {node}, state {state}, LOD {lod}"
                    );
                    inputs.push(packet);
                }
            }
        }
    });
    assert_eq!((models, inputs.len()), (434, 27_675));
    oracle::compare_abi("AniMesh.dll", 0x124d0, 0, "anislot", &inputs, |bytes| {
        slot_from_packet(bytes)
    });
}
