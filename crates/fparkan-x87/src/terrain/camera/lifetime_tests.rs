use super::*;
use std::cell::RefCell;

const OWNER: u32 = 0x32001000;

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// s7m15-load.cpp/.log. Each of the six results has a second FACT row
// where allocation fails, the constructor does not run and EAX is 0.
#[test]
fn load_camera_matches_12_native_factory_vectors() {
    const ALLOCATION: u32 = 0x32002000;
    for (value, expected_eax) in [
        (0_u32, 0),
        (1, 0x135),
        (0xeeaaff04, 0xeeab0038),
        (0xfffffffe, 0x132),
        (0xfffffecc, 0),
        (0xffffffff, 0x133),
    ] {
        for (allocation, calls, eax) in [(ALLOCATION, 1, expected_eax), (0, 0, 0)] {
            let expected_args = [value, value.wrapping_add(3), value ^ 0x8877, !value];
            let events = RefCell::new(Vec::new());
            let result = load_4ebe0(
                expected_args,
                |size| {
                    assert!(events.borrow().is_empty());
                    assert_eq!(size, 0x1a4);
                    events.borrow_mut().push(0);
                    allocation
                },
                |ptr, args| {
                    assert_eq!(*events.borrow(), [0]);
                    assert_eq!(ptr, ALLOCATION);
                    assert_eq!(args, expected_args);
                    events.borrow_mut().push(1);
                    value
                },
            );
            assert_eq!(result, eax, "v={value:08x} allocation={allocation:08x}");
            assert_eq!(events.into_inner(), &([0, 1][..1 + calls]));
        }
    }
}

// s7m15-life.log L rows, compressed by entry and flags. The two order
// strings are the original free order with a failed or live scene list.
// Only the final owner deletion crosses the 0x4ee80 adapter boundary.
const LIFE: [(u32, u32, u32, [&str; 2]); 10] = [
    (0x4ee80, 0, 1, ["32", "321"]),
    (0x4ee80, 1, 1, ["320", "3210"]),
    (0x4ee80, 2, 1, ["32", "321"]),
    (0x4ee80, 3, 1, ["320", "3210"]),
    (0x4ee80, 0x100, 1, ["32", "321"]),
    (0x4ee80, 0x101, 1, ["320", "3210"]),
    (0x4ee80, 0xffffffff, 1, ["320", "3210"]),
    (0x4ef80, 1, 0, ["320", "3210"]),
    (0x4fc80, 1, 0, ["320", "3210"]),
    (0x4fe50, 1, 0, ["320", "3210"]),
];

#[test]
fn camera_deleting_destructor_and_release_match_native_order() {
    for (entry, flags, eax_is_owner, orders) in LIFE {
        for order in orders {
            let calls = RefCell::new(Vec::new());
            let delete = |scene, flags| {
                assert_eq!(scene, OWNER + 4);
                delete_4ee80(
                    scene,
                    flags,
                    |scene| calls.borrow_mut().push((0x4eeb0, scene)),
                    |owner| calls.borrow_mut().push((0x579c0, owner)),
                )
            };
            let dispatch = |scene, received| {
                assert_eq!(received, flags);
                delete(scene, received)
            };
            let eax = match entry {
                0x4ee80 => delete(OWNER + 4, flags),
                0x4ef80 => release_4ef80(OWNER, dispatch),
                0x4fc80 => release_inner_4fc80(OWNER + 0x134, dispatch),
                0x4fe50 => release_object_4fe50(OWNER + 4, dispatch),
                _ => unreachable!(),
            };
            assert_eq!(eax, OWNER * eax_is_owner, "{entry:x} {flags:x} {order}");
            let mut expected = vec![(0x4eeb0, OWNER + 4)];
            if order.ends_with('0') {
                expected.push((0x579c0, OWNER));
            }
            assert_eq!(calls.into_inner(), expected, "{entry:x} {flags:x} {order}");
        }
    }
}

#[test]
fn camera_release_dispatch_matches_native_addresses_and_eax() {
    // s7m15-delete.log, DISPATCH and s7m15-life.log, NULL.
    let mut calls = Vec::new();
    let mut destroy = |scene, flags| {
        calls.push((scene, flags));
        0x89465431
    };
    assert_eq!(release_4ef80(OWNER, &mut destroy), 0);
    assert_eq!(release_inner_4fc80(OWNER + 0x134, &mut destroy), 0);
    assert_eq!(release_object_4fe50(OWNER + 4, &mut destroy), 0);
    assert_eq!(release_4ef80(0, &mut destroy), 0);
    assert_eq!(release_inner_4fc80(0x134, &mut destroy), 0);
    assert_eq!(release_object_4fe50(4, &mut destroy), 0);
    assert_eq!(calls, [(OWNER + 4, 1); 3]);
}

#[test]
fn camera_interfaces_wrap_addresses_before_testing_null() {
    let mut calls = Vec::new();
    let mut destroy = |scene, flags| {
        calls.push((scene, flags));
        0x89465431
    };
    assert_eq!(release_4ef80(0xfffffffc, &mut destroy), 0);
    assert_eq!(release_inner_4fc80(0x130, &mut destroy), 0);
    assert_eq!(release_object_4fe50(0, &mut destroy), 0);
    assert_eq!(calls, [(0, 1); 3]);

    let calls = RefCell::new(Vec::new());
    assert_eq!(
        delete_4ee80(
            0,
            1,
            |scene| calls.borrow_mut().push(scene),
            |base| { calls.borrow_mut().push(base) }
        ),
        0xfffffffc
    );
    assert_eq!(calls.into_inner(), [0, 0xfffffffc]);
}
