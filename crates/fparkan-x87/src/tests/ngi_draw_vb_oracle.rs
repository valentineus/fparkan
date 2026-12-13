//! Ngi32.dll renderer draw slot +0x48 0x7470 against the original on the
//! `ngiconstruct` ABI (tools/oracle/ngi_construct.inl). This is a child
//! module of `ngi_construct_oracle` and shares its packet builder [`V`], its
//! logging fake [`Fake`] and the packet layout.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The renderer is a heap block at `THIS` holding the four state caches
//! (+0x174, +0x340, +0x33c, +0x4b8) and the mode +0xf0; the vertex buffer is
//! a real buffer object (vtable 0x10031894) in the arena, so the original
//! runs its GetDesc 0x11640, and the 16-bit indices are an arena block that
//! DrawIndexedPrimitiveVB logs as its payload. SetRenderState answers 0x11,
//! 0x22, 0x33 in order, so .data 0x3a464 shows the last call that stored
//! its HRESULT where a vector faults before the draw.
//!
//! With the renderer stand-in (kind 8) as the vertex buffer, the original
//! calls the stand-in's slot +0x10 in place of GetDesc, which writes the
//! scripted caps and FVF (or nothing) over the caller's `flags` and
//! `renderer` argument slots; the port stops at the call 0x74f2 there
//! (`Known::Stops`).
//!
//! The vectors take every conditional jump of 0x7470 both ways in the
//! original (checked by single-stepping the original over all vectors).
//! Values come from the AutoDemo capture (primitive 4; flags 0x404, 0, 4,
//! 0xc; the three Terrain pools with FVF 0x2c2, 0x1c2, 0x1c4; the modes 0,
//! 1, 2, 3, 4, 7, 9; start, vertex and index counts) and from the edges of
//! each compare.
//!
//! As in `ngi_construct_oracle`, `DRAW_CAPTURED` holds the original's EAX,
//! log hash and the packet words it changed; the normal test runs the port
//! on every vector and compares, the ignored tests re-run the original. EAX
//! is not compared (void).

use super::*;
use crate::ngi32::draw_vb::draw_vertex_buffer_7470;
use crate::ngi32::vertex_buffer::{VERTEX_BUFFER_BYTES, VERTEX_BUFFER_VTABLE};

const DRAW_FUNCTIONS: [u32; 1] = [0x7470];

const STAND_IN: u32 = 8;

// Arena layout of the vectors.
const VB: u32 = ARENA + 0x1000;
const INDICES: u32 = ARENA + 0x2000;
const INDICES_BYTES: u32 = 0x1000;
const VB_END: u32 = ARENA + ARENA_BYTES - 4;

const SET_RS: u32 = key(DEVICE, 0x50);
const SET_TSS: u32 = key(DEVICE, 0x94);
const DRAW_VB: u32 = key(DEVICE, 0x7c);
const DRAW_INDEXED_VB: u32 = key(DEVICE, 0x80);
const STAND_IN_DESC: u32 = key(STAND_IN, 0x10);

