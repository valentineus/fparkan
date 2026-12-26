use super::*;
use crate::MissionAssets;
use fparkan_assets::AssetId;
use fparkan_msh::{
    animesh_pose::{assembly::OwnedPoseMesh, cache::PoseMatrixMesh},
    animesh_scene::bounds::Res2BoundsHeader,
};
use fparkan_path::{normalize_relative, PathPolicy, ResourceName};
use fparkan_resource::ResourceKey;
use fparkan_x87::X87Stack;

fn model(id: u64) -> PreparedModel {
    let mut nodes = vec![0; 3 * 38];
    for (row, (flags, parent)) in
        nodes
            .chunks_exact_mut(38)
            .zip([(0x0800_u16, u16::MAX), (0x0100, 0), (0x0200, 1)])
    {
        row[..2].copy_from_slice(&flags.to_le_bytes());
        row[2..4].copy_from_slice(&parent.to_le_bytes());
    }
    let corners = std::array::from_fn(|i| std::array::from_fn(|j| (i * 3 + j) as u32));
    let extents = [0x8000_0000, 1, 0x7f81_2345, 0xff80_0000, 4, 5, 6];
    PreparedModel {
        id: AssetId::new(id),
        source: ResourceKey {
            archive: normalize_relative(b"test.rlb", PathPolicy::HostCompatible).unwrap(),
            name: ResourceName(b"test.msh".to_vec()),
            type_id: None,
        },
        validated: ModelAsset {
            node_stride: 38,
            node_count: 3,
            nodes_raw: nodes,
            res2_bounds: Some(Res2BoundsHeader { corners, extents }),
            bounding_sphere_center: [f32::from_bits(0x8000_0000), 1.0, -2.0],
            bounding_sphere_radius: f32::from_bits(0x7fc1_2345),
            slots: Vec::new(),
            positions: Vec::new(),
            normals: None,
            uv0: None,
            uv1: None,
            type16_present: false,
            indices: Vec::new(),
            batches: Vec::new(),
            triangle_descriptors: None,
            node_names: None,
            hero_exit_points: Vec::new(),
            hallway: Default::default(),
            animation: None,
        },
        mesh_dependencies: Vec::new(),
    }
}

#[derive(Default)]
struct Events {
    queries: usize,
    supports: usize,
    provider: Option<u32>,
}

impl PoseEvents for Events {
    fn notify(
        &mut self,
        _mesh: &mut PoseMatrixMesh<'_>,
        _bounds: &mut MeshBounds,
        _kind: u32,
        _changed: &[u32],
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        panic!("empty pose cannot notify")
    }
}

impl BoundsEvents for Events {
    fn bounds_event(
        &mut self,
        event: BoundsEvent<'_>,
        _mesh: &mut PoseMatrixMesh<'_>,
        _bounds: &mut MeshBounds,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        match event {
            BoundsEvent::QueryIid17 => {
                self.queries += 1;
                Ok(self.provider)
            }
            BoundsEvent::SupportSphere {
                provider,
                mode,
                output,
            } => {
                assert_eq!((provider, mode), (7, 0));
                self.supports += 1;
                *output = [0, 0, 0, 0x4000_0000];
                Ok(None)
            }
            BoundsEvent::SceneState => Err(missing(0x17d60, "test scene state")),
            _ => panic!("unexpected bounds event"),
        }
    }
}

#[test]
fn initial_bounds_preserve_res2_and_sphere_bits() {
    let mut model = model(1);
    let header = model.validated.res2_bounds.clone().unwrap();
    let bounds = initial_bounds(&model).unwrap();
    assert_eq!(bounds.corners, header.corners);
    assert_eq!(bounds.extents, header.extents);
    assert_eq!(
        bounds.sphere,
        [0x8000_0000, 0x3f80_0000, 0xc000_0000, 0x7fc1_2345]
    );
    assert_eq!(bounds.filtered_corners, [[0; 3]; 8]);
    assert_eq!(bounds.filtered_sphere, [0; 4]);
    assert_eq!(bounds.dirty, 1);
    model.validated.res2_bounds = None;
    assert!(initial_bounds(&model).is_err());
}

