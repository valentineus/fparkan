use super::*;
use crate::ffi::dx7_tests::{open_terrain_shade_for_test, started_textures};

const SHADE: u32 = 0x30000000;
const BUFFERS: [u32; 2] = [0x30010000, 0x30011000];
const EYE: [u32; 3] = [0x43fa2492, 0x443bf497, 0x423d0506];

fn table_address(buffer: u32, list: u32) -> u32 {
    0x30020000 + buffer * 0x1000 + list * 0x100
}

fn layer_address(buffer: u32, row: u32) -> u32 {
    0x30030000 + buffer * 0x10000 + row * 0x100
}

fn fixture(owner: u32) -> Heap {
    let mut heap = Heap::default();
    let mut shade = vec![0xa7a7a7a7; 0x1950 / 4];
    shade[0xc / 4] = owner;
    shade[0x10 / 4] = BUFFERS[1];
    shade[0xba4 / 4] = 0x3f000021;
    shade[0xbd0 / 4] = 0xabba1111;
    heap.blocks.insert(SHADE, shade);
    for buffer in 0..2 {
        let mut manager = vec![0; 8];
        for (list, count) in [4, 14].into_iter().enumerate() {
            let list = list as u32;
            let table = table_address(buffer, list);
            manager[4 + 2 * list as usize] = count;
            manager[5 + 2 * list as usize] = table;
            let mut rows = Vec::new();
            for index in 0..count {
                let row = index + 4 * list;
                let address = layer_address(buffer, row);
                let mut layer = vec![0x75757575; 0xd0 / 4];
                layer[1] = row;
                layer[2] = buffer;
                heap.blocks.insert(address, layer);
                rows.push(address);
            }
            heap.blocks.insert(table, rows);
        }
        heap.blocks.insert(BUFFERS[buffer as usize], manager);
    }
    heap
}

#[test]
fn terrain_bind_query_vectors_from_original() {
    // s7j7a-walk.txt, V; its material parameter is beyond 0x2a4fb.
    let (_, ngi) = started_textures();
    let mut pair = ngi.terrain_view.main;
    pair.component[0x238 / 4] = 0;
    pair.component[0x288 / 4] = 1;
    for (i, value) in [3, 7, 11].into_iter().zip(EYE) {
        pair.component[0x240 / 4 + i] = value;
    }
    for first_mode in 0..4 {
        for second_mode in 0..4 {
            let mut heap = fixture(pair.owner_address);
            for row in 0..18 {
                let kind = if second_mode == 3 {
                    0
                } else {
                    match row {
                        9 | 11 => 1,
                        10 => 3,
                        _ if row % 3 == 0 => 5,
                        _ if row % 3 == 2 => 2,
                        _ => 0,
                    }
                };
                heap.set_word(layer_address(0, row), vtable_for_type(kind), 0);
            }
            let mut expected = heap.blocks.clone();
            let component = pair.component_address;
            let first = if first_mode == 3 {
                0x3f000021
            } else {
                component
            };
            let second = if second_mode == 3 { 0 } else { component + 4 };
            let mut ctx = (heap, X87Stack::EMPTY, pair, Vec::new());
            bind_camera_2a451(
                &mut ctx,
                |ctx| &mut ctx.0,
                SHADE,
                |_| BUFFERS[0],
                |(_, _, pair, calls), owner, id, out| {
                    assert_eq!(owner, pair.owner_address);
                    calls.push(id);
                    let (mode, old, replacement) = match id {
                        0x12 => (first_mode, 0x3f000021, component),
                        0x14 => (second_mode, 0, component + 4),
                        _ => unreachable!(),
                    };
                    assert_eq!(*out, old);
                    if mode != 3 {
                        *out = replacement;
                    }
                    [1, 0x80000000, 0, 0][mode]
                },
                |(_, _, _, calls), rva, args| {
                    let (id, last) = match rva {
                        0x2a483 => (0xe12, 0x6c124),
                        0x2a4ab => (0xe14, 0x6c0e4),
                        _ => unreachable!(),
                    };
                    assert_eq!(args, [0x6a3fc, 0x6c108, last]);
                    calls.push(id);
                },
                |(heap, stack, pair, _), layer, first, second, rva| {
                    dispatch_layer(heap, stack, pair, layer, first, second, rva)
                },
            );
            let mut calls = vec![0x12];
            if first_mode >= 2 {
                calls.push(0xe12);
            }
            calls.push(0x14);
            if second_mode >= 2 {
                calls.push(0xe14);
            }
            assert_eq!(ctx.3, calls);
            for row in 0..18 {
                let words = expected.get_mut(&layer_address(0, row)).unwrap();
                words[0x90 / 4] = first;
                words[0x94 / 4] = second;
                if second_mode != 3 && (9..=11).contains(&row) {
                    words[0xc4 / 4..0xd0 / 4].copy_from_slice(&EYE);
                }
            }
            assert_eq!(ctx.0.blocks, expected, "V {first_mode} {second_mode}");
            assert_eq!(ctx.1.status, 0);
        }
    }
}

