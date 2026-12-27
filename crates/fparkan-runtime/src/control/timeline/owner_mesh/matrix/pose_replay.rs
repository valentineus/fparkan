//! Replay the Control owner's native pose inputs, then scan that same owner.

use super::{MatrixAccess, PoseEvents};
use crate::{control::timeline::owner_mesh::bounds::initial_bounds, MissionAssets};
use fparkan_assets::{AssetId, PreparedModel};
use fparkan_msh::{
    animesh_pose::{
        cache::{PoseMatrixMesh, PoseMatrixNode},
        NodePosePhase, PoseInterpolation, PoseNodeCache,
    },
    animesh_scene::{
        bounds::MeshBounds,
        collision_ray::{
            scan_mesh_7e90, MeshScanBatchEvent, MeshScanHost, MeshScanNodeEvent,
            MeshScanTriangleEvent, MeshScanVisitor,
        },
        setter::SceneArithmetic,
    },
    MshError, NodeId, RuntimeNodeProperties, VisibleNodeTable,
};
use fparkan_path::{normalize_relative, PathPolicy, ResourceName};
use fparkan_resource::ResourceKey;
use fparkan_x87::X87Stack;
use std::path::{Path, PathBuf};

const WORDS: usize = 0x130 / 4;
const NODES: usize = 33;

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

fn words(line: &str, tag: &str) -> Vec<u32> {
    let mut fields = line.split_ascii_whitespace();
    assert_eq!(fields.next(), Some(tag));
    fields
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect()
}

fn matrix(row: &[u32; WORDS], offset: usize) -> [u32; 16] {
    row[offset / 4..offset / 4 + 16].try_into().unwrap()
}

fn node(row: &[u32; WORDS]) -> PoseMatrixNode {
    PoseMatrixNode {
        component: row[0],
        authored_node: row[2],
        sampled_phases: row[0x11c / 4..0x124 / 4].try_into().unwrap(),
        local: matrix(row, 0xa0),
        model: matrix(row, 0x60),
        world: matrix(row, 0x20),
        world_quaternions: [
            row[0xe0 / 4..0xf0 / 4].try_into().unwrap(),
            row[0xf0 / 4..0x100 / 4].try_into().unwrap(),
        ],
    }
}

fn properties(row: &[u32; WORDS]) -> RuntimeNodeProperties {
    let [_, high, middle, upper] = row[0x14 / 4].to_le_bytes();
    let [_, hidden, own_phases, world_rotation] = row[0x110 / 4].to_le_bytes();
    RuntimeNodeProperties {
        parent: row[0x18 / 4],
        flags_upper: [high, middle, upper],
        hidden,
        own_phases,
        world_rotation,
        state: fparkan_msh::MeshNodeState {
            visible_stage: row[0x1c / 4],
            type1_value_bits: row[0x124 / 4],
        },
    }
}

fn phase(row: &[u32; WORDS]) -> NodePosePhase {
    NodePosePhase {
        phase_words: [
            [row[0x100 / 4], row[0x104 / 4]],
            [row[0x108 / 4], row[0x10c / 4]],
        ],
        alpha: row[0x114 / 4],
        weight: row[0x118 / 4],
        metric_128: row[0x128 / 4],
    }
}

fn store(
    row: &mut [u32; WORDS],
    node: &PoseMatrixNode,
    properties: RuntimeNodeProperties,
    cache: PoseNodeCache,
    phase: NodePosePhase,
) {
    row[0] = node.component;
    row[2] = node.authored_node;
    let [high, middle, upper] = properties.flags_upper;
    row[0x14 / 4] = u32::from_le_bytes([cache.flags, high, middle, upper]);
    row[0x18 / 4] = properties.parent;
    row[0x1c / 4] = properties.state.visible_stage;
    row[0x20 / 4..0x60 / 4].copy_from_slice(&node.world);
    row[0x60 / 4..0xa0 / 4].copy_from_slice(&node.model);
    row[0xa0 / 4..0xe0 / 4].copy_from_slice(&node.local);
    row[0xe0 / 4..0x100 / 4].copy_from_slice(node.world_quaternions.as_flattened());
    row[0x100 / 4..0x110 / 4].copy_from_slice(phase.phase_words.as_flattened());
    row[0x110 / 4] = u32::from_le_bytes([
        cache.valid,
        properties.hidden,
        properties.own_phases,
        properties.world_rotation,
    ]);
    row[0x114 / 4] = phase.alpha;
    row[0x118 / 4] = phase.weight;
    row[0x11c / 4..0x124 / 4].copy_from_slice(&node.sampled_phases);
    row[0x124 / 4] = properties.state.type1_value_bits;
    row[0x128 / 4] = phase.metric_128;
}

