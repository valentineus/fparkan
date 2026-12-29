use super::*;
use crate::ffi::dx7_tests::{prepare_shade_fixture, started_textures, terrain_layer_delete_calls};
mod lights;
mod mask;
mod modes;
mod query;

const P: u32 = 0x3000_0000;
const Q: u32 = 0x3001_0000;
const LIGHT_ARRAYS: [u32; 3] = [0x3040_0000, 0x3041_0000, 0x3042_0000];
const SELECTED_ARRAYS: [u32; 3] = [0x3043_0000, 0x3044_0000, 0x3045_0000];
const BACKGROUND: u32 = 0xbaadf00d;
// Wrapper, texture, page records and spans, in allocation order.
const ATLAS_BLOCKS: [u32; 4] = [0x3060_0000, 0x3061_0000, 0x3062_0000, 0x3063_0000];

fn atlas_blocks(heap: &Heap, shade: u32) -> [u32; 4] {
    let wrapper = heap.word(shade + 0xd28, 0);
    let texture = heap.word(wrapper + 4, 0);
    [
        wrapper,
        texture,
        heap.word(texture + 0x24, 0),
        heap.word(texture + 0x64, 0),
    ]
}

fn atlas_delete_calls(heap: &Heap, shade: u32) -> Vec<[u32; 4]> {
    let [wrapper, texture, records, spans] = atlas_blocks(heap, shade);
    let surface = heap.word(texture + 0x34, 0);
    assert_ne!(surface, 0);
    assert_eq!(heap.word(texture + 0x60, 0), 0);
    vec![
        [2, spans, 0, 0],
        [2, 0, 0, 0],
        [7, surface, 0, 0],
        [2, records, 0, 0],
        [2, texture, 0, 0],
        [2, wrapper, 0, 0],
    ]
}

fn parts(ctx: &mut (Ngi, Dx7)) -> (&mut Ngi, &mut Dx7) {
    (&mut ctx.0, &mut ctx.1)
}

fn start() -> (Ngi, Dx7) {
    let (dx7, ngi) = started_textures();
    (ngi, dx7)
}

fn globals(ngi: &Ngi) -> [u32; 2] {
    [
        ngi.terrain_buffers.shade_flag_72048,
        ngi.terrain_buffers.shade_71f78,
    ]
}

fn set_globals(ngi: &mut Ngi, [flag, shade]: [u32; 2]) {
    ngi.terrain_buffers.shade_flag_72048 = flag;
    ngi.terrain_buffers.shade_71f78 = shade;
}

#[test]
fn get_shade_matches_native_vectors() {
    // s7j6-shade.txt, all 27 G rows.
    for flag in [0, 1, 0x100, 0x80000000, 0xffffffff] {
        for old in [0, 0x100, 0xffffffff] {
            for mode in 0..=if flag == 0 { 4 } else { 0 } {
                let mut ctx = start();
                let before = ctx.0.heap.blocks.clone();
                let calls = ctx.1.release_log.len();
                set_globals(&mut ctx.0, [flag, old]);
                let before_answers = ctx.1.answers_left();
                ctx.1.queue_news([if mode == 4 { 0 } else { P }]);
                let mut constructs = 0;
                let result = get_shade_27720(&mut ctx, parts, |ctx, this, outer| {
                    assert_eq!(globals(&ctx.0), [1, old]);
                    assert_eq!(this, P);
                    assert_eq!(outer, 0);
                    assert_eq!(ctx.0.heap.blocks[&this], vec![BACKGROUND; 1620]);
                    assert_eq!(get_shade_27720(ctx, parts, |_, _, _| unreachable!())?, old);
                    constructs += 1;
                    Ok(match mode {
                        0 => this,
                        1 => 0,
                        2 => 0xdeadcafe,
                        3 => {
                            set_globals(&mut ctx.0, [0x80000000, 0x55555555]);
                            this
                        }
                        _ => unreachable!(),
                    })
                })
                .unwrap();
                let expected = if flag != 0 {
                    [flag, old]
                } else {
                    match mode {
                        0 => [1, P],
                        1 | 4 => [1, 0],
                        2 => [1, 0xdeadcafe],
                        3 => [0x80000000, P],
                        _ => unreachable!(),
                    }
                };
                assert_eq!(result, expected[1]);
                assert_eq!(globals(&ctx.0), expected);
                assert_eq!(constructs, usize::from(flag == 0 && mode != 4));
                assert_eq!(
                    ctx.1.answers_left(),
                    before_answers + usize::from(flag != 0)
                );
                assert_eq!(
                    get_shade_27720(&mut ctx, parts, |_, _, _| unreachable!()).unwrap(),
                    result
                );
                assert_eq!(globals(&ctx.0), expected);
                assert_eq!(
                    ctx.1.answers_left(),
                    before_answers + usize::from(flag != 0)
                );
                assert_eq!(ctx.1.release_log.len(), calls);
                if flag == 0 && mode != 4 {
                    assert_eq!(ctx.0.heap.blocks.len(), before.len() + 1);
                    delete_block(&mut ctx.0.heap, &mut ctx.1, P, 0x2773e);
                }
                assert_eq!(ctx.0.heap.blocks, before);
            }
        }
    }
}

