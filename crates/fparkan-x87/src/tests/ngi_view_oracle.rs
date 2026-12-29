//! Ngi32.dll renderer SetView 0x7170 (vtable slot +0x64) and the camera
//! basis 0x9500 against the original on the `ngiconstruct` ABI
//! (tools/oracle/ngi_construct.inl). This is a child module of
//! `ngi_construct_oracle` and shares its packet builder [`V`], its logging
//! fake [`Fake`] and the packet layout.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The renderer is a heap block at `THIS` whose camera basis pointer +0x840
//! is `THIS + 0x850`, as the constructor sets it; the view descriptor, the
//! three vectors of 0x9500 and the camera matrix descriptor +0x14 points to
//! are in the arena (the matrix also as a heap block, which the port reads).
//! SetViewport and SetTransform log their payload (the D3DVIEWPORT7, the 16
//! matrix words), so the projection 0x7030 and the view matrix 0x9450 the
//! two functions run are compared through the log. The x87 image (stale
//! registers, sticky flags, TOP) goes in and comes out of every call.
//!
//! The vectors take every conditional jump of the two functions (29 in
//! 0x7170, one in 0x9500) both ways in the original (checked by
//! single-stepping the original over all vectors); no direction is
//! unreachable.
//! Values come from the AutoDemo capture (flags 0xb, 9, 8; near/far 5/700,
//! 0.5/700, 700/50000, 0.05/10; the three field-of-view words; the full
//! 800x600 viewport and the 160x160 insets; the four depth ranges) and from
//! the edges of each compare: equal, unequal, QNaN, SNaN and -0.0 against
//! +0.0.
//!
//! As in `ngi_construct_oracle`, `VIEW_CAPTURED` holds the original's EAX,
//! log hash and the packet words it changed; the normal test runs the port
//! on every vector and compares, the ignored tests re-run the original.
//! Both functions include the machine EAX in the comparison.

use super::*;
use crate::ngi32::view::{camera_basis_9500, set_view_7170};

const VIEW_FUNCTIONS: [u32; 2] = [0x7170, 0x9500];

const DESC: u32 = ARENA + 0x1000;
const SOURCE: u32 = ARENA + 0x1100;
const POINTS: u32 = ARENA + 0x1200;
const BASIS: u32 = THIS + 0x850;
const SET_TRANSFORM: u32 = key(DEVICE, 0x2c);
const SET_VIEWPORT: u32 = key(DEVICE, 0x34);

const QNAN: u32 = 0x7fc0_0000;
const QNAN_PAYLOAD: u32 = 0xffc1_2345;
const SNAN: u32 = 0x7f80_0001;
const SNAN_NEGATIVE: u32 = 0xff81_2345;
const NEG_ZERO: u32 = 0x8000_0000;
const DENORMAL: u32 = 0x0000_0001;
const INFINITY: u32 = 0x7f80_0000;

fn f(x: f32) -> u32 {
    x.to_bits()
}

/// The `N` dwords at `address` of the packet's arena.
fn words<const N: usize>(w: &[u32], address: u32) -> [u32; N] {
    let at = arena_index(address);
    w[at..at + N].try_into().unwrap()
}

/// The port on one vector: the packet as the harness would return it.
fn run_view(v: &V) -> Vec<u32> {
    let mut w = v.w.clone();
    let rva = w[RVA];
    let mut globals = Globals {
        hresult: w[G_HRESULT],
        driver_ptr: w[G_DRIVER],
        draw: w[G_DRAW],
        device: w[G_DEVICE],
        window: w[G_WINDOW],
    };
    let data = data_of(&w);
    let mut heap = Heap::default();
    for &(address, bytes) in &v.blocks {
        let at = arena_index(address);
        heap.blocks
            .insert(address, w[at..at + bytes.div_ceil(4) as usize].to_vec());
    }
    let mut fake = Fake::new(&w);
    let mut mxcsr = w[MXCSR];
    let mut x87 = X87Stack {
        status: w[STATUS] as u16,
        tags: w[TAGS] as u16,
        st: std::array::from_fn(|k| {
            let bytes = to_bytes(&w[ST..ST + 20]);
            bytes[10 * k..10 * k + 10].try_into().unwrap()
        }),
    };
    let (ecx, edx) = (w[ECX], w[EDX]);
    let a: [u32; 8] = w[ARGS..ARGS + 8].try_into().unwrap();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut renderer = load_renderer(&heap, ecx, rva);
        let eax = match rva {
            0x7170 => {
                let desc: [u32; 25] = words(&w, a[0]);
                set_view_7170(
                    &mut x87,
                    &mut renderer,
                    &mut globals,
                    &data,
                    &heap,
                    &mut fake,
                    ecx,
                    &mut mxcsr,
                    edx,
                    &desc,
                )
            }
            0x9500 => camera_basis_9500(
                &mut x87,
                &mut renderer,
                &mut globals,
                &mut fake,
                ecx,
                &words(&w, a[0]),
                &words(&w, a[1]),
                &words(&w, a[2]),
            ),
            _ => panic!("no view function at RVA {rva:#x}"),
        };
        store_renderer(&mut heap, ecx, &renderer, rva);
        eax
    }));
    w[G_HRESULT] = globals.hresult;
    w[G_DEVICE] = globals.device;
    for (&start, words) in &heap.blocks {
        let at = arena_index(start);
        w[at..at + words.len()].copy_from_slice(words);
    }
    match result {
        Ok(eax) => {
            w[EAX] = eax;
            w[MXCSR] = mxcsr;
            w[STATUS] = u32::from(x87.status);
            w[TAGS] = u32::from(x87.tags);
            let bytes: Vec<u8> = x87.st.concat();
            w[ST..ST + 20].copy_from_slice(&read_words(&bytes));
        }
        Err(payload) => w[FAULT] = outcome(payload.as_ref()).0,
    }
    w[CALLS] = fake.calls;
    w[LOG_USED] = fake.log.len() as u32;
    w[LOG..LOG + fake.log.len()].copy_from_slice(&fake.log);
    w
}

/// The words below the log that differ: (word, port, original).
fn view_differences(port: &[u32], original: &[u32]) -> Vec<(usize, u32, u32)> {
    port[..LOG]
        .iter()
        .zip(&original[..LOG])
        .enumerate()
        .filter(|&(_, (p, o))| p != o)
        .map(|(at, (&p, &o))| (at, p, o))
        .collect()
}

// ---------------------------------------------------------------------------
// Vectors.

/// An 80-bit register image: mantissa, sign and exponent.
fn ext(mantissa: u64, sign_exponent: u16) -> [u8; 10] {
    let mut r = [0; 10];
    r[..8].copy_from_slice(&mantissa.to_le_bytes());
    r[8..].copy_from_slice(&sign_exponent.to_le_bytes());
    r
}

/// The incoming x87 state: two valid registers (1.5 and -3.0, TOP 6), stale
/// patterns in the six empty ones, sticky IE and C3, C2, C0 set.
fn stale(v: V) -> V {
    let mut regs = Vec::new();
    regs.extend(ext(0xc000_0000_0000_0000, 0x3fff));
    regs.extend(ext(0xc000_0000_0000_0000, 0xc000));
    for k in 0..6_u64 {
        regs.extend(ext(0x0123_4567_89ab_cdef ^ (k << 60), 0x4abc + k as u16));
    }
    let mut v = v.set(STATUS, (6 << 11) | 0x4501).set(TAGS, 0x0fff);
    v.w[ST..ST + 20].copy_from_slice(&read_words(&regs));
    v
}

/// A full x87 stack (all eight registers valid, TOP 0): the first FLD
/// overflows.
fn full(v: V) -> V {
    let mut regs = Vec::new();
    for k in 0..8_u16 {
        regs.extend(ext(0x8000_0000_0000_0000 | u64::from(k), 0x3fff + k));
    }
    let mut v = v.set(STATUS, 0).set(TAGS, 0);
    v.w[ST..ST + 20].copy_from_slice(&read_words(&regs));
    v
}

/// The camera view the AutoDemo camera sets (flags 0xb): near 5, far 700,
/// field of view 0x3f851eb8, 800x600 at 0, 0, depth 0..1.
fn live() -> [u32; 25] {
    let mut d = [0; 25];
    d[0] = 100;
    d[1] = f(5.0);
    d[2] = f(700.0);
    d[3] = 0x3f85_1eb8;
    d[6..9].copy_from_slice(&[f(1520.25), f(-36.5), f(2210.0)]);
    d[9..12].copy_from_slice(&[f(0.6), f(0.0), f(0.8)]);
    d[12..15].copy_from_slice(&[f(0.0), f(1.0), f(0.0)]);
    d[15..19].copy_from_slice(&[0, 0, 800, 600]);
    d[19] = f(0.0);
    d[20] = f(1.0);
    d[21..25].copy_from_slice(&[f(-0.4), f(0.4), f(0.3), f(-0.3)]);
    d
}

/// The renderer fields that hold the view `d` (nothing changes), with the
/// perspective byte +0x118 = `mode`.
fn holding(d: &[u32; 25], mode: u32) -> Vec<(u32, u32)> {
    let mut r = vec![
        (0x18, d[15]),
        (0x1c, d[16]),
        (0x20, d[15].wrapping_add(d[17])),
        (0x24, d[16].wrapping_add(d[18])),
        (0x28, 800),
        (0x2c, 600),
        (0x30, d[19]),
        (0x34, d[20]),
        (0x38, d[1]),
        (0x3c, d[2]),
        (0x40, d[21]),
        (0x44, d[22]),
        (0x48, d[23]),
        (0x4c, d[24]),
        (0x50, d[3]),
        (0x54, d[3]),
        (0x58, 0x3c23_d70a),
        (0x118, mode),
        (0x840, BASIS),
    ];
    // Identity basis without word 11 (the constructor's), and a world
    // pointer word after it.
    for k in 0..16 {
        let one = matches!(k, 0 | 5 | 10 | 15);
        r.push((0x850 + 4 * k, if one { 0x3f80_0000 } else { 0 }));
    }
    r
}

