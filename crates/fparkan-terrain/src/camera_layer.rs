//! Terrain camera layer prefixes and their startup parameter tables.

use fparkan_x87::ngi32::driver::Heap;

pub mod bind;

// Terrain.dll RVA 0x27260, four records at 0x71fe0.
pub fn init_world_layers_27260(rows: &mut [[u32; 6]; 4]) -> u32 {
    for (index, row) in rows.iter_mut().enumerate() {
        if index != 0 {
            row[0] = 0;
        }
        row[1..5].copy_from_slice(&[0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4]);
        row[5] = (row[5] & 0xffffff00) | u32::from(index == 0);
    }
    0
}

// Terrain.dll RVA 0x27350, fourteen records at 0x6bd68.
pub fn init_scene_layers_27350(rows: &mut [[u32; 6]; 14]) -> u32 {
    let types = [2, 2, 2, 2, 2, 1, 3, 3, 2, 0, 2, 0, 5, 2];
    for (index, row) in rows.iter_mut().enumerate() {
        if index != 0 {
            row[0] = types[index];
        }
        let params = match index {
            0 => [0x442f0000, 0x47435000, 0x3f800000, 0x3f800000],
            7 => [0x3e4ccccd, 0x442f0000, 0x3dcccccd, 0x3f7d70a4],
            9 | 10 => [0x3d4ccccd, 0x41200000, 0, 0x3dcccccd],
            _ => [0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4],
        };
        row[1..5].copy_from_slice(&params);
        row[5] &= 0xffffff00;
    }
    0
}

// Terrain.dll RVA 0x4efc0, camera slot +0x10. The callback models
// the rectangle returned by the camera's child at +0x19c, slot +0x3c.
pub fn camera_rect_4efc0<'a>(
    child_rect: impl FnOnce() -> &'a [i32; 4],
    rect: &mut [i32; 4],
) -> i32 {
    let source = child_rect();
    rect.copy_from_slice(source);
    rect[3]
}

pub const SKY_SCREEN_INDICES: [u16; 6] = [0, 1, 3, 1, 2, 3];
pub const SKY_SCREEN_Z: f32 = f32::from_bits(0x3f7ffef4);

// Terrain.dll RVA 0x48110, screen quad subset at 0x487e3..0x488de.
pub fn sky_screen_quad_48110<'a>(child_rect: impl FnOnce() -> &'a [i32; 4]) -> [[f32; 3]; 4] {
    let mut rect = [0; 4];
    camera_rect_4efc0(child_rect, &mut rect);
    let [left, top, right, bottom] = rect.map(|value| value as f32);
    [
        [left, top, SKY_SCREEN_Z],
        [left, bottom, SKY_SCREEN_Z],
        [right, bottom, SKY_SCREEN_Z],
        [right, top, SKY_SCREEN_Z],
    ]
}

/// Queue and depth-test/write bytes of the emitted Terrain packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacketRoute {
    pub table: u8,
    pub row: u8,
    pub depth_test: u8,
    pub depth_write: u8,
}

// Terrain.dll RVA 0x296f0, packet subsets 0x29a43..0x29aba and
// 0x29d67..0x29da4.
pub fn packet_route(mode: u32, material: impl FnOnce() -> (f32, u32, u16)) -> PacketRoute {
    let (table, row) = if mode & 1 != 0 {
        (1, 9)
    } else if mode & 2 != 0 {
        (1, 10)
    } else {
        let (alpha, flags, translucent) = material();
        if !(alpha >= 1.0) || translucent != 0 || flags & 0x100 != 0 {
            (1, 5)
        } else {
            (0, 0)
        }
    };
    let (depth_test, depth_write) = if mode & 2 != 0 {
        (0, 0)
    } else if row == 5 {
        (1, 0)
    } else {
        (1, 1)
    };
    PacketRoute {
        table,
        row,
        depth_test,
        depth_write,
    }
}

