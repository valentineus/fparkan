use super::*;
use fparkan_assets::{decode_mission_payload, TmaProfile};
use std::sync::Arc;

fn synthetic_mission(spatial_first_path: &[u8]) -> MissionDocument {
    fn word(bytes: &mut Vec<u8>, value: u32) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    fn string(bytes: &mut Vec<u8>, value: &[u8]) {
        word(bytes, value.len() as u32);
        bytes.extend_from_slice(value);
    }

    let mut bytes = Vec::new();
    for value in [1, 0, 6, 4] {
        word(&mut bytes, value);
    }
    for mode in 0..4 {
        string(&mut bytes, b"name\0tail");
        word(&mut bytes, 0x8000_0000 + mode); // Raw ID differs from the mode.
        word(&mut bytes, (mode as f32 + 0.5).to_bits());
        word(&mut bytes, (-2.0_f32).to_bits());
        word(&mut bytes, mode);
        string(
            &mut bytes,
            if mode == 0 {
                spatial_first_path
            } else {
                b"first\0tail"
            },
        );
        let spatial_count: i32 = [1, 0, 2, -1][mode as usize];
        word(&mut bytes, spatial_count as u32);
        for index in 0..spatial_count.max(0) {
            word(&mut bytes, 0x1234_5678 + index as u32);
            for value in [0, 1, 2, 3, 4] {
                word(&mut bytes, value);
            }
        }
        string(&mut bytes, if mode == 1 { b"" } else { b"second\0tail" });
        word(&mut bytes, if mode == 2 { u32::MAX } else { mode + 2 });
        word(&mut bytes, 0); // Relations.
    }
    for value in [10, 0] {
        word(&mut bytes, value);
    }
    string(&mut bytes, b"");
    word(&mut bytes, 0);
    string(&mut bytes, b"");
    word(&mut bytes, 1);
    word(&mut bytes, 0);
    decode_mission_payload(Arc::from(bytes), TmaProfile::Strict).expect("synthetic TMA")
}

#[test]
fn source_rows_keep_mode_order_paths_and_raw_slot_words() {
    let mission = synthetic_mission(b"");
    let rows = system_player_sources(&mission).collect::<Vec<_>>();
    assert_eq!(rows.len(), 4);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.clan_index, index);
        assert_eq!(row.clan_mode, index as u32);
        assert_ne!(row.clan_mode, mission.clans[index].raw_id as u32);
        assert_eq!(
            row.anchor_bits,
            [(index as f32 + 0.5).to_bits(), (-2.0_f32).to_bits()]
        );
        assert_eq!(row.name, b"name");
        assert_eq!(
            row.script_resource,
            if index == 0 { &b""[..] } else { &b"first"[..] }
        );
        assert_eq!(
            row.research_resource,
            if index == 1 { &b""[..] } else { &b"second"[..] }
        );
        assert_eq!(row.record_slot_count, [2, 3, u32::MAX, 5][index]);
    }
}

#[test]
fn spatial_first_path_is_projected_even_when_nonempty() {
    let mission = synthetic_mission(b"spatial\0ignored");
    assert!(matches!(mission.clans[0].body, ClanBody::Spatial { .. }));
    let row = system_player_sources(&mission).next().expect("spatial row");
    assert_eq!(row.clan_mode, 0);
    assert_eq!(row.script_resource, b"spatial");
}

#[test]
#[ignore = "requires licensed corpus in FPARKAN_CORPUS_PART1_ROOT"]
fn licensed_autodemo_player_rows() {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT")
        .expect("FPARKAN_CORPUS_PART1_ROOT is required");
    let bytes = std::fs::read(std::path::PathBuf::from(root).join("MISSIONS/Autodemo.00/data.tma"))
        .expect("AutoDemo TMA");
    let mission =
        decode_mission_payload(Arc::from(bytes), TmaProfile::Strict).expect("decode AutoDemo");
    let rows = system_player_sources(&mission).collect::<Vec<_>>();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows.iter().map(|row| row.clan_mode).collect::<Vec<_>>(),
        [2, 2]
    );
    assert_eq!(
        rows.iter()
            .map(|row| row.record_slot_count)
            .collect::<Vec<_>>(),
        [4, 4]
    );
    assert_eq!(rows[0].anchor_bits, [0x43fa_2492, 0x443b_f497]);
    assert_eq!(rows[1].anchor_bits, [0x4436_0000, 0x43e0_8000]);
    assert_eq!(
        rows.iter().map(|row| row.name.len()).collect::<Vec<_>>(),
        [6, 7]
    );
    assert!(rows
        .iter()
        .all(|row| !row.script_resource.is_empty() && !row.research_resource.is_empty()));
    assert!(mission.clans.iter().all(|clan| clan.raw_id == -1));
}