/// The port on one vector: the packet as the harness would return it.
fn run_draw(v: &V) -> Vec<u32> {
    let mut w = v.w.clone();
    let rva = w[RVA];
    let mut globals = Globals {
        hresult: w[G_HRESULT],
        driver_ptr: w[G_DRIVER],
        draw: w[G_DRAW],
        device: w[G_DEVICE],
        window: w[G_WINDOW],
    };
    let mut heap = Heap::default();
    for &(address, bytes) in &v.blocks {
        let at = arena_index(address);
        heap.blocks
            .insert(address, w[at..at + bytes.div_ceil(4) as usize].to_vec());
    }
    // The renderer stand-in: its vtable is not the vertex buffer's.
    heap.blocks.insert(obj(STAND_IN, 0), vec![0; 4]);
    let mut fake = Fake::new(&w);
    let a: [u32; 8] = w[ARGS..ARGS + 8].try_into().unwrap();
    let result = catch_unwind(AssertUnwindSafe(|| {
        assert_eq!(rva, 0x7470, "no draw function at RVA {rva:#x}");
        let mut renderer = load_renderer(&heap, a[0], rva);
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            draw_vertex_buffer_7470(
                &mut renderer,
                &mut globals,
                &heap,
                &mut fake,
                a[1],
                a[2],
                a[3],
                a[4],
                a[5],
                a[6],
                a[7],
            )
        }));
        // The renderer words written before a stop are in the object.
        store_renderer(&mut heap, a[0], &renderer, rva);
        if let Err(payload) = outcome {
            std::panic::resume_unwind(payload);
        }
    }));
    w[G_HRESULT] = globals.hresult;
    w[G_DEVICE] = globals.device;
    for (&start, words) in heap.blocks.range(ARENA..ARENA + ARENA_BYTES) {
        let at = arena_index(start);
        w[at..at + words.len()].copy_from_slice(words);
    }
    if let Err(payload) = result {
        w[FAULT] = outcome(payload.as_ref()).0;
    }
    w[CALLS] = fake.calls;
    w[LOG_USED] = fake.log.len() as u32;
    w[LOG..LOG + fake.log.len()].copy_from_slice(&fake.log);
    w
}

/// The words below the log that differ: (word, port, original). EAX is
/// never compared; a vector that faults compares the words `ending_word`
/// names.
fn draw_differences(port: &[u32], original: &[u32]) -> Vec<(usize, u32, u32)> {
    let ended = |w: &[u32]| w[FAULT] != 0 || w[EXITED] != 0;
    let partial = ended(port) || ended(original);
    port[..LOG]
        .iter()
        .zip(&original[..LOG])
        .enumerate()
        .filter(|&(at, (p, o))| p != o && at != EAX && (!partial || ending_word(at)))
        .map(|(at, (&p, &o))| (at, p, o))
        .collect()
}

/// Vectors in which the port does not do what the original does: the
/// renderer stand-in as the vertex buffer calls a slot +0x10 that is not
/// GetDesc 0x11640.
fn draw_known(v: &V) -> Option<Known> {
    (v.w[ARGS + 2] == obj(STAND_IN, 0)).then_some(Known::Stops(0x74f2))
}

