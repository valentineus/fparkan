use super::*;

// The addresses below substitute the CRT allocations and layer factories at
// the manager boundary. s7j5-build.txt includes their actual DLL internals.
const OWNER: u32 = 0x1000;
const OLD_WORLD: u32 = 0x1100;
const OLD_SCENE: u32 = 0x1200;
const OTHER_WORLD: u32 = 0x1300;
const OTHER_SCENE: u32 = 0x1400;
const ALLOC_WORLD: u32 = 0x1e9ce;
const ALLOC_SCENE: u32 = 0x1ea08;
const FREE_WORLD: u32 = 0x1e98f;
const FREE_SCENE: u32 = 0x1e9b7;

#[derive(Debug, PartialEq, Eq)]
enum Call {
    Delete(u32),
    Free(u32, u32),
    Alloc(u32, u32),
    Create([u32; 6]),
}
use Call::*;

struct Fixture {
    heap: Heap,
    calls: Vec<Call>,
    allocated: u32,
    created: u32,
    change: u32,
    failed_layer: Option<u32>,
    failed_alloc_rva: Option<u32>,
}

impl Fixture {
    fn new(flag: u32, world: u32, scene: u32) -> Self {
        let mut heap = Heap::default();
        heap.blocks.insert(
            OWNER,
            vec![
                0x10064df0, 0x30000, 0xa5a5a5a5, 0xa5a5a5a5, world, OLD_WORLD, scene, OLD_SCENE,
                flag,
            ],
        );
        heap.blocks.insert(OLD_WORLD, vec![1, 2, 3, 4]);
        heap.blocks.insert(OLD_SCENE, vec![5, 6, 7, 8]);
        heap.blocks.insert(OTHER_WORLD, vec![9, 10, 11, 12]);
        heap.blocks.insert(OTHER_SCENE, vec![13, 14, 15, 16]);
        Self {
            heap,
            calls: Vec::new(),
            allocated: 0,
            created: 0,
            change: 0,
            failed_layer: None,
            failed_alloc_rva: None,
        }
    }

    fn configure(
        &mut self,
        world_count: u32,
        scene_count: u32,
        world: &[[u32; 6]],
        scene: &[[u32; 6]],
    ) -> u32 {
        configure_1e960(
            self,
            |ctx| &mut ctx.heap,
            OWNER,
            world_count,
            world,
            scene_count,
            scene,
            |ctx, id, eax| {
                let expected_eax = if ctx
                    .calls
                    .iter()
                    .any(|call| matches!(call, Free(_, FREE_WORLD)))
                {
                    ctx.heap.word(OWNER + 0x18, 0)
                } else {
                    ctx.heap.word(OWNER + 0x14, 0)
                };
                assert_eq!(eax, expected_eax);
                ctx.calls.push(Delete(id));
                match (id, ctx.change) {
                    (1, 1) => ctx.heap.set_word(OWNER + 0x10, 1, 0),
                    (1, 2) => ctx.heap.set_word(OWNER + 0x10, 4, 0),
                    (1, 3) => ctx.heap.set_word(OLD_WORLD + 4, 21, 0),
                    (1, 4) => ctx.heap.set_word(OWNER + 0x14, OTHER_WORLD, 0),
                    (1, 5) => ctx.heap.set_word(OWNER + 0x18, 0, 0),
                    (5, 6) => ctx.heap.set_word(OWNER + 0x18, 1, 0),
                    (5, 7) => ctx.heap.set_word(OWNER + 0x18, 4, 0),
                    (5, 8) => ctx.heap.set_word(OLD_SCENE + 4, 22, 0),
                    (5, 9) => ctx.heap.set_word(OWNER + 0x1c, OTHER_SCENE, 0),
                    (5, 10) => ctx.heap.set_word(OWNER + 0x18, 0xffffffff, 0),
                    _ => {}
                }
            },
            |ctx, address, rva| {
                ctx.calls.push(Free(address, rva));
                assert!(ctx.heap.blocks.remove(&address).is_some());
            },
            |ctx, bytes, rva| {
                ctx.calls.push(Alloc(bytes, rva));
                let address = 0x2000 + ctx.allocated * 0x100;
                ctx.allocated += 1;
                if bytes == 0xfffffffc || ctx.failed_alloc_rva == Some(rva) {
                    return 0;
                }
                assert!(bytes <= 56);
                ctx.heap
                    .blocks
                    .insert(address, vec![0xcdcdcdcd; (bytes / 4).max(1) as usize]);
                address
            },
            |ctx, params| {
                ctx.calls.push(Create(*params));
                let index = ctx.created;
                ctx.created += 1;
                if ctx.failed_layer == Some(index) {
                    0
                } else {
                    0x10000 + index * 0x100
                }
            },
        )
    }

