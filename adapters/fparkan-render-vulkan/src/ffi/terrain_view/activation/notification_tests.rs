use super::{check_pair, CameraPair};
use fparkan_x87::ngi32::{
    construct::FormatTable,
    create::RENDERER_VTABLE,
    driver::Heap,
    render::{get_info_7fb0, Globals, Renderer},
};
use fparkan_x87::X87Stack;
use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};

const OWNER: u32 = 0x320010a0;
const CHILD: u32 = 0x320020a4;
const LISTENER: u32 = 0x32003000;
const RENDERER: u32 = 0x32004000;
const DRIVER: u32 = 0x32008000;
const DRIVER_ID: u32 = 0x32009000;
const PRIMITIVE: u32 = 0x45318213;
const INPUT_EAX: u32 = 0x178beade;
const KINDS: [u32; 6] = [0, 1, 2, 0x80, 0x80000000, 0xffffffff];

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// World3D.dll SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
// s7m13-notify.cpp/.log, Terrain.dll 0x4fb60.
fn native_pair(arg: u32, kind: u32, mask: u32) -> CameraPair {
    let mut owner = std::array::from_fn(|i| 0x77880000 + i as u32);
    owner[0] = 0x100665b4;
    owner[1] = 0x10066558;
    owner[0x134 / 4] = 0x10066550;
    owner[0x138 / 4] = 0;
    owner[0x184 / 4] = RENDERER;
    owner[0x194 / 4] = if mask & 1 != 0 { LISTENER } else { 0 };
    owner[0x198 / 4] = CHILD + 8;
    owner[0x19c / 4] = if mask & 2 != 0 { CHILD } else { 0 };
    owner[0x1a0 / 4] = kind;
    let mut component = std::array::from_fn(|i| 0x88990000 + i as u32);
    component[..4].copy_from_slice(&[0x10066344, 0x10066334, 0x1006632c, OWNER]);
    component[0x288 / 4] = if arg == 0 { 0xaafe0100 } else { 0xaafe0101 };
    CameraPair {
        owner,
        component,
        wrapper: [0x12345678, OWNER, OWNER + 4],
        owner_address: OWNER,
        component_address: CHILD,
        matrix_present: mask & 1 != 0,
    }
}

// Each of the 1056 N rows uses one of these four stack depths. The
// captured post-0x4fb60 SW/TW depend only on depth and whether arg is zero.
// (depth, incoming SW, SW after 7fb0, outgoing SW for nonzero arg, TW).
const STACKS: [(usize, u16, u16, u16, u16); 4] = [
    (0, 0x0000, 0x4000, 0x4020, 0xffff),
    (1, 0x7b20, 0x7820, 0x7820, 0x3fff),
    (3, 0x6b20, 0x6820, 0x6820, 0x03ff),
    (5, 0x5b20, 0x5820, 0x5820, 0x003f),
];

fn native_stack(depth: usize, sw: u16, tw: u16) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    stack.status = sw;
    stack.tags = tw;
    for j in 0..depth {
        stack.st[j][7] = 0x80;
        stack.st[j][8] = 0x31 + j as u8;
        stack.st[j][9] = 0x40;
    }
    stack
}

fn scratch(poison: u32) -> [u32; 4] {
    std::array::from_fn(|i| {
        if poison == 0 {
            0
        } else {
            0xeee41000 + 0x10000 * i as u32 + poison
        }
    })
}

// Execute Ngi32.dll 0x7fb0 against the same synthetic renderer and zero
// guard bands as s7m13-notify.cpp; the captured startup driver has
// different capability words, so it is not used in this fixture.
fn native_info(width: u32, height: u32, stack: &mut X87Stack) -> [u32; 4] {
    let mut renderer: Renderer = [0; 0x8cc / 4];
    renderer[0] = RENDERER_VTABLE;
    renderer[1] = 0x33;
    renderer[0x28 / 4] = width;
    renderer[0x2c / 4] = height;
    renderer[0x60 / 4] = 32;
    let mut heap = Heap::default();
    let mut driver = vec![0; 0x51c / 4];
    driver[0x49c / 4] = 0x4000;
    driver[0x14 / 4] = DRIVER_ID;
    heap.blocks.insert(DRIVER, driver);
    heap.blocks.insert(DRIVER_ID, vec![0; 4]);
    let globals = Globals {
        hresult: 0,
        driver_ptr: DRIVER,
        draw: 0,
        device: 0,
        window: 0,
    };
    let formats: FormatTable = [[0; 17]; 9];
    let [mut out_width, mut out_height, mut bpp, mut caps] = [0; 4];
    get_info_7fb0(
        &renderer,
        RENDERER,
        &globals,
        &heap,
        &formats,
        stack,
        Some(&mut out_width),
        Some(&mut out_height),
        Some(&mut bpp),
        Some(&mut caps),
    );
    assert_eq!([out_width, out_height, bpp], [width, height, 32]);
    [out_width, out_height, bpp, caps]
}

