//! Ngi32.dll vertex buffer object against the original on the
//! `ngiconstruct` ABI (tools/oracle/ngi_construct.inl): the renderer's
//! CreateVertexBuffer 0x7c00, the constructor 0x11500, the D3D buffer
//! 0x11680, Release 0x11550, QueryInterface 0x115c0, Lock 0x11600, Unlock
//! 0x11630, GetDesc 0x11640 and the drop 0x11660. This is a child module of
//! `ngi_construct_oracle` and shares its packet builder [`V`], its logging
//! fake [`Fake`] and the packet layout.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The buffer objects, the driver record (its word +0x14 points to the
//! device GUID at +0x4dc, as 0x5040 sets it) and the renderer (real vtable
//! 0x100315e0, so the QueryInterface forwarding runs the original 0x7db0)
//! are heap blocks in the arena. A GUID at the last 12 bytes of the arena
//! runs into unmapped memory with its fourth dword, which shows that the
//! REPE CMPSD of 0x7c00 reads it only after three equal dwords. The
//! renderer stand-in of the harness (kind 8) only logs its slot 0; the
//! port stops at the call 0x115e0 there (`Known::Stops`).
//!
//! Outside calls are logged and answered from the script on both sides:
//! operator new 0x2a8b0 and delete 0x2a78a, IDirect3DDevice7::GetDirect3D
//! (+0x1c), IDirect3D7::CreateVertexBuffer (+0x14, the four
//! D3DVERTEXBUFFERDESC words as payload) and Release, and the
//! IDirect3DVertexBuffer7 Release, Lock (the data word from the script) and
//! Unlock.
//!
//! The vectors take every conditional jump of the nine functions both ways
//! in the original (checked by single-stepping the original over all
//! vectors), except two directions no input reaches: 0x7c78 JZ taken (ESI
//! is what 0x11500 returns, its ECX, the block that 0x7c5f has just found
//! non-zero) and 0x116e9 JZ taken (a NULL IDirect3D7 faults at 0x116d8,
//! and the local is not written between there and 0x116e3).
//!
//! As in `ngi_construct_oracle`, `VB_CAPTURED` holds the original's EAX,
//! log hash and the packet words it changed; the normal test runs the port
//! on every vector and compares, the ignored tests re-run the original. The
//! arena words of a block the port frees (Release to 0) are not compared:
//! the port's [`Heap`] drops the block, the original's memory keeps it.

use super::*;
use crate::ngi32::resource::ResourceLists;
use crate::ngi32::vertex_buffer::{
    construct_11500, create_11680, create_vertex_buffer_7c00, drop_buffer_11660, get_desc_11640,
    lock_11600, query_interface_115c0, release_11550, unlock_11630, RGB_DEVICE,
    VERTEX_BUFFER_BYTES, VERTEX_BUFFER_VTABLE,
};

const VB_FUNCTIONS: [u32; 9] = [
    0x11500, 0x11680, 0x7c00, 0x11550, 0x115c0, 0x11600, 0x11630, 0x11640, 0x11660,
];

const STAND_IN: u32 = 8;

const G_TEXTURES: usize = d(0x3a48c);
const G_PALETTES: usize = d(0x3a490);
const G_BUFFERS: usize = d(0x3a494);

// Arena layout of the vectors.
const VB: [u32; 4] = [
    ARENA + 0x1000,
    ARENA + 0x1040,
    ARENA + 0x1080,
    ARENA + 0x10c0,
];
const DRIVER: u32 = ARENA + 0x2000;
const DRIVER_GUID: u32 = DRIVER + 0x4dc;
const OUT: u32 = ARENA + 0x2600;
const OUT2: u32 = ARENA + 0x2610;
const RENDER: u32 = ARENA + 0x3000;
const NEW_VB: u32 = ARENA + 0x4000;
const DATA_AT: u32 = ARENA + 0x5000;
const GUID_END: u32 = ARENA + ARENA_BYTES - 12;

const CREATE_VB: u32 = key(D3D, 0x14);
const GET_D3D: u32 = key(DEVICE, 0x1c);
const LOCK: u32 = key(BUFFER, 0x0c);
const UNLOCK: u32 = key(BUFFER, 0x10);

