use super::*;
use crate::misload::construct_trf_028d0;
use crate::misload::factory::{
    delete_scene_02700, delete_scene_04cf0, load_research_025f0, release_trf_02a20,
};
use crate::ngi32::construct::CtorData;
use crate::ngi32::resfile::{self, LibraryDocuments};
use crate::ngi32::texture_object::NO_EMMS;
use crate::X87Stack;
use std::path::PathBuf;
use std::sync::Arc;

mod factory_stops;

const LIB: u32 = 0x20000;
const FIRST: u32 = 0x30000;
const SECOND: u32 = 0x31000;
const VIEW: u32 = 0x100000;
const IMAGE: u32 = 0x1000_0000;
const PATH: u32 = 0x1234;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    Open(u32, u32),
    Directory(u32, u32),
    Find(u32, u32, u32),
    Data(u32, u32, u32, u32),
    Copy(u32, u32, u32, u32),
    Allocate(u32, u32),
    Free(u32, u32),
    Release(u32, u32),
    Mode(u32),
}

struct Host {
    events: Vec<Event>,
    documents: LibraryDocuments,
    ctor: CtorData,
    next: u32,
    mode: u32,
    fail_open: bool,
    refuse_allocation_at: Option<u32>,
    watch: Option<u32>,
    snapshots: Vec<Vec<u32>>,
}

impl Host {
    fn observe(&mut self, heap: &Heap) {
        if let Some(owner) = self.watch {
            self.snapshots
                .push((0..0x80 / 4).map(|i| heap.word(owner + i * 4, 0)).collect());
        }
    }
}

impl TrfLoadHost for Host {
    fn open_resource(&mut self, heap: &mut Heap, path: u32, rva: u32) -> u32 {
        self.events.push(Event::Open(path, rva));
        if self.fail_open {
            return 0;
        }
        assert_eq!(path, PATH);
        let references = heap.word(LIB + 0x14, rva);
        heap.set_word(LIB + 0x14, references + 1, rva);
        LIB
    }

    fn directory(&mut self, heap: &mut Heap, library: u32, rva: u32) -> u32 {
        self.events.push(Event::Directory(library, rva));
        resfile::directory_df80(heap, library)
    }

    fn find_type(&mut self, heap: &mut Heap, library: u32, tag: u32, rva: u32) -> u32 {
        self.events.push(Event::Find(library, tag, rva));
        resfile::find_type_11f20(&mut self.documents, heap, library, tag)
    }

    fn data(&mut self, heap: &mut Heap, library: u32, index: u32, flags: u32, rva: u32) -> u32 {
        self.events.push(Event::Data(library, index, flags, rva));
        resfile::data_11f80(&mut self.documents, heap, library, index, flags)
    }

    fn copy_entry(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        library: u32,
        index: u32,
        dst: u32,
        rva: u32,
    ) {
        self.events.push(Event::Copy(library, index, dst, rva));
        assert_eq!(
            resfile::copy_entry_12010(heap, &self.ctor, stack, library, index, dst),
            1
        );
    }

    fn allocate(&mut self, heap: &mut Heap, size: u32, rva: u32) -> u32 {
        self.events.push(Event::Allocate(size, rva));
        if self.refuse_allocation_at == Some(rva) {
            return 0;
        }
        let base = self.next;
        self.next += 0x10000;
        assert!(size < 0x10000);
        assert!(heap
            .blocks
            .insert(base, vec![0xbaad_f00d; (size as usize).div_ceil(4).max(1)])
            .is_none());
        base
    }

    fn free(&mut self, heap: &mut Heap, address: u32, rva: u32) {
        self.events.push(Event::Free(address, rva));
        self.observe(heap);
        if address != 0 {
            assert!(heap.blocks.remove(&address).is_some());
        }
    }

    fn release_library(&mut self, heap: &mut Heap, library: u32, rva: u32) -> Result<(), u32> {
        self.events.push(Event::Release(library, rva));
        self.observe(heap);
        assert_eq!(library, LIB);
        let references = heap.word(library + 0x14, rva);
        assert!(references > 0);
        // The fixture retains the already-bound view after its last reference.
        heap.set_word(library + 0x14, references - 1, rva);
        Ok(())
    }

    fn network_mode(&mut self, _heap: &mut Heap, rva: u32) -> Result<u32, u32> {
        self.events.push(Event::Mode(rva));
        Ok(self.mode)
    }
}