#[test]
fn release_shade_matches_native_vectors() {
    // s7j6-shade.txt, all 75 R rows.
    for flag in [0, 1, 0x100, 0x80000000, 0xffffffff] {
        for old in [0, 0x100, 0xffffffff] {
            for mode in [0, 4, 5, 6, 7] {
                let mut ctx = start();
                let before = ctx.0.heap.blocks.clone();
                let calls = ctx.1.release_log.len();
                set_globals(&mut ctx.0, [flag, old]);
                let this = if mode == 7 {
                    0
                } else {
                    ctx.1.queue_news([P]);
                    new_block(&mut ctx.0.heap, &mut ctx.1, 0x1950, 0x2773e)
                };
                let mut destructs = 0;
                let eax = release_shade_28860(&mut ctx, parts, this, |ctx, p| {
                    assert_eq!(p, P);
                    assert_eq!(globals(&ctx.0), [0, old]);
                    assert!(ctx.0.heap.mapped(p));
                    assert_eq!(ctx.1.release_log.len(), calls);
                    destructs += 1;
                    match mode {
                        0 => {}
                        4 => set_globals(&mut ctx.0, [0x100, 0x56789abc]),
                        5 => {
                            ctx.1.queue_news([Q]);
                            let result = get_shade_27720(ctx, parts, |ctx, q, outer| {
                                assert_eq!(globals(&ctx.0), [1, old]);
                                assert_eq!(q, Q);
                                assert_eq!(outer, 0);
                                assert!(ctx.0.heap.mapped(p));
                                assert_eq!(ctx.0.heap.blocks[&q].len(), 1620);
                                Ok(q)
                            })?;
                            assert_eq!(result, Q);
                        }
                        6 => {
                            ctx.1.queue_news([0]);
                            assert_eq!(get_shade_27720(ctx, parts, |_, _, _| unreachable!())?, 0);
                        }
                        _ => unreachable!(),
                    }
                    Ok(())
                })
                .unwrap();
                let expected = match mode {
                    0 | 7 => [0, old],
                    4 => [0x100, 0x56789abc],
                    5 => [1, Q],
                    6 => [1, 0],
                    _ => unreachable!(),
                };
                assert_eq!(eax, 0);
                assert_eq!(globals(&ctx.0), expected);
                assert!(!ctx.0.heap.mapped(P));
                if mode == 7 {
                    assert_eq!(destructs, 0);
                    assert_eq!(ctx.1.release_log.len(), calls);
                } else {
                    assert_eq!(destructs, 1);
                    assert_eq!(ctx.1.release_log[calls..], [[2, P, 0, 0]]);
                }
                if mode == 5 {
                    assert!(ctx.0.heap.mapped(Q));
                    delete_block(&mut ctx.0.heap, &mut ctx.1, Q, 0x28877);
                }
                assert_eq!(ctx.0.heap.blocks, before);
            }
        }
    }
}