fn verify_native(
    mut actual: CameraPair,
    arg: u32,
    mask: u32,
    width: u32,
    height: u32,
    stack_params: (usize, u16, u16, u16, u16),
    scratch: [u32; 4],
) {
    let (depth, sw, sw_info, sw_final, tw) = stack_params;
    let initial = native_stack(depth, sw, tw);
    let mut stack = initial;
    let mut expected_stack = initial;
    let mut expected = actual;
    let expected_eax = if arg == 0 {
        if mask & 2 != 0 {
            expected.component[0x238 / 4] = OWNER + 4;
            expected.component[0x23c / 4] = OWNER;
            expected.component[0x288 / 4] = 0xaafe0101;
        }
        [0x178beade, 0x10031728, 1, 1][mask as usize]
    } else {
        expected.component[0x280 / 4] = actual.owner[0x1a0 / 4];
        expected.component[0x21c / 4] = RENDERER;
        expected.component[0x220 / 4] = PRIMITIVE;
        expected.component[4..8].copy_from_slice(&[0, 0, width, height]);
        expected.component[0x234 / 4] = 0x3fd9999a;
        expected.owner[0x13c / 4..0x15c / 4].copy_from_slice(&[
            scratch[0], scratch[1], 0x80000000, 0x3e4ccccd, 0x461c4000, 0x3fd9999a, scratch[2],
            scratch[3],
        ]);
        expected.owner[0x15c / 4] = 0x3e9b27ce;
        expected.owner[0x160 / 4] = 0;
        expected.owner[0x164 / 4] = 0;
        expected.owner[0x168 / 4] = 3;
        expected.owner[0x16c / 4] = 0;
        expected.owner[0x180 / 4] = 0x3fd9999a;
        expected_stack.status = sw_final;
        expected_stack.st[6] = [0xda, 0x54, 0x5b, 0x8e, 0x7e, 0xa7, 0xf4, 0xa8, 0xfe, 0x3f];
        expected_stack.st[7] = [0, 0, 0, 0, 0, 0xce, 0x27, 0x9b, 0xfd, 0x3f];
        0x32002001
    };
    let callbacks = RefCell::new(Vec::new());
    let eax = actual.notify_4fb60(
        INPUT_EAX,
        arg,
        PRIMITIVE,
        scratch,
        &mut stack,
        |addr, event, value| {
            assert_eq!((addr, event, value), (LISTENER, 4, arg));
            callbacks.borrow_mut().push([addr, event, value]);
            fparkan_platform::ngi32::vrt_unbind(0x10031728, [value])
        },
        |renderer, stack| {
            assert_eq!(renderer, RENDERER);
            callbacks.borrow_mut().push([renderer, 0, 0]);
            assert_eq!(*stack, initial);
            let output = native_info(width, height, stack);
            let mut after_info = initial;
            after_info.status = sw_info;
            assert_eq!(*stack, after_info);
            output
        },
    );
    let mut expected_callbacks = Vec::new();
    if mask & 1 != 0 {
        expected_callbacks.push([LISTENER, 4, arg]);
    }
    if arg != 0 {
        expected_callbacks.push([RENDERER, 0, 0]);
    }
    assert_eq!(callbacks.into_inner(), expected_callbacks);
    assert_eq!(
        eax, expected_eax,
        "arg {arg:08x}, mask {mask}, depth {depth}"
    );
    check_pair(&actual, &expected);
    assert_eq!(
        stack, expected_stack,
        "arg {arg:08x}, mask {mask}, depth {depth}"
    );
}

