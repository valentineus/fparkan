use super::*;
use crate::tests::{synthetic_model_asset, synthetic_node38};
use fparkan_assets::{AssetId, PreparedModel, PreparedVisual};
use fparkan_msh::animesh_scene::bounds::Res2BoundsHeader;
use fparkan_path::{normalize_relative, PathPolicy, ResourceName};
use fparkan_resource::ResourceKey;
use fparkan_x87::X87Stack;

mod position;

const ONE: u32 = 0x3f80_0000;

#[derive(Default)]
struct JointScene {
    calls: Vec<(u32, u32, [u32; 16], u8)>,
    fail: Option<u32>,
    change_world: bool,
}

impl SceneEventSlots for JointScene {
    type Backing = ();

    fn latch_children_17760(
        &mut self,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(Option<()>, u32), MshError> {
        Ok((Some(()), 3))
    }

    fn child_at(&self, _: (), index: u32) -> Option<u32> {
        [11, 12, 13].get(index as usize).copied()
    }

    fn child_joint(
        &mut self,
        child: u32,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        Ok(if child == 12 { 0 } else { 1 })
    }

    fn notify_child(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        mesh: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        assert_eq!(receiver, source);
        self.calls
            .push((receiver, kind, mesh.matrices[1].world, mesh.caches[1].valid));
        if self.fail == Some(kind) {
            return Err(MshError::InvalidGeometry("child callback failed".into()));
        }
        if self.change_world && kind == 5 && receiver == 13 {
            mesh.matrices[1].world[3] = 0x40c0_0000;
            mesh.matrices[1].world[7] = 0x4100_0000;
        }
        Ok(())
    }

    fn bounds_event(
        &mut self,
        _: BoundsEvent<'_>,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        panic!("unexpected bounds event")
    }
}

#[test]
fn detached_publication_uses_joint_callbacks_and_live_extent() {
    let (mut owner, _) = owner();
    let mut scene = JointScene {
        change_world: true,
        ..Default::default()
    };
    let mut matrix = [0; 16];
    for index in [0, 5, 10, 15] {
        matrix[index] = ONE;
    }
    matrix[3] = 0x4040_0000;
    matrix[7] = 0x4080_0000;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    owner
        .publish_detached_53b0(
            &mut scene,
            1,
            2,
            &matrix,
            &mut SceneArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                cell: &mut cell,
            },
        )
        .unwrap();
    assert_eq!(
        scene
            .calls
            .iter()
            .map(|c| (c.0, c.1, c.3))
            .collect::<Vec<_>>(),
        [(11, 4, 1), (13, 4, 1), (11, 5, 0), (13, 5, 0)]
    );
    assert_ne!(scene.calls[0].2, matrix);
    assert_eq!(scene.calls[2].2, matrix);
    let (mesh, extent) = owner.pose.view_with_extent();
    assert_eq!(mesh.matrices[1].model, matrix);
    assert_eq!(
        (mesh.matrices[1].world[3], mesh.matrices[1].world[7]),
        (0x40c0_0000, 0x4100_0000)
    );
    assert_eq!(*extent, 0x4120_0000);
}

#[test]
fn detached_publication_retains_writes_before_callback_failure() {
    for failure in [4, 5] {
        let (mut owner, _) = owner();
        let mut scene = JointScene {
            fail: Some(failure),
            ..Default::default()
        };
        let matrix = [0x4000_0000; 16];
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let mut cell = 0;
        assert!(owner
            .publish_detached_53b0(
                &mut scene,
                1,
                2,
                &matrix,
                &mut SceneArithmetic {
                    stack: &mut stack,
                    mxcsr: &mut mxcsr,
                    cell: &mut cell
                },
            )
            .is_err());
        let (mesh, extent) = owner.pose.view_with_extent();
        assert_eq!(*extent, 0);
        assert_eq!(mesh.matrices[1].world == matrix, failure == 5);
        assert_eq!(mesh.matrices[1].model == matrix, failure == 5);
        assert_eq!(mesh.caches[1].valid == 0, failure == 5);
        assert_eq!(scene.calls.last().unwrap().1, failure);
    }
}

#[test]
fn node_sphere_forwards_the_callers_options() {
    let (mut owner, assets) = owner();
    let mut events = Events::default();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let mut sphere = [0xdead_beef; 4];
    let error = owner
        .node_sphere_f3b0(
            &assets,
            ONE,
            &mut events,
            0xabcdef,
            0,
            2,
            &[0xfff, 0, 0, 0],
            &mut sphere,
            &mut arithmetic,
        )
        .unwrap_err();
    assert!(error.to_string().contains("bounds callback"));
    assert_eq!(sphere, [0xdead_beef; 4]);
    let eax = owner
        .node_sphere_f3b0(
            &assets,
            ONE,
            &mut events,
            0xabcdef,
            0,
            2,
            &[0xfff, 0, 0, 1],
            &mut sphere,
            &mut arithmetic,
        )
        .unwrap();
    assert_eq!(sphere[3], 0x4000_0000);
    assert_eq!(eax, GeometrySphereEax::Word(sphere[3]));
}

#[derive(Default)]
struct Events {
    notifications: Vec<u32>,
}

impl PoseEvents for Events {
    fn notify(
        &mut self,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        kind: u32,
        _: &[u32],
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.notifications.push(kind);
        Ok(())
    }
}

