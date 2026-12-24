use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

const COMPONENT: u32 = 0x5ffef0a4;
const REPORT_ARGS: [u32; 3] = [0x6a3fc, 0x6dc98, 0x6dcac];
const KINDS: [u32; 5] = [0, 1, 2, 0x80000001, 0xffffffff];
const TEXTURES: [u32; 5] = [0, 1, 0x5ffd0024, 0x80000000, 0xffffffff];

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// s7m13-leaves.cpp/.log. Each of the five kinds in the 25 T rows per
// ready word has the same returns for the five textures. The P rows for
// that ready word have the same report count and either the recorded AL
// or, when unready, the full EAX of the ready=0 capture.
const READY: [(u32, usize, Option<u32>, [u32; 5]); 6] = [
    (0, 1, None, [0, 1, 0x5ffd0024, 0x80000000, 0xffffffff]),
    (1, 0, Some(1), [0x8d662201; 5]),
    (0x100, 1, None, [0, 1, 0x5ffd0024, 0x80000000, 0xffffffff]),
    (
        0x80000000,
        1,
        None,
        [0, 1, 0x5ffd0024, 0x80000000, 0xffffffff],
    ),
    (0xffff8080, 0, Some(0x80), [0x8d662280; 5]),
    (0xffffffff, 0, Some(0xff), [0x8d6622ff; 5]),
];

fn initial(ready: u32) -> (Camera, BufferingCamera) {
    let mut owner = std::array::from_fn(|i| 0x77880000 + i as u32);
    owner[0] = 0x100665b4;
    owner[0x19c / 4] = COMPONENT;
    let mut component = std::array::from_fn(|i| 0x88990000 + i as u32);
    component[0] = 0x10066344;
    component[0x288 / 4] = ready;
    (owner, component)
}

fn input_stack(depth: usize) -> X87Stack {
    assert!(depth <= 8);
    let mut stack = X87Stack::EMPTY;
    let top = (8 - depth) & 7;
    let flags = if depth == 0 { 0 } else { 0x4320 };
    stack.status = flags | (top as u16) << 11;
    for j in 0..depth {
        stack.tags &= !(3 << ((top + j) * 2));
        stack.st[j][7] = 0x80;
        stack.st[j][8] = 0x31 + j as u8;
        stack.st[j][9] = 0x40;
    }
    stack
}

fn source(near: u32, fov: u32) -> [u32; 8] {
    [
        0x12456789, 0xbcad4423, 0x80000000, near, 0x461c4000, fov, 0x887722a4, 0x7fdeddee,
    ]
}