#[test]
fn terrain_camera_notification_matches_1056_native_cases() {
    let mut count = 0;
    for params in STACKS {
        for mask in 0..4 {
            for kind in KINDS {
                verify_native(
                    native_pair(0, kind, mask),
                    0,
                    mask,
                    800,
                    600,
                    params,
                    scratch(1),
                );
                count += 1;
                if mask & 2 != 0 {
                    for arg in [1, 0x100, 0x80000000, 0x104333a4, 0xffffffff] {
                        for (poison, (width, height)) in
                            [(800, 600), (1280, 1024), (0, 0x80000000), (0xffffffff, 2)]
                                .into_iter()
                                .enumerate()
                        {
                            verify_native(
                                native_pair(arg, kind, mask),
                                arg,
                                mask,
                                width,
                                height,
                                params,
                                scratch(poison as u32),
                            );
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, 1056);
}

#[test]
fn terrain_camera_notification_preserves_24_native_tail_cases() {
    // s7m8-notify.log, all 24 D rows with the original tail sentinels.
    let offsets = [0x160, 0x164, 0x168, 0x16c, 0x180];
    let initial = [0x78790160, 0x78790164, 0x78790168, 0x7879016c, 0x78790180];
    for kind in KINDS {
        for arg in [0, 1, 0x100, 0x80000000] {
            let mut actual = native_pair(arg, kind, 2);
            for (offset, value) in offsets.into_iter().zip(initial) {
                actual.owner[offset / 4] = value;
            }
            verify_native(actual, arg, 2, 800, 600, STACKS[0], scratch(1));
        }
    }
}

#[test]
fn terrain_camera_notification_missing_child_faults_before_get_info() {
    let arg = 1;
    for mask in [0, 1] {
        let mut actual = native_pair(arg, 0, mask);
        let expected = actual;
        let mut stack = X87Stack::EMPTY;
        let mut calls = Vec::new();
        let error = catch_unwind(AssertUnwindSafe(|| {
            actual.notify_4fb60(
                INPUT_EAX,
                arg,
                PRIMITIVE,
                scratch(1),
                &mut stack,
                |addr, event, value| {
                    calls.push([addr, event, value]);
                    fparkan_platform::ngi32::vrt_unbind(0x10031728, [value])
                },
                |_, _| panic!("unexpected get_info"),
            );
        }))
        .unwrap_err();
        let message = error
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| error.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(message.contains("0x4fbae"), "{message}");
        check_pair(&actual, &expected);
        assert_eq!(stack, X87Stack::EMPTY);
        assert_eq!(calls, vec![[LISTENER, 4, arg]; mask as usize]);
    }
}

#[test]
#[ignore = "requires the original GOG Terrain camera-notification capture"]
fn terrain_camera_notify_matches_original() {
    let path = std::env::var("FPARKAN_CAMERA_NOTIFY").expect("FPARKAN_CAMERA_NOTIFY");
    let text = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for line in text.lines().filter(|line| !line.is_empty()) {
        let row: Vec<u32> = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(row.len(), 570);
        let mut actual = CameraPair {
            owner: row[18..123].try_into().unwrap(),
            component: row[123..294].try_into().unwrap(),
            wrapper: [0x12345678, row[0], row[0].wrapping_add(4)],
            owner_address: row[0],
            component_address: row[1],
            matrix_present: true,
        };
        let mut expected = actual;
        expected.owner = row[294..399].try_into().unwrap();
        expected.component = row[399..570].try_into().unwrap();
        let mut stack = X87Stack::EMPTY;
        stack.status = row[10] as u16;
        stack.tags = row[11] as u16;
        let callbacks = RefCell::new(Vec::new());
        let eax = actual.notify_4fb60(
            0,
            row[2],
            row[3],
            row[6..10].try_into().unwrap(),
            &mut stack,
            |addr, event, arg| {
                assert_eq!((addr, event, arg), (row[4], 4, row[2]));
                callbacks.borrow_mut().push([addr, event, arg]);
                fparkan_platform::ngi32::vrt_unbind(0x10031728, [arg])
            },
            |renderer, stack| {
                assert_eq!(renderer, row[5]);
                callbacks.borrow_mut().push([renderer, 0, 0]);
                stack.status = row[12] as u16;
                [row[13], row[14], 32, 0]
            },
        );
        let mut expected_callbacks = vec![[row[4], 4, row[2]]];
        if row[2] != 0 {
            expected_callbacks.push([row[5], 0, 0]);
        } else {
            assert_eq!(row[13..15], [0, 0]);
        }
        assert_eq!(
            callbacks.into_inner(),
            expected_callbacks,
            "row {count} callbacks"
        );
        assert_eq!(eax, row[15], "row {count} EAX");
        check_pair(&actual, &expected);
        assert_eq!(u32::from(stack.status), row[16], "row {count} SW");
        assert_eq!(u32::from(stack.tags), row[17], "row {count} TW");
        count += 1;
    }
    assert_eq!(count, 22);
}
