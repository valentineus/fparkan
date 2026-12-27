use super::*;
use crate::ffi::dx7_tests::started_textures;

const WORLD: u32 = 0x3100_0000;
const QUEUE: u32 = 0x3101_0000;
const LAND: u32 = 0x3102_0000;
const GRID: u32 = 0x3103_0000;
const ROW: u32 = 0x3104_0000;
const LIST: u32 = 0x3105_0000;

fn put(heap: &mut Heap, address: u32, value: u32) {
    heap.set_word(address, value, 0);
}

#[test]
fn world_ray_uses_the_landscape_child_query_and_preserves_the_hit() {
    let (mut dx7, _) = started_textures();
    let mut heap = Heap::default();
    for (base, words) in [
        (WORLD, 3),
        (QUEUE, 1),
        (LAND, 0x7d40 / 4),
        (GRID, 9),
        (ROW, 3),
        (LIST, 1),
    ] {
        heap.blocks.insert(base, vec![0; words]);
    }
    for (address, value) in [
        (WORLD, WORLD_TABLE),
        (WORLD + 8, QUEUE),
        (QUEUE, WORLD_QUEUE),
        (LAND, 0x1006_44d0),
        (LAND + 4, LANDSCAPE_SCENE),
        (LAND + 0x138, LANDSCAPE_RAY),
        (LAND + 0x7b60, GRID),
        (LAND + 0x7b70, ROW),
        (LAND + 0x7c0c, LIST),
        (GRID + 0x14, 0x3f80_0000),
        (GRID + 0x18, 0x3f80_0000),
        (GRID + 0x1c, 1),
        (GRID + 0x20, 1),
    ] {
        put(&mut heap, address, value);
    }
    let mut classes = vec![0; 3003];
    classes[3002] = LAND + 4;
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let mut prefix = [0xaabb_ccdd; 5];
    let mut tail = [None; 4];
    let before = heap.clone();
    let origin = [0; 3];
    let filter = [0; 8];
    let mut hit = RayHit::new(&mut prefix, &mut tail);
    assert_eq!(
        cast_world_ray(
            &mut heap,
            &mut stack,
            &mut dx7,
            &classes,
            &mut errno,
            WORLD,
            TERRAIN + 0x171d0,
            0,
            &origin,
            &filter,
            &mut hit
        ),
        Ok(0)
    );
    assert_eq!(heap, before);
    assert_eq!(prefix, [0xaabb_ccdd; 5]);
    assert_eq!(tail, [None; 4]);
    assert_eq!(errno, 0);

    classes[3001] = 1;
    let mut hit = RayHit::new(&mut prefix, &mut tail);
    assert_eq!(
        cast_world_ray(
            &mut heap,
            &mut stack,
            &mut dx7,
            &classes,
            &mut errno,
            WORLD,
            TERRAIN + 0x171d0,
            0,
            &origin,
            &filter,
            &mut hit
        ),
        Ok(0)
    );
    assert_eq!(heap, before);
    assert_eq!(prefix, [0xaabb_ccdd; 5]);
    assert_eq!(tail, [None, None, None, Some(0x7f7f_ffff)]);
    assert_eq!(errno, 0);
}

// The same source streams and probe as check-terrain-height.cpp. Only the
// pointers are relocated into the shared heap; the face and node bytes are raw.
#[test]
#[ignore = "requires the licensed AutoDemo Land.msh"]
fn autodemo_world_ray_returns_the_native_face() {
    check_native_world_ray(
        [0x43d1_0d35, 0x4433_5bb6, 0x42bd_0506],
        0,
        0x274,
        0x8000_0000,
        0x460b_906b,
        NativeRayState {
            tail: [0; 4],
            status: 0x0020,
            errno: 0x7654_3210,
        },
    );
}

#[test]
#[ignore = "requires the licensed AutoMAP Land.msh"]
fn automap_world_ray_returns_the_native_face() {
    check_native_world_ray(
        [0x43df_4000, 0x4394_d99a, 0x4cbe_bc20],
        0x400,
        0x1f6,
        0x3bd3_33b8,
        0x5a0e_1bca,
        NativeRayState {
            tail: [0x4bde_1888, 0x03aa_4d18, 0, 0x0257_feef],
            status: 0x4000,
            errno: 2,
        },
    );
}

struct NativeRayState {
    // The captured tail contains opaque words, including the native System
    // address. A successful hit overwrites all four words without dereferencing them.
    tail: [u32; 4],
    status: u16,
    errno: u32,
}

