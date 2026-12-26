use super::super::MeshScanNode;
use super::*;
use crate::{Batch, ModelAsset, NodeId, Slot, TriangleDescriptor};
use fparkan_x87::X87Stack;

const IDENTITY: [u32; 16] = [
    0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000,
];
const REQUEST: usize = 90 * 4 + 80;
const RESPONSE: usize = 57 * 4 + 80;

struct Host {
    model: ModelAsset,
    world: [u32; 16],
    flags: u32,
    count: u32,
    scale: [u32; 3],
    cache: MeshRayCache,
    callback_cache: [u32; 21],
    calls: u32,
    id: u32,
    mutate: bool,
    fail_id: bool,
}

impl MeshScanHost for Host {
    fn node_count(&self) -> u32 {
        self.count
    }
    fn node(&self, ordinal: u32) -> Result<MeshScanNode<'_>, MshError> {
        if ordinal != 0 {
            return Err(error(0x7e90, "test node"));
        }
        Ok(MeshScanNode {
            model: &self.model,
            node: NodeId(0),
            flags14: self.flags,
            stage: 0,
            world: Some(&self.world),
        })
    }
}

fn cache_words(cache: &MeshRayCache) -> [u32; 21] {
    let mut words = [0; 21];
    words[0] = cache.mode;
    if let Some(record) = cache.record {
        words[1..4].copy_from_slice(&record.origin);
        words[4..12].copy_from_slice(&record.masks);
        words[12..21].copy_from_slice(&record.hit);
    }
    words
}

impl MeshRayHost for Host {
    fn refresh_8b30(&mut self, _: &mut SceneArithmetic<'_>) -> Result<(), MshError> {
        Ok(())
    }
    fn ray_cache(&self) -> &MeshRayCache {
        &self.cache
    }
    fn ray_cache_mut(&mut self) -> &mut MeshRayCache {
        &mut self.cache
    }
    fn ray_scale(&self) -> [u32; 3] {
        self.scale
    }
    fn normal_scale(&self) -> u32 {
        0x38000100
    }
    fn ray_dispatch(&self) -> [u32; 2] {
        [0x1d280, 0x240a0]
    }
    fn scene_id_24(&mut self, _: &mut SceneArithmetic<'_>) -> Result<u32, MshError> {
        self.calls += 1;
        self.callback_cache = cache_words(&self.cache);
        if self.mutate {
            self.cache.mode ^= 0x80000000;
        }
        if self.fail_id {
            return Err(error(0x140e8, "test scene ID"));
        }
        Ok(self.id)
    }
}

fn host(q: &[u32; 90]) -> Host {
    let mut raw = vec![0xff; 38];
    raw[..2].copy_from_slice(&(q[5] as u16).to_le_bytes());
    raw[8..10].copy_from_slice(&(if q[9] != 0 { 0u16 } else { u16::MAX }).to_le_bytes());
    let slot = Slot {
        tri_start: 0,
        tri_count: 1,
        batch_start: 0,
        batch_count: 1,
        aabb_min: [0.0; 3],
        aabb_max: [0.0; 3],
        sphere_center: [q[52], q[53], q[54]].map(f32::from_bits),
        sphere_radius: f32::from_bits(q[55]),
        opaque: [0; 5],
    };
    let model = ModelAsset {
        node_stride: 38,
        node_count: 1,
        nodes_raw: raw,
        res2_bounds: None,
        bounding_sphere_center: [0.0; 3],
        bounding_sphere_radius: 0.0,
        slots: vec![slot],
        positions: (0..3)
            .map(|i| std::array::from_fn(|j| f32::from_bits(q[40 + 3 * i + j])))
            .collect(),
        normals: None,
        uv0: None,
        uv1: None,
        type16_present: false,
        indices: vec![0, 1, 2],
        batches: vec![Batch {
            batch_flags: q[6] as u16,
            material_index_hi: (q[6] >> 16) as u16,
            material_index: 0,
            lightmap_index: 0,
            local_batch_index: 0,
            index_count: 3,
            index_start: 0,
            vertex_count: 3,
            base_vertex: 0,
        }],
        triangle_descriptors: Some(vec![TriangleDescriptor {
            tri_flags: q[7] as u16,
            opaque: [0; 4],
            normal: [q[49] as i16, q[50] as i16, q[51] as i16],
        }]),
        node_names: None,
        hero_exit_points: vec![],
        hallway: Default::default(),
        animation: None,
    };
    Host {
        model,
        world: q[24..40].try_into().unwrap(),
        flags: q[0],
        count: q[8],
        scale: q[10..13].try_into().unwrap(),
        cache: MeshRayCache {
            mode: q[56],
            record: Some(MeshRayRecord {
                origin: q[57..60].try_into().unwrap(),
                masks: q[60..68].try_into().unwrap(),
                hit: q[68..77].try_into().unwrap(),
            }),
        },
        callback_cache: [0; 21],
        calls: 0,
        id: q[3],
        mutate: q[4] != 0,
        fail_id: false,
    }
}