fn fixture(bytes: Arc<[u8]>) -> (Heap, Host, X87Stack) {
    let document =
        fparkan_nres::decode(Arc::clone(&bytes), fparkan_nres::ReadProfile::Compatible).unwrap();
    let count = document.entry_count() as u32;
    let directory = VIEW + document.directory_offset();
    let mut heap = Heap::default();
    heap.map_view(VIEW, bytes);
    let mut library = vec![0; 0x68 / 4];
    library[0] = resfile::LIBRARY_VTABLE;
    library[1] = count;
    library[2] = VIEW;
    library[3] = directory;
    heap.blocks.insert(LIB, library);
    for owner in [FIRST, SECOND] {
        heap.blocks.insert(owner, vec![0xa5a5_a5a5; 0x80 / 4]);
        construct_trf_028d0(&mut heap, owner, owner + 0x1000, IMAGE);
    }
    let mut ctor = CtorData::default();
    ctor.dispatch[(0x3a1b8 - 0x3a058) / 4] = 0x1002_6070;
    ctor.dispatch[crate::ngi32::texture_object::FINISH_ROWS] = NO_EMMS;
    let host = Host {
        events: Vec::new(),
        documents: LibraryDocuments::default(),
        ctor,
        next: 0x400000,
        mode: u32::MAX,
        fail_open: false,
        refuse_allocation_at: None,
        watch: None,
        snapshots: Vec::new(),
    };
    (heap, host, X87Stack::EMPTY)
}

fn synthetic_without(missing: Option<u8>) -> Arc<[u8]> {
    synthetic_flags(missing, &[1, 0, 1])
}

fn synthetic_flags(missing: Option<u8>, flags: &[u8]) -> Arc<[u8]> {
    let payloads: [&[u8]; 12] = [
        &[],
        flags,
        &[],
        &[2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0],
        &[0x11; 12],
        &[0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0],
        &[0x22; 8],
        &[6],
        &[7],
        &[8],
        &[9],
        &[10],
    ];
    let tags = *b"01B23456789A";
    let mut bytes = vec![0; 16];
    let mut rows = Vec::new();
    for (i, payload) in payloads.into_iter().enumerate() {
        if missing == Some(tags[i]) {
            continue;
        }
        while bytes.len() % 4 != 0 {
            bytes.push(0);
        }
        let offset = bytes.len() as u32;
        bytes.extend_from_slice(payload);
        let mut row = [0u8; 64];
        row[..4].copy_from_slice(&[b'T', b'R', b'F', tags[i]]);
        let attr1 = match i {
            0 => flags.len() as u32,
            3 | 5 => 3u32,
            2 => 395,
            _ => 0,
        };
        row[4..8].copy_from_slice(&attr1.to_le_bytes());
        if i == 0 {
            row[8..12].copy_from_slice(&3u32.to_le_bytes());
        }
        row[12..16].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        row[20..24].copy_from_slice(&[b'T', b'R', b'F', tags[i]]);
        row[56..60].copy_from_slice(&offset.to_le_bytes());
        row[60..64].copy_from_slice(&(rows.len() as u32).to_le_bytes());
        rows.push(row);
    }
    while bytes.len() % 4 != 0 {
        bytes.push(0);
    }
    let count = rows.len() as u32;
    for row in rows {
        bytes.extend_from_slice(&row);
    }
    let size = bytes.len() as u32;
    bytes[..4].copy_from_slice(b"NRes");
    bytes[4..8].copy_from_slice(&0x100u32.to_le_bytes());
    bytes[8..12].copy_from_slice(&count.to_le_bytes());
    bytes[12..16].copy_from_slice(&size.to_le_bytes());
    Arc::from(bytes)
}

fn entry(bytes: &[u8], suffix: u8) -> Option<(u32, u32, usize, usize)> {
    let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let directory = bytes.len() - count * 64;
    for row in bytes[directory..].chunks_exact(64) {
        if row[..4] == [b'T', b'R', b'F', suffix] {
            let word = |offset| u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap());
            return Some((word(4), word(8), word(56) as usize, word(12) as usize));
        }
    }
    None
}

