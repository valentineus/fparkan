use super::{query_matrix, refresh_matrix_551c0, Camera};
use crate::{ngi32::fast::matrix_product_1c540, X87Stack};

const CAMERA: u32 = 0x100;
const PARENT: u32 = 0x300;
const REPLACEMENT: u32 = 0x340;
const PARENT_MATRIX: u32 = 0x400;
const REPLACEMENT_MATRIX: u32 = 0x440;

const LOCAL: [u32; 16] = [
    0x00000000, 0xbf7fff9b, 0x00000000, 0xb065f340, 0x3f714dc8, 0x00000000, 0xbeaac770, 0x3e40d100,
    0x3eaac7b3, 0x00000000, 0x3f714d69, 0x3f4c7e10, 0, 0, 0, 0x3f800000,
];
const PARENT_WORDS: [u32; 16] = [
    0x3f400000, 0x3e800000, 0xbe000000, 0x41200000, 0xbf000000, 0x3f800000, 0x3f100000, 0x41a00000,
    0x3e800000, 0xbe400000, 0x3f000000, 0x41f00000, 0, 0, 0, 0x3f800000,
];
const REPLACEMENT_WORDS: [u32; 16] = [
    0x40000000, 0, 0, 0x40400000, 0, 0x3f000000, 0, 0x40800000, 0, 0, 0x3f800000, 0x40a00000, 0, 0,
    0, 0x3f800000,
];

struct Context {
    memory: [u8; 0x480],
    stack: X87Stack,
    mxcsr: u32,
    events: Vec<u32>,
    replacement: Option<u32>,
    alias: bool,
    child: Option<u32>,
    product: Option<[u32; 3]>,
}

fn store(memory: &mut [u8], address: u32, words: &[u32]) {
    for (i, word) in words.iter().enumerate() {
        let offset = address as usize + i * 4;
        memory[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }
}

fn query(
    context: &mut Context,
    camera: &mut Camera,
    owner: u32,
    selector: u32,
) -> Result<u32, &'static str> {
    if owner == CAMERA + 4 {
        assert_eq!(selector, 0);
        context.events.push(0x00010000);
        let address = CAMERA + query_matrix(camera, selector)?;
        context.child = Some(address);
        if let Some(parent) = context.replacement {
            camera[0x0c / 4] = parent;
        }
        return Ok(address);
    }
    assert_eq!(selector, 2);
    let (id, address) = match owner {
        PARENT => (2, PARENT_MATRIX),
        REPLACEMENT => (3, REPLACEMENT_MATRIX),
        _ => return Err("unknown test parent"),
    };
    context.events.push((id << 16) | selector);
    Ok(if context.alias {
        context.child.unwrap()
    } else {
        address
    })
}

fn product(
    context: &mut Context,
    camera: &mut Camera,
    destination: u32,
    parent: u32,
    child: u32,
) -> Result<(), &'static str> {
    context.product = Some([destination, parent, child]);
    store(&mut context.memory, CAMERA, camera);
    let eax = matrix_product_1c540(
        &mut context.memory,
        destination,
        parent,
        child,
        &mut context.mxcsr,
        &mut context.stack,
    );
    assert_eq!(eax, 0);
    for (i, word) in camera.iter_mut().enumerate() {
        let offset = CAMERA as usize + i * 4;
        *word = u32::from_le_bytes(context.memory[offset..offset + 4].try_into().unwrap());
    }
    Ok(())
}

