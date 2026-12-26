use super::*;
use crate::{STREAM_ANIMATION_FRAME_MAP, STREAM_ANIMATION_KEYS, STREAM_NODE_TABLE};
use fparkan_nres::{decode, ReadProfile};
use std::{path::Path, sync::Arc};

use super::super::sample::{NodeSampleAuthor, NodeSampleKey};

mod native;

const WORDS: usize = 0x130 / 4;
const NODE_COUNT: usize = 33;

struct AuthoredSamples {
    authors: Vec<NodeSampleAuthor>,
    frame_map: Vec<u16>,
    keys: Vec<NodeSampleKey>,
    frame_count: u32,
}

impl AuthoredSamples {
    fn load(root: &Path, archive: &str, resource: &[u8]) -> Self {
        let archive = decode(
            Arc::from(std::fs::read(root.join(archive)).unwrap()),
            ReadProfile::Compatible,
        )
        .unwrap();
        let model = decode(
            Arc::from(
                archive
                    .payload(archive.find_bytes(resource).unwrap())
                    .unwrap(),
            ),
            ReadProfile::Compatible,
        )
        .unwrap();
        let stream = |kind| model.payload(model.find_type(kind).unwrap()).unwrap();
        let nodes = stream(STREAM_NODE_TABLE);
        let keys = stream(STREAM_ANIMATION_KEYS);
        let frame_map = stream(STREAM_ANIMATION_FRAME_MAP);
        assert!(nodes.len().is_multiple_of(38));
        assert!(keys.len().is_multiple_of(24));
        assert!(frame_map.len().is_multiple_of(2));
        let u16_at = |bytes: &[u8], offset| {
            u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
        };
        let u32_at = |bytes: &[u8], offset| {
            u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
        };
        Self {
            authors: nodes
                .chunks_exact(38)
                .map(|row| NodeSampleAuthor {
                    map_start: u16_at(row, 4),
                    last_key: u16_at(row, 6),
                })
                .collect(),
            keys: keys
                .chunks_exact(24)
                .map(|row| NodeSampleKey {
                    position: std::array::from_fn(|index| u32_at(row, index * 4)),
                    frame: u32_at(row, 12),
                    rotation: std::array::from_fn(|index| u16_at(row, 16 + index * 2) as i16),
                })
                .collect(),
            frame_map: frame_map
                .chunks_exact(2)
                .map(|row| u16_at(row, 0))
                .collect(),
            frame_count: model
                .entry(model.find_type(STREAM_ANIMATION_FRAME_MAP).unwrap())
                .unwrap()
                .meta()
                .attr2,
        }
    }

    fn source(&self) -> NodeSampleSource<'_> {
        NodeSampleSource {
            authors: &self.authors,
            frame_map: &self.frame_map,
            keys: &self.keys,
            frame_count: self.frame_count,
        }
    }
}

fn matrix(row: &[u32; WORDS], offset: usize) -> [u32; 16] {
    row[offset / 4..offset / 4 + 16].try_into().unwrap()
}