    fn check_tables(
        &self,
        counts: [u32; 2],
        addresses: [u32; 2],
        flag: u32,
        world_ids: &[u32],
        scene_ids: &[u32],
    ) {
        assert_eq!(
            self.heap.blocks[&OWNER],
            [
                0x10064df0,
                0x30000,
                0xa5a5a5a5,
                0xa5a5a5a5,
                counts[0],
                addresses[0],
                counts[1],
                addresses[1],
                flag
            ]
        );
        for (address, ids) in addresses.into_iter().zip([world_ids, scene_ids]) {
            if address == 0 {
                assert!(ids.is_empty());
            } else if ids.is_empty() {
                assert_eq!(self.heap.blocks[&address], [0xcdcdcdcd]);
            } else {
                assert_eq!(self.heap.blocks[&address], ids);
            }
        }
    }
}

fn parameters() -> ([[u32; 6]; 4], [[u32; 6]; 14]) {
    let mut world = [[0; 6]; 4];
    let mut scene = [[0; 6]; 14];
    scene[0][0] = 2;
    init_world_layers_27260(&mut world);
    init_scene_layers_27350(&mut scene);
    assert_eq!(world.map(|row| row[0]), [0, 0, 0, 0]);
    assert_eq!(
        scene.map(|row| row[0]),
        [2, 2, 2, 2, 2, 1, 3, 3, 2, 0, 2, 0, 5, 2]
    );
    (world, scene)
}

fn build_calls(
    world_bytes: u32,
    scene_bytes: u32,
    world: &[[u32; 6]],
    scene: &[[u32; 6]],
) -> Vec<Call> {
    std::iter::once(Alloc(world_bytes, ALLOC_WORLD))
        .chain(world.iter().copied().map(Create))
        .chain(std::iter::once(Alloc(scene_bytes, ALLOC_SCENE)))
        .chain(scene.iter().copied().map(Create))
        .collect()
}

fn layer_ids(start: u32, count: u32) -> Vec<u32> {
    (start..start + count)
        .map(|i| 0x10000 + i * 0x100)
        .collect()
}

#[test]
fn configure_game_rebuild_remove_native_vectors() {
    let (world, scene) = parameters();
    let mut ctx = Fixture::new(0x6a55cc00, 0, 0);
    let world_ids = layer_ids(0, 4);
    let scene_ids = layer_ids(4, 14);
    let eax = ctx.configure(4, 14, &world, &scene);
    assert_eq!(ctx.calls, build_calls(16, 56, &world, &scene));
    assert_eq!(eax, 0x11100);
    ctx.check_tables(
        [4, 14],
        [0x2000, 0x2100],
        0x6a55cc01,
        &world_ids,
        &scene_ids,
    );

    ctx.calls.clear();
    ctx.heap.set_word(OWNER + 0x20, 0xff008081, 0);
    let eax = ctx.configure(4, 14, &world, &scene);
    let expected = world_ids
        .into_iter()
        .map(Delete)
        .chain(std::iter::once(Free(0x2000, FREE_WORLD)))
        .chain(scene_ids.into_iter().map(Delete))
        .chain(std::iter::once(Free(0x2100, FREE_SCENE)))
        .chain(build_calls(16, 56, &world, &scene))
        .collect::<Vec<_>>();
    assert_eq!(ctx.calls, expected);
    let world_ids = layer_ids(18, 4);
    let scene_ids = layer_ids(22, 14);
    assert_eq!(eax, 0x12300);
    ctx.check_tables(
        [4, 14],
        [0x2200, 0x2300],
        0xff008001,
        &world_ids,
        &scene_ids,
    );
    assert!(!ctx.heap.mapped(0x2000) && !ctx.heap.mapped(0x2100));

    ctx.calls.clear();
    ctx.heap.set_word(OWNER + 0x20, 0x80000001, 0);
    let eax = ctx.configure(0, 0, &world, &scene);
    let expected = world_ids
        .into_iter()
        .map(Delete)
        .chain(std::iter::once(Free(0x2200, FREE_WORLD)))
        .chain(scene_ids.into_iter().map(Delete))
        .chain(std::iter::once(Free(0x2300, FREE_SCENE)))
        .chain(build_calls(0, 0, &[], &[]))
        .collect::<Vec<_>>();
    assert_eq!(ctx.calls, expected);
    assert_eq!(eax, 0x2500);
    ctx.check_tables([0, 0], [0x2400, 0x2500], 0x80000001, &[], &[]);
    assert!(!ctx.heap.mapped(0x2200) && !ctx.heap.mapped(0x2300));
}

