use super::*;
use crate::shade_frame::{
    end_mesh::{end_mesh_28a10, EndMeshHost},
    start_mesh::{start_mesh_28980, StartMeshHost},
};
use fparkan_x87::ngi32::driver::Heap;

const SHADE: u32 = 0x1000_0000;
const VIEW: u32 = 0x2000_0000;
const TABLE: u32 = 0x3000_0000;
const METHOD: u32 = 0x1234_5678;

fn filled() -> ShadeGlobals {
    ShadeGlobals {
        word_71f90: 1,
        word_71f94: 2,
        mesh_render_count_71f98: 3,
        word_71f9c: 4,
        word_71fa0: 5,
        word_71fa4: 6,
        word_71fa8: 7,
        word_71fac: 8,
        word_71fb0: 9,
    }
}

#[test]
fn layout_and_reset_cover_the_nine_shared_words() {
    use std::mem::{offset_of, size_of};
    assert_eq!(size_of::<ShadeGlobals>(), 0x24);
    assert_eq!(offset_of!(ShadeGlobals, word_71f90), 0);
    assert_eq!(offset_of!(ShadeGlobals, word_71f94), 4);
    assert_eq!(offset_of!(ShadeGlobals, mesh_render_count_71f98), 8);
    assert_eq!(offset_of!(ShadeGlobals, word_71f9c), 0xc);
    assert_eq!(offset_of!(ShadeGlobals, word_71fa0), 0x10);
    assert_eq!(offset_of!(ShadeGlobals, word_71fa4), 0x14);
    assert_eq!(offset_of!(ShadeGlobals, word_71fa8), 0x18);
    assert_eq!(offset_of!(ShadeGlobals, word_71fac), 0x1c);
    assert_eq!(offset_of!(ShadeGlobals, word_71fb0), 0x20);

    #[repr(C)]
    struct Surround {
        before: u32,
        globals: ShadeGlobals,
        after: u32,
    }
    let mut state = Surround {
        before: 0xdead_beef,
        globals: filled(),
        after: 0xcafe_babe,
    };
    assert_eq!(reset_28220(&mut state.globals), 0);
    assert_eq!(state.globals, ShadeGlobals::default());
    assert_eq!((state.before, state.after), (0xdead_beef, 0xcafe_babe));
}

#[test]
fn initialization_clears_before_registering_and_preserves_registration_eax() {
    for (image, handler) in [(0x1000_0000, 0x1002_7710), (0x6500_0000, 0x6502_7710)] {
        for eax in [0, u32::MAX] {
            let mut globals = filled();
            let result = initialize_276d0(&mut globals, image, |globals, actual_handler| {
                assert_eq!(*globals, ShadeGlobals::default());
                assert_eq!(actual_handler, handler);
                globals.word_71fb0 = 0x8765_4321;
                eax
            });
            assert_eq!(result, eax);
            assert_eq!(globals.word_71fb0, 0x8765_4321);
            assert_eq!(globals.mesh_render_count_71f98, 0);
            let before = globals.clone();
            assert_eq!(exit_27710(eax), eax);
            assert_eq!(globals, before);
        }
    }
}

struct Host {
    heap: Heap,
    globals: ShadeGlobals,
}

impl StartMeshHost for Host {
    type Error = ();

    fn heap(&mut self) -> &mut Heap {
        &mut self.heap
    }

    fn globals(&mut self) -> &mut ShadeGlobals {
        &mut self.globals
    }

    fn report(&mut self, _: u32, _: u32, _: u32) -> Result<(), Self::Error> {
        panic!("unexpected start diagnostic")
    }

    fn query(&mut self, view: u32, method: u32, iid: u32, _: u32) -> Result<u32, Self::Error> {
        assert_eq!((view, method), (VIEW, METHOD));
        assert!(iid == 1 || iid == 0x20);
        Ok(1)
    }
}

impl EndMeshHost for Host {
    type Error = ();

    fn heap(&mut self) -> &mut Heap {
        &mut self.heap
    }

    fn report_4fe60(&mut self, _: u32, _: u32, _: u32) -> Result<u32, Self::Error> {
        panic!("unexpected end diagnostic")
    }
}

#[test]
fn start_end_reset_start_uses_the_same_global_block() {
    let mut heap = Heap::default();
    heap.blocks.insert(SHADE, vec![0; 0xd20 / 4]);
    heap.blocks.insert(VIEW, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![METHOD]);
    let mut host = Host {
        heap,
        globals: filled(),
    };
    assert_eq!(start_mesh_28980(&mut host, SHADE, 0, VIEW, 0, 0, 0), Ok(4));
    assert_eq!(end_mesh_28a10(&mut host, SHADE), Ok(1));
    assert_eq!(host.globals.mesh_render_count_71f98, 4);
    let heap_before = host.heap.clone();
    assert_eq!(reset_28220(&mut host.globals), 0);
    assert_eq!(host.heap, heap_before);
    assert_eq!(host.globals, ShadeGlobals::default());
    assert_eq!(start_mesh_28980(&mut host, SHADE, 0, VIEW, 0, 0, 0), Ok(1));
    assert_eq!(host.globals.mesh_render_count_71f98, 1);
}