#[cfg(test)]
#[test]
fn packet_routes_from_original() {
    let inputs = [
        (0x3f800000, 0, 0),
        (0x3f000000, 0, 0),
        (0x3f800000, 0x100, 0),
        (0x3f800000, 0, 8),
    ];
    let expected = [
        (0, [(0, 0, 0x0101), (1, 5, 1), (1, 5, 1), (1, 5, 1)]),
        (1, [(1, 9, 0x0101); 4]),
        (2, [(1, 10, 0); 4]),
        (3, [(1, 9, 0); 4]),
        (4, [(0, 0, 0x0101), (1, 5, 1), (1, 5, 1), (1, 5, 1)]),
        (0x101, [(1, 9, 0x0101); 4]),
        (0xff02, [(1, 10, 0); 4]),
    ];
    let check = |mode, alpha, flags, translucent, expected| {
        let r = packet_route(mode, || (f32::from_bits(alpha), flags, translucent));
        assert_eq!(
            (
                r.table,
                r.row,
                u16::from_le_bytes([r.depth_test, r.depth_write])
            ),
            expected,
            "{mode:04x} {alpha:08x} {flags:04x} {translucent}"
        );
    };
    for (mode, expected) in expected {
        for ((alpha, flags, translucent), expected) in inputs.into_iter().zip(expected) {
            check(mode, alpha, flags, translucent, expected);
        }
    }
    for (alpha, expected) in [
        (0x3f7fffff, (1, 5, 1)),
        (0x3f800001, (0, 0, 0x0101)),
        (0x7f800000, (0, 0, 0x0101)),
        (0xff800000, (1, 5, 1)),
        (0xffc01234, (1, 5, 1)),
        (0x7f811234, (1, 5, 1)),
    ] {
        check(0, alpha, 0, 0, expected);
    }
}

pub fn vtable_for_type(kind: u32) -> u32 {
    match kind {
        0 => 0x10064cd4,
        1 => 0x10064d34,
        2 => 0x10064d64,
        3 => 0x10064d04,
        5 => 0x10064ca4,
        _ => panic!("Terrain.dll RVA 0x1dfe0: unknown layer type {kind}"),
    }
}

// Terrain.dll RVA 0x1e330, slot +0x14.
pub fn params_1e330(this: u32) -> u32 {
    this.wrapping_add(4)
}

// Terrain.dll RVA 0x1e940, table owner slot +0x0c.
pub fn layer_1e940(heap: &Heap, owner: u32, selector: u32, index: u32) -> u32 {
    if selector == 0 {
        let table = heap.word(owner.wrapping_add(0x14), 0x1e944);
        heap.word(table.wrapping_add(index.wrapping_mul(4)), 0x1e94b)
    } else {
        let table = heap.word(owner.wrapping_add(0x1c), 0x1e951);
        heap.word(table.wrapping_add(index.wrapping_mul(4)), 0x1e958)
    }
}

// Terrain.dll RVA 0x1ea40, manager vtable 0x64df0 slot +0x04.
pub fn render_1ea40<C>(
    ctx: &mut C,
    heap: fn(&mut C) -> &mut Heap,
    owner: u32,
    selector: u32,
    mut render: impl FnMut(&mut C, u32, u32),
    mut clear: impl FnMut(&mut C, u32, u32),
) -> u32 {
    let mut edi = 0u32;
    if selector == 0 {
        let mut eax = heap(ctx).word(owner.wrapping_add(0x10), 0x1ea48);
        while (edi as i32) < eax as i32 {
            let table = heap(ctx).word(owner.wrapping_add(0x14), 0x1ea51);
            let layer = heap(ctx).word(table.wrapping_add(edi.wrapping_mul(4)), 0x1ea54);
            assert_ne!(layer, 0, "Terrain.dll RVA 0x1ea57: null world layer");
            render(ctx, layer, edi);
            let table = heap(ctx).word(owner.wrapping_add(0x14), 0x1ea5c);
            let layer = heap(ctx).word(table.wrapping_add(edi.wrapping_mul(4)), 0x1ea5f);
            assert_ne!(layer, 0, "Terrain.dll RVA 0x1ea62: null world layer");
            clear(ctx, layer, edi);
            eax = heap(ctx).word(owner.wrapping_add(0x10), 0x1ea67);
            edi = edi.wrapping_add(1);
        }
        eax
    } else {
        let mut eax = heap(ctx).word(owner.wrapping_add(0x18), 0x1ea72);
        while (edi as i32) < eax as i32 {
            let table = heap(ctx).word(owner.wrapping_add(0x1c), 0x1ea7b);
            let layer = heap(ctx).word(table.wrapping_add(edi.wrapping_mul(4)), 0x1ea7e);
            assert_ne!(layer, 0, "Terrain.dll RVA 0x1ea81: null scene layer");
            render(ctx, layer, edi);
            let table = heap(ctx).word(owner.wrapping_add(0x1c), 0x1ea86);
            let layer = heap(ctx).word(table.wrapping_add(edi.wrapping_mul(4)), 0x1ea89);
            assert_ne!(layer, 0, "Terrain.dll RVA 0x1ea8c: null scene layer");
            clear(ctx, layer, edi);
            eax = heap(ctx).word(owner.wrapping_add(0x18), 0x1ea91);
            edi = edi.wrapping_add(1);
        }
        eax
    }
}

