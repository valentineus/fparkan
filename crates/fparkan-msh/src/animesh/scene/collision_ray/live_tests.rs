use super::cast::{mesh_ray_13fe0, MeshRayCache, MeshRayHost, MeshRayRecord};
use super::{
    node_sphere_15b60, scan_mesh_7e90, sphere_scale_active_0e3e0, MeshScanBatchEvent, MeshScanHost,
    MeshScanNode, MeshScanNodeEvent, MeshScanTriangleEvent, MeshScanVisitor, NodeSphereQuery,
};
use crate::{decode_msh, validate_msh, ModelAsset, MshError, NodeId};
use fparkan_nres::{decode, ReadProfile};
use fparkan_x87::{terrain::world::ray::RayHit, X87Stack};
use std::path::{Path, PathBuf};

struct LiveNode {
    group: usize,
    authored: NodeId,
    stage: i32,
    flags: u32,
    matrix: Option<[u32; 16]>,
}

struct Building {
    models: [ModelAsset; 2],
    nodes: Vec<LiveNode>,
    scale: [u32; 3],
    cache: MeshRayCache,
    refreshes: usize,
}

impl MeshRayHost for Building {
    fn refresh_8b30(&mut self, _: &mut super::SceneArithmetic<'_>) -> Result<(), MshError> {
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

    fn scene_id_24(&mut self, _: &mut super::SceneArithmetic<'_>) -> Result<u32, MshError> {
        panic!("the building miss never reached the scene ID slot")
    }
}

impl MeshScanHost for Building {
    fn node_count(&self) -> u32 {
        self.nodes.len() as u32
    }

    fn node(&self, ordinal: u32) -> Result<MeshScanNode<'_>, MshError> {
        let node = &self.nodes[ordinal as usize];
        Ok(MeshScanNode {
            model: &self.models[node.group],
            node: node.authored,
            flags14: node.flags,
            stage: node.stage,
            world: node.matrix.as_ref(),
        })
    }
}

struct SphereVisitor {
    query: NodeSphereQuery,
    visited: Vec<u32>,
}

impl MeshScanVisitor<Building> for SphereVisitor {
    fn node(
        &mut self,
        host: &mut Building,
        event: MeshScanNodeEvent,
        arithmetic: &mut super::SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        self.visited.push(event.ordinal);
        Ok(u32::from(node_sphere_15b60(
            host,
            event,
            &self.query,
            arithmetic.stack,
        )?))
    }

    fn batch(
        &mut self,
        _host: &mut Building,
        event: MeshScanBatchEvent,
        _arithmetic: &mut super::SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        panic!("captured ground ray reached batch {:?}", event)
    }

    fn triangle(
        &mut self,
        _host: &mut Building,
        event: MeshScanTriangleEvent,
        _arithmetic: &mut super::SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        panic!("captured ground ray reached triangle {:?}", event)
    }
}

fn word(input: &str) -> u32 {
    u32::from_str_radix(input, 16).unwrap()
}

fn words<const N: usize>(fields: &[&str]) -> [u32; N] {
    let row: [&str; N] = fields.try_into().expect("exact record word count");
    row.map(word)
}

fn record<'a>(rows: &[Vec<&'a str>], prefix: &[&str]) -> Vec<&'a str> {
    let mut matches = rows
        .iter()
        .filter(|row| row.starts_with(prefix))
        .map(|row| &row[prefix.len()..]);
    let fields = matches.next().expect("record in building capture");
    assert!(matches.next().is_none(), "duplicate record {prefix:?}");
    fields.to_vec()
}

fn stack(rows: &[Vec<&str>], phase: &str) -> X87Stack {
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

fn load_model(root: &Path, archive: &str, mesh: &[u8]) -> ModelAsset {
    let library = decode(
        std::fs::read(root.join(archive)).unwrap().into(),
        ReadProfile::Compatible,
    )
    .unwrap();
    let payload = library.payload(library.find_bytes(mesh).unwrap()).unwrap();
    let document = decode(payload.into(), ReadProfile::Compatible).unwrap();
    validate_msh(&decode_msh(&document).unwrap()).unwrap()
}

#[test]
#[ignore = "requires the local AutoDemo class-3 ray capture and two licensed MSH resources"]
fn autodemo_building_7e90_rejects_all_authored_spheres() {
    let replay = std::env::var_os("FPARKAN_ANIMESH_COLLISION_REPLAY").expect("building.tsv");
    let root = std::env::var_os("FPARKAN_GOG_ROOT").map_or_else(
        || PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"),
        PathBuf::from,
    );
    let text = std::fs::read_to_string(replay).unwrap();
    let rows = text
        .lines()
        .map(|line| line.split_ascii_whitespace().collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let ray = record(&rows, &["ray", "2"]);
    assert_eq!(ray.len(), 34);
    let mode = word(ray[3]);
    let origin = words(&ray[4..7]);
    let filter = words(&ray[7..15]);
    let expected = word(ray[33]);
    let mesh = record(&rows, &["mesh"]);
    assert_eq!(mesh.len(), 26);
    assert_eq!(words::<2>(&mesh[4..6]), [0x23fc0, 0x1d280]);
    let scale = words(&mesh[7..10]);
    let fpu_expected = stack(&rows, "post");
    let fpu_input = stack(&rows, "pre");
    let mut stack = fpu_input;
    let mut mxcsr = word(mesh[6]);
    let initial_mxcsr = mxcsr;
    let mut cell = u32::MAX;
    let mut visitor = SphereVisitor {
        query: NodeSphereQuery {
            scale,
            scale_active: sphere_scale_active_0e3e0(scale, &mut stack),
            origin,
            axis: mode & !0xc,
        },
        visited: Vec::new(),
    };
    let models = [
        load_model(&root, "fortif.rlb", b"fr_l_plant.msh"),
        load_model(&root, "parts.rlb", b"u_all_def_a_01.msh"),
    ];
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
    let mut building = Building {
        models,
        nodes,
        scale,
        cache: cache(&rows, "pre"),
        refreshes: 0,
    };
    assert_eq!(
        scan_mesh_7e90(
            &mut building,
            &mut visitor,
            &filter,
            &mut super::SceneArithmetic {
                stack: &mut stack,
                cell: &mut cell,
                mxcsr: &mut mxcsr,
            },
        )
        .unwrap(),
        expected,
    );
    assert_eq!(visitor.visited, expected_visits);
    assert_eq!(stack, fpu_expected);
    assert_eq!((cell, mxcsr), (u32::MAX, initial_mxcsr));

    stack = fpu_input;
    let mut prefix = words(&ray[15..20]);
    let mut tail = words::<4>(&ray[20..24]).map(Some);
    let mut output = RayHit::new(&mut prefix, &mut tail);
    assert_eq!(
        mesh_ray_13fe0(
            &mut building,
            mode,
            &origin,
            &filter,
            Some(&mut output),
            &mut super::SceneArithmetic {
                stack: &mut stack,
                cell: &mut cell,
                mxcsr: &mut mxcsr,
            },
        )
        .unwrap(),
        expected,
    );
    assert_eq!(building.refreshes, 1);
    assert_eq!(building.cache, cache(&rows, "post"));
    assert_eq!(prefix, words(&ray[24..29]));
    assert_eq!(tail, words::<4>(&ray[29..33]).map(Some));
    assert_eq!(stack, fpu_expected);
    assert_eq!((cell, mxcsr), (u32::MAX, initial_mxcsr));
}
