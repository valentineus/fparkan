//! Terrain camera layer prefixes and their startup parameter tables.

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

/// Camera prefix of each Terrain layer. The remaining fields of the layer
/// and its ownership are handled by the full constructors later.
#[repr(C)]
pub struct Layer {
    pub vtable: u32,
    pub params: [u32; 6],
    pub desc: [u32; 25],
    pub saved: [u32; 4],
}

impl Layer {
    // Terrain.dll RVA 0x1e180, type 0 constructor prefix.
    pub fn new(params: [u32; 6]) -> Self {
        Self::prefix(0x10064cd4, params)
    }

    // Terrain.dll RVA 0x1dfe0, factory subset for camera prefixes.
    pub fn from_params(params: [u32; 6]) -> Self {
        Self::prefix(Self::vtable_for_type(params[0]), params)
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

    fn prefix(vtable: u32, params: [u32; 6]) -> Self {
        let mut desc = [0; 25];
        desc[0] = 100;
        Self {
            vtable,
            params,
            desc,
            saved: [0; 4],
        }
    }

    // Terrain.dll RVA 0x1e330, slot +0x14.
    pub fn params_1e330(&self) -> &[u32; 6] {
        &self.params
    }
}

// Terrain.dll RVA 0x1e940, table owner slot +0x0c.
pub fn layer_1e940(layers: &[Layer; 18], selector: u32, index: u32) -> &Layer {
    let (world, scene) = layers.split_at(4);
    let table = if selector == 0 { world } else { scene };
    &table[index as usize]
}

// Terrain.dll RVA 0x28250, CShade slot +0x30.
pub fn layer_params_28250(layers: &[Layer; 18], selector: u32, index: u32) -> &[u32; 6] {
    layer_1e940(layers, selector, index).params_1e330()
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

    #[test]
    fn reflection_layer_calls_match_original() {
        // s7j4-clear.txt: the 162 scene invocations, restricted to RVA 0x1e870.
        let layer = Layer::from_params([5, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0]);
        for use_reflections in [0, 1, 2, 0x100, 0x80000000, 0xffffffff] {
            for count in [0u32, 1, 2] {
                for rect in [[0, 0, 800, 600], [629, 394, 789, 554], [11, 394, 171, 554]] {
                    for hr in [Some(0), Some(0x80004005), None] {
                        let mut context = (&layer, rect, count, 0xdead9012u32, Vec::new());
                        render_1e870(
                            &mut context,
                            use_reflections,
                            |(current, viewport, count, result, calls), clear_rect| {
                                assert!(std::ptr::eq(*current, &layer));
                                assert_eq!(*viewport, rect);
                                calls.push((0, clear_rect, *count, *result));
                                if let Some(hr) = hr {
                                    *result = hr;
                                }
                            },
                            |(current, viewport, count, result, calls)| {
                                assert!(std::ptr::eq(*current, &layer));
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
            let layer = Layer::new(rows[0]);
            assert_eq!(layer.vtable, 0x10064cd4);
            assert_eq!(*layer.params_1e330(), rows[0]);
            assert_eq!(
                layer.params_1e330() as *const _ as usize - &layer as *const _ as usize,
                4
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
    let layers = std::array::from_fn(|index| {
        let params = if index < 4 {
            world_layers[index]
        } else {
            scene_layers[index - 4]
        };
        Layer::from_params(params)
    });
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
    let mut count = 0;
    for selector in [0, 1, 2, 0x80000000, 0xffffffff] {
        let (start, expected): (usize, &[[u32; 6]]) = if selector == 0 {
            (0, &expected_world)
        } else {
            (4, &expected_scene)
        };
        for (index, words) in expected.iter().enumerate() {
            let live = &layers[start + index];
            let layer = layer_1e940(&layers, selector, index as u32);
            let params = layer_params_28250(&layers, selector, index as u32);
            assert!(std::ptr::eq(layer, live), "{selector:08x} {index}");
            assert!(std::ptr::eq(params, &live.params), "{selector:08x} {index}");
            assert_eq!(params, words, "{selector:08x} {index}");
            count += 1;
        }
    }
    assert_eq!(count, 60);
}