fn owner() -> (OwnerMesh, MissionAssets) {
    let mut model = synthetic_model_asset(&[
        synthetic_node38(0, u16::MAX, [true; 3]),
        synthetic_node38(0, 0, [false; 3]),
    ]);
    model.res2_bounds = Some(Res2BoundsHeader {
        corners: [[0; 3]; 8],
        extents: [0; 7],
    });
    model.slots[0].aabb_min = [0.0; 3];
    model.slots[0].aabb_max = [1.0; 3];
    model.slots[0].sphere_center = [1.0, 2.0, 3.0];
    model.slots[0].sphere_radius = 2.0;
    let id = AssetId::<PreparedModel>::new(1);
    let mut assets = MissionAssets::default();
    assets.models.push(PreparedModel {
        id,
        source: ResourceKey {
            archive: normalize_relative(b"test.rlb", PathPolicy::HostCompatible).unwrap(),
            name: ResourceName(b"test.msh".to_vec()),
            type_id: None,
        },
        validated: model,
        mesh_dependencies: Vec::new(),
    });
    let visual = PreparedVisual {
        id: AssetId::new(1),
        mesh: None,
        source_type: None,
        model_id: Some(id),
        wear_id: None,
        model_nodes: 2,
        model_slots: 1,
        model_batches: 0,
        material_count: 0,
        material_ids: Vec::new(),
        texture_ids: Vec::new(),
        texture_count: 0,
        lightmap_count: 0,
    };
    let mut owner = OwnerMesh::default();
    owner.append(&assets, Some(&visual), 0, None).unwrap();
    {
        let view = owner.pose.view();
        for (index, node) in view.matrices.iter_mut().enumerate() {
            node.world[3] = if index == 0 { ONE } else { 0x4080_0000 };
            node.world[7] = if index == 0 { 0x4000_0000 } else { 0x40a0_0000 };
            node.world[11] = if index == 0 { 0x4040_0000 } else { 0x40c0_0000 };
        }
        for cache in view.caches.iter_mut() {
            cache.valid = 1;
        }
        view.interpolation.dirty = 0;
        *view.world_dirty = 0;
    }
    (owner, assets)
}

#[test]
fn live_sphere_uses_node_slot_and_preserves_native_eax() {
    use fparkan_msh::animesh_scene::geometry::GeometrySphereEax;

    let (mut owner, assets) = owner();
    let mut events = Events::default();
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(ONE);
    let tags = stack.tags;
    let live_st0 = stack.st[0];
    let mut mxcsr = 0x1f80;
    let mut cell = 0x1234_5678;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let globals = ControlGlobals::new();
    let mut sphere = [0xdead_beef; 4];
    let eax = owner
        .impact_sphere_f3b0(
            &assets,
            ONE,
            &mut events,
            0xabcdef,
            0,
            &globals,
            &mut sphere,
            &mut arithmetic,
        )
        .unwrap();
    assert_eq!(sphere, [0x4000_0000, 0x4080_0000, 0x40c0_0000, 0x4000_0000]);
    assert_eq!(eax, GeometrySphereEax::Word(sphere[3]));
    let eax = owner
        .impact_sphere_f3b0(
            &assets,
            ONE,
            &mut events,
            0xabcdef,
            1,
            &globals,
            &mut sphere,
            &mut arithmetic,
        )
        .unwrap();
    assert_eq!(sphere, [0x4080_0000, 0x40a0_0000, 0x40c0_0000, 0]);
    assert_eq!(eax, GeometrySphereEax::Word(sphere[0]));
    assert!(events.notifications.is_empty());
    assert_eq!(arithmetic.stack.tags, tags);
    assert_eq!(arithmetic.stack.st[0], live_st0);
    assert_eq!((*arithmetic.mxcsr, *arithmetic.cell), (0x1f80, 0x1234_5678));
}

#[test]
fn live_node_corners_use_slot_or_matrix_translation() {
    let (mut owner, assets) = owner();
    let mut events = Events::default();
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(ONE);
    let tags = stack.tags;
    let mut mxcsr = 0x1f80;
    let mut cell = 0x1234_5678;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let globals = ControlGlobals::new();
    let mut corners = [[0xdead_beef; 3]; 8];
    owner
        .impact_corners_f760(
            &assets,
            ONE,
            &mut events,
            0xabcdef,
            0,
            &globals,
            &mut corners,
            &mut arithmetic,
        )
        .unwrap();
    assert_eq!(corners[0], [ONE, 0x4000_0000, 0x4040_0000]);
    assert_eq!(corners[7], [0x4000_0000, 0x4040_0000, 0x4080_0000]);
    owner
        .impact_corners_f760(
            &assets,
            ONE,
            &mut events,
            0xabcdef,
            1,
            &globals,
            &mut corners,
            &mut arithmetic,
        )
        .unwrap();
    assert_eq!(corners, [[0x4080_0000, 0x40a0_0000, 0x40c0_0000]; 8]);
    assert!(events.notifications.is_empty());
    assert_eq!(arithmetic.stack.tags, tags);
    assert_eq!((*arithmetic.mxcsr, *arithmetic.cell), (0x1f80, 0x1234_5678));
}

#[test]
fn dirty_pose_refreshes_before_reading_live_corners() {
    let (mut owner, assets) = owner();
    let globals = ControlGlobals::new();
    {
        let view = owner.pose.view();
        *view.world_dirty = 1;
    }
    let mut events = Events::default();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let mut corners = [[0; 3]; 8];
    owner
        .impact_corners_f760(
            &assets,
            ONE,
            &mut events,
            0xabcdef,
            0,
            &globals,
            &mut corners,
            &mut arithmetic,
        )
        .unwrap();
    assert_eq!(events.notifications, [4, 5]);
    assert_eq!(*owner.pose.view().world_dirty, 0);
    assert_eq!(corners[0], [0; 3]);
    assert_eq!(corners[7], [ONE; 3]);
}