fn matrix_node(row: &[u32; WORDS]) -> PoseMatrixNode {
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

fn node_properties(row: &[u32; WORDS]) -> RuntimeNodeProperties {
    let [_, high, middle, upper] = row[0x14 / 4].to_le_bytes();
    let [_, hidden, own_phases, world_rotation] = row[0x110 / 4].to_le_bytes();
    RuntimeNodeProperties {
        parent: row[0x18 / 4],
        flags_upper: [high, middle, upper],
        hidden,
        own_phases,
        world_rotation,
    }
}

fn cache_state(row: &[u32; WORDS]) -> PoseNodeCache {
    PoseNodeCache {
        flags: row[0x14 / 4] as u8,
        valid: row[0x110 / 4] as u8,
    }
}

fn phase_state(row: &[u32; WORDS]) -> NodePosePhase {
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
    actual: &PoseMatrixNode,
    properties: RuntimeNodeProperties,
    cache: PoseNodeCache,
    phase: NodePosePhase,
) {
    row[0] = actual.component;
    row[2] = actual.authored_node;
    let [high, middle, upper] = properties.flags_upper;
    row[0x14 / 4] = u32::from_le_bytes([cache.flags, high, middle, upper]);
    row[0x18 / 4] = properties.parent;
    row[0x20 / 4..0x60 / 4].copy_from_slice(&actual.world);
    row[0x60 / 4..0xa0 / 4].copy_from_slice(&actual.model);
    row[0xa0 / 4..0xe0 / 4].copy_from_slice(&actual.local);
    row[0xe0 / 4..0x100 / 4].copy_from_slice(actual.world_quaternions.as_flattened());
    row[0x100 / 4..0x110 / 4].copy_from_slice(phase.phase_words.as_flattened());
    row[0x110 / 4] = u32::from_le_bytes([
        cache.valid,
        properties.hidden,
        properties.own_phases,
        properties.world_rotation,
    ]);
    row[0x114 / 4] = phase.alpha;
    row[0x118 / 4] = phase.weight;
    row[0x11c / 4..0x124 / 4].copy_from_slice(&actual.sampled_phases);
    row[0x128 / 4] = phase.metric_128;
}

#[test]
#[ignore = "requires FPARKAN_ANIMESH_POSE_CACHE_REPLAY and licensed AutoDemo MSH archives"]
fn licensed_autodemo_replays_all_node_matrix_refreshes() {
    let path = std::env::var_os("FPARKAN_ANIMESH_POSE_CACHE_REPLAY")
        .expect("path to tools/oracle/animesh_pose_cache_live.py output");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    // EXTO order from the AutoDemo walker w_m_wlk2.dat, including node 0 of the base.
    let chassis = AuthoredSamples::load(&root, "bases.rlb", b"r_m_01.msh");
    let turret = AuthoredSamples::load(&root, "turrets.rlb", b"o_tur_ma_02.msh");
    let gun = AuthoredSamples::load(&root, "guns.rlb", b"o_gun_ma_01.msh");
    let barrel = AuthoredSamples::load(&root, "guns.rlb", b"o_gun_ma_09.msh");
    let mut sources = [None; 0x11];
    for (index, component) in [
        (0, &chassis),
        (7, &turret),
        (10, &gun),
        (12, &gun),
        (14, &barrel),
        (16, &barrel),
    ] {
        sources[index] = Some(component.source());
    }

    let replay = std::fs::read_to_string(path).unwrap();
    let mut lines = replay.lines();
    for pass in 0..8 {
        let words = |record: &str, tag: &str| {
            let mut data = record.split_ascii_whitespace();
            assert_eq!(data.next(), Some(tag));
            data.map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect::<Vec<_>>()
        };
        let head = words(lines.next().unwrap(), "M");
        assert_eq!(head.len(), 38);
        let [seq, stage, requested, count] = head[..4].try_into().unwrap();
        assert_eq!(seq, pass / 2);
        assert_eq!(stage, 1 + 2 * (pass % 2));
        assert_eq!(requested, if stage == 1 { 17 } else { 24 });
        assert_eq!(count as usize, NODE_COUNT);
        let scale = (head[4] as u8 != 0).then(|| head[5..8].try_into().unwrap());
        let mut root_world = head[8..24].try_into().unwrap();
        let mut pose = PoseInterpolation {
            phase_words: [[head[24], head[25]], [head[26], head[27]]],
            alpha: head[28],
            weight: head[29],
            dirty: head[30] as u8,
        };
        let mut world_dirty = (head[30] >> 8) as u8;
        let mut order = [0; NODE_COUNT];
        let mut inputs = [[0; WORDS]; NODE_COUNT];
        let mut outputs = [[0; WORDS]; NODE_COUNT];
        let mut present = [false; NODE_COUNT];
        for slot in &mut order {
            let words = words(lines.next().unwrap(), "N");
            assert_eq!(words.len(), 1 + 2 * WORDS);
            *slot = words[0] as usize;
            let node = *slot;
            assert!(!std::mem::replace(&mut present[node], true));
            inputs[node].copy_from_slice(&words[1..1 + WORDS]);
            outputs[node].copy_from_slice(&words[1 + WORDS..]);
        }
        assert!(present.into_iter().all(|seen| seen));
        let mut matrices = inputs.each_ref().map(matrix_node);
        let mut properties = inputs.each_ref().map(node_properties);
        let mut caches = inputs.each_ref().map(cache_state);
        let mut phases = inputs.each_ref().map(phase_state);
        let mut visible = VisibleNodeTable::from_recorded_storage(order.to_vec(), NODE_COUNT);
        let mut stack = X87Stack::EMPTY;
        // The original getter capture contains mesh memory, not the incoming CPU state.
        refresh_node_matrices_8b30(
            &mut PoseMatrixMesh {
                matrices: &mut matrices,
                properties: &mut properties,
                phases: &mut phases,
                caches: &mut caches,
                visible: &mut visible,
                interpolation: &mut pose,
                world_dirty: &mut world_dirty,
                root_world: &mut root_world,
                scale,
            },
            &sources,
            0x3800_0100,
            &mut [0; NODE_COUNT],
            &mut stack,
            &mut 0x1122_3344,
            &mut 0x1f80,
            |_, _, _, _, _, _| Ok(()),
        )
        .unwrap_or_else(|err| panic!("frame {seq}/{stage}: {err}"));
        let after = [
            pose.phase_words[0][0],
            pose.phase_words[0][1],
            pose.phase_words[1][0],
            pose.phase_words[1][1],
            pose.alpha,
            pose.weight,
            (head[30] & 0xffff_0000) | u32::from(pose.dirty) | (u32::from(world_dirty) << 8),
        ];
        assert_eq!(after, head[31..38], "frame {seq}/{stage} mesh state");
        for (id, row) in inputs.iter_mut().enumerate() {
            store(row, &matrices[id], properties[id], caches[id], phases[id]);
            if let Some((index, (actual, expected))) = row
                .iter()
                .zip(&outputs[id])
                .enumerate()
                .find(|(_, (a, b))| a != b)
            {
                panic!(
                    "frame {seq}/{stage} node {id} +{:03x}: {actual:08x} != {expected:08x}",
                    index * 4
                );
            }
        }
    }
    assert!(lines.next().is_none());
}