fn inspect(heap: &Heap, owner: u32, bytes: &[u8]) {
    let get = |offset| heap.word(owner + offset, 0);
    let (_, _, flag_offset, flag_size) = entry(bytes, b'1').unwrap();
    let (count, _, _, _) = entry(bytes, b'0').unwrap();
    assert_eq!(get(0), IMAGE + 0xe18c);
    assert_eq!(get(4), owner + 0x1000);
    assert_eq!(get(8), u32::MAX);
    assert_eq!(get(0xc), LIB);
    assert_eq!(get(0x10), count);
    assert_eq!(get(0x14), VIEW + entry(bytes, b'0').unwrap().2 as u32);
    assert_eq!(
        heap.byte(owner + 0x7c, 0),
        u8::from(entry(bytes, b'1').unwrap().1 == 1)
    );
    assert_eq!(
        &heap.bytes(get(0x18), 0)[..flag_size],
        &bytes[flag_offset..flag_offset + flag_size]
    );
    assert_eq!(get(0x1c), entry(bytes, b'B').unwrap().0);
    for (suffix, offset) in [
        (b'B', 0x20),
        (b'6', 0x24),
        (b'7', 0x28),
        (b'8', 0x2c),
        (b'9', 0x30),
        (b'A', 0x34),
    ] {
        assert_eq!(get(offset), VIEW + entry(bytes, suffix).unwrap().2 as u32);
    }
    for (count_tag, link_tag, count_at, pairs_at) in
        [(b'2', b'3', 0x3c, 0x40), (b'4', b'5', 0x44, 0x48)]
    {
        let (rows, _, counts, _) = entry(bytes, count_tag).unwrap();
        let (_, _, links, _) = entry(bytes, link_tag).unwrap();
        assert_eq!(get(count_at), rows);
        let pairs = get(pairs_at);
        let mut cursor = VIEW + links as u32;
        for row in 0..rows {
            let at = counts + row as usize * 4;
            let length = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!(heap.word(pairs + row * 8, 0), length);
            let expected = if length == 0 { 0 } else { cursor };
            assert_eq!(heap.word(pairs + row * 8 + 4, 0), expected);
            cursor = cursor.wrapping_add(length.wrapping_mul(4));
        }
    }
    for row in 0..count {
        assert_eq!(heap.word(get(0x38) + row * 4, 0), 0);
    }
    for offset in [0x4c, 0x50, 0x54, 0x58, 0x5c, 0x60, 0x64, 0x68, 0x6c] {
        assert_eq!(get(offset), 0);
    }
    for offset in 0x70..0x7c {
        assert_eq!(heap.byte(owner + offset, 0), 0xa5);
    }
    for offset in 0x7d..0x80 {
        assert_eq!(heap.byte(owner + offset, 0), 0xa5);
    }
}

fn expected_load(flags: u32, rows: u32) -> Vec<Event> {
    let tag = |last| u32::from_le_bytes([b'T', b'R', b'F', last]);
    vec![
        Event::Open(PATH, 0x2fea),
        Event::Directory(LIB, 0x3005),
        Event::Find(LIB, tag(b'0'), 0x3018),
        Event::Find(LIB, tag(b'1'), 0x3047),
        Event::Find(LIB, tag(b'0'), 0x3073),
        Event::Data(LIB, 0, 0, 0x3099),
        Event::Find(LIB, tag(b'1'), 0x30aa),
        Event::Allocate(rows, 0x30c1),
        Event::Copy(LIB, 1, flags, 0x3100),
        Event::Find(LIB, tag(b'B'), 0x310e),
        Event::Data(LIB, 2, 0, 0x3137),
        Event::Find(LIB, tag(b'6'), 0x3148),
        Event::Data(LIB, 7, 0, 0x3162),
        Event::Find(LIB, tag(b'7'), 0x3173),
        Event::Data(LIB, 8, 0, 0x318d),
        Event::Find(LIB, tag(b'8'), 0x319e),
        Event::Data(LIB, 9, 0, 0x31b8),
        Event::Find(LIB, tag(b'9'), 0x31c9),
        Event::Data(LIB, 10, 0, 0x31e3),
        Event::Find(LIB, tag(b'A'), 0x31f4),
        Event::Data(LIB, 11, 0, 0x320e),
        Event::Find(LIB, tag(b'2'), 0x321f),
        Event::Allocate(rows * 8, 0x324a),
        Event::Data(LIB, 3, 0, 0x3283),
        Event::Find(LIB, tag(b'3'), 0x32ad),
        Event::Data(LIB, 4, 0, 0x32be),
        Event::Find(LIB, tag(b'4'), 0x32f3),
        Event::Allocate(rows * 8, 0x3321),
        Event::Data(LIB, 5, 0, 0x335a),
        Event::Find(LIB, tag(b'5'), 0x3386),
        Event::Data(LIB, 6, 0, 0x3396),
        Event::Allocate(rows * 4, 0x33c6),
        Event::Mode(0x33e8),
    ]
}