fn case(seed: u32) -> ([u32; 90], X87Stack) {
    let axis = seed % 3;
    let a = ((axis + 1) % 3) as usize;
    let b = ((axis + 2) % 3) as usize;
    let mut q = [0; 90];
    q[1] = axis | ((seed / 3 % 4) * 4);
    q[2] = (seed / 12) & 1;
    q[3] = 0x12340000 | seed;
    q[4] = (seed >> 5) & 1;
    q[8] = u32::from(seed % 29 != 0);
    q[9] = u32::from(seed % 31 != 0);
    q[10..13].fill(0x3f800000);
    q[13 + a] = 0x3e800000;
    q[13 + b] = if seed % 5 == 0 {
        0x40000000
    } else {
        0x3e800000
    };
    q[24..40].copy_from_slice(&IDENTITY);
    let mut points = [[0; 3]; 3];
    for point in &mut points {
        point[axis as usize] = 0x40000000;
    }
    points[1][a] = 0x3f800000;
    points[2][b] = 0x3f800000;
    if seed & 1 != 0 {
        points.swap(1, 2);
    }
    for (dst, point) in q[40..49].chunks_exact_mut(3).zip(points) {
        dst.copy_from_slice(&point);
    }
    q[49 + axis as usize] = if seed & 2 == 0 {
        32767
    } else {
        (-32767i16) as u16 as u32
    };
    if seed >= 512 {
        // Exercise transformed, oblique planes and all three mask pairs.
        q[0] = u32::from(seed % 17 == 0);
        q[5] = (seed >> 3) & 3;
        q[6] = ((seed >> 5) & 3) | (((seed >> 9) & 3) << 16);
        q[7] = (seed >> 7) & 3;
        q[16] = seed;
        q[19] = !seed;
        if seed % 4 != 0 {
            let bit = 1 << ((seed >> 2) & 1);
            let at = [17, 20, 22][(seed as usize / 4) % 3];
            q[at + ((seed >> 3) & 1) as usize] = if at == 20 && seed & 0x20 != 0 {
                bit << 16
            } else {
                bit
            };
        }
        let negative = seed & 2 != 0;
        let normals = if negative {
            [16384i16, 8192, -32767]
        } else {
            [-16384i16, -8192, 32767]
        };
        for (i, component) in [a, b, axis as usize].into_iter().zip(normals) {
            q[49 + i] = u32::from(component as u16);
        }
        let first = 40 + 3 * if seed & 1 != 0 { 2 } else { 1 };
        let second = 40 + 3 * if seed & 1 != 0 { 1 } else { 2 };
        q[first + axis as usize] = 0x40200000;
        q[second + axis as usize] = 0x40100000;
        // Rotate the projection plane and translate the world.
        q[24 + 4 * a + a] = 0;
        q[24 + 4 * a + b] = 0xbf800000;
        q[24 + 4 * b + a] = 0x3f800000;
        q[24 + 4 * b + b] = 0;
        for i in 0..3 {
            q[24 + 4 * i + 3] = [0x3f000000, 0x3e800000, 0xbf000000][i];
        }
        let translation = [0.5f32, 0.25, -0.5];
        q[13 + a] = (-0.25 + translation[a]).to_bits();
        q[13 + b] = (0.25 + translation[b]).to_bits();
        q[13 + axis as usize] = translation[axis as usize].to_bits();
        if seed & 4 != 0 {
            q[10..13].copy_from_slice(&[0x3f000000, 0x40000000, 0x3f800000]);
        }
    }
    q[55] = 0x42c80000;
    q[56] = u32::MAX;
    for i in 57..86 {
        q[i] = 0xa5a50000 | ((seed.wrapping_mul(0x9e3779b9) ^ i as u32) & 0xffff);
    }
    if seed % 7 == 0 {
        q[56] = q[1];
        let origin: [u32; 3] = q[13..16].try_into().unwrap();
        let masks: [u32; 8] = q[16..24].try_into().unwrap();
        q[57..60].copy_from_slice(&origin);
        q[60..68].copy_from_slice(&masks);
        if seed % 14 == 0 {
            q[57] = 0x80000000;
        }
        if seed >= 512 && seed % 21 == 0 {
            q[57 + (seed / 21 % 3) as usize] = 0x7fc12345;
        }
        if seed >= 512 && seed % 35 == 0 {
            q[60 + (seed / 35 % 8) as usize] ^= 1;
        }
    }
    q[86] = 0x007f;
    let mut stack = X87Stack::EMPTY;
    if seed & 0x40 != 0 {
        stack.fld_m32(0x3f800000);
    }
    q[87] = u32::from(stack.status);
    q[88] = u32::from(stack.tags);
    q[89] = 0x1f80 | ((seed & 3) << 13);
    (q, stack)
}

