use super::*;

mod native;
mod replay;

fn model(rows: &[(u16, u16)], names: Option<&[&str]>) -> ModelAsset {
    let mut raw = vec![0; rows.len() * 38];
    for (row, &(flags, parent)) in raw.chunks_exact_mut(38).zip(rows) {
        row[..2].copy_from_slice(&flags.to_le_bytes());
        row[2..4].copy_from_slice(&parent.to_le_bytes());
    }
    ModelAsset {
        node_stride: 38,
        node_count: rows.len(),
        nodes_raw: raw,
        res2_bounds: None,
        bounding_sphere_center: [0.0; 3],
        bounding_sphere_radius: 0.0,
        slots: Vec::new(),
        positions: Vec::new(),
        normals: None,
        uv0: None,
        uv1: None,
        type16_present: false,
        indices: Vec::new(),
        batches: Vec::new(),
        triangle_descriptors: None,
        node_names: names.map(|names| names.iter().map(|name| Some((*name).to_owned())).collect()),
        hero_exit_points: Vec::new(),
        hallway: Default::default(),
        animation: None,
    }
}

#[test]
fn constructor_and_views_share_the_owned_fields() {
    let mut owned = OwnedPoseMesh::new();
    assert_eq!(owned.scale_words(), (0, [ONE; 3]));
    {
        let (view, extent) = owned.view_with_extent();
        assert_eq!(*view.root_world, IDENTITY);
        assert_eq!(*view.world_dirty, 1);
        assert_eq!(
            *view.interpolation,
            PoseInterpolation {
                phase_words: [[0; 2]; 2],
                alpha: 0,
                weight: ONE,
                dirty: 1,
            }
        );
        assert!(view.matrices.is_empty());
        assert!(view.visible.active().is_empty());
        assert_eq!(*extent, 0);
        *extent = 0x12345678;
        view.root_world[3] = 0x87654321;
        view.interpolation.alpha = 0x3f000000;
    }
    let (enabled, scale) = owned.scale_parts_mut();
    *enabled = 0x80;
    *scale = [0x80000000, 1, 0x7fc12345];
    let (view, extent) = owned.view_with_extent();
    assert_eq!(*extent, 0x12345678);
    assert_eq!(view.root_world[3], 0x87654321);
    assert_eq!(view.interpolation.alpha, 0x3f000000);
    assert_eq!(view.scale, Some([0x80000000, 1, 0x7fc12345]));
}

#[test]
fn append_rebases_exto_and_keeps_live_prefix() {
    let root = model(
        &[(0x0800, u16::MAX), (0, 0), (0x0800, 1)],
        Some(&["central_body", "mount", "child"]),
    );
    let extension = model(
        &[(0, u16::MAX), (0x0800, 0), (0, u16::MAX), (0x0800, 1)],
        None,
    );
    let mut owned = OwnedPoseMesh::new();
    owned.append_pose_0a460(&root, 0, 0, None).unwrap();
    {
        let view = owned.view();
        assert_eq!(
            view.properties.iter().map(|p| p.parent).collect::<Vec<_>>(),
            [u32::MAX, 0, 1]
        );
        assert_eq!(
            view.caches.iter().map(|c| c.flags).collect::<Vec<_>>(),
            [1, 0, 1]
        );
        assert_eq!(view.properties[0].flags_upper, [0, 0, 1]);
        view.matrices[1].world[3] = 0x12345678;
        view.phases[1].alpha = 0x3e800000;
        view.caches[1].valid = 0xa5;
        view.properties[1].hidden = 1;
        view.interpolation.dirty = 0;
        *view.world_dirty = 0;
    }
    let prefix = {
        let v = owned.view();
        (
            v.matrices.to_vec(),
            v.properties.to_vec(),
            v.phases.to_vec(),
            v.caches.to_vec(),
        )
    };
    owned
        .append_pose_0a460(&extension, 7, 1, Some("mount_central_joint"))
        .unwrap();
    let view = owned.view();
    assert_eq!(
        (
            &view.matrices[..3],
            &view.properties[..3],
            &view.phases[..3],
            &view.caches[..3]
        ),
        (
            prefix.0.as_slice(),
            prefix.1.as_slice(),
            prefix.2.as_slice(),
            prefix.3.as_slice()
        )
    );
    assert_eq!(
        view.matrices[3..]
            .iter()
            .map(|m| (m.component, m.authored_node))
            .collect::<Vec<_>>(),
        [(7, 1), (7, 2), (7, 3)]
    );
    assert_eq!(
        view.properties[3..]
            .iter()
            .map(|p| p.parent)
            .collect::<Vec<_>>(),
        [1, 1, 3]
    );
    assert_eq!(
        view.caches[3..].iter().map(|c| c.flags).collect::<Vec<_>>(),
        [1, 0, 1]
    );
    assert_eq!(view.properties[3].flags_upper, [0, 0, 1]);
    assert_eq!(view.visible.active(), [0, 2, 3, 4, 5]);
    assert_eq!((view.interpolation.dirty, *view.world_dirty), (1, 1));
}

#[test]
fn name_gate_is_case_sensitive_and_stops_at_nul() {
    let root = model(&[(0, u16::MAX)], None);
    let ext = model(&[(0, 0), (0x0800, 0)], None);
    for (name, expected) in [
        ("central", 1),
        ("Central", 0),
        ("joint\0central", 0),
        ("xcentraly", 1),
    ] {
        let mut owned = OwnedPoseMesh::new();
        owned.append_pose_0a460(&root, 0, 0, None).unwrap();
        owned.append_pose_0a460(&ext, 2, 0, Some(name)).unwrap();
        assert_eq!(owned.view().caches[1].flags, expected, "{name:?}");
    }
}

#[test]
fn empty_exto_still_dirties_and_rebuilds_and_bad_metadata_is_rejected() {
    let root = model(&[(0, u16::MAX)], None);
    let ext = model(&[(0, 0)], None);
    let mut owned = OwnedPoseMesh::new();
    owned.append_pose_0a460(&root, 0, 0, None).unwrap();
    {
        let view = owned.view();
        view.interpolation.dirty = 0;
        *view.world_dirty = 0;
    }
    owned.append_pose_0a460(&ext, 5, u32::MAX, None).unwrap();
    let view = owned.view();
    assert_eq!(
        (
            view.matrices.len(),
            view.interpolation.dirty,
            *view.world_dirty
        ),
        (1, 1, 1)
    );
    let mut bad = ext;
    bad.nodes_raw.pop();
    assert!(owned.append_pose_0a460(&bad, 5, 0, None).is_err());
    assert_eq!(owned.view().matrices.len(), 1);
}