/// A SetView call: `flags`, descriptor `d`, renderer `fields`, the device
/// present or not. SetViewport answers 0x11, the SetTransform calls 0x22,
/// 0x33, 0x44 in order, so .data 0x3a464 shows the last call made.
fn view(flags: u32, d: &[u32; 25], fields: &[(u32, u32)], device: bool) -> V {
    V::new(0x7170)
        .ecx(THIS)
        .edx(flags)
        .args(&[DESC])
        .renderer(fields)
        .mem(DESC, d)
        .set(G_DEVICE, if device { obj(DEVICE, 0) } else { 0 })
        .set(G_HRESULT, 0x1234_5678)
        .on(SET_VIEWPORT, 0, 0x11, &[])
        .on(SET_TRANSFORM, 0, 0x22, &[])
        .on(SET_TRANSFORM, 1, 0x33, &[])
        .on(SET_TRANSFORM, 2, 0x44, &[])
}

/// `view` with the camera matrix `m` at descriptor +0x14.
fn with_matrix(flags: u32, d: &[u32; 25], fields: &[(u32, u32)], device: bool, m: &[u32; 16]) -> V {
    let mut d = *d;
    d[5] = SOURCE;
    view(flags, &d, fields, device)
        .mem(SOURCE, m)
        .block(SOURCE, 0x40)
}

fn identity() -> [u32; 16] {
    std::array::from_fn(|k| {
        if matches!(k, 0 | 5 | 10 | 15) {
            0x3f80_0000
        } else {
            0
        }
    })
}

/// The AutoDemo camera matrix shape: a rotation about Y and a position.
fn camera_matrix() -> [u32; 16] {
    [
        f(0.8),
        f(0.0),
        f(-0.6),
        f(1520.25),
        f(0.0),
        f(1.0),
        f(0.0),
        f(-36.5),
        f(0.6),
        f(0.0),
        f(0.8),
        f(2210.0),
        f(0.0),
        f(0.0),
        f(0.0),
        f(1.0),
    ]
}

/// Replaces field `offset` of `fields`.
fn with(fields: &[(u32, u32)], offset: u32, value: u32) -> Vec<(u32, u32)> {
    fields
        .iter()
        .map(|&(o, v)| (o, if o == offset { value } else { v }))
        .collect()
}

/// The edge pairs of one float compare: (renderer, descriptor).
fn compare_edges(value: u32) -> Vec<(u32, u32)> {
    vec![
        (value, value),
        (value, value ^ 1),
        (value ^ 1, value),
        (QNAN, QNAN),
        (value, QNAN_PAYLOAD),
        (QNAN, value),
        (SNAN, value),
        (value, SNAN_NEGATIVE),
        (0, NEG_ZERO),
        (NEG_ZERO, 0),
        (INFINITY, INFINITY),
    ]
}

fn set_view_vectors() -> Vec<V> {
    let d = live();
    let same = holding(&d, 1);
    let mut out = Vec::new();

    // Every combination of the flag bits 3, 4, 2, 0, 1 and 28 on a renderer
    // that holds the view, and on one where every part differs (viewport,
    // depth range, planes, window, camera matrix).
    let mut other = d;
    other[15..21].copy_from_slice(&[0x275, 0x18a, 160, 160, f(0.1), f(0.99)]);
    other[1..4].copy_from_slice(&[f(0.5), f(700.0), 0x3fa6_6666]);
    other[21..25].copy_from_slice(&[f(-0.5), f(0.5), f(0.375), f(-0.375)]);
    for k in 0..64_u32 {
        let flags = [8, 0x10, 4, 1, 2, 0x1000_0000]
            .iter()
            .enumerate()
            .filter(|&(bit, _)| k >> bit & 1 != 0)
            .fold(0, |acc, (_, &flag)| acc | flag);
        out.push(with_matrix(flags, &d, &same, true, &identity()));
        out.push(with_matrix(flags, &other, &same, true, &camera_matrix()));
    }

    // The live calls: the camera (0xb), the layers (9) and the epilogues (8).
    for (flags, near, far, fov, rect, depth) in [
        (0xb, 5.0, 700.0, 0x3f85_1eb8, [0, 0, 800, 600], [0.0, 1.0]),
        (9, 0.5, 700.0, 0x3fa6_6666, [0, 0, 800, 600], [0.1, 0.99]),
        (9, 700.0, 50000.0, 0x3fa7_8d36, [0, 0, 800, 600], [1.0, 1.0]),
        (9, 0.05, 10.0, 0x3fa6_6666, [0, 0, 800, 600], [0.0, 0.1]),
        (
            8,
            5.0,
            700.0,
            0x3f85_1eb8,
            [0x275, 0x18a, 160, 160],
            [0.0, 1.0],
        ),
        (
            8,
            5.0,
            700.0,
            0x3f85_1eb8,
            [0xb, 0x18a, 160, 160],
            [0.0, 1.0],
        ),
    ] {
        let mut v = d;
        v[1..4].copy_from_slice(&[f(near), f(far), fov]);
        v[15..19].copy_from_slice(&rect);
        v[19..21].copy_from_slice(&[f(depth[0]), f(depth[1])]);
        out.push(with_matrix(flags, &v, &same, true, &camera_matrix()));
        out.push(with_matrix(
            flags,
            &v,
            &holding(&v, 1),
            true,
            &camera_matrix(),
        ));
    }

    // Viewport (flag 8): each integer field differs alone, the two depth
    // compares over their edges, the device null, bit 28 with an unchanged
    // viewport, and a viewport whose right edge wraps.
    for (at, value) in [(17, 801), (18, 599), (15, 1), (16, u32::MAX)] {
        let mut v = d;
        v[at] = value;
        out.push(view(8, &v, &same, true));
        out.push(view(8, &v, &same, false));
    }
    for slot in [0x30_u32, 0x34] {
        for (r, value) in compare_edges(f(0.25)) {
            let mut v = d;
            v[19 + (slot as usize - 0x30) / 4] = value;
            out.push(stale(view(8, &v, &with(&same, slot, r), true)));
        }
    }
    out.push(view(0x1000_0008, &d, &same, true));
    out.push(view(0x1000_0008, &d, &same, false));
    let mut wrap = d;
    wrap[15..19].copy_from_slice(&[0x7fff_fff0, 0x8000_0000, 0x20, 0xffff_fff0]);
    out.push(view(8, &wrap, &same, true));
    let mut snan = d;
    snan[19..21].copy_from_slice(&[SNAN, SNAN_NEGATIVE]);
    out.push(stale(view(8, &snan, &with(&same, 0x18, 3), true)));
    out.push(full(view(8, &snan, &with(&same, 0x18, 3), true)));
    out.push(view(8, &snan, &with(&same, 0x18, 3), false));
    let mut tiny = d;
    tiny[19..21].copy_from_slice(&[DENORMAL, NEG_ZERO]);
    out.push(stale(view(8, &tiny, &same, true)));

    // Planes (flag 1): each of the three compares over its edges, with the
    // ones before it equal; bit 28 with all equal.
    for (slot, at) in [(0x3c_u32, 2_usize), (0x38, 1), (0x54, 3)] {
        for (r, value) in compare_edges(d[at]) {
            let mut v = d;
            v[at] = value;
            out.push(stale(view(1, &v, &with(&same, slot, r), true)));
        }
    }
    out.push(view(0x1000_0001, &d, &same, true));
    out.push(view(0x1000_0001, &d, &same, false));
    out.push(view(1, &d, &same, false));
    let mut planes = d;
    planes[1..4].copy_from_slice(&[f(0.05), f(10.0), 0x3fa7_8d36]);
    out.push(view(1, &planes, &same, false));
    out.push(view(1, &planes, &holding(&d, 0), true));

    // Window (flag 0x10): each of the seven compares over its edges, with
    // the ones before it equal; the window-mode projection.
    for (slot, at) in [
        (0x40_u32, 21_usize),
        (0x44, 22),
        (0x48, 23),
        (0x4c, 24),
        (0x50, 3),
        (0x3c, 2),
        (0x38, 1),
    ] {
        for (r, value) in compare_edges(d[at]) {
            let mut v = d;
            v[at] = value;
            let mut fields = with(&same, slot, r);
            // +0x50 and +0x54 both hold descriptor +0xc.
            if at == 3 {
                fields = with(&fields, 0x54, value);
            }
            out.push(stale(view(0x10, &v, &fields, true)));
        }
    }
    let mut window = d;
    window[21..25].copy_from_slice(&[f(-0.5), f(0.5), f(0.375), f(-0.375)]);
    out.push(view(0x10, &window, &same, false));
    out.push(view(0x10, &window, &holding(&d, 0), true));
    out.push(view(0x11, &window, &same, true));
    out.push(view(0x10, &d, &same, false));
    out.push(view(0x1000_0010, &d, &same, false));
    out.push(full(view(0x1000_0010, &d, &holding(&d, 0), true)));

    // Camera matrix (flag 2): no matrix; equal; -0.0 against +0.0 (equal to
    // CMPNEQPS); a difference in each row alone; a QNaN in both; an SNaN; a
    // denormal, also under DAZ; the device null.
    out.push(view(2, &d, &same, true));
    out.push(view(0x1000_0000, &d, &same, true));
    out.push(with_matrix(2, &d, &same, true, &identity()));
    let mut m = identity();
    m[1] = NEG_ZERO;
    out.push(with_matrix(2, &d, &same, true, &m));
    for (k, value) in [
        (0, f(0.5)),
        (6, f(0.5)),
        (9, f(0.5)),
        (15, f(2.0)),
        (12, NEG_ZERO ^ 1),
    ] {
        let mut m = identity();
        m[k] = value;
        out.push(stale(with_matrix(2, &d, &same, true, &m)));
    }
    let mut both = with(&same, 0x850 + 4 * 7, QNAN);
    both = with(&both, 0x850 + 4 * 11, 0);
    let mut m = identity();
    m[7] = QNAN;
    out.push(with_matrix(2, &d, &both, true, &m));
    let mut m = identity();
    m[13] = SNAN;
    out.push(with_matrix(2, &d, &same, true, &m));
    let mut m = identity();
    m[14] = DENORMAL;
    out.push(with_matrix(2, &d, &same, true, &m));
    out.push(with_matrix(2, &d, &same, true, &m).set(MXCSR, 0x9fc0));
    out.push(with_matrix(2, &d, &same, false, &camera_matrix()));
    out.push(full(with_matrix(2, &d, &same, true, &camera_matrix())));

    // Camera basis (flag 4) through SetView.
    let mut basis = d;
    basis[6..15].copy_from_slice(&[
        QNAN,
        SNAN,
        f(1e30),
        f(1e30),
        f(1e-30),
        NEG_ZERO,
        f(1e30),
        f(1e-30),
        DENORMAL,
    ]);
    out.push(stale(view(4, &basis, &same, true)));
    out.push(view(4, &d, &same, false));
    out
}