fn draw_check(index: usize, v: &V, port: &[u32], original: &[u32], hash: u64) {
    let mut diff = draw_differences(port, original);
    if log_hash(port) != hash {
        diff.push((LOG, 0, 0));
    }
    match draw_known(v) {
        Some(Known::Stops(at)) => {
            assert!(
                port[FAULT] == at && original[FAULT] == 0,
                "vector {index}: known stop changed (port stops at {:#x})",
                port[FAULT]
            );
        }
        None => {
            if let Some(&(at, p, o)) = diff.first() {
                panic!(
                    "RVA 0x7470, vector {index}: word {at}: port {p:#x}, original {o:#x} \
                     ({} words differ; word {LOG} = log hash)",
                    diff.len()
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Vectors.

struct Lcg(u32);

impl Lcg {
    fn words(&mut self, n: usize) -> Vec<u32> {
        (0..n)
            .map(|_| {
                self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
                self.0
            })
            .collect()
    }
}

/// The renderer caches: CULLMODE +0x174, LIGHTING +0x340, CLIPPING +0x33c,
/// mode +0xf0, TEXCOORDINDEX +0x4b8.
#[derive(Clone, Copy)]
struct Caches {
    cull: u32,
    light: u32,
    clip: u32,
    mode: u32,
    coord: u32,
}

/// The caches that flags 0 and caps bit 0 clear leave unchanged, in mode 0.
const SAME: Caches = Caches {
    cull: 2,
    light: 0,
    clip: 1,
    mode: 0,
    coord: 0,
};

/// A draw of primitive 4 from the buffer at VB (FVF `fvf`, caps `caps`)
/// with `flags`, `start`, `count` and `index_count` indices at INDICES, on
/// a renderer with the caches `c`.
#[allow(clippy::too_many_arguments)]
fn draw(c: Caches, fvf: u32, caps: u32, flags: u32, start: u32, count: u32, index_count: u32) -> V {
    V::new(0x7470)
        .args(&[THIS, 4, VB, flags, start, count, INDICES, index_count])
        .renderer(&[
            (0x174, c.cull),
            (0x340, c.light),
            (0x33c, c.clip),
            (0xf0, c.mode),
            (0x4b8, c.coord),
        ])
        .mem(
            VB,
            &[
                VERTEX_BUFFER_VTABLE,
                1,
                obj(BUFFER, 0),
                0x5dc,
                fvf,
                caps,
                THIS,
                0,
            ],
        )
        .block(VB, VERTEX_BUFFER_BYTES)
        .mem(INDICES, &Lcg(INDICES).words(INDICES_BYTES as usize / 4))
        .block(INDICES, INDICES_BYTES)
        .set(G_DEVICE, obj(DEVICE, 0))
        .set(G_HRESULT, 0x1234_5678)
        .on(SET_RS, 0, 0x11, &[])
        .on(SET_RS, 1, 0x22, &[])
        .on(SET_RS, 2, 0x33, &[])
        .on(SET_TSS, 0, 0x44, &[])
        .on(DRAW_INDEXED_VB, 0, 0x55, &[])
        .on(DRAW_VB, 0, 0x66, &[])
}

/// `draw` of the 0x1c2 pool (caps 0x10800) with 8 vertices from 539 and 18
/// indices.
fn simple(c: Caches, flags: u32) -> V {
    draw(c, 0x1c2, 0x1_0800, flags, 539, 8, 18)
}

/// Every cache different from what flags 0 sets.
const OTHER: Caches = Caches {
    cull: 1,
    light: 1,
    clip: 0,
    mode: 9,
    coord: 1,
};

fn draw_vectors() -> Vec<V> {
    let mut out = Vec::new();

    // No IDirect3DDevice7: nothing is read or called.
    out.push(simple(OTHER, 0x15).set(G_DEVICE, 0));
    out.push(simple(OTHER, 0).set(G_DEVICE, 0).args(&[THIS, 4, 0]));

    // CULLMODE: flag 4 set and clear against the caches 0..3.
    for flags in [0, 4] {
        for cull in 0..4 {
            out.push(simple(Caches { cull, ..SAME }, flags));
        }
    }

    // LIGHTING: flag 0x10 set and clear against the caches 0 and 1.
    for flags in [0, 0x10] {
        for light in 0..2 {
            out.push(simple(Caches { light, ..SAME }, flags));
        }
    }

    // CLIPPING: flag 1 and caps bit 0 each set and clear against the
    // caches 0 and 1.
    for flags in [0, 1] {
        for caps in [0x1_0800, 0x1_0801] {
            for clip in 0..2 {
                out.push(draw(
                    Caches { clip, ..SAME },
                    0x1c2,
                    caps,
                    flags,
                    539,
                    8,
                    18,
                ));
            }
        }
    }

    // TEXCOORDINDEX: the mode over the edges of both ranges, with an FVF
    // with texture coordinates against cache 0 and one without against
    // cache 1; equal caches in both ranges; a cache that is neither.
    for mode in [
        2,
        3,
        4,
        6,
        7,
        8,
        9,
        10,
        11,
        12,
        0,
        1,
        0xffff_ffff,
        0x8000_0000,
        0x7fff_ffff,
    ] {
        out.push(draw(Caches { mode, ..SAME }, 0x1c2, 0x1_0800, 0, 0, 8, 12));
        out.push(draw(
            Caches {
                mode,
                coord: 1,
                ..SAME
            },
            0x0c2,
            0x1_0800,
            0,
            0,
            8,
            12,
        ));
    }
    for (mode, fvf, coord) in [
        (3, 0x2c2, 1),
        (6, 0x042, 0),
        (9, 0x1c4, 1),
        (11, 0x002, 0),
        (4, 0x800, 2),
        (10, 0x0ff, 2),
        (5, 0xffff_f0ff, 0),
    ] {
        out.push(draw(
            Caches {
                mode,
                coord,
                ..SAME
            },
            fvf,
            0x1_0800,
            0,
            0,
            8,
            12,
        ));
    }

    // Every call in order, with all flag bits set or only the others.
    out.push(simple(OTHER, 0x15));
    out.push(simple(OTHER, 0xffff_ffff));
    out.push(simple(OTHER, 0xffff_ffea));
    out.push(simple(SAME, 0xffff_ffea));

    // The non-indexed draw, odd and even index counts, other primitives.
    out.push(draw(SAME, 0x1c2, 0x1_0800, 0, 539, 8, 0));
    out.push(draw(OTHER, 0x2c2, 0x1_0800, 0x15, 0, 0x5dc, 0));
    out.push(draw(SAME, 0x1c2, 0x1_0800, 0, 0, 3, 1));
    out.push(draw(SAME, 0x1c2, 0x1_0800, 0, 0, 3, 3));
    out.push(draw(SAME, 0x1c2, 0x1_0800, 0, 0xffff_ffff, 0xffff_ffff, 2));
    out.push(draw(SAME, 0x1c2, 0x1_0800, 0, 0, 3, 3).args(&[THIS, 5]));
    out.push(draw(SAME, 0x1c2, 0x1_0800, 0, 0, 3, 0).args(&[THIS, 0xffff_ffff]));
    // A buffer without its D3D buffer.
    out.push(draw(SAME, 0x1c2, 0x1_0800, 0, 0, 3, 3).mem(VB + 8, &[0]));

    // Failing HRESULTs: only the draw reply is observable, the render-state
    // replies are overwritten by it and TSS does not store its reply.
    let failing = |v: V| {
        v.all(SET_RS, INVALID_CALL, &[])
            .all(SET_TSS, E_FAIL, &[])
            .all(DRAW_INDEXED_VB, INVALID_CALL, &[])
            .all(DRAW_VB, E_FAIL, &[])
    };
    out.push(failing(simple(OTHER, 0x15)));
    out.push(failing(draw(OTHER, 0x1c2, 0x1_0800, 0, 0, 8, 0)));
    out.push(failing(simple(SAME, 0)));

    // Faults: a NULL or unmapped buffer after the cull and lighting
    // calls; a real vtable at the last arena dword, where GetDesc reads
    // past the arena.
    out.push(simple(OTHER, 0x15).args(&[THIS, 4, 0]));
    out.push(simple(OTHER, 0).args(&[THIS, 4, 0]));
    out.push(simple(Caches { light: 1, ..SAME }, 0).args(&[THIS, 4, 0x8000]));
    out.push(
        simple(OTHER, 4)
            .args(&[THIS, 4, VB_END])
            .mem(VB_END, &[VERTEX_BUFFER_VTABLE])
            .block(VB_END, 4),
    );

    // The renderer stand-in as the buffer: its slot +0x10 writes nothing
    // (the `flags` slot is re-read as the caps, the `renderer` slot as the
    // FVF), or the scripted caps and FVF.
    let stand_in = |c: Caches, flags: u32| simple(c, flags).args(&[THIS, 4, obj(STAND_IN, 0)]);
    out.push(stand_in(Caches { clip: 0, ..OTHER }, 0x15).all(STAND_IN_DESC, 7, &[]));
    out.push(stand_in(OTHER, 0).all(STAND_IN_DESC, 7, &[]));
    out.push(stand_in(OTHER, 0).all(STAND_IN_DESC, 0, &[1, 0x200]));
    out.push(stand_in(Caches { clip: 1, ..OTHER }, 0x15).all(STAND_IN_DESC, 0, &[0, 0x1c2]));

    // The AutoDemo draws: Terrain 0x1d110 and 0x25c10 on the three pools.
    for (fvf, caps, flags, c, start, count, index_count) in [
        (
            0x2c2,
            0x1_0800,
            0x404,
            Caches {
                cull: 2,
                light: 0,
                clip: 1,
                mode: 2,
                coord: 0,
            },
            539,
            8,
            18,
        ),
        (
            0x1c2,
            0x1_0800,
            0,
            Caches {
                cull: 1,
                light: 0,
                clip: 1,
                mode: 9,
                coord: 0,
            },
            0,
            8,
            12,
        ),
        (
            0x1c2,
            0x1_0800,
            4,
            Caches {
                cull: 2,
                light: 0,
                clip: 1,
                mode: 9,
                coord: 1,
            },
            8,
            24,
            24,
        ),
        (
            0x1c4,
            0x1_0000,
            0xc,
            Caches {
                cull: 1,
                light: 0,
                clip: 1,
                mode: 7,
                coord: 1,
            },
            329,
            1166,
            1872,
        ),
        (
            0x2c2,
            0x1_0800,
            0x404,
            Caches {
                cull: 1,
                light: 0,
                clip: 1,
                mode: 3,
                coord: 1,
            },
            1495,
            8,
            18,
        ),
        (
            0x1c2,
            0x1_0800,
            4,
            Caches {
                cull: 2,
                light: 0,
                clip: 1,
                mode: 4,
                coord: 1,
            },
            0,
            8,
            12,
        ),
        (
            0x2c2,
            0x1_0800,
            0,
            Caches {
                cull: 1,
                light: 0,
                clip: 1,
                mode: 1,
                coord: 1,
            },
            16,
            32,
            48,
        ),
        (
            0x1c4,
            0x1_0000,
            0xc,
            Caches {
                cull: 1,
                light: 0,
                clip: 1,
                mode: 0,
                coord: 1,
            },
            1000,
            495,
            1200,
        ),
    ] {
        out.push(draw(c, fvf, caps, flags, start, count, index_count));
    }
    out
}

fn vectors_of(rva: u32) -> Vec<V> {
    match rva {
        0x7470 => draw_vectors(),
        _ => Vec::new(),
    }
}

/// The original's results, 64 packets per harness process (a process with
/// all of them in memory has the arena address taken).
fn original_draw(rva: u32, packets: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    packets
        .chunks(64)
        .flat_map(|chunk| original_results("Ngi32.dll", rva, MEMORY, "ngiconstruct", chunk))
        .collect()
}

#[test]
fn draw_port_matches_captured_vectors() {
    let mut seen = 0;
    for &rva in &DRAW_FUNCTIONS {
        let inputs = vectors_of(rva);
        let captured: Vec<_> = DRAW_CAPTURED.iter().filter(|c| c.0 == rva).collect();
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
            let port = run_draw(&inputs[index]);
            draw_check(index, &inputs[index], &port, &expected, hash);
            seen += 1;
        }
    }
    assert_eq!(seen, DRAW_CAPTURED.len());
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn draw_captured_matches_original() {
    let print = std::env::var_os("FPARKAN_PRINT_CAPTURED").is_some();
    for &rva in &DRAW_FUNCTIONS {
        let inputs = vectors_of(rva);
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_draw(rva, &packets);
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
            let captured = DRAW_CAPTURED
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

/// Port against the original directly, without `DRAW_CAPTURED`; prints
/// every difference.
#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn draw_port_against_original() {
    let mut failed = Vec::new();
    for &rva in &DRAW_FUNCTIONS {
        let inputs = vectors_of(rva);
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_draw(rva, &packets);
        for (index, (eax, output)) in results.iter().enumerate() {
            let mut original = read_words(output);
            original[EAX] = *eax;
            let port = run_draw(&inputs[index]);
            let mut diff = draw_differences(&port, &original);
            if log_hash(&port) != log_hash(&original) {
                diff.push((LOG, 0, 0));
            }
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
                if draw_known(&inputs[index]).is_none() {
                    failed.push((rva, index));
                }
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
const DRAW_CAPTURED: &[Captured] = &[
    (0x7470, 0, 0x0, 0xcbf29ce484222325, &[]),
    (0x7470, 1, 0x0, 0xcbf29ce484222325, &[]),
    (0x7470, 2, 0x55, 0x4f2bff069c25c7b3, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5469, 1, 0x2)]),
    (0x7470, 3, 0x55, 0x4f2bff069c25c7b3, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5469, 1, 0x2)]),
    (0x7470, 4, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 5, 0x55, 0x4f2bff069c25c7b3, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5469, 1, 0x2)]),
    (0x7470, 6, 0x55, 0x308dbf88f7e1394c, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5469, 1, 0x1)]),
    (0x7470, 7, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 8, 0x55, 0x308dbf88f7e1394c, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5469, 1, 0x1)]),
    (0x7470, 9, 0x55, 0x308dbf88f7e1394c, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5469, 1, 0x1)]),
    (0x7470, 10, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 11, 0x55, 0x26571229629ab6d2, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5584, 1, 0x0)]),
    (0x7470, 12, 0x55, 0x6e42f6d41c06f7b7, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5584, 1, 0x1)]),
    (0x7470, 13, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 14, 0x55, 0xd6bd93d0656f3e42, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5583, 1, 0x1)]),
    (0x7470, 15, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 16, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 17, 0x55, 0x7566316186231a67, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5583, 1, 0x0)]),
    (0x7470, 18, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 19, 0x55, 0x7566316186231a67, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5583, 1, 0x0)]),
    (0x7470, 20, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 21, 0x55, 0x7566316186231a67, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5583, 1, 0x0)]),
    (0x7470, 22, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 23, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 24, 0x55, 0x86c18f18987ece6f, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x1)]),
    (0x7470, 25, 0x55, 0x773e5dc1189860e6, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x0)]),
    (0x7470, 26, 0x55, 0x86c18f18987ece6f, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x1)]),
    (0x7470, 27, 0x55, 0x773e5dc1189860e6, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x0)]),
    (0x7470, 28, 0x55, 0x86c18f18987ece6f, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x1)]),
    (0x7470, 29, 0x55, 0x773e5dc1189860e6, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x0)]),
    (0x7470, 30, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 31, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 32, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 33, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 34, 0x55, 0x86c18f18987ece6f, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x1)]),
    (0x7470, 35, 0x55, 0x773e5dc1189860e6, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x0)]),
    (0x7470, 36, 0x55, 0x86c18f18987ece6f, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x1)]),
    (0x7470, 37, 0x55, 0x773e5dc1189860e6, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x0)]),
    (0x7470, 38, 0x55, 0x86c18f18987ece6f, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x1)]),
    (0x7470, 39, 0x55, 0x773e5dc1189860e6, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x0)]),
    (0x7470, 40, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 41, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 42, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 43, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 44, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 45, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 46, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 47, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 48, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 49, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 50, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 51, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 52, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 53, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 54, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 55, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 56, 0x55, 0x86c18f18987ece6f, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x1)]),
    (0x7470, 57, 0x55, 0x773e5dc1189860e6, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5678, 1, 0x0)]),
    (0x7470, 58, 0x55, 0x1cd813d5fcfa265c, &[(37, 1, 0x1), (38, 1, 0x10), (323, 1, 0x55)]),
    (0x7470, 59, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 60, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 61, 0x55, 0x61a37b9d421bf323, &[(37, 1, 0x4), (38, 1, 0x31), (323, 1, 0x55), (5469, 1, 0x2), (5583, 1, 0x1), (5584, 1, 0x0)]),
    (0x7470, 62, 0x55, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 63, 0x66, 0xd40a7d0967d6bacc, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x66)]),
    (0x7470, 64, 0x66, 0xe981cc16ab7e7666, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x66)]),
    (0x7470, 65, 0x55, 0xe24ce1e67f6e704f, &[(37, 1, 0x1), (38, 1, 0xb), (323, 1, 0x55)]),
    (0x7470, 66, 0x55, 0x5111d05cc80add3a, &[(37, 1, 0x1), (38, 1, 0xc), (323, 1, 0x55)]),
    (0x7470, 67, 0x55, 0x05118531fd07091b, &[(37, 1, 0x1), (38, 1, 0xb), (323, 1, 0x55)]),
    (0x7470, 68, 0x55, 0x43a2a0116bceb913, &[(37, 1, 0x1), (38, 1, 0xc), (323, 1, 0x55)]),
    (0x7470, 69, 0x66, 0x7a6ed69b764e1f32, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x66)]),
    (0x7470, 70, 0x55, 0x73132a5e75f93afa, &[(37, 1, 0x1), (38, 1, 0xc), (323, 1, 0x55)]),
    (0x7470, 71, 0x8876086c, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x8876086c)]),
    (0x7470, 72, 0x80004005, 0xeba238b2a420db11, &[(37, 1, 0x4), (38, 1, 0x28), (323, 1, 0x80004005), (5469, 1, 0x2), (5583, 1, 0x1), (5584, 1, 0x0)]),
    (0x7470, 73, 0x8876086c, 0xcfb084f8b58166cb, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x8876086c)]),
    (0x7470, 74, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x74e5)]),
    (0x7470, 75, 0x0, 0xd1e5f5aecd864c78, &[(12, 1, 0x74e5), (37, 1, 0x2), (38, 1, 0x14), (323, 1, 0x22), (5469, 1, 0x2), (5584, 1, 0x0)]),
    (0x7470, 76, 0x0, 0xa1b9e4d6b2b323e0, &[(12, 1, 0x74e5), (37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x11), (5584, 1, 0x0)]),
    (0x7470, 77, 0x0, 0xa1b9e4d6b2b323e0, &[(12, 1, 0x11644), (37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x11), (5584, 1, 0x0)]),
    (0x7470, 78, 0x55, 0x3c3b822bed823590, &[(37, 1, 0x3), (38, 1, 0x27), (323, 1, 0x55), (5678, 1, 0x0)]),
    (0x7470, 79, 0x55, 0x15f147a262d58ae8, &[(37, 1, 0x6), (38, 1, 0x45), (323, 1, 0x55), (5469, 1, 0x2), (5583, 1, 0x1), (5584, 1, 0x0), (5678, 1, 0x0)]),
    (0x7470, 80, 0x55, 0x42faa37b3073d9d3, &[(37, 1, 0x4), (38, 1, 0x31), (323, 1, 0x55), (5469, 1, 0x2), (5584, 1, 0x0)]),
    (0x7470, 81, 0x55, 0x4b813dc70cb7c466, &[(37, 1, 0x3), (38, 1, 0x27), (323, 1, 0x55), (5583, 1, 0x0)]),
    (0x7470, 82, 0x55, 0x308dbf88f7e1394c, &[(37, 1, 0x2), (38, 1, 0x1d), (323, 1, 0x55), (5469, 1, 0x1)]),
    (0x7470, 83, 0x55, 0x042f30537d077cf7, &[(37, 1, 0x3), (38, 1, 0x24), (323, 1, 0x55), (5469, 1, 0x2), (5678, 1, 0x1)]),
    (0x7470, 84, 0x55, 0x07fcd5fdcd8c30a6, &[(37, 1, 0x2), (38, 1, 0x20), (323, 1, 0x55), (5469, 1, 0x1)]),
    (0x7470, 85, 0x55, 0x2280d355e25a2cd1, &[(37, 1, 0x1), (38, 1, 0x3b2), (323, 1, 0x55)]),
    (0x7470, 86, 0x55, 0x9a54162f4a598962, &[(37, 1, 0x1), (38, 1, 0x13), (323, 1, 0x55)]),
    (0x7470, 87, 0x55, 0x6cf452a1252ed1b7, &[(37, 1, 0x2), (38, 1, 0x1a), (323, 1, 0x55), (5469, 1, 0x1)]),
    (0x7470, 88, 0x55, 0xdc3afd030c827d45, &[(37, 1, 0x2), (38, 1, 0x2c), (323, 1, 0x55), (5469, 1, 0x2)]),
    (0x7470, 89, 0x55, 0x58b06891fe4f2a3c, &[(37, 1, 0x1), (38, 1, 0x262), (323, 1, 0x55)]),
];