// Terrain.dll RVA 0x1e960, manager vtable 0x64df0 slot 0.
#[allow(clippy::too_many_arguments)]
pub fn configure_1e960<C>(
    ctx: &mut C,
    heap: fn(&mut C) -> &mut Heap,
    owner: u32,
    world_count: u32,
    world: &[[u32; 6]],
    scene_count: u32,
    scene: &[[u32; 6]],
    mut delete_layer: impl FnMut(&mut C, u32, u32),
    mut free: impl FnMut(&mut C, u32, u32),
    mut alloc: impl FnMut(&mut C, u32, u32) -> u32,
    mut create: impl FnMut(&mut C, &[u32; 6]) -> u32,
) -> u32 {
    if heap(ctx).byte(owner.wrapping_add(0x20), 0x1e968) != 0 {
        let mut edi = 0u32;
        let mut count = heap(ctx).word(owner.wrapping_add(0x10), 0x1e96f);
        while (edi as i32) < count as i32 {
            let table = heap(ctx).word(owner.wrapping_add(0x14), 0x1e978);
            let layer = heap(ctx).word(table.wrapping_add(edi.wrapping_mul(4)), 0x1e97b);
            assert_ne!(layer, 0, "Terrain.dll RVA 0x1e97e: null world layer");
            delete_layer(ctx, layer, table);
            count = heap(ctx).word(owner.wrapping_add(0x10), 0x1e983);
            edi = edi.wrapping_add(1);
        }
        let table = heap(ctx).word(owner.wrapping_add(0x14), 0x1e98b);
        free(ctx, table, 0x1e98f);
        let mut edi = 0u32;
        let mut count = heap(ctx).word(owner.wrapping_add(0x18), 0x1e994);
        while (edi as i32) < count as i32 {
            let table = heap(ctx).word(owner.wrapping_add(0x1c), 0x1e9a0);
            let layer = heap(ctx).word(table.wrapping_add(edi.wrapping_mul(4)), 0x1e9a3);
            assert_ne!(layer, 0, "Terrain.dll RVA 0x1e9a6: null scene layer");
            delete_layer(ctx, layer, count);
            count = heap(ctx).word(owner.wrapping_add(0x18), 0x1e9ab);
            edi = edi.wrapping_add(1);
        }
        let table = heap(ctx).word(owner.wrapping_add(0x1c), 0x1e9b3);
        free(ctx, table, 0x1e9b7);
    }
    heap(ctx).set_word(owner.wrapping_add(0x10), world_count, 0x1e9c3);
    let table = alloc(ctx, world_count.wrapping_mul(4), 0x1e9ce);
    heap(ctx).set_word(owner.wrapping_add(0x14), table, 0x1e9da);
    for edi in 0..world_count as i32 {
        let params = world
            .get(edi as usize)
            .expect("Terrain.dll RVA 0x1e9e5: world layer parameters outside table");
        let eax = create(ctx, params);
        let table = heap(ctx).word(owner.wrapping_add(0x14), 0x1e9ea);
        heap(ctx).set_word(
            table.wrapping_add((edi as u32).wrapping_mul(4)),
            eax,
            0x1e9f3,
        );
    }
    heap(ctx).set_word(owner.wrapping_add(0x18), scene_count, 0x1e9fd);
    let mut eax = alloc(ctx, scene_count.wrapping_mul(4), 0x1ea08);
    heap(ctx).set_word(owner.wrapping_add(0x1c), eax, 0x1ea14);
    for edi in 0..scene_count as i32 {
        let params = scene
            .get(edi as usize)
            .expect("Terrain.dll RVA 0x1ea1f: scene layer parameters outside table");
        eax = create(ctx, params);
        let table = heap(ctx).word(owner.wrapping_add(0x1c), 0x1ea24);
        heap(ctx).set_word(
            table.wrapping_add((edi as u32).wrapping_mul(4)),
            eax,
            0x1ea2d,
        );
    }
    heap(ctx).set_byte(owner.wrapping_add(0x20), 1, 0x1ea33);
    eax
}

#[cfg(test)]
mod configure_tests;
#[cfg(test)]
mod tables_tests;