#[test]
fn shade_cycles_keep_the_previous_cached_address_during_construction() {
    // s7j6-shade.txt CYCLE, four successive get/get/release calls.
    let mut ctx = start();
    let before = ctx.0.heap.blocks.clone();
    let mut old = 0;
    for this in [P, Q, P, Q] {
        assert!(!ctx.0.heap.mapped(this));
        ctx.1.queue_news([this]);
        assert_eq!(
            get_shade_27720(&mut ctx, parts, |ctx, p, outer| {
                assert_eq!(p, this);
                assert_eq!(outer, 0);
                assert_eq!(globals(&ctx.0), [1, old]);
                assert_eq!(get_shade_27720(ctx, parts, |_, _, _| unreachable!())?, old);
                Ok(p)
            })
            .unwrap(),
            this
        );
        assert_eq!(
            get_shade_27720(&mut ctx, parts, |_, _, _| unreachable!()).unwrap(),
            this
        );
        let calls = ctx.1.release_log.len();
        assert_eq!(
            release_shade_28860(&mut ctx, parts, this, |ctx, p| {
                assert_eq!(p, this);
                assert_eq!(globals(&ctx.0), [0, this]);
                assert!(ctx.0.heap.mapped(p));
                Ok(())
            })
            .unwrap(),
            0
        );
        assert_eq!(ctx.1.release_log[calls..], [[2, this, 0, 0]]);
        assert_eq!(globals(&ctx.0), [0, this]);
        assert_eq!(ctx.0.heap.blocks, before);
        old = this;
    }
}

fn expected_load_prefix(renderer: u32, shader_interface: u32, world: u32, heap: &Heap) -> Vec<u32> {
    let mut words = mask::expected_init(P, BACKGROUND);
    // s7m5-pages.log, I/L: the 28 page constructors and second inline loop.
    for i in 0..28 {
        let offset = (0xd3c + 0x4c * i) / 4;
        words[offset] = 0;
        words[offset + 1] = 0;
        words[offset + 0x48 / 4] = 0;
    }
    words[..3].copy_from_slice(&[0x10065108, 0x100650e8, 0x100650d8]);
    words[0xc10 / 4] = 0;
    words[0xc98 / 4] = 0;
    words[0xc9c / 4] = renderer;
    words[0xca0 / 4] = world;
    words[0xbd0 / 4] = shader_interface;
    words[0xbd4 / 4] = 0;
    for offset in [
        0xcc0, 0xcc4, 0xcc8, 0x15f8, 0x15fc, 0x1644, 0x1648, 0x164c, 0x1650, 0x1654, 0x1658,
        0x165c, 0x1660, 0x1664, 0x1668, 0x166c,
    ] {
        words[offset / 4] = 0;
    }
    // s7j6c-modes.txt N a3bd, the profile established by CTOR_DONE.
    words[0xbd8 / 4..=0xc0c / 4]
        .copy_from_slice(&[0xbaadf001, 9, 4, 7, 4, BACKGROUND, 4, 0, 4, 0, 4, 2, 3, 5]);
    words[0x1918 / 4..=0x1930 / 4].copy_from_slice(&[1, 0, 7, 1, 2, 2, 5]);
    let mut arrays = [0; 3];
    for (i, offset) in [0x18b0, 0x18bc, 0x18c8].into_iter().enumerate() {
        let data = heap.word(P + offset, 0x27bf6);
        assert_eq!(data, LIGHT_ARRAYS[i]);
        assert!(!arrays[..i].contains(&data));
        assert_eq!(heap.blocks[&data], vec![BACKGROUND; 100]);
        arrays[i] = data;
        words[offset as usize / 4..offset as usize / 4 + 3].copy_from_slice(&[data, 0, 100]);
    }
    for (i, offset) in [0x18d4, 0x18e0, 0x18ec].into_iter().enumerate() {
        let data = heap.word(P + offset, 0x27c59);
        assert_eq!(data, SELECTED_ARRAYS[i]);
        assert_eq!(heap.blocks[&data], vec![BACKGROUND; 100]);
        words[offset as usize / 4..offset as usize / 4 + 3].copy_from_slice(&[data, 0, 100]);
    }
    words
}

