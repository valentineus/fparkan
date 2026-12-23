use super::{render_1ea40, Heap};

#[test]
fn manager_render_matches_native_vectors() {
    // s7j5-table.txt, all 96 T lines. The table entries stand for layer ECX values.
    for selector in [0, 1, 2, 0x100, 0x80000000, 0xffffffff] {
        let h = if selector == 0 { 1 } else { 5 };
        let size = if selector == 0 { 4 } else { 14 };
        for mode in 0..=10 {
            for n in [0, 0xffffffff, 0x80000000, 1, 2, size] {
                if mode != 0 && n != 2 {
                    continue;
                }
                let world_ptr = 0x1100;
                let scene_ptr = 0x1200;
                let world2_ptr = 0x1300;
                let scene2_ptr = 0x1400;
                let mut heap = Heap::default();
                heap.blocks.insert(
                    0x1000,
                    vec![
                        0x10064df0,
                        0,
                        0,
                        0,
                        if selector == 0 { n } else { 4 },
                        world_ptr,
                        if selector == 0 { 14 } else { n },
                        scene_ptr,
                        1,
                    ],
                );
                heap.blocks.insert(world_ptr, (1..=4).collect());
                heap.blocks.insert(scene_ptr, (5..=18).collect());
                heap.blocks.insert(world2_ptr, (33..=36).collect());
                heap.blocks.insert(scene2_ptr, (37..=50).collect());
                let (count, table, other_count, other_table, alternate) = if selector == 0 {
                    (0x1010, 0x1014, 0x1018, 0x101c, world2_ptr)
                } else {
                    (0x1018, 0x101c, 0x1010, 0x1014, scene2_ptr)
                };
                let mut context = (heap, Vec::new(), 0, 0);
                let eax = render_1ea40(
                    &mut context,
                    |ctx| &mut ctx.0,
                    0x1000,
                    selector,
                    |(heap, calls, draws, _), id, index| {
                        calls.push(('D', id, index));
                        *draws += 1;
                        if *draws == 1 {
                            match mode {
                                1 => heap.set_word(heap.word(table, 0), 61, 0),
                                2 => heap.set_word(table, alternate, 0),
                                3 | 8 => heap.set_word(count, 0, 0),
                                6 => heap.set_word(count, 0x80000000, 0),
                                7 => {
                                    heap.set_word(other_count, 0, 0);
                                    heap.set_word(other_table, 0, 0);
                                }
                                9 => heap.set_word(heap.word(table, 0) + 4, 62, 0),
                                _ => {}
                            }
                        }
                    },
                    |(heap, calls, _, clears), id, index| {
                        calls.push(('C', id, index));
                        *clears += 1;
                        if *clears == 1 {
                            match mode {
                                4 => heap.set_word(count, 3, 0),
                                5 => {
                                    heap.set_word(count, 2, 0);
                                    heap.set_word(table, alternate, 0);
                                }
                                8 => heap.set_word(count, 4, 0),
                                10 => heap.set_word(count, 0xffffffff, 0),
                                _ => {}
                            }
                        }
                    },
                );

                let pairs = |count| {
                    (h..h + count)
                        .flat_map(|id| [('D', id), ('C', id)])
                        .collect::<Vec<_>>()
                };
                let (expected_eax, calls) = match mode {
                    0 => (n, if n as i32 <= 0 { Vec::new() } else { pairs(n) }),
                    1 => (2, vec![('D', h), ('C', 61), ('D', h + 1), ('C', h + 1)]),
                    2 => (
                        2,
                        vec![('D', h), ('C', h + 32), ('D', h + 33), ('C', h + 33)],
                    ),
                    3 => (0, pairs(1)),
                    4 => (3, pairs(3)),
                    5 => (2, vec![('D', h), ('C', h), ('D', h + 33), ('C', h + 33)]),
                    6 => (0x80000000, pairs(1)),
                    7 => (2, pairs(2)),
                    8 => (4, pairs(4)),
                    9 => (2, vec![('D', h), ('C', h), ('D', 62), ('C', 62)]),
                    10 => (0xffffffff, pairs(1)),
                    _ => unreachable!(),
                };
                let case = (selector, mode, n);
                assert_eq!(eax, expected_eax, "{case:?}");
                let calls: Vec<_> = calls
                    .into_iter()
                    .enumerate()
                    .map(|(i, (tag, id))| (tag, id, (i / 2) as u32))
                    .collect();
                assert_eq!(context.1, calls, "{case:?}");
                let heap = &context.0;
                let (world_count, scene_count) = if selector == 0 {
                    (expected_eax, if mode == 7 { 0 } else { 14 })
                } else {
                    (if mode == 7 { 0 } else { 4 }, expected_eax)
                };
                assert_eq!(
                    (heap.word(0x1010, 0), heap.word(0x1018, 0)),
                    (world_count, scene_count),
                    "{case:?}"
                );
                let replaced = matches!(mode, 2 | 5);
                let expected_world_ptr = if selector != 0 && mode == 7 {
                    0
                } else if selector == 0 && replaced {
                    world2_ptr
                } else {
                    world_ptr
                };
                let expected_scene_ptr = if selector == 0 && mode == 7 {
                    0
                } else if selector != 0 && replaced {
                    scene2_ptr
                } else {
                    scene_ptr
                };
                assert_eq!(heap.word(0x1014, 0), expected_world_ptr, "{case:?}");
                assert_eq!(heap.word(0x101c, 0), expected_scene_ptr, "{case:?}");

                let mut expected_world = [1, 2, 3, 4];
                let mut expected_scene: [u32; 14] = std::array::from_fn(|i| 5 + i as u32);
                let expected_world2 = expected_world.map(|id| id + 32);
                let expected_scene2 = expected_scene.map(|id| id + 32);
                let selected: &mut [u32] = if selector == 0 {
                    &mut expected_world
                } else {
                    &mut expected_scene
                };
                if mode == 1 {
                    selected[0] = 61;
                } else if mode == 9 {
                    selected[1] = 62;
                }
                assert_eq!(heap.blocks[&world_ptr], expected_world, "{case:?}");
                assert_eq!(heap.blocks[&scene_ptr], expected_scene, "{case:?}");
                assert_eq!(heap.blocks[&world2_ptr], expected_world2, "{case:?}");
                assert_eq!(heap.blocks[&scene2_ptr], expected_scene2, "{case:?}");
            }
        }
    }
}

