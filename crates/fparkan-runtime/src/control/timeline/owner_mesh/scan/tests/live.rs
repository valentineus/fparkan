//! Replay the captured post-pose scanner inputs against the two GOG models.

use super::*;
use fparkan_msh::animesh_scene::{
    collision_ray::{
        node_sphere_15b60, scan_mesh_7e90, sphere_scale_active_0e3e0, MeshScanBatchEvent,
        MeshScanNodeEvent, MeshScanTriangleEvent, MeshScanVisitor, NodeSphereQuery,
    },
    setter::SceneArithmetic,
};
use fparkan_x87::X87Stack;
use std::path::{Path, PathBuf};

fn word(value: &str) -> u32 {
    u32::from_str_radix(value, 16).unwrap()
}

fn words<const N: usize>(values: &[&str]) -> [u32; N] {
    let values: [&str; N] = values.try_into().unwrap();
    values.map(word)
}

fn load_model(root: &Path, archive: &str, name: &[u8], id: u64) -> PreparedModel {
    use fparkan_nres::{decode, ReadProfile};
    let library = decode(
        std::fs::read(root.join(archive)).unwrap().into(),
        ReadProfile::Compatible,
    )
    .unwrap();
    let payload = library.payload(library.find_bytes(name).unwrap()).unwrap();
    let document = decode(payload.into(), ReadProfile::Compatible).unwrap();
    PreparedModel {
        id: AssetId::new(id),
        source: ResourceKey {
            archive: normalize_relative(archive.as_bytes(), PathPolicy::HostCompatible).unwrap(),
            name: ResourceName(name.to_vec()),
            type_id: None,
        },
        validated: fparkan_msh::validate_msh(&fparkan_msh::decode_msh(&document).unwrap()).unwrap(),
        mesh_dependencies: Vec::new(),
    }
}

struct Visitor {
    query: NodeSphereQuery,
    visited: Vec<u32>,
}

impl<'a, N: PoseEvents + ?Sized> MeshScanVisitor<MatrixAccess<'a, N>> for Visitor {
    fn node(
        &mut self,
        host: &mut MatrixAccess<'a, N>,
        event: MeshScanNodeEvent,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        self.visited.push(event.ordinal);
        node_sphere_15b60(host, event, &self.query, arithmetic.stack).map(u32::from)
    }

    fn batch(
        &mut self,
        _: &mut MatrixAccess<'a, N>,
        event: MeshScanBatchEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        panic!("captured ray unexpectedly reached batch {event:?}")
    }

    fn triangle(
        &mut self,
        _: &mut MatrixAccess<'a, N>,
        event: MeshScanTriangleEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        panic!("captured ray unexpectedly reached triangle {event:?}")
    }
}