fn encode(words: impl IntoIterator<Item = u32>) -> Vec<u8> {
    words.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn run(q: &[u32; 90], mut stack: X87Stack) -> Vec<u8> {
    let mut host = host(q);
    let mut prefix: [u32; 5] = q[77..82].try_into().unwrap();
    let mut tail: [Option<u32>; 4] = std::array::from_fn(|i| Some(q[82 + i]));
    let mut output = RayHit::new(&mut prefix, &mut tail);
    let mut mxcsr = q[89];
    let mut cell = 0;
    let result = mesh_ray_13fe0(
        &mut host,
        q[1],
        q[13..16].try_into().unwrap(),
        q[16..24].try_into().unwrap(),
        (q[2] != 0).then_some(&mut output),
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
    )
    .unwrap();
    let mut reply = encode(
        [result, host.calls]
            .into_iter()
            .chain(host.callback_cache)
            .chain(cache_words(&host.cache))
            .chain(prefix)
            .chain(tail.map(Option::unwrap))
            .chain([
                0x007f,
                u32::from(stack.status),
                u32::from(stack.tags),
                mxcsr,
            ]),
    );
    reply.extend_from_slice(stack.st.as_flattened());
    assert_eq!(reply.len(), RESPONSE);
    assert_eq!(cell, 0);
    reply
}

#[test]
fn hit_cache_and_miss_paths() {
    for seed in 0..2048 {
        let (q, stack) = case(seed);
        let reply = run(&q, stack);
        assert!(u32::from_le_bytes(reply[..4].try_into().unwrap()) <= 1);
    }
}

#[test]
fn id_failure_preserves_cache_and_written_output() {
    let (mut q, mut stack) = case(12);
    q[2] = 1;
    let mut host = host(&q);
    host.fail_id = true;
    let mut prefix = [0; 5];
    let mut tail = [None; 4];
    let mut hit = RayHit::new(&mut prefix, &mut tail);
    let mut mxcsr = q[89];
    let mut cell = 0;
    assert!(mesh_ray_13fe0(
        &mut host,
        q[1],
        q[13..16].try_into().unwrap(),
        q[16..24].try_into().unwrap(),
        Some(&mut hit),
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell
        }
    )
    .is_err());
    let stored = host.cache.record.unwrap().hit;
    assert_eq!(prefix, stored[..5]);
    assert_eq!(tail, std::array::from_fn(|i| Some(stored[5 + i])));
}

fn packet((q, stack): &([u32; 90], X87Stack)) -> Vec<u8> {
    let mut packet = encode(q.iter().copied());
    packet.extend_from_slice(stack.st.as_flattened());
    assert_eq!(packet.len(), REQUEST);
    packet.resize(REQUEST + RESPONSE, 0);
    packet
}

fn original(packets: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use crate::oracle;
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_ANIMESH_MESH_RAY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_mesh_ray.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(PathBuf::from(root).join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, packets)
}

