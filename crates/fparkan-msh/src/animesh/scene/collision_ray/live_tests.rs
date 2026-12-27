use crate as msh;
#[path = "../../../../../../tools/oracle/animesh_building_ray.rs"]
mod building;
use super::{
    node_sphere_15b60, scan_mesh_7e90, sphere_scale_active_0e3e0, MeshScanBatchEvent,
    MeshScanNodeEvent, MeshScanTriangleEvent, MeshScanVisitor, NodeSphereQuery,
};
use crate::{decode_msh, validate_msh, ModelAsset, MshError};
use building::{record, stack, word, words, Building};
use fparkan_nres::{decode, ReadProfile};
use fparkan_x87::terrain::world::ray::RayHit;
use std::path::{Path, PathBuf};

struct SphereVisitor {
    query: NodeSphereQuery,
    visited: Vec<u32>,
}

impl MeshScanVisitor<Building<'_>> for SphereVisitor {
    fn node(
        &mut self,
        host: &mut Building<'_>,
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
        _host: &mut Building<'_>,
        event: MeshScanBatchEvent,
        _arithmetic: &mut super::SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        panic!("captured ground ray reached batch {:?}", event)
    }

    fn triangle(
        &mut self,
        _host: &mut Building<'_>,
        event: MeshScanTriangleEvent,
        _arithmetic: &mut super::SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        panic!("captured ground ray reached triangle {:?}", event)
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
    let models = [
        load_model(&root, "fortif.rlb", b"fr_l_plant.msh"),
        load_model(&root, "parts.rlb", b"u_all_def_a_01.msh"),
    ];
    let (mut building, expected_visits) = Building::new(&rows, models.each_ref());
    let scale = building.scale;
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

    building.trace(
        &rows,
        mode,
        &origin,
        &filter,
        &mut output,
        &mut super::SceneArithmetic {
            stack: &mut stack,
            cell: &mut cell,
            mxcsr: &mut mxcsr,
        },
    );
    assert_eq!(tail, words::<4>(&ray[29..33]).map(Some));
}

#[test]
#[ignore = "requires the local AutoDemo class-3 ray capture and two licensed MSH resources"]
fn autodemo_building_ray_33170_forwards_to_the_captured_mesh() {
    use fparkan_terrain::building_ray::ray_33170;
    use fparkan_x87::ngi32::driver::Heap;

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
    let mesh = record(&rows, &["mesh"]);
    assert_eq!((ray.len(), mesh.len()), (34, 26));
    let [scene, provider, receiver] = words::<3>(&ray[..3]);
    assert_eq!(provider, scene.wrapping_add(0x10));
    assert_eq!(receiver, word(mesh[0]).wrapping_add(4));
    let mode = word(ray[3]);
    let models = [
        load_model(&root, "fortif.rlb", b"fr_l_plant.msh"),
        load_model(&root, "parts.rlb", b"u_all_def_a_01.msh"),
    ];
    let (mut building, _) = Building::new(&rows, models.each_ref());
    let mut stack = stack(&rows, "pre");
    let mut mxcsr = word(mesh[6]);
    let mut cell = u32::MAX;

    // Relocate only the caller's stack buffers. The scene, provider and mesh
    // retain the identities established by the capture normalizer.
    const TABLE: u32 = 0x1002_053c;
    const METHOD: u32 = 0x1001_3fe0;
    const ORIGIN: u32 = 0x6000_0000;
    const FILTER: u32 = ORIGIN + 0xc;
    const HIT: u32 = 0x6000_0100;
    let mut heap = Heap::default();
    heap.blocks.insert(scene, vec![0; 0x30 / 4]);
    heap.blocks.insert(receiver - 4, vec![0; 0x2dc / 4]);
    heap.blocks.insert(TABLE, vec![0; 8]);
    heap.blocks.insert(ORIGIN, words::<3>(&ray[4..7]).to_vec());
    heap.blocks.insert(FILTER, words::<8>(&ray[7..15]).to_vec());
    heap.blocks.insert(HIT, words::<9>(&ray[15..24]).to_vec());
    heap.set_word(provider + 0x1c, receiver, 0);
    heap.set_word(receiver, TABLE, 0);
    heap.set_word(TABLE + 0x1c, METHOD, 0);
    let initial_heap = heap.clone();

    let eax = ray_33170(
        &mut heap,
        provider,
        mode,
        ORIGIN,
        FILTER,
        HIT,
        |heap, mesh, slot| {
            assert_eq!((mesh, slot), (receiver, TABLE + 0x1c));
            Ok(heap.word(slot, 0x33185))
        },
        |heap, mesh, method, mode, origin, filter, hit| {
            assert_eq!(
                (mesh, method, origin, filter, hit),
                (receiver, METHOD, ORIGIN, FILTER, HIT)
            );
            let origin = std::array::from_fn(|i| heap.word(origin + i as u32 * 4, 0));
            let filter = std::array::from_fn(|i| heap.word(filter + i as u32 * 4, 0));
            let mut prefix = std::array::from_fn(|i| heap.word(hit + i as u32 * 4, 0));
            let mut tail = std::array::from_fn(|i| Some(heap.word(hit + 20 + i as u32 * 4, 0)));
            let result = building.trace(
                &rows,
                mode,
                &origin,
                &filter,
                &mut RayHit::new(&mut prefix, &mut tail),
                &mut super::SceneArithmetic {
                    stack: &mut stack,
                    cell: &mut cell,
                    mxcsr: &mut mxcsr,
                },
            );
            if result != 0 {
                for (i, value) in prefix
                    .into_iter()
                    .chain(tail.map(Option::unwrap))
                    .enumerate()
                {
                    heap.set_word(hit + i as u32 * 4, value, 0);
                }
            }
            Ok::<_, MshError>(result)
        },
    )
    .unwrap();
    assert_eq!(eax, word(ray[33]));
    assert_eq!(eax, 0);
    assert_eq!(heap, initial_heap);
    for i in 0..9 {
        assert_eq!(heap.word(HIT + i as u32 * 4, 0), word(ray[24 + i]));
    }
}
