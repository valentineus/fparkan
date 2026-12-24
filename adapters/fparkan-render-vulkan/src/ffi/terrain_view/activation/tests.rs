use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

const OWNER: u32 = 0x5ffeffa0;
const COMPONENT: u32 = 0x5ffef000;

fn pair() -> CameraPair {
    let mut owner = std::array::from_fn(|i| 0xaa550000 + i as u32);
    let mut component = std::array::from_fn(|i| 0xc3450000 + i as u32);
    owner[0] = 0x100665b4;
    owner[1] = 0x10066558;
    owner[0x19c / 4] = COMPONENT;
    component[0] = 0x10066344;
    CameraPair {
        owner,
        component,
        wrapper: [0x12345678, OWNER, OWNER + 4],
        owner_address: OWNER,
        component_address: COMPONENT,
        matrix_present: false,
    }
}

fn check_pair(actual: &CameraPair, expected: &CameraPair) {
    assert_eq!(actual.owner, expected.owner);
    assert_eq!(actual.component, expected.component);
    assert_eq!(actual.wrapper, expected.wrapper);
    assert_eq!(actual.owner_address, expected.owner_address);
    assert_eq!(actual.component_address, expected.component_address);
    assert_eq!(actual.matrix_present, expected.matrix_present);
}

#[test]
fn terrain_camera_notification_4fc47_matches_native() {
    // GOG Terrain.dll 0x4fc47..0x4fc6d, all 24 D rows of s7m8-notify.log.
    let offsets = [0x160, 0x164, 0x168, 0x16c, 0x180];
    let initial = [0x78790160, 0x78790164, 0x78790168, 0x7879016c, 0x78790180];
    for kind in [0, 1, 2, 0x80, 0x80000000, 0xffffffff] {
        for (arg, result) in [
            (0, initial),
            (1, [0, 0, 3, 0, 0x3fd9999a]),
            (0x100, [0, 0, 3, 0, 0x3fd9999a]),
            (0x80000000, [0, 0, 3, 0, 0x3fd9999a]),
        ] {
            let mut actual = pair();
            actual.owner[0x1a0 / 4] = kind;
            for (offset, value) in offsets.into_iter().zip(initial) {
                actual.owner[offset / 4] = value;
            }
            let mut expected = actual;
            for (offset, value) in offsets.into_iter().zip(result) {
                expected.owner[offset / 4] = value;
            }
            actual.notify_4fc47(arg);
            check_pair(&actual, &expected);
        }
    }
}

#[test]
fn terrain_camera_activation_matches_native() {
    // GOG iron3d.dll 0x368d8 and 0x36bd0, A rows in s7m8-flags.log.
    // The native error handler returns. Here an uninitialized component
    // terminates the call at 0x4fe60 before the child flag and callback writes.
    for activate in [
        CameraPair::activate_main_368d8,
        CameraPair::activate_instrument_36bd0,
    ] {
        for (ready, initialized) in [
            (0, false),
            (1, true),
            (0x100, false),
            (0x80000000, false),
            (0x81234567, true),
            (0xffffffff, true),
        ] {
            for (flags_in, flags_out, child) in [
                (0, 1, 0),
                (1, 1, 0),
                (0x10, 0x11, 1),
                (0x20, 0x21, 0),
                (0x31, 0x31, 1),
                (0x80000000, 0x80000001, 0),
                (0x100, 0x101, 0),
                (0xffffffee, 0xffffffef, 0),
                (0xffffffff, 0xffffffff, 1),
            ] {
                let mut actual = pair();
                actual.owner[0x164 / 4] = flags_in;
                actual.component[0x288 / 4] = ready;
                let mut expected = actual;
                expected.owner[0x164 / 4] = flags_out;
                if initialized {
                    expected.component[0x228 / 4] = child;
                    expected.owner[0x160 / 4] = 0x10060de0;
                    activate(&mut actual);
                } else {
                    let error = catch_unwind(AssertUnwindSafe(|| activate(&mut actual)))
                        .expect_err("missing uninitialized-camera error");
                    let message = error.downcast_ref::<String>().unwrap();
                    assert!(
                        message.contains("0x4fe60") && message.contains("0x4e4a0"),
                        "{message}"
                    );
                }
                check_pair(&actual, &expected);
            }
        }
    }
}

#[test]
fn terrain_camera_activation_rejects_invalid_owner() {
    // The null branch and the non-null dispatch have different RVAs.
    for (activate, null_rva, dispatch_rva) in [
        (
            CameraPair::activate_main_368d8 as fn(&mut CameraPair),
            "0x368f2",
            "0x368de",
        ),
        (CameraPair::activate_instrument_36bd0, "0x36bea", "0x36bd6"),
    ] {
        for (wrapper, vtable, rva) in [
            (0, 0x100665b4, null_rva),
            (OWNER + 4, 0x100665b4, dispatch_rva),
            (OWNER, 0x10066558, dispatch_rva),
        ] {
            let mut actual = pair();
            actual.wrapper[1] = wrapper;
            actual.owner[0] = vtable;
            let expected = actual;
            let error = catch_unwind(AssertUnwindSafe(|| activate(&mut actual)))
                .expect_err("missing invalid-camera error");
            let message = error
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| error.downcast_ref::<&str>().copied())
                .unwrap();
            assert!(
                message.contains("iron3d.dll") && message.contains(rva),
                "{message}"
            );
            check_pair(&actual, &expected);
        }
    }
}
