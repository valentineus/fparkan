use super::*;
use crate::terrain::camera::{query_4ef40, query_inner_4fca0, query_object_4fe40, Camera};

const OWNER: u32 = 0x5ffeffa0;
const COMPONENT: u32 = 0x5ffef000;
const EXTERNAL: u32 = 0x76540000;
const INITIAL_OUT: u32 = 0xdecaffee;

// s7h-query.txt, Terrain.dll GOG, rows q: op, id, EAX, out, external calls.
const QUERIES: [[u32; 5]; 57] = [
    [0x0, 0x00000000, 0x00000001, 0x5ffef000, 0x0],
    [0x0, 0x00000001, 0x00000000, 0xdecaffee, 0x0],
    [0x0, 0x00000006, 0x00000000, 0xdecaffee, 0x0],
    [0x0, 0x00000007, 0x00000000, 0xdecaffee, 0x0],
    [0x0, 0x00000008, 0x00000000, 0xdecaffee, 0x0],
    [0x0, 0x00000009, 0x00000000, 0xdecaffee, 0x0],
    [0x0, 0x00000012, 0x00000001, 0x5ffef000, 0x0],
    [0x0, 0x00000014, 0x00000001, 0x5ffef004, 0x0],
    [0x0, 0x00000108, 0x00000000, 0xdecaffee, 0x0],
    [0x0, 0xffffffff, 0x00000000, 0xdecaffee, 0x0],
    [0x1, 0x00000000, 0x00000001, 0x5ffeffa4, 0x0],
    [0x1, 0x00000001, 0x00000000, 0xdecaffee, 0x0],
    [0x1, 0x00000006, 0x00000001, 0x5ffeffa4, 0x0],
    [0x1, 0x00000007, 0x00000000, 0xdecaffee, 0x0],
    [0x1, 0x00000008, 0x00000001, 0x5ffeffa0, 0x0],
    [0x1, 0x00000009, 0x00000000, 0xdecaffee, 0x0],
    [0x1, 0x00000012, 0x00000001, 0x5ffef000, 0x0],
    [0x1, 0x00000014, 0x00000001, 0x5ffef004, 0x0],
    [0x1, 0x00000108, 0x00000001, 0x00000000, 0x0],
    [0x1, 0xffffffff, 0x00000000, 0xdecaffee, 0x0],
    [0x2, 0x00000000, 0x00000001, 0x5ffeffa4, 0x0],
    [0x2, 0x00000001, 0x00000000, 0xdecaffee, 0x0],
    [0x2, 0x00000006, 0x00000001, 0x5ffeffa4, 0x0],
    [0x2, 0x00000007, 0x00000000, 0xdecaffee, 0x0],
    [0x2, 0x00000008, 0x00000001, 0x5ffeffa0, 0x0],
    [0x2, 0x00000009, 0x00000000, 0xdecaffee, 0x0],
    [0x2, 0x00000012, 0x00000001, 0x5ffef000, 0x0],
    [0x2, 0x00000014, 0x00000001, 0x5ffef004, 0x0],
    [0x2, 0x00000108, 0x00000001, 0x00000000, 0x0],
    [0x2, 0xffffffff, 0x00000000, 0xdecaffee, 0x0],
    [0x3, 0x00000000, 0xaf150000, 0xdecaffee, 0x1],
    [0x3, 0x00000001, 0xaf150001, 0xc03d8001, 0x1],
    [0x3, 0x00000006, 0xaf150006, 0xdecaffee, 0x1],
    [0x3, 0x00000007, 0xaf150007, 0xc03d8007, 0x1],
    [0x3, 0x00000008, 0xaf150008, 0xdecaffee, 0x1],
    [0x3, 0x00000009, 0xaf150009, 0xc03d8009, 0x1],
    [0x3, 0x00000012, 0xaf150012, 0xdecaffee, 0x1],
    [0x3, 0x00000014, 0xaf150014, 0xdecaffee, 0x1],
    [0x3, 0x00000108, 0xaf150108, 0xdecaffee, 0x1],
    [0x3, 0xffffffff, 0xffffffff, 0xffffffff, 0x1],
    [0x4, 0x00000000, 0x00000001, 0x5ffeffa4, 0x0],
    [0x4, 0x00000001, 0xaf150001, 0xc03d8001, 0x1],
    [0x4, 0x00000006, 0x00000001, 0x5ffeffa4, 0x0],
    [0x4, 0x00000007, 0xaf150007, 0xc03d8007, 0x1],
    [0x4, 0x00000008, 0x00000001, 0x5ffeffa0, 0x0],
    [0x4, 0x00000009, 0xaf150009, 0xc03d8009, 0x1],
    [0x4, 0x00000012, 0x00000001, 0x89abcdef, 0x0],
    [0x4, 0x00000014, 0xaf150014, 0xdecaffee, 0x1],
    [0x4, 0x00000108, 0x00000001, 0x45330339, 0x0],
    [0x4, 0xffffffff, 0xffffffff, 0xffffffff, 0x1],
    [0x5, 0x00000000, 0x00000001, 0x00000000, 0x0],
    [0x5, 0x00000006, 0x00000001, 0x00000000, 0x0],
    [0x5, 0x00000008, 0x00000001, 0x00000000, 0x0],
    [0x6, 0x00000000, 0x00000001, 0x00000000, 0x0],
    [0x6, 0x00000012, 0x00000001, 0x00000000, 0x0],
    [0x6, 0x00000014, 0x00000001, 0x00000000, 0x0],
    [0x6, 0x00000015, 0x00000000, 0xdecaffee, 0x0],
];

