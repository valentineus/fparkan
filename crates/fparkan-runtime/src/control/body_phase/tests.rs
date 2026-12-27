use super::*;
use fparkan_assets::{decode_nres_payload, AssetId};
use fparkan_msh::{
    animesh_scene::{
        mesh_scene_changed_72bd, scene_matrix_2470, SceneMatrixRequest, SceneMatrixSource,
    },
    decode_msh, validate_msh,
};
use fparkan_path::{normalize_relative, PathPolicy};
use fparkan_resource::{resource_name, ResourceKey};
use std::sync::Arc;

mod live;

const ONE: u32 = 0x3f80_0000;
const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

// A small MSH with two authored nodes and distinct raw animation keys.
fn prepared_model() -> PreparedModel {
    let mut nodes = [0_u8; 76];
    nodes[4..6].copy_from_slice(&u16::MAX.to_le_bytes());
    nodes[42..44].copy_from_slice(&u16::MAX.to_le_bytes());
    nodes[44..46].copy_from_slice(&1_u16.to_le_bytes());
    let mut keys = Vec::new();
    for position in [[ONE, 0, 0], [0x4000_0000, 0xc040_0000, 0x4080_0000]] {
        for word in position.into_iter().chain([0]) {
            keys.extend_from_slice(&word.to_le_bytes());
        }
        for word in [32767_i16, 0, 0, 0] {
            keys.extend_from_slice(&word.to_le_bytes());
        }
    }
    prepared_model_from_streams(&nodes, &keys, &[], 0)
}

// Decode the raw key records through the same public MSH reader used for assets.
fn prepared_model_from_streams(
    nodes: &[u8],
    keys: &[u8],
    frame_map: &[u8],
    frame_count: u32,
) -> PreparedModel {
    let slots = [0_u8; 0x8c];
    let entries: [(u32, u32, u32, &[u8], &[u8]); 7] = [
        (1, 38, 0, b"Res1", nodes),
        (2, 0, 0, b"Res2", &slots),
        (3, 0, 0, b"Res3", &[]),
        (6, 0, 0, b"Res6", &[]),
        (13, 0, 0, b"Res13", &[]),
        (8, 0, 0, b"Res8", keys),
        (19, 0, frame_count, b"Res19", frame_map),
    ];
    let mut archive = vec![0; 16];
    let mut offsets = Vec::new();
    for (_, _, _, _, payload) in &entries {
        offsets.push(archive.len() as u32);
        archive.extend_from_slice(payload);
        archive.resize(archive.len().next_multiple_of(8), 0);
    }
    let mut order: Vec<_> = (0..entries.len()).collect();
    order.sort_by_key(|&index| entries[index].3);
    for (index, &(kind, stride, attr2, name, payload)) in entries.iter().enumerate() {
        for word in [kind, 0, attr2, payload.len() as u32, stride] {
            archive.extend_from_slice(&word.to_le_bytes());
        }
        let mut name_bytes = [0; 36];
        name_bytes[..name.len()].copy_from_slice(name);
        archive.extend_from_slice(&name_bytes);
        archive.extend_from_slice(&offsets[index].to_le_bytes());
        archive.extend_from_slice(&(order[index] as u32).to_le_bytes());
    }
    archive[0..4].copy_from_slice(b"NRes");
    archive[4..8].copy_from_slice(&0x100_u32.to_le_bytes());
    archive[8..12].copy_from_slice(&(entries.len() as u32).to_le_bytes());
    let size = archive.len() as u32;
    archive[12..16].copy_from_slice(&size.to_le_bytes());
    let document = decode_nres_payload(Arc::from(archive)).unwrap();
    let validated = validate_msh(&decode_msh(&document).unwrap()).unwrap();
    assert!(validated.pose_source().is_some());
    PreparedModel {
        id: AssetId::new(1),
        source: ResourceKey {
            archive: normalize_relative(b"fixture.rlb", PathPolicy::StrictLegacy).unwrap(),
            name: resource_name(b"fixture.msh"),
            type_id: None,
        },
        validated,
        mesh_dependencies: Vec::new(),
    }
}