#[test]
fn terrain_bind_mutating_tables_from_original() {
    // s7j7a-walk.txt, A: the events beginning with 0x1000, first traversal.
    const OWNER: u32 = 0x11110000;
    const COMPONENT: u32 = 0x22220000;
    for action in 0..12 {
        for phase in 0..2 {
            for list in 0..2u32 {
                let mut heap = fixture(OWNER);
                let count_address = BUFFERS[0] + 0x10 + list * 8;
                if action == 11 {
                    heap.set_word(count_address, 1, 0);
                }
                let mut ctx = (heap, BUFFERS[0], Vec::new(), false);
                bind_camera_2a451(
                    &mut ctx,
                    |ctx| &mut ctx.0,
                    SHADE,
                    |ctx| ctx.1,
                    |(heap, manager, calls, _), owner, id, out| {
                        assert_eq!(owner, OWNER);
                        calls.push(id);
                        match id {
                            0x12 => {
                                assert_eq!(*out, 0x3f000021);
                                *out = COMPONENT;
                                match action {
                                    1 => *manager = BUFFERS[1],
                                    2 => heap.set_word(SHADE + 0xc, 0xbaad1234, 0),
                                    _ => {}
                                }
                            }
                            0x14 => {
                                assert_eq!(*out, 0);
                                *out = COMPONENT + 4;
                            }
                            _ => unreachable!(),
                        }
                        1
                    },
                    |_, _, _| unreachable!(),
                    |(heap, manager, calls, changed), layer, first, second, rva| {
                        assert_eq!((first, second), (COMPONENT, COMPONENT + 4));
                        let row = heap.word(layer + 4, 0);
                        let buffer = heap.word(layer + 8, 0);
                        assert_eq!(layer, layer_address(buffer, row));
                        calls.push(0x1000 + buffer * 0x100 + row);
                        let row_list = u32::from(row >= 4);
                        // The dispatch RVA selects the current iteration even
                        // if the substituted row came from the other list.
                        if !*changed {
                            assert_eq!(rva, if row_list == 0 { 0x2a4cb } else { 0x2a4f1 });
                        }
                        if phase != 0 || *changed || row_list != list {
                            return;
                        }
                        *changed = true;
                        match action {
                            3 => heap.set_word(count_address, 0, 0),
                            4 => heap.set_word(count_address, 0x80000000, 0),
                            5 => heap.set_word(count_address + 4, table_address(1, list), 0),
                            6 => heap.set_word(table_address(0, list) + 4, layer_address(1, 17), 0),
                            7 => heap.set_word(count_address, 2, 0),
                            8 => heap.set_word(BUFFERS[0] + 0x10 + (1 - list) * 8, 0, 0),
                            9 => *manager = BUFFERS[1],
                            10 => heap.set_word(SHADE + 0xbd0, 0xabba2222, 0),
                            11 => heap.set_word(count_address, if list == 0 { 3 } else { 5 }, 0),
                            _ => {}
                        }
                    },
                );
                let mut expected = vec![0x12, 0x14];
                let world = 0x1000..0x1004;
                let scene = 0x1004..0x1012;
                let events: Vec<_> = match (action, phase, list) {
                    (3 | 4, 0, 0) | (11, 1, 0) => [0x1000].into_iter().chain(scene).collect(),
                    (3 | 4, 0, 1) | (11, 1, 1) => world.chain([0x1004]).collect(),
                    (5, 0, 0) => [0x1000, 0x1101, 0x1102, 0x1103]
                        .into_iter()
                        .chain(scene)
                        .collect(),
                    (5, 0, 1) => world.chain([0x1004]).chain(0x1105..0x1112).collect(),
                    (6, 0, 0) => [0x1000, 0x1111, 0x1002, 0x1003]
                        .into_iter()
                        .chain(scene)
                        .collect(),
                    (6, 0, 1) => world
                        .chain([0x1004, 0x1111])
                        .chain(0x1006..0x1012)
                        .collect(),
                    (7, 0, 0) => (0x1000..0x1002).chain(scene).collect(),
                    (7, 0, 1) => (0x1000..0x1006).collect(),
                    (8, 0, 0) => world.collect(),
                    (11, 0, 0) => (0x1000..0x1003).chain(scene).collect(),
                    (11, 0, 1) => (0x1000..0x1009).collect(),
                    _ => world.chain(scene).collect(),
                };
                expected.extend(events);
                assert_eq!(ctx.2, expected, "A {action} {phase} {list}");
            }
        }
    }
}