// Rows e: path, mask, code, value, final +c/+238/+23c/+288,
// external call count, first and second external addresses.
const EVENTS: [[u32; 11]; 24] = [
    [
        0x0, 0x0, 0x00000004, 0x00000000, 0x5ffeffa0, 0x5ffeffa4, 0x5ffeffa0, 0x8899aa01, 0x0,
        0x00000000, 0x00000000,
    ],
    [
        0x4, 0x0, 0x00000004, 0x00000000, 0x5ffeffa0, 0x5ffeffa4, 0x5ffeffa0, 0x8899aa01, 0x0,
        0x00000000, 0x00000000,
    ],
    [
        0x2, 0xf, 0x00000004, 0x00000001, 0x76540000, 0x6633008e, 0x6633008f, 0x8899aa5e, 0x0,
        0x00000000, 0x00000000,
    ],
    [
        0x2, 0xf, 0x00000004, 0x80000000, 0x76540000, 0x6633008e, 0x6633008f, 0x8899aa5e, 0x0,
        0x00000000, 0x00000000,
    ],
    [
        0x2, 0xf, 0x00000003, 0x00000000, 0x76540000, 0x6633008e, 0x6633008f, 0x8899aa5e, 0x0,
        0x00000000, 0x00000000,
    ],
    [
        0x2, 0xf, 0x00010004, 0x00000000, 0x76540000, 0x6633008e, 0x6633008f, 0x8899aa5e, 0x0,
        0x00000000, 0x00000000,
    ],
    [
        0x1, 0x0, 0x00000004, 0x00000000, 0x5ffeffa0, 0x00000000, 0x00000000, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0x1, 0x00000004, 0x00000000, 0x5ffeffa0, 0x6633008e, 0x00000000, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0x2, 0x00000004, 0x00000000, 0x5ffeffa0, 0x00000000, 0x6633008f, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0x3, 0x00000004, 0x00000000, 0x5ffeffa0, 0x6633008e, 0x6633008f, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0x4, 0x00000004, 0x00000000, 0x5ffeffa0, 0x00000000, 0x00000000, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0x5, 0x00000004, 0x00000000, 0x5ffeffa0, 0x43210000, 0x00000000, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0x6, 0x00000004, 0x00000000, 0x5ffeffa0, 0x00000000, 0x6633008f, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0x7, 0x00000004, 0x00000000, 0x5ffeffa0, 0x43210000, 0x6633008f, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0x8, 0x00000004, 0x00000000, 0x5ffeffa0, 0x00000000, 0x00000000, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0x9, 0x00000004, 0x00000000, 0x5ffeffa0, 0x6633008e, 0x00000000, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0xa, 0x00000004, 0x00000000, 0x5ffeffa0, 0x00000000, 0x43210001, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0xb, 0x00000004, 0x00000000, 0x5ffeffa0, 0x6633008e, 0x43210001, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0xc, 0x00000004, 0x00000000, 0x5ffeffa0, 0x00000000, 0x00000000, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0xd, 0x00000004, 0x00000000, 0x5ffeffa0, 0x43210000, 0x00000000, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0xe, 0x00000004, 0x00000000, 0x5ffeffa0, 0x00000000, 0x43210001, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x1, 0xf, 0x00000004, 0x00000000, 0x5ffeffa0, 0x43210000, 0x43210001, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x2, 0xf, 0x00000004, 0x00000000, 0x76540000, 0x43210000, 0x43210001, 0x8899aa01, 0x2,
        0x76540000, 0x76540000,
    ],
    [
        0x3, 0xf, 0x00000004, 0x00000000, 0x76540040, 0x43210000, 0x43210001, 0x8899aa01, 0x2,
        0x76540000, 0x76540040,
    ],
];

