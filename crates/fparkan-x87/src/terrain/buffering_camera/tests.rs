use super::*;

mod construct;

const FULL: [u32; 4] = [0, 0, 800, 600];
const RIGHT: [u32; 4] = [629, 394, 789, 554];
const LEFT: [u32; 4] = [11, 394, 171, 554];
const WRAP: [u32; 4] = [0xfffffff0, 0x80000000, 0x23, 0x7ffffffe];
const WINDOW: [u32; 5] = [0xbf000000, 0x3f400000, 0xbf800000, 0x40000000, 0x3f200000];
const BASE: u32 = 0x22220000;
const PROVIDER: u32 = 0x10002000;
const RENDERER: u32 = 0x10003000;

#[test]
fn buffer_and_reflection_getters_match_original() {
    // s7j5-active.txt G vectors: full DWORD reads after a returning diagnostic.
    for (method, offset) in [(0x4d8a0, 0x220), (0x4e470, 0x280)] {
        for (ready, reports) in [
            (0, 1),
            (1, 0),
            (0x100, 1),
            (0x80000000, 1),
            (0xffff8001, 0),
            (0xffffffff, 0),
        ] {
            for word in [0, 1, 0x100, 0x80000000, 0xffff1234] {
                let mut camera: BufferingCamera = std::array::from_fn(|i| 0x88880000 + i as u32);
                camera[0] = 0x10066344;
                camera[0x288 / 4] = ready;
                camera[offset / 4] = word;
                let before = camera;
                let mut events = Vec::new();
                let mut report = |events: &mut Vec<_>, rva, args| events.push((rva, args));
                let actual = if method == 0x4d8a0 {
                    prim_buffer_4d8a0(&camera, &mut events, &mut report)
                } else {
                    reflection_4e470(&camera, &mut events, &mut report)
                };
                assert_eq!(actual, word);
                assert_eq!(events, vec![(method, [0x6a3fc, 0x6dc98, 0x6dcac]); reports]);
                assert_eq!(camera, before);
            }
        }
    }
}

#[test]
fn binding_setters_match_original() {
    // Terrain.dll 0x66344 +0x14/+0x18/+0x5c, s7j5-setters.cpp.
    for (method, offset, null_report) in [
        (0x4d650, 0x21c, Some([0x6a3fc, 0x6dcdc, 0x6dcfc])),
        (0x4d6a0, 0x220, Some([0x6a3fc, 0x6dd1c, 0x6dd40])),
        (0x4e440, 0x280, None),
    ] {
        for ready in [0, 1, 0x100, 0x80000000, 0xffff8001, 0xffffffff] {
            for value in [0, 1, 0x100, 0x80000000, 0xffff1234] {
                let mut camera: BufferingCamera = std::array::from_fn(|i| 0x88880000 + i as u32);
                camera[0] = 0x10066344;
                camera[0x288 / 4] = ready;
                let mut expected = camera;
                expected[offset / 4] = value;
                let mut events = Vec::new();
                let mut log = |out: &mut Vec<_>, rva, args| out.push((rva, args));
                match method {
                    0x4d650 => set_renderer_4d650(&mut camera, value, &mut events, &mut log),
                    0x4d6a0 => set_prim_buffer_4d6a0(&mut camera, value, &mut events, &mut log),
                    0x4e440 => set_reflection_4e440(&mut camera, value, &mut events, &mut log),
                    _ => unreachable!(),
                }
                let mut reports = Vec::new();
                if matches!(ready, 0 | 0x100 | 0x80000000) {
                    reports.push((method, [0x6a3fc, 0x6dc98, 0x6dcac]));
                }
                if let (0, Some(args)) = (value, null_report) {
                    reports.push((method, args));
                }
                assert_eq!(events, reports);
                assert_eq!(camera, expected);
            }
        }
    }
}

struct Vector {
    init: u32,
    external: bool,
    mode: u32,
    fov: u32,
    rect: [u32; 4],
    st0: [u8; 10],
    sw: [u16; 2],
    fld: u32,
    renderer: bool,
    order: &'static str,
    flags: u32,
    eax: u32,
    desc: [u32; 25],
}

