use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

const COMPONENT: u32 = 0x5ffef000;
const REPORT: (u32, [u32; 3]) = (0x4e4a0, [0x6a3fc, 0x6dc98, 0x6dcac]);

fn initial(ready: u32) -> (Camera, BufferingCamera) {
    let mut owner = std::array::from_fn(|i| 0xaa550000 + i as u32);
    owner[0] = 0x100665b4;
    owner[1] = 0x10066558;
    owner[0x19c / 4] = COMPONENT;
    owner[0x164 / 4] = 0xabc12345;
    let mut component = std::array::from_fn(|i| 0xc3450000 + i as u32);
    component[0] = 0x10066344;
    component[0x288 / 4] = ready;
    (owner, component)
}

fn check_vectors(text: &str) -> [usize; 2] {
    let mut totals = [0; 2];
    for (line, text) in text.lines().enumerate() {
        let mut fields = text.split_whitespace();
        let kind = fields.next().unwrap();
        if kind == "A" || kind == "OK" {
            continue;
        }
        let words: Vec<u32> = fields
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        let (ready, input, expected_owner, expected_component, count, seen) = match kind {
            "C" => {
                let [ready, input, result, count, seen] = words.as_slice().try_into().unwrap();
                totals[0] += 1;
                (ready, input, None, result, count, seen)
            }
            "O" => {
                let [ready, input, owner, component, count, seen] =
                    words.as_slice().try_into().unwrap();
                totals[1] += 1;
                (ready, input, Some(owner), component, count, seen)
            }
            _ => panic!("line {line}: unknown vector {kind}"),
        };
        let (mut owner, mut component) = initial(ready);
        let mut expect_owner = owner;
        let mut expect_component = component;
        let mut reports = Vec::new();
        let mut report = |reports: &mut Vec<_>, method, args| reports.push((method, args));
        if let Some(value) = expected_owner {
            camera_set_flags_4f730(
                &mut owner,
                COMPONENT,
                &mut component,
                input,
                &mut reports,
                &mut report,
            );
            expect_owner[0x164 / 4] = value;
        } else {
            set_flag_4e4a0(&mut component, input, &mut reports, &mut report);
        }
        expect_component[0x228 / 4] = expected_component;
        assert_eq!(owner, expect_owner, "line {line} owner");
        assert_eq!(component, expect_component, "line {line} component");
        assert_eq!(reports, vec![REPORT; count as usize], "line {line} reports");
        if count == 0 {
            assert_eq!(seen, u32::MAX, "line {line} seen owner");
            continue;
        }

        // Interrupt the actual callback to see which writes preceded it.
        // This permits inspecting both arrays after the mutable borrows end.
        let (mut owner, mut component) = initial(ready);
        let (mut interrupted_owner, interrupted_component) = (owner, component);
        let mut reports = Vec::new();
        let err = catch_unwind(AssertUnwindSafe(|| {
            let mut report = |reports: &mut Vec<_>, method, args| {
                reports.push((method, args));
                panic!("report interrupted");
            };
            if expected_owner.is_some() {
                camera_set_flags_4f730(
                    &mut owner,
                    COMPONENT,
                    &mut component,
                    input,
                    &mut reports,
                    &mut report,
                );
            } else {
                set_flag_4e4a0(&mut component, input, &mut reports, &mut report);
            }
        }))
        .expect_err("report must interrupt the component write");
        assert_eq!(err.downcast_ref::<&str>(), Some(&"report interrupted"));
        assert_eq!(reports, [REPORT], "line {line} interrupted report");
        assert_eq!(owner[0x164 / 4], seen, "line {line} owner at report");
        if expected_owner.is_some() {
            interrupted_owner[0x164 / 4] = seen;
        }
        assert_eq!(owner, interrupted_owner, "line {line} interrupted owner");
        assert_eq!(
            component, interrupted_component,
            "line {line} interrupted component"
        );
    }
    totals
}

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// RVAs 0x4e4a0, 0x4f730, s7m8-flags.cpp and s7m8-flags.log.
const SMALL_VECTORS: &str = "\
C 00000000 00000010 00000010 1 abc12345
O 00000000 00000010 00000010 00000001 1 00000010
C 00000001 00000031 00000031 0 ffffffff
O 00000001 00000031 00000031 00000001 0 ffffffff
C 00000100 ffffffee ffffffee 1 abc12345
O 00000100 ffffffee ffffffee 00000000 1 ffffffee
C 00000100 ffffffff ffffffff 1 abc12345
O 00000100 ffffffff ffffffff 00000001 1 ffffffff
C 81234567 00000010 00000010 0 ffffffff
O 81234567 00000010 00000010 00000001 0 ffffffff
C 81234567 80000000 80000000 0 ffffffff
O 81234567 80000000 80000000 00000000 0 ffffffff
C ffffffff 00000020 00000020 0 ffffffff
O ffffffff 00000020 00000020 00000000 0 ffffffff
C ffffffff ffffffff ffffffff 0 ffffffff
O ffffffff ffffffff ffffffff 00000001 0 ffffffff";

#[test]
fn native_camera_flags_4f730_vectors() {
    assert_eq!(check_vectors(SMALL_VECTORS), [8, 8]);
}

#[test]
fn camera_set_flags_rejects_unknown_component_after_owner_store() {
    for (child, vt) in [
        (0, 0x10066344),
        (COMPONENT + 4, 0x10066344),
        (COMPONENT, 0x12345678),
    ] {
        for flags in [0x10, 0x20] {
            let (mut owner, mut component) = initial(1);
            owner[0x19c / 4] = child;
            component[0] = vt;
            let mut expected_owner = owner;
            expected_owner[0x164 / 4] = flags;
            let expected_component = component;
            let err = catch_unwind(AssertUnwindSafe(|| {
                camera_set_flags_4f730(
                    &mut owner,
                    COMPONENT,
                    &mut component,
                    flags,
                    &mut (),
                    &mut |_, _, _| panic!("unexpected report"),
                );
            }))
            .expect_err("unknown component must fail");
            let message = err
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| err.downcast_ref::<String>().map(String::as_str))
                .unwrap();
            assert!(message.contains("Terrain.dll RVA 0x4f747"), "{message}");
            assert_eq!(owner, expected_owner);
            assert_eq!(component, expected_component);
        }
    }
}

#[test]
#[ignore = "requires the original GOG camera flags vector log"]
fn native_camera_flags_4f730_log() {
    let path =
        std::env::var_os("FPARKAN_TERRAIN_FLAGS_VECTORS").expect("FPARKAN_TERRAIN_FLAGS_VECTORS");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(check_vectors(&text), [54, 54]);
}
