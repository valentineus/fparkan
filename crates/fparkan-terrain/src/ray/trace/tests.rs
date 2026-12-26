use super::*;
use crate::TerrainWorld;
use fparkan_nres::{NresDocument, ReadProfile};
use fparkan_terrain_format::{decode_land_map, decode_land_msh};
use std::path::{Path, PathBuf};

fn read(path: &Path) -> NresDocument {
    let bytes = std::fs::read(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    fparkan_nres::decode(bytes.into(), ReadProfile::Compatible).unwrap()
}

struct NoAlternateReads;

impl DynamicFaceRows for NoAlternateReads {
    fn count(&mut self, cell: u32) -> Result<i32, LandscapeTraceError> {
        Err(LandscapeTraceError::DynamicRow { rva: 0x150f5, cell })
    }

    fn ordinal(&mut self, cell: u32, index: u32) -> Result<u32, LandscapeTraceError> {
        Err(LandscapeTraceError::DynamicOrdinal {
            rva: 0x1510d,
            cell,
            index,
        })
    }
}

#[test]
fn grid_keeps_signed_division_and_m32_step_order() {
    let mut stack = X87Stack::EMPTY;
    let mut input = CollisionGridSource {
        origin: [0, 0x8000_0000],
        cell_min: [0x3f80_0000, 0],
        cell_max: [0x4040_0000, 0x3f00_0000],
        total: (-13_i32) as u32,
        width: 4,
    };
    assert_eq!(
        input.ray_grid(&mut stack).unwrap(),
        RayGrid {
            origin: [0, 0x8000_0000],
            step: [0x4000_0000, 0x3f00_0000],
            inverse: [0x3f00_0000, 0x4000_0000],
            counts: [4, (-3_i32) as u32],
        }
    );
    let before = stack;
    input.width = 0;
    assert_eq!(
        input.ray_grid(&mut stack),
        Err(LandscapeTraceError::GridDivision {
            rva: 0xf14f,
            total: input.total,
            width: 0
        })
    );
    assert_eq!(stack, before);
}

#[test]
#[ignore = "requires licensed AutoDemo Land.msh and Land.map"]
fn autodemo_cast_returns_the_native_landscape_hit() {
    let gog = std::env::var_os("FPARKAN_GOG_ROOT").map_or_else(
        || PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"),
        PathBuf::from,
    );
    let dir = gog.join("DATA/MAPS/AutoMAP");
    let mesh = decode_land_msh(&read(&dir.join("Land.msh"))).unwrap();
    let map = decode_land_map(&read(&dir.join("Land.map"))).unwrap();
    let world = TerrainWorld::from_land_assets(&mesh, &map).unwrap();
    let landscape = world.landscape_collision().unwrap();
    let mut init_stack = X87Stack::EMPTY;
    let grid = landscape
        .grid_source()
        .unwrap()
        .ray_grid(&mut init_stack)
        .unwrap();
    let mut rows = NoAlternateReads;
    let mut provider = landscape.ray_provider(
        LandscapeTraceState {
            grid,
            flags: 0x10,
            scene_id: 0x1100_0000,
            normal_scale: 0x3800_0100,
        },
        &mut rows,
    );
    let mut stack = X87Stack {
        status: 0x0020,
        ..X87Stack::EMPTY
    };
    let mut errno = 0x7654_3210;
    let mut prefix = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX];
    let mut tail = [None; 4];
    let mut hit = RayHit::new(&mut prefix, &mut tail);
    assert_eq!(
        provider.trace(
            &mut stack,
            &mut errno,
            2,
            &[0x43d1_0d35, 0x4433_5bb6, 0x42bd_0506],
            &[0xa, 0, 0, 0, 0, 0, 0, 0],
            &mut hit,
        ),
        Ok(1)
    );
    assert_eq!(prefix, [0x1100_0000, u32::MAX, 0x274, 0, 0x274]);
    assert_eq!(
        tail,
        [
            Some(0x43d1_0d35),
            Some(0x4433_5bb6),
            Some(0x8000_0000),
            Some(0x460b_906b)
        ]
    );
    assert_eq!((stack.status, stack.tags), (0x4020, 0xffff));
    assert_eq!(errno, 0x7654_3210);
}
