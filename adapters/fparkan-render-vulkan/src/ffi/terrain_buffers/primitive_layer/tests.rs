//! GOG Terrain.dll SHA-256
//! af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.

use super::*;
use crate::ffi::dx7_tests::started_textures;

const LAYER: u32 = 0x3000_0000;
const ARRAY: u32 = 0x3001_0000;
const BACKGROUND: u32 = 0xbaad_f00d;

// s7j5-factory.txt: all five constructor branches, with the requested
// (unrounded) size, final vtable, array allocation size and capacity.
const LAYERS: [(u32, u32, u32, u32, u32); 5] = [
    (0, 0xc8, 0x10064cd4, 0, 0),
    (1, 0xd0, 0x10064d34, 0x1f40, 1000),
    (2, 0xc4, 0x10064d64, 0x190, 100),
    (3, 0xd0, 0x10064d04, 0x1f40, 1000),
    (5, 0xc4, 0x10064ca4, 0x190, 100),
];

fn params(kind: u32) -> [u32; 6] {
    [
        kind, 0xff810000, 0x12345678, 0x80000000, 0x7ffefe00, 0x12345601,
    ]
}

#[test]
fn factory_and_deleting_destructors_match_all_native_t_vectors() {
    let (mut dx7, mut ngi) = started_textures();
    let renderer = ngi.world_renderer;
    let refs = ngi.heap.word(renderer + 4, 0);
    let heap_before = ngi.heap.blocks.clone();
    let objects_before = dx7.live_objects();
    let mut checked = 0;
    for (kind, size, vtable, array_bytes, capacity) in LAYERS {
        for fill in [0, 0x81, 0xff] {
            let input = params(kind);
            // X1: first allocation failed, no renderer reference was acquired.
            let calls = dx7.release_log.len();
            dx7.queue_news([0]);
            assert_eq!(
                ngi.create_layer_1dfe0(&mut dx7, &input, fill, |_, _, _| unreachable!()),
                0
            );
            assert_eq!(dx7.release_log.len(), calls);
            assert_eq!(ngi.heap.blocks, heap_before);
            checked += 1;

            for fail_second in [false, true] {
                for (flag, wrapper, free_object) in [
                    (0, false, false),
                    (1, false, true),
                    (2, false, false),
                    (0x100, false, false),
                    (0x80000001, false, true),
                    (0, true, true),
                ] {
                    let context = (kind, fill, fail_second, flag, wrapper);
                    let buffer = if fail_second { 0 } else { ARRAY };
                    if kind == 0 {
                        dx7.queue_news([LAYER]);
                    } else {
                        dx7.queue_news([LAYER, buffer]);
                    }
                    let this =
                        ngi.create_layer_1dfe0(&mut dx7, &input, fill, |_, _, _| unreachable!());
                    assert_eq!(this, LAYER, "{context:?}");
                    assert_eq!(ngi.heap.word(renderer + 4, 0), refs + 1, "{context:?}");
                    let mut expected = vec![BACKGROUND; (size / 4) as usize];
                    expected[0] = vtable;
                    expected[1..7].copy_from_slice(&input);
                    expected[0x1c / 4] = 100;
                    expected[0x98 / 4] = renderer;
                    if kind == 0 {
                        expected[0xb8 / 4] = (BACKGROUND & 0xffffff00) | u32::from(fill);
                        expected[0xbc / 4..=0xc4 / 4].fill(0);
                    } else {
                        expected[0xb8 / 4] = buffer;
                        expected[0xbc / 4] = 0;
                        expected[0xc0 / 4] = capacity;
                    }
                    assert_eq!(ngi.heap.blocks[&this], expected, "{context:?}");
                    if kind != 0 && !fail_second {
                        assert_eq!(
                            ngi.heap.blocks[&ARRAY],
                            vec![BACKGROUND; (array_bytes / 4) as usize],
                            "{context:?}"
                        );
                    } else {
                        assert!(!ngi.heap.blocks.contains_key(&ARRAY), "{context:?}");
                    }

                    // Type 0 has no second allocation. The native failno=2
                    // fixtures instead install a real vector in its tail.
                    let array = if kind == 0 && fail_second {
                        dx7.queue_news([ARRAY]);
                        assert_eq!(new_block(&mut ngi.heap, &mut dx7, 64, 0x1e820), ARRAY);
                        assert_eq!(ngi.heap.blocks[&ARRAY], vec![BACKGROUND; 16]);
                        ngi.heap.set_word(this + 0xbc, ARRAY, 0x1e820);
                        ngi.heap.set_word(this + 0xc0, ARRAY + 32, 0x1e820);
                        ngi.heap.set_word(this + 0xc4, ARRAY + 64, 0x1e820);
                        ARRAY
                    } else if kind != 0 {
                        buffer
                    } else {
                        0
                    };
                    let calls = dx7.release_log.len();
                    if wrapper {
                        assert_eq!(
                            ngi.delete_layer_1e7f0(&mut dx7, this, flag),
                            this,
                            "{context:?}"
                        );
                    } else {
                        let eax = match kind {
                            0 => ngi.delete_type0_layer_1e800(&mut dx7, this, flag),
                            1 | 3 => ngi.delete_sorted_layer_1e520(&mut dx7, this, flag),
                            2 | 5 => ngi.delete_array_layer_1e480(&mut dx7, this, flag),
                            _ => unreachable!(),
                        };
                        assert_eq!(eax, this, "{context:?}");
                    }
                    assert_eq!(ngi.heap.word(renderer + 4, 0), refs, "{context:?}");
                    // operator delete of NULL is represented by the no-op
                    // call in the adapter; the original CRT does not free it.
                    let mut expected_calls = Vec::new();
                    if kind == 0 || array != 0 {
                        expected_calls.push([2, array, 0, 0]);
                    }
                    if free_object {
                        expected_calls.push([2, this, 0, 0]);
                    }
                    assert_eq!(dx7.release_log[calls..], expected_calls, "{context:?}");
                    assert!(!ngi.heap.blocks.contains_key(&ARRAY), "{context:?}");
                    if free_object {
                        assert!(!ngi.heap.blocks.contains_key(&this), "{context:?}");
                    } else {
                        expected[0] = 0x10064d94;
                        assert_eq!(ngi.heap.blocks[&this], expected, "{context:?}");
                        // Non-deleting destructors leave their object allocated.
                        delete_block(&mut ngi.heap, &mut dx7, this, 0x1e7f0);
                    }
                    assert_eq!(ngi.heap.blocks, heap_before, "{context:?}");
                    assert_eq!(dx7.live_objects(), objects_before, "{context:?}");
                    checked += 1;
                }
            }
        }
    }

    let calls = dx7.release_log.len();
    assert_eq!(ngi.delete_layer_1e7f0(&mut dx7, 0, 0), 0);
    assert_eq!(dx7.release_log.len(), calls);
    for kind in [4, 6, 0x80000000, 0xffffffff] {
        let mut report = None;
        assert_eq!(
            ngi.create_layer_1dfe0(&mut dx7, &params(kind), 0xff, |one, two, three| {
                assert!(report.replace([one, two, three]).is_none());
            }),
            0
        );
        assert_eq!(report, Some([0x1006a3fc, 0x1006bac0, 0x1006bad4]));
        assert_eq!(dx7.release_log.len(), calls);
        assert_eq!(ngi.heap.blocks, heap_before);
        assert_eq!(dx7.live_objects(), objects_before);
        checked += 1;
    }
    assert_eq!(checked, 199);
}