fn lifecycle(bytes: Arc<[u8]>) {
    let (mut heap, mut host, mut stack) = fixture(Arc::clone(&bytes));
    assert_eq!(
        load_trf_02fe0(&mut heap, &mut host, &mut stack, FIRST, PATH),
        Ok(0xffff_ff01)
    );
    let rows = entry(&bytes, b'0').unwrap().0;
    assert_eq!(host.events, expected_load(0x400000, rows));
    inspect(&heap, FIRST, &bytes);
    host.events.clear();
    assert_eq!(
        load_trf_02fe0(&mut heap, &mut host, &mut stack, SECOND, PATH),
        Ok(0xffff_ff01)
    );
    assert_eq!(host.events, expected_load(0x440000, rows));
    inspect(&heap, SECOND, &bytes);
    assert_eq!(heap.word(LIB + 0x14, 0), 2);
    let second = heap.blocks[&SECOND].clone();
    let first = heap.blocks[&FIRST].clone();
    let owned = [0x18, 0x38, 0x40, 0x48, 0x58, 0x60].map(|offset| heap.word(FIRST + offset, 0));
    assert_ne!(heap.word(FIRST + 0x18, 0), heap.word(SECOND + 0x18, 0));
    host.events.clear();
    host.watch = Some(FIRST);
    destroy_trf_02970(&mut heap, &mut host, FIRST, IMAGE).unwrap();
    assert_eq!(
        host.events,
        [
            Event::Free(owned[0], 0x297e),
            Event::Free(owned[1], 0x298c),
            Event::Free(owned[2], 0x2998),
            Event::Free(owned[3], 0x29a4),
            Event::Free(owned[4], 0x29b0),
            Event::Free(owned[5], 0x29bf),
            Event::Release(LIB, 0x29d6),
        ]
    );
    let cleared = [0x18, 0x38, 0x40, 0x48, 0x58, 0x60];
    for (step, snapshot) in host.snapshots.iter().enumerate() {
        assert_eq!(snapshot[0], IMAGE + 0xe18c);
        for (i, offset) in cleared.iter().enumerate() {
            assert_eq!(
                snapshot[*offset as usize / 4],
                if i < step {
                    0
                } else {
                    first[*offset as usize / 4]
                }
            );
        }
        if step >= 5 {
            assert_eq!(snapshot[0x54 / 4], 0);
        }
        if step == 6 {
            assert_eq!(snapshot[0x5c / 4], 0);
        }
        assert_eq!(snapshot[0xc / 4], LIB);
    }
    assert_eq!(heap.word(LIB + 0x14, 0), 1);
    assert_eq!(heap.blocks[&SECOND], second);
    inspect(&heap, SECOND, &bytes);
    host.watch = None;
    destroy_trf_02970(&mut heap, &mut host, SECOND, IMAGE).unwrap();
    assert_eq!(heap.word(LIB + 0x14, 0), 0);
    assert_eq!(heap.blocks.len(), 3);
    assert_eq!(heap.views.len(), 1);
    for owner in [FIRST, SECOND] {
        for offset in [0xc, 0x18, 0x38, 0x40, 0x48, 0x54, 0x58, 0x5c, 0x60] {
            assert_eq!(heap.word(owner + offset, 0), 0);
        }
    }
}

#[test]
fn shared_library_lifecycle_with_recorded_boundary() {
    lifecycle(synthetic_without(None));
}

