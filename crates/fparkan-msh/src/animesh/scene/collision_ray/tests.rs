use super::*;
use crate::{Batch, Slot, TriangleDescriptor};
use fparkan_x87::X87Stack;

const NODES: usize = 4;
const SLOTS: usize = 4;
const BATCHES: usize = 6;
const DESCRIPTORS: usize = 64;
const MAX_EVENTS: usize = 128;
const EVENT_WORDS: usize = 9;
const REQUEST: usize = 9 * 4;
const RESPONSE: usize =
    (2 + MAX_EVENTS * EVENT_WORDS + 1 + NODES * 2 + SLOTS + BATCHES * 3 + DESCRIPTORS) * 4;
const IDENTITY: [u32; 16] = [
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
];

fn hash(seed: u32, index: u32) -> u32 {
    let mut x = seed ^ index.wrapping_mul(0x9e37_79b9);
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
}

fn masks(seed: u32) -> [u32; 8] {
    let mut m = [0; 8];
    m[0] = seed;
    m[3] = !seed;
    if seed & 7 >= 3 {
        for i in [1, 2, 4, 5, 6, 7] {
            m[i] = (hash(seed, i as u32 + 400) >> 5) & 3;
        }
    }
    if seed & 0x80 != 0 {
        m[1 + ((seed >> 8) as usize % 3) * 3] |= 0x1_0000;
    }
    m
}

pub(super) struct Host {
    seed: u32,
    count: u32,
    pub(super) flags: [u32; NODES],
    stages: [i32; NODES],
    pub(super) world: [u32; 16],
    pub(super) model: ModelAsset,
}

impl Host {
    pub(super) fn new(seed: u32) -> Self {
        let mut nodes_raw = vec![0xff; NODES * 38];
        for i in 0..NODES {
            let at = i * 38;
            nodes_raw[at..at + 2]
                .copy_from_slice(&((hash(seed, 10 + i as u32) & 15) as u16).to_le_bytes());
            for stage in 0..3 {
                let index = if hash(seed, 20 + 3 * i as u32 + stage) & 7 == 0 {
                    u16::MAX
                } else {
                    ((i as u32 + stage) % SLOTS as u32) as u16
                };
                let offset = at + 8 + 10 * stage as usize;
                nodes_raw[offset..offset + 2].copy_from_slice(&index.to_le_bytes());
            }
        }
        let slots = (0..SLOTS)
            .map(|i| Slot {
                tri_start: (hash(seed, 50 + i as u32) % 8) as u16,
                tri_count: 0,
                batch_start: (hash(seed, 60 + i as u32) % 3) as u16,
                batch_count: (hash(seed, 70 + i as u32) % 4) as u16,
                aabb_min: [0.0; 3],
                aabb_max: [0.0; 3],
                sphere_center: [0.0; 3],
                sphere_radius: 0.0,
                opaque: [0; 5],
            })
            .collect();
        let batches = (0..BATCHES)
            .map(|i| Batch {
                batch_flags: (hash(seed, 80 + i as u32) & 15) as u16,
                material_index_hi: (hash(seed, 90 + i as u32) & 3) as u16,
                material_index: 0,
                lightmap_index: 0,
                local_batch_index: i as u16,
                index_count: (hash(seed, 100 + i as u32) % 9) as u16,
                index_start: i as u32 * 12,
                vertex_count: 12,
                base_vertex: i as u32 * 8,
            })
            .collect();
        let descriptors = (0..DESCRIPTORS)
            .map(|i| TriangleDescriptor {
                tri_flags: (hash(seed, 120 + i as u32) & 15) as u16,
                opaque: [0; 4],
                normal: [0; 3],
            })
            .collect();
        Self {
            seed,
            count: (seed >> 3) % 5,
            flags: std::array::from_fn(|i| hash(seed, 200 + i as u32)),
            stages: std::array::from_fn(|i| (hash(seed, 210 + i as u32) % 3) as i32),
            world: IDENTITY,
            model: ModelAsset {
                node_stride: 38,
                node_count: NODES,
                nodes_raw,
                res2_bounds: None,
                bounding_sphere_center: [0.0; 3],
                bounding_sphere_radius: 0.0,
                slots,
                positions: Vec::new(),
                normals: None,
                uv0: None,
                uv1: None,
                type16_present: false,
                indices: Vec::new(),
                batches,
                triangle_descriptors: Some(descriptors),
                node_names: None,
                hero_exit_points: Vec::new(),
                hallway: Default::default(),
                animation: None,
            },
        }
    }
}

impl MeshScanHost for Host {
    fn node_count(&self) -> u32 {
        self.count
    }
    fn node(&self, ordinal: u32) -> Result<MeshScanNode<'_>, MshError> {
        let i = ordinal as usize;
        Ok(MeshScanNode {
            model: &self.model,
            node: NodeId(ordinal),
            flags14: *self.flags.get(i).ok_or_else(|| missing("test node"))?,
            stage: self.stages[i],
            world: Some(&self.world),
        })
    }
}

#[derive(Default)]
struct Trace(Vec<[u32; EVENT_WORDS]>);

