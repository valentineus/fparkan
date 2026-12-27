use super::*;
use crate::tests::{synthetic_model_asset, synthetic_node38};
use crate::MissionAssets;
use fparkan_assets::{AssetId, PreparedModel};
use fparkan_msh::{animesh_pose::assembly::OwnedPoseMesh, animesh_scene::bounds::MeshBounds};
use fparkan_path::{normalize_relative, PathPolicy, ResourceName};
use fparkan_resource::ResourceKey;

mod live;

struct Events;

impl PoseEvents for Events {
    fn notify(
        &mut self,
        _: &mut fparkan_msh::animesh_pose::cache::PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: u32,
        _: &[u32],
        _: &mut fparkan_msh::animesh_scene::setter::SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        panic!("reading a scanner node cannot refresh the pose")
    }
}

fn model(id: u64, count: usize) -> PreparedModel {
    let nodes = (0..count)
        .map(|index| synthetic_node38((id as u16) << 8, index as u16, [true; 3]))
        .collect::<Vec<_>>();
    PreparedModel {
        id: AssetId::new(id),
        source: ResourceKey {
            archive: normalize_relative(b"test.rlb", PathPolicy::HostCompatible).unwrap(),
            name: ResourceName(b"test.msh".to_vec()),
            type_id: None,
        },
        validated: synthetic_model_asset(&nodes),
        mesh_dependencies: Vec::new(),
    }
}

#[test]
fn global_ordinals_read_the_live_component_and_node_fields() {
    let assets = MissionAssets {
        models: vec![model(1, 3), model(2, 2)],
        ..MissionAssets::default()
    };
    let mut pose = OwnedPoseMesh::new();
    pose.append_pose_0a460(&assets.models[1].validated, 0, 0, None)
        .unwrap();
    pose.append_pose_0a460(&assets.models[0].validated, 2, 1, None)
        .unwrap();
    let mesh = pose.view();
    mesh.properties[1].state.visible_stage = 2;
    mesh.properties[2].state.visible_stage = u32::MAX - 1;
    mesh.caches[1].flags = 4;
    mesh.properties[1].hidden = 1;
    mesh.properties[1].flags_upper = [0x12, 0x34, 0x56];
    mesh.visible
        .rebuild_visible_nodes_93c0(mesh.properties.iter().map(|node| node.hidden))
        .unwrap();
    assert_eq!(mesh.visible.active().len(), 3);
    mesh.matrices[1].world[3] = 0x8000_0000;
    mesh.matrices[2].world[3] = 0x7fc1_2345;
    let mut bounds = MeshBounds {
        corners: [[0; 3]; 8],
        filtered_corners: [[0; 3]; 8],
        sphere: [0; 4],
        filtered_sphere: [0; 4],
        extents: [0; 7],
        dirty: 0,
    };
    let mut events = Events;
    let mut changed = [0; 3];
    let mut access = MatrixAccess {
        mesh,
        assets: &assets,
        models: &[Some(1), None, Some(0)],
        changed: &mut changed,
        bounds: &mut bounds,
        events: &mut events,
        sample_scale: 0,
    };
    assert_eq!(access.node_count(), 4);
    let first = access.node(1).unwrap();
    let second = access.node(2).unwrap();
    assert_eq!((first.node, second.node), (NodeId(1), NodeId(1)));
    assert!(std::ptr::eq(first.model, &assets.models[1].validated));
    assert!(std::ptr::eq(second.model, &assets.models[0].validated));
    assert_eq!((first.stage, second.stage), (2, -2));
    assert_eq!(first.flags14, 0x5634_1204);
    assert_eq!(first.world.unwrap()[3], 0x8000_0000);
    assert_eq!(second.world.unwrap()[3], 0x7fc1_2345);
    assert!(std::ptr::eq(
        first.world.unwrap(),
        &access.mesh.matrices[1].world
    ));
    assert!(access.node(4).is_err());
    access.mesh.properties[1].state.visible_stage = 7;
    access.mesh.matrices[1].world[3] = 42;
    assert_eq!(access.node(1).unwrap().stage, 7);
    assert_eq!(access.node(1).unwrap().world.unwrap()[3], 42);
    access.models = &[Some(1), None, None];
    assert!(access
        .node(2)
        .err()
        .unwrap()
        .to_string()
        .contains("component model"));
    access.models = &[Some(1), None, Some(99)];
    assert!(access.node(2).is_err());
}