// Terrain.dll RVA 0x28250, CShade slot +0x30.
pub fn layer_params_28250(heap: &Heap, shade: u32, selector: u32, index: u32) -> u32 {
    let owner = heap.word(shade.wrapping_add(0x10), 0x2825d);
    assert_eq!(
        heap.word(owner, 0x28260),
        0x10064df0,
        "Terrain.dll RVA 0x28260: invalid primitive buffer vtable"
    );
    let layer = layer_1e940(heap, owner, selector, index);
    assert!(
        matches!(
            heap.word(layer, 0x28265),
            0x10064cd4 | 0x10064d34 | 0x10064d64 | 0x10064d04 | 0x10064ca4
        ),
        "Terrain.dll RVA 0x28265: invalid layer vtable"
    );
    params_1e330(layer)
}

// Terrain.dll RVA 0x1e870, type 5 layer vtable 0x64ca4 slot +0xc.
pub fn render_1e870<C>(
    context: &mut C,
    use_reflections: u32,
    clear: impl FnOnce(&mut C, Option<[i32; 4]>),
    render_255c0: impl FnOnce(&mut C),
) {
    if use_reflections != 0 {
        clear(context, None);
        render_255c0(context);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    struct Layer {
        vtable: u32,
        params: [u32; 6],
        desc: [u32; 25],
        saved: [u32; 4],
    }

    #[test]
    fn reflection_layer_calls_match_original() {
        // s7j4-clear.txt: the 162 scene invocations, restricted to RVA 0x1e870.
        let layer = 0x2000u32;
        for use_reflections in [0, 1, 2, 0x100, 0x80000000, 0xffffffff] {
            for count in [0u32, 1, 2] {
                for rect in [[0, 0, 800, 600], [629, 394, 789, 554], [11, 394, 171, 554]] {
                    for hr in [Some(0), Some(0x80004005), None] {
                        let mut context = (layer, rect, count, 0xdead9012u32, Vec::new());
                        render_1e870(
                            &mut context,
                            use_reflections,
                            |(current, viewport, count, result, calls), clear_rect| {
                                assert_eq!(*current, layer);
                                assert_eq!(*viewport, rect);
                                calls.push((0, clear_rect, *count, *result));
                                if let Some(hr) = hr {
                                    *result = hr;
                                }
                            },
                            |(current, viewport, count, result, calls)| {
                                assert_eq!(*current, layer);
                                assert_eq!(*viewport, rect);
                                calls.push((1, None, *count, *result));
                            },
                        );
                        if use_reflections == 0 {
                            assert!(context.4.is_empty());
                            assert_eq!(context.3, 0xdead9012);
                        } else {
                            let result = hr.unwrap_or(0xdead9012);
                            assert_eq!(
                                context.4,
                                [(0, None, count, 0xdead9012), (1, None, count, result)]
                            );
                            assert_eq!(context.3, result);
                        }
                        assert_eq!(context.1, rect);
                        assert_eq!(context.2, count);
                    }
                }
            }
        }
    }

    #[test]
    fn world_layer_parameter_table() {
        for initial in [0, 0xa5a5a5a5] {
            let mut rows = [[initial; 6]; 4];
            assert_eq!(init_world_layers_27260(&mut rows), 0);
            assert_eq!(
                rows,
                [
                    [
                        initial,
                        0x3f000000,
                        0x442f0000,
                        0x3dcccccd,
                        0x3f7d70a4,
                        (initial & 0xffffff00) | 1
                    ],
                    [
                        0,
                        0x3f000000,
                        0x442f0000,
                        0x3dcccccd,
                        0x3f7d70a4,
                        initial & 0xffffff00
                    ],
                    [
                        0,
                        0x3f000000,
                        0x442f0000,
                        0x3dcccccd,
                        0x3f7d70a4,
                        initial & 0xffffff00
                    ],
                    [
                        0,
                        0x3f000000,
                        0x442f0000,
                        0x3dcccccd,
                        0x3f7d70a4,
                        initial & 0xffffff00
                    ],
                ]
            );
            let layer = 0x2000;
            let mut heap = Heap::default();
            let mut memory = vec![0; 0x90 / 4];
            memory[0] = 0x10064cd4;
            memory[1..7].copy_from_slice(&rows[0]);
            heap.blocks.insert(layer, memory);
            assert_eq!(heap.word(layer, 0), 0x10064cd4);
            let params = params_1e330(layer);
            assert_eq!(params, layer + 4);
            assert_eq!(
                std::array::from_fn::<_, 6, _>(|i| heap.word(params + 4 * i as u32, 0)),
                rows[0]
            );
        }
        assert_eq!(std::mem::size_of::<Layer>(), 0x90);
        assert_eq!(std::mem::offset_of!(Layer, desc), 0x1c);
        assert_eq!(std::mem::offset_of!(Layer, saved), 0x80);
    }

    #[test]
    fn scene_layer_parameter_table() {
        let expected = [
            [
                [
                    0x00000002, 0x442f0000, 0x47435000, 0x3f800000, 0x3f800000, 0x00000000,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000001, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000003, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000003, 0x3e4ccccd, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000000, 0x3d4ccccd, 0x41200000, 0x00000000, 0x3dcccccd, 0x00000000,
                ],
                [
                    0x00000002, 0x3d4ccccd, 0x41200000, 0x00000000, 0x3dcccccd, 0x00000000,
                ],
                [
                    0x00000000, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000005, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000,
                ],
            ],
            [
                [
                    0xa5a5a5a5, 0x442f0000, 0x47435000, 0x3f800000, 0x3f800000, 0xa5a5a500,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000001, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000003, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000003, 0x3e4ccccd, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000000, 0x3d4ccccd, 0x41200000, 0x00000000, 0x3dcccccd, 0xa5a5a500,
                ],
                [
                    0x00000002, 0x3d4ccccd, 0x41200000, 0x00000000, 0x3dcccccd, 0xa5a5a500,
                ],
                [
                    0x00000000, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000005, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
                [
                    0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0xa5a5a500,
                ],
            ],
        ];
        let mut initial = [[0; 6]; 14];
        initial[0][0] = 2;
        for (mut rows, expected) in [initial, [[0xa5a5a5a5; 6]; 14]].into_iter().zip(expected) {
            assert_eq!(init_scene_layers_27350(&mut rows), 0);
            assert_eq!(rows, expected);
        }
    }

    #[test]
    fn sky_screen_quad_native_vectors() {
        // Terrain.dll RVA 0x4efc0 and 0x48110, all XYZ triples and getter EAX.
        let vectors = [
            (
                [0, 0, 800, 600],
                0x00000258,
                [
                    [0x00000000, 0x00000000, 0x3f7ffef4],
                    [0x00000000, 0x44160000, 0x3f7ffef4],
                    [0x44480000, 0x44160000, 0x3f7ffef4],
                    [0x44480000, 0x00000000, 0x3f7ffef4],
                ],
            ),
            (
                [0, 0, 1280, 1024],
                0x00000400,
                [
                    [0x00000000, 0x00000000, 0x3f7ffef4],
                    [0x00000000, 0x44800000, 0x3f7ffef4],
                    [0x44a00000, 0x44800000, 0x3f7ffef4],
                    [0x44a00000, 0x00000000, 0x3f7ffef4],
                ],
            ),
            (
                [629, 394, 789, 554],
                0x0000022a,
                [
                    [0x441d4000, 0x43c50000, 0x3f7ffef4],
                    [0x441d4000, 0x440a8000, 0x3f7ffef4],
                    [0x44454000, 0x440a8000, 0x3f7ffef4],
                    [0x44454000, 0x43c50000, 0x3f7ffef4],
                ],
            ),
            (
                [11, 394, 171, 554],
                0x0000022a,
                [
                    [0x41300000, 0x43c50000, 0x3f7ffef4],
                    [0x41300000, 0x440a8000, 0x3f7ffef4],
                    [0x432b0000, 0x440a8000, 0x3f7ffef4],
                    [0x432b0000, 0x43c50000, 0x3f7ffef4],
                ],
            ),
            (
                [7, 5, 647, 365],
                0x0000016d,
                [
                    [0x40e00000, 0x40a00000, 0x3f7ffef4],
                    [0x40e00000, 0x43b68000, 0x3f7ffef4],
                    [0x4421c000, 0x43b68000, 0x3f7ffef4],
                    [0x4421c000, 0x40a00000, 0x3f7ffef4],
                ],
            ),
            (
                [-7, -11, 0, 0],
                0x00000000,
                [
                    [0xc0e00000, 0xc1300000, 0x3f7ffef4],
                    [0xc0e00000, 0x00000000, 0x3f7ffef4],
                    [0x00000000, 0x00000000, 0x3f7ffef4],
                    [0x00000000, 0xc1300000, 0x3f7ffef4],
                ],
            ),
            (
                [-16777217, -16777219, 16777219, 16777217],
                0x01000001,
                [
                    [0xcb800000, 0xcb800002, 0x3f7ffef4],
                    [0xcb800000, 0x4b800000, 0x3f7ffef4],
                    [0x4b800002, 0x4b800000, 0x3f7ffef4],
                    [0x4b800002, 0xcb800002, 0x3f7ffef4],
                ],
            ),
        ];
        for (source, eax, xyz) in vectors {
            let mut rect = [i32::MIN; 4];
            let mut calls = 0;
            assert_eq!(
                camera_rect_4efc0(
                    || {
                        calls += 1;
                        &source
                    },
                    &mut rect
                ) as u32,
                eax
            );
            assert_eq!(rect, source);
            assert_eq!(calls, 1);
            calls = 0;
            let quad = sky_screen_quad_48110(|| {
                calls += 1;
                &source
            });
            assert_eq!(calls, 1);
            assert_eq!(quad.map(|point| point.map(f32::to_bits)), xyz);
        }
        assert_eq!(SKY_SCREEN_INDICES, [0, 1, 3, 1, 2, 3]);
    }
}

#[cfg(test)]
#[test]
fn layer_selectors_native_vectors() {
    let mut world_layers = [[0; 6]; 4];
    init_world_layers_27260(&mut world_layers);
    let mut scene_layers = [[0; 6]; 14];
    scene_layers[0][0] = 2;
    init_scene_layers_27350(&mut scene_layers);
    let mut heap = Heap::default();
    let owner = 0x1000;
    let layers: [u32; 18] = std::array::from_fn(|index| 0x2000 + index as u32 * 0x100);
    let vtables = [
        0x10064cd4, 0x10064cd4, 0x10064cd4, 0x10064cd4, 0x10064d64, 0x10064d64, 0x10064d64,
        0x10064d64, 0x10064d64, 0x10064d34, 0x10064d04, 0x10064d04, 0x10064d64, 0x10064cd4,
        0x10064d64, 0x10064cd4, 0x10064ca4, 0x10064d64,
    ];
    heap.blocks
        .insert(owner, vec![0x10064df0, 0, 0, 0, 4, 0x1100, 14, 0x1200, 1]);
    heap.blocks.insert(0x1100, layers[..4].to_vec());
    heap.blocks.insert(0x1200, layers[4..].to_vec());
    let shade = 0x4000;
    let mut memory = vec![0; 0x1950 / 4];
    memory[0] = 0x10065108;
    memory[0x10 / 4] = owner;
    heap.blocks.insert(shade, memory);
    for ((address, params), vtable) in layers
        .into_iter()
        .zip(world_layers.into_iter().chain(scene_layers))
        .zip(vtables)
    {
        let mut memory = vec![0; 0x90 / 4];
        assert_eq!(vtable_for_type(params[0]), vtable);
        memory[0] = vtable;
        memory[1..7].copy_from_slice(&params);
        heap.blocks.insert(address, memory);
    }
    #[rustfmt::skip]
    let expected_world = [
        [0x00000000, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000001],
        [0x00000000, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000000, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000000, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
    ];
    #[rustfmt::skip]
    let expected_scene = [
        [0x00000002, 0x442f0000, 0x47435000, 0x3f800000, 0x3f800000, 0x00000000],
        [0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000001, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000003, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000003, 0x3e4ccccd, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000000, 0x3d4ccccd, 0x41200000, 0x00000000, 0x3dcccccd, 0x00000000],
        [0x00000002, 0x3d4ccccd, 0x41200000, 0x00000000, 0x3dcccccd, 0x00000000],
        [0x00000000, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000005, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
        [0x00000002, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0x00000000],
    ];
    let before = heap.clone();
    let mut count = 0;
    for selector in [0, 1, 2, 0x80000000, 0xffffffff] {
        let (start, expected): (usize, &[[u32; 6]]) = if selector == 0 {
            (0, &expected_world)
        } else {
            (4, &expected_scene)
        };
        for (index, words) in expected.iter().enumerate() {
            let live = layers[start + index];
            let layer = layer_1e940(&heap, owner, selector, index as u32);
            let params = layer_params_28250(&heap, shade, selector, index as u32);
            assert_eq!(layer, live, "{selector:08x} {index}");
            assert_eq!(params_1e330(layer), live + 4, "{selector:08x} {index}");
            assert_eq!(params, live + 4, "{selector:08x} {index}");
            let actual: [u32; 6] = std::array::from_fn(|i| heap.word(params + 4 * i as u32, 0));
            assert_eq!(&actual, words, "{selector:08x} {index}");
            count += 1;
        }
    }
    assert_eq!(heap, before);
    assert_eq!(count, 60);
}