impl Trace {
    fn emit(&mut self, host: &mut Host, row: [u32; EVENT_WORDS]) -> u32 {
        self.0.push(row);
        let sequence = self.0.len() as u32;
        let seed = host.seed;
        if row[0] == 0 && seed & 0x100 != 0 {
            let slot = &mut host.model.slots[row[3] as usize];
            slot.tri_start = (slot.tri_start + 1) % 8;
            host.flags[row[1] as usize] ^= 1;
        }
        if row[0] == 1 && seed & 0x200 != 0 {
            let batch = &mut host.model.batches[row[4] as usize];
            batch.index_count = (batch.index_count + 1) % 9;
            batch.index_start ^= 3;
            batch.base_vertex ^= 3;
        }
        if row[0] == 2 && seed & 0x800 != 0 && row[6] + 1 < DESCRIPTORS as u32 {
            host.model.triangle_descriptors.as_mut().unwrap()[row[6] as usize + 1].tri_flags ^= 1;
        }
        if sequence == 1 && seed & 0x400 != 0 {
            host.count = (seed >> 12) % 5;
        }
        [0x100, 0, 0x101, 1][(hash(seed, 0x1000 + sequence) & 3) as usize]
    }
}

impl MeshScanVisitor<Host> for Trace {
    fn node(
        &mut self,
        host: &mut Host,
        event: MeshScanNodeEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        Ok(self.emit(
            host,
            [
                0,
                event.ordinal,
                event.node.0,
                event.slot.0,
                u32::MAX,
                u32::MAX,
                u32::MAX,
                u32::MAX,
                u32::MAX,
            ],
        ))
    }
    fn batch(
        &mut self,
        host: &mut Host,
        event: MeshScanBatchEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        Ok(self.emit(
            host,
            [
                1,
                event.node.ordinal,
                event.node.node.0,
                event.node.slot.0,
                event.batch,
                0,
                event.descriptor,
                event.index_start,
                event.base_vertex,
            ],
        ))
    }
    fn triangle(
        &mut self,
        host: &mut Host,
        event: MeshScanTriangleEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        let b = event.batch;
        Ok(self.emit(
            host,
            [
                2,
                b.node.ordinal,
                b.node.node.0,
                b.node.slot.0,
                b.batch,
                event.triangle,
                event.descriptor,
                event.index_start,
                b.base_vertex,
            ],
        ))
    }
}

fn encode(words: impl IntoIterator<Item = u32>) -> Vec<u8> {
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn run(seed: u32) -> Vec<u8> {
    let mut host = Host::new(seed);
    let mut visitor = Trace::default();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let hit = scan_mesh_7e90(&mut host, &mut visitor, &masks(seed), &mut arithmetic).unwrap();
    assert_eq!(stack, X87Stack::EMPTY);
    assert_eq!((mxcsr, cell), (0x1f80, 0));
    assert!(visitor.0.len() <= MAX_EVENTS);
    let mut words = vec![hit, visitor.0.len() as u32];
    words.extend(visitor.0.into_iter().flatten());
    words.resize(2 + MAX_EVENTS * EVENT_WORDS, 0);
    words.push(host.count);
    words.extend(host.flags);
    words.extend(host.stages.map(|v| v as u32));
    words.extend(host.model.slots.iter().map(|v| u32::from(v.tri_start)));
    for b in &host.model.batches {
        words.extend([u32::from(b.index_count), b.index_start, b.base_vertex]);
    }
    words.extend(
        host.model
            .triangle_descriptors
            .unwrap()
            .iter()
            .map(|v| u32::from(v.tri_flags)),
    );
    let out = encode(words);
    assert_eq!(out.len(), RESPONSE);
    out
}

#[test]
fn mask_pairs_require_all_and_exclude_any() {
    assert!(matches_mask(0b1011, 0b0011, 0b0100));
    assert!(!matches_mask(0b1011, 0b0100, 0));
    assert!(!matches_mask(0b1011, 0, 0b1000));
    assert!(!matches_mask(0xffff, 0x10000, 0));
}

#[test]
fn mutable_callbacks_and_tail_counts() {
    for seed in 0..4096 {
        let out = run(seed);
        assert_eq!(u32::from_le_bytes(out[0..4].try_into().unwrap()) & !1, 0);
    }
}

#[test]
#[ignore = "requires the x86 AniMesh collision-ray fixture and GOG installation"]
fn native_scanner() {
    use crate::oracle;
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_ANIMESH_COLLISION_RAY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_collision_ray.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(PathBuf::from(root).join("AniMesh.dll"));
    let inputs: Vec<_> = (0..4096)
        .map(|seed| {
            let mut packet = encode(std::iter::once(seed).chain(masks(seed)));
            packet.resize(REQUEST + RESPONSE, 0);
            packet
        })
        .collect();
    for (seed, (_, original)) in oracle::standalone_results(command, REQUEST, RESPONSE, &inputs)
        .into_iter()
        .enumerate()
    {
        let actual = run(seed as u32);
        let expected = &original[REQUEST..];
        if let Some(i) = actual.iter().zip(expected).position(|(a, b)| a != b) {
            let word = i / 4;
            let row_start = if word >= 2 && word < 2 + MAX_EVENTS * EVENT_WORDS {
                2 + (word - 2) / EVENT_WORDS * EVENT_WORDS
            } else {
                word
            };
            let row = |bytes: &[u8]| {
                bytes[4 * row_start..4 * (row_start + EVENT_WORDS).min(bytes.len() / 4)]
                    .chunks_exact(4)
                    .map(|v| u32::from_le_bytes(v.try_into().unwrap()))
                    .collect::<Vec<_>>()
            };
            panic!(
                "AniMesh 7e90 seed {seed:#x}, byte {i}, word {word}: Rust {:02x}, native {:02x}; rows {:?} / {:?}",
                actual[i],
                expected[i], row(&actual), row(expected)
            );
        }
    }
}