#[derive(Default)]
struct Events(Vec<(u32, Vec<u32>)>);

impl PoseEvents for Events {
    fn notify(
        &mut self,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.0.push((kind, changed.to_vec()));
        Ok(())
    }
}

struct Scan<'a> {
    expected: &'a [[u32; WORDS]; NODES],
    visited: Vec<u32>,
}

impl<'a> MeshScanVisitor<MatrixAccess<'a, Events>> for Scan<'_> {
    fn node(
        &mut self,
        host: &mut MatrixAccess<'a, Events>,
        event: MeshScanNodeEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        let row = &self.expected[event.ordinal as usize];
        let node = host.node(event.ordinal)?;
        assert_eq!(node.node, NodeId(row[2]));
        assert_eq!(node.flags14, row[0x14 / 4]);
        assert_eq!(node.stage as u32, row[0x1c / 4]);
        assert_eq!(node.world.unwrap(), &matrix(row, 0x20));
        self.visited.push(event.ordinal);
        Ok(0)
    }

    fn batch(
        &mut self,
        _: &mut MatrixAccess<'a, Events>,
        _: MeshScanBatchEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        unreachable!()
    }

    fn triangle(
        &mut self,
        _: &mut MatrixAccess<'a, Events>,
        _: MeshScanTriangleEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        unreachable!()
    }
}