fn real(text: &str) -> crate::Real {
    assert_eq!(text.len(), 20);
    std::array::from_fn(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
}

#[test]
fn set_target_matches_150_original_vectors() {
    let mut tested = 0;
    for (ready, count, _, returns) in READY {
        for kind in KINDS {
            for (texture, eax) in TEXTURES.into_iter().zip(returns) {
                let (_, mut component) = initial(ready);
                let mut expected = component;
                expected[0x224 / 4] = kind;
                expected[0x22c / 4] = texture;
                let mut reports = Vec::new();
                let result = set_target_4d6f0(
                    &mut component,
                    0x8d662200,
                    kind,
                    texture,
                    &mut reports,
                    &mut |ctx, method, args| ctx.push((method, args)),
                );
                assert_eq!(result, eax, "{ready:08x}/{kind:08x}/{texture:08x}");
                assert_eq!(component, expected);
                assert_eq!(reports, vec![(0x4d6f0, REPORT_ARGS); count]);
                tested += 1;
            }
        }
    }
    assert_eq!(tested, 150);
}

#[test]
fn camera_projection_matches_480_original_vectors() {
    let mut tested = 0;
    for line in PROJECTION.lines().filter(|line| !line.is_empty()) {
        let row: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(row.len(), 9);
        let word = |i: usize| u32::from_str_radix(row[i], 16).unwrap();
        let depth = word(0) as usize;
        let near = word(1);
        let fov = word(2);
        let initial_stack = input_stack(depth);
        let mut expected_stack = initial_stack;
        expected_stack.status = word(5) as u16;
        expected_stack.tags = word(6) as u16;
        expected_stack.st[6] = real(row[7]);
        expected_stack.st[7] = real(row[8]);
        for (ready, count, al, _) in READY {
            let (mut owner, mut component) = initial(ready);
            let src = source(near, fov);
            let mut expected_owner = owner;
            expected_owner[0x13c / 4..0x15c / 4].copy_from_slice(&src);
            expected_owner[0x15c / 4] = word(3);
            let mut expected_component = component;
            expected_component[0x234 / 4] = fov;
            let mut stack = initial_stack;
            let mut reports = Vec::new();
            let result = camera_set_projection_4f5a0(
                &mut owner,
                COMPONENT,
                &mut component,
                &src,
                &mut stack,
                &mut reports,
                &mut |ctx, method, args| ctx.push((method, args)),
            );
            let expected_eax = al.map_or(word(4), |al| 0x5ffef000 | al);
            assert_eq!(result, expected_eax, "{ready:08x} {line}");
            assert_eq!(owner, expected_owner, "{ready:08x} {line} owner");
            assert_eq!(
                component, expected_component,
                "{ready:08x} {line} component"
            );
            assert_eq!(
                reports,
                vec![(0x4d7b0, REPORT_ARGS); count],
                "{ready:08x} {line}"
            );
            assert_eq!(stack, expected_stack, "{ready:08x} {line} x87");
            tested += 1;
        }
    }
    assert_eq!(tested, 480);
}

#[test]
fn camera_target_and_projection_report_before_component_writes() {
    let (mut owner, mut component) = initial(0);
    let before_component = component;
    let mut reports = Vec::new();
    let error = catch_unwind(AssertUnwindSafe(|| {
        set_target_4d6f0(
            &mut component,
            0x8d662200,
            2,
            0x5ffd0024,
            &mut reports,
            &mut |ctx, method, args| {
                ctx.push((method, args));
                panic!("report interrupted");
            },
        );
    }))
    .unwrap_err();
    assert_eq!(error.downcast_ref::<&str>(), Some(&"report interrupted"));
    assert_eq!(component, before_component);
    assert_eq!(reports, [(0x4d6f0, REPORT_ARGS)]);

    reports.clear();
    let src = source(0x3e4ccccd, 0x3fd9999a);
    let mut expected_owner = owner;
    expected_owner[0x13c / 4..0x15c / 4].copy_from_slice(&src);
    expected_owner[0x15c / 4] = 0x3e9b27ce;
    let mut stack = input_stack(0);
    let mut expected_stack = stack;
    expected_stack.status = 0x0020;
    expected_stack.st[6] = real("da545b8e7ea7f4a8fe3f");
    expected_stack.st[7] = real("0000000000ce279bfd3f");
    let error = catch_unwind(AssertUnwindSafe(|| {
        camera_set_projection_4f5a0(
            &mut owner,
            COMPONENT,
            &mut component,
            &src,
            &mut stack,
            &mut reports,
            &mut |ctx, method, args| {
                ctx.push((method, args));
                panic!("report interrupted");
            },
        );
    }))
    .unwrap_err();
    assert_eq!(error.downcast_ref::<&str>(), Some(&"report interrupted"));
    assert_eq!(component, before_component);
    assert_eq!(owner, expected_owner);
    assert_eq!(stack, expected_stack);
    assert_eq!(reports, [(0x4d7b0, REPORT_ARGS)]);
}

// The 80 P rows for ready=0, with the identical first six ST slots
// reconstructed from prep11. Fields are depth, near, fov, result,
// unready EAX, SW, TW, and the captured ST(6) and ST(7).
const PROJECTION: &str = r#"0 3e4ccccd 3fd9999a 3e9b27ce 3fd9999a 0020 ffff da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
0 3e4ccccd 3fa66666 3e80a132 3fa66666 0020 ffff 4f355f9d1526cccbfe3f 000000000032a180fd3f
0 3f800000 00000000 3f800000 00000000 0000 ffff 0000000000000080ff3f 0000000000000080ff3f
0 80000000 80000000 80000000 80000000 0000 ffff 0000000000000080ff3f 00000000000000000080
0 00000001 00000001 00000001 00000001 0022 ffff 0000000000000080ff3f 00000000000000806a3f
0 7f7fffff 40490fdb ff800000 40490fdb 0228 ffff 2cef7f967b2ebdbbe6bf 00000000004a8aae97c0
0 80000001 40490fda 80ca1bda 40490fda 0022 ffff a6d4bf34c26821a2e73f 0000000000da1bca81bf
0 bf800000 40490fdb 4bae8a4a 40490fdb 0020 ffff 2cef7f967b2ebdbbe6bf 00000000004a8aae1740
0 3e4ccccd 5f800000 1ecccccd 5f800000 0400 ffff 00000000000000803e40 0000000000cdccccbd3f
0 3e4ccccd df800000 9ecccccd df800000 0400 ffff 00000000000000803ec0 0000000000cdccccbdbf
0 3f800000 7f800000 ffc00000 7f800000 0001 ffff 00000000000000c0ffff 00000000000000c0ffff
0 7f800001 3f800000 7fc00001 3f800000 0021 ffff ee7ceadb3240a9e0fe3f 00000000000100c0ff7f
0 7fc41111 7fa33333 7fe33333 7fa33333 0001 ffff 00000000003333e3ff7f 00000000003333e3ff7f
0 ff800000 7f7fffff ff800000 7f7fffff 0400 ffff 0000000000ffffff7d40 0000000000000080ffff
0 4d21ccad 7f7fffff 0da1ccae 7f7fffff 0420 ffff 0000000000ffffff7d40 0000000000aecca19b3f
0 41000000 bf800000 4111daf0 bf800000 0020 ffff ee7ceadb3240a9e0fe3f 0000000000f0da910240
1 3e4ccccd 3fd9999a 3e9b27ce 3fd9999a 7920 3fff da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
1 3e4ccccd 3fa66666 3e80a132 3fa66666 7920 3fff 4f355f9d1526cccbfe3f 000000000032a180fd3f
1 3f800000 00000000 3f800000 00000000 7920 3fff 0000000000000080ff3f 0000000000000080ff3f
1 80000000 80000000 80000000 80000000 7920 3fff 0000000000000080ff3f 00000000000000000080
1 00000001 00000001 00000001 00000001 7922 3fff 0000000000000080ff3f 00000000000000806a3f
1 7f7fffff 40490fdb ff800000 40490fdb 7b28 3fff 2cef7f967b2ebdbbe6bf 00000000004a8aae97c0
1 80000001 40490fda 80ca1bda 40490fda 7922 3fff a6d4bf34c26821a2e73f 0000000000da1bca81bf
1 bf800000 40490fdb 4bae8a4a 40490fdb 7920 3fff 2cef7f967b2ebdbbe6bf 00000000004a8aae1740
1 3e4ccccd 5f800000 1ecccccd 5f800000 7d20 3fff 00000000000000803e40 0000000000cdccccbd3f
1 3e4ccccd df800000 9ecccccd df800000 7d20 3fff 00000000000000803ec0 0000000000cdccccbdbf
1 3f800000 7f800000 ffc00000 7f800000 7921 3fff 00000000000000c0ffff 00000000000000c0ffff
1 7f800001 3f800000 7fc00001 3f800000 7921 3fff ee7ceadb3240a9e0fe3f 00000000000100c0ff7f
1 7fc41111 7fa33333 7fe33333 7fa33333 7921 3fff 00000000003333e3ff7f 00000000003333e3ff7f
1 ff800000 7f7fffff ff800000 7f7fffff 7d20 3fff 0000000000ffffff7d40 0000000000000080ffff
1 4d21ccad 7f7fffff 0da1ccae 7f7fffff 7d20 3fff 0000000000ffffff7d40 0000000000aecca19b3f
1 41000000 bf800000 4111daf0 bf800000 7920 3fff ee7ceadb3240a9e0fe3f 0000000000f0da910240
6 3e4ccccd 3fd9999a 3e9b27ce 3fd9999a 5120 000f da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
6 3e4ccccd 3fa66666 3e80a132 3fa66666 5120 000f 4f355f9d1526cccbfe3f 000000000032a180fd3f
6 3f800000 00000000 3f800000 00000000 5120 000f 0000000000000080ff3f 0000000000000080ff3f
6 80000000 80000000 80000000 80000000 5120 000f 0000000000000080ff3f 00000000000000000080
6 00000001 00000001 00000001 00000001 5122 000f 0000000000000080ff3f 00000000000000806a3f
6 7f7fffff 40490fdb ff800000 40490fdb 5328 000f 2cef7f967b2ebdbbe6bf 00000000004a8aae97c0
6 80000001 40490fda 80ca1bda 40490fda 5122 000f a6d4bf34c26821a2e73f 0000000000da1bca81bf
6 bf800000 40490fdb 4bae8a4a 40490fdb 5120 000f 2cef7f967b2ebdbbe6bf 00000000004a8aae1740
6 3e4ccccd 5f800000 1ecccccd 5f800000 5520 000f 00000000000000803e40 0000000000cdccccbd3f
6 3e4ccccd df800000 9ecccccd df800000 5520 000f 00000000000000803ec0 0000000000cdccccbdbf
6 3f800000 7f800000 ffc00000 7f800000 5121 000f 00000000000000c0ffff 00000000000000c0ffff
6 7f800001 3f800000 7fc00001 3f800000 5121 000f ee7ceadb3240a9e0fe3f 00000000000100c0ff7f
6 7fc41111 7fa33333 7fe33333 7fa33333 5121 000f 00000000003333e3ff7f 00000000003333e3ff7f
6 ff800000 7f7fffff ff800000 7f7fffff 5520 000f 0000000000ffffff7d40 0000000000000080ffff
6 4d21ccad 7f7fffff 0da1ccae 7f7fffff 5520 000f 0000000000ffffff7d40 0000000000aecca19b3f
6 41000000 bf800000 4111daf0 bf800000 5120 000f ee7ceadb3240a9e0fe3f 0000000000f0da910240
7 3e4ccccd 3fd9999a ffc00000 3fd9999a 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 3e4ccccd 3fa66666 ffc00000 3fa66666 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 3f800000 00000000 ffc00000 00000000 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 80000000 80000000 ffc00000 80000000 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 00000001 00000001 ffc00000 00000001 4963 c003 00000000000000c0ffff 00000000000000c0ffff
7 7f7fffff 40490fdb ffc00000 40490fdb 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 80000001 40490fda ffc00000 40490fda 4963 c003 00000000000000c0ffff 00000000000000c0ffff
7 bf800000 40490fdb ffc00000 40490fdb 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 3e4ccccd 5f800000 ffc00000 5f800000 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 3e4ccccd df800000 ffc00000 df800000 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 3f800000 7f800000 ffc00000 7f800000 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 7f800001 3f800000 7fc00001 3f800000 4961 c003 00000000000000c0ffff 00000000000100c0ff7f
7 7fc41111 7fa33333 7fc41111 7fa33333 4961 c003 00000000000000c0ffff 00000000001111c4ff7f
7 ff800000 7f7fffff ffc00000 7f7fffff 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 4d21ccad 7f7fffff ffc00000 7f7fffff 4961 c003 00000000000000c0ffff 00000000000000c0ffff
7 41000000 bf800000 ffc00000 bf800000 4961 c003 00000000000000c0ffff 00000000000000c0ffff
8 3e4ccccd 3fd9999a ffc00000 3fd9999a 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 3e4ccccd 3fa66666 ffc00000 3fa66666 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 3f800000 00000000 ffc00000 00000000 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 80000000 80000000 ffc00000 80000000 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 00000001 00000001 ffc00000 00000001 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 7f7fffff 40490fdb ffc00000 40490fdb 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 80000001 40490fda ffc00000 40490fda 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 bf800000 40490fdb ffc00000 40490fdb 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 3e4ccccd 5f800000 ffc00000 5f800000 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 3e4ccccd df800000 ffc00000 df800000 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 3f800000 7f800000 ffc00000 7f800000 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 7f800001 3f800000 ffc00000 3f800000 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 7fc41111 7fa33333 ffc00000 7fa33333 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 ff800000 7f7fffff ffc00000 7f7fffff 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 4d21ccad 7f7fffff ffc00000 7f7fffff 4161 f000 00000000000000c0ffff 00000000000000c0ffff
8 41000000 bf800000 ffc00000 bf800000 4161 f000 00000000000000c0ffff 00000000000000c0ffff
"#;