#[test]
fn shade_atlas_prefix_matches_original_vectors() {
    // Terrain.dll 0x2fe60 through 0x301bf, GOG SHA-256
    // af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
    // s7m6-init.cpp/.log.
    for (fill, last) in [
        (0xbaadf00d, 0xbaad0008),
        (0xffffffff, 0xffff0008),
        (0, 0x00000008),
    ] {
        let mut heap = Heap::default();
        let mut expected = vec![fill; 0x1950 / 4];
        heap.blocks.insert(P, expected.clone());
        expected[0xd38 / 4] = 0;
        expected[0x1618 / 4..0x1644 / 4].copy_from_slice(&[
            0x00010000, 0x00000002, 0x00030002, 0x00030000, 0x00000004, 0x00050004, 0x00050000,
            0x00000006, 0x00070006, 0x00070000, last,
        ]);
        init_atlas_2fe60(&mut heap, P);
        assert_eq!(heap.blocks[&P], expected, "atlas fill {fill:08x}");
    }
}

#[test]
fn shade_constructor_and_destructor_match_native_owned_subset() {
    // s7j6-full.txt: the represented CShade ownership and byte writes
    // are independent of the two texture option words in the H vectors.
    // s7m6-init.log: each GetTickCount value reaches srand once.
    for (base, tick) in [
        (1, 0u32),
        (7, 1),
        (1, 0x119e61b7),
        (7, 0xbaadf00d),
        (1, 0xffffffff),
    ] {
        let mut ctx = start();
        prepare_shade_fixture(&mut ctx.0, &mut ctx.1);
        let world = ctx.0.terrain_get_world_166a0(&mut ctx.1);
        let shader_interface = ctx.0.terrain_buffers.shader.object_72068.wrapping_add(4);
        let renderer = ctx.0.world_renderer;
        let original_refs = ctx.0.heap.word(renderer + 4, 0);
        ctx.0.heap.set_word(renderer + 4, base, 0);
        let before = ctx.0.heap.blocks.clone();
        let live = ctx.1.live_objects();
        ctx.1
            .queue_news([P].into_iter().chain(LIGHT_ARRAYS).chain(SELECTED_ARRAYS));
        let mut loaded = 0;
        let seeds = std::cell::RefCell::new(Vec::new());
        assert_eq!(
            get_shade_27720(&mut ctx, parts, |ctx, p, outer| {
                construct_shade_278e0(
                    ctx,
                    parts,
                    p,
                    outer,
                    Some(BACKGROUND),
                    || seeds.borrow_mut().push(tick),
                    |ctx, p| {
                        assert_eq!(&*seeds.borrow(), &[tick]);
                        assert_eq!(globals(&ctx.0), [1, 0]);
                        assert_eq!(
                            ctx.0.heap.blocks[&p],
                            expected_load_prefix(renderer, shader_interface, world, &ctx.0.heap)
                        );
                        assert_eq!(ctx.0.heap.word(renderer + 4, 0), base + 1);
                        assert_eq!(ctx.0.terrain_buffers.primitive_buffers, [0; 2]);
                        assert_eq!(ctx.0.heap.blocks.len(), before.len() + 7);
                        loaded += 1;
                        Ok(())
                    },
                    |_| unreachable!(),
                )
            })
            .unwrap(),
            P
        );
        assert_eq!(loaded, 1);
        assert_eq!(&*seeds.borrow(), &[tick]);
        assert_eq!(globals(&ctx.0), [1, P]);
        assert_eq!(ctx.0.heap.word(renderer + 4, 0), base + 39);
        assert_eq!(ctx.0.heap.blocks.len(), before.len() + 77);
        let atlas = atlas_blocks(&ctx.0.heap, P);
        let atlas_deletes = atlas_delete_calls(&ctx.0.heap, P);
        let mut expected = expected_load_prefix(renderer, shader_interface, world, &ctx.0.heap);
        expected[0xd28 / 4] = atlas[0];
        expected[0x1594 / 4] = 0xbaadf001;
        expected[0x1598 / 4] = 0x50;
        for offset in [
            0x159c, 0x15a0, 0x15a4, 0x15bc, 0x15c0, 0x15c4, 0x15cc, 0x15d0, 0x15d4, 0x15dc,
        ] {
            expected[offset / 4] = 0;
        }
        for offset in [0x15ac, 0x15b0, 0x15b4] {
            expected[offset / 4] = 0x3f800000;
        }
        expected[0x15e0 / 4] = atlas[1];
        expected[0xca8 / 4] = 0xbaadf001;
        expected[0xd38 / 4] = 0;
        expected[0x1618 / 4..0x1644 / 4].copy_from_slice(&[
            0x00010000, 0x00000002, 0x00030002, 0x00030000, 0x00000004, 0x00050004, 0x00050000,
            0x00000006, 0x00070006, 0x00070000, 0xbaad0008,
        ]);
        expected[0x1914 / 4] = 0;
        expected[0x1670 / 4] = 0xbaad0000;
        expected[0x1724 / 4] = 1;
        expected[0x1728 / 4] = 6;
        expected[0x172c / 4] = 0xbaadf000;
        expected[0xccc / 4] = 0;
        assert_eq!(ctx.0.heap.blocks[&P], expected);
        assert_eq!(
            get_shade_27720(&mut ctx, parts, |_, _, _| unreachable!()).unwrap(),
            P
        );
        assert_eq!(&*seeds.borrow(), &[tick]);
        let light_arrays = LIGHT_ARRAYS;
        let owner_blocks: Vec<_> = ctx
            .0
            .heap
            .blocks
            .keys()
            .copied()
            .filter(|address| {
                *address != P
                    && !atlas.contains(address)
                    && !light_arrays.contains(address)
                    && !SELECTED_ARRAYS.contains(address)
                    && !before.contains_key(address)
            })
            .collect();
        assert_eq!(owner_blocks.len(), 66);
        let owners = ctx.0.terrain_buffers.primitive_buffers;
        let expected_deletes: Vec<_> = terrain_layer_delete_calls(&owner_blocks[..33])
            .into_iter()
            .chain([[2, owners[0], 0, 0]])
            .chain(terrain_layer_delete_calls(&owner_blocks[33..]))
            .chain([[2, owners[1], 0, 0]])
            .collect();
        ctx.0.heap.blocks.get_mut(&P).unwrap()[..3].fill(0x12345678);
        let calls = ctx.1.release_log.len();
        let mut released = 0;
        assert_eq!(
            release_shade_28860(&mut ctx, parts, P, |ctx, p| {
                destroy_shade_28370(ctx, parts, p, |ctx| {
                    assert_eq!(globals(&ctx.0), [0, P]);
                    assert_eq!(ctx.0.terrain_buffers.primitive_buffers, [0; 2]);
                    assert_eq!(ctx.0.heap.word(renderer + 4, 0), base);
                    assert_eq!(ctx.0.heap.blocks[&p], expected);
                    assert_eq!(ctx.0.heap.blocks.len(), before.len() + 11);
                    assert_eq!(ctx.1.release_log[calls..], expected_deletes);
                    released += 1;
                    Ok(())
                })
            })
            .unwrap(),
            0
        );
        assert_eq!(released, 1);
        assert_eq!(globals(&ctx.0), [0, P]);
        assert_eq!(ctx.0.heap.blocks, before);
        assert_eq!(ctx.1.live_objects(), live);
        assert_eq!(
            ctx.1.release_log[calls..],
            [
                expected_deletes,
                atlas_deletes,
                light_arrays
                    .into_iter()
                    .chain(SELECTED_ARRAYS)
                    .rev()
                    .map(|p| [2, p, 0, 0])
                    .collect(),
                vec![[2, P, 0, 0]]
            ]
            .concat()
        );
        ctx.0.heap.set_word(renderer + 4, original_refs, 0);
    }
}