// s7d-camera.txt, vectors 00..08. G marks the get_renderer call, which
// the native callback records only if it performs AddRef (+).
const VECTORS: [Vector; 9] = [
    Vector {
        init: 0x1,
        external: false,
        mode: 0x00000000,
        fov: 0x3f851eb8,
        rect: FULL,
        st0: [0x00, 0x00, 0x00, 0x00, 0x00, 0xb8, 0x1e, 0x85, 0xff, 0x3f],
        sw: [0x3800, 0x0000],
        fld: 0x3f851eb8,
        renderer: true,
        order: "G+S-",
        flags: 0xb,
        eax: 0x00000005,
        desc: [
            0x00000064, 0x40a00000, 0x442f0000, 0x3f851eb8, 0x00000000, 0x22220240, 0xc0de0006,
            0xc0de0007, 0xc0de0008, 0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d,
            0xc0de000e, 0x00000000, 0x00000000, 0x00000320, 0x00000258, 0x00000000, 0x3f800000,
            0xc0de0015, 0xc0de0016, 0xc0de0017, 0xc0de0018,
        ],
    },
    Vector {
        init: 0x80,
        external: true,
        mode: 0x00000001,
        fov: 0x3fa78d36,
        rect: RIGHT,
        st0: [0x00, 0x00, 0x00, 0x00, 0x00, 0x36, 0x8d, 0xa7, 0xff, 0x3f],
        sw: [0x3800, 0x0000],
        fld: 0x3fa78d36,
        renderer: true,
        order: "MG+S-",
        flags: 0xb,
        eax: 0x00000005,
        desc: [
            0x00000064, 0x40a00000, 0x442f0000, 0x3fa78d36, 0x00000000, 0x10001000, 0xc0de0006,
            0xc0de0007, 0xc0de0008, 0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d,
            0xc0de000e, 0x00000275, 0x0000018a, 0x000000a0, 0x000000a0, 0x00000000, 0x3f800000,
            0xc0de0015, 0xc0de0016, 0xc0de0017, 0xc0de0018,
        ],
    },
    Vector {
        init: 0x7f,
        external: true,
        mode: 0x00000002,
        fov: 0x3fa78d36,
        rect: LEFT,
        st0: [0x00, 0x00, 0x00, 0x00, 0x00, 0x36, 0x8d, 0xa7, 0xff, 0x3f],
        sw: [0x3800, 0x0000],
        fld: 0x3fa78d36,
        renderer: true,
        order: "MG+S-",
        flags: 0x1a,
        eax: 0x00000005,
        desc: [
            0x00000064, 0x40a00000, 0x442f0000, 0x3f200000, 0x00000000, 0x10001000, 0xc0de0006,
            0xc0de0007, 0xc0de0008, 0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d,
            0xc0de000e, 0x0000000b, 0x0000018a, 0x000000a0, 0x000000a0, 0x00000000, 0x3f800000,
            0xbf000000, 0x3f400000, 0xbf800000, 0x40000000,
        ],
    },
    Vector {
        init: 0x1,
        external: false,
        mode: 0xffffffff,
        fov: 0x7f812345,
        rect: WRAP,
        st0: [0x00, 0x00, 0x00, 0x00, 0x00, 0x45, 0x23, 0xc1, 0xff, 0x7f],
        sw: [0x3801, 0x0001],
        fld: 0x7fc12345,
        renderer: false,
        order: "G",
        flags: 0x0,
        eax: 0x00000000,
        desc: [
            0x00000064, 0x40a00000, 0x442f0000, 0x7fc12345, 0x00000000, 0x22220240, 0xc0de0006,
            0xc0de0007, 0xc0de0008, 0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d,
            0xc0de000e, 0xfffffff0, 0x80000000, 0x00000033, 0xfffffffe, 0x00000000, 0x3f800000,
            0xc0de0015, 0xc0de0016, 0xc0de0017, 0xc0de0018,
        ],
    },
    Vector {
        init: 0x1,
        external: true,
        mode: 0x00000002,
        fov: 0xff812345,
        rect: RIGHT,
        st0: [0x00, 0x00, 0x00, 0x00, 0x00, 0x45, 0x23, 0xc1, 0xff, 0xff],
        sw: [0x3801, 0x0001],
        fld: 0xffc12345,
        renderer: false,
        order: "MG",
        flags: 0x0,
        eax: 0x00000000,
        desc: [
            0x00000064, 0x40a00000, 0x442f0000, 0x3f200000, 0x00000000, 0x10001000, 0xc0de0006,
            0xc0de0007, 0xc0de0008, 0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d,
            0xc0de000e, 0x00000275, 0x0000018a, 0x000000a0, 0x000000a0, 0x00000000, 0x3f800000,
            0xbf000000, 0x3f400000, 0xbf800000, 0x40000000,
        ],
    },
    Vector {
        init: 0x0,
        external: true,
        mode: 0x00000000,
        fov: 0xff812345,
        rect: WRAP,
        st0: [0x00, 0x00, 0x00, 0x00, 0x00, 0x45, 0x23, 0xc1, 0xff, 0xff],
        sw: [0x3801, 0x0001],
        fld: 0xffc12345,
        renderer: true,
        order: "!M!!!G+S-",
        flags: 0xb,
        eax: 0x00000005,
        desc: [
            0x00000064, 0x40a00000, 0x442f0000, 0xffc12345, 0x00000000, 0x10001000, 0xc0de0006,
            0xc0de0007, 0xc0de0008, 0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d,
            0xc0de000e, 0xfffffff0, 0x80000000, 0x00000033, 0xfffffffe, 0x00000000, 0x3f800000,
            0xc0de0015, 0xc0de0016, 0xc0de0017, 0xc0de0018,
        ],
    },
    Vector {
        init: 0x0,
        external: false,
        mode: 0x00000002,
        fov: 0x80000000,
        rect: WRAP,
        st0: [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80],
        sw: [0x3800, 0x0000],
        fld: 0x80000000,
        renderer: true,
        order: "!!!!G+S-",
        flags: 0x1a,
        eax: 0x00000005,
        desc: [
            0x00000064, 0x40a00000, 0x442f0000, 0x3f200000, 0x00000000, 0x22220240, 0xc0de0006,
            0xc0de0007, 0xc0de0008, 0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d,
            0xc0de000e, 0xfffffff0, 0x80000000, 0x00000033, 0xfffffffe, 0x00000000, 0x3f800000,
            0xbf000000, 0x3f400000, 0xbf800000, 0x40000000,
        ],
    },
    Vector {
        init: 0x0,
        external: true,
        mode: 0x00000003,
        fov: 0x00000001,
        rect: LEFT,
        st0: [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x6a, 0x3f],
        sw: [0x3802, 0x0002],
        fld: 0x00000001,
        renderer: false,
        order: "!M!!!G",
        flags: 0x0,
        eax: 0x00000000,
        desc: [
            0x00000064, 0x40a00000, 0x442f0000, 0x00000001, 0x00000000, 0x10001000, 0xc0de0006,
            0xc0de0007, 0xc0de0008, 0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d,
            0xc0de000e, 0x0000000b, 0x0000018a, 0x000000a0, 0x000000a0, 0x00000000, 0x3f800000,
            0xc0de0015, 0xc0de0016, 0xc0de0017, 0xc0de0018,
        ],
    },
    Vector {
        init: 0x0,
        external: false,
        mode: 0x00000002,
        fov: 0x80000001,
        rect: FULL,
        st0: [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x6a, 0xbf],
        sw: [0x3802, 0x0002],
        fld: 0x80000001,
        renderer: false,
        order: "!!!!G",
        flags: 0x0,
        eax: 0x00000000,
        desc: [
            0x00000064, 0x40a00000, 0x442f0000, 0x3f200000, 0x00000000, 0x22220240, 0xc0de0006,
            0xc0de0007, 0xc0de0008, 0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d,
            0xc0de000e, 0x00000000, 0x00000000, 0x00000320, 0x00000258, 0x00000000, 0x3f800000,
            0xbf000000, 0x3f400000, 0xbf800000, 0x40000000,
        ],
    },
];

