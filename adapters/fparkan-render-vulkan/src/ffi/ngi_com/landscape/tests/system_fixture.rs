use std::sync::Arc;

use crate::ffi::ngi_com::Dx7;
use crate::ffi::NgiFiles;

use super::super::mesh::tests::install_mesh_ee54;
use fparkan_x87::ngi32::driver::Heap;

fn put_word(bytes: &mut Vec<u8>, word: u32) {
    bytes.extend(word.to_le_bytes());
}

// One area with a triangular boundary and one empty grid cell. The area has
// no world-object links, so this fixture exercises the stock empty-link path.
fn system_map() -> Vec<u8> {
    let mut payload = vec![0; 0x38];
    payload[0x30..0x34].copy_from_slice(&3u32.to_le_bytes());
    for point in [[-1.0f32, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.0]] {
        for coordinate in point {
            put_word(&mut payload, coordinate.to_bits());
        }
    }
    // Three 8-byte vertex link records.
    payload.extend([0; 3 * 8]);
    put_word(&mut payload, 1);
    put_word(&mut payload, 1);
    payload.extend(0u16.to_le_bytes());

    let mut bytes = Vec::new();
    let directory = (16 + payload.len()).next_multiple_of(4);
    for word in [0x7365_524e, 0x100, 1, (directory + 64) as u32] {
        put_word(&mut bytes, word);
    }
    bytes.extend(&payload);
    bytes.resize(directory, 0);
    for word in [12, 1, 0, payload.len() as u32, 0] {
        put_word(&mut bytes, word);
    }
    bytes.push(b'a');
    bytes.extend([0; 35]);
    put_word(&mut bytes, 16);
    put_word(&mut bytes, 0);
    bytes
}

fn build_dat() -> Vec<u8> {
    let mut bytes = Vec::new();
    for &(name, _) in &fparkan_x87::arealmap::system_owner::BUILD_DAT_CATEGORIES {
        bytes.extend(name.as_bytes());
        bytes.extend(b" 0\r\n");
    }
    bytes
}

struct FixtureFiles {
    mesh: Arc<[u8]>,
    map: Arc<[u8]>,
    build_dat: Arc<[u8]>,
}

impl NgiFiles for FixtureFiles {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        if name.eq_ignore_ascii_case(b"DATA\\MAPS\\test\\land.msh") {
            Some(Arc::clone(&self.mesh))
        } else if name.eq_ignore_ascii_case(b"DATA\\MAPS\\test\\land.map") {
            Some(Arc::clone(&self.map))
        } else if name.eq_ignore_ascii_case(b"BuildDat.lst") {
            Some(Arc::clone(&self.build_dat))
        } else {
            None
        }
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        self.read(name).map(|_| 0x20)
    }
}

pub(super) fn install(dx7: &mut Dx7, height: u32) -> Arc<[u8]> {
    let mesh = install_mesh_ee54(dx7, height);
    dx7.set_files(Arc::new(FixtureFiles {
        mesh: Arc::clone(&mesh),
        map: system_map().into(),
        build_dat: build_dat().into(),
    }));
    mesh
}

pub(super) fn allocations(base: u32, list: u32, group: u32) -> impl Iterator<Item = u32> {
    [base, list]
        .into_iter()
        .chain(super::LISTS.map(|(_, address, _, _)| address))
        .chain(super::NAMES)
        .chain([group, COLL, EFFECT])
        .chain((0..199).map(|i| 0x4100_0000 + i * 0x1_0000))
        .chain([super::LIBRARY, super::GRID])
        .chain(super::CELLS.into_iter().flatten())
}

const SYSTEM: u32 = 0x4100_0000;
pub(super) const EFFECT: u32 = 0x4200_0000;
pub(super) const COLL: u32 = 0x4300_0000;
const MAP_VIEW: u32 = 0x4000_0000;
const GROUPS: u32 = 0x1004_2ff8;

fn slot(index: u32) -> u32 {
    SYSTEM + index * 0x1_0000
}

pub(super) fn initialize(heap: &mut Heap) {
    super::super::system_globals::initialize(heap);
    for (address, value) in [
        (0x1001_e470, 0x1000_3ca0u32),
        (0x1001_e47c, 0x1000_3d20),
        (0x1001_e4c0, 0x1000_4d50),
        (0x1001_e4c8, 0x1000_3bd0),
    ] {
        heap.map_module(address, Arc::from(value.to_le_bytes()));
    }
}

