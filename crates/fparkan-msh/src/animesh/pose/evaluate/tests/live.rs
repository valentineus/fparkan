use super::*;
use crate::{STREAM_ANIMATION_FRAME_MAP, STREAM_ANIMATION_KEYS, STREAM_NODE_TABLE};
use fparkan_nres::{decode, ReadProfile};
use std::{path::PathBuf, sync::Arc};

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}

#[test]
#[ignore = "requires FPARKAN_ANIMESH_LOCAL_POSE_REPLAY and the GOG turrets.rlb archive"]
fn licensed_autodemo_turret_matches_four_local_node_matrices() {
    let path = std::env::var_os("FPARKAN_ANIMESH_LOCAL_POSE_REPLAY")
        .expect("path to tools/oracle/animesh_local_pose_live.py output");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let archive = decode(
        Arc::from(std::fs::read(root.join("turrets.rlb")).unwrap()),
        ReadProfile::Compatible,
    )
    .unwrap();
    // w_m_wlk2.dat component 7 resolves via objects.rlb/e_tur_mt_02.
    let msh_id = archive.find_bytes(b"o_tur_ma_02.msh").unwrap();
    let model = decode(
        Arc::from(archive.payload(msh_id).unwrap()),
        ReadProfile::Compatible,
    )
    .unwrap();
    let stream = |type_id| model.payload(model.find_type(type_id).unwrap()).unwrap();
    let nodes = stream(STREAM_NODE_TABLE);
    let raw_keys = stream(STREAM_ANIMATION_KEYS);
    let frames = stream(STREAM_ANIMATION_FRAME_MAP);
    assert!(nodes.len().is_multiple_of(38));
    assert!(raw_keys.len().is_multiple_of(24));
    assert!(frames.len().is_multiple_of(2));

    let authors: Vec<_> = nodes
        .chunks_exact(38)
        .map(|row| NodeSampleAuthor {
            map_start: u16_at(row, 4),
            last_key: u16_at(row, 6),
        })
        .collect();
    let keys: Vec<_> = raw_keys
        .chunks_exact(24)
        .map(|row| NodeSampleKey {
            position: std::array::from_fn(|index| u32_at(row, index * 4)),
            frame: u32_at(row, 12),
            rotation: std::array::from_fn(|index| u16_at(row, 16 + index * 2) as i16),
        })
        .collect();
    let frame_map: Vec<_> = frames.chunks_exact(2).map(|row| u16_at(row, 0)).collect();
    let frame_count = model
        .entry(model.find_type(STREAM_ANIMATION_FRAME_MAP).unwrap())
        .unwrap()
        .meta()
        .attr2;
    let source = NodeSampleSource {
        authors: &authors,
        frame_map: &frame_map,
        keys: &keys,
        frame_count,
    };

    let input = std::fs::read_to_string(path).unwrap();
    let lines: Vec<_> = input
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    assert_eq!(lines.len(), 4, "four measured AutoDemo frames");
    for (index, line) in lines.into_iter().enumerate() {
        let values: Vec<_> = line
            .split('\t')
            .map(|value| u32::from_str_radix(value, 16).unwrap())
            .collect();
        let [seq, node, a0, a1, b0, b1, alpha, weight, observed_a, observed_b, matrix @ ..] =
            values.as_slice()
        else {
            panic!("incomplete local pose row {index}");
        };
        assert_eq!(*seq as usize, index);
        assert_eq!(*node, 4);
        assert_eq!(matrix.len(), 16, "publication {seq} local matrix length");

        // The capture supplies the cached phase and matrix words. Start the
        // finite x87 calculations with a fixture stack and Ngi32 state.
        let mut stack = X87Stack::EMPTY;
        let phase = [(*a0, *a1), (*b0, *b1)].map(|(old, new)| {
            stack.fld_m32(*alpha);
            stack.fld_m32(ONE);
            stack.fsub_st0_st(1);
            stack.fmul_m32(old);
            stack.fxch(1);
            stack.fmul_m32(new);
            stack.faddp_st1();
            stack.fstp_m32()
        });
        assert_eq!(
            phase,
            [*observed_a, *observed_b],
            "publication {seq} cached phases"
        );
        let actual = node_local_matrix_12560(
            source,
            *node,
            phase,
            *weight,
            0x38000100,
            &mut stack,
            &mut 0x11223344,
            &mut 0x1f80,
        )
        .unwrap();
        if let Some((word, (got, want))) = actual
            .words
            .iter()
            .zip(matrix)
            .enumerate()
            .find(|(_, (a, b))| a != b)
        {
            panic!("publication {seq} local matrix word {word}: {got:08x} != {want:08x}");
        }
    }
}