#[test]
fn terrain_bind_signed_counts_from_original() {
    // s7j7a-walk.txt, N (25 combinations), with its invalid table pointer.
    for world in [0u32, 1, 4, 0xffffffff, 0x80000000] {
        for scene in [0u32, 1, 14, 0xffffffff, 0x80000000] {
            let mut heap = fixture(0x11110000);
            for (list, count) in [world, scene].into_iter().enumerate() {
                let address = BUFFERS[0] + 0x10 + 8 * list as u32;
                heap.set_word(address, count, 0);
                if count as i32 <= 0 {
                    heap.set_word(address + 4, 1, 0);
                }
            }
            let mut ctx = (heap, Vec::new());
            bind_camera_2a451(
                &mut ctx,
                |ctx| &mut ctx.0,
                SHADE,
                |_| BUFFERS[0],
                |(_, calls), owner, id, out| {
                    assert_eq!(owner, 0x11110000);
                    calls.push(id);
                    *out = 0x22220000 + (id - 0x12) * 2;
                    1
                },
                |_, _, _| unreachable!(),
                |(heap, calls), layer, first, second, _| {
                    assert_eq!((first, second), (0x22220000, 0x22220004));
                    assert_eq!(heap.word(layer + 8, 0), 0);
                    calls.push(0x1000 + heap.word(layer + 4, 0));
                },
            );
            let mut expected = vec![0x12, 0x14];
            expected.extend(0x1000..0x1000 + (world as i32).max(0) as u32);
            expected.extend(0x1004..0x1004 + (scene as i32).max(0) as u32);
            assert_eq!(ctx.1, expected, "N {world:08x} {scene:08x}");
        }
    }
}

fn rows(heap: &Heap, buffer: u32) -> [u32; 18] {
    std::array::from_fn(|row| {
        if row < 4 {
            layer_1e940(heap, buffer, 0, row as u32)
        } else {
            layer_1e940(heap, buffer, 1, row as u32 - 4)
        }
    })
}

#[test]
fn terrain_bind_game_path_uses_current_position_and_first_buffer() {
    let (mut dx7, mut ngi) = started_textures();
    let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let buffers = ngi.terrain_buffers.primitive_buffers;
    let layers = rows(&ngi.heap, buffers[0]);
    let other = rows(&ngi.heap, buffers[1]);
    let untouched = other.map(|layer| ngi.heap.blocks[&layer].clone());
    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f800000;
    }
    for (i, value) in [3, 7, 11].into_iter().zip(EYE) {
        matrix[i] = value;
    }
    ngi.prepare_terrain_camera(Some(&matrix), 0x3f000000, [0, 0, 800, 600], None);
    let mut pair = ngi.terrain_view.main;
    for local in [false, true] {
        let mut expected = layers.map(|layer| ngi.heap.blocks[&layer].clone());
        let eye = if local {
            [0xc1422715, 0x45923456, 0x01000000]
        } else {
            EYE
        };
        if local {
            pair.component[0x238 / 4] = 0;
            pair.component[0x220 / 4] = buffers[1];
            for (i, value) in [3, 7, 11].into_iter().zip(eye) {
                matrix[i] = value;
            }
            pair.component[0x240 / 4..0x280 / 4].copy_from_slice(&matrix);
        }
        ngi.submit_camera_pair(&mut dx7, &mut pair);
        assert_eq!(
            layers.map(|layer| ngi.heap.blocks[&layer].clone()),
            expected
        );
        assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut pair), None);
        for (row, words) in expected.iter_mut().enumerate() {
            words[0x90 / 4] = pair.component_address;
            words[0x94 / 4] = pair.component_address + 4;
            if (9..=11).contains(&row) {
                words[0xc4 / 4..0xd0 / 4].copy_from_slice(&eye);
            }
        }
        assert_eq!(
            layers.map(|layer| ngi.heap.blocks[&layer].clone()),
            expected
        );
        assert_eq!(
            other.map(|layer| ngi.heap.blocks[&layer].clone()),
            untouched
        );
        assert_eq!(ngi.heap.word(shade + 0x10, 0), buffers[usize::from(local)]);
        let renderer = renderer_ref(&ngi.heap, ngi.world_renderer);
        let basis = (renderer[0x840 / 4] - ngi.world_renderer) as usize / 4;
        assert_eq!(&renderer[basis..basis + 16], &matrix);
    }
}
