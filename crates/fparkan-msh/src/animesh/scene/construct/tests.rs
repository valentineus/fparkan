use super::*;
use crate::animesh::agent::name_rows::AgentNameRows;
use proptest::prelude::*;
use std::process::Command;

const SCENE_BYTES: usize = 0x7bc;
const FP_BYTES: usize = 88;
const REQUEST_BYTES: usize = 16 + SCENE_BYTES + FP_BYTES;
const RESPONSE_BYTES: usize = 40 + SCENE_BYTES + FP_BYTES;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn scene_from(bytes: &[u8]) -> SceneTransform {
    let matrix = |at| std::array::from_fn(|i| word(bytes, at + i * 4));
    SceneTransform {
        parent: (word(bytes, 8) != 0).then(|| word(bytes, 8)),
        joint: word(bytes, 0xc) as i32,
        provider: (word(bytes, 0x12c) != 0).then(|| word(bytes, 0x12c)),
        local: matrix(0x6f8),
        relative: matrix(0x738),
        world: matrix(0x778),
        local_ready: bytes[0x7b8],
        relative_ready: bytes[0x7b9],
        world_ready: bytes[0x7ba],
    }
}

fn put_scene(bytes: &mut [u8], scene: &SceneTransform) {
    put(bytes, 8, scene.parent.unwrap_or(0));
    put(bytes, 0xc, scene.joint as u32);
    put(bytes, 0x12c, scene.provider.unwrap_or(0));
    for (at, matrix) in [
        (0x6f8, &scene.local),
        (0x738, &scene.relative),
        (0x778, &scene.world),
    ] {
        for (i, value) in matrix.iter().enumerate() {
            put(bytes, at + i * 4, *value);
        }
    }
    bytes[0x7b8..0x7bb].copy_from_slice(&[
        scene.local_ready,
        scene.relative_ready,
        scene.world_ready,
    ]);
}

fn get_fp(bytes: &[u8]) -> X87Stack {
    let mut result = X87Stack::EMPTY;
    result.status = word(bytes, 0) as u16;
    result.tags = word(bytes, 4) as u16;
    for (register, value) in result.st.iter_mut().zip(bytes[8..88].chunks_exact(10)) {
        register.copy_from_slice(value);
    }
    result
}

fn put_fp(bytes: &mut [u8], stack: &X87Stack) {
    put(bytes, 0, u32::from(stack.status));
    put(bytes, 4, u32::from(stack.tags));
    for (dest, value) in bytes[8..88].chunks_exact_mut(10).zip(stack.st) {
        dest.copy_from_slice(&value);
    }
}

fn request(
    derived: bool,
    allocate: bool,
    depth: usize,
    seed: u32,
    owner: u32,
    argument: u32,
) -> Vec<u8> {
    let mut packet = vec![0; REQUEST_BYTES + RESPONSE_BYTES];
    for (at, value) in [
        (0, u32::from(derived)),
        (4, u32::from(allocate)),
        (8, owner),
        (12, argument),
    ] {
        put(&mut packet, at, value);
    }
    let raw = &mut packet[16..16 + SCENE_BYTES];
    for (index, byte) in raw.iter_mut().enumerate() {
        *byte = (seed.wrapping_add((index as u32).wrapping_mul(73)) ^ (index as u32 >> 3)) as u8;
    }
    put(raw, 8, if seed & 1 != 0 { seed } else { 0 });
    put(raw, 0x12c, if seed & 2 != 0 { seed } else { 0 });
    let mut stack = X87Stack::EMPTY;
    let values = [
        0x3f80_0000,
        0xbf80_0000,
        1,
        0x7fc1_2345,
        0x8000_0000,
        0x7f80_0000,
        0x0080_0000,
        0x4049_0fdb,
    ];
    for value in values.into_iter().take(depth) {
        stack.fld_m32(value);
    }
    if seed & 4 != 0 {
        stack.status |= 0x003f;
    }
    put_fp(&mut packet[16 + SCENE_BYTES..REQUEST_BYTES], &stack);
    packet
}