#[test]
fn configure_new_native_vectors() {
    let (world, scene) = parameters();
    // NEW: (input count, number of factory calls, requested bytes, result address).
    let world_cases = [
        (0, 0, 0, 0x2000),
        (1, 1, 4, 0x2000),
        (4, 4, 16, 0x2000),
        (0x80000000, 0, 0, 0x2000),
        (0xffffffff, 0, 0xfffffffc, 0),
    ];
    let scene_cases = [
        (0, 0, 0, 0x2100),
        (1, 1, 4, 0x2100),
        (14, 14, 56, 0x2100),
        (0x80000000, 0, 0, 0x2100),
        (0xffffffff, 0, 0xfffffffc, 0),
    ];
    for (w, w_len, w_bytes, w_address) in world_cases {
        for (s, s_len, s_bytes, s_address) in scene_cases {
            let mut ctx = Fixture::new(0x6a55cc00, 0, 0);
            let eax = ctx.configure(w, s, &world, &scene);
            let world_ids = layer_ids(0, w_len);
            let scene_ids = layer_ids(w_len, s_len);
            assert_eq!(
                ctx.calls,
                build_calls(
                    w_bytes,
                    s_bytes,
                    &world[..w_len as usize],
                    &scene[..s_len as usize]
                )
            );
            assert_eq!(eax, scene_ids.last().copied().unwrap_or(s_address));
            ctx.check_tables(
                [w, s],
                [w_address, s_address],
                0x6a55cc01,
                &world_ids,
                &scene_ids,
            );
        }
    }
}

#[test]
fn configure_old_and_empty_native_vectors() {
    let (world, scene) = parameters();
    for flag in [0, 1, 2, 0x80, 0xff] {
        for change in 0..=if flag == 0 { 0 } else { 10 } {
            let mut ctx = Fixture::new(0xf1ff0000 | flag, 2, 2);
            ctx.change = change;
            let eax = ctx.configure(1, 2, &world, &scene);
            let mut expected = if flag == 0 {
                Vec::new()
            } else {
                match change {
                    0 => vec![
                        Delete(1),
                        Delete(2),
                        Free(OLD_WORLD, FREE_WORLD),
                        Delete(5),
                        Delete(6),
                        Free(OLD_SCENE, FREE_SCENE),
                    ],
                    1 => vec![
                        Delete(1),
                        Free(OLD_WORLD, FREE_WORLD),
                        Delete(5),
                        Delete(6),
                        Free(OLD_SCENE, FREE_SCENE),
                    ],
                    2 => vec![
                        Delete(1),
                        Delete(2),
                        Delete(3),
                        Delete(4),
                        Free(OLD_WORLD, FREE_WORLD),
                        Delete(5),
                        Delete(6),
                        Free(OLD_SCENE, FREE_SCENE),
                    ],
                    3 => vec![
                        Delete(1),
                        Delete(21),
                        Free(OLD_WORLD, FREE_WORLD),
                        Delete(5),
                        Delete(6),
                        Free(OLD_SCENE, FREE_SCENE),
                    ],
                    4 => vec![
                        Delete(1),
                        Delete(10),
                        Free(OTHER_WORLD, FREE_WORLD),
                        Delete(5),
                        Delete(6),
                        Free(OLD_SCENE, FREE_SCENE),
                    ],
                    5 => vec![
                        Delete(1),
                        Delete(2),
                        Free(OLD_WORLD, FREE_WORLD),
                        Free(OLD_SCENE, FREE_SCENE),
                    ],
                    6 | 10 => vec![
                        Delete(1),
                        Delete(2),
                        Free(OLD_WORLD, FREE_WORLD),
                        Delete(5),
                        Free(OLD_SCENE, FREE_SCENE),
                    ],
                    7 => vec![
                        Delete(1),
                        Delete(2),
                        Free(OLD_WORLD, FREE_WORLD),
                        Delete(5),
                        Delete(6),
                        Delete(7),
                        Delete(8),
                        Free(OLD_SCENE, FREE_SCENE),
                    ],
                    8 => vec![
                        Delete(1),
                        Delete(2),
                        Free(OLD_WORLD, FREE_WORLD),
                        Delete(5),
                        Delete(22),
                        Free(OLD_SCENE, FREE_SCENE),
                    ],
                    9 => vec![
                        Delete(1),
                        Delete(2),
                        Free(OLD_WORLD, FREE_WORLD),
                        Delete(5),
                        Delete(14),
                        Free(OTHER_SCENE, FREE_SCENE),
                    ],
                    _ => unreachable!(),
                }
            };
            expected.extend(build_calls(4, 8, &world[..1], &scene[..2]));
            assert_eq!(ctx.calls, expected, "flag {flag:x}, change {change}");
            assert_eq!(eax, 0x10200);
            ctx.check_tables(
                [1, 2],
                [0x2000, 0x2100],
                0xf1ff0001,
                &[0x10000],
                &[0x10100, 0x10200],
            );
            assert_eq!(ctx.heap.mapped(OLD_WORLD), flag == 0 || change == 4);
            assert_eq!(ctx.heap.mapped(OLD_SCENE), flag == 0 || change == 9);
            assert_eq!(ctx.heap.mapped(OTHER_WORLD), change != 4);
            assert_eq!(ctx.heap.mapped(OTHER_SCENE), change != 9);
        }
    }
    for count in [0, 0xffffffff, 0x80000000] {
        let mut ctx = Fixture::new(0xaaabcdab, count, count);
        let eax = ctx.configure(0, 0, &world, &scene);
        assert_eq!(
            ctx.calls,
            [
                Free(OLD_WORLD, FREE_WORLD),
                Free(OLD_SCENE, FREE_SCENE),
                Alloc(0, ALLOC_WORLD),
                Alloc(0, ALLOC_SCENE)
            ]
        );
        assert_eq!(eax, 0x2100);
        ctx.check_tables([0, 0], [0x2000, 0x2100], 0xaaabcd01, &[], &[]);
    }
}