fn owner() -> Camera {
    let mut owner = [0; 0x1a4 / 4];
    owner[0] = 0x100665b4;
    owner[1] = 0x10066558;
    owner[0x134 / 4] = 0x10066550;
    owner[0x198 / 4] = COMPONENT + 8;
    owner[0x19c / 4] = COMPONENT;
    owner
}

fn component() -> BufferingCamera {
    let mut component = std::array::from_fn(|i| 0x66330000 + i as u32);
    component[0] = 0x10066344;
    component[1] = 0x10066334;
    component[2] = 0x1006632c;
    component[0xc / 4] = OWNER;
    component[0x288 / 4] = 0x8899aa5e;
    component
}

#[test]
fn native_component_wrapper_queries() {
    // s7i-owner.txt QUERY: path, id, EAX, out, external call count.
    let vectors = [
        [0, 0x00, 0x00000001, 0x5ffef000, 0],
        [0, 0x06, 0x00000000, 0xdecaffee, 0],
        [0, 0x08, 0x00000000, 0xdecaffee, 0],
        [0, 0x12, 0x00000001, 0x5ffef000, 0],
        [0, 0x14, 0x00000001, 0x5ffef004, 0],
        [0, 0x15, 0x00000000, 0xdecaffee, 0],
        [0, 0xffffffff, 0x00000000, 0xdecaffee, 0],
        [1, 0x00, 0x00000001, 0x5ffeffa4, 0],
        [1, 0x06, 0x00000001, 0x5ffeffa4, 0],
        [1, 0x08, 0x00000001, 0x5ffeffa0, 0],
        [1, 0x12, 0x00000001, 0x5ffef000, 0],
        [1, 0x14, 0x00000001, 0x5ffef004, 0],
        [1, 0x15, 0x00000000, 0xdecaffee, 0],
        [1, 0xffffffff, 0x00000000, 0xdecaffee, 0],
        [2, 0x00, 0x5a5a0000, 0xdecaffee, 1],
        [2, 0x06, 0x5a5a0006, 0xdecaffee, 1],
        [2, 0x08, 0x5a5a0008, 0xdecaffee, 1],
        [2, 0x12, 0x5a5a0012, 0xdecaffee, 1],
        [2, 0x14, 0x5a5a0014, 0xdecaffee, 1],
        [2, 0x15, 0x5a5a0015, 0x22334455, 1],
        [2, 0xffffffff, 0xffffffff, 0x22334455, 1],
        [3, 0x00, 0x5a5a0000, 0xdecaffee, 1],
        [3, 0x06, 0x5a5a0006, 0xdecaffee, 1],
        [3, 0x08, 0x5a5a0008, 0xdecaffee, 1],
        [3, 0x12, 0x5a5a0012, 0xdecaffee, 1],
        [3, 0x14, 0x5a5a0014, 0xdecaffee, 1],
        [3, 0x15, 0x5a5a0015, 0x22334455, 1],
        [3, 0xffffffff, 0xffffffff, 0x22334455, 1],
    ];
    for [path, id, expected_eax, expected_out, expected_calls] in vectors {
        let mut owner = owner();
        let mut component = component();
        match path {
            0 => component[0xc / 4] = 0,
            2 => component[0xc / 4] = EXTERNAL,
            3 => owner[0x138 / 4] = EXTERNAL,
            _ => {}
        }
        let before_owner = owner;
        let before_component = component;
        let mut out = INITIAL_OUT;
        let out_address = std::ptr::from_ref(&out);
        let mut calls = 0;
        let mut external = |this, actual_id, out: &mut u32| {
            assert_eq!((this, actual_id), (EXTERNAL, id));
            assert_eq!(std::ptr::from_ref(out), out_address);
            assert_eq!(*out, INITIAL_OUT);
            calls += 1;
            if id & 1 != 0 {
                *out = 0x22334455;
            }
            0x5a5a0000 | id
        };
        let eax = if path == 3 {
            query_object_4fe40(&owner, OWNER + 4, id, &mut out, external)
        } else {
            query_4d140(
                &component,
                COMPONENT,
                id,
                &mut out,
                |this, actual_id, out| {
                    assert_eq!(actual_id, id);
                    assert_eq!(std::ptr::from_ref(out), out_address);
                    assert_eq!(*out, INITIAL_OUT);
                    match path {
                        1 => {
                            assert_eq!(this, OWNER);
                            query_4ef40(&owner, this, id, out, |this, actual_id, out| {
                                assert_eq!((this, actual_id), (COMPONENT + 8, id));
                                assert_eq!(std::ptr::from_ref(out), out_address);
                                assert_eq!(*out, INITIAL_OUT);
                                query_inner_4d180(this, id, out)
                            })
                        }
                        2 => external(this, id, out),
                        _ => panic!("Unexpected callback for path {path}"),
                    }
                },
            )
        };
        assert_eq!(
            (eax, out, calls),
            (expected_eax, expected_out, expected_calls),
            "path {path}, id {id:#x}"
        );
        assert_eq!(owner, before_owner);
        assert_eq!(component, before_component);
    }

    let owner = owner();
    let before = owner;
    let mut wrapper = [0x55aa4433, INITIAL_OUT, INITIAL_OUT];
    assert_eq!(
        query_inner_4fca0(&owner, OWNER + 0x134, 6, &mut wrapper[2], |_, _, _| {
            panic!("Unexpected component query")
        }),
        1
    );
    assert_eq!(
        query_object_4fe40(&owner, wrapper[2], 8, &mut wrapper[1], |_, _, _| {
            panic!("Unexpected component query")
        }),
        1
    );
    assert_eq!(wrapper, [0x55aa4433, OWNER, OWNER + 4]);
    assert_eq!(owner, before);
}