#[test]
fn shade_constructor_failure_releases_only_acquired_owners_and_material() {
    for failure in [0, 1, 2, 3] {
        let mut ctx = start();
        prepare_shade_fixture(&mut ctx.0, &mut ctx.1);
        let world = ctx.0.terrain_get_world_166a0(&mut ctx.1);
        let shader_interface = ctx.0.terrain_buffers.shader.object_72068.wrapping_add(4);
        let renderer = ctx.0.world_renderer;
        let refs = ctx.0.heap.word(renderer + 4, 0);
        let before = ctx.0.heap.blocks.clone();
        let live = ctx.1.live_objects();
        let calls = ctx.1.release_log.len();
        let mut allocs = vec![P];
        allocs.extend(LIGHT_ARRAYS);
        allocs.extend(SELECTED_ARRAYS);
        match failure {
            0 => ctx.0.drivers.renderer = 0,
            1 => {}
            2 => {
                allocs.extend(ATLAS_BLOCKS);
                allocs.push(0);
            }
            3 => {
                allocs.extend(ATLAS_BLOCKS);
                // The first complete owner takes 33 allocations before new of the second owner.
                allocs.extend((1..=33).map(|i| P + i * 0x10000));
                allocs.push(0);
            }
            _ => unreachable!(),
        }
        ctx.1.queue_news(allocs);
        let mut loaded = 0;
        let mut released = 0;
        let mut atlas_deletes = Vec::new();
        let error = get_shade_27720(&mut ctx, parts, |ctx, p, outer| {
            construct_shade_278e0(
                ctx,
                parts,
                p,
                outer,
                Some(BACKGROUND),
                || {},
                |ctx, p| {
                    assert_eq!(
                        ctx.0.heap.blocks[&p],
                        expected_load_prefix(renderer, shader_interface, world, &ctx.0.heap)
                    );
                    loaded += 1;
                    if failure == 1 {
                        return Err("material load failed".into());
                    }
                    Ok(())
                },
                |ctx| {
                    assert_eq!(ctx.0.terrain_buffers.primitive_buffers, [0; 2]);
                    assert_eq!(ctx.0.heap.word(renderer + 4, 0), refs);
                    assert_eq!(ctx.0.heap.word(p + 0xc98, 0), 0);
                    assert_eq!(ctx.0.heap.word(p + 0xc9c, 0), renderer);
                    assert_eq!(ctx.0.heap.word(p + 0xca0, 0), world);
                    assert!(ctx.0.heap.mapped(p));
                    assert_eq!(globals(&ctx.0), [0, 0]);
                    assert_eq!(atlas_blocks(&ctx.0.heap, p), ATLAS_BLOCKS);
                    atlas_deletes = atlas_delete_calls(&ctx.0.heap, p);
                    released += 1;
                    // Even if cleanup itself fails, the startup error is returned.
                    if failure == 3 {
                        return Err("material release failed".into());
                    }
                    Ok(())
                },
            )
        })
        .unwrap_err();
        let expected = match failure {
            0 => "0x27dac",
            1 => "material load failed",
            2 => "0x27e60",
            3 => "0x27e9f",
            _ => unreachable!(),
        };
        assert!(error.contains(expected), "{error}");
        assert_eq!(loaded, usize::from(failure != 0));
        assert_eq!(released, usize::from(failure >= 2));
        ctx.0.drivers.renderer = renderer;
        assert_eq!(globals(&ctx.0), [0, 0]);
        assert_eq!(ctx.0.terrain_buffers.primitive_buffers, [0; 2]);
        assert!(ctx.0.heap.mapped(world));
        assert_eq!(ctx.0.heap.blocks, before);
        assert_eq!(ctx.1.live_objects(), live);
        let deletes = &ctx.1.release_log[calls..];
        let expected_tail: Vec<_> = atlas_deletes
            .into_iter()
            .chain(
                LIGHT_ARRAYS
                    .into_iter()
                    .chain(SELECTED_ARRAYS)
                    .rev()
                    .map(|p| [2, p, 0, 0]),
            )
            .chain([[2, P, 0, 0]])
            .collect();
        assert!(deletes.ends_with(&expected_tail), "{deletes:?}");
        for address in LIGHT_ARRAYS.into_iter().chain(SELECTED_ARRAYS) {
            assert_eq!(deletes.iter().filter(|row| row[1] == address).count(), 1);
        }
    }
}

