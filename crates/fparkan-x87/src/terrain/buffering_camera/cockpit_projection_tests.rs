use super::*;
use crate::terrain::camera::set_scalar_4fae0;
use std::panic::{catch_unwind, AssertUnwindSafe};

const COMPONENT: u32 = 0x5ffef0a4;
const REPORT: [u32; 3] = [0x6a3fc, 0x6dc98, 0x6dcac];

fn real(text: &str) -> crate::Real {
    assert_eq!(text.len(), 20);
    std::array::from_fn(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
}

fn check_stack(stack: &X87Stack, status: u16, st6: &str, st7: &str) {
    let mut expected = X87Stack::EMPTY;
    expected.status = status;
    expected.st[6] = real(st6);
    expected.st[7] = real(st7);
    assert_eq!(*stack, expected);
}

fn initial(ready: u32, fov: u32, descriptor: [u32; 8]) -> (Camera, BufferingCamera) {
    let mut owner = std::array::from_fn(|i| 0x77880000 + i as u32);
    let mut component = std::array::from_fn(|i| 0x88990000 + i as u32);
    owner[0] = 0x100665b4;
    owner[0x19c / 4] = COMPONENT;
    owner[0x13c / 4..0x15c / 4].copy_from_slice(&descriptor);
    component[0] = 0x10066344;
    component[0x288 / 4] = ready;
    component[0x234 / 4] = fov;
    (owner, component)
}

#[test]
fn scalar_get_set_replays_native_cockpit_coefficients() {
    // GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
    // terrain_camera_projection.cpp. The coefficient triples are from the tag-4
    // camera and the startup scene. Other words are initialized sentinels.
    const ZERO: &str = "00000000000000000000";
    let cases = [
        (
            [0x3dcccccd, 0x447a0000, 0x3fa66666],
            [0x3e4ccccd, 0x461c4000, 0x3fd9999a],
            0x3e00a132,
            "00000000006666a6ff3f",
            "00000000009a99d9ff3f",
            "4f355f9d1526cccbfe3f",
            "000000000032a180fc3f",
        ),
        (
            [0x3e4ccccd, 0x461c4000, 0x3fd9999a],
            [0x3dcccccd, 0x447a0000, 0x3fa66666],
            0x3e9b27ce,
            "00000000009a99d9ff3f",
            "00000000006666a6ff3f",
            "da545b8e7ea7f4a8fe3f",
            "0000000000ce279bfd3f",
        ),
    ];
    for (target, old, projection, scalar_st, getter_st, cosine, result) in cases {
        let descriptor = [
            0x41200000, 0xc0200000, 0x3f400000, old[0], old[1], target[2], 0x3f000000, 0x3f800000,
        ];
        let (mut owner, mut component) = initial(1, old[2], descriptor);
        let mut expected_owner = owner;
        let mut expected_component = component;
        let mut stack = X87Stack::EMPTY;
        let mut reports = Vec::new();
        let mut report = |ctx: &mut Vec<(u32, [u32; 3])>, method, args| ctx.push((method, args));

        set_scalar_4fae0(&mut owner, target[2], &mut stack);
        expected_owner[0x180 / 4] = target[2];
        assert_eq!(owner, expected_owner, "scalar owner {target:08x?}");
        assert_eq!(component, expected_component);
        check_stack(&stack, 0, ZERO, scalar_st);

        let mut guarded = [0xaabbccdd; 10];
        guarded[0] = 0x11223344;
        guarded[9] = 0x55667788;
        let output: &mut [u32; 8] = (&mut guarded[1..9]).try_into().unwrap();
        let eax = camera_get_projection_4f5f0(
            &mut owner,
            COMPONENT,
            &component,
            output,
            &mut stack,
            &mut reports,
            &mut report,
        );
        assert_eq!(eax, Some(0x10066301));
        expected_owner[0x150 / 4] = old[2];
        assert_eq!(owner, expected_owner, "getter owner {target:08x?}");
        assert_eq!(component, expected_component);
        let mut retrieved = descriptor;
        retrieved[5] = old[2];
        assert_eq!(guarded[1..9], retrieved);
        assert_eq!((guarded[0], guarded[9]), (0x11223344, 0x55667788));
        check_stack(&stack, 0, ZERO, getter_st);

        let mut updated = retrieved;
        updated[3..6].copy_from_slice(&target);
        let eax = camera_set_projection_4f5a0(
            &mut owner,
            COMPONENT,
            &mut component,
            &updated,
            &mut stack,
            &mut reports,
            &mut report,
        );
        assert_eq!(eax, (COMPONENT & !0xff) | 1);
        expected_owner[0x13c / 4..0x15c / 4].copy_from_slice(&updated);
        expected_owner[0x15c / 4] = projection;
        expected_component[0x234 / 4] = target[2];
        assert_eq!(owner, expected_owner, "setter owner {target:08x?}");
        assert_eq!(component, expected_component);
        assert_eq!(guarded[1..9], retrieved);
        assert!(reports.is_empty());
        check_stack(&stack, 0x0020, cosine, result);
    }
}

#[test]
fn getter_reports_before_fov_store_or_output_copy() {
    let descriptor = [0x3f800000; 8];
    let (mut owner, component) = initial(0x100, 0x3fa66666, descriptor);
    let original = owner;
    let mut out = [0xaabbccdd; 8];
    let mut stack = X87Stack::EMPTY;
    let mut reports = Vec::new();
    let error = catch_unwind(AssertUnwindSafe(|| {
        camera_get_projection_4f5f0(
            &mut owner,
            COMPONENT,
            &component,
            &mut out,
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
    assert_eq!(owner, original);
    assert_eq!(out, [0xaabbccdd; 8]);
    assert_eq!(stack, X87Stack::EMPTY);
    assert_eq!(reports, [(0x4d960, REPORT)]);

    reports.clear();
    let eax = camera_get_projection_4f5f0(
        &mut owner,
        COMPONENT,
        &component,
        &mut out,
        &mut stack,
        &mut reports,
        &mut |ctx, method, args| ctx.push((method, args)),
    );
    let mut expected = original;
    expected[0x150 / 4] = 0x3fa66666;
    assert_eq!(eax, None);
    assert_eq!(owner, expected);
    assert_eq!(out, expected[0x13c / 4..0x15c / 4]);
    assert_eq!(reports, [(0x4d960, REPORT)]);
    check_stack(&stack, 0, "00000000000000000000", "00000000006666a6ff3f");
}