fn check_native_world_ray(
    origin: [u32; 3],
    filter_flags: u32,
    face: u32,
    height: u32,
    distance_squared: u32,
    initial: NativeRayState,
) {
    use std::path::PathBuf;

    const NODES: u32 = 0x3200_0000;
    const SLOTS: u32 = 0x3210_0000;
    const POSITIONS: u32 = 0x3220_0000;
    const FACES: u32 = 0x3230_0000;
    const DIRECTORY: u32 = 0x3240_0000;

    fn word(bytes: &[u8], offset: usize) -> u32 {
        u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }
    fn map_bytes(heap: &mut Heap, address: u32, bytes: &[u8]) {
        let words = bytes
            .chunks(4)
            .map(|chunk| {
                let mut value = [0; 4];
                value[..chunk.len()].copy_from_slice(chunk);
                u32::from_le_bytes(value)
            })
            .collect();
        assert!(heap.blocks.insert(address, words).is_none());
    }

    let root = std::env::var_os("FPARKAN_GOG_ROOT").map_or_else(
        || PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"),
        PathBuf::from,
    );
    let bytes = std::fs::read(root.join("DATA/MAPS/AutoMAP/Land.msh")).unwrap();
    assert_eq!(word(&bytes, 12) as usize, bytes.len());
    let count = word(&bytes, 8) as usize;
    let directory = bytes.len() - count * 64;
    let stream = |kind| {
        let row = (0..count)
            .map(|i| directory + i * 64)
            .find(|&row| word(&bytes, row) == kind)
            .unwrap();
        let start = word(&bytes, row + 56) as usize;
        let size = word(&bytes, row + 12) as usize;
        (
            &bytes[start..start + size],
            word(&bytes, row + 4),
            word(&bytes, row + 8),
        )
    };
    let (nodes, total, width) = stream(1);
    let (slots, _, _) = stream(2);
    let (positions, _, _) = stream(3);
    let (faces, face_count, _) = stream(21);
    assert_ne!(width, 0);

    let (mut dx7, _) = started_textures();
    let mut heap = Heap::default();
    for (base, words) in [
        (WORLD, 3),
        (QUEUE, 1),
        (LAND, 0x7d40 / 4),
        (GRID, 10),
        (ROW, total as usize * 3),
        (LIST, 100),
    ] {
        heap.blocks.insert(base, vec![0; words]);
    }
    for (address, data) in [
        (NODES, nodes),
        (SLOTS, slots),
        (POSITIONS, positions),
        (FACES, faces),
    ] {
        map_bytes(&mut heap, address, data);
    }
    let entries = (0..face_count).flat_map(|i| [FACES + i * 28, 0]).collect();
    heap.blocks.insert(DIRECTORY, entries);
    let mut setup_stack = X87Stack::EMPTY;
    let grid = RayGrid::from_bounds(
        &mut setup_stack,
        [word(slots, 0), word(slots, 4)],
        [word(slots, 0x94), word(slots, 0x98)],
        [word(slots, 0xa0), word(slots, 0xa4)],
        [width, total / width],
    );
    for (address, value) in [
        (WORLD, WORLD_TABLE),
        (WORLD + 8, QUEUE),
        (QUEUE, WORLD_QUEUE),
        (LAND, 0x1006_44d0),
        (LAND + 4, LANDSCAPE_SCENE),
        (LAND + 0x124, 0x1100_0000),
        (LAND + 0x138, LANDSCAPE_RAY),
        (LAND + 0x13c, 0x1006_43d0),
        (LAND + 0x148, NODES),
        (LAND + 0x14c, SLOTS),
        (LAND + 0x170, LAND + 0x7c48),
        (LAND + 0x278, DIRECTORY),
        (LAND + 0x27c, face_count),
        (LAND + 0x294, POSITIONS),
        (LAND + 0x298, 12),
        (LAND + 0x29c, POSITIONS),
        (LAND + 0x2a0, 12),
        (LAND + 0x7b60, GRID),
        (LAND + 0x7b64, ROW),
        (LAND + 0x7b70, ROW),
        (LAND + 0x7c0c, LIST),
        (LAND + 0x7c10, 101),
        (LAND + 0x7c14, 100),
        (LAND + 0x7c24, 0x10),
    ] {
        put(&mut heap, address, value);
    }
    for (offset, pair) in [
        (4, grid.origin),
        (0xc, grid.step),
        (0x14, grid.inverse),
        (0x1c, grid.counts),
    ] {
        put(&mut heap, GRID + offset, pair[0]);
        put(&mut heap, GRID + offset + 4, pair[1]);
    }
    let mut classes = vec![0; 3003];
    classes[3001] = 1;
    classes[3002] = LAND + 4;
    let mut stack = X87Stack {
        status: initial.status,
        ..X87Stack::EMPTY
    };
    let mut errno = initial.errno;
    let mut prefix = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX];
    let mut tail = initial.tail.map(Some);
    let mut filter = [0; 8];
    filter[0] = 0xa;
    filter[5] = filter_flags;
    assert_eq!(
        cast_world_ray(
            &mut heap,
            &mut stack,
            &mut dx7,
            &classes,
            &mut errno,
            WORLD,
            TERRAIN + 0x171d0,
            2,
            &origin,
            &filter,
            &mut RayHit::new(&mut prefix, &mut tail),
        ),
        Ok(1)
    );
    assert_eq!(prefix, [0x1100_0000, u32::MAX, face, 0, face]);
    assert_eq!(
        tail,
        [
            Some(origin[0]),
            Some(origin[1]),
            Some(height),
            Some(distance_squared)
        ]
    );
    assert_eq!(heap.word(LAND + 0x7c10, 0), 0);
    assert_eq!(
        (stack.status, stack.tags, errno),
        (0x0120, 0xffff, initial.errno)
    );
    let mut children = RayChildren::Scene(LAND + 4);
    let mut host = WorldRayHost {
        heap: &mut heap,
        dx7: &mut dx7,
        classes: &classes,
        errno: &mut errno,
    };
    assert_eq!(
        host.children(LAND + 4, &origin, &origin, 0, &mut children, &mut stack),
        Ok(0)
    );
    assert_eq!(children, RayChildren::List(LIST));
    assert_eq!(errno, initial.errno);
}