#[test]
fn native_refresh_vectors() {
    // Terrain.dll 0x551c0 and Ngi32.dll 0x1c540. The five cases come
    // from tools/oracle/terrain_camera_refresh.cpp.
    const WORLD: [[u32; 16]; 5] = [
        [
            0x3e469bdb, 0xbf3fffb4, 0xbe4e0a6c, 0x411f27d5, 0x3f90aaf9, 0x3effff9b, 0x3e495f4c,
            0x41a519d9, 0xbc232a30, 0xbe7fff9b, 0x3f08a967, 0x41f2e9aa, 0, 0, 0, 0x3f800000,
        ],
        [
            0xa5500000, 0xa5500001, 0xa5500002, 0xa5500003, 0xa5500004, 0xa5500005, 0xa5500006,
            0xa5500007, 0xa5500008, 0xa5500009, 0xa550000a, 0xa550000b, 0xa550000c, 0xa550000d,
            0xa550000e, 0xa550000f,
        ],
        LOCAL,
        [
            0x00000000, 0xbfffff9b, 0x00000000, 0x40400000, 0x3ef14dc8, 0x00000000, 0xbe2ac770,
            0x40830344, 0x3eaac7b3, 0x00000000, 0x3f714d69, 0x40b98fc2, 0, 0, 0, 0x3f800000,
        ],
        [
            0xbf714d69, 0x00000000, 0x3eaac72d, 0xbe40d0b4, 0xbde3db52, 0xbf714d69, 0xbea0f964,
            0xbda00a18, 0x3ea0f9a4, 0xbeaac770, 0x3f6372d7, 0x3fc69f4a, 0, 0, 0, 0x3f800000,
        ],
    ];
    for case in 0..5 {
        let linked = case != 2;
        let dirty = [1, 0, 1, 0x80000000, 1][case];
        let replaced = case >= 3;
        let alias = case == 4;
        let mut camera: Camera = std::array::from_fn(|i| 0x88770000 + i as u32);
        camera[0x0c / 4] = if linked { PARENT } else { 0 };
        camera[0x10 / 4] = u32::MAX;
        camera[0x20 / 4..0x60 / 4].copy_from_slice(&LOCAL);
        camera[0x120 / 4] = dirty;
        for (i, word) in camera[0x60 / 4..0xa0 / 4].iter_mut().enumerate() {
            *word = 0xa5500000 + i as u32;
        }
        let mut expected = camera;
        expected[0x120 / 4] = 0;
        if replaced {
            expected[0x0c / 4] = REPLACEMENT;
        }
        expected[0x60 / 4..0xa0 / 4].copy_from_slice(&WORLD[case]);
        let mut context = Context {
            memory: [0; 0x480],
            stack: X87Stack::EMPTY,
            mxcsr: 0x1f80,
            events: Vec::new(),
            replacement: replaced.then_some(REPLACEMENT),
            alias,
            child: None,
            product: None,
        };
        store(&mut context.memory, PARENT_MATRIX, &PARENT_WORDS);
        store(&mut context.memory, REPLACEMENT_MATRIX, &REPLACEMENT_WORDS);
        let external_before = context.memory;
        refresh_matrix_551c0(&mut camera, CAMERA, &mut context, query, product).unwrap();
        assert_eq!(camera, expected, "case {case}");
        assert_eq!(
            &context.memory[..CAMERA as usize],
            &external_before[..CAMERA as usize],
            "case {case}, memory before camera"
        );
        let camera_end = CAMERA as usize + std::mem::size_of::<Camera>();
        assert_eq!(
            &context.memory[camera_end..],
            &external_before[camera_end..],
            "case {case}, memory after camera"
        );
        let events: &[u32] = match case {
            0 => &[0x00010000, 0x00020002],
            3 | 4 => &[0x00010000, 0x00030002],
            _ => &[],
        };
        assert_eq!(context.events, events, "case {case}");
        let expected_product = match case {
            0 => Some([CAMERA + 0x60, PARENT_MATRIX, CAMERA + 0x20]),
            3 => Some([CAMERA + 0x60, REPLACEMENT_MATRIX, CAMERA + 0x20]),
            4 => Some([CAMERA + 0x60, CAMERA + 0x20, CAMERA + 0x20]),
            _ => None,
        };
        assert_eq!(context.product, expected_product, "case {case}");
        let sw = [0x20, 0, 0, 0x20, 0x20][case];
        let mxcsr = [0x1fa0, 0x1f80, 0x1f80, 0x1f80, 0x1fa0][case];
        assert_eq!(context.stack.status, sw, "case {case}");
        assert_eq!(context.stack.tags, X87Stack::EMPTY.tags, "case {case}");
        assert_eq!(context.mxcsr, mxcsr, "case {case}");
    }
}