#[test]
fn world3d_renderer_and_shade_lifetime_match_existing_display_vectors() {
    // s7j6-world.txt W, the existing-renderer path (third input word 1).
    // Both startup settings have the same represented sequence.
    for base in [1, 2, 7] {
        for (technique, expected_technique) in [(0, 0), (0x80000000, 1)] {
            let mut ctx = start();
            prepare_shade_fixture(&mut ctx.0, &mut ctx.1);
            let world = ctx.0.terrain_get_world_166a0(&mut ctx.1);
            let renderer = ctx.0.world_renderer;
            let technique_address = renderer + 0x80 + 6 * 4;
            let original_refs = ctx.0.heap.word(renderer + 4, 0);
            let original_technique = ctx.0.heap.word(technique_address, 0);
            ctx.0.heap.set_word(renderer + 4, base, 0);
            ctx.0.heap.set_word(technique_address, technique, 0);
            let before = ctx.0.heap.blocks.clone();
            let live = ctx.1.live_objects();
            for _ in 0..2 {
                ctx.0.world_renderer = 0x11111111;
                assert_eq!(
                    ctx.0.init_game_technique_13e90().unwrap(),
                    expected_technique
                );
                assert_eq!(ctx.0.world_renderer, renderer);
                assert_eq!(ctx.0.heap.word(renderer + 4, 0), base + 1);
                let mut loaded = 0;
                let shade = get_shade_27720(&mut ctx, parts, |ctx, p, outer| {
                    construct_shade_278e0(
                        ctx,
                        parts,
                        p,
                        outer,
                        Some(BACKGROUND),
                        || {},
                        |ctx, this| {
                            assert_eq!(this, p);
                            assert_eq!(ctx.0.terrain_buffers.primitive_buffers, [0; 2]);
                            assert_eq!(ctx.0.heap.word(this + 0xc98, 0), 0);
                            assert_eq!(ctx.0.heap.word(this + 0xca0, 0), world);
                            assert_eq!(ctx.0.heap.word(renderer + 4, 0), base + 2);
                            loaded += 1;
                            Ok(())
                        },
                        |_| unreachable!(),
                    )
                })
                .unwrap();
                assert_eq!(loaded, 1);
                assert_eq!(globals(&ctx.0), [1, shade]);
                assert_eq!(ctx.0.heap.word(renderer + 4, 0), base + 40);
                assert_eq!(ctx.0.heap.blocks.len(), before.len() + 77);

                let mut released = 0;
                assert_eq!(
                    release_shade_28860(&mut ctx, parts, shade, |ctx, this| {
                        destroy_shade_28370(ctx, parts, this, |ctx| {
                            assert_eq!(globals(&ctx.0), [0, shade]);
                            assert!(ctx.0.heap.mapped(shade));
                            assert_eq!(ctx.0.heap.word(shade + 0xc9c, 0), renderer);
                            assert_eq!(ctx.0.heap.blocks.len(), before.len() + 11);
                            assert_eq!(ctx.0.heap.word(renderer + 4, 0), base + 1);
                            released += 1;
                            Ok(())
                        })
                    })
                    .unwrap(),
                    0
                );
                assert_eq!(released, 1);
                assert!(!ctx.0.heap.mapped(shade));
                assert_eq!(ctx.0.terrain_buffers.primitive_buffers, [0; 2]);
                assert_eq!(ctx.0.heap.blocks.len(), before.len());
                let calls = ctx.1.release_log.len();
                assert_eq!(ctx.0.close_game_renderer_13680(&mut ctx.1), base);
                assert_eq!(ctx.0.world_renderer, 0);
                assert_eq!(ctx.0.drivers.renderer, renderer);
                assert_eq!(ctx.0.heap.word(renderer + 4, 0), base);
                assert_eq!(ctx.0.heap.blocks, before);
                assert_eq!(ctx.1.release_log.len(), calls);
                assert_eq!(ctx.1.live_objects(), live);
            }
            ctx.0.heap.set_word(renderer + 4, original_refs, 0);
            ctx.0
                .heap
                .set_word(technique_address, original_technique, 0);
            ctx.0.world_renderer = renderer;
        }
    }
}

