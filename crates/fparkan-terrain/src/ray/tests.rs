use super::*;
use fparkan_nres::{NresDocument, ReadProfile};
use fparkan_terrain_format::{decode_land_map, decode_land_msh};
use std::path::{Path, PathBuf};

fn read(path: &Path) -> NresDocument {
    let bytes = std::fs::read(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    fparkan_nres::decode(bytes.into(), ReadProfile::Compatible).unwrap()
}

#[test]
#[ignore = "requires the licensed AutoDemo map"]
fn autodemo_collision_uses_the_retained_mesh_words() {
    let gog = std::env::var_os("FPARKAN_GOG_ROOT").map_or_else(
        || PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"),
        PathBuf::from,
    );
    let folder = gog.join("DATA/MAPS/AutoMAP");
    let mesh = decode_land_msh(&read(&folder.join("Land.msh"))).unwrap();
    let map = decode_land_map(&read(&folder.join("Land.map"))).unwrap();
    let world = TerrainWorld::from_land_assets(&mesh, &map).unwrap();
    let landscape = world.landscape_collision().unwrap();
    assert!(std::ptr::eq(landscape.source, world.source_mesh().unwrap()));

    let mut stack = X87Stack::EMPTY;
    assert_eq!(landscape.probe_top(&mut stack), Some(0x42bd_0506));
    assert_eq!(
        landscape.grid_source(),
        Some(CollisionGridSource {
            origin: [0, 0],
            cell_min: [0, 0],
            cell_max: [0x4314_d653; 2],
            total: 64,
            width: 8,
        })
    );
    assert_eq!(landscape.static_face_span(20), Some(628..630));
    assert_eq!(landscape.static_face_span(64), None);
    let face = landscape.static_face(628).unwrap();
    assert_eq!(face.flags.0, 0x600);
    assert_eq!(face.vertices, [715, 716, 717]);
    assert_eq!(
        face.vertices.map(|index| landscape.vertex(index).unwrap()),
        [
            [0x43df_417c, 0x4414_d653, 0],
            [0x43df_417c, 0x443a_0be8, 0],
            [0x4394_d653, 0x443a_0be8, 0],
        ]
    );
}