#[test]
#[ignore = "requires native Control pose replay and the four local GOG MSH resources"]
fn native_control_pose_then_scan_uses_the_same_live_nodes() {
    let root = PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root"));
    let assets = MissionAssets {
        models: vec![
            load_model(&root, "bases.rlb", b"r_m_01.msh", 1),
            load_model(&root, "turrets.rlb", b"o_tur_ma_02.msh", 2),
            load_model(&root, "guns.rlb", b"o_gun_ma_01.msh", 3),
            load_model(&root, "guns.rlb", b"o_gun_ma_09.msh", 4),
        ],
        ..MissionAssets::default()
    };
    let mut models = [None; 17];
    for (component, model) in [(0, 0), (7, 1), (10, 2), (12, 2), (14, 3), (16, 3)] {
        models[component] = Some(model);
    }
    let replay = std::fs::read_to_string(
        std::env::var_os("FPARKAN_ANIMESH_POSE_CACHE_REPLAY").expect("native pose replay"),
    )
    .unwrap();
    let mut lines = replay.lines();
    for pass in 0..8 {
        let head = words(lines.next().unwrap(), "M");
        assert_eq!(head.len(), 38);
        let [seq, stage, requested, count] = head[..4].try_into().unwrap();
        assert_eq!(
            (seq, stage, requested, count),
            (
                pass / 2,
                1 + 2 * (pass % 2),
                if pass % 2 == 0 { 17 } else { 24 },
                NODES as u32
            )
        );
        let mut input = [[0; WORDS]; NODES];
        let mut expected = [[0; WORDS]; NODES];
        let mut order = [0; NODES];
        let mut seen = [false; NODES];
        for id in &mut order {
            let row = words(lines.next().unwrap(), "N");
            assert_eq!(row.len(), 1 + 2 * WORDS);
            *id = row[0] as usize;
            assert!(!std::mem::replace(&mut seen[*id], true));
            input[*id].copy_from_slice(&row[1..1 + WORDS]);
            expected[*id].copy_from_slice(&row[1 + WORDS..]);
        }
        assert!(seen.into_iter().all(|value| value));
        let mut matrices = input.each_ref().map(node);
        let mut props = input.each_ref().map(properties);
        let mut caches = input.each_ref().map(|row| PoseNodeCache {
            flags: row[0x14 / 4] as u8,
            valid: row[0x110 / 4] as u8,
        });
        let mut phases = input.each_ref().map(phase);
        let mut visible = VisibleNodeTable::default();
        visible
            .rebuild_visible_nodes_93c0(props.iter().map(|node| node.hidden))
            .unwrap();
        assert_eq!(visible.active(), order);
        let mut pose = PoseInterpolation {
            phase_words: [[head[24], head[25]], [head[26], head[27]]],
            alpha: head[28],
            weight: head[29],
            dirty: head[30] as u8,
        };
        let mut world_dirty = (head[30] >> 8) as u8;
        let notify = pose.dirty != 0 || world_dirty != 0;
        let mut root_world = head[8..24].try_into().unwrap();
        let scale = (head[4] as u8 != 0).then(|| head[5..8].try_into().unwrap());
        let mesh = PoseMatrixMesh {
            matrices: &mut matrices,
            properties: &mut props,
            phases: &mut phases,
            caches: &mut caches,
            visible: &mut visible,
            interpolation: &mut pose,
            world_dirty: &mut world_dirty,
            root_world: &mut root_world,
            scale,
        };
        let mut bounds = initial_bounds(&assets.models[0]).unwrap();
        let mut changed = [0; NODES];
        let mut events = Events::default();
        let mut access = MatrixAccess {
            mesh,
            assets: &assets,
            models: &models,
            changed: &mut changed,
            bounds: &mut bounds,
            events: &mut events,
            sample_scale: 0x3800_0100,
        };
        let mut stack = X87Stack::EMPTY;
        let mut cell = 0x1122_3344;
        let mut mxcsr = 0x1f80;
        let mut arithmetic = SceneArithmetic {
            stack: &mut stack,
            cell: &mut cell,
            mxcsr: &mut mxcsr,
        };
        let mut table = access.table();
        access.refresh(&mut table, &mut arithmetic).unwrap();
        assert_eq!(table, access.table());
        let mesh = &access.mesh;
        let after = [
            mesh.interpolation.phase_words[0][0],
            mesh.interpolation.phase_words[0][1],
            mesh.interpolation.phase_words[1][0],
            mesh.interpolation.phase_words[1][1],
            mesh.interpolation.alpha,
            mesh.interpolation.weight,
            (head[30] & 0xffff_0000)
                | u32::from(mesh.interpolation.dirty)
                | (u32::from(*mesh.world_dirty) << 8),
        ];
        assert_eq!(after, head[31..38], "pass {pass} mesh");
        for (id, row) in input.iter_mut().enumerate() {
            store(
                row,
                &mesh.matrices[id],
                mesh.properties[id],
                mesh.caches[id],
                mesh.phases[id],
            );
            if let Some((index, (actual, want))) = row
                .iter()
                .zip(&expected[id])
                .enumerate()
                .find(|(_, (a, b))| a != b)
            {
                panic!(
                    "pass {pass} node {id} +{:03x}: {actual:08x} != {want:08x}",
                    index * 4
                );
            }
        }
        let mut scan = Scan {
            expected: &expected,
            visited: Vec::new(),
        };
        assert_eq!(
            scan_mesh_7e90(&mut access, &mut scan, &[0; 8], &mut arithmetic).unwrap(),
            0
        );
        let expected_visits: Vec<_> = (0..NODES)
            .filter(|&id| {
                let node = access.node(id as u32).unwrap();
                node.model
                    .geometry_slot_124d0(node.node, node.stage)
                    .unwrap()
                    .is_some()
            })
            .map(|id| id as u32)
            .collect();
        assert_eq!(scan.visited, expected_visits);
        if notify {
            assert_eq!(
                access
                    .events
                    .0
                    .iter()
                    .map(|event| event.0)
                    .collect::<Vec<_>>(),
                [4, 5]
            );
            assert_eq!(access.events.0[0].1, access.events.0[1].1);
        } else {
            assert!(access.events.0.is_empty());
        }
    }
    assert!(lines.next().is_none());
}