#[derive(Default)]
struct Probe {
    reports: Vec<u32>,
    order: String,
    refs: u32,
    flags: u32,
    submitted: Option<[u32; 25]>,
}

fn report(probe: &mut Probe, method: u32, args: [u32; 3]) {
    assert_eq!(args, [0x6a3fc, 0x6dc98, 0x6dcac]);
    probe.reports.push(method);
    probe.order.push('!');
}

fn provider(probe: &mut Probe, address: u32, selector: u32, out: &mut u32) -> u32 {
    assert_eq!(address, PROVIDER);
    probe.order.push('M');
    if selector != 0xfe10 {
        *out = 0x10001000;
    }
    0x8965cafe
}

fn initial(v: &Vector) -> BufferingCamera {
    let mut camera = std::array::from_fn(|i| 0xccaa1000 + i as u32);
    camera[0] = 0x10066344;
    camera[1] = 0x10066334;
    camera[2] = 0x1006632c;
    camera[0x288 / 4] = 0x8899aa00 | v.init;
    camera[0x238 / 4] = if v.external { PROVIDER } else { 0 };
    camera
}

fn prepared(v: &Vector) -> BufferingCamera {
    let mut camera = initial(v);
    camera[0x10 / 4..0x20 / 4].copy_from_slice(&v.rect);
    camera[0x230 / 4] = v.mode;
    camera[0x234 / 4] = v.fov;
    camera[0x28c / 4..0x2a0 / 4].copy_from_slice(&WINDOW);
    camera
}