#[test]
fn parts_use_first_global_node_and_preserve_mount_parent() {
    let assets = MissionAssets {
        models: vec![model(1), model(2)],
        ..MissionAssets::default()
    };
    let mut pose = OwnedPoseMesh::new();
    pose.append_pose_0a460(&assets.models[0].validated, 0, 0, None)
        .unwrap();
    pose.append_pose_0a460(&assets.models[1].validated, 1, 1, None)
        .unwrap();
    let models = [Some(0), Some(1)];
    let parts = [
        BoundsPart {
            component: 0,
            node: None,
        },
        BoundsPart {
            component: 1,
            node: Some(3),
        },
    ];
    let mut bounds = initial_bounds(&assets.models[0]).unwrap();
    let mut events = Events::default();
    let mut changed = [0; 5];
    let mut filtered = false;
    let mut matrix = MatrixAccess {
        mesh: pose.view(),
        assets: &assets,
        models: &models,
        changed: &mut changed,
        bounds: &mut bounds,
        events: &mut events,
        sample_scale: 0,
    };
    let mut access = BoundsAccess::new(&mut matrix, &parts, &mut filtered);
    assert_eq!(access.part(0).unwrap().node, None);
    assert_eq!(access.part(1).unwrap().node, Some(3));
    assert_eq!(access.node(3).unwrap().parent, Some(1));
    assert_eq!(access.node_flag_word(3), Some(0x0100));
    assert_eq!(access.node_flag_word(4), Some(0x0200));
    assert!(access.part(2).is_none());
    assert_eq!(access.root_sphere(true).unwrap(), [0; 4]);
    assert!(access.root_corners(true).is_err());

    access.matrix.mesh.interpolation.dirty = 0;
    *access.matrix.mesh.world_dirty = 0;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let error = access.update(&mut arithmetic).unwrap_err();
    assert!(error.to_string().contains("RVA 0x17d60"));
    assert_eq!(
        access.root_corners(true).unwrap()[0],
        [f32::MAX.to_bits(); 3]
    );
}

#[test]
fn clean_bounds_skip_query_and_dirty_bounds_complete_once() {
    let assets = MissionAssets::default();
    let mut pose = OwnedPoseMesh::new();
    let fill = 0xa5a5_a5a5;
    let mut bounds = MeshBounds {
        corners: [[fill; 3]; 8],
        filtered_corners: [[fill; 3]; 8],
        sphere: [fill; 4],
        filtered_sphere: [fill; 4],
        extents: [fill; 7],
        dirty: 0,
    };
    let original = bounds;
    let mut changed = [];
    let mut events = Events::default();
    let mut filtered = false;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let mut matrix = MatrixAccess {
        mesh: pose.view(),
        assets: &assets,
        models: &[],
        changed: &mut changed,
        bounds: &mut bounds,
        events: &mut events,
        sample_scale: 0,
    };
    let mut access = BoundsAccess::new(&mut matrix, &[], &mut filtered);
    access.update(&mut arithmetic).unwrap();
    assert_eq!(*access.bounds(), original);
    assert_eq!(access.matrix.events.queries, 0);
    assert!(!*access.filtered_ready);
    access.bounds_mut().dirty = 1;
    access.update(&mut arithmetic).unwrap();
    assert_eq!(access.bounds().dirty, 0);
    assert_eq!(access.matrix.events.queries, 1);
    assert!(*access.filtered_ready);
    let computed = *access.bounds();
    access.update(&mut arithmetic).unwrap();
    assert_eq!(*access.bounds(), computed);
    assert_eq!(access.matrix.events.queries, 1);
    assert!(*access.filtered_ready);

    access.matrix.events.provider = Some(7);
    access.bounds_mut().dirty = 1;
    access.update(&mut arithmetic).unwrap();
    assert_eq!(access.bounds().sphere, [0, 0, 0, 0x4000_0000]);
    assert_eq!(
        (access.matrix.events.queries, access.matrix.events.supports),
        (2, 1)
    );
    assert!(*access.filtered_ready);

    access.matrix.events.provider = Some(0);
    access.bounds_mut().dirty = 1;
    let corners = access.root_corners(true).unwrap();
    assert!(access.update(&mut arithmetic).is_err());
    assert_eq!(access.bounds().dirty, 1);
    assert_eq!(
        (access.matrix.events.queries, access.matrix.events.supports),
        (3, 1)
    );
    assert_eq!(access.root_corners(true).unwrap(), corners);
}