#[test]
fn copy_uses_the_callers_x87_stack() {
    // Eight bytes give the aligned destination one MMX copy before EMMS.
    let bytes = synthetic_flags(None, &[1, 0, 1, 0, 1, 0, 0, 1]);
    let (mut heap, mut host, _) = fixture(bytes);
    host.ctor.dispatch[(0x3a1b8 - 0x3a058) / 4] = 0x1001_e5d0;
    host.ctor.dispatch[crate::ngi32::texture_object::FINISH_ROWS] =
        crate::ngi32::texture_object::EMMS_HELPER;
    let mut initial = X87Stack::EMPTY;
    initial.fld_m32(1.0f32.to_bits());
    initial.status |= 0x0020;
    let mut expected = initial;
    let mut reference = heap.clone();
    reference.blocks.insert(0x400000, vec![0xbaad_f00d; 2]);
    assert_eq!(
        resfile::copy_entry_12010(&mut reference, &host.ctor, &mut expected, LIB, 1, 0x400000),
        1
    );
    let mut stack = initial;
    assert_eq!(
        load_trf_02fe0(&mut heap, &mut host, &mut stack, FIRST, PATH),
        Ok(0xffff_ff01)
    );
    assert_eq!(stack, expected);
    assert_eq!(stack.tags, 0xffff);
    assert_ne!(stack, initial);
}

fn map_research_slots(heap: &mut Heap) {
    for (offset, target) in [
        (0xe130 + 0x58, 0x2700),
        (0xe308 + 0x58, 0x4c70),
        (0xe18c + 4, 0x2a20),
        (0xe18c + 0x18, 0x2fe0),
        (0xe18c + 0x7c, 0x2940),
    ] {
        heap.map_module(IMAGE + offset, Arc::from((IMAGE + target).to_le_bytes()));
    }
}

fn research_release_events(heap: &Heap, scene: u32) -> Vec<Event> {
    let trf = heap.word(scene + 0x130, 0);
    let array = heap.word(scene + 0x10, 0);
    let mut events: Vec<_> = [0x18, 0x38, 0x40, 0x48, 0x58, 0x60]
        .into_iter()
        .map(|offset| Event::Free(heap.word(trf + offset, 0), 0))
        .collect();
    for (event, rva) in events
        .iter_mut()
        .zip([0x297e, 0x298c, 0x2998, 0x29a4, 0x29b0, 0x29bf])
    {
        if let Event::Free(_, site) = event {
            *site = rva;
        }
    }
    events.extend([
        Event::Release(LIB, 0x29d6),
        Event::Free(trf, 0x2952),
        Event::Free(array, 0x4c9e),
        Event::Free(scene, 0x2712),
    ]);
    events
}

fn research_factory_lifecycle(bytes: Arc<[u8]>) {
    let (mut heap, mut host, mut stack) = fixture(Arc::clone(&bytes));
    map_research_slots(&mut heap);
    let initial = heap.clone();
    stack.fld_m32(1.0f32.to_bits());
    host.ctor.dispatch[(0x3a1b8 - 0x3a058) / 4] = 0x1001_e5d0;
    host.ctor.dispatch[crate::ngi32::texture_object::FINISH_ROWS] =
        crate::ngi32::texture_object::EMMS_HELPER;
    let args = [0x1111, PATH, 0x2222, 0x3333];
    let first = load_research_025f0(&mut heap, &mut host, &mut stack, IMAGE, args).unwrap();
    let second = load_research_025f0(&mut heap, &mut host, &mut stack, IMAGE, args).unwrap();
    assert_ne!(first, second);
    assert_eq!(stack.tags, 0xffff);
    for scene in [first, second] {
        assert_eq!(heap.word(scene, 0), IMAGE + 0xe130);
        assert_eq!(heap.word(scene + 4, 0), 0x2222);
        assert_eq!(heap.word(scene + 0x134, 0), u32::MAX);
        let trf = heap.word(scene + 0x130, 0);
        assert_eq!(heap.word(trf, 0), IMAGE + 0xe18c);
        assert_eq!(heap.word(trf + 4, 0), scene);
        assert_eq!(heap.word(trf + 0xc, 0), LIB);
        let (_, _, offset, length) = entry(&bytes, b'1').unwrap();
        let flags = heap.word(trf + 0x18, 0);
        assert_eq!(
            &heap.bytes(flags, 0)[..length],
            &bytes[offset..offset + length]
        );
    }
    let first_trf = heap.word(first + 0x130, 0);
    let second_trf = heap.word(second + 0x130, 0);
    assert_ne!(first_trf, second_trf);
    for offset in [0x18, 0x38, 0x40, 0x48] {
        assert_ne!(
            heap.word(first_trf + offset, 0),
            heap.word(second_trf + offset, 0)
        );
    }
    assert_eq!(heap.word(LIB + 0x14, 0), 2);
    let second_scene = heap.blocks[&second].clone();
    let second_buffers: Vec<_> = [0x18, 0x38, 0x40, 0x48]
        .map(|offset| heap.word(second_trf + offset, 0))
        .into_iter()
        .filter(|&address| address != 0)
        .map(|address| (address, heap.blocks[&address].clone()))
        .collect();
    let expected = research_release_events(&heap, first);
    host.events.clear();
    assert_eq!(
        delete_scene_04cf0(&mut heap, &mut host, IMAGE, first),
        Ok(0)
    );
    assert_eq!(host.events, expected);
    assert_eq!(heap.word(LIB + 0x14, 0), 1);
    assert_eq!(heap.blocks[&second], second_scene);
    for (address, block) in second_buffers {
        assert_eq!(heap.blocks[&address], block);
    }
    let expected = research_release_events(&heap, second);
    host.events.clear();
    assert_eq!(
        delete_scene_04cf0(&mut heap, &mut host, IMAGE, second),
        Ok(0)
    );
    assert_eq!(host.events, expected);
    assert_eq!(heap.word(LIB + 0x14, 0), 0);
    assert_eq!(heap, initial);
}