#[test]
fn world3d_renderer_close_matches_all_native_z_vectors() {
    // s7j6-world.txt Z. The renderer to release is the result of niGet3DRender.
    for base in [0, 2, 3, 8, 0x100] {
        for world in [0, 0x12345678] {
            let mut ctx = start();
            let renderer = ctx.0.world_renderer;
            let original_refs = ctx.0.heap.word(renderer + 4, 0);
            ctx.0.heap.set_word(renderer + 4, base, 0);
            ctx.0.world_renderer = world;
            if base == 0 {
                ctx.0.drivers.renderer = 0;
            }
            let before = ctx.0.heap.blocks.clone();
            let calls = ctx.1.release_log.len();
            let expected = if base == 0 { 0 } else { base - 1 };
            assert_eq!(ctx.0.close_game_renderer_13680(&mut ctx.1), expected);
            assert_eq!(ctx.0.world_renderer, if base == 0 { world } else { 0 });
            assert_eq!(ctx.0.drivers.renderer, if base == 0 { 0 } else { renderer });
            assert_eq!(ctx.0.heap.word(renderer + 4, 0), expected);
            assert_eq!(ctx.1.release_log.len(), calls);
            ctx.0.heap.set_word(renderer + 4, base, 0);
            assert_eq!(ctx.0.heap.blocks, before);
            ctx.0.heap.set_word(renderer + 4, original_refs, 0);
            ctx.0.drivers.renderer = renderer;
            ctx.0.world_renderer = renderer;
        }
    }
}

#[test]
fn world3d_init_renderer_missing_display_stops_after_null_store() {
    let mut ctx = start();
    let renderer = ctx.0.world_renderer;
    let before = ctx.0.heap.blocks.clone();
    let calls = ctx.1.release_log.len();
    ctx.0.drivers.renderer = 0;
    ctx.0.world_renderer = 0x11111111;
    let error = ctx.0.init_game_technique_13e90().unwrap_err();
    assert!(error.contains("World3D.dll RVA 0x1408c"));
    assert_eq!(ctx.0.world_renderer, 0);
    assert_eq!(ctx.0.drivers.renderer, 0);
    assert_eq!(ctx.0.heap.blocks, before);
    assert_eq!(ctx.1.release_log.len(), calls);
    ctx.0.drivers.renderer = renderer;
    ctx.0.world_renderer = renderer;
}