/// A camera basis call with a, b, c at `POINTS`.
fn basis(a: [u32; 3], b: [u32; 3], c: [u32; 3], device: bool) -> V {
    let d = live();
    V::new(0x9500)
        .ecx(THIS)
        .args(&[POINTS, POINTS + 0x10, POINTS + 0x20])
        .renderer(&holding(&d, 1))
        .mem(POINTS, &a)
        .mem(POINTS + 0x10, &b)
        .mem(POINTS + 0x20, &c)
        .set(G_DEVICE, if device { obj(DEVICE, 0) } else { 0 })
        .set(G_HRESULT, 0x1234_5678)
        .on(SET_TRANSFORM, 0, 0x8876_0001, &[])
}

fn basis_vectors() -> Vec<V> {
    let live = [f(1520.25), f(-36.5), f(2210.0)];
    let forward = [f(0.6), f(0.0), f(0.8)];
    let up = [f(0.0), f(1.0), f(0.0)];
    vec![
        basis(live, forward, up, true),
        basis(live, forward, up, false),
        stale(basis(
            live,
            [f(0.1), f(0.7), f(-0.3)],
            [f(0.3), f(0.2), f(0.9)],
            true,
        )),
        full(basis(live, forward, up, true)),
        // Invalid (inf * 0, SNaN), overflow, underflow and -0.0 results.
        stale(basis(
            [QNAN, SNAN, INFINITY],
            [INFINITY, f(0.0), f(1e30)],
            [f(0.0), SNAN_NEGATIVE, f(1e30)],
            true,
        )),
        basis(
            [NEG_ZERO, 0, DENORMAL],
            [f(1e-30), NEG_ZERO, f(-1e-30)],
            [NEG_ZERO, f(1e-30), 0],
            true,
        ),
        basis(
            [f(-1.0), f(2.0), f(3.0)],
            [f(1.0 / 3.0), f(2.0 / 3.0), f(0.1)],
            [f(0.7), f(1.0 / 7.0), f(0.2)],
            false,
        ),
    ]
}

// A live-style update which reaches SetViewport, PROJECTION, VIEW from the
// matrix, and VIEW from the basis in that order. Device failures do not stop
// the following calls. Override each reply independently, including S_FALSE.
fn view_device_replies() -> Vec<V> {
    let d = live();
    let fields = holding(&d, 1);
    let replies = [
        [0, 0, 0, 0],
        [0x8876_0001, 0, 0, 0],
        [0, 0x8876_0002, 0, 0],
        [0, 0, 0x8876_0003, 0],
        [0, 0, 0, 0x8876_0004],
        [0x8876_0001, 0x8876_0002, 0x8876_0003, 0x8876_0004],
        [1, 1, 1, 1],
    ];
    replies
        .into_iter()
        .map(|r| {
            with_matrix(0x1000_000f, &d, &fields, true, &camera_matrix())
                .on(SET_VIEWPORT, 0, r[0], &[])
                .on(SET_TRANSFORM, 0, r[1], &[])
                .on(SET_TRANSFORM, 1, r[2], &[])
                .on(SET_TRANSFORM, 2, r[3], &[])
        })
        .collect()
}

