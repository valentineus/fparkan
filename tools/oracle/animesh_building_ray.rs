// Shared by the standalone AniMesh replay and the mission's first ground ray.
// Only the captured node state and cache are reconstructed here. Geometry
// always comes from the caller's validated GOG models.
use super::msh::{
    animesh_scene::{
        collision_ray::{
            cast::{mesh_ray_13fe0, MeshRayCache, MeshRayHost, MeshRayRecord},
            MeshScanHost, MeshScanNode,
        },
        setter::SceneArithmetic,
    },
    ModelAsset, MshError, NodeId,
};
use fparkan_x87::{terrain::world::ray::RayHit, X87Stack};

struct LiveNode {
    group: usize,
    authored: NodeId,
    stage: i32,
    flags: u32,
    matrix: Option<[u32; 16]>,
}

pub(super) struct Building<'a> {
    models: [&'a ModelAsset; 2],
    nodes: Vec<LiveNode>,
    pub(super) scale: [u32; 3],
    cache: MeshRayCache,
    refreshes: usize,
}

impl MeshRayHost for Building<'_> {
    fn refresh_8b30(&mut self, _: &mut SceneArithmetic<'_>) -> Result<(), MshError> {
        // The matrices and x87 input were captured at the end of this call.
        self.refreshes += 1;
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
        panic!("this building invocation never reached the triangle normal decoder")
    }

    fn ray_dispatch(&self) -> [u32; 2] {
        panic!("this building invocation never reached the triangle transform")
    }

    fn scene_id_24(&mut self, _: &mut SceneArithmetic<'_>) -> Result<u32, MshError> {
        panic!("the building miss never reached the scene ID slot")
    }
}

impl MeshScanHost for Building<'_> {
    fn node_count(&self) -> u32 {
        self.nodes.len() as u32
    }

    fn node(&self, ordinal: u32) -> Result<MeshScanNode<'_>, MshError> {
        let node = &self.nodes[ordinal as usize];
        Ok(MeshScanNode {
            model: self.models[node.group],
            node: node.authored,
            flags14: node.flags,
            stage: node.stage,
            world: node.matrix.as_ref(),
        })
    }
}

pub(super) fn word(input: &str) -> u32 {
    u32::from_str_radix(input, 16).unwrap()
}

pub(super) fn words<const N: usize>(fields: &[&str]) -> [u32; N] {
    let row: [&str; N] = fields.try_into().expect("exact record word count");
    row.map(word)
}

pub(super) fn record<'a>(rows: &[Vec<&'a str>], prefix: &[&str]) -> Vec<&'a str> {
    let mut matches = rows
        .iter()
        .filter(|row| row.starts_with(prefix))
        .map(|row| &row[prefix.len()..]);
    let fields = matches.next().expect("record in building capture");
    assert!(matches.next().is_none(), "duplicate record {prefix:?}");
    fields.to_vec()
}

pub(super) fn stack(rows: &[Vec<&str>], phase: &str) -> X87Stack {
    let row = record(rows, &["fpu", phase]);
    assert_eq!(row.len(), 11);
    assert_eq!(word(row[0]), 0x007f);
    X87Stack {
        status: word(row[1]).try_into().unwrap(),
        tags: word(row[2]).try_into().unwrap(),
        st: std::array::from_fn(|slot| {
            let encoded = row[slot + 3];
            assert_eq!(encoded.len(), 20);
            std::array::from_fn(|i| u8::from_str_radix(&encoded[i * 2..i * 2 + 2], 16).unwrap())
        }),
    }
}

fn cache(rows: &[Vec<&str>], phase: &str) -> MeshRayCache {
    let row = record(rows, &["cache", phase]);
    assert_eq!(row.len(), 21);
    MeshRayCache {
        mode: word(row[0]),
        record: Some(MeshRayRecord {
            origin: words(&row[1..4]),
            masks: words(&row[4..12]),
            hit: words(&row[12..21]),
        }),
    }
}

impl<'a> Building<'a> {
    pub(super) fn new(rows: &[Vec<&str>], models: [&'a ModelAsset; 2]) -> (Self, Vec<u32>) {
        let mesh = record(rows, &["mesh"]);
        assert_eq!(mesh.len(), 26);
        assert_eq!(words::<2>(&mesh[4..6]), [0x23fc0, 0x1d280]);
        let scale = words(&mesh[7..10]);
        let mut nodes = Vec::new();
        let mut expected_visits = Vec::new();
        for row in rows.iter().filter(|row| row.first() == Some(&"node")) {
            assert!(matches!(row.len(), 7 | 27));
            let ordinal = row[1].parse::<usize>().unwrap();
            assert_eq!(ordinal, nodes.len());
            let group = row[2].parse::<usize>().unwrap();
            let authored = NodeId(word(row[3]));
            let stage = word(row[4]) as i32;
            let flags = word(row[5]);
            let actual_slot = models[group].geometry_slot_124d0(authored, stage).unwrap();
            let matrix = if word(row[6]) == 0 {
                assert!(actual_slot.is_none());
                assert_eq!(row.len(), 7);
                None
            } else {
                let slot = actual_slot.expect("recorded slot in licensed model");
                let [x, y, z] = slot.sphere_center.map(f32::to_bits);
                assert_eq!([x, y, z, slot.sphere_radius.to_bits()], words(&row[7..11]));
                expected_visits.push(ordinal as u32);
                Some(words(&row[11..]))
            };
            nodes.push(LiveNode {
                group,
                authored,
                stage,
                flags,
                matrix,
            });
        }
        assert_eq!((nodes.len(), expected_visits.len()), (32, 30));

        (
            Self {
                models,
                nodes,
                scale,
                cache: cache(rows, "pre"),
                refreshes: 0,
            },
            expected_visits,
        )
    }

    pub(super) fn trace(
        &mut self,
        rows: &[Vec<&str>],
        mode: u32,
        origin: &[u32; 3],
        filter: &[u32; 8],
        output: &mut RayHit<'_>,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> u32 {
        let ray = record(rows, &["ray", "2"]);
        assert_eq!(ray.len(), 34);
        assert_eq!(mode, word(ray[3]));
        assert_eq!(*origin, words(&ray[4..7]));
        assert_eq!(*filter, words(&ray[7..15]));
        assert_eq!(*output.prefix, words(&ray[15..20]));
        for (value, raw) in output.tail.iter().zip(&ray[20..24]) {
            if let Some(written) = value {
                assert_eq!(*written, word(raw));
            }
        }
        assert_eq!(*arithmetic.stack, stack(rows, "pre"));
        let initial = (*arithmetic.mxcsr, *arithmetic.cell);
        assert_eq!(initial.0, word(record(rows, &["mesh"])[6]));
        let result = mesh_ray_13fe0(self, mode, origin, filter, Some(output), arithmetic).unwrap();
        assert_eq!(result, word(ray[33]));
        assert_eq!(self.refreshes, 1);
        assert_eq!(self.cache, cache(rows, "post"));
        assert_eq!(*output.prefix, words(&ray[24..29]));
        for (i, value) in output.tail.iter().enumerate() {
            // The provider misses. Uninitialized scratch remains unobserved.
            assert_eq!(word(ray[20 + i]), word(ray[29 + i]));
            if let Some(written) = value {
                assert_eq!(*written, word(ray[29 + i]));
            }
        }
        assert_eq!(*arithmetic.stack, stack(rows, "post"));
        assert_eq!((*arithmetic.mxcsr, *arithmetic.cell), initial);
        result
    }
}