#[test]
fn configure_keeps_null_factory_results_native_vectors() {
    let (world, scene) = parameters();
    // FAIL: missing layers at native allocation numbers 2,3,4,5,7,17,19,21,23,28,31.
    for failed in [0, 1, 2, 3, 4, 9, 10, 11, 12, 15, 17] {
        let mut ctx = Fixture::new(0x6a55cc00, 0, 0);
        ctx.failed_layer = Some(failed);
        let eax = ctx.configure(4, 14, &world, &scene);
        let mut ids = layer_ids(0, 18);
        ids[failed as usize] = 0;
        assert_eq!(ctx.calls, build_calls(16, 56, &world, &scene));
        assert_eq!(eax, ids[17]);
        ctx.check_tables([4, 14], [0x2000, 0x2100], 0x6a55cc01, &ids[..4], &ids[4..]);
    }
}

#[test]
fn configure_null_table_faults_after_factory_call() {
    let (world, scene) = parameters();
    for failed_rva in [ALLOC_WORLD, ALLOC_SCENE] {
        let mut ctx = Fixture::new(0x6a55cc00, 0, 0);
        ctx.failed_alloc_rva = Some(failed_rva);
        let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ctx.configure(1, 1, &world, &scene)
        }))
        .unwrap_err();
        let error = error.downcast_ref::<String>().unwrap();
        if failed_rva == ALLOC_WORLD {
            assert!(error.contains("0x1e9f3"));
            assert_eq!(ctx.calls, [Alloc(4, ALLOC_WORLD), Create(world[0])]);
            assert_eq!(ctx.heap.word(OWNER + 0x14, 0), 0);
        } else {
            assert!(error.contains("0x1ea2d"));
            assert_eq!(ctx.calls, build_calls(4, 4, &world[..1], &scene[..1]));
            assert_eq!(ctx.heap.word(OWNER + 0x1c, 0), 0);
        }
        assert_eq!(ctx.heap.word(OWNER + 0x20, 0), 0x6a55cc00);
    }
}

#[test]
fn configure_null_layer_faults_before_deletion_callback() {
    // s7j5-leaves.txt N 1: a missing layer faults at the vtable read.
    for (world, scene, rva) in [(0, 1, "0x1e9a6"), (1, 0, "0x1e97e")] {
        let mut ctx = Fixture::new(1, world, scene);
        ctx.heap.set_word(OLD_WORLD, 0, 0);
        ctx.heap.set_word(OLD_SCENE, 0, 0);
        let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ctx.configure(0, 0, &[], &[])
        }))
        .unwrap_err();
        assert!(error.downcast_ref::<String>().unwrap().contains(rva));
        if world == 0 {
            assert_eq!(ctx.calls, [Free(OLD_WORLD, FREE_WORLD)]);
            assert!(!ctx.heap.mapped(OLD_WORLD));
        } else {
            assert!(ctx.calls.is_empty());
            assert!(ctx.heap.mapped(OLD_WORLD));
        }
        assert!(ctx.heap.mapped(OLD_SCENE));
        assert_eq!(ctx.heap.word(OWNER + 0x20, 0), 1);
    }
}