fn state() -> OwnerPhaseState {
    OwnerPhaseState {
        mesh_attached: true,
        start: 0,
        duration: ONE,
        old_weight: 0,
        new_weight: ONE,
        phase_base: 0x4040_0000,
        phase_scale: 0x4000_0000,
        last_offset: [0, 0, 0x3f00_0000],
        cached_delta: [0, 0, 0x4080_0000],
        phase_enabled: 1,
        phase_blocked: 0,
        pose: fparkan_x87::control::pose::interpolation::PoseInterpolationState {
            flags: 0,
            old_pivot: [0; 3],
            new_pivot: [0; 3],
            relative: [ONE, 0, 0, 0],
            previous: [ONE, 0, 0, 0],
            current: [ONE, 0, 0, 0],
            prior: IDENTITY,
            base: IDENTITY,
            published: [0; 16],
        },
    }
}

struct Host {
    sample: OwnedPoseMesh,
    pivot: Option<OwnedPoseMesh>,
    model: PreparedModel,
    scene: SceneTransform,
    events: Vec<&'static str>,
    fail_notify: bool,
    rate: u32,
    phase: u32,
}

impl Host {
    fn new() -> Self {
        let model = prepared_model();
        let mut sample = OwnedPoseMesh::new();
        sample
            .append_pose_0a460(&model.validated, 0, 0, None)
            .unwrap();
        {
            let view = sample.view();
            view.interpolation.phase_words = [[0, ONE]; 2];
            view.interpolation.dirty = 0;
            *view.root_world = [0x1234_5678; 16];
            *view.world_dirty = 0;
            for cache in view.caches {
                cache.valid = 0xa5;
            }
        }
        let mut pivot = OwnedPoseMesh::new();
        pivot
            .append_pose_0a460(&model.validated, 1, 0, None)
            .unwrap();
        let (enabled, scale) = pivot.scale_parts_mut();
        *enabled = 1;
        *scale = [0x4000_0000, 0x3f00_0000, 0xbf80_0000];
        pivot.view().interpolation.phase_words = [[ONE; 2]; 2];
        Self {
            sample,
            pivot: Some(pivot),
            model,
            scene: SceneTransform {
                parent: None,
                joint: -1,
                provider: None,
                local: [0; 16],
                relative: [0; 16],
                world: [0; 16],
                local_ready: 0,
                relative_ready: 0,
                world_ready: 1,
            },
            events: Vec::new(),
            fail_notify: false,
            rate: 0,
            phase: 0,
        }
    }
}

struct Calls<'a> {
    events: &'a mut Vec<&'static str>,
    fail_notify: bool,
    matrix: &'a [u32; 16],
    mesh: &'a mut OwnedPoseMesh,
}

impl SceneSetHost for Calls<'_> {
    fn input_matrix(&self, id: u32) -> Option<&[u32; 16]> {
        (id == 0x200).then_some(self.matrix)
    }

    fn source_138(&self) -> Option<u32> {
        Some(0x44)
    }

    fn child_count_14(&self) -> i32 {
        0
    }

    fn child_at_10(&self, _: usize) -> Option<u32> {
        None
    }

    fn notify(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        assert_eq!((receiver, source), (0x44, 0x44));
        self.events.push(match kind {
            8 => "before",
            9 => "after",
            _ => panic!("unexpected notification {kind}"),
        });
        if self.fail_notify {
            return Err(MshError::InvalidGeometry(
                "test notification failure".into(),
            ));
        }
        let view = self.mesh.view();
        mesh_scene_changed_72bd(
            kind,
            Some(source),
            view.root_world,
            view.world_dirty,
            |id, selector| {
                assert_eq!(id, source);
                let mut output = None;
                scene_matrix_2470(
                    scene,
                    selector,
                    &mut output,
                    arithmetic.mxcsr,
                    arithmetic.stack,
                    |_, _, _, _, _| panic!("no parent or joint"),
                )?;
                Ok(*scene.matrix(output.unwrap()))
            },
        )
    }

    fn invalidate_child(
        &mut self,
        _: u32,
        _: &mut SceneTransform,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        panic!("no children")
    }

    fn query(
        &mut self,
        _: SceneMatrixRequest,
        _: &mut SceneTransform,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<SceneMatrixSource, MshError> {
        panic!("no parent or joint")
    }
}

impl BodyPhaseHost for Host {
    type SceneCalls<'a> = Calls<'a>;

    fn sample_mesh(&mut self) -> Result<&mut OwnedPoseMesh, MshError> {
        self.events.push("sample");
        Ok(&mut self.sample)
    }