#[test]
fn component_methods_match_original() {
    for (i, v) in VECTORS.iter().enumerate() {
        let mut camera = initial(v);
        let mut probe = Probe::default();
        let mut direct = camera;
        let eax = set_rect_4d740(&mut direct, &v.rect, &mut probe, &mut report);
        assert_eq!(eax, v.rect[3], "case {i}");
        let eax = camera_set_rect_4efa0(&mut camera, &v.rect, &mut probe, &mut report);
        assert_eq!(eax, v.rect[3], "case {i}");
        assert_eq!(camera, direct, "case {i}");
        set_mode_4d780(&mut camera, v.mode, &mut probe, &mut report);
        set_fov_4d7b0(&mut camera, v.fov, &mut probe, &mut report);
        set_window_4d7f0(&mut camera, &WINDOW);

        assert_eq!(camera, prepared(v), "case {i} setter memory");
        let expected_reports = if v.init == 0 {
            &[0x4d740, 0x4d740, 0x4d780, 0x4d7b0][..]
        } else {
            &[]
        };
        assert_eq!(probe.reports, expected_reports, "case {i} setter reports");
        let mut probe = Probe::default();
        let before = camera;
        for selector in [0, 2, 0xfe10, u32::MAX] {
            let mut out = 0xdefa1700;
            let out_address = std::ptr::from_ref(&out);
            let eax = query_matrix_4e3f0(
                &camera,
                BASE,
                selector,
                &mut out,
                &mut probe,
                &mut report,
                |probe, address, actual_selector, out| {
                    assert!(v.external);
                    assert_eq!(actual_selector, selector);
                    assert_eq!(std::ptr::from_ref(out), out_address);
                    assert_eq!(*out, 0xdefa1700);
                    provider(probe, address, actual_selector, out)
                },
            );
            if v.external {
                assert_eq!(eax, MatrixReturn::Provider(0x8965cafe), "case {i}");
                assert_eq!(
                    out,
                    if selector == 0xfe10 {
                        0xdefa1700
                    } else {
                        0x10001000
                    },
                    "case {i}"
                );
            } else {
                assert_eq!(eax, MatrixReturn::Out, "case {i}");
                assert_eq!(out, 0x22220240, "case {i}");
            }
        }
        let rect = rect_4d900(&camera, &mut probe, &mut report);
        assert_eq!(*rect, v.rect, "case {i}");
        assert_eq!(rect.as_ptr(), camera.as_ptr().wrapping_add(0x10 / 4));
        assert_eq!(mode_4d930(&camera, &mut probe, &mut report), v.mode);
        let window = window_4d810(&camera);
        assert_eq!(*window, WINDOW, "case {i}");
        assert_eq!(window.as_ptr(), camera.as_ptr().wrapping_add(0x28c / 4));
        let mut stack = X87Stack::EMPTY;
        fov_4d960(&camera, &mut stack, &mut probe, &mut report);
        assert_eq!(
            probe.order,
            match (v.init == 0, v.external) {
                (true, true) => "!M!M!M!M!!!",
                (true, false) => "!!!!!!!",
                (false, true) => "MMMM",
                (false, false) => "",
            },
            "case {i} getter order"
        );
        let expected_reports = if v.init == 0 {
            &[
                0x4e3f0, 0x4e3f0, 0x4e3f0, 0x4e3f0, 0x4d900, 0x4d930, 0x4d960,
            ][..]
        } else {
            &[]
        };
        assert_eq!(probe.reports, expected_reports, "case {i} getter reports");
        assert_eq!(camera, before, "case {i} getter memory");
    }
}

#[test]
fn fov_getter_preserves_x87_return() {
    for (i, v) in VECTORS.iter().enumerate() {
        let mut stack = X87Stack::EMPTY;
        let mut probe = Probe::default();
        let camera = prepared(v);
        fov_4d960(&camera, &mut stack, &mut probe, &mut report);
        assert_eq!(stack.st[0], v.st0, "case {i} ST(0)");
        assert_eq!(stack.status, v.sw[0], "case {i} FLD SW");
        assert_eq!(stack.fstp_m32(), v.fld, "case {i} FSTP");
        assert_eq!(stack.status, v.sw[1], "case {i} FSTP SW");
        assert_eq!(stack.tags, X87Stack::EMPTY.tags, "case {i} tags");
    }
}