#[test]
fn view_device_failures_preserve_call_order() {
    let replies = [0, 0, 0, 0, 0x8876_0004, 0x8876_0004, 1];
    for (case, input) in view_device_replies().iter().enumerate() {
        let output = run_view(input);
        assert_eq!(output[FAULT], 0, "case {case}");
        assert_eq!(output[CALLS], 4, "case {case}");
        assert_eq!(output[EAX], replies[case], "case {case}");
        assert_eq!(output[G_HRESULT], replies[case], "case {case}");
        let mut at = LOG;
        for (key, kind, payload) in [
            (SET_VIEWPORT, 1, 6),
            (SET_TRANSFORM, 3, 16),
            (SET_TRANSFORM, 2, 16),
            (SET_TRANSFORM, 2, 16),
        ] {
            assert_eq!(output[at], key, "case {case} call {at}");
            assert_eq!(output[at + 1], obj(DEVICE, 0), "case {case} device");
            assert_eq!(output[at + 2], kind, "case {case} kind");
            assert_eq!(output[at + HEADER - 1], payload, "case {case} payload");
            at += HEADER + payload as usize;
        }
        assert_eq!(at - LOG, output[LOG_USED] as usize, "case {case}");
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn view_device_failures_match_original() {
    let inputs = view_device_replies();
    let packets: Vec<_> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
    let results = original_view(0x7170, &packets);
    assert_eq!(results.len(), inputs.len());
    for (case, (input, result)) in inputs.iter().zip(&results).enumerate() {
        compare_view_native(&run_view(input), result, &format!("device replies {case}"));
    }
}

fn view_vectors(rva: u32) -> Vec<V> {
    match rva {
        0x7170 => set_view_vectors(),
        0x9500 => basis_vectors(),
        _ => Vec::new(),
    }
}

/// The original's results, 64 packets per harness process (a process with
/// all of them in memory has the arena address taken).
fn original_view(rva: u32, packets: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    packets
        .chunks(64)
        .flat_map(|chunk| original_results("Ngi32.dll", rva, MEMORY, "ngiconstruct", chunk))
        .collect()
}

/// The main view uses the captured 1280x1024 camera and the 0.5/700
/// planes. The shifted window comes from the independent 0x7030 vector in
/// ngi_matrix.rs. No captured Terrain call is known to select that window.
fn shifted_main_view() -> V {
    let mut main = live();
    main[1] = 0x3f00_0000;
    main[15..19].copy_from_slice(&[0, 0, 1280, 1024]);
    main[19..21].copy_from_slice(&[0x3dcc_cccd, 0x3f7d_70a4]);
    main[21..25].fill(0);
    let mut fields = holding(&main, 1);
    fields = with(&fields, 0x28, 1280);
    fields = with(&fields, 0x2c, 1024);
    // The window distance remains at its constructor value in perspective
    // mode. The reciprocal comes from the preceding 0x7030 call.
    fields = with(&fields, 0x50, 0x3f80_0000);
    fields = with(&fields, 0x58, 0x3abb_3ee7);
    // Guard the three bytes adjacent to the mode byte.
    fields = with(&fields, 0x118, 0xa5b6_c701);
    #[rustfmt::skip]
    let camera = [
        0xb33b_bd2e,
        0xbf80_0000,
        0,
        0x43fa_2492,
        0x3f80_0000,
        0xb33b_bd2e,
        0,
        0x443b_f497,
        0x8000_0000,
        0,
        0x3f80_0000,
        0x423d_0506,
        0,
        0,
        0,
        0x3f80_0000,
    ];
    for (i, &word) in camera.iter().enumerate() {
        fields = with(&fields, 0x850 + 4 * i as u32, word);
    }
    fields.extend([(0, RENDERER_VTABLE), (4, 1)]);
    let mut shifted = main;
    shifted[3] = 0x420c_0000;
    shifted[21..25].copy_from_slice(&[0xc39c_3adc, 0xc2fd_cf91, 0x43e4_a7ac, 0x438c_d694]);
    stale(view(0x10, &shifted, &fields, true))
}

/// Prepare a second call with the first call's renderer, globals and x87
/// state. The harness requires a fresh output area and a fresh call log.
fn next_shifted_view(input: &V, after: &[u32]) -> V {
    let mut next = input.clone();
    next.w.copy_from_slice(after);
    for at in [EAX, FAULT, CALLS, LOG_USED] {
        next.w[at] = 0;
    }
    next.w[LOG..LOG + LOG_WORDS].fill(0);
    next
}

#[test]
fn view_shifted_main_transition() {
    let input = shifted_main_view();
    let first = run_view(&input);
    assert_eq!(first[FAULT], 0);
    assert_eq!(first[EAX], 0x22);
    assert_eq!(first[G_HRESULT], 0x22);
    assert_eq!(first[CALLS], 1);
    assert_eq!(first[LOG_USED], (HEADER + 16) as u32);
    assert_eq!(
        &first[LOG..LOG + HEADER],
        &[SET_TRANSFORM, obj(DEVICE, 0), 3, 1, 0, 0, 0, 0, 0, 16],
    );
    // Native 0x7030 shifted-window vector, expanded to all sixteen words.
    assert_eq!(
        &first[LOG + HEADER..LOG + HEADER + 16],
        &[
            0x3e1c_be22,
            0,
            0,
            0,
            0,
            0x3e7e_79f7,
            0,
            0,
            0xbebb_a781,
            0xbdca_9a95,
            0x3f80_176c,
            0x3f80_0000,
            0,
            0,
            0xbf00_176c,
            0,
        ],
    );
    let mut renderer = words::<{ RENDERER_BYTES as usize / 4 }>(&input.w, THIS);
    renderer[0x40 / 4..=0x50 / 4].copy_from_slice(&[
        0xc39c_3adc,
        0xc2fd_cf91,
        0x43e4_a7ac,
        0x438c_d694,
        0x420c_0000,
    ]);
    renderer[0x118 / 4] = 0xa5b6_c700;
    renderer[0x58 / 4] = 0x3abb_3ee7;
    assert_eq!(
        words::<{ RENDERER_BYTES as usize / 4 }>(&first, THIS),
        renderer
    );
    let mut globals = input.w[DATA..d(0x3a4a0)].to_vec();
    globals[G_HRESULT - DATA] = 0x22;
    assert_eq!(&first[DATA..d(0x3a4a0)], globals);
    // Captured x87 image after the native 0x7170 call, including stale STs.
    assert_eq!(
        [first[CONTROL], first[STATUS], first[TAGS], first[MXCSR]],
        [0x7f, 0x3021, 0x0fff, 0x1f80]
    );
    assert_eq!(
        &first[ST..ST + 20],
        &[
            0x0000_0000,
            0xc000_0000,
            0x0000_3fff,
            0x0000_0000,
            0xc000_c000,
            0x89ab_cdef,
            0x0123_4567,
            0xcdef_4abc,
            0x4567_89ab,
            0x4abd_1123,
            0x89ab_cdef,
            0x2123_4567,
            0xcdef_4abe,
            0x4567_89ab,
            0x4abf_3123,
            0x0000_0000,
            0xca9a_9500,
            0x0000_bffb,
            0x6c00_0000,
            0xbffe_8017,
        ],
    );

    let repeated = run_view(&next_shifted_view(&input, &first));
    assert_eq!(repeated[FAULT], 0);
    assert_eq!(repeated[EAX], 0x7021);
    assert_eq!(repeated[CALLS], 0);
    assert_eq!(repeated[LOG_USED], 0);
    assert_eq!(&repeated[DATA..d(0x3a4a0)], &first[DATA..d(0x3a4a0)]);
    assert_eq!(
        words::<{ RENDERER_BYTES as usize / 4 }>(&repeated, THIS),
        words::<{ RENDERER_BYTES as usize / 4 }>(&first, THIS),
    );
    assert_eq!(
        [
            repeated[CONTROL],
            repeated[STATUS],
            repeated[TAGS],
            repeated[MXCSR]
        ],
        [0x7f, 0x7021, 0x0fff, 0x1f80]
    );
    assert_eq!(&repeated[ST..ST + 18], &first[ST..ST + 18]);
    assert_eq!(&repeated[ST + 18..ST + 20], &[0, 0x3ffe_8000]);
}

/// Compare the complete packet, including unused log words and stale x87
/// registers. Return the native state for a subsequent call.
fn compare_view_native(port: &[u32], (eax, output): &(u32, Vec<u8>), label: &str) -> Vec<u32> {
    let mut original = read_words(output);
    original[EAX] = *eax;
    assert_eq!(port.len(), original.len(), "{label} packet length");
    if let Some((at, (&p, &o))) = port
        .iter()
        .zip(&original)
        .enumerate()
        .find(|(_, (p, o))| p != o)
    {
        panic!("{label}, word {at}: port {p:#010x}, original {o:#010x}");
    }
    original
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn view_shifted_main_transition_matches_original() {
    let input = shifted_main_view();
    let mut native_input = input.clone();
    let mut port_input = input;
    for stage in 0..2 {
        let results = original_view(0x7170, &[to_bytes(&native_input.w)]);
        assert_eq!(results.len(), 1, "stage {stage} result count");
        let port = run_view(&port_input);
        let original = compare_view_native(&port, &results[0], &format!("stage {stage}"));
        native_input = next_shifted_view(&native_input, &original);
        port_input = next_shifted_view(&port_input, &port);
    }
}

/// R5_CONTEXT records the water fields and camera at
/// target/captures/r1/constructor/r5-terrain-context-native.log:1724,6351.
/// The sky near/far and viewport are from packets at 5290 and 9893. Its
/// window, camera and FOV are synthetic reuse of the measured water values.
/// Viewport depth 0..1, initial +0x58 and the empty x87 stack are synthetic.
fn r5_mode_zero_view(sky: bool) -> V {
    let mut desc = live();
    desc[1..4].copy_from_slice(if sky {
        &[0x442f_0000, 0x4743_5000, 0x3fa6_6666]
    } else {
        &[0x3f00_0000, 0x442f_0000, 0x3fa6_6666]
    });
    desc[15..21].copy_from_slice(&[0, 0, 512, 512, 0, 0x3f80_0000]);
    desc[21..25].copy_from_slice(&[0xc39c_3adc, 0xc2fd_cf90, 0x43e4_a7ac, 0x438c_d694]);
    let mut fields = holding(&desc, 0);
    for (offset, value) in [
        (0x20, 511),
        (0x28, 512),
        (0x2c, 512),
        (0x50, 0x420c_0000),
        (0x58, 0x3abb_3ee7),
    ] {
        fields = with(&fields, offset, value);
    }
    #[rustfmt::skip]
    let camera = [
        0, 0, 0x3f80_0000, 0x449e_c5c6,
        0, 0x3f80_0000, 0x3400_0000, 0x4471_5257,
        0x3f80_0000, 0, 0, 0x42e6_0000,
        0, 0, 0, 0x3f80_0000,
    ];
    for (i, &word) in camera.iter().enumerate() {
        fields = with(&fields, 0x850 + 4 * i as u32, word);
    }
    // Synthetic 511 -> 512 resize forces 0x7030 while retaining mode 0.
    view(8, &desc, &fields, true)
}

#[test]
fn view_r5_mode_zero() {
    for sky in [false, true] {
        let input = r5_mode_zero_view(sky);
        let port = run_view(&input);
        assert_eq!(port[FAULT], 0, "sky {sky}");
        assert_eq!(
            [port[EAX], port[G_HRESULT], port[CALLS], port[LOG_USED]],
            [0x22, 0x22, 2, 42],
            "sky {sky}"
        );
        assert_eq!(
            [port[CONTROL], port[STATUS], port[TAGS], port[MXCSR]],
            [0x7f, 0x20, 0xffff, 0x1f80],
            "sky {sky}"
        );
        // Full PROJECTION payload from the native 0x7170 calls.
        #[rustfmt::skip]
        let log = [
            SET_VIEWPORT, obj(DEVICE, 0), 1, 0, 0, 0, 0, 0, 0, 6,
            0, 0, 512, 512, 0, 0x3f80_0000,
            SET_TRANSFORM, obj(DEVICE, 0), 3, 1, 0, 0, 0, 0, 0, 16,
            0x3e1c_be22, 0, 0, 0,
            0, 0x3e7e_79f7, 0, 0,
            0xbebb_a781, 0xbdca_9a9c, if sky { 0x3f81_d144 } else { 0x3f80_176c }, 0x3f80_0000,
            0, 0, if sky { 0xc431_7c1b } else { 0xbf00_176c }, 0,
        ];
        assert_eq!(&port[LOG..LOG + log.len()], log, "sky {sky} log");
        let mut renderer = words::<{ RENDERER_BYTES as usize / 4 }>(&input.w, THIS);
        renderer[0x20 / 4] = 512;
        renderer[0x58 / 4] = if sky { 0x37a7_c5ac } else { 0x3abb_3ee7 };
        assert_eq!(
            words::<{ RENDERER_BYTES as usize / 4 }>(&port, THIS),
            renderer,
            "sky {sky} renderer"
        );
        let mut globals = input.w[DATA..d(0x3a4a0)].to_vec();
        globals[G_HRESULT - DATA] = 0x22;
        assert_eq!(&port[DATA..d(0x3a4a0)], globals, "sky {sky} globals");
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn view_r5_mode_zero_matches_original() {
    let inputs = [r5_mode_zero_view(false), r5_mode_zero_view(true)];
    let packets: Vec<_> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
    let results = original_view(0x7170, &packets);
    assert_eq!(results.len(), inputs.len());
    for ((input, result), label) in inputs.iter().zip(&results).zip(["R5 water", "R5 sky"]) {
        compare_view_native(&run_view(input), result, label);
    }
}

#[test]
fn view_port_matches_captured_vectors() {
    let mut seen = 0;
    for &rva in &VIEW_FUNCTIONS {
        let inputs = view_vectors(rva);
        let captured: Vec<_> = VIEW_CAPTURED.iter().filter(|c| c.0 == rva).collect();
        assert_eq!(
            captured.len(),
            inputs.len(),
            "RVA {rva:#x}: captured vectors"
        );
        for &&(_, index, eax, hash, changes) in &captured {
            let mut expected = inputs[index].w.clone();
            for &(at, n, value) in changes {
                expected[usize::from(at)..usize::from(at + n)].fill(value);
            }
            expected[EAX] = eax;
            let port = run_view(&inputs[index]);
            let mut diff = view_differences(&port, &expected);
            if log_hash(&port) != hash {
                diff.push((LOG, 0, 0));
            }
            if let Some(&(at, p, o)) = diff.first() {
                panic!(
                    "RVA {rva:#x}, vector {index}: word {at}: port {p:#x}, original {o:#x} \
                     ({} words differ; word {LOG} = log hash)",
                    diff.len()
                );
            }
            seen += 1;
        }
    }
    assert_eq!(seen, VIEW_CAPTURED.len());
}

// GOG Ngi32.dll RVA 0x7170, s7l6-edges.hex and s7l6-edges.py.
#[test]
fn view_eax_matches_edge_vectors() {
    // flags, EAX, G_HRESULT, SW, projection mode
    let cases = [
        (0x10, 0x4000, 0x12345678, 0x4000, 1),
        (0x10, 0x4022, 0x12345678, 0x4022, 1),
        (0x10, 0x4020, 0x12345678, 0x4020, 0),
        (0x10, 0x4002, 0x12345678, 0x4002, 1),
        (0x10, 0x442f0000, 0x12345678, 0, 0),
        (0x12, 0, 0x12345678, 0, 0),
        (0x12, 0, 0x12345678, 0x0020, 0),
        (0x08, 0, 0x11, 0, 1),
        (0x18, 0x4021, 0x11, 0x4021, 1),
        (0x10, 0x22, 0x22, 0x0020, 0),
        (0x12, 0, 0x22, 0x0020, 0),
        (0x12, 0x33, 0x33, 0x0020, 0),
        (0x16, 0x44, 0x44, 0x0020, 0),
        (0x10000000, 0, 0x22, 0x4020, 1),
        (0x10000000, 0x33, 0x33, 0x4020, 1),
        (0x10, 0x403f, 0x12345678, 0x403f, 1),
        (0x14, 0, 0x12345678, 0x0020, 0),
        (0x12, 0x22, 0x22, 0x4022, 1),
    ];
    for (id, (flags, eax, hresult, sw, mode)) in cases.into_iter().enumerate() {
        let device = !matches!(id, 1 | 4 | 5 | 6 | 16);
        let sw_in = match id {
            1 => 0x0722,
            2 => 0x0020,
            8 => 0x0021,
            15 => 0x473f,
            17 => 0x0022,
            _ => 0,
        };
        let mut desc = live();
        if id == 3 {
            desc[1] = 1;
        }
        let mut fields = holding(&desc, u32::from(id != 2));
        if matches!(id, 7 | 8) {
            desc[15] = 7;
        }
        let change = match id {
            4 | 6 | 9..=12 => Some(0x40),
            5 => Some(0x38),
            16 => Some(0x3c),
            _ => None,
        };
        if let Some(offset) = change {
            fields.iter_mut().find(|field| field.0 == offset).unwrap().1 ^= 1;
        }
        let v = match id {
            5 | 10 | 13 => with_matrix(flags, &desc, &fields, device, &identity()),
            6 | 11 | 12 | 14 | 17 => with_matrix(flags, &desc, &fields, device, &camera_matrix()),
            _ => view(flags, &desc, &fields, device),
        }
        .set(STATUS, sw_in);
        let port = run_view(&v);
        assert_eq!(port[FAULT], 0, "case {id} fault");
        assert_eq!(port[EAX], eax, "case {id} EAX");
        assert_eq!(port[G_HRESULT], hresult, "case {id} G_HRESULT");
        assert_eq!(port[STATUS], sw, "case {id} SW");
        assert_eq!(port[TAGS], 0xffff, "case {id} TW");
        assert_eq!(port[MXCSR], 0x1f80, "case {id} MXCSR");
        assert_eq!(words::<1>(&port, THIS + 0x118)[0], mode, "case {id} mode");
    }
}

#[test]
#[ignore = "requires the original GOG view register trace"]
fn view_register_trace_matches_original() {
    let trace = std::env::var_os("FPARKAN_VIEW_REGISTERS").expect("FPARKAN_VIEW_REGISTERS");
    let text = std::fs::read_to_string(trace).unwrap();
    let mut counts = [0; 3];
    for row in text.lines().filter(|line| !line.is_empty()) {
        let row: [u32; 116] = row
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .expect("116 view register trace words");
        let [line, flags, mode] = row[..3].try_into().unwrap();
        let index = match flags {
            0xb => 0,
            9 => 1,
            8 => 2,
            _ => panic!("line {line}: unknown flags {flags:x}"),
        };
        counts[index] += 1;
        let mut fields = vec![(0x840, BASIS), (0x118, mode)];
        fields.extend(
            row[3..20]
                .iter()
                .enumerate()
                .map(|(i, &word)| (0x18 + 4 * i as u32, word)),
        );
        fields.extend(
            row[20..36]
                .iter()
                .enumerate()
                .map(|(i, &word)| (0x850 + 4 * i as u32, word)),
        );
        let desc: [u32; 25] = row[36..61].try_into().unwrap();
        let matrix: [u32; 16] = row[61..77].try_into().unwrap();
        let v = if desc[5] != 0 {
            with_matrix(flags, &desc, &fields, true, &matrix)
        } else {
            view(flags, &desc, &fields, true)
        };
        let port = run_view(&v);
        assert_eq!(port[FAULT], 0, "line {line} fault");
        assert_eq!(
            [
                port[EAX],
                port[G_HRESULT],
                port[STATUS],
                port[TAGS],
                port[MXCSR]
            ],
            row[77..82],
            "line {line} EAX, G_HRESULT, SW, TW, MXCSR"
        );
        assert_eq!(
            words::<1>(&port, THIS + 0x118)[0],
            row[82],
            "line {line} mode"
        );
        assert_eq!(
            words::<17>(&port, THIS + 0x18),
            row[83..100],
            "line {line} renderer fields"
        );
        assert_eq!(
            words::<16>(&port, BASIS),
            row[100..116],
            "line {line} basis"
        );
    }
    assert_eq!(counts, [102, 219, 219]);
    eprintln!("matched 540 view register trace rows, flags 0xb/9/8: {counts:?}");
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn view_captured_matches_original() {
    let print = std::env::var_os("FPARKAN_PRINT_CAPTURED").is_some();
    for &rva in &VIEW_FUNCTIONS {
        let inputs = view_vectors(rva);
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_view(rva, &packets);
        assert_eq!(inputs.len(), results.len(), "RVA {rva:#x}: results");
        for (index, (input, (eax, output))) in inputs.iter().zip(&results).enumerate() {
            let after = read_words(output);
            let hash = log_hash(&after);
            let changes = changed_runs(&input.w, &after);
            if print {
                let list: Vec<String> = changes
                    .iter()
                    .map(|(at, n, value)| format!("({at}, {n}, {value:#x})"))
                    .collect();
                println!(
                    "    ({rva:#x}, {index}, {eax:#x}, {hash:#018x}, &[{}]),",
                    list.join(", ")
                );
                continue;
            }
            let captured = VIEW_CAPTURED
                .iter()
                .find(|c| c.0 == rva && c.1 == index)
                .unwrap_or_else(|| panic!("RVA {rva:#x}, vector {index}: not captured"));
            assert_eq!(captured.2, *eax, "RVA {rva:#x}, vector {index}: EAX");
            assert_eq!(captured.3, hash, "RVA {rva:#x}, vector {index}: log");
            assert_eq!(
                captured.4,
                changes.as_slice(),
                "RVA {rva:#x}, vector {index}: changed words"
            );
        }
    }
}

/// Port against the original directly, without `VIEW_CAPTURED`; prints
/// every difference (`FPARKAN_RVA=7170` limits it to one function).
#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn view_port_against_original() {
    let only = std::env::var("FPARKAN_RVA")
        .ok()
        .map(|s| u32::from_str_radix(&s, 16).unwrap());
    let mut failed = Vec::new();
    for &rva in VIEW_FUNCTIONS
        .iter()
        .filter(|&&rva| only.is_none_or(|o| o == rva))
    {
        let inputs = view_vectors(rva);
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_view(rva, &packets);
        assert_eq!(inputs.len(), results.len(), "RVA {rva:#x}: results");
        for (index, (eax, output)) in results.iter().enumerate() {
            let mut original = read_words(output);
            original[EAX] = *eax;
            let port = run_view(&inputs[index]);
            let mut diff = view_differences(&port, &original);
            diff.extend(
                port[LOG..LOG + port[LOG_USED] as usize]
                    .iter()
                    .zip(&original[LOG..LOG + original[LOG_USED] as usize])
                    .enumerate()
                    .filter(|&(_, (p, o))| p != o)
                    .map(|(at, (&p, &o))| (LOG + at, p, o)),
            );
            if !diff.is_empty() {
                let list: Vec<String> = diff
                    .iter()
                    .take(12)
                    .map(|(at, p, o)| format!("{at}: port {p:#x} original {o:#x}"))
                    .collect();
                println!(
                    "RVA {rva:#x} vector {index}: {} differ (faults port {:#x} original {:#x}): {}",
                    diff.len(),
                    port[FAULT],
                    original[FAULT],
                    list.join("; ")
                );
                failed.push((rva, index));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "port differs from the original: {failed:x?}"
    );
}

// EAX, log hash and the words each vector changes, captured from the
// original DLL through `ngiconstruct`.
#[rustfmt::skip]
const VIEW_CAPTURED: &[Captured] = &[
    (0x7170, 0, 0x0, 0xcbf29ce484222325, &[]),
    (0x7170, 1, 0x0, 0xcbf29ce484222325, &[]),
    (0x7170, 2, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x3fff8000)]),
    (0x7170, 3, 0x22, 0xe7506091e6b5105a, &[(14, 1, 0x20), (32, 1, 0xde296600), (33, 1, 0x3ffe), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 4, 0x4000, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 5, 0x22, 0xc4651c6b957ede7a, &[(14, 1, 0x20), (32, 1, 0xd5555600), (33, 1, 0x3fff), (34, 1, 0x6c000000), (35, 1, 0xbffe8017), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 6, 0x4000, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 7, 0x22, 0x6b28facc5a453311, &[(14, 1, 0x20), (32, 1, 0xd5555600), (33, 1, 0x3fff), (34, 1, 0x6c000000), (35, 1, 0xbffe8017), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 8, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 9, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 10, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 11, 0x33, 0x3f3f7ef78298c8b2, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 12, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 13, 0x33, 0x4e73ea867ef4cad2, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 14, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 15, 0x33, 0x9120c7b08ba0cc35, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 16, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 17, 0x22, 0x684cfbef2b5c8521, &[(14, 1, 0x20), (32, 1, 0x87dd6f00), (33, 1, 0x3fff), (34, 1, 0xd9000000), (35, 1, 0xbffd9b09), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 18, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 19, 0x22, 0x7e851af4cfb4e724, &[(14, 1, 0x20), (32, 1, 0xcbcc2600), (33, 1, 0x3ffe), (34, 1, 0xd9000000), (35, 1, 0xbffd9b09), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 20, 0x4000, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 21, 0x22, 0xc4651c6b957ede7a, &[(14, 1, 0x20), (32, 1, 0xd5555600), (33, 1, 0x3fff), (34, 1, 0x6c000000), (35, 1, 0xbffe8017), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 22, 0x4000, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 23, 0x22, 0x6b28facc5a453311, &[(14, 1, 0x20), (32, 1, 0xd5555600), (33, 1, 0x3fff), (34, 1, 0x6c000000), (35, 1, 0xbffe8017), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 24, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 25, 0x33, 0xf3eee1c3ce9b8c85, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 26, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 27, 0x33, 0x153fcdf75199d8e4, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 28, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 29, 0x33, 0x4e73ea867ef4cad2, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 30, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 31, 0x33, 0x9120c7b08ba0cc35, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 32, 0x0, 0xcbf29ce484222325, &[]),
    (0x7170, 33, 0x22, 0xd98a2d0a8c4e3333, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 34, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x3fff8000)]),
    (0x7170, 35, 0x33, 0x148f457b90d09fa0, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 36, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 37, 0x33, 0xfbc85991175b0f80, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 38, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 39, 0x33, 0x760f21496e89ff77, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 40, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 41, 0x33, 0xc8b918b75e779bff, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 42, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 43, 0x44, 0x69d55ec6ea5a82a0, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 44, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 45, 0x44, 0x0dd5f4dda851e000, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 46, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 47, 0x44, 0xb2a67ffa144e93a3, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 48, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 49, 0x33, 0x3f29a3490c7f4fc7, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 50, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 51, 0x33, 0xac2b112a47878afe, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 52, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 53, 0x33, 0xfbc85991175b0f80, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 54, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 55, 0x33, 0x760f21496e89ff77, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 56, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 57, 0x44, 0x2bb13239cd0bbc73, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 58, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 59, 0x44, 0x14bf55bd448c12e6, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 60, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 61, 0x44, 0x0dd5f4dda851e000, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 62, 0x22, 0xe74e5044ec6b5f89, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 63, 0x44, 0xb2a67ffa144e93a3, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 64, 0x0, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 65, 0x33, 0x3f29a3490c7f4fc7, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 66, 0x0, 0xd5c5e5a1e07c3f74, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 67, 0x33, 0xac2b112a47878afe, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 68, 0x0, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 69, 0x33, 0xfbc85991175b0f80, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 70, 0x0, 0xd5c5e5a1e07c3f74, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 71, 0x33, 0x760f21496e89ff77, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 72, 0x33, 0x6284a3debb1721cd, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 73, 0x44, 0x2bb13239cd0bbc73, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 74, 0x33, 0x66d680282e1f2ef4, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 75, 0x44, 0x14bf55bd448c12e6, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 76, 0x33, 0x6284a3debb1721cd, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 77, 0x44, 0x0dd5f4dda851e000, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 78, 0x33, 0x66d680282e1f2ef4, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 79, 0x44, 0xb2a67ffa144e93a3, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 80, 0x0, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 81, 0x33, 0x3f29a3490c7f4fc7, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 82, 0x0, 0xd5c5e5a1e07c3f74, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 83, 0x33, 0xac2b112a47878afe, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 84, 0x0, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 85, 0x33, 0xfbc85991175b0f80, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 86, 0x0, 0xd5c5e5a1e07c3f74, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 87, 0x33, 0x760f21496e89ff77, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 88, 0x33, 0x6284a3debb1721cd, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 89, 0x44, 0x2bb13239cd0bbc73, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 90, 0x33, 0x66d680282e1f2ef4, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 91, 0x44, 0x14bf55bd448c12e6, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 92, 0x33, 0x6284a3debb1721cd, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 93, 0x44, 0x0dd5f4dda851e000, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 94, 0x33, 0x66d680282e1f2ef4, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 95, 0x44, 0xb2a67ffa144e93a3, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 96, 0x0, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 97, 0x33, 0x3f29a3490c7f4fc7, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 98, 0x0, 0xd5c5e5a1e07c3f74, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 99, 0x33, 0xac2b112a47878afe, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 100, 0x0, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 101, 0x33, 0xfbc85991175b0f80, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 102, 0x0, 0xd5c5e5a1e07c3f74, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 103, 0x33, 0x760f21496e89ff77, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 104, 0x33, 0x6284a3debb1721cd, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 105, 0x44, 0x2bb13239cd0bbc73, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 106, 0x33, 0x66d680282e1f2ef4, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 107, 0x44, 0x14bf55bd448c12e6, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 108, 0x33, 0x6284a3debb1721cd, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 109, 0x44, 0x0dd5f4dda851e000, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 110, 0x33, 0x66d680282e1f2ef4, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 111, 0x44, 0xb2a67ffa144e93a3, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 112, 0x0, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 113, 0x33, 0x3f29a3490c7f4fc7, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 114, 0x0, 0xd5c5e5a1e07c3f74, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 115, 0x33, 0xac2b112a47878afe, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 116, 0x0, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 117, 0x33, 0xfbc85991175b0f80, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 118, 0x0, 0xd5c5e5a1e07c3f74, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 119, 0x33, 0x760f21496e89ff77, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 120, 0x33, 0x6284a3debb1721cd, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 121, 0x44, 0x2bb13239cd0bbc73, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 122, 0x33, 0x66d680282e1f2ef4, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 123, 0x44, 0x14bf55bd448c12e6, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 124, 0x33, 0x6284a3debb1721cd, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x2), (38, 1, 0x34), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 125, 0x44, 0x0dd5f4dda851e000, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x4e), (323, 1, 0x44), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 126, 0x33, 0x66d680282e1f2ef4, &[(14, 1, 0x4020), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x3), (38, 1, 0x44), (323, 1, 0x33), (5398, 1, 0x3abb3ee7), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 127, 0x44, 0xb2a67ffa144e93a3, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x4), (38, 1, 0x5e), (323, 1, 0x44), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5396, 2, 0x3fa66666), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x7170, 128, 0x22, 0xd98a2d0a8c4e3333, &[(14, 1, 0x4020), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 129, 0x22, 0xd98a2d0a8c4e3333, &[(14, 1, 0x4020), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 130, 0x22, 0x0294e611c1c1d52b, &[(14, 1, 0x20), (32, 1, 0x87dd6f00), (33, 1, 0x3fff), (34, 1, 0xd9000000), (35, 1, 0xbffd9b09), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5388, 1, 0x3dcccccd), (5389, 1, 0x3f7d70a4), (5390, 1, 0x3f000000), (5397, 1, 0x3fa66666), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 131, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0x66000000), (35, 1, 0x3fffa666)]),
    (0x7170, 132, 0x22, 0xc105354a4a92eb92, &[(14, 1, 0x120), (32, 1, 0x87662300), (33, 1, 0x3fff), (34, 1, 0x80000000), (35, 1, 0xc007d817), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5388, 1, 0x3f800000), (5390, 1, 0x442f0000), (5391, 1, 0x47435000), (5397, 1, 0x3fa78d36), (5398, 1, 0x37a7c5ac)]),
    (0x7170, 133, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0x36000000), (35, 1, 0x3fffa78d)]),
    (0x7170, 134, 0x22, 0xb5f552ef15325fb1, &[(14, 1, 0x20), (32, 1, 0x87dd6f00), (33, 1, 0x3fff), (34, 1, 0x48000000), (35, 1, 0xbff9f921), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5389, 1, 0x3dcccccd), (5390, 1, 0x3d4ccccd), (5391, 1, 0x41200000), (5397, 1, 0x3fa66666), (5398, 1, 0x3dcccccd)]),
    (0x7170, 135, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0x66000000), (35, 1, 0x3fffa666)]),
    (0x7170, 136, 0x22, 0x71f410722933e9ed, &[(14, 1, 0x20), (32, 1, 0xde296600), (33, 1, 0x3ffe), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5382, 1, 0x275), (5383, 1, 0x18a), (5384, 1, 0x315), (5385, 1, 0x22a), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 137, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x3fff8000)]),
    (0x7170, 138, 0x22, 0xdc166ce6ebe41799, &[(14, 1, 0x20), (32, 1, 0xde296600), (33, 1, 0x3ffe), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5382, 1, 0xb), (5383, 1, 0x18a), (5384, 1, 0xab), (5385, 1, 0x22a), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 139, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x3fff8000)]),
    (0x7170, 140, 0x22, 0x94639b60b4a7a162, &[(14, 1, 0x20), (32, 1, 0x944afe00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5384, 1, 0x321), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 141, 0x0, 0xcbf29ce484222325, &[(35, 1, 0x3fff8000), (5384, 1, 0x321)]),
    (0x7170, 142, 0x22, 0x6f6cd4d8660f511c, &[(14, 1, 0x20), (32, 1, 0x945ae600), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5385, 1, 0x257), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 143, 0x0, 0xcbf29ce484222325, &[(35, 1, 0x3fff8000), (5385, 1, 0x257)]),
    (0x7170, 144, 0x0, 0x5001cbe4fcbb9065, &[(35, 1, 0x3fff8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5382, 1, 0x1), (5384, 1, 0x321)]),
    (0x7170, 145, 0x0, 0xcbf29ce484222325, &[(35, 1, 0x3fff8000), (5382, 1, 0x1), (5384, 1, 0x321)]),
    (0x7170, 146, 0x0, 0xfe64b9ae111263e4, &[(35, 1, 0x3fff8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5383, 1, 0xffffffff), (5385, 1, 0x257)]),
    (0x7170, 147, 0x0, 0xcbf29ce484222325, &[(35, 1, 0x3fff8000), (5383, 1, 0xffffffff), (5385, 1, 0x257)]),
    (0x7170, 148, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x3fff8000)]),
    (0x7170, 149, 0x0, 0x99a984dea176a7ff, &[(14, 1, 0x3001), (31, 1, 0x0), (32, 1, 0x80000100), (33, 1, 0x3ffd), (34, 1, 0x0), (35, 1, 0x3fff8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5388, 1, 0x3e800001)]),
    (0x7170, 150, 0x0, 0xea19c93538f025da, &[(14, 1, 0x3101), (31, 1, 0x0), (32, 1, 0x80000000), (33, 1, 0x3ffd), (34, 1, 0x0), (35, 1, 0x3fff8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5388, 1, 0x3e800000)]),
    (0x7170, 151, 0x0, 0xe38a45ee9309263d, &[(31, 1, 0x0), (32, 1, 0xc0000000), (33, 1, 0x7fff), (34, 1, 0x0), (35, 1, 0x3fff8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11)]),
    (0x7170, 152, 0x0, 0x978ad8341a3bbc50, &[(31, 1, 0x0), (32, 1, 0xc1234500), (33, 1, 0xffff), (34, 1, 0x0), (35, 1, 0x3fff8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5388, 1, 0xffc12345)]),
    (0x7170, 153, 0x0, 0xea19c93538f025da, &[(31, 1, 0x0), (32, 1, 0x80000000), (33, 1, 0x3ffd), (34, 1, 0x0), (35, 1, 0x3fff8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5388, 1, 0x3e800000)]),
    (0x7170, 154, 0x0, 0xea19c93538f025da, &[(31, 1, 0x0), (32, 1, 0x80000000), (33, 1, 0x3ffd), (34, 1, 0x0), (35, 1, 0x3fff8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5388, 1, 0x3e800000)]),
    (0x7170, 155, 0x0, 0x978ad8341a3bbc50, &[(31, 1, 0x0), (32, 1, 0xc1234500), (33, 1, 0xffff), (34, 1, 0x0), (35, 1, 0x3fff8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5388, 1, 0xffc12345)]),
    (0x7170, 156, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x3fff8000)]),
    (0x7170, 157, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x3fff8000)]),
    (0x7170, 158, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x3fff8000)]),
    (0x7170, 159, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x3ffd8000)]),
    (0x7170, 160, 0x0, 0x4fb2b111454ae95e, &[(14, 1, 0x3001), (31, 3, 0x0), (34, 1, 0x1000000), (35, 1, 0x3ffd8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5389, 1, 0x3e800001)]),
    (0x7170, 161, 0x0, 0xefad09199b801733, &[(14, 1, 0x3101), (31, 4, 0x0), (35, 1, 0x3ffd8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5389, 1, 0x3e800000)]),
    (0x7170, 162, 0x0, 0xeed348199ac6de80, &[(31, 4, 0x0), (35, 1, 0x7fffc000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11)]),
    (0x7170, 163, 0x0, 0xd263f704eae0ea1d, &[(31, 3, 0x0), (34, 1, 0x45000000), (35, 1, 0xffffc123), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5389, 1, 0xffc12345)]),
    (0x7170, 164, 0x0, 0xefad09199b801733, &[(31, 4, 0x0), (35, 1, 0x3ffd8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5389, 1, 0x3e800000)]),
    (0x7170, 165, 0x0, 0xefad09199b801733, &[(31, 4, 0x0), (35, 1, 0x3ffd8000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5389, 1, 0x3e800000)]),
    (0x7170, 166, 0x0, 0xd263f704eae0ea1d, &[(31, 3, 0x0), (34, 1, 0x45000000), (35, 1, 0xffffc123), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5389, 1, 0xffc12345)]),
    (0x7170, 167, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x80000000)]),
    (0x7170, 168, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 2, 0x0)]),
    (0x7170, 169, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x7fff8000)]),
    (0x7170, 170, 0x22, 0xd5c5e5a1e07c3f74, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 171, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 172, 0x22, 0xbe7fcc7afd53b35f, &[(14, 1, 0x20), (32, 1, 0xde296600), (33, 1, 0xbfff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5382, 1, 0x7ffffff0), (5383, 1, 0x80000000), (5384, 1, 0x80000010), (5385, 1, 0x7ffffff0), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 173, 0x22, 0x0fbdafab9d992d55, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5382, 1, 0x0), (5388, 1, 0x7fc00001), (5389, 1, 0xffc12345), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 174, 0x22, 0x48feb1d2fae9bfb1, &[(14, 1, 0x61), (15, 1, 0xf000), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x2), (38, 1, 0x2a), (323, 1, 0x22), (5382, 1, 0x0), (5388, 2, 0xffc00000), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 175, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x1), (32, 1, 0xc0000100), (33, 1, 0x7fff), (34, 1, 0x45000000), (35, 1, 0xffffc123), (5382, 1, 0x0), (5388, 1, 0x7fc00001), (5389, 1, 0xffc12345)]),
    (0x7170, 176, 0x0, 0xcf0000108f207b6c, &[(14, 1, 0x3003), (31, 1, 0x0), (32, 1, 0x80000000), (33, 1, 0x3f6a), (34, 1, 0x0), (35, 1, 0x80000000), (37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x11), (5388, 1, 0x1), (5389, 1, 0x80000000)]),
    (0x7170, 177, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 178, 0x22, 0xf79923128e475769, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0x442f0001), (5398, 1, 0x3abb3ee6)]),
    (0x7170, 179, 0x22, 0xf79923128e475769, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0x442f0000), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 180, 0x22, 0xe755bc4a675ecc3c, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x0), (35, 1, 0xffffc000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x7fc00000)]),
    (0x7170, 181, 0x22, 0xeb069885b98c31b4, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0xffc12345), (5398, 1, 0xffc12345)]),
    (0x7170, 182, 0x22, 0xf79923128e475769, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0x442f0000), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 183, 0x22, 0xf79923128e475769, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0x442f0000), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 184, 0x22, 0xeb069885b98c31b4, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0xff812345), (5398, 1, 0xffc12345)]),
    (0x7170, 185, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 186, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 187, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 188, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 189, 0x22, 0x8a9502e2109c6fec, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x43000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x40a00001), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 190, 0x22, 0xf79923128e475769, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x40a00000), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 191, 0x22, 0xe755bc4a675ecc3c, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x0), (35, 1, 0xffffc000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 192, 0x22, 0xeb069885b98c31b4, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0xffc12345), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 193, 0x22, 0xf79923128e475769, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x40a00000), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 194, 0x22, 0xf79923128e475769, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x40a00000), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 195, 0x22, 0xeb069885b98c31b4, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0xff812345), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 196, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 197, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 198, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 199, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 200, 0x22, 0x6a3d1ffb354c511b, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0x941b9900), (33, 1, 0x3fff), (34, 1, 0x43000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5397, 1, 0x3f851eb9), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 201, 0x22, 0xf79923128e475769, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5397, 1, 0x3f851eb8), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 202, 0x22, 0x73aa08268402fe86, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0xc0000000), (33, 1, 0x7fff), (34, 1, 0x0), (35, 1, 0xffffc000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 203, 0x22, 0x0b180e7f8b97de7f, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0xc1234500), (33, 1, 0xffff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5397, 1, 0xffc12345), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 204, 0x22, 0xf79923128e475769, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5397, 1, 0x3f851eb8), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 205, 0x22, 0xf79923128e475769, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5397, 1, 0x3f851eb8), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 206, 0x22, 0x0b180e7f8b97de7f, &[(14, 1, 0x7121), (31, 1, 0x0), (32, 1, 0xc1234500), (33, 1, 0xffff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5397, 1, 0xff812345), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 207, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 2, 0x0)]),
    (0x7170, 208, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x80000000)]),
    (0x7170, 209, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x7fff8000)]),
    (0x7170, 210, 0x22, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 211, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 212, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x4000), (34, 1, 0xb8000000), (35, 1, 0x3fff851e)]),
    (0x7170, 213, 0x0, 0xcbf29ce484222325, &[(35, 1, 0x4008af00), (5390, 1, 0x3d4ccccd), (5391, 1, 0x41200000), (5397, 1, 0x3fa78d36)]),
    (0x7170, 214, 0x22, 0x3557784a8fde44a4, &[(14, 1, 0x20), (32, 1, 0x87662300), (33, 1, 0x3fff), (34, 1, 0x8000000), (35, 1, 0xbff9fa9a), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x3d4ccccd), (5391, 1, 0x41200000), (5397, 1, 0x3fa78d36), (5398, 1, 0x3dcccccd), (5446, 1, 0x1)]),
    (0x7170, 215, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 216, 0x22, 0x1d07b6df69a58837, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5392, 1, 0xbecccccc), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 217, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5392, 1, 0xbecccccd), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 218, 0x22, 0x60bab0bf3045a8e6, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 219, 0x22, 0x223219038d277037, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5392, 1, 0xffc12345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 220, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5392, 1, 0xbecccccd), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 221, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5392, 1, 0xbecccccd), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 222, 0x22, 0x223219038d277037, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5392, 1, 0xff812345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 223, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 224, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 225, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 226, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 227, 0x22, 0xca877e500097093f, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0xd5555300), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5393, 1, 0x3ecccccc), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 228, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5393, 1, 0x3ecccccd), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 229, 0x22, 0xcfefff4e024bb99e, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xc0000000), (33, 1, 0xffff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 230, 0x22, 0x85b139f69b26cb8f, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xc1234500), (33, 1, 0x7fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5393, 1, 0xffc12345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 231, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5393, 1, 0x3ecccccd), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 232, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5393, 1, 0x3ecccccd), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 233, 0x22, 0x85b139f69b26cb8f, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xc1234500), (33, 1, 0x7fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5393, 1, 0xff812345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 234, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 235, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 236, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 237, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 238, 0x22, 0x3092ba737278da88, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5394, 1, 0x3e99999b), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 239, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5394, 1, 0x3e99999a), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 240, 0x22, 0xd0215e38c78ce2f0, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 241, 0x22, 0x9b6413af13842010, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5394, 1, 0xffc12345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 242, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5394, 1, 0x3e99999a), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 243, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5394, 1, 0x3e99999a), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 244, 0x22, 0x9b6413af13842010, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5394, 1, 0xff812345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 245, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 246, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 247, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 248, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 249, 0x22, 0xd5d9ff517d45c808, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0xd5555200), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5395, 1, 0xbe99999b), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 250, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5395, 1, 0xbe99999a), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 251, 0x22, 0x52fd79aa23fea2e0, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xc0000000), (33, 1, 0xffff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 252, 0x22, 0xe6433e60f4e1fd28, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xc1234500), (33, 1, 0x7fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5395, 1, 0xffc12345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 253, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5395, 1, 0xbe99999a), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 254, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5395, 1, 0xbe99999a), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 255, 0x22, 0xe6433e60f4e1fd28, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xc1234500), (33, 1, 0x7fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5395, 1, 0xff812345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 256, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 257, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 258, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 259, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 260, 0x22, 0xba95f04fc4453991, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5396, 1, 0x3f851eb9), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 261, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5396, 1, 0x3f851eb8), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 262, 0x22, 0xfe3562b30e35f665, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 263, 0x22, 0x1220d6ce8e246db5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5396, 1, 0xffc12345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 264, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5396, 1, 0x3f851eb8), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 265, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5396, 1, 0x3f851eb8), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 266, 0x22, 0x1220d6ce8e246db5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5396, 1, 0xff812345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 267, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 268, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 269, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 270, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 271, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0x442f0001), (5398, 1, 0x3abb3ee6), (5446, 1, 0x0)]),
    (0x7170, 272, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0x442f0000), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 273, 0x22, 0x950203af8353496e, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0x0), (35, 1, 0xffffc000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x7fc00000), (5446, 1, 0x0)]),
    (0x7170, 274, 0x22, 0x9a6937550ba7aeb6, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0xffc12345), (5398, 1, 0xffc12345), (5446, 1, 0x0)]),
    (0x7170, 275, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0x442f0000), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 276, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0x442f0000), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 277, 0x22, 0x9a6937550ba7aeb6, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5391, 1, 0xff812345), (5398, 1, 0xffc12345), (5446, 1, 0x0)]),
    (0x7170, 278, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 279, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 280, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 281, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x4001a000)]),
    (0x7170, 282, 0x22, 0x01cac75789fe6b68, &[(14, 1, 0x3121), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xaf000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x40a00001), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 283, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x3021), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x40a00000), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 284, 0x22, 0x950203af8353496e, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0x0), (35, 1, 0xffffc000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 285, 0x22, 0x9a6937550ba7aeb6, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0xffc12345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 286, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x40a00000), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 287, 0x22, 0x76b0bfa48c8b5aa5, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0x40a00000), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 288, 0x22, 0x9a6937550ba7aeb6, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xd5555500), (33, 1, 0x3fff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5390, 1, 0xff812345), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 289, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 2, 0x0)]),
    (0x7170, 290, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x80000000)]),
    (0x7170, 291, 0x7001, 0xcbf29ce484222325, &[(14, 1, 0x7001), (33, 1, 0x4ac0), (34, 1, 0x0), (35, 1, 0x7fff8000)]),
    (0x7170, 292, 0x442f0000, 0xcbf29ce484222325, &[(34, 1, 0xcd000000), (35, 1, 0xbffdcccc), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5446, 1, 0x0)]),
    (0x7170, 293, 0x22, 0xfd37a0299fe5e149, &[(14, 1, 0x20), (32, 1, 0xd5555600), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 294, 0x22, 0xfd37a0299fe5e149, &[(14, 1, 0x20), (32, 1, 0xd5555600), (33, 1, 0x3fff), (34, 1, 0xae000000), (35, 1, 0xc001a126), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5392, 1, 0xbf000000), (5393, 1, 0x3f000000), (5394, 1, 0x3ec00000), (5395, 1, 0xbec00000), (5398, 1, 0x3abb3ee7), (5446, 1, 0x0)]),
    (0x7170, 295, 0x4000, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 296, 0x4000, 0xcbf29ce484222325, &[(14, 1, 0x4000), (35, 1, 0x4001a000)]),
    (0x7170, 297, 0x22, 0x2a4703dad381c206, &[(14, 1, 0x4061), (15, 1, 0xf000), (31, 1, 0x0), (32, 1, 0xc0000000), (33, 1, 0xffff), (35, 1, 0x7fffc000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7), (5446, 1, 0x1)]),
    (0x7170, 298, 0x0, 0xcbf29ce484222325, &[]),
    (0x7170, 299, 0x22, 0xf79923128e475769, &[(14, 1, 0x4020), (32, 1, 0x941b9a00), (33, 1, 0x3fff), (34, 1, 0x42000000), (35, 1, 0xc000a025), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5398, 1, 0x3abb3ee7)]),
    (0x7170, 300, 0x0, 0xcbf29ce484222325, &[]),
    (0x7170, 301, 0x0, 0xcbf29ce484222325, &[]),
    (0x7170, 302, 0x22, 0x4fcfa9aceea4e0f6, &[(31, 4, 0x0), (35, 1, 0x80000000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f000000)]),
    (0x7170, 303, 0x22, 0x3f84f83c42729577, &[(31, 4, 0x0), (35, 1, 0x80000000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5914, 1, 0x3f000000)]),
    (0x7170, 304, 0x22, 0x04bb652ae915f807, &[(31, 4, 0x0), (35, 1, 0x80000000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5917, 1, 0x3f000000)]),
    (0x7170, 305, 0x22, 0x1f10d335d228ed76, &[(31, 4, 0x0), (35, 1, 0x80000000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5923, 1, 0x40000000)]),
    (0x7170, 306, 0x22, 0x1f10d335d228ed76, &[(31, 4, 0x0), (35, 1, 0x80000000), (36, 1, 0x1f82), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5920, 1, 0x80000001)]),
    (0x7170, 307, 0x22, 0xba0e934d8dcce7f7, &[(35, 1, 0xffffc000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22)]),
    (0x7170, 308, 0x22, 0x1f10d335d228ed76, &[(35, 1, 0x80000000), (36, 1, 0x1f81), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5921, 1, 0x7f800001)]),
    (0x7170, 309, 0x22, 0x1f10d335d228ed76, &[(35, 1, 0x80000000), (36, 1, 0x1f82), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5922, 1, 0x1)]),
    (0x7170, 310, 0x0, 0xcbf29ce484222325, &[]),
    (0x7170, 311, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x20), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 312, 0x22, 0x16d5438b4e1d8a67, &[(14, 1, 0x61), (15, 1, 0xf000), (31, 1, 0x0), (32, 1, 0xe4099a00), (33, 1, 0xc008), (34, 1, 0x66000000), (35, 1, 0xc008d5f6), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x3f4ccccd), (5910, 1, 0xbf19999a), (5911, 1, 0x44be0800), (5915, 1, 0xc2120000), (5916, 1, 0x3f19999a), (5918, 1, 0x3f4ccccd), (5919, 1, 0x450a2000)]),
    (0x7170, 313, 0x22, 0x7a7179c71f149dbd, &[(14, 1, 0x7533), (31, 1, 0x0), (32, 1, 0xc0000000), (33, 1, 0x7fff), (34, 1, 0x1000000), (35, 1, 0xffffc000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x22), (5908, 1, 0x7149f2ca), (5909, 1, 0xda24260), (5910, 1, 0x80000000), (5911, 1, 0x7fc00000), (5913, 1, 0xa6c9f2ca), (5915, 1, 0x7f800001), (5916, 1, 0x7149f2ca), (5917, 1, 0xda24260), (5918, 1, 0x1), (5919, 1, 0x7149f2ca)]),
    (0x7170, 314, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x9500, 0, 0x88760001, 0xe74e5044ec6b5f89, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x88760001), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x9500, 1, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x20), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xbf4ccccd), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x9500, 2, 0x88760001, 0x427f04db5c2d5db3, &[(14, 1, 0x7521), (31, 1, 0x0), (32, 1, 0xe4099a00), (33, 1, 0xc007), (34, 1, 0x86000000), (35, 1, 0xc009c07b), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x88760001), (5908, 1, 0x3dcccccd), (5909, 1, 0x3f333333), (5910, 1, 0xbe99999a), (5911, 1, 0x44be0800), (5912, 1, 0x3f30a3d7), (5913, 1, 0xbe3851ec), (5914, 1, 0xbe428f5d), (5915, 1, 0xc2120000), (5916, 1, 0x3e99999a), (5917, 1, 0x3e4ccccd), (5918, 1, 0x3f666666), (5919, 1, 0x450a2000)]),
    (0x9500, 3, 0x88760001, 0x34dd354c7581c64f, &[(14, 1, 0x61), (15, 1, 0xf000), (31, 1, 0x0), (32, 1, 0x98066700), (33, 1, 0x4009), (34, 1, 0x9a000000), (35, 1, 0xc0099549), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x88760001), (5908, 1, 0x3f19999a), (5910, 1, 0x3f4ccccd), (5911, 1, 0x44be0800), (5912, 1, 0xffc00000), (5913, 1, 0x0), (5914, 1, 0x3f19999a), (5915, 1, 0xc2120000), (5917, 1, 0x3f800000), (5918, 1, 0x0), (5919, 1, 0x450a2000)]),
    (0x9500, 4, 0x88760001, 0x98c59b8f3893255b, &[(31, 1, 0x0), (32, 1, 0xc0000000), (33, 1, 0x7fff), (34, 1, 0x45000000), (35, 1, 0x7fffc123), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x88760001), (5908, 1, 0x7f800000), (5910, 1, 0x7149f2ca), (5911, 1, 0x7fc00000), (5912, 1, 0xffc12345), (5913, 1, 0xff800000), (5914, 1, 0xffc12345), (5915, 1, 0x7f800001), (5917, 1, 0xff812345), (5918, 1, 0x7149f2ca), (5919, 1, 0x7f800000)]),
    (0x9500, 5, 0x88760001, 0x63e3f4481d6805c0, &[(14, 1, 0x32), (35, 1, 0x80000000), (37, 1, 0x1), (38, 1, 0x1a), (323, 1, 0x88760001), (5908, 1, 0xda24260), (5909, 1, 0x80000000), (5910, 1, 0x8da24260), (5911, 1, 0x80000000), (5913, 1, 0x0), (5916, 1, 0x80000000), (5917, 1, 0xda24260), (5918, 1, 0x0), (5919, 1, 0x1)]),
    (0x9500, 6, 0x0, 0xcbf29ce484222325, &[(14, 1, 0x20), (32, 1, 0xcccccd00), (33, 1, 0xbffb), (34, 1, 0xd1000000), (35, 1, 0x3ffdad1a), (5908, 1, 0x3eaaaaab), (5909, 1, 0x3f2aaaab), (5910, 1, 0x3dcccccd), (5911, 1, 0xbf800000), (5912, 1, 0x3df3cf3e), (5913, 1, 0x3b5a7400), (5914, 1, 0xbed68d69), (5915, 1, 0x40000000), (5916, 1, 0x3f333333), (5917, 1, 0x3e124925), (5918, 1, 0x3e4ccccd), (5919, 1, 0x40400000)]),
];