// Both constructors operate on the same native image. The derived constructor's
// transform is still projected onto SceneTransform until its full body is ported.
fn run(packet: &mut [u8]) -> u32 {
    let derived = word(packet, 0) != 0;
    let allocate = word(packet, 4) != 0;
    let owner = word(packet, 8);
    let argument = word(packet, 12);
    let raw = &packet[16..16 + SCENE_BYTES];
    let mut image = AgentLoadImage {
        words: std::array::from_fn(|i| word(raw, i * 4)),
        names: AgentNameRows {
            storage: None,
            length: 0,
            capacity: 0,
        },
    };
    let initial = get_fp(&packet[16 + SCENE_BYTES..REQUEST_BYTES]);
    let mut stack = initial;
    let mut allocations = Vec::new();
    let result = initialize_scene_image_173d0(
        &mut image,
        &mut stack,
        0x6000_0000,
        0x1000_0000,
        owner,
        argument,
        |scene, _, size| {
            allocations.push((size, scene.words[..7].try_into().unwrap()));
            Ok::<_, ()>(if allocate { 0x6100_0000 } else { 0 })
        },
    )
    .unwrap();
    assert_eq!(result, 0x6000_0000);
    assert_eq!(allocations.len(), 1);
    let (allocation_size, before_allocation): (u32, [u32; 7]) = allocations[0];
    let mut expected = Vec::with_capacity(SCENE_BYTES);
    for value in image.words {
        expected.extend_from_slice(&value.to_le_bytes());
    }
    if derived {
        put(&mut expected, 0, 0x1002_01d4);
        let mut scene = scene_from(raw);
        let mut projected_stack = initial;
        let mut projected_allocations = Vec::new();
        initialize_scene_transform_1000(&mut scene, &mut projected_stack, |size| {
            projected_allocations.push(size)
        });
        assert_eq!(projected_allocations, [allocation_size]);
        assert_eq!(projected_stack, stack);
        for (at, value) in [
            (0x130, 0x1002_01cc),
            (0x134, 0x1002_01c0),
            (0x198, 0x6000_0000),
            (0x1ec, 0x6000_0130),
            (0x228, 0x6000_0134),
            (0x6d8, 0),
            (0x6dc, argument),
            (0x6e0, 0x1002_0230),
            (0x6e4, 0),
            (0x6e8, 0),
            (0x6ec, 0),
            (0x6f4, 0),
        ] {
            put(&mut expected, at, value);
        }
        expected[0x138..0x198].fill(0);
        expected[0x198..0x498].fill(0);
        for (at, value) in [
            (0x198, 0x6000_0000),
            (0x1b0, 0x6000_0000),
            (0x1ec, 0x6000_0130),
            (0x228, 0x6000_0134),
        ] {
            put(&mut expected, at, value);
        }
        expected[0x6f0] = 0;
        for base in [0x6f8, 0x738, 0x778] {
            for row in 0..4 {
                for column in 0..4 {
                    put(
                        &mut expected,
                        base + (row * 4 + column) * 4,
                        if row == column { 0x3f80_0000 } else { 0 },
                    );
                }
            }
        }
        expected[0x7b8..0x7bb].fill(1);
        put_scene(&mut expected, &scene);
    }

    let reply = &mut packet[REQUEST_BYTES..];
    put(reply, 0, u32::from(result == 0x6000_0000));
    put(reply, 4, allocations.len() as u32);
    put(reply, 8, allocation_size);
    for (i, value) in before_allocation.into_iter().enumerate() {
        put(reply, 12 + i * 4, value);
    }
    reply[40..40 + SCENE_BYTES].copy_from_slice(&expected);
    put_fp(&mut reply[40 + SCENE_BYTES..], &stack);
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut command = Command::new(
        std::env::var_os("FPARKAN_ANIMESH_CONSTRUCT_ORACLE").expect("x86 constructor oracle"),
    );
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    command.arg(std::path::Path::new(&root).join("AniMesh.dll"));
    crate::oracle::standalone_results(command, REQUEST_BYTES, RESPONSE_BYTES, inputs)
}

#[test]
fn scene_constructor_preserves_projection_and_allocator_order() {
    for derived in [false, true] {
        for allocate in [false, true] {
            for depth in 0..=8 {
                for seed in [0, 1, 2, 3, 4, u32::MAX] {
                    let mut packet = request(derived, allocate, depth, seed, !seed, seed);
                    assert_eq!(run(&mut packet), 0);
                    let reply = &packet[REQUEST_BYTES..];
                    assert_eq!([word(reply, 0), word(reply, 4), word(reply, 8)], [1, 1, 40]);
                    assert_eq!(word(reply, 12), 0x1002_0d84);
                    let result = scene_from(&reply[40..40 + SCENE_BYTES]);
                    assert_eq!(result.parent, None);
                    assert_eq!(result.joint, -1);
                    if derived {
                        assert_eq!(
                            [
                                result.local_ready,
                                result.relative_ready,
                                result.world_ready
                            ],
                            [1; 3]
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn scene_image_allocation_observes_and_can_change_the_owner_and_x87() {
    let mut image = AgentLoadImage {
        words: [0xdead_beef; SCENE_BYTES / 4],
        names: AgentNameRows {
            storage: None,
            length: 0,
            capacity: 0,
        },
    };
    let mut stack = X87Stack::EMPTY;
    let mut expected_stack = stack;
    expected_stack.fld_m32(0x4049_0fdb);
    scene_matrices_173d0(&mut expected_stack, |_, _| {});
    let result = initialize_scene_image_173d0(
        &mut image,
        &mut stack,
        0x6000_0000,
        0x1000_0000,
        0x1234_5678,
        0,
        |scene, fp, size| {
            assert_eq!(size, 0x28);
            assert_eq!(scene.words[0], 0x1002_0d84);
            assert_eq!(scene.words[1], 0xdead_beef);
            scene.words[1] = 7;
            scene.words[0x24c / 4] = 9;
            fp.fld_m32(0x4049_0fdb);
            Ok::<_, ()>(0)
        },
    );
    assert_eq!(result, Ok(0x6000_0000));
    assert_eq!(image.words[1], 0x1234_5678);
    assert_eq!(image.words[0x10 / 4], 0);
    assert_eq!(image.words[0x24c / 4], 9);
    assert_eq!(stack, expected_stack);
}

#[test]
#[ignore = "requires the SHA-checked GOG AniMesh.dll and x86 constructor oracle"]
fn scene_constructor_matches_animesh_173d0_and_1000() {
    crate::property::compare(
        "AniMesh.dll RVA 0x173d0 + 0x1000",
        crate::property::seed(0x173d0),
        256,
        (
            any::<bool>(),
            any::<bool>(),
            0usize..=8,
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
        ),
        |(derived, allocate, depth, seed, owner, argument)| {
            request(derived, allocate, depth, seed, owner, argument)
        },
        native,
        run,
    );
}
