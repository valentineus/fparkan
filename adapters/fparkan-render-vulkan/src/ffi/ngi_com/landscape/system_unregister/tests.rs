use super::*;
use fparkan_terrain::landscape::query_scene_10680;
use fparkan_world::registry::registration::unregister_object_5ea0;
use fparkan_world::registry::{class_objects_7a00, first_landscape_79d0, LIMIT_WORD};
use fparkan_x87::terrain::scene::{object_id_55240, SceneNode};
use std::convert::Infallible;

const QUEUE: u32 = 0x2000;
const SCENE: u32 = 0x3000;
const LAND: u32 = 0x100004;
const SYSTEM: u32 = 0x4000;
const BUILDING_TABLE: u32 = 0x5000;
const OBJECT_A: u32 = 0x6000;
const OBJECT_B: u32 = 0x7000;
const TABLE_A: u32 = 0x8000;
const TABLE_B: u32 = 0x9000;
const QUERY_OUT: u32 = 0xa000;
const QUERY: u32 = 0xb000;
const IDENTITY: u32 = 0xb004;
const UPDATE_A: u32 = 0xb008;
const UPDATE_B: u32 = 0xb00c;
const OUTER: u32 = 0xc000;
const AUX: usize = (0x15e148 - 0x1554a8) / 4;
const STAMP: usize = (0x158388 - 0x1554a8) / 4;

struct FixtureHost {
    query_ok: bool,
    rewrite: bool,
    calls: Vec<[u32; 5]>,
}

impl SystemUpdateHost for FixtureHost {
    type Error = Infallible;

    fn timestamp(&mut self, _: &mut Heap, _: u32) -> u64 {
        panic!("profiling is disabled in this fixture")
    }

    fn log_stream(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        panic!("the removed scene is non-null")
    }

    fn log_text(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        panic!("the removed scene is non-null")
    }

    fn query(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        method: u32,
        id: u32,
        out: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        self.calls.push([site, object, method, id, out]);
        // The existing frame word is deliberately left untouched.
        Ok(u32::from(self.query_ok))
    }

    fn identity(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        self.calls.push([site, object, method, 0, 0]);
        if self.rewrite {
            heap.set_word(QUERY_OUT, OBJECT_B, site);
        }
        Ok(0)
    }

    fn update(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        method: u32,
        argument: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        self.calls.push([site, object, method, argument, 0]);
        Ok(0)
    }
}

struct Context {
    heap: Heap,
    stack: X87Stack,
    host: FixtureHost,
    classes: Vec<u32>,
    calls: Vec<u32>,
}

fn fixture(kind: u32, landscape: bool, query_ok: bool, rewrite: bool) -> Context {
    let mut heap = Heap::default();
    let id = ((0x10 | kind) << 24) | 0;
    let mut node = vec![0; 0x130 / 4];
    node[0] = BUILDING_TABLE;
    node[0x120 / 4] = id;
    heap.blocks.insert(SCENE, node);
    heap.blocks.insert(QUEUE, vec![0x1002_0a18]);
    heap.blocks.insert(BUILDING_TABLE, vec![QUERY]);
    heap.blocks.insert(OBJECT_A, vec![TABLE_A]);
    heap.blocks.insert(OBJECT_B, vec![TABLE_B]);
    for (table, update) in [(TABLE_A, UPDATE_A), (TABLE_B, UPDATE_B)] {
        let mut words = vec![0; 13];
        words[0x30 / 4] = IDENTITY;
        words[0x2c / 4] = update;
        heap.blocks.insert(table, words);
    }
    heap.blocks.insert(QUERY_OUT, vec![OBJECT_A]);
    heap.blocks.insert(SYSTEM, vec![IMAGE + 0x39810]);
    let mut system_table = vec![0; 5];
    system_table[0x10 / 4] = IMAGE + 0x1fa20;
    heap.blocks.insert(IMAGE + 0x39810, system_table);
    heap.blocks.insert(IMAGE + 0x42fcc, vec![0]);
    let mut land = vec![0; 0x7bf0 / 4];
    land[0] = 0x1006_44d0;
    land[0x7bec / 4] = SYSTEM;
    heap.blocks.insert(LAND - 4, land);

    let mut classes = vec![0; 5 * 3001];
    classes[3001] = u32::from(landscape);
    classes[3002] = LAND;
    classes[kind as usize * 3001] = 1;
    classes[kind as usize * 3001 + 1] = SCENE;
    classes[kind as usize * 3001 + 2] = 0x1234_5678;
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(1.0_f32.to_bits());
    Context {
        heap,
        stack,
        host: FixtureHost {
            query_ok,
            rewrite,
            calls: vec![],
        },
        classes,
        calls: vec![],
    }
}

fn run(kind: u32, landscape: bool, query_ok: bool, rewrite: bool) -> Context {
    run_with_outer_failure(kind, landscape, query_ok, rewrite, false)
}