    fn pivot_mesh(&mut self) -> Result<(&mut OwnedPoseMesh, &PreparedModel), MshError> {
        self.events.push("pivot");
        Ok((self.pivot.as_mut().unwrap_or(&mut self.sample), &self.model))
    }

    fn scene_for_publication<'a>(
        &'a mut self,
        matrix: &'a [u32; 16],
    ) -> Result<BodyPhaseScene<'a, Calls<'a>>, MshError> {
        self.events.push("scene");
        Ok(BodyPhaseScene {
            scene: &mut self.scene,
            input_id: NonZeroU32::new(0x200).unwrap(),
            calls: Calls {
                events: &mut self.events,
                fail_notify: self.fail_notify,
                matrix,
                mesh: &mut self.sample,
            },
        })
    }

    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, MshError> {
        self.events.push("device");
        Ok(Some(PhaseDevice {
            flags: 0,
            divisor: 0x4000_0000,
            rate: &mut self.rate,
            phase: &mut self.phase,
        }))
    }
}

fn update(state: &mut OwnerPhaseState, host: &mut Host) -> Result<(), MshError> {
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0x1122_3344;
    update_body_phase_59a0(state, 0x3f00_0000, &mut stack, &mut mxcsr, &mut cell, host)
}

#[test]
fn publishes_selected_root_with_scale_then_resolves_device() {
    let mut host = Host::new();
    let mut state = state();
    update(&mut state, &mut host).unwrap();
    assert_eq!(
        host.events,
        ["sample", "pivot", "scene", "before", "after", "device"]
    );
    assert_eq!(
        [
            state.pose.published[3],
            state.pose.published[7],
            state.pose.published[11]
        ],
        [0x4080_0000, 0xbfc0_0000, 0xc080_0000]
    );
    assert_eq!(host.scene.world, state.pose.published);
    assert_eq!(host.rate, 0xbf40_0000);
    assert_eq!(host.phase, 0x4000_0000);
    let mesh = host.sample.view();
    assert_eq!(mesh.interpolation.alpha, 0x3f00_0000);
    assert_eq!(mesh.interpolation.weight, ONE);
    assert_eq!(mesh.interpolation.dirty, 1);
    assert!(mesh.caches.iter().all(|cache| cache.valid == 0));
    assert_eq!(*mesh.root_world, state.pose.published);
    assert_eq!(*mesh.world_dirty, 1);
    for cache in mesh.caches {
        cache.valid = 0xa5;
    }
    *mesh.root_world = [0x1234_5678; 16];
    *mesh.world_dirty = 0;
    host.events.clear();
    update(&mut state, &mut host).unwrap();
    assert_eq!(host.events, ["sample", "pivot", "scene", "device"]);
    let mesh = host.sample.view();
    assert!(mesh.caches.iter().all(|cache| cache.valid == 0xa5));
    assert_eq!(*mesh.root_world, [0x1234_5678; 16]);
    assert_eq!(*mesh.world_dirty, 0);
}

#[test]
fn later_failure_keeps_sample_and_prevents_device_resolution() {
    let mut host = Host::new();
    host.fail_notify = true;
    let mut state = state();
    assert!(update(&mut state, &mut host).is_err());
    assert_eq!(host.events, ["sample", "pivot", "scene", "before"]);
    assert_eq!(host.scene.world, [0; 16]);
    assert_ne!(state.pose.published, [0; 16]);
    let mesh = host.sample.view();
    assert_eq!(mesh.interpolation.alpha, 0x3f00_0000);
    assert_eq!(*mesh.root_world, [0x1234_5678; 16]);
    assert_eq!(*mesh.world_dirty, 0);
}

#[test]
fn missing_source_is_checked_only_on_the_pivot_branch() {
    let mut host = Host::new();
    host.model.validated.animation = None;
    let mut state = state();
    assert!(update(&mut state, &mut host)
        .unwrap_err()
        .to_string()
        .contains("0x5df0"));
    assert_eq!(host.events, ["sample", "pivot"]);
    assert_eq!(host.sample.view().interpolation.alpha, 0x3f00_0000);
    host.events.clear();
    state.pose.flags = 0x1_0000;
    update(&mut state, &mut host).unwrap();
    assert_eq!(
        host.events,
        ["sample", "scene", "before", "after", "device"]
    );
}

mod phase_device;