#[test]
fn research_factory_and_deleting_paths() {
    research_factory_lifecycle(synthetic_without(None));
    let (mut heap, mut host, mut stack) = fixture(synthetic_without(None));
    map_research_slots(&mut heap);
    let initial = heap.clone();
    assert_eq!(
        load_research_025f0(&mut heap, &mut host, &mut stack, IMAGE, [0; 4]),
        Ok(0)
    );
    assert_eq!(delete_scene_04cf0(&mut heap, &mut host, IMAGE, 0), Ok(0));
    assert_eq!(release_trf_02a20(&mut heap, &mut host, IMAGE, 0), Ok(0));
    assert!(host.events.is_empty());
    host.fail_open = true;
    assert_eq!(
        load_research_025f0(&mut heap, &mut host, &mut stack, IMAGE, [0, PATH, 0, 0]),
        Ok(0)
    );
    assert_eq!(heap, initial);
    host.fail_open = false;
    let scene =
        load_research_025f0(&mut heap, &mut host, &mut stack, IMAGE, [0, PATH, 0, 0]).unwrap();
    let array = heap.word(scene + 0x10, 0);
    assert_eq!(
        delete_scene_02700(&mut heap, &mut host, IMAGE, scene, 0),
        Ok(scene)
    );
    assert_eq!(heap.word(scene, 0), IMAGE + 0xe308);
    assert_eq!(heap.word(scene + 0x10, 0), array);
    assert!(!heap.mapped(array));
    host.free(&mut heap, scene, 0x2712);
    assert_eq!(heap, initial);
}

#[test]
#[ignore = "requires the original GOG MISSIONS/SCRIPTS/auto.trf"]
fn research_factory_with_auto_trf() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let bytes = std::fs::read(root.join("MISSIONS/SCRIPTS/auto.trf")).unwrap();
    assert_eq!(bytes.len(), 74776);
    research_factory_lifecycle(Arc::from(bytes));
}