#[test]
#[ignore = "requires the x86 AniMesh mesh-ray fixture and GOG installation"]
fn native_mesh_ray() {
    let cases: Vec<_> = (0..4096).map(case).collect();
    let packets: Vec<_> = cases.iter().map(packet).collect();
    for (seed, ((q, stack), (_, original))) in cases.iter().zip(original(&packets)).enumerate() {
        let actual = run(q, *stack);
        let expected = &original[REQUEST..];
        if let Some(i) = actual.iter().zip(expected).position(|(a, b)| a != b) {
            panic!(
                "AniMesh 13fe0 seed {seed}, byte {i}, word {}: Rust {:02x}, native {:02x}",
                i / 4,
                actual[i],
                expected[i]
            );
        }
    }
}

#[test]
fn warm_ray_returns_the_cached_zero_instead_of_querying_the_scene_again() {
    let (q, mut stack) = case(12);
    let mut host = host(&q);
    let mut mxcsr = q[89];
    let mut cell = 0;
    let mut state = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let mut saved = None;
    for expected_id in [host.id, 0] {
        let mut prefix = [u32::MAX; 5];
        let mut tail = [None; 4];
        let mut hit = RayHit::new(&mut prefix, &mut tail);
        assert_eq!(
            mesh_ray_13fe0(
                &mut host,
                q[1],
                q[13..16].try_into().unwrap(),
                q[16..24].try_into().unwrap(),
                Some(&mut hit),
                &mut state,
            )
            .unwrap(),
            1
        );
        assert_eq!(host.calls, 1);
        let cached = host.cache.record.unwrap().hit;
        assert_eq!(cached[0], 0);
        assert_eq!(prefix[0], expected_id);
        assert_eq!(prefix[1..], cached[1..5]);
        assert_eq!(tail, std::array::from_fn(|i| Some(cached[5 + i])));
        assert_eq!(*saved.get_or_insert(cached), cached);
    }
}

#[test]
#[ignore = "requires the x86 AniMesh mesh-ray fixture and GOG installation"]
fn ray_boundaries_match_original() {
    use crate::property;
    use proptest::prelude::*;

    let coordinate = prop_oneof![
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3e80_0000, 0x3eff_ffff, 0x3f00_0000, 0x3f00_0001, 0x3f80_0000,
            0x4000_0000, 0x7f7f_ffff, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xff80_5678,
        ]),
        2 => (-4.0f32..4.0f32).prop_map(f32::to_bits),
        1 => any::<u32>(),
    ];
    let geometry = (
        0..3u32,
        0..4u32,
        any::<bool>(),
        proptest::array::uniform3(coordinate.clone()),
        coordinate.clone(),
        coordinate,
        any::<i16>(),
    );
    // A changed coordinate, a changed mask and a matching cache must share
    // the exact same request layout when shrinking.
    let key = (0..5u8, 0..8usize, 0..32u32, any::<bool>(), any::<bool>());
    property::compare(
        "AniMesh.dll RVA 0x13fe0",
        property::seed(0x13fe0),
        2048,
        (geometry, key),
        |(
            (axis, direction, reverse, point, delta, scale, normal),
            (cache, field, bit, output, mutate),
        )| {
            let (mut q, stack) = case(12 + axis);
            let ax = axis as usize;
            q[1] = axis | direction << 2;
            q[2] = u32::from(output);
            q[4] = u32::from(mutate);
            q[10 + ax] = scale;
            q[13..16].copy_from_slice(&point);
            for i in 0..3 {
                q[40 + 3 * i + ax] = delta;
            }
            if reverse {
                for i in 0..3 {
                    q.swap(43 + i, 46 + i);
                }
            }
            q[49 + ax] = u32::from(normal as u16);
            q[56] = if cache < 2 { u32::MAX } else { q[1] };
            q.copy_within(13..24, 57);
            match cache {
                3 => q[57 + field % 3] ^= 1 << bit,
                4 => q[60 + field] ^= 1 << bit,
                _ => {}
            }
            packet(&(q, stack))
        },
        original,
        |bytes| {
            let q = std::array::from_fn(|i| {
                u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap())
            });
            let mut stack = X87Stack {
                status: q[87] as u16,
                tags: q[88] as u16,
                ..X87Stack::EMPTY
            };
            stack
                .st
                .as_flattened_mut()
                .copy_from_slice(&bytes[360..REQUEST]);
            bytes[REQUEST..].copy_from_slice(&run(&q, stack));
            0
        },
    );
}