// BuildDat's arrays remain owned by the module after the System is destroyed.
pub(super) fn expect_globals(heap: &mut Heap, active: bool) {
    for offset in [0x120, 0x124, 0x12c] {
        heap.set_word(0x09ff_0000 + offset, 0, 0);
    }
    heap.set_word(0x1004_2d88, 1, 0);
    heap.set_word(0x1004_2d8c, u32::from(active), 0);
    heap.set_word(0x1004_2d90, 1, 0);
    for i in 0..12 {
        let group = GROUPS + i * 0x58;
        let address = slot(183 + i);
        heap.set_word(group + 0x4c, 16, 0);
        heap.set_word(group + 0x50, address + 4, 0);
        let mut words = vec![0xbaad_f00d; 49];
        words[0] = 16;
        for row in words[1..].chunks_exact_mut(3) {
            row.copy_from_slice(&[0x1003_9be8, 0, 0]);
        }
        assert!(heap.blocks.insert(address, words).is_none());
    }
}

pub(super) fn assert_system(actual: &Heap, scene: u32) {
    assert_eq!(actual.word(scene + 0x7be8, 0), SYSTEM);
    assert_eq!(actual.word(SYSTEM, 0), 0x1003_9810);
    assert_eq!(actual.word(SYSTEM + 0xc, 0), scene);
    assert_eq!(actual.word(SYSTEM + 0x28, 0), 1);
    assert_eq!(actual.word(SYSTEM + 0x3c, 0), 1);
    assert_eq!(actual.word(SYSTEM + 0x30, 0), slot(196) + 4);
    assert_eq!(actual.word(SYSTEM + 0x44, 0), slot(197) + 4);
    assert_eq!(actual.word(SYSTEM + 0x1bc, 0), 1);
    assert_eq!(actual.word(SYSTEM + 0x1c0, 0), 1);
    assert_eq!(actual.word(SYSTEM + 0x1c4, 0), slot(198));
    let library = actual.word(SYSTEM + 0x1c, 0);
    let payload = actual.word(SYSTEM + 0x20, 0);
    assert_eq!(library, slot(195));
    assert_eq!(actual.word(library, 0), 0x1003_18bc);
    assert_eq!(actual.word(library + 8, 0), MAP_VIEW);
    let name = actual.word(library + 0x10, 0);
    assert!(actual
        .bytes(name, 0)
        .starts_with(b"DATA\\MAPS\\test\\land.map\0"));
    let map = system_map();
    assert_eq!(&*actual.views[&MAP_VIEW], map);
    assert_eq!(&actual.bytes(payload, 0)[..126], &map[16..142]);
    assert_eq!(actual.word(SYSTEM + 0x1c8, 0), payload + 124);
    assert_eq!(actual.word(slot(198), 0), 1);
    let row = slot(196) + 4;
    assert_eq!(actual.word(row + 4, 0), payload);
    assert_eq!(actual.word(row + 8, 0), 3);
    assert_eq!(actual.word(row + 0xc, 0), payload + 0x38);
    assert_eq!(actual.word(row + 0x10, 0), payload + 0x5c);
    for (offset, bits) in [
        (0x14, (-1.0f32).to_bits()),
        (0x18, (-1.0f32).to_bits()),
        (0x1c, 1.0f32.to_bits()),
        (0x20, 1.0f32.to_bits()),
        (0x24, u32::MAX),
        (0x3c, 0),
    ] {
        assert_eq!(actual.word(row + offset, 0), bits, "area + {offset:x}");
    }
}