/// The port on one vector: the packet as the harness would return it, and
/// the heap blocks the port freed.
fn run_vb(v: &V) -> (Vec<u32>, Vec<(u32, u32)>) {
    let mut w = v.w.clone();
    let rva = w[RVA];
    let mut lists = ResourceLists {
        textures: w[G_TEXTURES],
        palettes: w[G_PALETTES],
        vertex_buffers: w[G_BUFFERS],
    };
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
    // The renderer stand-in: its vtable is not the renderer's.
    heap.blocks.insert(obj(STAND_IN, 0), vec![0; 4]);
    let mut fake = Fake::new(&w);
    let (ecx, edx) = (w[ECX], w[EDX]);
    let a: [u32; 8] = w[ARGS..ARGS + 8].try_into().unwrap();
    // Out words outside the heap blocks, in the packet's arena.
    let mut outs: Vec<(u32, u32)> = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| match rva {
        0x7c00 => create_vertex_buffer_7c00(
            &mut lists,
            &mut globals,
            &mut heap,
            &mut fake,
            a[0],
            a[1],
            a[2],
            a[3],
        ),
        0x11500 => construct_11500(&mut lists, &mut heap, ecx, a[0], a[1], a[2], a[3]),
        0x11680 => create_11680(&mut globals, &mut heap, &mut fake, ecx),
        0x11550 => release_11550(&mut lists, &mut heap, &mut fake, ecx),
        0x115c0 => {
            let mut out = w[arena_index(a[0])];
            let eax = query_interface_115c0(&heap, ecx, edx, &mut out);
            outs.push((a[0], out));
            eax
        }
        0x11600 => lock_11600(&mut globals, &mut heap, &mut fake, ecx, edx),
        0x11630 => unlock_11630(&mut globals, &mut heap, &mut fake, ecx),
        0x11640 => {
            let mut caps = (edx != 0).then(|| w[arena_index(edx)]);
            let mut fvf = (a[0] != 0).then(|| w[arena_index(a[0])]);
            let eax = get_desc_11640(&heap, ecx, caps.as_mut(), fvf.as_mut());
            outs.extend(caps.map(|value| (edx, value)));
            outs.extend(fvf.map(|value| (a[0], value)));
            eax
        }
        0x11660 => drop_buffer_11660(&mut heap, &mut fake, ecx),
        _ => panic!("no vertex buffer function at RVA {rva:#x}"),
    }));
    for (address, value) in outs {
        w[arena_index(address)] = value;
    }
    w[G_HRESULT] = globals.hresult;
    w[G_TEXTURES] = lists.textures;
    w[G_PALETTES] = lists.palettes;
    w[G_BUFFERS] = lists.vertex_buffers;
    for (&start, words) in heap.blocks.range(ARENA..ARENA + ARENA_BYTES) {
        let at = arena_index(start);
        w[at..at + words.len()].copy_from_slice(words);
    }
    match result {
        Ok(eax) => w[EAX] = eax,
        Err(payload) => w[FAULT] = outcome(payload.as_ref()).0,
    }
    w[CALLS] = fake.calls;
    w[LOG_USED] = fake.log.len() as u32;
    w[LOG..LOG + fake.log.len()].copy_from_slice(&fake.log);
    let freed = v
        .blocks
        .iter()
        .copied()
        .chain(fake.allocs.iter().copied())
        .filter(|(address, _)| !heap.blocks.contains_key(address))
        .collect();
    (w, freed)
}

/// The words below the log that differ: (word, port, original).
fn vb_differences(port: &(Vec<u32>, Vec<(u32, u32)>), original: &[u32]) -> Vec<(usize, u32, u32)> {
    let (port, freed) = port;
    let ended = |w: &[u32]| w[FAULT] != 0 || w[EXITED] != 0;
    let partial = ended(port) || ended(original);
    let freed_word = |at: usize| {
        (MEMORY_WORDS..LOG).contains(&at) && {
            let address = ARENA + 4 * (at - MEMORY_WORDS) as u32;
            freed
                .iter()
                .any(|&(start, bytes)| (start..start + bytes.div_ceil(4) * 4).contains(&address))
        }
    };
    port[..LOG]
        .iter()
        .zip(&original[..LOG])
        .enumerate()
        .filter(|&(at, (p, o))| p != o && (!partial || ending_word(at)) && !freed_word(at))
        .map(|(at, (&p, &o))| (at, p, o))
        .collect()
}

/// Vectors in which the port does not do what the original does: (rva,
/// index, how). 0x115c0 with the renderer stand-in as the outer object
/// calls a slot 0 that is not 0x7db0.
const VB_KNOWN: &[(u32, usize, Known)] = &[(0x115c0, 8, Known::Stops(0x115e0))];