#[test]
fn factory_accepts_null_renderer_and_destructor_reports_the_vtable_read() {
    let (mut dx7, mut ngi) = started_textures();
    let renderer = ngi.world_renderer;
    let heap_before = ngi.heap.blocks.clone();
    for (kind, _, _, _, _) in LAYERS {
        ngi.drivers.renderer = 0;
        if kind == 0 {
            dx7.queue_news([LAYER]);
        } else {
            dx7.queue_news([LAYER, ARRAY]);
        }
        let this = ngi.create_layer_1dfe0(&mut dx7, &params(kind), 0, |_, _, _| unreachable!());
        assert_eq!(this, LAYER);
        assert_eq!(ngi.heap.word(this + 0x98, 0), 0);
        ngi.drivers.renderer = renderer;
        let fault = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ngi.delete_layer_1e7f0(&mut dx7, this, 0)
        }))
        .unwrap_err();
        let message = fault.downcast::<String>().unwrap();
        let expected = match kind {
            0 => "Terrain.dll RVA 0x1e85d",
            1 | 3 => "Terrain.dll RVA 0x1e569",
            2 | 5 => "Terrain.dll RVA 0x1e8c9",
            _ => unreachable!(),
        };
        assert!(message.contains(expected), "{message}");
        assert_eq!(ngi.heap.word(this, 0), 0x10064d94);
        assert!(!ngi.heap.blocks.contains_key(&ARRAY));
        // The original faults before the deleting destructor can free this.
        delete_block(&mut ngi.heap, &mut dx7, this, 0x1e7f0);
        assert_eq!(ngi.heap.blocks, heap_before);
    }
}

#[test]
fn direct_layer_identity_returns_match_native_vectors() {
    // s7j5-leaves.txt I.
    let (mut dx7, mut ngi) = started_textures();
    let heap_before = ngi.heap.blocks.clone();
    let calls = dx7.release_log.len();
    for eax in [0, 1, 0x100, 0x3000001c, 0x80000000, 0xffffffff] {
        assert_eq!(layer_desc_d770(eax), eax);
        assert_eq!(ngi.delete_layer_1e7f0(&mut dx7, 0, eax), eax);
        assert_eq!(ngi.heap.blocks, heap_before);
        assert_eq!(dx7.release_log.len(), calls);
    }
}