#[test]
#[ignore = "requires the saved AutoDemo ray and two local GOG MSH resources"]
fn captured_building_nodes_scan_through_the_live_projection() {
    let capture = std::fs::read_to_string(
        std::env::var_os("FPARKAN_ANIMESH_COLLISION_REPLAY").expect("building capture"),
    )
    .unwrap();
    let rows: Vec<Vec<_>> = capture
        .lines()
        .map(|line| line.split_ascii_whitespace().collect())
        .collect();
    let row = |prefix: &[&str]| {
        let mut matching = rows.iter().filter(|row| row.starts_with(prefix));
        let result = &matching.next().unwrap()[prefix.len()..];
        assert!(matching.next().is_none());
        result
    };
    let root = PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root"));
    let assets = MissionAssets {
        models: vec![
            load_model(&root, "fortif.rlb", b"fr_l_plant.msh", 1),
            load_model(&root, "parts.rlb", b"u_all_def_a_01.msh", 2),
        ],
        ..MissionAssets::default()
    };
    let mut pose = OwnedPoseMesh::new();
    pose.append_pose_0a460(&assets.models[0].validated, 0, 0, None)
        .unwrap();
    pose.append_pose_0a460(&assets.models[1].validated, 1, 1, None)
        .unwrap();
    let mesh = pose.view();
    assert_eq!(mesh.matrices.len(), 32);
    let mut expected_visits = Vec::new();
    let mut seen = [false; 32];
    for fields in rows.iter().filter(|fields| fields.first() == Some(&"node")) {
        let index: usize = fields[1].parse().unwrap();
        assert!(
            !std::mem::replace(&mut seen[index], true),
            "duplicate node {index}"
        );
        let group: u32 = fields[2].parse().unwrap();
        let authored = word(fields[3]);
        let stage = word(fields[4]);
        let flags = word(fields[5]).to_le_bytes();
        assert_eq!(
            (
                mesh.matrices[index].component,
                mesh.matrices[index].authored_node
            ),
            (group, authored)
        );
        mesh.properties[index].state.visible_stage = stage;
        mesh.properties[index]
            .flags_upper
            .copy_from_slice(&flags[1..]);
        mesh.caches[index].flags = flags[0];
        if word(fields[6]) != 0 {
            assert_eq!(fields.len(), 27);
            mesh.matrices[index].world = words(&fields[11..27]);
            expected_visits.push(index as u32);
        } else {
            assert_eq!(fields.len(), 7);
        }
    }
    assert!(seen.into_iter().all(|node| node));
    assert_eq!(expected_visits.len(), 30);
    let mut bounds = fparkan_msh::animesh_scene::bounds::MeshBounds {
        corners: [[0; 3]; 8],
        filtered_corners: [[0; 3]; 8],
        sphere: [0; 4],
        filtered_sphere: [0; 4],
        extents: [0; 7],
        dirty: 0,
    };
    let mut changed = [0; 32];
    let mut events = Events;
    let mut access = MatrixAccess {
        mesh,
        assets: &assets,
        models: &[Some(0), Some(1)],
        changed: &mut changed,
        bounds: &mut bounds,
        events: &mut events,
        sample_scale: 0,
    };
    let fp = row(&["fpu", "pre"]);
    assert_eq!(fp.len(), 11);
    assert_eq!(word(fp[0]), 0x007f);
    let mut stack = X87Stack {
        status: word(fp[1]) as u16,
        tags: word(fp[2]) as u16,
        st: std::array::from_fn(|slot| {
            let encoded = fp[slot + 3];
            assert_eq!(encoded.len(), 20);
            std::array::from_fn(|i| u8::from_str_radix(&encoded[i * 2..i * 2 + 2], 16).unwrap())
        }),
    };
    let ray = row(&["ray", "2"]);
    let header = row(&["mesh"]);
    let scale = words(&header[7..10]);
    let mut visitor = Visitor {
        query: NodeSphereQuery {
            scale,
            scale_active: sphere_scale_active_0e3e0(scale, &mut stack),
            origin: words(&ray[4..7]),
            axis: word(ray[3]) & !0xc,
        },
        visited: Vec::new(),
    };
    let mut mxcsr = word(header[6]);
    let mut cell = u32::MAX;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    assert_eq!(
        scan_mesh_7e90(
            &mut access,
            &mut visitor,
            &words(&ray[7..15]),
            &mut arithmetic
        )
        .unwrap(),
        word(ray[33])
    );
    assert_eq!(visitor.visited, expected_visits);
    let post = row(&["fpu", "post"]);
    assert_eq!(post.len(), 11);
    assert_eq!(word(post[0]), 0x007f);
    assert_eq!(
        (arithmetic.stack.status, arithmetic.stack.tags),
        (word(post[1]) as u16, word(post[2]) as u16)
    );
    for (slot, encoded) in arithmetic.stack.st.iter().zip(&post[3..]) {
        assert_eq!(encoded.len(), 20);
        assert_eq!(
            *slot,
            std::array::from_fn(|i| u8::from_str_radix(&encoded[i * 2..i * 2 + 2], 16).unwrap())
        );
    }
    assert_eq!((mxcsr, cell), (word(header[6]), u32::MAX));
}