#[test]
fn owner_component_queries_match_original() {
    for (i, [op, id, eax, expected_out, calls]) in QUERIES.into_iter().enumerate() {
        let mut owner = owner();
        let component = component();
        if op == 3 {
            owner[0x138 / 4] = EXTERNAL;
        }
        if op == 4 {
            owner[0x198 / 4] = EXTERNAL;
            owner[0x194 / 4] = 0x45330339;
            owner[0x19c / 4] = 0x89abcdef;
        }
        let before_owner = owner;
        let before_component = component;
        let mut out = INITIAL_OUT;
        let out_address = std::ptr::from_ref(&out);
        let mut external_calls = 0;
        let query = |this, actual_id, out: &mut u32| {
            assert_eq!(actual_id, id, "case {i}");
            assert_eq!(std::ptr::from_ref(out), out_address, "case {i}");
            assert_eq!(*out, INITIAL_OUT, "case {i}");
            if op == 3 || op == 4 {
                assert_eq!(this, EXTERNAL, "case {i}");
                external_calls += 1;
                if id & 1 != 0 {
                    *out = 0xc03d8000 | id;
                }
                0xaf150000 | id
            } else {
                assert_eq!(this, COMPONENT + 8, "case {i}");
                query_inner_4d180(this, id, out)
            }
        };
        let result = match op {
            0 => query_inner_4d180(COMPONENT + 8, id, &mut out),
            1 | 4 => query_inner_4fca0(&owner, OWNER + 0x134, id, &mut out, query),
            2 | 3 => query_4ef40(&owner, OWNER, id, &mut out, query),
            5 => query_inner_4fca0(&owner, 0x134, id, &mut out, query),
            6 => query_inner_4d180(8, id, &mut out),
            _ => unreachable!(),
        };
        assert_eq!(
            (result, out, external_calls),
            (eax, expected_out, calls),
            "case {i}"
        );
        assert_eq!(owner, before_owner, "case {i} owner memory");
        assert_eq!(component, before_component, "case {i} component memory");
    }
}

