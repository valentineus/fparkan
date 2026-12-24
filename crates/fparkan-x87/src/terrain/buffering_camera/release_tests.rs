use super::*;

const THIS: u32 = 0x32002000;
const COMPONENT_VTABLES: [u32; 3] = [0x10066344, 0x10066334, 0x1006632c];

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// s7m15-delete.cpp/.log, all 27 D rows at RVA 0x4d110.
#[test]
fn component_deleting_destructor_matches_native() {
    for vtable in [0, 0x5280beef, 0x10066344] {
        for (flags, calls) in [
            (0, 0),
            (1, 1),
            (2, 0),
            (3, 1),
            (0x80, 0),
            (0x100, 0),
            (0x101, 1),
            (0xfffffffe, 0),
            (0xffffffff, 1),
        ] {
            let mut camera = std::array::from_fn(|j| 0x89000000 + j as u32);
            camera[0] = vtable;
            let mut expected = camera;
            expected[..3].copy_from_slice(&COMPONENT_VTABLES);
            let mut deleted = Vec::new();
            let eax = delete_4d110(&mut camera, THIS, flags, |address| deleted.push(address));
            assert_eq!(eax, THIS, "{vtable:08x}/{flags:08x}");
            assert_eq!(camera, expected, "{vtable:08x}/{flags:08x}");
            assert_eq!(deleted, vec![THIS; calls], "{vtable:08x}/{flags:08x}");
        }
    }
}

#[test]
fn component_release_dispatch_matches_native() {
    // s7m15-delete.log DISPATCH 4d170 000 008 004 89465431.
    let mut camera = std::array::from_fn(|j| 0x97110000 + j as u32);
    let base = 0xfffffff8;
    let vtable = 0x32100000;
    camera[2] = vtable;
    let before = camera;
    let mut calls = Vec::new();
    let result = release_4d170(&mut camera, THIS, |camera, table, address| {
        assert_eq!(*camera, before);
        calls.push((table, address));
        0x89465431
    });
    assert_eq!(result, 0x89465431);
    assert_eq!(calls, [(vtable, THIS + 8)]);
    assert_eq!(camera, before);

    // REAL 4d1e0 and 4d170. The slot +0x84 dispatch from 4d1e0
    // selects the deleting destructor for the original vtable.
    for (via_first_interface, address) in [(false, THIS), (true, THIS), (true, base)] {
        let mut camera = std::array::from_fn(|j| 0x89000000 + j as u32);
        camera[..3].copy_from_slice(&COMPONENT_VTABLES);
        let before = camera;
        let mut freed = Vec::new();
        let result = if via_first_interface {
            release_4d170(&mut camera, address, |camera, table, inner| {
                assert_eq!(table, 0x1006632c);
                assert_eq!(inner, if address == base { 0 } else { THIS + 8 });
                release_inner_4d1e0(camera, inner, |address| freed.push(address))
            })
        } else {
            release_inner_4d1e0(&mut camera, address + 8, |address| freed.push(address))
        };
        assert_eq!(result, 0);
        assert_eq!(freed, [address]);
        assert_eq!(camera, before);
    }
}

#[test]
fn component_inner_release_checks_vtable_only_for_non_null_base() {
    let mut camera = [0x5234baad; 0x2ac / 4];
    let before = camera;
    assert_eq!(release_inner_4d1e0(&mut camera, 8, |_| unreachable!()), 0);
    assert_eq!(camera, before);
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        release_inner_4d1e0(&mut camera, THIS + 8, |_| unreachable!());
    }))
    .unwrap_err();
    assert!(failure
        .downcast_ref::<String>()
        .unwrap()
        .contains("0x4d1eb"));
    assert_eq!(camera, before);
}