#[test]
#[ignore = "requires the original GOG MISSIONS/SCRIPTS/auto.trf"]
fn auto_trf_class_b_research_registration_and_removal() {
    use crate::iron3d::player_research::{
        bind_player_research_60ad0, create_player_super_ai_3933f, delete_player_research_39470,
    };
    use crate::misload::{query_scene_027a0, set_scene_id_027f0, set_trf_index_02a30};

    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let bytes = std::fs::read(root.join("MISSIONS/SCRIPTS/auto.trf")).unwrap();
    assert_eq!(bytes.len(), 74776);
    let (mut heap, mut host, mut stack) = fixture(Arc::from(bytes));
    map_research_slots(&mut heap);
    const AI_IMAGE: u32 = 0x0200_0000;
    const AI_TABLE: u32 = AI_IMAGE + 0x341b8;
    const AI_RELEASE: u32 = AI_IMAGE + 0x1740;
    const STATE: u32 = 0x0500_0000;
    const QUERY_OUTPUT: u32 = STATE + 0x800;
    for (address, method) in [
        (IMAGE + 0xe18c + 0x60, IMAGE + 0x1430),
        (AI_TABLE + 4, AI_RELEASE),
        (AI_TABLE + 0x54, AI_IMAGE + 0x1fa0),
    ] {
        heap.map_module(address, Arc::from(method.to_le_bytes()));
    }
    heap.blocks.insert(STATE, vec![0; 0x804 / 4]);
    let mut registered = Vec::new();
    for (index, id, ai) in [(0, 0x1b00_0001, 0x0501_0000), (1, 0x1b00_0002, 0x0502_0000)] {
        let record = STATE + 0x724 + 0x68 * index;
        heap.set_word(record + 0x1c, u32::MAX, 0);
        let mut args = [0; 10];
        args[3] = index;
        assert_eq!(
            create_player_super_ai_3933f(&mut heap, record, args, |heap, received| {
                assert_eq!(received, args);
                assert_eq!(heap.word(record + 0x1c, 0), index);
                assert_eq!(heap.word(record + 0x50, 0), 0);
                let mut owner = vec![0; 0x8b0 / 4];
                owner[0] = AI_TABLE;
                assert!(heap.blocks.insert(ai, owner).is_none());
                ai
            }),
            ai
        );
        assert_eq!(heap.word(record + 0x50, 0), ai);
        assert_eq!(heap.word(ai + 0x42c, 0), 0);

        // Reproduce the class-b registration boundary with the captured IDs.
        // The original resource loader supplies the scene and its owned TRF.
        let scene =
            load_research_025f0(&mut heap, &mut host, &mut stack, IMAGE, [0, PATH, 0, 0]).unwrap();
        assert_ne!(scene, 0);
        let trf = heap.word(scene + 0x130, 0);
        set_scene_id_027f0(&mut heap, scene, id);
        set_trf_index_02a30(&mut heap, trf, index);
        assert_eq!(query_scene_027a0(&mut heap, scene, 0x502, QUERY_OUTPUT), 1);
        let queried = heap.word(QUERY_OUTPUT, 0);
        assert_eq!(queried, trf);
        assert_eq!(heap.word(scene + 0x134, 0), id);
        assert_eq!(
            [0x48, 0x4c, 0x60].map(|off| heap.word(record + off, 0)),
            [0; 3]
        );
        assert_eq!(
            bind_player_research_60ad0(&mut heap, STATE, queried, IMAGE, AI_IMAGE, |_, _| {
                panic!("SuperAI fixture has no research refresh queued")
            }),
            Ok(trf & !0xff)
        );
        assert_eq!(heap.word(ai + 0x42c, 0), trf);
        registered.push((record, ai, scene, trf));
    }
    assert_ne!(registered[0].3, registered[1].3);
    assert_eq!(heap.word(LIB + 0x14, 0), 2);

    // The saved AutoDemo drops the second registered child first. Event 2
    // leaves the AI's borrowed word untouched before the owning scene dies.
    for &(_, ai, scene, trf) in registered.iter().rev() {
        assert_eq!(heap.word(ai + 0x42c, 0), trf);
        assert_eq!(
            delete_scene_04cf0(&mut heap, &mut host, IMAGE, scene),
            Ok(0)
        );
        assert!(!heap.mapped(trf));
        assert_eq!(heap.word(ai + 0x42c, 0), trf);
    }
    assert_eq!(heap.word(LIB + 0x14, 0), 0);
    for (record, ai, _, trf) in registered {
        assert_eq!(
            delete_player_research_39470(
                &mut heap,
                record,
                u32::MAX,
                |_, _, _, _| panic!("player fixture has no auxiliary owner"),
                |heap, target, owner| {
                    assert_eq!((target, owner), (AI_RELEASE, ai));
                    assert_eq!(heap.word(record + 0x50, 0), ai);
                    assert_eq!(heap.word(ai + 0x42c, 0), trf);
                    assert!(!heap.mapped(trf));
                    assert!(heap.blocks.remove(&owner).is_some());
                    0
                },
            ),
            0
        );
        assert_eq!(heap.word(record + 0x50, 0), 0);
    }
}