#[test]
fn manager_null_layer_faults_before_slot_callback() {
    // s7j5-leaves.txt D: a null layer before render, or removed by render.
    for (selector, during_render, rva) in [
        (0, false, "0x1ea57"),
        (0, true, "0x1ea62"),
        (1, false, "0x1ea81"),
        (1, true, "0x1ea8c"),
    ] {
        let mut heap = Heap::default();
        heap.blocks.insert(
            0x1000,
            vec![
                0x10064df0,
                0,
                0,
                0,
                1 - selector,
                0x1100,
                selector,
                0x1100,
                1,
            ],
        );
        heap.blocks.insert(0x1100, vec![u32::from(during_render)]);
        let mut ctx = (heap, Vec::new());
        let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            render_1ea40(
                &mut ctx,
                |ctx| &mut ctx.0,
                0x1000,
                selector,
                |(heap, calls), layer, index| {
                    calls.push(('D', layer, index));
                    heap.set_word(0x1100, 0, 0);
                },
                |(_, calls), layer, index| calls.push(('C', layer, index)),
            )
        }))
        .unwrap_err();
        assert!(error.downcast_ref::<String>().unwrap().contains(rva));
        if during_render {
            assert_eq!(ctx.1, [('D', 1, 0)]);
        } else {
            assert!(ctx.1.is_empty());
        }
        assert_eq!(ctx.0.word(0x1100, 0), 0);
    }
}