#[test]
fn descriptor_and_order_match_original() {
    for (i, v) in VECTORS.iter().enumerate() {
        let camera = prepared(v);
        let before = camera;
        let mut desc = std::array::from_fn(|i| 0xc0de0000 + i as u32);
        let mut stack = X87Stack::EMPTY;
        let mut probe = Probe {
            refs: 5,
            ..Probe::default()
        };
        let eax = render_4d3d0(
            &camera,
            BASE,
            &mut desc,
            &mut stack,
            &mut probe,
            &mut report,
            |probe, address, selector, out| {
                assert!(v.external);
                assert_eq!(selector, 2);
                assert_eq!(*out, 0xc0de0005);
                provider(probe, address, selector, out)
            },
            |probe| {
                probe.order.push('G');
                if v.renderer {
                    probe.order.push('+');
                    probe.refs += 1;
                    RENDERER
                } else {
                    0
                }
            },
            |probe, renderer, flags, desc, stack| {
                assert_eq!(renderer, RENDERER);
                assert_eq!(probe.refs, 6);
                assert_eq!(stack.status, v.sw[1]);
                assert_eq!(stack.tags, X87Stack::EMPTY.tags);
                probe.order.push('S');
                probe.flags = flags;
                probe.submitted = Some(*desc);
            },
            |probe, renderer| {
                assert_eq!(renderer, RENDERER);
                probe.order.push('-');
                probe.refs -= 1;
                probe.refs
            },
        );
        assert_eq!(eax, v.eax, "case {i} EAX");
        assert_eq!(desc, v.desc, "case {i} descriptor");
        assert_eq!(
            probe.submitted,
            v.renderer.then_some(v.desc),
            "case {i} SetView descriptor"
        );
        assert_eq!(probe.flags, v.flags, "case {i} flags");
        assert_eq!(probe.order, v.order, "case {i} order");
        let expected_reports = if v.init == 0 {
            &[0x4e3f0, 0x4d960, 0x4d900, 0x4d930][..]
        } else {
            &[]
        };
        assert_eq!(probe.reports, expected_reports, "case {i} reports");
        assert_eq!(probe.refs, 5, "case {i} refs");
        assert_eq!(camera, before, "case {i} camera memory");
        assert_eq!(stack.status, v.sw[1], "case {i} x87 status");
        assert_eq!(stack.tags, X87Stack::EMPTY.tags, "case {i} x87 tags");
    }
}

#[test]
fn owner_provider_uses_relative_matrix_address() {
    use crate::terrain::camera::{query_matrix, Camera};
    const MATRIX: [u32; 16] = [
        0xb33bbd2e, 0xbf800000, 0, 0x43fa2492, 0x3f800000, 0xb33bbd2e, 0, 0x443bf497, 0, 0,
        0x3f800000, 0x423d0506, 0, 0, 0, 0x3f800000,
    ];
    // s7d-camera.txt, all three owner vectors.
    for (dirty, v) in [
        (false, &VECTORS[0]),
        (true, &VECTORS[1]),
        (true, &VECTORS[2]),
    ] {
        let mut owner: Camera = [0; 0x1a4 / 4];
        owner[0] = 0x100665b4;
        owner[1] = 0x10066558;
        owner[0x134 / 4] = 0x10066550;
        owner[0x198 / 4] = BASE + 8;
        owner[0x19c / 4] = BASE;
        owner[0x10 / 4] = u32::MAX;
        let owner_base = 0x33330000;
        owner[0x120 / 4] = if dirty { 0x80000001 } else { 0 };
        let index = if dirty { 0x20 / 4 } else { 0x60 / 4 };
        owner[index..index + 16].copy_from_slice(&MATRIX);
        let mut expected = owner;
        expected[0x120 / 4] = 0;
        expected[0x60 / 4..0xa0 / 4].copy_from_slice(&MATRIX);
        let mut component = prepared(v);
        component[0x10 / 4..0x20 / 4].copy_from_slice(if dirty { &RIGHT } else { &FULL });
        component[3] = owner_base;
        component[0x238 / 4] = owner_base + 4;
        component[0x23c / 4] = owner_base;
        component[0x288 / 4] = 0x8899aa01;
        let mut out = 0;
        let before = component;
        let eax = query_matrix_4e3f0(
            &component,
            BASE,
            2,
            &mut out,
            &mut owner,
            &mut |_, _, _| panic!("unexpected initialization error"),
            |owner, address, selector, out| {
                assert_eq!(address, owner_base + 4);
                *out = owner_base + query_matrix(owner, selector).unwrap();
                0
            },
        );
        assert_eq!(out, owner_base + 0x60);
        assert_eq!(eax, MatrixReturn::Provider(0));
        assert_eq!(owner, expected);
        assert_eq!(component, before);
    }
}