#[test]
fn missing_required_and_optional_chunks_follow_the_native_branches() {
    for suffix in *b"01B6789A24" {
        let (mut heap, mut host, mut stack) = fixture(synthetic_without(Some(suffix)));
        assert_eq!(
            load_trf_02fe0(&mut heap, &mut host, &mut stack, FIRST, PATH),
            Ok(0xffff_ff00),
            "TRF{}",
            suffix as char
        );
        assert!(!host
            .events
            .iter()
            .any(|event| matches!(event, Event::Mode(_))));
        destroy_trf_02970(&mut heap, &mut host, FIRST, IMAGE).unwrap();
        assert_eq!(heap.word(LIB + 0x14, 0), 0);
        assert_eq!(heap.blocks.len(), 3);
    }
    for suffix in *b"35" {
        let (mut heap, mut host, mut stack) = fixture(synthetic_without(Some(suffix)));
        assert_eq!(
            load_trf_02fe0(&mut heap, &mut host, &mut stack, FIRST, PATH),
            Ok(0xffff_ff01)
        );
        let pairs = heap.word(FIRST + if suffix == b'3' { 0x40 } else { 0x48 }, 0);
        for row in 0..3 {
            assert_eq!(heap.word(pairs + row * 8 + 4, 0), 0);
        }
        destroy_trf_02970(&mut heap, &mut host, FIRST, IMAGE).unwrap();
        assert_eq!(heap.blocks.len(), 3);
    }
}

#[test]
fn open_failure_attributes_and_network_boundary() {
    let (mut heap, mut host, mut stack) = fixture(synthetic_without(None));
    host.fail_open = true;
    assert_eq!(
        load_trf_02fe0(&mut heap, &mut host, &mut stack, FIRST, PATH),
        Ok(0)
    );
    assert_eq!(host.events, [Event::Open(PATH, 0x2fea)]);
    host.events.clear();
    destroy_trf_02970(&mut heap, &mut host, FIRST, IMAGE).unwrap();
    assert_eq!(
        host.events,
        [
            Event::Free(0, 0x297e),
            Event::Free(0, 0x298c),
            Event::Free(0, 0x2998),
            Event::Free(0, 0x29a4),
            Event::Free(0, 0x29b0),
            Event::Free(0, 0x29bf)
        ]
    );

    let mut bytes = synthetic_without(None);
    let data = Arc::make_mut(&mut bytes);
    let directory = data.len() - 12 * 64;
    for i in 0..64 {
        data.swap(directory + i, directory + 5 * 64 + i);
    }
    data[directory + 5 * 64 + 8..directory + 5 * 64 + 12].copy_from_slice(&2u32.to_le_bytes());
    let (mut heap, mut host, mut stack) = fixture(bytes);
    assert_eq!(
        load_trf_02fe0(&mut heap, &mut host, &mut stack, FIRST, PATH),
        Ok(0x100)
    );
    destroy_trf_02970(&mut heap, &mut host, FIRST, IMAGE).unwrap();

    let mut bytes = synthetic_without(None);
    let data = Arc::make_mut(&mut bytes);
    let directory = data.len() - 12 * 64;
    data[directory + 64 + 8..directory + 64 + 12].copy_from_slice(&1u32.to_le_bytes());
    let (mut heap, mut host, mut stack) = fixture(bytes);
    host.mode = 0;
    assert_eq!(
        load_trf_02fe0(&mut heap, &mut host, &mut stack, FIRST, PATH),
        Err(0x3402)
    );
    assert_eq!(heap.byte(FIRST + 0x7c, 0), 1);
    assert_eq!(heap.word(FIRST + 0x54, 0), 0);
    assert_eq!(heap.word(FIRST + 0x58, 0), 0);
    assert_eq!(host.events.last(), Some(&Event::Mode(0x33e8)));
    destroy_trf_02970(&mut heap, &mut host, FIRST, IMAGE).unwrap();
    assert_eq!(heap.blocks.len(), 3);
}

#[test]
#[ignore = "requires the original GOG MISSIONS/SCRIPTS/auto.trf"]
fn auto_trf_shared_library_lifecycle() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let bytes = std::fs::read(root.join("MISSIONS/SCRIPTS/auto.trf")).unwrap();
    assert_eq!(bytes.len(), 74776);
    assert_eq!(entry(&bytes, b'0').unwrap().0, 368);
    assert_eq!(entry(&bytes, b'1').unwrap().2, 0x3990);
    lifecycle(Arc::from(bytes));
}
