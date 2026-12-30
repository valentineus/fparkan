use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use fparkan_x87::ngi32::construct::CtorData;
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::ngi32::texture_object::FINISH_ROWS;
use fparkan_x87::X87Stack;

use crate::ffi::dx7_tests::{construct_terrain_shade_for_test, started_textures};
use crate::ffi::NgiFiles;

thread_local! {
    static CAPTURES: RefCell<Option<Vec<Capture>>> = const { RefCell::new(None) };
}

#[derive(Debug)]
pub(super) struct Capture {
    index: u32,
    count: u32,
    size: u32,
    copy_dispatch: u32,
    finish_dispatch: u32,
    before: X87Stack,
    after: X87Stack,
    eax: u32,
    source: Vec<u8>,
    destination: u32,
}

pub(super) fn before(
    heap: &Heap,
    data: &CtorData,
    stack: &X87Stack,
    library: u32,
    index: u32,
    destination: u32,
) -> Option<Capture> {
    if !CAPTURES.with(|c| c.borrow().is_some()) {
        return None;
    }
    let count = heap.word(library + 4, 0x12018);
    assert!((index as i32) >= 0 && (index as i32) < count as i32);
    let row = heap.word(library + 0xc, 0x12021).wrapping_add(index << 6);
    let size = heap.word(row + 0xc, 0x12029);
    let source = heap
        .word(library + 8, 0x12030)
        .wrapping_add(heap.word(row + 0x38, 0x1202c));
    Some(Capture {
        index,
        count,
        size,
        copy_dispatch: data.dispatch[(0x3a1b8 - 0x3a058) / 4],
        finish_dispatch: data.dispatch[FINISH_ROWS],
        before: *stack,
        after: *stack,
        eax: 0,
        source: heap.bytes(source, 0x12030)[..size as usize].to_vec(),
        destination,
    })
}

pub(super) fn after(capture: Option<Capture>, heap: &Heap, stack: &X87Stack, eax: u32) {
    if let Some(mut capture) = capture {
        assert_eq!(eax, 1);
        assert_eq!(
            &heap.bytes(capture.destination, 0x1203d)[..capture.size as usize],
            capture.source.as_slice()
        );
        capture.after = *stack;
        capture.eax = eax;
        CAPTURES.with(|c| c.borrow_mut().as_mut().unwrap().push(capture));
    }
}

struct StockFiles(PathBuf);

impl NgiFiles for StockFiles {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        let name = std::str::from_utf8(name).ok()?;
        std::fs::read(self.0.join(name)).ok().map(Arc::from)
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        let name = std::str::from_utf8(name).ok()?;
        self.0.join(name).is_file().then_some(0x20)
    }
}

#[test]
#[ignore = "requires GOG AutoMAP and Comp.ini; captured DirectX backend"]
fn stock_landscape_copies_system_payload() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let (mut dx7, mut ngi) = started_textures();
    ngi.load_components_13f9c([0; 36], |name| {
        assert_eq!(name, b"Comp.ini");
        Some(Arc::from(std::fs::read(root.join("Comp.ini")).unwrap()))
    })
    .unwrap();
    dx7.set_files(Arc::new(StockFiles(root)));
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    ngi.acquire_terrain_world_14198(&mut dx7);
    CAPTURES.with(|c| *c.borrow_mut() = Some(Vec::new()));
    let scene = ngi
        .register_and_notify_landscape(&mut dx7, br"DATA\MAPS\AutoMAP\Land", 42, 0x138e_b591)
        .unwrap();
    assert_ne!(scene, 0);
    let captures = CAPTURES.with(|c| c.borrow_mut().take().unwrap());
    assert_eq!(captures.len(), 1);
    let capture = &captures[0];
    assert_eq!(
        (capture.index, capture.count, capture.size),
        (0, 1, 0x24dea)
    );
    eprintln!(
        "COPY_ENTRY_12010 index={} count={} size={} copy={:08x} finish={:08x} eax={} x87_before={:?} x87_after={:?}",
        capture.index, capture.count, capture.size, capture.copy_dispatch,
        capture.finish_dispatch, capture.eax, capture.before, capture.after
    );
    assert_eq!(ngi.delete_landscape_87e0(&mut dx7, scene, 1), 0);
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
    ngi.detach_net_4930(&mut dx7);
    ngi.close_sound_11950(&mut dx7);
}