#[test]
fn component_events_match_original() {
    for (i, [path, mask, code, value, final_owner, matrix, object, init, calls, first, second]) in
        EVENTS.into_iter().enumerate()
    {
        let mut owner = owner();
        let mut component = component();
        if path == 1 {
            owner[0x138 / 4] = EXTERNAL;
        }
        if path == 2 || path == 3 {
            component[0xc / 4] = EXTERNAL;
        }
        if path == 4 {
            // The parent uses the bound component from owner +0x19c.
            owner[0x19c / 4] = 0;
            assert_eq!(
                query_inner_4d180(owner[0x198 / 4], 0x12, &mut owner[0x19c / 4]),
                1
            );
            assert_eq!(owner[0x19c / 4], COMPONENT);
        }
        let before_owner = owner;
        let mut expected = component;
        expected[0xc / 4] = final_owner;
        expected[0x238 / 4] = matrix;
        expected[0x23c / 4] = object;
        expected[0x288 / 4] = init;
        let mut owner_calls = Vec::new();
        let mut external_calls = Vec::new();
        event_4d200(&mut component, code, value, |child, this, id, offset| {
            let k = owner_calls.len();
            assert!(k < 2, "case {i}");
            assert_eq!((id, offset), ([6, 8][k], [0x238, 0x23c][k]), "case {i}");
            assert_eq!(this, child[0xc / 4], "case {i}");
            let out = &mut child[offset / 4];
            let out_address = std::ptr::from_ref(out);
            assert_eq!(*out, [0x6633008e, 0x6633008f][k], "case {i}");
            owner_calls.push((this, id));
            let mut external = |this, actual_id, out: &mut u32| {
                assert_eq!(actual_id, id, "case {i}");
                assert_eq!(std::ptr::from_ref(out), out_address, "case {i}");
                assert_eq!(*out, [0x6633008e, 0x6633008f][k], "case {i}");
                external_calls.push(this);
                if mask & (4 << k) != 0 {
                    *out = 0x43210000 + k as u32;
                }
                if mask & (1 << k) != 0 {
                    [2, 0x80000000][k]
                } else {
                    0
                }
            };
            let result = if path == 2 || path == 3 {
                external(this, id, out)
            } else {
                assert_eq!(this, OWNER, "case {i}");
                query_4ef40(&owner, this, id, out, external)
            };
            if path == 3 && k == 0 {
                child[0xc / 4] = EXTERNAL + 0x40;
            }
            result
        });
        assert_eq!(owner, before_owner, "case {i} owner memory");
        assert_eq!(component, expected, "case {i} component memory");
        assert_eq!(
            external_calls,
            &[first, second][..calls as usize],
            "case {i} external calls"
        );
        if code == 4 && value == 0 {
            assert_eq!(
                owner_calls,
                [
                    (
                        if path == 2 || path == 3 {
                            EXTERNAL
                        } else {
                            OWNER
                        },
                        6
                    ),
                    (final_owner, 8)
                ],
                "case {i} owner calls"
            );
        } else {
            assert!(owner_calls.is_empty(), "case {i}");
        }
    }
}