fn run_with_outer_failure(
    kind: u32,
    landscape: bool,
    query_ok: bool,
    rewrite: bool,
    outer_failure: bool,
) -> Context {
    let mut ctx = fixture(kind, landscape, query_ok, rewrite);
    if outer_failure {
        ctx.heap.set_word(LAND + 0x270, OUTER, 0x10680);
    }
    let before = ctx.stack;
    let mut classes = ctx.classes.clone();
    let mut groups = vec![0; LIMIT_WORD + 2];
    groups[0] = SCENE;
    groups[1] = 0x1111_1111;
    groups[AUX] = 0xaaaa_aaaa;
    groups[AUX + 1] = 0x2222_2222;
    groups[STAMP] = 0x3333_3333;
    groups[STAMP + 1] = 0x4444_4444;
    groups[LIMIT_WORD] = 1;
    groups[LIMIT_WORD + 1] = 0x5555_5555;
    let mut expected_groups = groups.clone();
    expected_groups[0] = 0;
    expected_groups[AUX] = 0;
    expected_groups[STAMP] = 42;
    expected_groups[LIMIT_WORD] = 0;
    let mut expected_classes = classes.clone();
    expected_classes[kind as usize * 3001] = 0;
    let mut count = 2;
    let result = unregister_object_5ea0(
        &mut groups,
        &mut classes,
        &mut count,
        42,
        QUEUE,
        SCENE,
        &mut ctx,
        |ctx, scene| {
            assert_eq!(scene, SCENE);
            let node: &SceneNode = ctx.heap.blocks[&scene].as_slice().try_into().unwrap();
            object_id_55240(node)
        },
        |ctx, queue| {
            ctx.calls.push(0x5f93);
            assert_eq!((queue, ctx.heap.word(queue, 0x5f93)), (QUEUE, 0x1002_0a18));
            first_landscape_79d0(
                queue,
                |_, kind, count| class_objects_7a00(&ctx.classes, kind, count),
                |address| ctx.classes[((address - 0x1003_a758) / 4) as usize],
            )
        },
        |ctx, scene, id, out| {
            ctx.calls.push(0x5fb0);
            assert_eq!((scene, id), (LAND, 0x302));
            query_scene_10680(&ctx.heap, scene, id, out, |outer, outer_id, _| {
                assert!(outer_failure, "unexpected outer landscape");
                assert_eq!((outer, outer_id), (OUTER, 0x302));
                ctx.calls.push(0x10680);
                0
            })
        },
        |ctx, groups, system, scene| {
            assert_eq!((groups[0], groups[AUX], groups[STAMP]), (0, 0, 42));
            ctx.calls.push(0x5fc2);
            assert_eq!((system, scene), (SYSTEM, SCENE));
            notify_removed_system_5fc2(
                &mut ctx.heap,
                &mut ctx.stack,
                system,
                scene,
                QUERY_OUT,
                &mut ctx.host,
            )
            .unwrap()
        },
        |_, _, _, _| panic!("unexpected diagnostic"),
        |_, _, _| panic!("unexpected error"),
    );
    assert_eq!(result, 1);
    assert_eq!(count, 1);
    assert_eq!(groups, expected_groups);
    assert_eq!(classes, expected_classes);
    assert_eq!(ctx.stack, before);
    ctx
}

#[test]
fn unregister_dispatches_to_system_and_rereads_the_query_word() {
    for kind in [3, 4] {
        let ctx = run(kind, true, true, true);
        assert_eq!(ctx.calls, [0x5f93, 0x5fb0, 0x5fc2]);
        assert_eq!(
            ctx.host.calls,
            [
                [0x1fabb, SCENE, QUERY, 0x10, QUERY_OUT],
                [0x1fac8, OBJECT_A, IDENTITY, 0, 0],
                [0x1fad4, OBJECT_B, UPDATE_B, u32::MAX, 0],
            ]
        );
    }
    let ctx = run(3, true, true, false);
    assert_eq!(
        ctx.host.calls[2],
        [0x1fad4, OBJECT_A, UPDATE_A, u32::MAX, 0]
    );
}

#[test]
fn unregister_skips_unavailable_or_rejected_receivers() {
    let ctx = run(3, false, true, false);
    assert_eq!(ctx.calls, [0x5f93]);
    assert!(ctx.host.calls.is_empty());
    let ctx = run(3, true, false, false);
    assert_eq!(ctx.calls, [0x5f93, 0x5fb0, 0x5fc2]);
    assert_eq!(ctx.host.calls, [[0x1fabb, SCENE, QUERY, 0x10, QUERY_OUT]]);
    let ctx = run(2, true, true, false);
    assert!(ctx.calls.is_empty());
    assert!(ctx.host.calls.is_empty());
}

#[test]
fn unregister_skips_a_failed_outer_query() {
    let ctx = run_with_outer_failure(3, true, true, false, true);
    assert_eq!(ctx.calls, [0x5f93, 0x5fb0, 0x10680]);
    assert!(ctx.host.calls.is_empty());
}