#[test]
fn unsupplied_and_failed_callbacks_leave_dirty_state() {
    let mut camera: Camera = [0; 0x1a4 / 4];
    camera[0x0c / 4] = PARENT;
    camera[0x10 / 4] = u32::MAX;
    camera[0x120 / 4] = 0x80000000;
    let before = camera;
    assert_eq!(
        query_matrix(&mut camera, 2),
        Err("Terrain.dll RVA 0x551dd: parent transform")
    );
    assert_eq!(camera, before);

    let mut events = Vec::new();
    let result = refresh_matrix_551c0(
        &mut camera,
        CAMERA,
        &mut events,
        |events, camera, owner, selector| {
            events.push((owner, selector));
            camera[0x0c / 4] = 0;
            Ok(CAMERA + 0x20)
        },
        |_, _, _, _, _| panic!("product after null parent"),
    );
    assert_eq!(
        result,
        Err("Terrain.dll RVA 0x551f4: null parent transform")
    );
    assert_eq!(events, [(CAMERA + 4, 0)]);
    assert_eq!(camera[0x120 / 4], 0x80000000);
}

#[test]
fn callback_failures_and_reentry_follow_native_order() {
    for failure in 0..3 {
        let mut camera: Camera = [0; 0x1a4 / 4];
        camera[0x0c / 4] = PARENT;
        camera[0x10 / 4] = u32::MAX;
        camera[0x120 / 4] = 0x80000000;
        let mut events = Vec::new();
        let result = refresh_matrix_551c0(
            &mut camera,
            CAMERA,
            &mut events,
            |events, camera, owner, selector| {
                events.push((owner, selector));
                if selector == 0 {
                    camera[0x0c / 4] = REPLACEMENT;
                    camera[0x120 / 4] = 7;
                    if failure == 0 {
                        return Err("child failed");
                    }
                    Ok(CAMERA + 0x20)
                } else {
                    assert_eq!((owner, selector), (REPLACEMENT, 2));
                    if failure == 1 {
                        return Err("parent failed");
                    }
                    Ok(REPLACEMENT_MATRIX)
                }
            },
            |events, camera, destination, parent, child| {
                events.push((destination, parent));
                assert_eq!(child, CAMERA + 0x20);
                assert_eq!(camera[0x120 / 4], 7);
                camera[0x120 / 4] = 9;
                Err("product failed")
            },
        );
        assert_eq!(
            result,
            Err(["child failed", "parent failed", "product failed"][failure])
        );
        assert_eq!(camera[0x0c / 4], REPLACEMENT);
        assert_eq!(camera[0x120 / 4], if failure == 2 { 9 } else { 7 });
        assert_eq!(events.len(), failure + 1, "failure at callback {failure}");
    }
}

#[test]
fn indexed_clean_standalone_still_copies_local_matrix() {
    let mut camera: Camera = [0x55aa55aa; 0x1a4 / 4];
    camera[0x0c / 4] = 0;
    camera[0x10 / 4] = 17;
    camera[0x120 / 4] = 0;
    let mut expected = camera;
    expected.copy_within(0x20 / 4..0x60 / 4, 0x60 / 4);
    refresh_matrix_551c0(
        &mut camera,
        CAMERA,
        &mut (),
        |_, _, _, _| panic!("unexpected query"),
        |_, _, _, _, _| panic!("unexpected product"),
    )
    .unwrap();
    assert_eq!(camera, expected);
}