#[test]
fn direct_base_layer_initialization_matches_native_vectors() {
    // s7j5-leaves.txt B: 6 kinds with a renderer and without one.
    let (mut dx7, mut ngi) = started_textures();
    let renderer = ngi.world_renderer;
    let refs = ngi.heap.word(renderer + 4, 0);
    let heap_before = ngi.heap.blocks.clone();
    for kind in [0, 1, 2, 3, 5, 0xffffffff] {
        for absent in [false, true] {
            let input = params(kind);
            dx7.queue_news([LAYER]);
            let this = new_block(&mut ngi.heap, &mut dx7, 52 * 4, 0x1e2a0);
            let initial: [u32; 52] = std::array::from_fn(|i| 0x8f000000 + i as u32);
            ngi.heap
                .blocks
                .get_mut(&this)
                .unwrap()
                .copy_from_slice(&initial);
            let driver_renderer = if absent { 0 } else { renderer };
            ngi.drivers.renderer = driver_renderer;
            assert_eq!(ngi.init_layer_1e2a0(this, &input), this);
            let mut expected = initial;
            expected[0] = 0x10064d94;
            expected[1..7].copy_from_slice(&input);
            expected[7] = 100;
            expected[38] = driver_renderer;
            assert_eq!(ngi.heap.blocks[&this], expected);
            assert_eq!(ngi.heap.word(renderer + 4, 0), refs + u32::from(!absent));
            ngi.drivers.renderer = renderer;
            if !absent {
                assert_eq!(ngi.release_terrain_renderer(&mut dx7, renderer), refs);
            }
            delete_block(&mut ngi.heap, &mut dx7, this, 0x1e2a0);
            assert_eq!(ngi.heap.blocks, heap_before);
        }
    }
}

#[test]
fn direct_layer_destructors_return_renderer_release_value() {
    // s7j5-leaves.txt R0: each destructor body returns the renderer's EAX.
    let (mut dx7, mut ngi) = started_textures();
    let renderer = ngi.world_renderer;
    let refs = ngi.heap.word(renderer + 4, 0);
    let heap_before = ngi.heap.blocks.clone();
    for (kind, _, _, _, _) in LAYERS {
        if kind == 0 {
            dx7.queue_news([LAYER]);
        } else {
            dx7.queue_news([LAYER, ARRAY]);
        }
        let this = ngi.create_layer_1dfe0(&mut dx7, &params(kind), 0, |_, _, _| unreachable!());
        assert_eq!(this, LAYER);
        ngi.heap.set_word(renderer + 4, 0x1a2b3c4e, 0);
        let calls = dx7.release_log.len();
        let eax = match kind {
            0 => ngi.destroy_type0_layer_1e820(&mut dx7, this),
            1 | 3 => ngi.destroy_sorted_layer_1e540(&mut dx7, this),
            2 | 5 => ngi.destroy_array_layer_1e8a0(&mut dx7, this),
            _ => unreachable!(),
        };
        assert_eq!(eax, 0x1a2b3c4d);
        assert_eq!(ngi.heap.word(renderer + 4, 0), eax);
        assert_eq!(ngi.heap.word(this, 0), 0x10064d94);
        assert_eq!(
            dx7.release_log[calls..],
            [[2, if kind == 0 { 0 } else { ARRAY }, 0, 0]]
        );
        assert!(!ngi.heap.mapped(ARRAY));
        ngi.heap.set_word(renderer + 4, refs, 0);
        delete_block(&mut ngi.heap, &mut dx7, this, 0x1e7f0);
        assert_eq!(ngi.heap.blocks, heap_before);
    }
}

#[test]
fn direct_array_initializers_match_native_vectors() {
    // s7j5-leaves.txt A: only three words are written, the fourth is retained.
    let (mut dx7, mut ngi) = started_textures();
    let heap_before = ngi.heap.blocks.clone();
    for (init, words, capacity) in [
        (
            Ngi::init_layer_array_1f880 as fn(&mut Ngi, &mut Dx7, u32) -> u32,
            100,
            100,
        ),
        (Ngi::init_sorted_layer_1f8b0, 2000, 1000),
    ] {
        for refuse in [false, true] {
            dx7.queue_news([LAYER]);
            let this = new_block(&mut ngi.heap, &mut dx7, 16, 0x1f880);
            ngi.heap
                .blocks
                .get_mut(&this)
                .unwrap()
                .copy_from_slice(&[77, 123, 456, 789]);
            let address = if refuse { 0 } else { ARRAY };
            dx7.queue_news([address]);
            assert_eq!(init(&mut ngi, &mut dx7, this), this);
            assert_eq!(ngi.heap.blocks[&this], [address, 0, capacity, 789]);
            if !refuse {
                assert_eq!(ngi.heap.blocks[&ARRAY], vec![BACKGROUND; words]);
                delete_block(&mut ngi.heap, &mut dx7, ARRAY, 0x1f880);
            }
            delete_block(&mut ngi.heap, &mut dx7, this, 0x1f880);
            assert_eq!(ngi.heap.blocks, heap_before);
        }
    }
}