fn vb_check(
    rva: u32,
    index: usize,
    port: &(Vec<u32>, Vec<(u32, u32)>),
    original: &[u32],
    hash: u64,
) {
    let mut diff = vb_differences(port, original);
    if log_hash(&port.0) != hash {
        diff.push((LOG, 0, 0));
    }
    match VB_KNOWN
        .iter()
        .find(|k| k.0 == rva && k.1 == index)
        .map(|k| k.2)
    {
        Some(Known::Stops(at)) => {
            assert!(
                port.0[FAULT] == at && original[FAULT] == 0,
                "RVA {rva:#x}, vector {index}: known stop changed (port stops at {:#x})",
                port.0[FAULT]
            );
        }
        None => {
            if let Some(&(at, p, o)) = diff.first() {
                panic!(
                    "RVA {rva:#x}, vector {index}: word {at}: port {p:#x}, original {o:#x} \
                     ({} words differ; word {LOG} = log hash)",
                    diff.len()
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Vectors.

/// A live vertex buffer at `at`: reference count, D3D buffer, next; the
/// first Terrain pool's description and the renderer as the outer object.
fn buffer(v: V, at: u32, refs: u32, d3d: u32, next: u32) -> V {
    v.mem(
        at,
        &[
            VERTEX_BUFFER_VTABLE,
            refs,
            d3d,
            0x5dc,
            0x1c2,
            0x1_0800,
            RENDER,
            next,
        ],
    )
    .block(at, VERTEX_BUFFER_BYTES)
}

/// The renderer block with the real vtable.
fn with_renderer(v: V) -> V {
    v.mem(RENDER, &[RENDERER_VTABLE])
        .block(RENDER, RENDERER_BYTES)
}

/// IDirectDraw7 and IDirect3DDevice7 present.
fn with_device(v: V) -> V {
    v.set(G_DRAW, obj(DRAW, 0)).set(G_DEVICE, obj(DEVICE, 0))
}

/// The selected driver record whose word +0x14 points to `guid_at`; the
/// GUID words go to `guid_at` when it is the record's own +0x4dc.
fn driver(v: V, guid_at: u32, guid: &[u32]) -> V {
    let v = v
        .mem(DRIVER + 0x14, &[guid_at])
        .block(DRIVER, RECORD_BYTES)
        .set(G_DRIVER, DRIVER);
    if guid_at == GUID_END {
        v.mem(GUID_END, &guid[..3]).block(GUID_END, 12)
    } else if guid_at == DRIVER_GUID {
        v.mem(DRIVER_GUID, guid)
    } else {
        v
    }
}

/// An unconstructed block: sentinel words, so every write shows.
fn raw(v: V, at: u32) -> V {
    v.mem(at, &Lcg(at).words(VERTEX_BUFFER_BYTES as usize / 4))
        .block(at, VERTEX_BUFFER_BYTES)
}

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

/// `guid` with dword `k` changed.
fn differing(guid: &[u32; 4], k: usize) -> [u32; 4] {
    let mut g = *guid;
    g[k] ^= 0x0100_0000;
    g
}

fn create_vectors() -> Vec<V> {
    // CreateVertexBuffer(renderer, caps, fvf, count) on the record GUID.
    let make = |guid: &[u32; 4], caps: u32, fvf: u32, count: u32| {
        driver(
            with_device(with_renderer(V::new(0x7c00))),
            DRIVER_GUID,
            guid,
        )
        .all(NEW, NEW_VB, &[])
        .args(&[RENDER, caps, fvf, count])
    };
    let other = TNL_HAL_DEVICE;
    let at_end = |guid: &[u32; 4], fvf: u32| {
        driver(with_device(with_renderer(V::new(0x7c00))), GUID_END, guid)
            .all(NEW, NEW_VB, &[])
            .args(&[RENDER, 0, fvf, 0x5dc])
    };
    vec![
        // RGB device, FVF bit 1 set and clear.
        make(&RGB_DEVICE, 0, 0x1c2, 0x5dc),
        make(&RGB_DEVICE, 0, 0x1c4, 0x5dc),
        // HAL device, FVF bit 1 set and clear.
        make(&HAL_DEVICE, 0, 0x1c2, 0x5dc),
        make(&HAL_DEVICE, 0, 0x1c4, 0x5dc),
        // Another device.
        make(&other, 0, 0x1c2, 0x5dc),
        make(&other, 0, 0x1c4, 0x5dc),
        // A GUID that differs only in the last dword, or only in dword 1.
        make(&differing(&RGB_DEVICE, 3), 0, 0x1c2, 0x5dc),
        make(&differing(&HAL_DEVICE, 3), 0, 0x1c2, 0x5dc),
        make(&differing(&HAL_DEVICE, 1), 0, 0x1c2, 0x5dc),
        // Caps bits already set.
        make(&RGB_DEVICE, 0x1_0800, 0x1c4, 0x5dc),
        make(&other, 0x1_0800, 0x1c2, 0x5dc),
        make(&HAL_DEVICE, 0xffff_ffff, 0xffff_ffff, 0xffff_ffff),
        // operator new fails.
        make(&HAL_DEVICE, 0, 0x1c2, 0x5dc).all(NEW, 0, &[]),
        // No IDirectDraw7: no D3D buffer.
        make(&HAL_DEVICE, 0, 0x1c2, 0x5dc).set(G_DRAW, 0),
        // Pushed in front of a buffer.
        buffer(
            make(&HAL_DEVICE, 0, 0x1c2, 0x5dc),
            VB[1],
            1,
            obj(BUFFER, 0),
            0,
        )
        .set(G_BUFFERS, VB[1]),
        // The Terrain pools of the AutoDemo run.
        make(&HAL_DEVICE, 0, 0x1c2, 0x5dc),
        make(&HAL_DEVICE, 0, 0x1c4, 0x9c4),
        make(&HAL_DEVICE, 0, 0x2c2, 0x5dc),
        make(&HAL_DEVICE, 0, 0x112, 0x5dc),
        make(&HAL_DEVICE, 0, 0x212, 0x5dc),
        make(&HAL_DEVICE, 0, 0x252, 0x5dc),
        // No driver record; a NULL GUID pointer.
        make(&HAL_DEVICE, 0, 0x1c2, 0x5dc).set(G_DRIVER, 0),
        driver(make(&HAL_DEVICE, 0, 0x1c2, 0x5dc), 0, &[]),
        // A GUID running into unmapped memory with its fourth dword: the
        // RGB compare faults after three equal dwords, the HAL compare too
        // (FVF bit 1), and a first unequal dword stops both before it.
        at_end(&RGB_DEVICE, 0x1c4),
        at_end(&HAL_DEVICE, 0x1c2),
        at_end(&HAL_DEVICE, 0x1c4),
        at_end(&other, 0x1c2),
    ]
}

fn constructor_vectors() -> Vec<V> {
    let base = || raw(with_renderer(V::new(0x11500)).ecx(VB[0]), VB[0]);
    vec![
        // Empty list.
        base().args(&[0x1_0800, 0x1c2, 0x5dc, RENDER]),
        // Pushed in front of a buffer.
        buffer(base(), VB[1], 1, 0, 0)
            .set(G_BUFFERS, VB[1])
            .args(&[0x1_0000, 0x2c2, 0x9c4, RENDER]),
        // No outer object.
        base().args(&[0xffff_ffff, 0, 0, 0]),
    ]
}

fn d3d_buffer_vectors() -> Vec<V> {
    let base = |d3d: u32| {
        with_device(buffer(V::new(0x11680), VB[0], 1, d3d, 0))
            .set(G_BUFFERS, VB[0])
            .ecx(VB[0])
    };
    vec![
        base(0),
        // No IDirectDraw7.
        base(0).set(G_DRAW, 0),
        // GetDirect3D fails but writes its object; an IDirect3D7 named by
        // the script.
        base(0).all(GET_D3D, E_FAIL, &[]),
        base(0).all(GET_D3D, 0, &[obj(D3D, 1)]),
        // GetDirect3D gives NULL: CreateVertexBuffer faults.
        base(0).all(GET_D3D, E_FAIL, &[0]),
        // CreateVertexBuffer fails, writing NULL or an object.
        base(0).all(CREATE_VB, INVALID_CALL, &[0]),
        base(0).all(CREATE_VB, INVALID_CALL, &[]),
        // Release of the IDirect3D7 returns a count (EAX).
        base(0).all(key(D3D, 8), 7, &[]),
        // A buffer already at +8 is overwritten, not released.
        base(obj(BUFFER, 0)),
        // No IDirect3DDevice7.
        base(0).set(G_DEVICE, 0),
    ]
}

fn release_vectors() -> Vec<V> {
    // The list `order` (indices into VB), `this` = VB[0].
    let list = |refs: u32, d3d: u32, order: &[usize]| {
        let mut v = V::new(0x11550).ecx(VB[0]);
        for (k, &i) in order.iter().enumerate() {
            let next = order.get(k + 1).map_or(0, |&j| VB[j]);
            let (r, b) = if i == 0 {
                (refs, d3d)
            } else {
                (1, obj(BUFFER, i as u32))
            };
            v = buffer(v, VB[i], r, b, next);
        }
        if !order.contains(&0) {
            v = buffer(v, VB[0], refs, d3d, 0);
        }
        // A vtable word other than the one Release writes at 0x11566, so
        // the store shows.
        v.mem(VB[0], &[0x5eed_0bad])
            .set(G_BUFFERS, order.first().map_or(0, |&i| VB[i]))
    };
    let d3d = obj(BUFFER, 0);
    vec![
        // Still referenced.
        list(2, d3d, &[0, 1]),
        list(0x8000_0000, d3d, &[0, 1]),
        // Head node: alone, with a successor, and a count going negative;
        // with and without a D3D buffer.
        list(1, 0, &[0]),
        list(1, d3d, &[0, 1]),
        list(0, d3d, &[0, 2]),
        list(1, d3d, &[0]).all(key(BUFFER, 8), 5, &[]),
        // Inner node: second (tail), second with a successor, third, fourth.
        list(1, d3d, &[1, 0]),
        list(1, 0, &[1, 0, 2]),
        list(1, d3d, &[1, 2, 0, 3]),
        list(1, d3d, &[1, 2, 3, 0]),
        // Not in the list: the walk runs into NULL.
        list(1, d3d, &[1]),
        list(1, d3d, &[]),
    ]
}

fn query_vectors() -> Vec<V> {
    let base = |id: u32, outer: u32| {
        with_renderer(buffer(V::new(0x115c0), VB[0], 1, obj(BUFFER, 0), 0))
            .mem(VB[0] + 0x18, &[outer])
            .mem(OUT, &[0xdead_beef])
            .ecx(VB[0])
            .edx(id)
            .args(&[OUT])
    };
    vec![
        base(0x10d, RENDER),
        base(0, RENDER),
        base(0x10d, 0),
        base(0, 0),
        // Forwarded to 0x7db0: its own id, other ids.
        base(0x101, RENDER),
        base(5, RENDER),
        base(0x103, RENDER),
        // No outer object.
        base(0x102, 0),
        // The stand-in's slot 0 logs the forwarded call.
        base(0x101, obj(STAND_IN, 0)).all(key(STAND_IN, 0), 0x1234, &[]),
    ]
}

fn lock_vectors() -> Vec<V> {
    let base = |flags: u32, d3d: u32| {
        buffer(V::new(0x11600), VB[0], 1, d3d, 0)
            .ecx(VB[0])
            .edx(flags)
            .all(LOCK, 0, &[DATA_AT])
    };
    let d3d = obj(BUFFER, 0);
    vec![
        base(0, d3d),
        base(0x2000, d3d),
        base(0x1000, d3d),
        base(0x21, d3d),
        base(0xffff_ffff, d3d),
        // Lock fails without writing the data word.
        base(0x2000, d3d).all(LOCK, INVALID_CALL, &[]),
        // No D3D buffer.
        base(0, 0),
    ]
}

fn unlock_vectors() -> Vec<V> {
    let base = |d3d: u32| buffer(V::new(0x11630), VB[0], 1, d3d, 0).ecx(VB[0]);
    vec![
        base(obj(BUFFER, 0)),
        base(obj(BUFFER, 1)).all(UNLOCK, E_FAIL, &[]),
        base(0),
    ]
}

fn desc_vectors() -> Vec<V> {
    let base = |caps_out: u32, fvf_out: u32| {
        buffer(V::new(0x11640), VB[0], 1, obj(BUFFER, 0), 0)
            .mem(VB[0] + 0xc, &[0x9c4, 0x2c2, 0x1_0800])
            .mem(OUT, &[0xdead_beef])
            .mem(OUT2, &[0xfeed_f00d])
            .ecx(VB[0])
            .edx(caps_out)
            .args(&[fvf_out])
    };
    vec![base(OUT, OUT2), base(OUT, 0), base(0, OUT2), base(0, 0)]
}

fn drop_vectors() -> Vec<V> {
    let base = |d3d: u32| buffer(V::new(0x11660), VB[0], 1, d3d, 0).ecx(VB[0]);
    vec![
        base(obj(BUFFER, 0)),
        base(obj(BUFFER, 1)).all(key(BUFFER, 8), 3, &[]),
        base(0),
    ]
}

fn vb_vectors(rva: u32) -> Vec<V> {
    match rva {
        0x7c00 => create_vectors(),
        0x11500 => constructor_vectors(),
        0x11680 => d3d_buffer_vectors(),
        0x11550 => release_vectors(),
        0x115c0 => query_vectors(),
        0x11600 => lock_vectors(),
        0x11630 => unlock_vectors(),
        0x11640 => desc_vectors(),
        0x11660 => drop_vectors(),
        _ => Vec::new(),
    }
}

#[test]
fn vb_port_matches_captured_vectors() {
    let mut seen = 0;
    for &rva in &VB_FUNCTIONS {
        let inputs = vb_vectors(rva);
        let captured: Vec<_> = VB_CAPTURED.iter().filter(|c| c.0 == rva).collect();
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
            vb_check(rva, index, &run_vb(&inputs[index]), &expected, hash);
            seen += 1;
        }
    }
    assert_eq!(seen, VB_CAPTURED.len());
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn vb_captured_matches_original() {
    let print = std::env::var_os("FPARKAN_PRINT_CAPTURED").is_some();
    for &rva in &VB_FUNCTIONS {
        let inputs = vb_vectors(rva);
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_results("Ngi32.dll", rva, MEMORY, "ngiconstruct", &packets);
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
            let captured = VB_CAPTURED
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

/// Port against the original directly, without `VB_CAPTURED`; prints every
/// difference (`FPARKAN_RVA=7c00` limits it to one function).
#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn vb_port_against_original() {
    let only = std::env::var("FPARKAN_RVA")
        .ok()
        .map(|s| u32::from_str_radix(&s, 16).unwrap());
    let mut failed = Vec::new();
    for &rva in VB_FUNCTIONS
        .iter()
        .filter(|&&rva| only.is_none_or(|o| o == rva))
    {
        let inputs = vb_vectors(rva);
        let ports: Vec<_> = inputs.iter().map(run_vb).collect();
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_results("Ngi32.dll", rva, MEMORY, "ngiconstruct", &packets);
        for (index, (eax, output)) in results.iter().enumerate() {
            let mut original = read_words(output);
            original[EAX] = *eax;
            let diff = vb_differences(&ports[index], &original);
            let log_differs = log_hash(&ports[index].0) != log_hash(&original);
            if !diff.is_empty() || log_differs {
                let list: Vec<String> = diff
                    .iter()
                    .take(12)
                    .map(|(at, p, o)| format!("{at}: port {p:#x} original {o:#x}"))
                    .collect();
                println!(
                    "RVA {rva:#x} vector {index}: {} differ (log differs: {log_differs}; \
                     faults port {:#x} original {:#x}): {}",
                    diff.len(),
                    ports[index].0[FAULT],
                    original[FAULT],
                    list.join("; ")
                );
                failed.push((rva, index));
            }
        }
    }
    println!("mismatching vectors: {failed:x?}");
    let unknown: Vec<_> = failed
        .iter()
        .filter(|&&(rva, index)| !VB_KNOWN.iter().any(|k| k.0 == rva && k.1 == index))
        .collect();
    assert!(
        unknown.is_empty(),
        "port differs from the original: {unknown:x?}"
    );
}

// EAX, log hash and the words each vector changes, captured from the
// original DLL through `ngiconstruct`.
#[rustfmt::skip]
const VB_CAPTURED: &[Captured] = &[
    (0x11500, 0, 0x3e001000, 0xcbf29ce484222325, &[(335, 1, 0x3e001000), (6400, 1, 0x10031894), (6401, 1, 0x1), (6402, 1, 0x0), (6403, 1, 0x5dc), (6404, 1, 0x1c2), (6405, 1, 0x10800), (6406, 1, 0x3e003000), (6407, 1, 0x0)]),
    (0x11500, 1, 0x3e001000, 0xcbf29ce484222325, &[(335, 1, 0x3e001000), (6400, 1, 0x10031894), (6401, 1, 0x1), (6402, 1, 0x0), (6403, 1, 0x9c4), (6404, 1, 0x2c2), (6405, 1, 0x10000), (6406, 1, 0x3e003000), (6407, 1, 0x3e001040)]),
    (0x11500, 2, 0x3e001000, 0xcbf29ce484222325, &[(335, 1, 0x3e001000), (6400, 1, 0x10031894), (6401, 1, 0x1), (6402, 3, 0x0), (6405, 1, 0xffffffff), (6406, 2, 0x0)]),
    (0x11680, 0, 0x0, 0x5aa41aefa02bcbff, &[(37, 1, 0x3), (38, 1, 0x22), (6402, 1, 0x3f000780)]),
    (0x11680, 1, 0x0, 0xcbf29ce484222325, &[]),
    (0x11680, 2, 0x0, 0x5aa41aefa02bcbff, &[(37, 1, 0x3), (38, 1, 0x22), (6402, 1, 0x3f000780)]),
    (0x11680, 3, 0x0, 0x56684d785d60561f, &[(37, 1, 0x3), (38, 1, 0x22), (6402, 1, 0x3f000780)]),
    (0x11680, 4, 0x0, 0x6920f6f4feb21184, &[(12, 1, 0x116d8), (37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x80004005)]),
    (0x11680, 5, 0x0, 0x5aa41aefa02bcbff, &[(37, 1, 0x3), (38, 1, 0x22), (323, 1, 0x8876086c)]),
    (0x11680, 6, 0x0, 0x5aa41aefa02bcbff, &[(37, 1, 0x3), (38, 1, 0x22), (323, 1, 0x8876086c), (6402, 1, 0x3f000780)]),
    (0x11680, 7, 0x7, 0x5aa41aefa02bcbff, &[(37, 1, 0x3), (38, 1, 0x22), (6402, 1, 0x3f000780)]),
    (0x11680, 8, 0x0, 0x5aa41aefa02bcbff, &[(37, 1, 0x3), (38, 1, 0x22), (6402, 1, 0x3f000780)]),
    (0x11680, 9, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x116a1)]),
    (0x7c00, 0, 0x3e004000, 0x4597e3b703217bcd, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 1, 0x3e004000, 0x8812710670283a17, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c4), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 2, 0x3e004000, 0x4597e3b703217bcd, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 3, 0x3e004000, 0x8940baf9711e3eaf, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c4), (9477, 1, 0x10000), (9478, 1, 0x3e003000)]),
    (0x7c00, 4, 0x3e004000, 0x4176fb107ddbd125, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10000), (9478, 1, 0x3e003000)]),
    (0x7c00, 5, 0x3e004000, 0x8940baf9711e3eaf, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c4), (9477, 1, 0x10000), (9478, 1, 0x3e003000)]),
    (0x7c00, 6, 0x3e004000, 0x4176fb107ddbd125, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10000), (9478, 1, 0x3e003000)]),
    (0x7c00, 7, 0x3e004000, 0x4176fb107ddbd125, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10000), (9478, 1, 0x3e003000)]),
    (0x7c00, 8, 0x3e004000, 0x4176fb107ddbd125, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10000), (9478, 1, 0x3e003000)]),
    (0x7c00, 9, 0x3e004000, 0x8812710670283a17, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c4), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 10, 0x3e004000, 0x4597e3b703217bcd, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 11, 0x3e004000, 0x16acdef20c8d2f4a, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 3, 0xffffffff), (9478, 1, 0x3e003000)]),
    (0x7c00, 12, 0x0, 0x30a8d8e747b4574f, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x7c00, 13, 0x3e004000, 0x30a8d8e747b4574f, &[(37, 1, 0x1), (38, 1, 0xa), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 14, 0x3e004000, 0x4597e3b703217bcd, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10800), (9478, 1, 0x3e003000), (9479, 1, 0x3e001040)]),
    (0x7c00, 15, 0x3e004000, 0x4597e3b703217bcd, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 16, 0x3e004000, 0x3596988d9e9eb693, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x9c4), (9476, 1, 0x1c4), (9477, 1, 0x10000), (9478, 1, 0x3e003000)]),
    (0x7c00, 17, 0x3e004000, 0xd2098c54cf70a4ec, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x2c2), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 18, 0x3e004000, 0x98f1a563893c9e5d, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x112), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 19, 0x3e004000, 0x1b8c85301d50ef3c, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x212), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 20, 0x3e004000, 0x5760631f10c686fc, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x252), (9477, 1, 0x10800), (9478, 1, 0x3e003000)]),
    (0x7c00, 21, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x7c05)]),
    (0x7c00, 22, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x7c24)]),
    (0x7c00, 23, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x7c24)]),
    (0x7c00, 24, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x7c49)]),
    (0x7c00, 25, 0x3e004000, 0x8940baf9711e3eaf, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c4), (9477, 1, 0x10000), (9478, 1, 0x3e003000)]),
    (0x7c00, 26, 0x3e004000, 0x4176fb107ddbd125, &[(37, 1, 0x4), (38, 1, 0x2c), (335, 1, 0x3e004000), (9472, 1, 0x10031894), (9473, 1, 0x1), (9474, 1, 0x3f000780), (9475, 1, 0x5dc), (9476, 1, 0x1c2), (9477, 1, 0x10000), (9478, 1, 0x3e003000)]),
    (0x11550, 0, 0x1, 0xcbf29ce484222325, &[(6401, 1, 0x1)]),
    (0x11550, 1, 0x7fffffff, 0xcbf29ce484222325, &[(6401, 1, 0x7fffffff)]),
    (0x11550, 2, 0x0, 0x233f9b3324d9219e, &[(37, 1, 0x1), (38, 1, 0xa), (335, 1, 0x0), (6400, 1, 0x10031894), (6401, 1, 0x0)]),
    (0x11550, 3, 0x0, 0xdb27a56cebc0bf36, &[(37, 1, 0x2), (38, 1, 0x14), (335, 1, 0x3e001040), (6400, 1, 0x10031894), (6401, 2, 0x0), (6407, 1, 0x0)]),
    (0x11550, 4, 0xffffffff, 0xdb27a56cebc0bf36, &[(37, 1, 0x2), (38, 1, 0x14), (335, 1, 0x3e001080), (6400, 1, 0x10031894), (6401, 1, 0xffffffff), (6402, 1, 0x0), (6407, 1, 0x0)]),
    (0x11550, 5, 0x0, 0xdb27a56cebc0bf36, &[(37, 1, 0x2), (38, 1, 0x14), (335, 1, 0x0), (6400, 1, 0x10031894), (6401, 2, 0x0)]),
    (0x11550, 6, 0x0, 0xdb27a56cebc0bf36, &[(37, 1, 0x2), (38, 1, 0x14), (6400, 1, 0x10031894), (6401, 2, 0x0), (6423, 1, 0x0)]),
    (0x11550, 7, 0x0, 0x233f9b3324d9219e, &[(37, 1, 0x1), (38, 1, 0xa), (6400, 1, 0x10031894), (6401, 1, 0x0), (6407, 1, 0x0), (6423, 1, 0x3e001080)]),
    (0x11550, 8, 0x0, 0xdb27a56cebc0bf36, &[(37, 1, 0x2), (38, 1, 0x14), (6400, 1, 0x10031894), (6401, 2, 0x0), (6407, 1, 0x0), (6439, 1, 0x3e0010c0)]),
    (0x11550, 9, 0x0, 0xdb27a56cebc0bf36, &[(37, 1, 0x2), (38, 1, 0x14), (6400, 1, 0x10031894), (6401, 2, 0x0), (6455, 1, 0x0)]),
    (0x11550, 10, 0x0, 0xe9b42a8a9c4b7abd, &[(12, 1, 0x11599), (37, 1, 0x1), (38, 1, 0xa), (6400, 1, 0x10031894), (6401, 2, 0x0)]),
    (0x11550, 11, 0x0, 0xe9b42a8a9c4b7abd, &[(12, 1, 0x11590), (37, 1, 0x1), (38, 1, 0xa), (6400, 1, 0x10031894), (6401, 2, 0x0)]),
    (0x115c0, 0, 0x1, 0xcbf29ce484222325, &[(7808, 1, 0x3e001000)]),
    (0x115c0, 1, 0x1, 0xcbf29ce484222325, &[(7808, 1, 0x3e001000)]),
    (0x115c0, 2, 0x1, 0xcbf29ce484222325, &[(7808, 1, 0x3e001000)]),
    (0x115c0, 3, 0x1, 0xcbf29ce484222325, &[(7808, 1, 0x3e001000)]),
    (0x115c0, 4, 0x1, 0xcbf29ce484222325, &[(7808, 1, 0x3e003000)]),
    (0x115c0, 5, 0x0, 0xcbf29ce484222325, &[]),
    (0x115c0, 6, 0x0, 0xcbf29ce484222325, &[]),
    (0x115c0, 7, 0x0, 0xcbf29ce484222325, &[]),
    (0x115c0, 8, 0x1234, 0xc867eb9b9bd05fbe, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x11600, 0, 0x3e005000, 0x37cbec3244629099, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x11600, 1, 0x3e005000, 0xb16064d8ea203139, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x11600, 2, 0x3e005000, 0xf4962885974160e9, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x11600, 3, 0x3e005000, 0x37cbec3244629099, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x11600, 4, 0x3e005000, 0xdc3ad5ecffdbfcb4, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x11600, 5, 0x0, 0xb16064d8ea203139, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x8876086c)]),
    (0x11600, 6, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x11618)]),
    (0x11630, 0, 0x0, 0x8c2e2805031a5295, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x11630, 1, 0x80004005, 0x9b209b4a9c429b25, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x80004005)]),
    (0x11630, 2, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x11633)]),
    (0x11640, 0, 0x9c4, 0xcbf29ce484222325, &[(7808, 1, 0x10800), (7812, 1, 0x2c2)]),
    (0x11640, 1, 0x9c4, 0xcbf29ce484222325, &[(7808, 1, 0x10800)]),
    (0x11640, 2, 0x9c4, 0xcbf29ce484222325, &[(7812, 1, 0x2c2)]),
    (0x11640, 3, 0x9c4, 0xcbf29ce484222325, &[]),
    (0x11660, 0, 0x0, 0xe9b42a8a9c4b7abd, &[(37, 1, 0x1), (38, 1, 0xa), (6402, 1, 0x0)]),
    (0x11660, 1, 0x3, 0xdac1b7450323322d, &[(37, 1, 0x1), (38, 1, 0xa), (6402, 1, 0x0)]),
    (0x11660, 2, 0x0, 0xcbf29ce484222325, &[]),
];