// Audit System ownership separately, then compare the complete Terrain heap.
pub(super) fn assert_active_heap(actual: &Heap, expected: &Heap, scene: u32) {
    assert_system(actual, scene);
    assert_eq!(actual.word(scene + 0x7be4, 0), EFFECT);
    assert_eq!(actual.word(scene + 0x7bec, 0), COLL);
    let coll = [
        0x1003_c178,
        0x1003_c170,
        scene,
        0,
        0,
        0,
        0,
        0x1003_c1a0,
        0,
        0,
        0,
        0x1003_c19c,
        0,
        0,
        0,
        0,
        0,
    ];
    assert_eq!(actual.blocks[&COLL], coll);
    let mut effect = vec![0xbaad_f00d; 0xb8 / 4];
    for (offset, value) in [
        (0x00, 0x1001_e478),
        (0x04, 0x1001_e470),
        (0x08, scene),
        (0x44, 0x1001_e4d4),
        (0x54, 0x1001_e4e0),
        (0x64, 0x1001_e4e0),
        (0x74, 0x1001_e4d0),
        (0x84, 0x1001_e4cc),
        (0x98, 0xffff_fffe),
        (0xa8, 8),
    ] {
        effect[offset / 4] = value;
    }
    for offset in (0x0c..=0x40).step_by(4).chain([
        0x48, 0x4c, 0x50, 0x58, 0x5c, 0x60, 0x68, 0x6c, 0x70, 0x78, 0x7c, 0x80, 0x88, 0x8c, 0x90,
        0x94, 0x9c, 0xa0, 0xa4, 0xac, 0xb0, 0xb4,
    ]) {
        effect[offset / 4] = 0;
    }
    assert_eq!(actual.blocks[&EFFECT], effect, "Effect manager contents");
    let library = actual.word(SYSTEM + 0x1c, 0);
    let name = actual.word(library + 0x10, 0);
    let payload = actual.word(SYSTEM + 0x20, 0);
    let mut terrain = actual.clone();
    assert!(terrain.blocks.remove(&EFFECT).is_some());
    assert!(terrain.blocks.remove(&COLL).is_some());
    for i in 0..199 {
        let address = slot(i);
        let live = matches!(i, 0 | 2 | 4..=166 | 176 | 178 | 180 | 182..=198);
        assert_eq!(
            terrain.blocks.contains_key(&address),
            live,
            "System slot {i}"
        );
        if !(183..=194).contains(&i) {
            terrain.blocks.remove(&address);
        }
    }
    assert!(terrain.blocks.remove(&name).is_some());
    assert!(terrain.blocks.remove(&payload).is_some());
    assert!(terrain.views.remove(&MAP_VIEW).is_some());
    assert_eq!(
        terrain.blocks.keys().collect::<Vec<_>>(),
        expected.blocks.keys().collect::<Vec<_>>(),
        "Terrain block addresses"
    );
    for (&address, words) in &expected.blocks {
        let actual = &terrain.blocks[&address];
        assert_eq!(actual.len(), words.len(), "block {address:08x} size");
        if let Some((index, (&actual, &expected))) = actual
            .iter()
            .zip(words)
            .enumerate()
            .find(|(_, (a, b))| a != b)
        {
            panic!(
                "block {address:08x} + {:#x}: actual {actual:08x}, expected {expected:08x}",
                index * 4
            );
        }
    }
    assert_eq!(
        terrain.views.keys().collect::<Vec<_>>(),
        expected.views.keys().collect::<Vec<_>>()
    );
    for (&address, bytes) in &expected.views {
        assert_eq!(&terrain.views[&address], bytes, "view {address:08x}");
    }
    assert_eq!(terrain.modules, expected.modules);
}

pub(super) fn releases(heap: &Heap) -> Vec<[u32; 4]> {
    let library = heap.word(SYSTEM + 0x1c, 0);
    let name = heap.word(library + 0x10, 0);
    let payload = heap.word(SYSTEM + 0x20, 0);
    let mut log = vec![
        [2, slot(198), 0, 0],
        [1, name, 0, 0],
        [2, slot(195), 0, 0],
        [1, payload, 0, 0],
    ];
    for i in [182, 180, 178, 176]
        .into_iter()
        .chain((4..=166).rev())
        .chain([2, 197])
    {
        log.push([2, slot(i), 0, 0]);
    }
    // +2b1d0 destroys the primary vector in reverse cookie order. Each
    // primary row releases its height buffer before its older link buffer.
    let rows = heap.word(SYSTEM + 0x30, 0);
    if rows != 0 {
        let count = heap.word(rows - 4, 0);
        for index in (0..count).rev() {
            let row = rows + index * 0x78;
            for offset in [0x70, 0x5c] {
                let allocation = heap.word(row + offset, 0);
                if allocation != 0 {
                    log.push([2, allocation, 0, 0]);
                }
            }
        }
    }
    for i in [196, 0] {
        log.push([2, slot(i), 0, 0]);
    }
    log
}

pub(super) fn construction_releases() -> Vec<[u32; 4]> {
    [
        1, 3, 167, 169, 171, 173, 168, 175, 170, 177, 172, 179, 174, 181,
    ]
    .into_iter()
    .map(|i| [2, slot(i), 0, 0])
    .chain(super::NAMES.map(|address| [2, address, 0, 0]))
    .collect()
}
