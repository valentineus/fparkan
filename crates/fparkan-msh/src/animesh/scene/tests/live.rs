use super::*;

fn hex(word: &str) -> u32 {
    u32::from_str_radix(word, 16).unwrap()
}

fn matrix(words: &str) -> [u32; 16] {
    words
        .split(',')
        .map(hex)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

#[test]
#[ignore = "set FPARKAN_ANIMESH_SCENE_LIVE_REPLAY to the scene-transform-live.tsv capture"]
fn mesh_scene_notifications_match_live_copy() {
    let path = std::env::var_os("FPARKAN_ANIMESH_SCENE_LIVE_REPLAY").unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next().unwrap(),
        "seq\timage\towner\tscene\tmesh\tparent\tjoint\tlistener\tevent\tsender\tbroker_rva\trequest\tlocal_before\trelative_before\tworld_before\tready_before\tmesh_before\tmesh_flags_before\tsource_at_copy\tmesh_at_copy\tmesh_flags_at_copy\tlocal_after\trelative_after\tworld_after\tready_after\tmesh_after\tmesh_flags_after");
    let (mut rows, mut changed) = (0_u32, 0_u32);
    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 27);
        assert_eq!(fields[0].parse::<u32>().unwrap(), rows);
        let (scene, mesh, listener, event, sender, broker) = (
            hex(fields[3]),
            hex(fields[4]),
            hex(fields[7]),
            hex(fields[8]),
            hex(fields[9]),
            hex(fields[10]),
        );
        assert_eq!((event, listener, broker), (9, mesh.wrapping_add(4), 0x1be2));
        let source = matrix(fields[18]);
        let mut root = matrix(fields[16]);
        let before = root;
        let flags = hex(fields[17]);
        let mut dirty = (flags >> 8) as u8;
        let mut calls = 0;
        mesh_scene_changed_72bd(event, Some(scene), &mut root, &mut dirty, |id, selector| {
            assert_eq!((id, selector), (scene, 2));
            assert_eq!(sender, scene);
            calls += 1;
            // The getter's observed result at the copy boundary is the input.
            Ok(source)
        })
        .unwrap();
        assert_eq!(calls, 1, "row {rows}");
        assert_eq!(root, matrix(fields[19]), "copy {rows}");
        assert_eq!(root, matrix(fields[25]), "return {rows}");
        let final_flags = (flags & !0xff00) | (u32::from(dirty) << 8);
        assert_eq!(final_flags, hex(fields[20]), "copy flags {rows}");
        assert_eq!(final_flags, hex(fields[26]), "return flags {rows}");
        changed += u32::from(before != root || flags != final_flags);
        rows += 1;
    }
    assert!(rows > 0 && changed > 0);
    eprintln!("matched {rows} AniMesh scene notifications ({changed} changed)");
}
