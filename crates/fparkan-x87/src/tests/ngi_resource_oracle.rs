//! Ngi32.dll pixel copiers 0xf730, 0xf800, 0xf8c0, the palette object
//! (constructor 0x113a0, AddRef 0x11410, Release 0x11430, QueryInterface
//! 0x114a0, GetEntries 0x114e0), ngiFree 0x19e80 and the renderer's
//! CreatePalette 0x7f50 against the original, on the `ngiconstruct` ABI
//! (tools/oracle/ngi_construct.inl). This is a child module of
//! `ngi_construct_oracle` and shares its packet builder [`V`], its logging
//! fake [`Fake`] and the packet layout.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The copiers work on arena buffers: source bytes at `COPY_SRC`, the
//! destination at `COPY_DST` (filled with a sentinel pattern, so the words
//! after the last one a copier must write are compared too, which shows the
//! dword rounding of 0xf730) and the 0x800-byte texel table of 0xf800 at
//! `TABLE`, whose address goes to .data 0x3a198. The palette objects,
//! their source entries and the renderer are heap blocks in the arena; the
//! renderer carries the real renderer vtable 0x100315e0, so the
//! QueryInterface forwarding runs the original 0x7db0. The renderer
//! stand-in of the harness (kind 8) only logs its slot 0.
//!
//! Outside calls are logged and answered from the script on both sides:
//! operator new 0x2a8b0 and delete 0x2a78a, CRT free 0x2a847, IsBadWritePtr
//! (IAT 0x31090), and rsLoad 0x19900, which the harness replaces by a JMP to
//! a logging stub. The port stops with a panic at 0x7f6c where 0x7f50 calls
//! rsLoad (flags without 0x400000); those vectors are `Known::Stops`.
//!
//! The vectors take every conditional jump of the ten functions both ways
//! in the original (checked by single-stepping the original over all
//! vectors), except one direction no input reaches: 0xf774 JBE taken.
//! 0xf74f JNC is taken only for n >= 4, so ECX is not 0 at the TEST before
//! 0xf774.
//!
//! As in `ngi_construct_oracle`, `CAPTURED` holds the original's EAX, log
//! hash and the packet words it changed; the normal test runs the port on
//! every vector and compares, the ignored tests re-run the original. EAX is
//! not compared for the void copiers and ngiFree. The arena words of a block
//! the port frees (Release to 0, ngiFree) are not compared: the port's
//! [`Heap`] drops the block, the original's memory keeps it.

use super::*;
use crate::ngi32::copy::{copy_bytes_f730, p8_to_16_f800, rgb565_to_555_f8c0};
use crate::ngi32::palette::{
    add_ref_11410, construct_113a0, create_palette_7f50, get_entries_114e0, ngi_free_19e80,
    query_interface_114a0, release_11430, PALETTE_BYTES, PALETTE_VTABLE,
};
use crate::ngi32::resource::{ResourceCom, ResourceLists};

const RESOURCE_FUNCTIONS: [u32; 10] = [
    0xf730, 0xf800, 0xf8c0, 0x113a0, 0x11410, 0x11430, 0x114a0, 0x114e0, 0x19e80, 0x7f50,
];

const BAD_WRITE: u32 = 0x31090;
const RS_LOAD: u32 = 0x19900;
const STAND_IN: u32 = 8;

const G_TABLE: usize = d(0x3a198);
const G_TEXTURES: usize = d(0x3a48c);
const G_PALETTES: usize = d(0x3a490);
const G_BUFFERS: usize = d(0x3a494);

// Arena layout of the vectors.
const SRC_PAL: u32 = ARENA + 0x100;
const PAL: [u32; 4] = [
    ARENA + 0x1000,
    ARENA + 0x1800,
    ARENA + 0x2000,
    ARENA + 0x2800,
];
const RENDER: u32 = ARENA + 0x3000;
const OUT: u32 = ARENA + 0x3c00;
const ENTRIES: u32 = ARENA + 0x3c10;
const ENTRIES_BYTES: u32 = 0x420;
const COPY_SRC: u32 = ARENA + 0x4400;
const COPY_SRC_BYTES: u32 = 0x200;
const COPY_DST: u32 = ARENA + 0x4800;
const COPY_DST_BYTES: u32 = 0x800;
const TABLE: u32 = ARENA + 0x5000;
const TABLE_BYTES: u32 = 0x800;
const FREED: u32 = ARENA + 0x6000;
const NEW_PAL: u32 = ARENA + 0x6800;

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0
    }

    fn words(&mut self, n: usize) -> Vec<u32> {
        (0..n).map(|_| self.next()).collect()
    }
}

impl ResourceCom for Fake {
    fn is_bad_write_ptr(&mut self, p: u32, bytes: u32) -> u32 {
        self.simple(BAD_WRITE, 0, &[p, bytes])
    }
    fn draw_create_palette(
        &mut self,
        draw: u32,
        flags: u32,
        entries: &[u32; 0x100],
        out: &mut u32,
        outer: u32,
    ) -> u32 {
        let k = key(DRAW, 0x14);
        let (reply, o, _) = self.answer(k);
        self.row(k, draw, &[flags, 1, 1, outer], entries);
        *out = self.made(&o, DD_PALETTE);
        reply
    }
    fn surface_lock(
        &mut self,
        _heap: &mut Heap,
        surface: u32,
        rect: u32,
        desc: &mut SurfaceDesc,
        flags: u32,
        event: u32,
    ) -> u32 {
        let k = key(SURFACE, 0x64);
        let (reply, o, _) = self.answer(k);
        self.row(k, surface, &[u32::from(rect != 0), 1, flags, event], desc);
        if !o.is_empty() {
            assert!(
                matches!(o.len(), 2 | 3),
                "Lock answer {{lpSurface, lPitch}} or {{lpSurface, lPitch, rows}}"
            );
            desc[0x24 / 4] = o[0];
            desc[0x10 / 4] = o[1];
        }
        // lPitch * rows bytes from lpSurface: what Unlock logs.
        let bytes = if o.len() == 3 {
            o[1].wrapping_mul(o[2])
        } else {
            0
        };
        if bytes != 0 {
            assert!(
                bytes.is_multiple_of(4)
                    && (ARENA..ARENA + ARENA_BYTES).contains(&o[0])
                    && o[0].is_multiple_of(4)
                    && bytes <= ARENA + ARENA_BYTES - o[0],
                "Lock answer outside the arena"
            );
        }
        self.locked
            .insert(surface, (o.first().copied().unwrap_or(0), bytes));
        reply
    }
    fn surface_unlock(&mut self, heap: &mut Heap, surface: u32, rect: u32) -> u32 {
        let k = key(SURFACE, 0x80);
        let (reply, _, _) = self.answer(k);
        let payload: Vec<u32> = match self.locked.get(&surface) {
            Some(&(at, bytes)) if bytes != 0 => {
                assert!(
                    (0..bytes / 4).all(|i| heap.mapped(at + 4 * i)),
                    "locked memory {at:#x} + {bytes:#x} outside the heap blocks"
                );
                (0..bytes / 4).map(|i| heap.word(at + 4 * i, 0)).collect()
            }
            _ => Vec::new(),
        };
        self.row(k, surface, &[u32::from(rect != 0)], &payload);
        reply
    }
    fn surface_set_palette(&mut self, surface: u32, palette: u32) -> u32 {
        self.simple(key(SURFACE, 0x7c), surface, &[palette])
    }
    fn palette_release(&mut self, palette: u32) -> u32 {
        self.simple(key(DD_PALETTE, 8), palette, &[])
    }
    fn device_get_direct3d(&mut self, device: u32, out: &mut u32) -> u32 {
        let k = key(DEVICE, 0x1c);
        let (reply, o, _) = self.answer(k);
        self.row(k, device, &[1], &[]);
        *out = self.made(&o, D3D);
        reply
    }
    fn d3d_create_vertex_buffer(
        &mut self,
        d3d: u32,
        desc: &[u32; 4],
        out: &mut u32,
        flags: u32,
    ) -> u32 {
        let k = key(D3D, 0x14);
        let (reply, o, _) = self.answer(k);
        self.row(k, d3d, &[1, 1, flags], desc);
        *out = self.made(&o, BUFFER);
        reply
    }
    fn vertex_buffer_lock(
        &mut self,
        _: &mut Heap,
        buffer: u32,
        flags: u32,
        data: &mut u32,
        size: u32,
    ) -> u32 {
        let k = key(BUFFER, 0x0c);
        let (reply, o, _) = self.answer(k);
        self.row(k, buffer, &[flags, 1, u32::from(size != 0)], &[]);
        if let Some(&word) = o.first() {
            *data = word;
        }
        reply
    }
    fn vertex_buffer_unlock(&mut self, _: &mut Heap, buffer: u32) -> u32 {
        self.simple(key(BUFFER, 0x10), buffer, &[])
    }
    fn device_draw_primitive_vb(
        &mut self,
        device: u32,
        primitive: u32,
        buffer: u32,
        start: u32,
        count: u32,
        flags: u32,
    ) -> u32 {
        self.simple(
            key(DEVICE, 0x7c),
            device,
            &[primitive, buffer, start, count, flags],
        )
    }
    fn device_draw_indexed_primitive_vb(
        &mut self,
        heap: &Heap,
        device: u32,
        primitive: u32,
        buffer: u32,
        start: u32,
        count: u32,
        indices: u32,
        index_count: u32,
        flags: u32,
    ) -> u32 {
        let k = key(DEVICE, 0x80);
        let (reply, _, _) = self.answer(k);
        // The 16-bit indices, rounded up to dwords.
        assert!(
            index_count <= ARENA_BYTES / 2,
            "index count {index_count:#x} beyond the arena"
        );
        let words = (index_count * 2).div_ceil(4);
        assert!(
            (0..words).all(|i| heap.mapped(indices.wrapping_add(4 * i))),
            "indices {indices:#x} + {words:#x} words outside the heap blocks"
        );
        let payload: Vec<u32> = (0..words).map(|i| heap.word(indices + 4 * i, 0)).collect();
        self.row(
            k,
            device,
            &[primitive, buffer, start, count, indices, index_count, flags],
            &payload,
        );
        reply
    }
}

/// Kind of the IDirectDrawPalette objects of the harness.
pub(super) const DD_PALETTE: u32 = 9;

/// The bytes of the arena buffer `[start, start + bytes)` from `address` on.
fn buffer(address: u32, start: u32, bytes: u32) -> std::ops::Range<usize> {
    assert!(
        (start..start + bytes).contains(&address),
        "{address:#x} outside the buffer at {start:#x}"
    );
    (address - ARENA) as usize..(start + bytes - ARENA) as usize
}

// Functions whose EAX the port does not return (void in the port).
fn resource_eax_compared(rva: u32) -> bool {
    !matches!(rva, 0xf730 | 0xf800 | 0xf8c0 | 0x19e80)
}

/// The port on one vector: the packet as the harness would return it, and
/// the heap blocks the port freed.
fn run_resource(v: &V) -> (Vec<u32>, Vec<(u32, u32)>) {
    let mut w = v.w.clone();
    let rva = w[RVA];
    let mut lists = ResourceLists {
        textures: w[G_TEXTURES],
        palettes: w[G_PALETTES],
        vertex_buffers: w[G_BUFFERS],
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
    let arena_words = MEMORY_WORDS..MEMORY_WORDS + ARENA_BYTES as usize / 4;
    let mut arena = to_bytes(&w[arena_words.clone()]);
    let table_at = w[G_TABLE];
    let result = catch_unwind(AssertUnwindSafe(|| match rva {
        0xf730 | 0xf800 | 0xf8c0 => {
            let src = arena[buffer(edx, COPY_SRC, COPY_SRC_BYTES)].to_vec();
            let table = arena[buffer(table_at, TABLE, TABLE_BYTES)].to_vec();
            let dst = &mut arena[buffer(ecx, COPY_DST, COPY_DST_BYTES)];
            let (n, repeat) = (a[0], a[1] as i32);
            match rva {
                0xf730 => copy_bytes_f730(dst, &src, n, repeat),
                0xf800 => p8_to_16_f800(dst, &src, &table, n, repeat),
                _ => rgb565_to_555_f8c0(dst, &src, n, repeat),
            }
            0
        }
        0x113a0 => construct_113a0(&mut lists, &mut heap, ecx, a[0], a[1]),
        0x11410 => add_ref_11410(&mut heap, a[0]),
        0x11430 => release_11430(&mut lists, &mut heap, &mut fake, ecx),
        0x114a0 => {
            let at = (a[0] - ARENA) as usize;
            let mut out = u32::from_le_bytes(arena[at..at + 4].try_into().unwrap());
            let eax = query_interface_114a0(&heap, ecx, edx, &mut out);
            arena[at..at + 4].copy_from_slice(&out.to_le_bytes());
            eax
        }
        0x114e0 => {
            let at = (a[1] - ARENA) as usize;
            let mut dst: [u32; 0x100] =
                std::array::from_fn(|k| read_words(&arena[at + 4 * k..at + 4 * k + 4])[0]);
            let eax = get_entries_114e0(&heap, a[0], &mut dst);
            arena[at..at + 0x400].copy_from_slice(&to_bytes(&dst));
            eax
        }
        0x19e80 => {
            ngi_free_19e80(&mut heap, &mut fake, a[0]);
            0
        }
        0x7f50 => create_palette_7f50(&mut lists, &mut heap, &mut fake, a[0], a[1], a[2]),
        _ => panic!("no resource function at RVA {rva:#x}"),
    }));
    w[arena_words].copy_from_slice(&read_words(&arena));
    w[G_TEXTURES] = lists.textures;
    w[G_PALETTES] = lists.palettes;
    w[G_BUFFERS] = lists.vertex_buffers;
    for (&start, words) in heap.blocks.range(ARENA..ARENA + ARENA_BYTES) {
        let at = arena_index(start);
        w[at..at + words.len()].copy_from_slice(words);
    }
    match result {
        Ok(eax) => {
            if resource_eax_compared(rva) {
                w[EAX] = eax;
            }
        }
        Err(payload) => match outcome(payload.as_ref()) {
            (rva, None) => w[FAULT] = rva,
            (_, Some(code)) => {
                w[EXITED] = 1;
                w[EXIT_CODE] = code;
            }
        },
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

/// The words that differ: (word, port, original).
fn resource_differences(
    rva: u32,
    port: &(Vec<u32>, Vec<(u32, u32)>),
    original: &[u32],
) -> Vec<(usize, u32, u32)> {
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
    port.iter()
        .zip(original)
        .enumerate()
        .filter(|&(at, (p, o))| {
            p != o
                && !(at == EAX && !resource_eax_compared(rva))
                && (!partial || ending_word(at))
                && !freed_word(at)
        })
        .map(|(at, (&p, &o))| (at, p, o))
        .collect()
}

/// Vectors in which the port does not do what the original does: (rva,
/// index, how). 0x7f50 without flag 0x400000 calls rsLoad, which the port
/// does not run on `Heap`; 0x114a0 with the renderer stand-in calls a slot
/// 0 that is not 0x7db0.
const RESOURCE_KNOWN: &[(u32, usize, Known)] = &[
    (0x114a0, 5, Known::Stops(0x114c3)),
    (0x7f50, 3, Known::Stops(0x7f6c)),
    (0x7f50, 4, Known::Stops(0x7f6c)),
    (0x7f50, 5, Known::Stops(0x7f6c)),
];

fn resource_check(
    rva: u32,
    index: usize,
    port: &(Vec<u32>, Vec<(u32, u32)>),
    original: &[u32],
    hash: u64,
) {
    let mut diff: Vec<_> = resource_differences(rva, port, original)
        .into_iter()
        .filter(|d| d.0 < LOG)
        .collect();
    if log_hash(&port.0) != hash {
        diff.push((LOG, 0, 0));
    }
    match RESOURCE_KNOWN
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

/// Source bytes, a sentinel destination and the texel table of the copiers.
fn copier(rva: u32, dst: u32, src: u32, n: u32, repeat: i32) -> V {
    let mut rng = Lcg(0x0f73_0000 ^ rva ^ n << 8 ^ repeat as u32);
    V::new(rva)
        .ecx(dst)
        .edx(src)
        .args(&[n, repeat as u32])
        .set(G_TABLE, TABLE)
        .mem(COPY_SRC, &rng.words(COPY_SRC_BYTES as usize / 4))
        .mem(
            COPY_DST,
            &Lcg(0x5e47_1e00).words(COPY_DST_BYTES as usize / 4),
        )
        .mem(TABLE, &Lcg(0x7ab1_e000).words(TABLE_BYTES as usize / 4))
}

fn copier_vectors(rva: u32) -> Vec<V> {
    let mut v = Vec::new();
    // Every length below 10 with zero, negative, odd and even repeats.
    for n in 0..10 {
        for repeat in [0, -1, i32::MIN, 1, 2, 3] {
            v.push(copier(rva, COPY_DST, COPY_SRC, n, repeat));
        }
    }
    // Longer rows, with and without a partial dword.
    for n in [12, 15, 17, 33, 63] {
        for repeat in [0, -5, 1, 4] {
            v.push(copier(rva, COPY_DST, COPY_SRC, n, repeat));
        }
    }
    // Unaligned destination and source.
    for repeat in [0, 2] {
        v.push(copier(rva, COPY_DST + 1, COPY_SRC + 3, 7, repeat));
        v.push(copier(rva, COPY_DST + 2, COPY_SRC + 1, 14, repeat));
    }
    v
}

/// A live palette at `at`: entries from `seed`, reference count, next.
fn palette(v: V, at: u32, seed: u32, refs: u32, next: u32) -> V {
    let mut words = vec![PALETTE_VTABLE];
    words.extend(Lcg(seed).words(0x100));
    words.extend([RENDER, refs, next]);
    v.mem(at, &words).block(at, PALETTE_BYTES)
}

/// Heap blocks of the source entries and the renderer (real vtable).
fn with_sources(v: V) -> V {
    v.mem(SRC_PAL, &Lcg(0x5a1e_77e0).words(0x100))
        .block(SRC_PAL, 0x400)
        .mem(RENDER, &[RENDERER_VTABLE])
        .block(RENDER, RENDERER_BYTES)
}

/// An unconstructed block: sentinel words, so every write shows.
fn raw(v: V, at: u32) -> V {
    v.mem(at, &Lcg(at).words(PALETTE_BYTES as usize / 4))
        .block(at, PALETTE_BYTES)
}

fn constructor_vectors() -> Vec<V> {
    let base = || with_sources(raw(V::new(0x113a0).ecx(PAL[0]), PAL[0]));
    vec![
        // Empty list.
        base().args(&[SRC_PAL, RENDER]),
        // Pushed in front of a palette.
        palette(base(), PAL[1], 1, 1, 0)
            .set(G_PALETTES, PAL[1])
            .args(&[SRC_PAL, RENDER]),
        // No renderer.
        base().args(&[SRC_PAL, 0]),
    ]
}

fn add_ref_vectors() -> Vec<V> {
    [1, 0, 0x7fff_ffff, 0xffff_ffff]
        .into_iter()
        .map(|refs| palette(V::new(0x11410), PAL[0], 2, refs, 0).args(&[PAL[0]]))
        .collect()
}

fn release_vectors() -> Vec<V> {
    // The list `order` (indices into PAL), `this` = PAL[0].
    let list = |refs: u32, order: &[usize]| {
        let mut v = V::new(0x11430).ecx(PAL[0]);
        for (k, &i) in order.iter().enumerate() {
            let next = order.get(k + 1).map_or(0, |&j| PAL[j]);
            v = palette(
                v,
                PAL[i],
                0x10 + i as u32,
                if i == 0 { refs } else { 1 },
                next,
            );
        }
        if !order.contains(&0) {
            v = palette(v, PAL[0], 0x10, refs, 0);
        }
        // A vtable word other than the one Release writes at 0x1144c, so
        // the store shows.
        v.mem(PAL[0], &[0x5eed_0bad])
            .set(G_PALETTES, order.first().map_or(0, |&i| PAL[i]))
    };
    vec![
        // Still referenced.
        list(2, &[0, 1]),
        list(0x8000_0000, &[0, 1]),
        // Head node: alone, with a successor, and a count going negative.
        list(1, &[0]),
        list(1, &[0, 1]),
        list(0, &[0, 2]),
        // Inner node: second, third (with a successor), fourth.
        list(1, &[1, 0]),
        list(1, &[1, 2, 0, 3]),
        list(1, &[1, 2, 3, 0]),
        // Not in the list: the walk runs into NULL.
        list(1, &[1]),
        list(1, &[]),
    ]
}

fn query_vectors() -> Vec<V> {
    let base = |id: u32, renderer: u32| {
        palette(V::new(0x114a0), PAL[0], 3, 1, 0)
            .mem(PAL[0] + 0x404, &[renderer])
            .mem(RENDER, &[RENDERER_VTABLE])
            .block(RENDER, RENDERER_BYTES)
            .mem(OUT, &[0xdead_beef])
            .ecx(PAL[0])
            .edx(id)
            .args(&[OUT])
    };
    vec![
        base(0x103, RENDER),
        base(0, RENDER),
        // Forwarded to 0x7db0: its own id, another id.
        base(0x101, RENDER),
        base(5, RENDER),
        // No renderer.
        base(0x102, 0),
        // The stand-in's slot 0 logs the forwarded call.
        base(0x101, obj(STAND_IN, 0)).all(key(STAND_IN, 0), 0x1234, &[]),
    ]
}

fn entries_vectors() -> Vec<V> {
    vec![palette(V::new(0x114e0), PAL[0], 4, 1, 0)
        .mem(ENTRIES, &Lcg(0xe471_e500).words(ENTRIES_BYTES as usize / 4))
        .args(&[PAL[0], ENTRIES])]
}

fn free_vectors() -> Vec<V> {
    [0, 1, 0x8000_0000]
        .into_iter()
        .map(|bad| {
            V::new(0x19e80)
                .mem(FREED, &[1, 2, 3, 4])
                .block(FREED, 0x40)
                .args(&[FREED])
                .all(BAD_WRITE, bad, &[])
        })
        .collect()
}

fn create_vectors() -> Vec<V> {
    let base = |flags: u32, src: u32| {
        palette(with_sources(V::new(0x7f50)), PAL[1], 5, 1, 0)
            .set(G_PALETTES, PAL[1])
            .args(&[RENDER, src, flags])
    };
    vec![
        // The source is the entries; operator new succeeds or fails.
        base(0x40_0000, SRC_PAL).all(NEW, NEW_PAL, &[]),
        base(0xffff_ffff, SRC_PAL),
        base(0x40_0000, SRC_PAL)
            .all(NEW, NEW_PAL, &[])
            .set(G_PALETTES, 0),
        // The source is a library handle: rsLoad, then ngiFree of what it
        // returned, also after a failed operator new.
        base(0xffbf_ffff, 0x5151)
            .all(RS_LOAD, SRC_PAL, &[])
            .all(NEW, NEW_PAL, &[]),
        base(0, 0x5151).all(RS_LOAD, SRC_PAL, &[]),
        base(0x0123_4567 & !0x40_0000, 0x5151)
            .all(RS_LOAD, SRC_PAL, &[])
            .all(NEW, NEW_PAL, &[])
            .all(BAD_WRITE, 1, &[]),
    ]
}

fn resource_vectors(rva: u32) -> Vec<V> {
    match rva {
        0xf730 | 0xf800 | 0xf8c0 => copier_vectors(rva),
        0x113a0 => constructor_vectors(),
        0x11410 => add_ref_vectors(),
        0x11430 => release_vectors(),
        0x114a0 => query_vectors(),
        0x114e0 => entries_vectors(),
        0x19e80 => free_vectors(),
        0x7f50 => create_vectors(),
        _ => Vec::new(),
    }
}

#[test]
fn resource_port_matches_captured_vectors() {
    let mut seen = 0;
    for &rva in &RESOURCE_FUNCTIONS {
        let inputs = resource_vectors(rva);
        let captured: Vec<_> = RESOURCE_CAPTURED.iter().filter(|c| c.0 == rva).collect();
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
            resource_check(rva, index, &run_resource(&inputs[index]), &expected, hash);
            seen += 1;
        }
    }
    assert_eq!(seen, RESOURCE_CAPTURED.len());
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0xf77d: write at byte 0x7")]
fn raw_copy_rounding_needs_the_whole_dword() {
    // n = 5 moves two dwords: 8 bytes of source and destination.
    copy_bytes_f730(&mut [0; 7], &[0; 8], 5, 0);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0xf944: read at byte 0x2")]
fn negative_repeat_still_reads_every_pixel() {
    rgb565_to_555_f8c0(&mut [], &[0; 2], 4, -1);
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn resource_captured_matches_original() {
    let print = std::env::var_os("FPARKAN_PRINT_CAPTURED").is_some();
    for &rva in &RESOURCE_FUNCTIONS {
        let inputs = resource_vectors(rva);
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
            let captured = RESOURCE_CAPTURED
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

/// Port against the original directly, without `RESOURCE_CAPTURED`; prints
/// every difference (`FPARKAN_RVA=f730` limits it to one function).
#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn resource_port_against_original() {
    let only = std::env::var("FPARKAN_RVA")
        .ok()
        .map(|s| u32::from_str_radix(&s, 16).unwrap());
    let mut failed = Vec::new();
    for &rva in RESOURCE_FUNCTIONS
        .iter()
        .filter(|&&rva| only.is_none_or(|o| o == rva))
    {
        let inputs = resource_vectors(rva);
        let ports: Vec<_> = inputs.iter().map(run_resource).collect();
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_results("Ngi32.dll", rva, MEMORY, "ngiconstruct", &packets);
        for (index, (eax, output)) in results.iter().enumerate() {
            let mut original = read_words(output);
            original[EAX] = *eax;
            let diff = resource_differences(rva, &ports[index], &original);
            let log_differs = log_hash(&ports[index].0) != log_hash(&original);
            if !diff.is_empty() || log_differs {
                let list: Vec<String> = diff
                    .iter()
                    .take(12)
                    .map(|(at, p, o)| format!("{at}: port {p:#x} original {o:#x}"))
                    .collect();
                println!(
                    "RVA {rva:#x} vector {index}: {} differ (log differs: {log_differs}): {}",
                    diff.len(),
                    list.join("; ")
                );
                failed.push((rva, index));
            }
        }
    }
    println!("mismatching vectors: {failed:x?}");
    let unknown: Vec<_> = failed
        .iter()
        .filter(|&&(rva, index)| !RESOURCE_KNOWN.iter().any(|k| k.0 == rva && k.1 == index))
        .collect();
    assert!(
        unknown.is_empty(),
        "port differs from the original: {unknown:x?}"
    );
}

// EAX, log hash and the words each vector changes, captured from the
// original DLL through `ngiconstruct`.
#[rustfmt::skip]
const RESOURCE_CAPTURED: &[Captured] = &[
    (0xf730, 0, 0x0, 0xcbf29ce484222325, &[]),
    (0xf730, 1, 0x0, 0xcbf29ce484222325, &[]),
    (0xf730, 2, 0x0, 0xcbf29ce484222325, &[]),
    (0xf730, 3, 0x0, 0xcbf29ce484222325, &[]),
    (0xf730, 4, 0x0, 0xcbf29ce484222325, &[]),
    (0xf730, 5, 0x0, 0xcbf29ce484222325, &[]),
    (0xf730, 6, 0x1, 0xcbf29ce484222325, &[(9984, 1, 0x49ff79cf)]),
    (0xf730, 7, 0x1, 0xcbf29ce484222325, &[]),
    (0xf730, 8, 0x1, 0xcbf29ce484222325, &[]),
    (0xf730, 9, 0x1, 0xcbf29ce484222325, &[(9984, 1, 0x49ffdcdc)]),
    (0xf730, 10, 0x1, 0xcbf29ce484222325, &[(9984, 1, 0x49e9e9e9)]),
    (0xf730, 11, 0x1, 0xcbf29ce484222325, &[(9984, 1, 0xf6f6f6f6)]),
    (0xf730, 12, 0x2, 0xcbf29ce484222325, &[(9984, 1, 0x49ff86cf)]),
    (0xf730, 13, 0x2, 0xcbf29ce484222325, &[]),
    (0xf730, 14, 0x2, 0xcbf29ce484222325, &[]),
    (0xf730, 15, 0x2, 0xcbf29ce484222325, &[(9984, 1, 0xececdcdc)]),
    (0xf730, 16, 0x2, 0xcbf29ce484222325, &[(9984, 1, 0x52e9e9e9), (9985, 1, 0xa30a5252)]),
    (0xf730, 17, 0x2, 0xcbf29ce484222325, &[(9984, 1, 0xf6f6f6f6), (9985, 1, 0xb8b8b8b8)]),
    (0xf730, 18, 0x3, 0xcbf29ce484222325, &[(9984, 1, 0x494d79cf)]),
    (0xf730, 19, 0x3, 0xcbf29ce484222325, &[]),
    (0xf730, 20, 0x3, 0xcbf29ce484222325, &[]),
    (0xf730, 21, 0x3, 0xcbf29ce484222325, &[(9984, 1, 0xdfdfdcdc), (9985, 1, 0xa30a6666)]),
    (0xf730, 22, 0x3, 0xcbf29ce484222325, &[(9984, 1, 0x45e9e9e9), (9985, 1, 0x80804545), (9986, 1, 0x65d6c80)]),
    (0xf730, 23, 0x3, 0xcbf29ce484222325, &[(9984, 1, 0xf6f6f6f6), (9985, 1, 0xabababab), (9986, 1, 0x99999999)]),
    (0xf730, 24, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xf7e76ccf)]),
    (0xf730, 25, 0x4, 0xcbf29ce484222325, &[]),
    (0xf730, 26, 0x4, 0xcbf29ce484222325, &[]),
    (0xf730, 27, 0x4, 0xcbf29ce484222325, &[(9984, 1, 0xd2d2dcdc), (9985, 1, 0xf8f80000)]),
    (0xf730, 28, 0x4, 0xcbf29ce484222325, &[(9984, 1, 0x38e9e9e9), (9985, 1, 0x1a1a3838), (9986, 1, 0xf8f8f81a)]),
    (0xf730, 29, 0x4, 0xcbf29ce484222325, &[(9984, 1, 0xf6f6f6f6), (9985, 1, 0x9e9e9e9e), (9986, 1, 0x33333333), (9987, 1, 0xf8f8f8f8)]),
    (0xf730, 30, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xde815fcf), (9985, 1, 0x70644ae2)]),
    (0xf730, 31, 0x5, 0xcbf29ce484222325, &[]),
    (0xf730, 32, 0x5, 0xcbf29ce484222325, &[]),
    (0xf730, 33, 0x5, 0xcbf29ce484222325, &[(9984, 1, 0xc5c5dcdc), (9985, 1, 0xdede9a9a), (9986, 1, 0x65d8b8b)]),
    (0xf730, 34, 0x5, 0xcbf29ce484222325, &[(9984, 1, 0x2be9e9e9), (9985, 1, 0xb4b42b2b), (9986, 1, 0xdededeb4), (9987, 1, 0x6b343434)]),
    (0xf730, 35, 0x5, 0xcbf29ce484222325, &[(9984, 1, 0xf6f6f6f6), (9985, 1, 0x91919191), (9986, 1, 0xcdcdcdcd), (9987, 1, 0xdededede), (9988, 1, 0xdddddddd)]),
    (0xf730, 36, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xc51b52cf), (9985, 1, 0x3807a1e2)]),
    (0xf730, 37, 0x6, 0xcbf29ce484222325, &[]),
    (0xf730, 38, 0x6, 0xcbf29ce484222325, &[]),
    (0xf730, 39, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0xb8b8dcdc), (9985, 1, 0xc5c53434), (9986, 1, 0xfefe8b8b)]),
    (0xf730, 40, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0x1ee9e9e9), (9985, 1, 0x4e4e1e1e), (9986, 1, 0xc5c5c54e), (9987, 1, 0x5b343434), (9988, 1, 0xd0185b5b)]),
    (0xf730, 41, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0xf6f6f6f6), (9985, 1, 0x84848484), (9986, 1, 0x67676767), (9987, 1, 0xc5c5c5c5), (9988, 1, 0xdddddddd), (9989, 1, 0xb7b7b7b7)]),
    (0xf730, 42, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xabb545cf), (9985, 1, 0xffaaf8e2)]),
    (0xf730, 43, 0x7, 0xcbf29ce484222325, &[]),
    (0xf730, 44, 0x7, 0xcbf29ce484222325, &[]),
    (0xf730, 45, 0x7, 0xcbf29ce484222325, &[(9984, 1, 0xababdcdc), (9985, 1, 0xababcece), (9986, 1, 0x55558b8b), (9987, 1, 0x6b53e3e3)]),
    (0xf730, 46, 0x7, 0xcbf29ce484222325, &[(9984, 1, 0x11e9e9e9), (9985, 1, 0xe8e81111), (9986, 1, 0xabababe8), (9987, 1, 0xb2343434), (9988, 1, 0x1b1bb2b2), (9989, 1, 0x81df741b)]),
    (0xf730, 47, 0x7, 0xcbf29ce484222325, &[(9984, 1, 0xf6f6f6f6), (9985, 1, 0x77777777), (9986, 1, 0x1010101), (9987, 1, 0xacacacac), (9988, 1, 0xdddddddd), (9989, 1, 0xe0e0e0e), (9990, 1, 0x54545454)]),
    (0xf730, 48, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x28b008cf), (9985, 1, 0x4d18dfe2)]),
    (0xf730, 49, 0x8, 0xcbf29ce484222325, &[]),
    (0xf730, 50, 0x8, 0xcbf29ce484222325, &[]),
    (0xf730, 51, 0x8, 0xcbf29ce484222325, &[(9984, 1, 0x6e6edcdc), (9985, 1, 0x2828c9c9), (9986, 1, 0x3c3c8b8b), (9987, 1, 0x64645151)]),
    (0xf730, 52, 0x8, 0xcbf29ce484222325, &[(9984, 1, 0xd4e9e9e9), (9985, 1, 0xe2e2d4d4), (9986, 1, 0x282828e2), (9987, 1, 0x99343434), (9988, 1, 0x89899999), (9989, 1, 0x7b7b7b89)]),
    (0xf730, 53, 0x8, 0xcbf29ce484222325, &[(9984, 1, 0xf6f6f6f6), (9985, 1, 0x3a3a3a3a), (9986, 1, 0xfcfcfcfc), (9987, 1, 0x28282828), (9988, 1, 0xdddddddd), (9989, 1, 0xf5f5f5f5), (9990, 1, 0xc1c1c1c1), (9991, 1, 0x92929292)]),
    (0xf730, 54, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xf49fbcf), (9985, 1, 0x14bc36e2), (9986, 1, 0xa3edc8d9)]),
    (0xf730, 55, 0x9, 0xcbf29ce484222325, &[]),
    (0xf730, 56, 0x9, 0xcbf29ce484222325, &[]),
    (0xf730, 57, 0x9, 0xcbf29ce484222325, &[(9984, 1, 0x6161dcdc), (9985, 1, 0xf0f6363), (9986, 1, 0x93938b8b), (9987, 1, 0x2b2bf4f4), (9988, 1, 0xd0186e6e)]),
    (0xf730, 58, 0x9, 0xcbf29ce484222325, &[(9984, 1, 0xc7e9e9e9), (9985, 1, 0x7c7cc7c7), (9986, 1, 0xf0f0f7c), (9987, 1, 0xf0343434), (9988, 1, 0x2c2cf0f0), (9989, 1, 0x4343432c), (9990, 1, 0x3e030303)]),
    (0xf730, 59, 0x9, 0xcbf29ce484222325, &[(9984, 1, 0xf6f6f6f6), (9985, 1, 0x2d2d2d2d), (9986, 1, 0x96969696), (9987, 1, 0xf0f0f0f), (9988, 1, 0xdddddddd), (9989, 1, 0x4c4c4c4c), (9990, 1, 0x65656565), (9991, 1, 0x5a5a5a5a), (9992, 1, 0x98989898)]),
    (0xf730, 60, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xc317d4cf), (9985, 1, 0x6ba63be2), (9986, 1, 0xc8ce09d9)]),
    (0xf730, 61, 0xc, 0xcbf29ce484222325, &[]),
    (0xf730, 62, 0xc, 0xcbf29ce484222325, &[(9984, 1, 0x3a3adcdc), (9985, 1, 0xc3c33131), (9986, 1, 0x98988b8b), (9987, 1, 0x8282dede), (9988, 1, 0x14146e6e), (9989, 1, 0x78781717)]),
    (0xf730, 63, 0xc, 0xcbf29ce484222325, &[(9984, 1, 0x3030303), (9985, 1, 0x6d6d6d03), (9986, 1, 0x7d7d6d6d), (9987, 1, 0xc37d7d7d), (9988, 1, 0xc3c3c3c3), (9989, 1, 0x86868686), (9990, 1, 0xaeaeae86), (9991, 1, 0x8787aeae), (9992, 1, 0xc8878787), (9993, 1, 0xc8c8c8c8), (9994, 1, 0x2d2d2d2d), (9995, 1, 0x3434342d), (9996, 1, 0xf2f23434), (9997, 1, 0x85f2f2f2), (9998, 1, 0x85858585)]),
    (0xf730, 64, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x76e5adcf), (9985, 1, 0xc29040e2), (9986, 1, 0xedae4ad9), (9987, 1, 0xf4c3664)]),
    (0xf730, 65, 0xf, 0xcbf29ce484222325, &[]),
    (0xf730, 66, 0xf, 0xcbf29ce484222325, &[(9984, 1, 0x1313dcdc), (9985, 1, 0x7676ffff), (9986, 1, 0x9d9d8b8b), (9987, 1, 0xd9d9c8c8), (9988, 1, 0x55556e6e), (9989, 1, 0x9c9cf7f7), (9990, 1, 0x1d1df5f5), (9991, 1, 0xd904c6c6)]),
    (0xf730, 67, 0xf, 0xcbf29ce484222325, &[(9984, 1, 0x3030303), (9985, 1, 0x46464603), (9986, 1, 0x4b4b4646), (9987, 1, 0x774b4b4b), (9988, 1, 0x77777777), (9989, 1, 0x86868686), (9990, 1, 0xb3b3b386), (9991, 1, 0x7171b3b3), (9992, 1, 0x1f717171), (9993, 1, 0x1f1f1f1f), (9994, 1, 0x2d2d2d2d), (9995, 1, 0x7575752d), (9996, 1, 0xd2d27575), (9997, 1, 0xaad2d2d2), (9998, 1, 0xaaaaaaaa), (9999, 1, 0xa8a8a8a8), (10000, 1, 0xd4d4d4a8), (10001, 1, 0x3333d4d4), (10002, 1, 0xc8333333)]),
    (0xf730, 68, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xadb8c3cf), (9985, 1, 0xcc0c5ee2), (9986, 1, 0xcaefd0d9), (9987, 1, 0x7d040464), (9988, 1, 0x9d270473)]),
    (0xf730, 69, 0x11, 0xcbf29ce484222325, &[]),
    (0xf730, 70, 0x11, 0xcbf29ce484222325, &[(9984, 1, 0x2929dcdc), (9985, 1, 0xadadd2d2), (9986, 1, 0xbbbb8b8b), (9987, 1, 0xe3e34444), (9988, 1, 0xdbdb6e6e), (9989, 1, 0x7a7a3838), (9990, 1, 0xebebf5f5), (9991, 1, 0x86867d7d), (9992, 1, 0xf79fd0d0)]),
    (0xf730, 71, 0x11, 0xcbf29ce484222325, &[(9984, 1, 0x3030303), (9985, 1, 0x5c5c5c03), (9986, 1, 0x1e1e5c5c), (9987, 1, 0xae1e1e1e), (9988, 1, 0xaeaeaeae), (9989, 1, 0x86868686), (9990, 1, 0xd1d1d186), (9991, 1, 0xededd1d1), (9992, 1, 0x28ededed), (9993, 1, 0x28282828), (9994, 1, 0x2d2d2d2d), (9995, 1, 0xfbfbfb2d), (9996, 1, 0x1313fbfb), (9997, 1, 0x88131313), (9998, 1, 0x88888888), (9999, 1, 0xa8a8a8a8), (10000, 1, 0xa2a2a2a8), (10001, 1, 0xebeba2a2), (10002, 1, 0xa2ebebeb), (10003, 1, 0xa2a2a2a2), (10004, 1, 0xe7e7e7e7), (10005, 1, 0x984162e7)]),
    (0xf730, 72, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x1757f3cf), (9985, 1, 0x4641cee2), (9986, 1, 0x3a4680d9), (9987, 1, 0xde8af464), (9988, 1, 0xc4a13473), (9989, 1, 0x92bf6f36), (9990, 1, 0xd2bd1d1d), (9991, 1, 0x2177fbd8), (9992, 1, 0x55f6cd57)]),
    (0xf730, 73, 0x21, 0xcbf29ce484222325, &[]),
    (0xf730, 74, 0x21, 0xcbf29ce484222325, &[(9984, 1, 0x5959dcdc), (9985, 1, 0x17177171), (9986, 1, 0x2b2b8b8b), (9987, 1, 0x5d5d7a7a), (9988, 1, 0x8b8b6e6e), (9989, 1, 0xe9e98f8f), (9990, 1, 0xdbdbf5f5), (9991, 1, 0xe8e80404), (9992, 1, 0xbcbcd0d0), (9993, 1, 0x6f6f3e3e), (9994, 1, 0x6969efef), (9995, 1, 0x52522929), (9996, 1, 0x8e8e8282), (9997, 1, 0x41411515), (9998, 1, 0xfbfbf9f9), (9999, 1, 0xc0c0000), (10000, 1, 0x54f80404)]),
    (0xf730, 75, 0x21, 0xcbf29ce484222325, &[(9984, 1, 0x3030303), (9985, 1, 0x8c8c8c03), (9986, 1, 0xbdbd8c8c), (9987, 1, 0x17bdbdbd), (9988, 1, 0x17171717), (9989, 1, 0x86868686), (9990, 1, 0x41414186), (9991, 1, 0x23234141), (9992, 1, 0xa3232323), (9993, 1, 0xa3a3a3a3), (9994, 1, 0x2d2d2d2d), (9995, 1, 0xababab2d), (9996, 1, 0x6a6aabab), (9997, 1, 0xf76a6a6a), (9998, 1, 0xf7f7f7f7), (9999, 1, 0xa8a8a8a8), (10000, 1, 0x929292a8), (10001, 1, 0x72729292), (10002, 1, 0x4727272), (10003, 1, 0x4040404), (10004, 1, 0xe7e7e7e7), (10005, 1, 0x555555e7), (10006, 1, 0x17175555), (10007, 1, 0x6f171717), (10008, 1, 0x6f6f6f6f), (10009, 1, 0x1a1a1a1a), (10010, 1, 0x5a5a5a1a), (10011, 1, 0x67675a5a), (10012, 1, 0x90676767), (10013, 1, 0x90909090), (10014, 1, 0xb1b1b1b1), (10015, 1, 0xe2e2e2b1), (10016, 1, 0x1e1ee2e2), (10017, 1, 0x8c1e1e1e), (10018, 1, 0x8c8c8c8c), (10019, 1, 0x5c5c5c5c), (10020, 1, 0xfcfcfc5c), (10021, 1, 0x9b9bfcfc), (10022, 1, 0xcb9b9b9b), (10023, 1, 0xcbcbcbcb), (10024, 1, 0xb0b0b0b), (10025, 1, 0x9285f60b)]),
    (0xf730, 76, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xb3c33dcf), (9985, 1, 0x313090e2), (9986, 1, 0x3bb25ad9), (9987, 1, 0x33e10664), (9988, 1, 0x272c1e73), (9989, 1, 0xc7095136), (9990, 1, 0xfc89971d), (9991, 1, 0xa3762dd8), (9992, 1, 0x19cb5757), (9993, 1, 0x180e0cca), (9994, 1, 0x4df815a1), (9995, 1, 0x275f328c), (9996, 1, 0x1a144c7b), (9997, 1, 0x1df2d79e), (9998, 1, 0x921ada65), (9999, 1, 0xaead4880)]),
    (0xf730, 77, 0x3f, 0xcbf29ce484222325, &[]),
    (0xf730, 78, 0x3f, 0xcbf29ce484222325, &[(9984, 1, 0xa3a3dcdc), (9985, 1, 0xb3b3dcdc), (9986, 1, 0xeded8b8b), (9987, 1, 0x48486868), (9988, 1, 0x65656e6e), (9989, 1, 0xeaeafbfb), (9990, 1, 0xededf5f5), (9991, 1, 0x3d3d5a5a), (9992, 1, 0xa6a6d0d0), (9993, 1, 0xd1d1c9c9), (9994, 1, 0x4b4befef), (9995, 1, 0x86867373), (9996, 1, 0x8088282), (9997, 1, 0x6a6ae2e2), (9998, 1, 0x2d2df9f9), (9999, 1, 0x8d8dffff), (10000, 1, 0x7f7f0404), (10001, 1, 0x9c9c0606), (10002, 1, 0xfefe9393), (10003, 1, 0x2626c2c2), (10004, 1, 0x7272d6d6), (10005, 1, 0xc2c21f1f), (10006, 1, 0xc0c3d3d), (10007, 1, 0xd6d6afaf), (10008, 1, 0xe0e07878), (10009, 1, 0x14142727), (10010, 1, 0x29297777), (10011, 1, 0x11119d9d), (10012, 1, 0x78786a6a), (10013, 1, 0xcccc8e8e), (10014, 1, 0x4c4cc1c1), (10015, 1, 0x8651ffff)]),
    (0xf730, 79, 0x3f, 0xcbf29ce484222325, &[(9984, 1, 0x3030303), (9985, 1, 0xd6d6d603), (9986, 1, 0x2828d6d6), (9987, 1, 0xb4282828), (9988, 1, 0xb4b4b4b4), (9989, 1, 0x86868686), (9990, 1, 0x3030386), (9991, 1, 0x12120303), (9992, 1, 0x8e121212), (9993, 1, 0x8e8e8e8e), (9994, 1, 0x2d2d2d2d), (9995, 1, 0x8585852d), (9996, 1, 0xd6d68585), (9997, 1, 0xf8d6d6d6), (9998, 1, 0xf8f8f8f8), (9999, 1, 0xa8a8a8a8), (10000, 1, 0xa4a4a4a8), (10001, 1, 0xc8c8a4a4), (10002, 1, 0x59c8c8c8), (10003, 1, 0x59595959), (10004, 1, 0xe7e7e7e7), (10005, 1, 0x3f3f3fe7), (10006, 1, 0xa2a23f3f), (10007, 1, 0xd1a2a2a2), (10008, 1, 0xd1d1d1d1), (10009, 1, 0x1a1a1a1a), (10010, 1, 0x3c3c3c1a), (10011, 1, 0xb1b13c3c), (10012, 1, 0xc4b1b1b1), (10013, 1, 0xc4c4c4c4), (10014, 1, 0xb1b1b1b1), (10015, 1, 0x5c5c5cb1), (10016, 1, 0xebeb5c5c), (10017, 1, 0xb5ebebeb), (10018, 1, 0xb5b5b5b5), (10019, 1, 0x5c5c5c5c), (10020, 1, 0x2e2e2e5c), (10021, 1, 0x9a9a2e2e), (10022, 1, 0x4d9a9a9a), (10023, 1, 0x4d4d4d4d), (10024, 1, 0xb0b0b0b), (10025, 1, 0xf6f6f60b), (10026, 1, 0xb7b7f6f6), (10027, 1, 0x22b7b7b7), (10028, 1, 0x22222222), (10029, 1, 0xeeeeeeee), (10030, 1, 0xd3d3d3ee), (10031, 1, 0xe1e1d3d3), (10032, 1, 0x52e1e1e1), (10033, 1, 0x52525252), (10034, 1, 0x75757575), (10035, 1, 0x8a8a8a75), (10036, 1, 0x95958a8a), (10037, 1, 0x1e959595), (10038, 1, 0x1e1e1e1e), (10039, 1, 0x50505050), (10040, 1, 0x99999950), (10041, 1, 0x9e9e9999), (10042, 1, 0xe49e9e9e), (10043, 1, 0xe4e4e4e4), (10044, 1, 0x6f6f6f6f), (10045, 1, 0x9c9c9c6f), (10046, 1, 0x62629c9c), (10047, 1, 0x2626262), (10048, 2, 0x2020202), (10050, 1, 0x1f1f1f02), (10051, 1, 0x9c9c1f1f), (10052, 1, 0xec9c9c9c), (10053, 1, 0xecececec), (10054, 1, 0x79797979), (10055, 1, 0x52525279), (10056, 1, 0xe9e95252), (10057, 1, 0x7be9e9e9), (10058, 1, 0x7b7b7b7b), (10059, 1, 0x84848484), (10060, 1, 0x59595984), (10061, 1, 0xf5f55959), (10062, 1, 0x2cf5f5f5)]),
    (0xf730, 80, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xf8e2ab5f), (9985, 1, 0xa2d9ffaa), (9986, 1, 0x65d6c59)]),
    (0xf730, 81, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x4bba795f), (9985, 1, 0xece9e290), (9986, 1, 0xb8dfd9fa), (9987, 1, 0x33c76436), (9988, 1, 0xd0187389)]),
    (0xf730, 82, 0x7, 0xcbf29ce484222325, &[(9984, 1, 0xababab5f), (9985, 1, 0xb2343434), (9986, 1, 0x1b1bb2b2), (9987, 1, 0x2e2e2e1b), (9988, 1, 0xb8030303), (9989, 1, 0x81dfb8b8)]),
    (0xf730, 83, 0xe, 0xcbf29ce484222325, &[(9984, 1, 0x8686795f), (9985, 1, 0x7e7e7e86), (9986, 1, 0x34909090), (9987, 1, 0xa3a33434), (9988, 1, 0x5d5d5da3), (9989, 1, 0x3292929), (9990, 1, 0xf5f50303), (9991, 1, 0x4a4a4af5), (9992, 1, 0x86959595), (9993, 1, 0x96968686), (9994, 1, 0x27272796)]),
    (0xf800, 0, 0x0, 0xcbf29ce484222325, &[]),
    (0xf800, 1, 0x0, 0xcbf29ce484222325, &[]),
    (0xf800, 2, 0x0, 0xcbf29ce484222325, &[]),
    (0xf800, 3, 0x0, 0xcbf29ce484222325, &[]),
    (0xf800, 4, 0x0, 0xcbf29ce484222325, &[]),
    (0xf800, 5, 0x0, 0xcbf29ce484222325, &[]),
    (0xf800, 6, 0x1, 0xcbf29ce484222325, &[(9984, 1, 0x49ffcaa5)]),
    (0xf800, 7, 0x1, 0xcbf29ce484222325, &[]),
    (0xf800, 8, 0x1, 0xcbf29ce484222325, &[]),
    (0xf800, 9, 0x1, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7)]),
    (0xf800, 10, 0x1, 0xcbf29ce484222325, &[(9984, 1, 0xf159f159), (9985, 1, 0xa30af159)]),
    (0xf800, 11, 0x1, 0xcbf29ce484222325, &[(9984, 2, 0x560b560b)]),
    (0xf800, 12, 0x2, 0xcbf29ce484222325, &[(9984, 1, 0xa6f1caa5)]),
    (0xf800, 13, 0x2, 0xcbf29ce484222325, &[]),
    (0xf800, 14, 0x2, 0xcbf29ce484222325, &[]),
    (0xf800, 15, 0x2, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x3fbd3fbd)]),
    (0xf800, 16, 0x2, 0xcbf29ce484222325, &[(9984, 1, 0xf159f159), (9985, 1, 0x66c9f159), (9986, 1, 0x66c966c9)]),
    (0xf800, 17, 0x2, 0xcbf29ce484222325, &[(9984, 2, 0x560b560b), (9986, 2, 0x36153615)]),
    (0xf800, 18, 0x3, 0xcbf29ce484222325, &[(9984, 1, 0x7863caa5), (9985, 1, 0xa30af787)]),
    (0xf800, 19, 0x3, 0xcbf29ce484222325, &[]),
    (0xf800, 20, 0x3, 0xcbf29ce484222325, &[]),
    (0xf800, 21, 0x3, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x378f378f), (9986, 1, 0x44db44db)]),
    (0xf800, 22, 0x3, 0xcbf29ce484222325, &[(9984, 1, 0xf159f159), (9985, 1, 0xf6fbf159), (9986, 1, 0xf6fbf6fb), (9987, 1, 0xea75ea75), (9988, 1, 0xd018ea75)]),
    (0xf800, 23, 0x3, 0xcbf29ce484222325, &[(9984, 2, 0x560b560b), (9986, 2, 0xa0a7a0a7), (9988, 2, 0x6c9f6c9f)]),
    (0xf800, 24, 0x4, 0xcbf29ce484222325, &[(9984, 1, 0x6565caa5), (9985, 1, 0x3615d173)]),
    (0xf800, 25, 0x4, 0xcbf29ce484222325, &[]),
    (0xf800, 26, 0x4, 0xcbf29ce484222325, &[]),
    (0xf800, 27, 0x4, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x7df17df1), (9986, 1, 0xf887f887), (9987, 1, 0x36153615)]),
    (0xf800, 28, 0x4, 0xcbf29ce484222325, &[(9984, 1, 0xf159f159), (9985, 1, 0x98bdf159), (9986, 1, 0x98bd98bd), (9987, 1, 0x90019001), (9988, 1, 0x36159001), (9989, 1, 0x36153615)]),
    (0xf800, 29, 0x4, 0xcbf29ce484222325, &[(9984, 2, 0x560b560b), (9986, 2, 0xefc9efc9), (9988, 2, 0x450b450b), (9990, 2, 0x690f690f)]),
    (0xf800, 30, 0x5, 0xcbf29ce484222325, &[(9984, 1, 0xca77caa5), (9985, 1, 0xefc90b9f), (9986, 1, 0x65d0763)]),
    (0xf800, 31, 0x5, 0xcbf29ce484222325, &[]),
    (0xf800, 32, 0x5, 0xcbf29ce484222325, &[]),
    (0xf800, 33, 0x5, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x7630763), (9986, 1, 0x20732073), (9987, 1, 0xefc9efc9), (9988, 1, 0x585d585d)]),
    (0xf800, 34, 0x5, 0xcbf29ce484222325, &[(9984, 1, 0xf159f159), (9985, 1, 0x588ff159), (9986, 1, 0x588f588f), (9987, 1, 0xa3cda3cd), (9988, 1, 0xefc9a3cd), (9989, 1, 0xefc9efc9), (9990, 1, 0x9fe79fe7), (9991, 1, 0xd9049fe7)]),
    (0xf800, 35, 0x5, 0xcbf29ce484222325, &[(9984, 2, 0x560b560b), (9986, 2, 0xc7fbc7fb), (9988, 2, 0x59b759b7), (9990, 2, 0xefc9efc9), (9992, 2, 0x72817281)]),
    (0xf800, 36, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0xe819caa5), (9985, 1, 0x4613560b), (9986, 1, 0x36150763)]),
    (0xf800, 37, 0x6, 0xcbf29ce484222325, &[]),
    (0xf800, 38, 0x6, 0xcbf29ce484222325, &[]),
    (0xf800, 39, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x6c656c65), (9986, 1, 0x6c9f6c9f), (9987, 1, 0x46134613), (9988, 1, 0x585d585d), (9989, 1, 0x9d8d9d8d)]),
    (0xf800, 40, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0xf159f159), (9985, 1, 0xa6f1f159), (9986, 1, 0xa6f1a6f1), (9987, 1, 0x55d955d9), (9988, 1, 0x461355d9), (9989, 1, 0x46134613), (9990, 1, 0x9fe79fe7), (9991, 1, 0x887f9fe7), (9992, 1, 0x887f887f)]),
    (0xf800, 41, 0x6, 0xcbf29ce484222325, &[(9984, 2, 0x560b560b), (9986, 2, 0x3fbd3fbd), (9988, 2, 0x3ccd3ccd), (9990, 2, 0x46134613), (9992, 2, 0x72817281), (9994, 2, 0x90019001)]),
    (0xf800, 42, 0x7, 0xcbf29ce484222325, &[(9984, 1, 0x2cbcaa5), (9985, 1, 0x726d1ab7), (9986, 1, 0xb45f0763), (9987, 1, 0x6b53ea75)]),
    (0xf800, 43, 0x7, 0xcbf29ce484222325, &[]),
    (0xf800, 44, 0x7, 0xcbf29ce484222325, &[]),
    (0xf800, 45, 0x7, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x9770977), (9986, 1, 0x450b450b), (9987, 1, 0xdf27df27), (9988, 1, 0x585d585d), (9989, 1, 0xea97ea97), (9990, 1, 0x65656565)]),
    (0xf800, 46, 0x7, 0xcbf29ce484222325, &[(9984, 1, 0xf159f159), (9985, 1, 0x7863f159), (9986, 1, 0x78637863), (9987, 1, 0x4e254e25), (9988, 1, 0xdf274e25), (9989, 1, 0xdf27df27), (9990, 1, 0x9fe79fe7), (9991, 1, 0x8cd99fe7), (9992, 1, 0x8cd98cd9), (9993, 1, 0xd14fd14f), (9994, 1, 0xb895d14f)]),
    (0xf800, 47, 0x7, 0xcbf29ce484222325, &[(9984, 2, 0x560b560b), (9986, 2, 0x378f378f), (9988, 2, 0x8cd98cd9), (9990, 2, 0xdf27df27), (9992, 2, 0x72817281), (9994, 2, 0x202b202b), (9996, 2, 0x7fbf7fbf)]),
    (0xf800, 48, 0x8, 0xcbf29ce484222325, &[(9984, 1, 0x726dcaa5), (9985, 1, 0xfa4bb0e3), (9986, 1, 0x3990763), (9987, 1, 0xa6f13a99)]),
    (0xf800, 49, 0x8, 0xcbf29ce484222325, &[]),
    (0xf800, 50, 0x8, 0xcbf29ce484222325, &[]),
    (0xf800, 51, 0x8, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0xb279b279), (9986, 1, 0x3fbd3fbd), (9987, 1, 0x58b558b5), (9988, 1, 0x585d585d), (9989, 1, 0x48914891), (9990, 1, 0x24892489), (9991, 1, 0xba57ba57)]),
    (0xf800, 52, 0x8, 0xcbf29ce484222325, &[(9984, 1, 0xf159f159), (9985, 1, 0xcac5f159), (9986, 1, 0xcac5cac5), (9987, 1, 0xdf27df27), (9988, 1, 0x58b5df27), (9989, 1, 0x58b558b5), (9990, 1, 0x9fe79fe7), (9991, 1, 0x83a39fe7), (9992, 1, 0x83a383a3), (9993, 1, 0x77137713), (9994, 1, 0x3ccd7713), (9995, 1, 0x3ccd3ccd)]),
    (0xf800, 53, 0x8, 0xcbf29ce484222325, &[(9984, 2, 0x560b560b), (9986, 2, 0x15511551), (9988, 2, 0x8e7b8e7b), (9990, 2, 0x58b558b5), (9992, 2, 0x72817281), (9994, 2, 0xe450e45), (9996, 2, 0xae83ae83), (9998, 2, 0xbbd3bbd3)]),
    (0xf800, 54, 0x9, 0xcbf29ce484222325, &[(9984, 1, 0x7fbfcaa5), (9985, 1, 0x64df480f), (9986, 1, 0xbd830763), (9987, 1, 0x4ae19beb), (9988, 1, 0xd0180939)]),
    (0xf800, 55, 0x9, 0xcbf29ce484222325, &[]),
    (0xf800, 56, 0x9, 0xcbf29ce484222325, &[]),
    (0xf800, 57, 0x9, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x202b202b), (9986, 1, 0x66c966c9), (9987, 1, 0x64df64df), (9988, 1, 0x585d585d), (9989, 1, 0x8b3b8b3b), (9990, 1, 0x6d5b6d5b), (9991, 1, 0x58c758c7), (9992, 1, 0xf6fbf6fb)]),
    (0xf800, 58, 0x9, 0xcbf29ce484222325, &[(9984, 1, 0xf159f159), (9985, 1, 0x5ad7f159), (9986, 1, 0x5ad75ad7), (9987, 1, 0x77137713), (9988, 1, 0x64df7713), (9989, 1, 0x64df64df), (9990, 1, 0x9fe79fe7), (9991, 1, 0x2e9d9fe7), (9992, 1, 0x2e9d2e9d), (9993, 1, 0x2cb02cb), (9994, 1, 0x3fbd02cb), (9995, 1, 0x3fbd3fbd), (9996, 1, 0xd74dd74d), (9997, 1, 0x395dd74d)]),
    (0xf800, 59, 0x9, 0xcbf29ce484222325, &[(9984, 2, 0x560b560b), (9986, 2, 0x59c359c3), (9988, 2, 0x60276027), (9990, 2, 0x64df64df), (9992, 2, 0x72817281), (9994, 2, 0x480f480f), (9996, 2, 0x4e254e25), (9998, 2, 0x726d726d), (10000, 2, 0xc4afc4af)]),
    (0xf800, 60, 0xc, 0xcbf29ce484222325, &[(9984, 1, 0x7d15caa5), (9985, 1, 0x28f77713), (9986, 1, 0x87a10763), (9987, 1, 0x560be9f7), (9988, 1, 0x29f30939), (9989, 1, 0xfb7dad89)]),
    (0xf800, 61, 0xc, 0xcbf29ce484222325, &[]),
    (0xf800, 62, 0xc, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x70a170a1), (9986, 1, 0x8b6d8b6d), (9987, 1, 0x28f728f7), (9988, 1, 0x585d585d), (9989, 1, 0x3990399), (9990, 1, 0x60676067), (9991, 1, 0xd661d661), (9992, 1, 0xf6fbf6fb), (9993, 1, 0x93b193b1), (9994, 1, 0x92dd92dd), (9995, 1, 0x6bdd6bdd)]),
    (0xf800, 63, 0xc, 0xcbf29ce484222325, &[(9984, 2, 0x704d704d), (9986, 1, 0xcac5704d), (9987, 4, 0xcac5cac5), (9991, 1, 0x28f7cac5), (9992, 2, 0x28f728f7), (9994, 2, 0xe8abe8ab), (9996, 1, 0xe45e8ab), (9997, 2, 0xe450e45), (9999, 2, 0x27012701), (10001, 1, 0x97ed2701), (10002, 2, 0x97ed97ed), (10004, 2, 0x87a187a1), (10006, 1, 0x7df187a1), (10007, 2, 0x7df17df1), (10009, 2, 0x2ceb2ceb), (10011, 1, 0xc4af2ceb), (10012, 2, 0xc4afc4af)]),
    (0xf800, 64, 0xf, 0xcbf29ce484222325, &[(9984, 1, 0xf6fbcaa5), (9985, 1, 0x480fba57), (9986, 1, 0x1fcf0763), (9987, 1, 0x95455243), (9988, 1, 0x55d90939), (9989, 1, 0xde8befc9), (9990, 1, 0x2073d747), (9991, 1, 0xd904b279)]),
    (0xf800, 65, 0xf, 0xcbf29ce484222325, &[]),
    (0xf800, 66, 0xf, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0xa0a7a0a7), (9986, 1, 0xbe51be51), (9987, 1, 0x480f480f), (9988, 1, 0x585d585d), (9989, 1, 0xf807f807), (9990, 1, 0x5db35db3), (9991, 1, 0xcd8bcd8b), (9992, 1, 0xf6fbf6fb), (9993, 1, 0x60676067), (9994, 1, 0x20732073), (9995, 1, 0x9beb9beb), (9996, 1, 0xd131d131), (9997, 1, 0xf929f929), (9998, 1, 0xcc2dcc2d)]),
    (0xf800, 67, 0xf, 0xcbf29ce484222325, &[(9984, 2, 0x704d704d), (9986, 1, 0x8f2b704d), (9987, 2, 0x8f2b8f2b), (9989, 2, 0x61436143), (9991, 1, 0x1f196143), (9992, 2, 0x1f191f19), (9994, 2, 0xe8abe8ab), (9996, 1, 0xa353e8ab), (9997, 2, 0xa353a353), (9999, 2, 0xe52de52d), (10001, 1, 0xe9f7e52d), (10002, 2, 0xe9f7e9f7), (10004, 2, 0x87a187a1), (10006, 1, 0xa0a787a1), (10007, 2, 0xa0a7a0a7), (10009, 2, 0xc0d1c0d1), (10011, 1, 0x9fe7c0d1), (10012, 2, 0x9fe79fe7), (10014, 2, 0xb04fb04f), (10016, 1, 0x690fb04f), (10017, 2, 0x690f690f), (10019, 2, 0xf03ff03f), (10021, 1, 0xab76f03f)]),
    (0xf800, 68, 0x11, 0xcbf29ce484222325, &[(9984, 1, 0xccefcaa5), (9985, 1, 0x48911fb5), (9986, 1, 0x29f30763), (9987, 1, 0xd433887f), (9988, 1, 0x704d0939), (9989, 1, 0xccef61e1), (9990, 1, 0x977d747), (9991, 1, 0x726dc3a5), (9992, 1, 0xf79fcc2d)]),
    (0xf800, 69, 0x11, 0xcbf29ce484222325, &[]),
    (0xf800, 70, 0x11, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x1c5b1c5b), (9986, 1, 0xdb69db69), (9987, 1, 0x48914891), (9988, 1, 0x585d585d), (9989, 1, 0x57ab57ab), (9990, 1, 0x56f956f9), (9991, 1, 0x22492249), (9992, 1, 0xf6fbf6fb), (9993, 1, 0x8b3b8b3b), (9994, 1, 0xfa4bfa4b), (9995, 1, 0x8b558b55), (9996, 1, 0xd131d131), (9997, 1, 0x9d8d9d8d), (9998, 1, 0x1f191f19), (9999, 1, 0x72817281), (10000, 1, 0x3c1f3c1f)]),
    (0xf800, 71, 0x11, 0xcbf29ce484222325, &[(9984, 2, 0x704d704d), (9986, 1, 0x3c1f704d), (9987, 2, 0x3c1f3c1f), (9989, 2, 0x61416141), (9991, 1, 0x48916141), (9992, 2, 0x48914891), (9994, 2, 0xe8abe8ab), (9996, 1, 0x59b7e8ab), (9997, 2, 0x59b759b7), (9999, 2, 0x3fe33fe3), (10001, 1, 0x8b553fe3), (10002, 2, 0x8b558b55), (10004, 2, 0x87a187a1), (10006, 1, 0x5f7b87a1), (10007, 2, 0x5f7b5f7b), (10009, 2, 0x5fe95fe9), (10011, 1, 0xbcb15fe9), (10012, 2, 0xbcb1bcb1), (10014, 2, 0xb04fb04f), (10016, 1, 0xbbd3b04f), (10017, 2, 0xbbd3bbd3), (10019, 2, 0xde8bde8b), (10021, 1, 0xdf9de8b), (10022, 2, 0xdf90df9), (10024, 2, 0x8b558b55), (10026, 1, 0x25b48b55)]),
    (0xf800, 72, 0x21, 0xcbf29ce484222325, &[(9984, 1, 0xd14fcaa5), (9985, 1, 0xa2bbde8b), (9986, 1, 0x8ad30763), (9987, 1, 0xf807de8b), (9988, 1, 0x58ad0939), (9989, 1, 0xaed5d847), (9990, 1, 0x7957d747), (9991, 1, 0xbcb1f1cb), (9992, 1, 0xd173cc2d), (9993, 1, 0x472560bf), (9994, 1, 0xd995560b), (9995, 1, 0x1ab778ff), (9996, 1, 0x69797281), (9997, 1, 0x75fd19d7), (9998, 1, 0x480fc4af), (9999, 1, 0xae83ccef), (10000, 1, 0x54f8f535)]),
    (0xf800, 73, 0x21, 0xcbf29ce484222325, &[]),
    (0xf800, 74, 0x21, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0xa2bba2bb), (9986, 1, 0x9d1f9d1f), (9987, 1, 0xa2bba2bb), (9988, 1, 0x585d585d), (9989, 1, 0xde8bde8b), (9990, 1, 0xc7fbc7fb), (9991, 1, 0xcefdcefd), (9992, 1, 0xf6fbf6fb), (9993, 1, 0x109b109b), (9994, 1, 0x65216521), (9995, 1, 0x2cb02cb), (9996, 1, 0xd131d131), (9997, 1, 0x726d726d), (9998, 1, 0x9d1f9d1f), (9999, 1, 0xb91bb91b), (10000, 1, 0x3c1f3c1f), (10001, 1, 0xbd83bd83), (10002, 1, 0x109b109b), (10003, 1, 0xde93de93), (10004, 1, 0x6c656c65), (10005, 1, 0x3c233c23), (10006, 1, 0x20732073), (10007, 1, 0xba37ba37), (10008, 1, 0x3c233c23), (10009, 1, 0x78f378f3), (10010, 1, 0xf887f887), (10011, 1, 0x3990399), (10012, 1, 0x56f956f9), (10013, 1, 0x480f480f), (10014, 1, 0x24892489), (10015, 1, 0xdb81db81), (10016, 1, 0xf807f807)]),
    (0xf800, 75, 0x21, 0xcbf29ce484222325, &[(9984, 2, 0x704d704d), (9986, 1, 0x887f704d), (9987, 2, 0x887f887f), (9989, 2, 0xf937f937), (9991, 1, 0xcaa5f937), (9992, 2, 0xcaa5caa5), (9994, 2, 0xe8abe8ab), (9996, 1, 0xea97e8ab), (9997, 2, 0xea97ea97), (9999, 2, 0x58b558b5), (10001, 1, 0xefc958b5), (10002, 2, 0xefc9efc9), (10004, 2, 0x87a187a1), (10006, 1, 0x44db87a1), (10007, 2, 0x44db44db), (10009, 2, 0x690f690f), (10011, 1, 0x58c7690f), (10012, 2, 0x58c758c7), (10014, 2, 0xb04fb04f), (10016, 1, 0x5db3b04f), (10017, 2, 0x5db35db3), (10019, 2, 0x2cc12cc1), (10021, 1, 0xcefd2cc1), (10022, 2, 0xcefdcefd), (10024, 2, 0x8b558b55), (10026, 1, 0x585d8b55), (10027, 2, 0x585d585d), (10029, 2, 0xe94be94b), (10031, 1, 0xde93e94b), (10032, 2, 0xde93de93), (10034, 2, 0x8ad38ad3), (10036, 1, 0x36038ad3), (10037, 2, 0x36033603), (10039, 2, 0xb04fb04f), (10041, 1, 0xbbd3b04f), (10042, 2, 0xbbd3bbd3), (10044, 2, 0xe469e469), (10046, 1, 0x619be469), (10047, 2, 0x619b619b), (10049, 2, 0x4ae14ae1), (10051, 1, 0xa0a74ae1), (10052, 2, 0xa0a7a0a7), (10054, 2, 0xf937f937), (10056, 1, 0x1f19f937), (10057, 2, 0x1f191f19), (10059, 2, 0x1ab71ab7), (10061, 1, 0x59b71ab7), (10062, 2, 0x59b759b7), (10064, 2, 0x6bdd6bdd), (10066, 1, 0x49e26bdd)]),
    (0xf800, 76, 0x3f, 0xcbf29ce484222325, &[(9984, 1, 0x681bcaa5), (9985, 1, 0x69d18533), (9986, 1, 0xfc6f0763), (9987, 1, 0x8b3bbd83), (9988, 1, 0x56f90939), (9989, 1, 0xf7074891), (9990, 1, 0x4613d747), (9991, 1, 0x830dba3b), (9992, 1, 0x7fbfcc2d), (9993, 1, 0xe9f7d433), (9994, 1, 0x69d1560b), (9995, 1, 0xf1599545), (9996, 1, 0xcac57281), (9997, 1, 0x830d3603), (9998, 1, 0x450bc4af), (9999, 1, 0xb9fde8b), (10000, 1, 0x8cd9f535), (10001, 1, 0xea0de9f7), (10002, 1, 0x95dbd433), (10003, 1, 0x2291c5b), (10004, 1, 0xf1cbab49), (10005, 1, 0xcaa58cd9), (10006, 1, 0x60bfa997), (10007, 1, 0xd14fe9f7), (10008, 1, 0x887f3fbd), (10009, 1, 0x6143f887), (10010, 1, 0xa6f195db), (10011, 1, 0x71adab49), (10012, 1, 0xd7479f91), (10013, 1, 0x23af4c85), (10014, 1, 0xe91d97ff), (10015, 1, 0x86512bef)]),
    (0xf800, 77, 0x3f, 0xcbf29ce484222325, &[]),
    (0xf800, 78, 0x3f, 0xcbf29ce484222325, &[(9984, 1, 0x59b759b7), (9985, 1, 0x57c757c7), (9986, 1, 0x368d368d), (9987, 1, 0x69d169d1), (9988, 1, 0x585d585d), (9989, 1, 0xa0a7a0a7), (9990, 1, 0x78f378f3), (9991, 1, 0x74117411), (9992, 1, 0xf6fbf6fb), (9993, 1, 0xf887f887), (9994, 1, 0x8e7b8e7b), (9995, 1, 0x60676067), (9996, 1, 0xd131d131), (9997, 1, 0xefc9efc9), (9998, 1, 0xd995d995), (9999, 1, 0x5ad75ad7), (10000, 1, 0x3c1f3c1f), (10001, 1, 0x40cf40cf), (10002, 1, 0x67d567d5), (10003, 1, 0x536b536b), (10004, 1, 0x6c656c65), (10005, 1, 0x887f887f), (10006, 1, 0x3990399), (10007, 1, 0x1fcf1fcf), (10008, 1, 0x3c233c23), (10009, 1, 0x3c1f3c1f), (10010, 1, 0x585d585d), (10011, 1, 0xfda9fda9), (10012, 1, 0x56f956f9), (10013, 1, 0x450b450b), (10014, 1, 0xd385d385), (10015, 1, 0x3fbd3fbd), (10016, 1, 0xf807f807), (10017, 1, 0xfda9fda9), (10018, 1, 0x6f506f5), (10019, 1, 0x48914891), (10020, 1, 0x97ed97ed), (10021, 1, 0xc3a5c3a5), (10022, 1, 0x97ed97ed), (10023, 1, 0xe450e45), (10024, 1, 0x2cb02cb), (10025, 1, 0x71ad71ad), (10026, 1, 0x3c1f3c1f), (10027, 1, 0x3ccd3ccd), (10028, 1, 0xf841f841), (10029, 1, 0x77137713), (10030, 1, 0xea97ea97), (10031, 1, 0x58b558b5), (10032, 1, 0x5b6f5b6f), (10033, 1, 0xdf27df27), (10034, 1, 0x152f152f), (10035, 1, 0x89178917), (10036, 1, 0x6f506f5), (10037, 1, 0x44554455), (10038, 1, 0x7f5d7f5d), (10039, 1, 0x67d567d5), (10040, 1, 0x78f378f3), (10041, 1, 0xf4a3f4a3), (10042, 1, 0xbd83bd83), (10043, 1, 0x7eed7eed), (10044, 1, 0xe909e909), (10045, 1, 0x6c656c65), (10046, 1, 0x85338533)]),
    (0xf800, 79, 0x3f, 0xcbf29ce484222325, &[(9984, 2, 0x704d704d), (9986, 1, 0xfa4b704d), (9987, 2, 0xfa4bfa4b), (9989, 2, 0x61e561e5), (9991, 1, 0x69d161e5), (9992, 2, 0x69d169d1), (9994, 2, 0xe8abe8ab), (9996, 1, 0x29f3e8ab), (9997, 2, 0x29f329f3), (9999, 2, 0x726d726d), (10001, 1, 0x2e9d726d), (10002, 2, 0x2e9d2e9d), (10004, 2, 0x87a187a1), (10006, 1, 0x58c787a1), (10007, 2, 0x58c758c7), (10009, 2, 0x3a993a99), (10011, 1, 0xf4a33a99), (10012, 2, 0xf4a3f4a3), (10014, 2, 0xb04fb04f), (10016, 1, 0xc4afb04f), (10017, 2, 0xc4afc4af), (10019, 2, 0x93b193b1), (10021, 1, 0x3a9993b1), (10022, 2, 0x3a993a99), (10024, 2, 0x8b558b55), (10026, 1, 0x24898b55), (10027, 2, 0x24892489), (10029, 2, 0x887f887f), (10031, 1, 0x536b887f), (10032, 2, 0x536b536b), (10034, 2, 0x8ad38ad3), (10036, 1, 0xb45f8ad3), (10037, 2, 0xb45fb45f), (10039, 2, 0x36153615), (10041, 1, 0x9beb3615), (10042, 2, 0x9beb9beb), (10044, 2, 0xe469e469), (10046, 1, 0xd847e469), (10047, 2, 0xd847d847), (10049, 2, 0xa0a7a0a7), (10051, 1, 0xba37a0a7), (10052, 2, 0xba37ba37), (10054, 2, 0xf937f937), (10056, 1, 0xb175f937), (10057, 2, 0xb175b175), (10059, 2, 0xbbd3bbd3), (10061, 1, 0xf93bbd3), (10062, 2, 0xf930f93), (10064, 2, 0x6bdd6bdd), (10066, 1, 0x690f6bdd), (10067, 2, 0x690f690f), (10069, 2, 0xb04fb04f), (10071, 1, 0x19d7b04f), (10072, 2, 0x19d719d7), (10074, 2, 0x8e7b8e7b), (10076, 1, 0x74118e7b), (10077, 2, 0x74117411), (10079, 2, 0x45034503), (10081, 1, 0xea974503), (10082, 2, 0xea97ea97), (10084, 2, 0xbcb1bcb1), (10086, 1, 0x585dbcb1), (10087, 2, 0x585d585d), (10089, 2, 0xe8abe8ab), (10091, 1, 0x9545e8ab), (10092, 2, 0x95459545), (10094, 2, 0xb9f0b9f), (10096, 1, 0x20950b9f), (10097, 2, 0x20952095), (10099, 2, 0xca77ca77), (10101, 1, 0x7411ca77), (10102, 2, 0x74117411), (10104, 2, 0x61e561e5), (10106, 1, 0xc3a561e5), (10107, 2, 0xc3a5c3a5), (10109, 2, 0x61436143), (10111, 1, 0x3fbd6143), (10112, 2, 0x3fbd3fbd), (10114, 2, 0x83a383a3), (10116, 1, 0x900183a3), (10117, 2, 0x90019001), (10119, 2, 0xacb3acb3), (10121, 1, 0x3c23acb3), (10122, 2, 0x3c233c23), (10124, 2, 0xb279b279), (10126, 1, 0xba37b279), (10127, 2, 0xba37ba37), (10129, 2, 0xd661d661), (10131, 1, 0xcb23d661), (10132, 2, 0xcb23cb23), (10134, 2, 0xf787f787), (10136, 1, 0x977f787), (10137, 2, 0x9770977), (10139, 2, 0x887f887f), (10141, 1, 0xe899887f)]),
    (0xf800, 80, 0x7, 0xcbf29ce484222325, &[(9984, 1, 0x63726d5f), (9985, 1, 0x75b45f07), (9986, 1, 0x39b0e3ea), (9987, 1, 0x6bfda909)]),
    (0xf800, 81, 0xe, 0xcbf29ce484222325, &[(9984, 1, 0x66c9795f), (9985, 1, 0x6c6557ab), (9986, 1, 0x10050763), (9987, 1, 0x4455a831), (9988, 1, 0xdf270939), (9989, 1, 0x7c21f535), (9990, 1, 0xe4b9d747), (9991, 1, 0xd9040229)]),
    (0xf800, 82, 0x7, 0xcbf29ce484222325, &[(9984, 1, 0x27df275f), (9985, 1, 0xe7df27df), (9986, 1, 0xe79fe79f), (9987, 1, 0xd98cd99f), (9988, 1, 0x4f8cd98c), (9989, 1, 0x4fd14fd1), (9990, 1, 0x9f0b9fd1), (9991, 1, 0x4d0b9f0b), (9992, 1, 0x4dd74dd7), (9993, 1, 0x558b55d7), (9994, 1, 0xb88b558b)]),
    (0xf800, 83, 0xe, 0xcbf29ce484222325, &[(9984, 1, 0x87a1795f), (9985, 1, 0x87a187a1), (9986, 1, 0xb279b279), (9987, 1, 0x6c65b279), (9988, 1, 0x6c656c65), (9989, 1, 0x9fe79fe7), (9990, 1, 0x2bef9fe7), (9991, 1, 0x2bef2bef), (9992, 1, 0xe46be46b), (9993, 1, 0x7df1e46b), (9994, 1, 0x7df17df1), (9995, 1, 0xd74dd74d), (9996, 1, 0x2073d74d), (9997, 1, 0x20732073), (9998, 1, 0xf159f159), (9999, 1, 0xea97f159), (10000, 1, 0xea97ea97), (10001, 1, 0x57ab57ab), (10002, 1, 0xb04f57ab), (10003, 1, 0xb04fb04f), (10004, 1, 0x69d169d1), (10005, 1, 0x984169d1)]),
    (0xf8c0, 0, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 1, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 2, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 3, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 4, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 5, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 6, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 7, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 8, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 9, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 10, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 11, 0x0, 0xcbf29ce484222325, &[]),
    (0xf8c0, 12, 0x1f, 0xcbf29ce484222325, &[(9984, 1, 0x49ff179f)]),
    (0xf8c0, 13, 0x28d2, 0xcbf29ce484222325, &[]),
    (0xf8c0, 14, 0x179f, 0xcbf29ce484222325, &[]),
    (0xf8c0, 15, 0x2, 0xcbf29ce484222325, &[(9984, 1, 0x4a8c4a8c)]),
    (0xf8c0, 16, 0x3, 0xcbf29ce484222325, &[(9984, 1, 0x7d997d99), (9985, 1, 0xa30a7d99)]),
    (0xf8c0, 17, 0x4, 0xcbf29ce484222325, &[(9984, 2, 0x30a630a6)]),
    (0xf8c0, 18, 0x1f, 0xcbf29ce484222325, &[(9984, 1, 0x49ff1e1f)]),
    (0xf8c0, 19, 0x2252, 0xcbf29ce484222325, &[]),
    (0xf8c0, 20, 0x1e1f, 0xcbf29ce484222325, &[]),
    (0xf8c0, 21, 0x2, 0xcbf29ce484222325, &[(9984, 1, 0x510c510c)]),
    (0xf8c0, 22, 0x3, 0xcbf29ce484222325, &[(9984, 1, 0x4190419), (9985, 1, 0xa30a0419)]),
    (0xf8c0, 23, 0x4, 0xcbf29ce484222325, &[(9984, 2, 0x37263726)]),
    (0xf8c0, 24, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x7567249f)]),
    (0xf8c0, 25, 0x46fd, 0xcbf29ce484222325, &[]),
    (0xf8c0, 26, 0x3567, 0xcbf29ce484222325, &[]),
    (0xf8c0, 27, 0x4, 0xcbf29ce484222325, &[(9984, 1, 0x578c578c), (9985, 1, 0x75607560)]),
    (0xf8c0, 28, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0xa990a99), (9985, 1, 0x757a0a99), (9986, 1, 0x757a757a)]),
    (0xf8c0, 29, 0x8, 0xcbf29ce484222325, &[(9984, 2, 0x3da63da6), (9986, 2, 0x75937593)]),
    (0xf8c0, 30, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x20d2b1f)]),
    (0xf8c0, 31, 0x3a57, 0xcbf29ce484222325, &[]),
    (0xf8c0, 32, 0x420d, 0xcbf29ce484222325, &[]),
    (0xf8c0, 33, 0x4, 0xcbf29ce484222325, &[(9984, 1, 0x5e0c5e0c), (9985, 1, 0x2260226)]),
    (0xf8c0, 34, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0x11191119), (9985, 1, 0x2201119), (9986, 1, 0x2200220)]),
    (0xf8c0, 35, 0x8, 0xcbf29ce484222325, &[(9984, 2, 0x44264426), (9986, 2, 0x2390239)]),
    (0xf8c0, 36, 0x12, 0xcbf29ce484222325, &[(9984, 1, 0xed3319f), (9985, 1, 0xa30a2af2)]),
    (0xf8c0, 37, 0x4fe9, 0xcbf29ce484222325, &[]),
    (0xf8c0, 38, 0x2af2, 0xcbf29ce484222325, &[]),
    (0xf8c0, 39, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0x648c648c), (9985, 1, 0xecc0ecc), (9986, 1, 0x595b595b)]),
    (0xf8c0, 40, 0x9, 0xcbf29ce484222325, &[(9984, 1, 0x17991799), (9985, 1, 0xee61799), (9986, 1, 0xee60ee6), (9987, 1, 0x7a407a4), (9988, 1, 0xd01807a4)]),
    (0xf8c0, 41, 0xc, 0xcbf29ce484222325, &[(9984, 2, 0x4aa64aa6), (9986, 2, 0xeff0eff), (9988, 2, 0x35ed35ed)]),
    (0xf8c0, 42, 0x12, 0xcbf29ce484222325, &[(9984, 1, 0x1b79381f), (9985, 1, 0xa30a7f72)]),
    (0xf8c0, 43, 0x7b69, 0xcbf29ce484222325, &[]),
    (0xf8c0, 44, 0x7f72, 0xcbf29ce484222325, &[]),
    (0xf8c0, 45, 0x6, 0xcbf29ce484222325, &[(9984, 1, 0x6b0c6b0c), (9985, 1, 0x1b921b92), (9986, 1, 0x2ddb2ddb)]),
    (0xf8c0, 46, 0x9, 0xcbf29ce484222325, &[(9984, 1, 0x1e191e19), (9985, 1, 0x1b8c1e19), (9986, 1, 0x1b8c1b8c), (9987, 1, 0x5c245c24), (9988, 1, 0xd0185c24)]),
    (0xf8c0, 47, 0xc, 0xcbf29ce484222325, &[(9984, 2, 0x51265126), (9986, 2, 0x1ba51ba5), (9988, 2, 0xa6d0a6d)]),
    (0xf8c0, 48, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x5cfe569f), (9985, 1, 0x7bf0bf2)]),
    (0xf8c0, 49, 0x3408, 0xcbf29ce484222325, &[]),
    (0xf8c0, 50, 0x47bf, 0xcbf29ce484222325, &[]),
    (0xf8c0, 51, 0x8, 0xcbf29ce484222325, &[(9984, 1, 0x98c098c), (9985, 1, 0x5d185d18), (9986, 1, 0x3a5b3a5b), (9987, 1, 0x13571357)]),
    (0xf8c0, 52, 0xc, 0xcbf29ce484222325, &[(9984, 1, 0x3c993c99), (9985, 1, 0x5d113c99), (9986, 1, 0x5d115d11), (9987, 1, 0x68a468a4), (9988, 1, 0x1eef68a4), (9989, 1, 0x1eef1eef)]),
    (0xf8c0, 53, 0x10, 0xcbf29ce484222325, &[(9984, 2, 0x6fa66fa6), (9986, 2, 0x5d2a5d2a), (9988, 2, 0x16ed16ed), (9990, 2, 0x2a882a88)]),
    (0xf8c0, 54, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x69a45d1f), (9985, 1, 0x23db6072)]),
    (0xf8c0, 55, 0x17cc, 0xcbf29ce484222325, &[]),
    (0xf8c0, 56, 0x63db, 0xcbf29ce484222325, &[]),
    (0xf8c0, 57, 0x8, 0xcbf29ce484222325, &[(9984, 1, 0x100c100c), (9985, 1, 0x69be69be), (9986, 1, 0xedb0edb), (9987, 1, 0x2f742f74)]),
    (0xf8c0, 58, 0xc, 0xcbf29ce484222325, &[(9984, 1, 0x43194319), (9985, 1, 0x69d74319), (9986, 1, 0x69d769d7), (9987, 1, 0x3d243d24), (9988, 1, 0x3b0c3d24), (9989, 1, 0x3b0c3b0c)]),
    (0xf8c0, 59, 0x10, 0xcbf29ce484222325, &[(9984, 2, 0x76267626), (9986, 2, 0x69d069d0), (9988, 2, 0x6b6d6b6d), (9990, 2, 0x46a446a4)]),
    (0xf8c0, 60, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0xfd6709f), (9985, 1, 0x78715df2), (9986, 1, 0x31597549)]),
    (0xf8c0, 61, 0x6a52, 0xcbf29ce484222325, &[]),
    (0xf8c0, 62, 0xc, 0xcbf29ce484222325, &[(9984, 1, 0x238c238c), (9985, 1, 0xfd00fd0), (9986, 1, 0xc5b0c5b), (9987, 1, 0x40a040a), (9988, 1, 0x7a9e7a9e), (9989, 1, 0x8e208e2)]),
    (0xf8c0, 63, 0x1e, 0xcbf29ce484222325, &[(9984, 2, 0x3cb33cb3), (9986, 1, 0xffc3cb3), (9987, 2, 0xffc0ffc), (9989, 2, 0x17561756), (9991, 1, 0x26d31756), (9992, 2, 0x26d326d3), (9994, 2, 0xa7d0a7d), (9996, 1, 0xfde0a7d), (9997, 2, 0xfde0fde)]),
    (0xf8c0, 64, 0x14, 0xcbf29ce484222325, &[(9984, 1, 0x35e9041f), (9985, 1, 0x4ce75b72), (9986, 1, 0x1ed954c9), (9987, 1, 0x6b537374)]),
    (0xf8c0, 65, 0x1cdf, 0xcbf29ce484222325, &[]),
    (0xf8c0, 66, 0xe, 0xcbf29ce484222325, &[(9984, 1, 0x370c370c), (9985, 1, 0x35e235e2), (9986, 1, 0x9db09db), (9987, 1, 0x58805880), (9988, 1, 0x5a1e5a1e), (9989, 1, 0x76827682), (9990, 1, 0x67456745)]),
    (0xf8c0, 67, 0x23, 0xcbf29ce484222325, &[(9984, 2, 0x50335033), (9986, 1, 0x360e5033), (9987, 2, 0x360e360e), (9989, 2, 0x14d614d6), (9991, 1, 0x7b6914d6), (9992, 2, 0x7b697b69), (9994, 2, 0x69fd69fd), (9996, 1, 0x7d7d69fd), (9997, 2, 0x7d7d7d7d), (9999, 2, 0x42984298), (10001, 1, 0x81704298)]),
    (0xf8c0, 68, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x414291f), (9985, 1, 0x42763c72), (9986, 1, 0x1f8541c9), (9987, 1, 0x1fac7c74)]),
    (0xf8c0, 69, 0x73a4, 0xcbf29ce484222325, &[]),
    (0xf8c0, 70, 0x10, 0xcbf29ce484222325, &[(9984, 1, 0x5c0c5c0c), (9985, 1, 0x42d042d), (9986, 1, 0x6adb6adb), (9987, 1, 0x4e0e4e0e), (9988, 1, 0x471e471e), (9989, 1, 0x772e772e), (9990, 1, 0x70457045), (9991, 1, 0x24662466)]),
    (0xf8c0, 71, 0x28, 0xcbf29ce484222325, &[(9984, 2, 0x75337533), (9986, 1, 0x4597533), (9987, 2, 0x4590459), (9989, 2, 0x75d675d6), (9991, 1, 0x70d775d6), (9992, 2, 0x70d770d7), (9994, 2, 0x56fd56fd), (9996, 1, 0x7e2956fd), (9997, 2, 0x7e297e29), (9999, 2, 0x4b984b98), (10001, 1, 0x32944b98), (10002, 2, 0x32943294)]),
    (0xf8c0, 72, 0x0, 0xcbf29ce484222325, &[(9984, 1, 0x38f3411f), (9985, 1, 0x7f8b7472), (9986, 1, 0x573c19c9), (9987, 1, 0x50737474), (9988, 1, 0x4af67fe3), (9989, 1, 0x3e2c5126), (9990, 1, 0x76f10a6d), (9991, 1, 0x54c838a8)]),
    (0xf8c0, 73, 0x4bd, 0xcbf29ce484222325, &[]),
    (0xf8c0, 74, 0x20, 0xcbf29ce484222325, &[(9984, 1, 0x740c740c), (9985, 1, 0x38ec38ec), (9986, 1, 0x22db22db), (9987, 1, 0xb240b24), (9988, 1, 0x1f1e1f1e), (9989, 1, 0x2ee52ee5), (9990, 1, 0x68456845), (9991, 1, 0x552d552d), (9992, 1, 0x44004400), (9993, 1, 0x20342034), (9994, 1, 0x4e7f4e7f), (9995, 1, 0x1dd61dd6), (9996, 1, 0x43324332), (9997, 1, 0x2e092e09), (9998, 1, 0x38c938c9), (9999, 1, 0x4a114a11)]),
    (0xf8c0, 75, 0x50, 0xcbf29ce484222325, &[(9984, 2, 0xd330d33), (9986, 1, 0x39190d33), (9987, 2, 0x39193919), (9989, 2, 0x2dd62dd6), (9991, 1, 0x2ded2dd6), (9992, 2, 0x2ded2ded), (9994, 2, 0x2efd2efd), (9996, 1, 0x35c02efd), (9997, 2, 0x35c035c0), (9999, 2, 0x43984398), (10001, 1, 0x635b4398), (10002, 2, 0x635b635b), (10004, 2, 0x10971097), (10006, 1, 0x202d1097), (10007, 2, 0x202d202d), (10009, 2, 0x468a468a), (10011, 1, 0x3cf4468a), (10012, 2, 0x3cf43cf4), (10014, 2, 0x6d416d41), (10016, 1, 0x53926d41), (10017, 2, 0x53925392), (10019, 2, 0x38ec38ec), (10021, 1, 0x29cc38ec), (10022, 2, 0x29cc29cc)]),
    (0xf8c0, 76, 0x10, 0xcbf29ce484222325, &[(9984, 1, 0x54464c1f), (9985, 1, 0x4480372), (9986, 1, 0x45dd5cc9), (9987, 1, 0x74b5b74), (9988, 1, 0x41203ae3), (9989, 1, 0x44b5026), (9990, 1, 0x5af77d6d), (9991, 1, 0x3c60fa8), (9992, 1, 0xfe97dc7), (9993, 1, 0x5464227a), (9994, 1, 0x3e5f2731), (9995, 1, 0x3a2f7a9c), (9996, 1, 0x58c346eb), (9997, 1, 0x41af044e), (9998, 1, 0x7fc55c15), (9999, 1, 0x2c4d3610)]),
    (0xf8c0, 77, 0x73ab, 0xcbf29ce484222325, &[]),
    (0xf8c0, 78, 0x3e, 0xcbf29ce484222325, &[(9984, 1, 0x7f0c7f0c), (9985, 1, 0x545f545f), (9986, 1, 0x31db31db), (9987, 1, 0xfe00fe0), (9988, 1, 0x621e621e), (9989, 1, 0x1d861d86), (9990, 1, 0x4f454f45), (9991, 1, 0xc050c05), (9992, 1, 0x7f007f00), (9993, 1, 0x167d167d), (9994, 1, 0x4d7f4d7f), (9995, 1, 0x64156415), (9996, 1, 0x36323632), (9997, 1, 0x12101210), (9998, 1, 0xfc90fc9), (9999, 1, 0x790f790f), (10000, 1, 0x11b411b4), (10001, 1, 0x51055105), (10002, 1, 0x1b431b43), (10003, 1, 0x5bd95bd9), (10004, 1, 0x55c655c6), (10005, 1, 0x78667866), (10006, 1, 0x676d676d), (10007, 1, 0x11df11df), (10008, 1, 0x10e810e8), (10009, 1, 0x55d755d7), (10010, 1, 0x2d472d47), (10011, 1, 0x3b993b99), (10012, 1, 0x2b1a2b1a), (10013, 1, 0x1cf91cf9), (10014, 1, 0x38313831)]),
    (0xf8c0, 79, 0x9b, 0xcbf29ce484222325, &[(9984, 2, 0x18331833), (9986, 1, 0x548c1833), (9987, 2, 0x548c548c), (9989, 2, 0x3cd63cd6), (9991, 1, 0x32a93cd6), (9992, 2, 0x32a932a9), (9994, 2, 0x71fd71fd), (9996, 1, 0x246171fd), (9997, 2, 0x24612461), (9999, 2, 0x2a982a98), (10001, 1, 0x1a332a98), (10002, 2, 0x1a331a33), (10004, 2, 0x4b974b97), (10006, 1, 0x16564b97), (10007, 2, 0x16561656), (10009, 2, 0x458a458a), (10011, 1, 0x333458a), (10012, 2, 0x3330333), (10014, 2, 0x60416041), (10016, 1, 0x37996041), (10017, 2, 0x37993799), (10019, 2, 0xfec0fec), (10021, 1, 0x58ca0fec), (10022, 2, 0x58ca58ca), (10024, 2, 0x4d3b4d3b), (10026, 1, 0x14764d3b), (10027, 2, 0x14761476), (10029, 2, 0x5fe05fe), (10031, 1, 0x71d805fe), (10032, 2, 0x71d871d8), (10034, 2, 0x61a561a5), (10036, 1, 0x26bc61a5), (10037, 2, 0x26bc26bc), (10039, 2, 0x2de02de0), (10041, 1, 0x18cf2de0), (10042, 2, 0x18cf18cf), (10044, 2, 0x6edf6edf), (10046, 1, 0x4cf16edf), (10047, 2, 0x4cf14cf1), (10049, 2, 0x28122812), (10051, 1, 0x29182812), (10052, 2, 0x29182918), (10054, 2, 0x18291829), (10056, 1, 0x74b41829), (10057, 2, 0x74b474b4), (10059, 2, 0x3e943e94), (10061, 1, 0x6fc73e94)]),
    (0xf8c0, 80, 0x1c, 0xcbf29ce484222325, &[(9984, 1, 0x7e79165f), (9985, 1, 0xa354bc66)]),
    (0xf8c0, 81, 0x15, 0xcbf29ce484222325, &[(9984, 1, 0x317b795f), (9985, 1, 0x458d7932), (9986, 1, 0x579454a1), (9987, 1, 0x7b57a74)]),
    (0xf8c0, 82, 0x9, 0xcbf29ce484222325, &[(9984, 1, 0x1722175f), (9985, 1, 0xd8221722), (9986, 1, 0xd81ed81e), (9987, 1, 0xcb69cb1e), (9988, 1, 0xd069cb69)]),
    (0xf8c0, 83, 0x15, 0xcbf29ce484222325, &[(9984, 1, 0x4ae7795f), (9985, 1, 0x4ae74ae7), (9986, 1, 0x22322232), (9987, 1, 0x7de72232), (9988, 1, 0x7de77de7), (9989, 1, 0x69cf69cf), (9990, 1, 0x208969cf), (9991, 1, 0x20892089), (9992, 1, 0xb330b33), (9993, 1, 0x1850b33), (9994, 1, 0x1850185)]),
    (0x113a0, 0, 0x3e001000, 0xcbf29ce484222325, &[(334, 1, 0x3e001000), (6400, 1, 0x10031880), (6401, 1, 0xbf499e), (6402, 1, 0x12cc81), (6403, 1, 0x497c17), (6404, 1, 0x145946), (6405, 1, 0x637173), (6406, 1, 0x662724), (6407, 1, 0x8d97ed), (6408, 1, 0x88d3a6), (6409, 1, 0x47e177), (6410, 1, 0xfaad36), (6411, 1, 0x1165f1), (6412, 1, 0x3cdb9e), (6413, 1, 0x6bfdb5), (6414, 1, 0xce7318), (6415, 1, 0xd5e8ee), (6416, 1, 0x30a422), (6417, 1, 0xcf694c), (6418, 1, 0xe2ccaf), (6419, 1, 0xd96610), (6420, 1, 0x64a26f), (6421, 1, 0x730a92), (6422, 1, 0x364d3e), (6423, 1, 0x1d63a2), (6424, 1, 0xd88900), (6425, 1, 0x57037a), (6426, 1, 0xcac874), (6427, 1, 0xa1a117), (6428, 1, 0x8c4ec1), (6429, 1, 0x7bb837), (6430, 1, 0x9e53c7), (6431, 1, 0x65264d), (6432, 1, 0x802483), (6433, 1, 0xdfcd22), (6434, 1, 0xb24101), (6435, 1, 0x69350e), (6436, 1, 0xb47fb0), (6437, 1, 0x8327db), (6438, 1, 0x62719), (6439, 1, 0xad52d8), (6440, 1, 0x281441), (6441, 1, 0x67e9ac), (6442, 1, 0x9ad744), (6443, 1, 0x3142df), (6444, 1, 0xdcd5ed), (6445, 1, 0x8b7734), (6446, 1, 0x6e674d), (6447, 1, 0xf50751), (6448, 1, 0xd0f8a4), (6449, 1, 0xef7542), (6450, 1, 0x822a23), (6451, 1, 0xf9e7d9), (6452, 1, 0x4f13d), (6453, 1, 0x93c8ff), (6454, 1, 0xd6b4b1), (6455, 1, 0x3d6668), (6456, 1, 0x78726d), (6457, 1, 0x779351), (6458, 1, 0x6adaf3), (6459, 1, 0xc14631), (6460, 1, 0x2c71f9), (6461, 1, 0x9b3a7d), (6462, 1, 0x3eaf47), (6463, 1, 0x858df3), (6464, 1, 0x20212d), (6465, 1, 0xff610c), (6466, 1, 0x528702), (6467, 1, 0x897e7c), (6468, 1, 0x54f68c), (6469, 1, 0xa3edf0), (6470, 1, 0xa6f644), (6471, 1, 0xcd9d6b), (6472, 1, 0xc8a4ca), (6473, 1, 0x8701e9), (6474, 1, 0x3ad10e), (6475, 1, 0x51af36), (6476, 1, 0x7c20f9), (6477, 1, 0xab0123), (6478, 1, 0xe2b93), (6479, 1, 0x15b76d), (6480, 1, 0x709d00), (6481, 1, 0xf9221), (6482, 1, 0x2258cc), (6483, 1, 0x19f93e), (6484, 1, 0xa48f52), (6485, 1, 0xb396df), (6486, 1, 0x76ec4f), (6487, 1, 0x5df93a), (6488, 1, 0x18abdd), (6489, 1, 0x973334), (6490, 1, 0xabc62), (6491, 1, 0xe17b58), (6492, 1, 0xcce341), (6493, 1, 0xbbcc76), (6494, 1, 0xdeda4c), (6495, 1, 0xa58438), (6496, 1, 0xc06d44), (6497, 1, 0x1f0663), (6498, 1, 0xf29ced), (6499, 1, 0xa957aa), (6500, 1, 0xf4bc83), (6501, 1, 0xc3c33c), (6502, 1, 0x46968f), (6503, 1, 0xed786f), (6504, 1, 0x68856b), (6505, 1, 0xa72934), (6506, 1, 0xda9afc), (6507, 1, 0x71ac3f), (6508, 1, 0x1cbb68), (6509, 1, 0xcb9b09), (6510, 1, 0xaebed1), (6511, 1, 0x35f60c), (6512, 1, 0x10925d), (6513, 1, 0x2fbef1), (6514, 1, 0xc25513), (6515, 1, 0x399a87), (6516, 1, 0x447e55), (6517, 1, 0xd374b9), (6518, 1, 0x16f400), (6519, 1, 0x7d1ce2), (6520, 1, 0xb83379), (6521, 1, 0xb7e329), (6522, 1, 0xaa6d29), (6523, 1, 0x141d5), (6524, 1, 0x6ca642), (6525, 1, 0xdb6eac), (6526, 1, 0x7ed6be), (6527, 1, 0xc50be4), (6528, 1, 0x600af1), (6529, 1, 0x3fba2e), (6530, 1, 0x92822a), (6531, 1, 0xc9c0df), (6532, 1, 0x94d33c), (6533, 1, 0xe3a946), (6534, 1, 0xe605e1), (6535, 1, 0xde4ab), (6536, 1, 0x8b64b), (6537, 1, 0xc76196), (6538, 1, 0x7a3476), (6539, 1, 0x913942), (6540, 1, 0xbca5e4), (6541, 1, 0xeb4570), (6542, 1, 0x4e22f1), (6543, 1, 0x55c5f6), (6544, 1, 0xb0d6e3), (6545, 1, 0x4ffaba), (6546, 1, 0x622360), (6547, 1, 0x59cbfb), (6548, 1, 0xe4bcee), (6549, 1, 0xf36215), (6550, 1, 0xb6cbac), (6551, 1, 0x9dcf25), (6552, 1, 0x580c68), (6553, 1, 0xd7a33a), (6554, 1, 0x4aefaf), (6555, 1, 0x2196ef), (6556, 1, 0xcb9a3), (6557, 1, 0xfb20a6), (6558, 1, 0x1ea285), (6559, 1, 0xe522be), (6560, 1, 0xf75a), (6561, 1, 0x5f7e77), (6562, 1, 0x323821), (6563, 1, 0xe9b964), (6564, 1, 0x343a60), (6565, 1, 0x3a096), (6566, 1, 0x864521), (6567, 1, 0x2ddfe8), (6568, 1, 0xa83693), (6569, 1, 0xe7a917), (6570, 1, 0x1a9ee3), (6571, 1, 0xb15686), (6572, 1, 0x5ce014), (6573, 1, 0xb00df), (6574, 1, 0xee55d9), (6575, 1, 0x7524f3), (6576, 1, 0x506bbb), (6577, 1, 0x6f4685), (6578, 1, 0x2c11a), (6579, 1, 0x798ce3), (6580, 1, 0x844bc6), (6581, 1, 0x13617b), (6582, 1, 0x56733b), (6583, 1, 0xbd12ce), (6584, 1, 0xf834d2), (6585, 1, 0xf7736e), (6586, 1, 0xea405e), (6587, 1, 0x417bef), (6588, 1, 0xac1b0d), (6589, 1, 0x1be3eb), (6590, 1, 0xbe3d89), (6591, 1, 0x5ca8e), (6592, 1, 0xa033aa), (6593, 1, 0x7f5245), (6594, 1, 0xd2bd39), (6595, 1, 0x94381), (6596, 1, 0xd4f095), (6597, 1, 0x23a6b4), (6598, 1, 0x265538), (6599, 1, 0x4d6aee), (6600, 1, 0x48076a), (6601, 1, 0x702c0), (6602, 1, 0xbad7ac), (6603, 1, 0xd10354), (6604, 1, 0xfc6aa1), (6605, 1, 0x2bcadd), (6606, 1, 0x8e5972), (6607, 1, 0x9513ca), (6608, 1, 0xf04f0c), (6609, 1, 0x8fa258), (6610, 1, 0xa22eab), (6611, 1, 0x99dd86), (6612, 1, 0x242a84), (6613, 1, 0x336f73), (6614, 1, 0xf6ea94), (6615, 1, 0xdde5a2), (6616, 1, 0x98addf), (6617, 1, 0x1754cd), (6618, 1, 0x8a629c), (6619, 1, 0x61f01c), (6620, 1, 0x4cce26), (6621, 1, 0x3bb505), (6622, 1, 0x5ea9b1), (6623, 1, 0x25011e), (6624, 1, 0x40c006), (6625, 1, 0x9f36a0), (6626, 1, 0x7213dc), (6627, 1, 0x295c7d), (6628, 1, 0x74f785), (6629, 1, 0x43bc28), (6630, 1, 0xc6340e), (6631, 1, 0x6d8584), (6632, 1, 0xe827f8), (6633, 1, 0x276a97), (6634, 1, 0x5ae139), (6635, 1, 0xf140f3), (6636, 1, 0x9c4532), (6637, 1, 0x4ba4f4), (6638, 1, 0x2e2da4), (6639, 1, 0xb59243), (6640, 1, 0x9084fe), (6641, 1, 0xaf0e3d), (6642, 1, 0x426c79), (6643, 1, 0xb9be2d), (6644, 1, 0xc458d0), (6645, 1, 0x538d85), (6646, 1, 0x9632a1), (6647, 1, 0xfd486c), (6648, 1, 0x3876b8), (6649, 1, 0x37445f), (6650, 1, 0x2a54d2), (6651, 1, 0x81f5bf), (6652, 1, 0xecd098), (6653, 1, 0x5b977b), (6654, 1, 0xfee4e6), (6655, 1, 0x45c833), (6656, 1, 0xe09c98), (6657, 1, 0x3e003000), (6658, 1, 0x1), (6659, 1, 0x0)]),
    (0x113a0, 1, 0x3e001000, 0xcbf29ce484222325, &[(334, 1, 0x3e001000), (6400, 1, 0x10031880), (6401, 1, 0xbf499e), (6402, 1, 0x12cc81), (6403, 1, 0x497c17), (6404, 1, 0x145946), (6405, 1, 0x637173), (6406, 1, 0x662724), (6407, 1, 0x8d97ed), (6408, 1, 0x88d3a6), (6409, 1, 0x47e177), (6410, 1, 0xfaad36), (6411, 1, 0x1165f1), (6412, 1, 0x3cdb9e), (6413, 1, 0x6bfdb5), (6414, 1, 0xce7318), (6415, 1, 0xd5e8ee), (6416, 1, 0x30a422), (6417, 1, 0xcf694c), (6418, 1, 0xe2ccaf), (6419, 1, 0xd96610), (6420, 1, 0x64a26f), (6421, 1, 0x730a92), (6422, 1, 0x364d3e), (6423, 1, 0x1d63a2), (6424, 1, 0xd88900), (6425, 1, 0x57037a), (6426, 1, 0xcac874), (6427, 1, 0xa1a117), (6428, 1, 0x8c4ec1), (6429, 1, 0x7bb837), (6430, 1, 0x9e53c7), (6431, 1, 0x65264d), (6432, 1, 0x802483), (6433, 1, 0xdfcd22), (6434, 1, 0xb24101), (6435, 1, 0x69350e), (6436, 1, 0xb47fb0), (6437, 1, 0x8327db), (6438, 1, 0x62719), (6439, 1, 0xad52d8), (6440, 1, 0x281441), (6441, 1, 0x67e9ac), (6442, 1, 0x9ad744), (6443, 1, 0x3142df), (6444, 1, 0xdcd5ed), (6445, 1, 0x8b7734), (6446, 1, 0x6e674d), (6447, 1, 0xf50751), (6448, 1, 0xd0f8a4), (6449, 1, 0xef7542), (6450, 1, 0x822a23), (6451, 1, 0xf9e7d9), (6452, 1, 0x4f13d), (6453, 1, 0x93c8ff), (6454, 1, 0xd6b4b1), (6455, 1, 0x3d6668), (6456, 1, 0x78726d), (6457, 1, 0x779351), (6458, 1, 0x6adaf3), (6459, 1, 0xc14631), (6460, 1, 0x2c71f9), (6461, 1, 0x9b3a7d), (6462, 1, 0x3eaf47), (6463, 1, 0x858df3), (6464, 1, 0x20212d), (6465, 1, 0xff610c), (6466, 1, 0x528702), (6467, 1, 0x897e7c), (6468, 1, 0x54f68c), (6469, 1, 0xa3edf0), (6470, 1, 0xa6f644), (6471, 1, 0xcd9d6b), (6472, 1, 0xc8a4ca), (6473, 1, 0x8701e9), (6474, 1, 0x3ad10e), (6475, 1, 0x51af36), (6476, 1, 0x7c20f9), (6477, 1, 0xab0123), (6478, 1, 0xe2b93), (6479, 1, 0x15b76d), (6480, 1, 0x709d00), (6481, 1, 0xf9221), (6482, 1, 0x2258cc), (6483, 1, 0x19f93e), (6484, 1, 0xa48f52), (6485, 1, 0xb396df), (6486, 1, 0x76ec4f), (6487, 1, 0x5df93a), (6488, 1, 0x18abdd), (6489, 1, 0x973334), (6490, 1, 0xabc62), (6491, 1, 0xe17b58), (6492, 1, 0xcce341), (6493, 1, 0xbbcc76), (6494, 1, 0xdeda4c), (6495, 1, 0xa58438), (6496, 1, 0xc06d44), (6497, 1, 0x1f0663), (6498, 1, 0xf29ced), (6499, 1, 0xa957aa), (6500, 1, 0xf4bc83), (6501, 1, 0xc3c33c), (6502, 1, 0x46968f), (6503, 1, 0xed786f), (6504, 1, 0x68856b), (6505, 1, 0xa72934), (6506, 1, 0xda9afc), (6507, 1, 0x71ac3f), (6508, 1, 0x1cbb68), (6509, 1, 0xcb9b09), (6510, 1, 0xaebed1), (6511, 1, 0x35f60c), (6512, 1, 0x10925d), (6513, 1, 0x2fbef1), (6514, 1, 0xc25513), (6515, 1, 0x399a87), (6516, 1, 0x447e55), (6517, 1, 0xd374b9), (6518, 1, 0x16f400), (6519, 1, 0x7d1ce2), (6520, 1, 0xb83379), (6521, 1, 0xb7e329), (6522, 1, 0xaa6d29), (6523, 1, 0x141d5), (6524, 1, 0x6ca642), (6525, 1, 0xdb6eac), (6526, 1, 0x7ed6be), (6527, 1, 0xc50be4), (6528, 1, 0x600af1), (6529, 1, 0x3fba2e), (6530, 1, 0x92822a), (6531, 1, 0xc9c0df), (6532, 1, 0x94d33c), (6533, 1, 0xe3a946), (6534, 1, 0xe605e1), (6535, 1, 0xde4ab), (6536, 1, 0x8b64b), (6537, 1, 0xc76196), (6538, 1, 0x7a3476), (6539, 1, 0x913942), (6540, 1, 0xbca5e4), (6541, 1, 0xeb4570), (6542, 1, 0x4e22f1), (6543, 1, 0x55c5f6), (6544, 1, 0xb0d6e3), (6545, 1, 0x4ffaba), (6546, 1, 0x622360), (6547, 1, 0x59cbfb), (6548, 1, 0xe4bcee), (6549, 1, 0xf36215), (6550, 1, 0xb6cbac), (6551, 1, 0x9dcf25), (6552, 1, 0x580c68), (6553, 1, 0xd7a33a), (6554, 1, 0x4aefaf), (6555, 1, 0x2196ef), (6556, 1, 0xcb9a3), (6557, 1, 0xfb20a6), (6558, 1, 0x1ea285), (6559, 1, 0xe522be), (6560, 1, 0xf75a), (6561, 1, 0x5f7e77), (6562, 1, 0x323821), (6563, 1, 0xe9b964), (6564, 1, 0x343a60), (6565, 1, 0x3a096), (6566, 1, 0x864521), (6567, 1, 0x2ddfe8), (6568, 1, 0xa83693), (6569, 1, 0xe7a917), (6570, 1, 0x1a9ee3), (6571, 1, 0xb15686), (6572, 1, 0x5ce014), (6573, 1, 0xb00df), (6574, 1, 0xee55d9), (6575, 1, 0x7524f3), (6576, 1, 0x506bbb), (6577, 1, 0x6f4685), (6578, 1, 0x2c11a), (6579, 1, 0x798ce3), (6580, 1, 0x844bc6), (6581, 1, 0x13617b), (6582, 1, 0x56733b), (6583, 1, 0xbd12ce), (6584, 1, 0xf834d2), (6585, 1, 0xf7736e), (6586, 1, 0xea405e), (6587, 1, 0x417bef), (6588, 1, 0xac1b0d), (6589, 1, 0x1be3eb), (6590, 1, 0xbe3d89), (6591, 1, 0x5ca8e), (6592, 1, 0xa033aa), (6593, 1, 0x7f5245), (6594, 1, 0xd2bd39), (6595, 1, 0x94381), (6596, 1, 0xd4f095), (6597, 1, 0x23a6b4), (6598, 1, 0x265538), (6599, 1, 0x4d6aee), (6600, 1, 0x48076a), (6601, 1, 0x702c0), (6602, 1, 0xbad7ac), (6603, 1, 0xd10354), (6604, 1, 0xfc6aa1), (6605, 1, 0x2bcadd), (6606, 1, 0x8e5972), (6607, 1, 0x9513ca), (6608, 1, 0xf04f0c), (6609, 1, 0x8fa258), (6610, 1, 0xa22eab), (6611, 1, 0x99dd86), (6612, 1, 0x242a84), (6613, 1, 0x336f73), (6614, 1, 0xf6ea94), (6615, 1, 0xdde5a2), (6616, 1, 0x98addf), (6617, 1, 0x1754cd), (6618, 1, 0x8a629c), (6619, 1, 0x61f01c), (6620, 1, 0x4cce26), (6621, 1, 0x3bb505), (6622, 1, 0x5ea9b1), (6623, 1, 0x25011e), (6624, 1, 0x40c006), (6625, 1, 0x9f36a0), (6626, 1, 0x7213dc), (6627, 1, 0x295c7d), (6628, 1, 0x74f785), (6629, 1, 0x43bc28), (6630, 1, 0xc6340e), (6631, 1, 0x6d8584), (6632, 1, 0xe827f8), (6633, 1, 0x276a97), (6634, 1, 0x5ae139), (6635, 1, 0xf140f3), (6636, 1, 0x9c4532), (6637, 1, 0x4ba4f4), (6638, 1, 0x2e2da4), (6639, 1, 0xb59243), (6640, 1, 0x9084fe), (6641, 1, 0xaf0e3d), (6642, 1, 0x426c79), (6643, 1, 0xb9be2d), (6644, 1, 0xc458d0), (6645, 1, 0x538d85), (6646, 1, 0x9632a1), (6647, 1, 0xfd486c), (6648, 1, 0x3876b8), (6649, 1, 0x37445f), (6650, 1, 0x2a54d2), (6651, 1, 0x81f5bf), (6652, 1, 0xecd098), (6653, 1, 0x5b977b), (6654, 1, 0xfee4e6), (6655, 1, 0x45c833), (6656, 1, 0xe09c98), (6657, 1, 0x3e003000), (6658, 1, 0x1), (6659, 1, 0x3e001800)]),
    (0x113a0, 2, 0x3e001000, 0xcbf29ce484222325, &[(334, 1, 0x3e001000), (6400, 1, 0x10031880), (6401, 1, 0xbf499e), (6402, 1, 0x12cc81), (6403, 1, 0x497c17), (6404, 1, 0x145946), (6405, 1, 0x637173), (6406, 1, 0x662724), (6407, 1, 0x8d97ed), (6408, 1, 0x88d3a6), (6409, 1, 0x47e177), (6410, 1, 0xfaad36), (6411, 1, 0x1165f1), (6412, 1, 0x3cdb9e), (6413, 1, 0x6bfdb5), (6414, 1, 0xce7318), (6415, 1, 0xd5e8ee), (6416, 1, 0x30a422), (6417, 1, 0xcf694c), (6418, 1, 0xe2ccaf), (6419, 1, 0xd96610), (6420, 1, 0x64a26f), (6421, 1, 0x730a92), (6422, 1, 0x364d3e), (6423, 1, 0x1d63a2), (6424, 1, 0xd88900), (6425, 1, 0x57037a), (6426, 1, 0xcac874), (6427, 1, 0xa1a117), (6428, 1, 0x8c4ec1), (6429, 1, 0x7bb837), (6430, 1, 0x9e53c7), (6431, 1, 0x65264d), (6432, 1, 0x802483), (6433, 1, 0xdfcd22), (6434, 1, 0xb24101), (6435, 1, 0x69350e), (6436, 1, 0xb47fb0), (6437, 1, 0x8327db), (6438, 1, 0x62719), (6439, 1, 0xad52d8), (6440, 1, 0x281441), (6441, 1, 0x67e9ac), (6442, 1, 0x9ad744), (6443, 1, 0x3142df), (6444, 1, 0xdcd5ed), (6445, 1, 0x8b7734), (6446, 1, 0x6e674d), (6447, 1, 0xf50751), (6448, 1, 0xd0f8a4), (6449, 1, 0xef7542), (6450, 1, 0x822a23), (6451, 1, 0xf9e7d9), (6452, 1, 0x4f13d), (6453, 1, 0x93c8ff), (6454, 1, 0xd6b4b1), (6455, 1, 0x3d6668), (6456, 1, 0x78726d), (6457, 1, 0x779351), (6458, 1, 0x6adaf3), (6459, 1, 0xc14631), (6460, 1, 0x2c71f9), (6461, 1, 0x9b3a7d), (6462, 1, 0x3eaf47), (6463, 1, 0x858df3), (6464, 1, 0x20212d), (6465, 1, 0xff610c), (6466, 1, 0x528702), (6467, 1, 0x897e7c), (6468, 1, 0x54f68c), (6469, 1, 0xa3edf0), (6470, 1, 0xa6f644), (6471, 1, 0xcd9d6b), (6472, 1, 0xc8a4ca), (6473, 1, 0x8701e9), (6474, 1, 0x3ad10e), (6475, 1, 0x51af36), (6476, 1, 0x7c20f9), (6477, 1, 0xab0123), (6478, 1, 0xe2b93), (6479, 1, 0x15b76d), (6480, 1, 0x709d00), (6481, 1, 0xf9221), (6482, 1, 0x2258cc), (6483, 1, 0x19f93e), (6484, 1, 0xa48f52), (6485, 1, 0xb396df), (6486, 1, 0x76ec4f), (6487, 1, 0x5df93a), (6488, 1, 0x18abdd), (6489, 1, 0x973334), (6490, 1, 0xabc62), (6491, 1, 0xe17b58), (6492, 1, 0xcce341), (6493, 1, 0xbbcc76), (6494, 1, 0xdeda4c), (6495, 1, 0xa58438), (6496, 1, 0xc06d44), (6497, 1, 0x1f0663), (6498, 1, 0xf29ced), (6499, 1, 0xa957aa), (6500, 1, 0xf4bc83), (6501, 1, 0xc3c33c), (6502, 1, 0x46968f), (6503, 1, 0xed786f), (6504, 1, 0x68856b), (6505, 1, 0xa72934), (6506, 1, 0xda9afc), (6507, 1, 0x71ac3f), (6508, 1, 0x1cbb68), (6509, 1, 0xcb9b09), (6510, 1, 0xaebed1), (6511, 1, 0x35f60c), (6512, 1, 0x10925d), (6513, 1, 0x2fbef1), (6514, 1, 0xc25513), (6515, 1, 0x399a87), (6516, 1, 0x447e55), (6517, 1, 0xd374b9), (6518, 1, 0x16f400), (6519, 1, 0x7d1ce2), (6520, 1, 0xb83379), (6521, 1, 0xb7e329), (6522, 1, 0xaa6d29), (6523, 1, 0x141d5), (6524, 1, 0x6ca642), (6525, 1, 0xdb6eac), (6526, 1, 0x7ed6be), (6527, 1, 0xc50be4), (6528, 1, 0x600af1), (6529, 1, 0x3fba2e), (6530, 1, 0x92822a), (6531, 1, 0xc9c0df), (6532, 1, 0x94d33c), (6533, 1, 0xe3a946), (6534, 1, 0xe605e1), (6535, 1, 0xde4ab), (6536, 1, 0x8b64b), (6537, 1, 0xc76196), (6538, 1, 0x7a3476), (6539, 1, 0x913942), (6540, 1, 0xbca5e4), (6541, 1, 0xeb4570), (6542, 1, 0x4e22f1), (6543, 1, 0x55c5f6), (6544, 1, 0xb0d6e3), (6545, 1, 0x4ffaba), (6546, 1, 0x622360), (6547, 1, 0x59cbfb), (6548, 1, 0xe4bcee), (6549, 1, 0xf36215), (6550, 1, 0xb6cbac), (6551, 1, 0x9dcf25), (6552, 1, 0x580c68), (6553, 1, 0xd7a33a), (6554, 1, 0x4aefaf), (6555, 1, 0x2196ef), (6556, 1, 0xcb9a3), (6557, 1, 0xfb20a6), (6558, 1, 0x1ea285), (6559, 1, 0xe522be), (6560, 1, 0xf75a), (6561, 1, 0x5f7e77), (6562, 1, 0x323821), (6563, 1, 0xe9b964), (6564, 1, 0x343a60), (6565, 1, 0x3a096), (6566, 1, 0x864521), (6567, 1, 0x2ddfe8), (6568, 1, 0xa83693), (6569, 1, 0xe7a917), (6570, 1, 0x1a9ee3), (6571, 1, 0xb15686), (6572, 1, 0x5ce014), (6573, 1, 0xb00df), (6574, 1, 0xee55d9), (6575, 1, 0x7524f3), (6576, 1, 0x506bbb), (6577, 1, 0x6f4685), (6578, 1, 0x2c11a), (6579, 1, 0x798ce3), (6580, 1, 0x844bc6), (6581, 1, 0x13617b), (6582, 1, 0x56733b), (6583, 1, 0xbd12ce), (6584, 1, 0xf834d2), (6585, 1, 0xf7736e), (6586, 1, 0xea405e), (6587, 1, 0x417bef), (6588, 1, 0xac1b0d), (6589, 1, 0x1be3eb), (6590, 1, 0xbe3d89), (6591, 1, 0x5ca8e), (6592, 1, 0xa033aa), (6593, 1, 0x7f5245), (6594, 1, 0xd2bd39), (6595, 1, 0x94381), (6596, 1, 0xd4f095), (6597, 1, 0x23a6b4), (6598, 1, 0x265538), (6599, 1, 0x4d6aee), (6600, 1, 0x48076a), (6601, 1, 0x702c0), (6602, 1, 0xbad7ac), (6603, 1, 0xd10354), (6604, 1, 0xfc6aa1), (6605, 1, 0x2bcadd), (6606, 1, 0x8e5972), (6607, 1, 0x9513ca), (6608, 1, 0xf04f0c), (6609, 1, 0x8fa258), (6610, 1, 0xa22eab), (6611, 1, 0x99dd86), (6612, 1, 0x242a84), (6613, 1, 0x336f73), (6614, 1, 0xf6ea94), (6615, 1, 0xdde5a2), (6616, 1, 0x98addf), (6617, 1, 0x1754cd), (6618, 1, 0x8a629c), (6619, 1, 0x61f01c), (6620, 1, 0x4cce26), (6621, 1, 0x3bb505), (6622, 1, 0x5ea9b1), (6623, 1, 0x25011e), (6624, 1, 0x40c006), (6625, 1, 0x9f36a0), (6626, 1, 0x7213dc), (6627, 1, 0x295c7d), (6628, 1, 0x74f785), (6629, 1, 0x43bc28), (6630, 1, 0xc6340e), (6631, 1, 0x6d8584), (6632, 1, 0xe827f8), (6633, 1, 0x276a97), (6634, 1, 0x5ae139), (6635, 1, 0xf140f3), (6636, 1, 0x9c4532), (6637, 1, 0x4ba4f4), (6638, 1, 0x2e2da4), (6639, 1, 0xb59243), (6640, 1, 0x9084fe), (6641, 1, 0xaf0e3d), (6642, 1, 0x426c79), (6643, 1, 0xb9be2d), (6644, 1, 0xc458d0), (6645, 1, 0x538d85), (6646, 1, 0x9632a1), (6647, 1, 0xfd486c), (6648, 1, 0x3876b8), (6649, 1, 0x37445f), (6650, 1, 0x2a54d2), (6651, 1, 0x81f5bf), (6652, 1, 0xecd098), (6653, 1, 0x5b977b), (6654, 1, 0xfee4e6), (6655, 1, 0x45c833), (6656, 1, 0xe09c98), (6657, 1, 0x0), (6658, 1, 0x1), (6659, 1, 0x0)]),
    (0x11410, 0, 0x2, 0xcbf29ce484222325, &[(6658, 1, 0x2)]),
    (0x11410, 1, 0x1, 0xcbf29ce484222325, &[(6658, 1, 0x1)]),
    (0x11410, 2, 0x80000000, 0xcbf29ce484222325, &[(6658, 1, 0x80000000)]),
    (0x11410, 3, 0x0, 0xcbf29ce484222325, &[(6658, 1, 0x0)]),
    (0x11430, 0, 0x1, 0xcbf29ce484222325, &[(6658, 1, 0x1)]),
    (0x11430, 1, 0x7fffffff, 0xcbf29ce484222325, &[(6658, 1, 0x7fffffff)]),
    (0x11430, 2, 0x0, 0x233f9b3324d9219e, &[(37, 1, 0x1), (38, 1, 0xa), (334, 1, 0x0), (6400, 1, 0x10031880), (6658, 1, 0x0)]),
    (0x11430, 3, 0x0, 0x233f9b3324d9219e, &[(37, 1, 0x1), (38, 1, 0xa), (334, 1, 0x3e001800), (6400, 1, 0x10031880), (6658, 2, 0x0)]),
    (0x11430, 4, 0xffffffff, 0x233f9b3324d9219e, &[(37, 1, 0x1), (38, 1, 0xa), (334, 1, 0x3e002000), (6400, 1, 0x10031880), (6658, 1, 0xffffffff), (6659, 1, 0x0)]),
    (0x11430, 5, 0x0, 0x233f9b3324d9219e, &[(37, 1, 0x1), (38, 1, 0xa), (6400, 1, 0x10031880), (6658, 1, 0x0), (7171, 1, 0x0)]),
    (0x11430, 6, 0x0, 0x233f9b3324d9219e, &[(37, 1, 0x1), (38, 1, 0xa), (6400, 1, 0x10031880), (6658, 2, 0x0), (7683, 1, 0x3e002800)]),
    (0x11430, 7, 0x0, 0x233f9b3324d9219e, &[(37, 1, 0x1), (38, 1, 0xa), (6400, 1, 0x10031880), (6658, 1, 0x0), (8195, 1, 0x0)]),
    (0x11430, 8, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x11472), (6400, 1, 0x10031880), (6658, 1, 0x0)]),
    (0x11430, 9, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x11461), (6400, 1, 0x10031880), (6658, 1, 0x0)]),
    (0x114a0, 0, 0x1, 0xcbf29ce484222325, &[(9216, 1, 0x3e001000)]),
    (0x114a0, 1, 0x1, 0xcbf29ce484222325, &[(9216, 1, 0x3e001000)]),
    (0x114a0, 2, 0x1, 0xcbf29ce484222325, &[(9216, 1, 0x3e003000)]),
    (0x114a0, 3, 0x0, 0xcbf29ce484222325, &[]),
    (0x114a0, 4, 0x0, 0xcbf29ce484222325, &[]),
    (0x114a0, 5, 0x1234, 0x17be18f2cd665a80, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x114e0, 0, 0x3e001000, 0xcbf29ce484222325, &[(9220, 1, 0x3cd48b93), (9221, 1, 0xa4319bd6), (9222, 1, 0x8ef1213d), (9223, 1, 0xd0e0f178), (9224, 1, 0xcc90677), (9225, 1, 0x9cd6b16a), (9226, 1, 0x116031c1), (9227, 1, 0x4dfd602c), (9228, 1, 0x8aea5d9b), (9229, 1, 0xcfc4763e), (9230, 1, 0x9c93a885), (9231, 1, 0x7a108020), (9232, 1, 0x857234ff), (9233, 1, 0xb1403e52), (9234, 1, 0xeb88c989), (9235, 1, 0x610ec554), (9236, 1, 0x520270a3), (9237, 1, 0x5f5a9da6), (9238, 1, 0x940f18cd), (9239, 1, 0x3119e3c8), (9240, 1, 0x4a093487), (9241, 1, 0xcb03683a), (9242, 1, 0x14cc5a51), (9243, 1, 0x88b4cf7c), (9244, 1, 0x7b64e4ab), (9245, 1, 0x85db20e), (9246, 1, 0x61809215), (9247, 1, 0xae37bc70), (9248, 1, 0xb148250f), (9249, 1, 0x9a53cf22), (9250, 1, 0xb18a0419), (9251, 1, 0xa4841ea4), (9252, 1, 0x395dd9b3), (9253, 1, 0xcd6b5376), (9254, 1, 0x94a9345d), (9255, 1, 0x50f8aa18), (9256, 1, 0x92d2697), (9257, 1, 0x75d9130a), (9258, 1, 0x9204e6e1), (9259, 1, 0x26a552cc), (9260, 1, 0x27bd6fbb), (9261, 1, 0xa4d521de), (9262, 1, 0xd56e1fa5), (9263, 1, 0xabf4cc0), (9264, 1, 0x7f7a591f), (9265, 1, 0x292ed3f2), (9266, 1, 0xaee422a9), (9267, 1, 0x66550bf4), (9268, 1, 0x7c57c6c3), (9269, 1, 0xef20bd46), (9270, 1, 0xe85873ed), (9271, 1, 0x99424468), (9272, 1, 0x1a35dca7), (9273, 1, 0x9364b1da), (9274, 1, 0x35b2d771), (9275, 1, 0x4263ea1c), (9276, 1, 0x4784fecb), (9277, 1, 0xbd87c5ae), (9278, 1, 0x43155135), (9279, 1, 0x110c3110), (9280, 1, 0xc029d12f), (9281, 1, 0x157e4cc2), (9282, 1, 0x25602539), (9283, 1, 0x13b68d44), (9284, 1, 0xc4a137d3), (9285, 1, 0xe877db16), (9286, 1, 0x30f5d77d), (9287, 1, 0xb7fbb2b8), (9288, 1, 0x516456b7), (9289, 1, 0xd0f344aa), (9290, 1, 0x7abf2c01), (9291, 1, 0xefc5956c), (9292, 1, 0xba8c91db), (9293, 1, 0xf6129d7e), (9294, 1, 0x876f26c5), (9295, 1, 0x2fc36960), (9296, 1, 0xcfb78d3f), (9297, 1, 0xb62f3992), (9298, 1, 0xed070bc9), (9299, 1, 0x3b1da294), (9300, 1, 0xec2b2ce3), (9301, 1, 0xd0adace6), (9302, 1, 0xea9a5f0d), (9303, 1, 0xf069f508), (9304, 1, 0x973994c7), (9305, 1, 0x6311cb7a), (9306, 1, 0x3a52e491), (9307, 1, 0x8bdf54bc), (9308, 1, 0x98e528eb), (9309, 1, 0x4d52a94e), (9310, 1, 0xa1b4a055), (9311, 1, 0x12c9f5b0), (9312, 1, 0xa6c48d4f), (9313, 1, 0xd16e9a62), (9314, 1, 0x421d659), (9315, 1, 0xdc3f4be4), (9316, 1, 0xd26a5f3), (9317, 1, 0x823f32b6), (9318, 1, 0xfb9f0a9d), (9319, 1, 0x6b120b58), (9320, 1, 0xf87696d7), (9321, 1, 0xd58d464a), (9322, 1, 0x3bd70121), (9323, 1, 0xd06280c), (9324, 1, 0x42dfc3fb), (9325, 1, 0xed64e91e), (9326, 1, 0x435ebde5), (9327, 1, 0xf344d600), (9328, 1, 0xea31d15f), (9329, 1, 0x6ca96f32), (9330, 1, 0x1f3984e9), (9331, 1, 0xb8108934), (9332, 1, 0x9204a303), (9333, 1, 0x6ae96c86), (9334, 1, 0x449cda2d), (9335, 1, 0x85b8f5a8), (9336, 1, 0xb61c5ce7), (9337, 1, 0xdb72b51a), (9338, 1, 0xc4f481b1), (9339, 1, 0x52cf0f5c), (9340, 1, 0x710d630b), (9341, 1, 0xfba65cee), (9342, 1, 0x60267f75), (9343, 1, 0xe7990a50), (9344, 1, 0xfb20596f), (9345, 1, 0x9c8cb802), (9346, 1, 0x39171779), (9347, 1, 0xa0c65a84), (9348, 1, 0x45762413), (9349, 1, 0x5ba95a56), (9350, 1, 0x306ccdbd), (9351, 1, 0x2363b3f8), (9352, 1, 0x556be6f7), (9353, 1, 0x1f0f17ea), (9354, 1, 0x29946641), (9355, 1, 0x760f0aac), (9356, 1, 0x443f061b), (9357, 1, 0x68b404be), (9358, 1, 0xbe04e505), (9359, 1, 0x336b92a0), (9360, 1, 0x6f1257f), (9361, 1, 0x550574d2), (9362, 1, 0x22c38e09), (9363, 1, 0xc9d5bfd4), (9364, 1, 0x626c2923), (9365, 1, 0x58bbfc26), (9366, 1, 0x4427e54d), (9367, 1, 0xfc574648), (9368, 1, 0xafe63507), (9369, 1, 0x11ef6eba), (9370, 1, 0x5bdfaed1), (9371, 1, 0x18db19fc), (9372, 1, 0x5585ad2b), (9373, 1, 0xc06ae08e), (9374, 1, 0x8532ee95), (9375, 1, 0x97a16ef0), (9376, 1, 0x1745358f), (9377, 1, 0x3940a5a2), (9378, 1, 0x1387e899), (9379, 1, 0x17f3b924), (9380, 1, 0xa417b233), (9381, 1, 0x699e51f6), (9382, 1, 0xaf2720dd), (9383, 1, 0xee18ac98), (9384, 1, 0x34c4717), (9385, 1, 0xbce0b98a), (9386, 1, 0x7c3f5b61), (9387, 1, 0xb6883d4c), (9388, 1, 0xc632583b), (9389, 1, 0xf9e7f05e), (9390, 1, 0xd0299c25), (9391, 1, 0xa25f9f40), (9392, 1, 0x21fd899f), (9393, 1, 0x6bab4a72), (9394, 1, 0x38ed2729), (9395, 1, 0x71154674), (9396, 1, 0x55e9bf43), (9397, 1, 0x690d5bc6), (9398, 1, 0xdb03806d), (9399, 1, 0x4b6ce6e8), (9400, 1, 0x19f1d27), (9401, 1, 0x8feff85a), (9402, 1, 0x695c6bf1), (9403, 1, 0xf3ab749c), (9404, 1, 0x4fd6074b), (9405, 1, 0x4788342e), (9406, 1, 0x3ba1edb5), (9407, 1, 0xff0b2390), (9408, 1, 0x193b21af), (9409, 1, 0x5df26342), (9410, 1, 0x46bc49b9), (9411, 1, 0xc6f67c4), (9412, 1, 0x63935053), (9413, 1, 0xd5061996), (9414, 1, 0xfb9603fd), (9415, 1, 0x2c58f538), (9416, 1, 0xe11fb737), (9417, 1, 0x326a2b2a), (9418, 1, 0x501fe081), (9419, 1, 0xee19bfec), (9420, 1, 0x5441ba5b), (9421, 1, 0xe6e8abfe), (9422, 1, 0x7694e345), (9423, 1, 0xc648fbe0), (9424, 1, 0xfb5efdbf), (9425, 1, 0xa102f012), (9426, 1, 0x6fe5049), (9427, 1, 0xc2771d14), (9428, 1, 0x69056563), (9429, 1, 0x9ec58b66), (9430, 1, 0x9ef7ab8d), (9431, 1, 0xbe21d788), (9432, 1, 0x6c4f1547), (9433, 1, 0x52dc51fa), (9434, 1, 0x3bb2b911), (9435, 1, 0x8ce81f3c), (9436, 1, 0xed86716b), (9437, 1, 0xf0e657ce), (9438, 1, 0xd23b7cd5), (9439, 1, 0xcdfe2830), (9440, 1, 0xe30a1dcf), (9441, 1, 0xb509f0e2), (9442, 1, 0xe9fc3ad9), (9443, 1, 0x5ce16664), (9444, 1, 0xc270fe73), (9445, 1, 0xfac8b136), (9446, 1, 0x3d81771d), (9447, 1, 0x934c8dd8), (9448, 1, 0x11ee3757), (9449, 1, 0x77136cca), (9450, 1, 0xa57df5a1), (9451, 1, 0xd06b928c), (9452, 1, 0xfdf52c7b), (9453, 1, 0x299e379e), (9454, 1, 0xd20eba65), (9455, 1, 0xf94fa880), (9456, 1, 0x171d81df), (9457, 1, 0xd97465b2), (9458, 1, 0x963f0969), (9459, 1, 0xe6a343b4), (9460, 1, 0x9c471b83), (9461, 1, 0x30cc8b06), (9462, 1, 0xc9cc66ad), (9463, 1, 0xf39e1828), (9464, 1, 0xf4fe1d67), (9465, 1, 0xcc1c7b9a), (9466, 1, 0x52a9631), (9467, 1, 0x223919dc), (9468, 1, 0x401eeb8b), (9469, 1, 0xd06d4b6e), (9470, 1, 0xbbc79bf5), (9471, 1, 0x88a27cd0), (9472, 1, 0x1aba29ef), (9473, 1, 0xdcef4e82), (9474, 1, 0x788fbbf9), (9475, 1, 0xfbf1b504)]),
    (0x19e80, 0, 0x0, 0x72bb71e38df3164b, &[(37, 1, 0x2), (38, 1, 0x14)]),
    (0x19e80, 1, 0x1, 0x4b645498216de398, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x19e80, 2, 0x80000000, 0x4b645498216de398, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x7f50, 0, 0x3e006800, 0x607cf33aaa982393, &[(37, 1, 0x1), (38, 1, 0xa), (334, 1, 0x3e006800), (12032, 1, 0x10031880), (12033, 1, 0xbf499e), (12034, 1, 0x12cc81), (12035, 1, 0x497c17), (12036, 1, 0x145946), (12037, 1, 0x637173), (12038, 1, 0x662724), (12039, 1, 0x8d97ed), (12040, 1, 0x88d3a6), (12041, 1, 0x47e177), (12042, 1, 0xfaad36), (12043, 1, 0x1165f1), (12044, 1, 0x3cdb9e), (12045, 1, 0x6bfdb5), (12046, 1, 0xce7318), (12047, 1, 0xd5e8ee), (12048, 1, 0x30a422), (12049, 1, 0xcf694c), (12050, 1, 0xe2ccaf), (12051, 1, 0xd96610), (12052, 1, 0x64a26f), (12053, 1, 0x730a92), (12054, 1, 0x364d3e), (12055, 1, 0x1d63a2), (12056, 1, 0xd88900), (12057, 1, 0x57037a), (12058, 1, 0xcac874), (12059, 1, 0xa1a117), (12060, 1, 0x8c4ec1), (12061, 1, 0x7bb837), (12062, 1, 0x9e53c7), (12063, 1, 0x65264d), (12064, 1, 0x802483), (12065, 1, 0xdfcd22), (12066, 1, 0xb24101), (12067, 1, 0x69350e), (12068, 1, 0xb47fb0), (12069, 1, 0x8327db), (12070, 1, 0x62719), (12071, 1, 0xad52d8), (12072, 1, 0x281441), (12073, 1, 0x67e9ac), (12074, 1, 0x9ad744), (12075, 1, 0x3142df), (12076, 1, 0xdcd5ed), (12077, 1, 0x8b7734), (12078, 1, 0x6e674d), (12079, 1, 0xf50751), (12080, 1, 0xd0f8a4), (12081, 1, 0xef7542), (12082, 1, 0x822a23), (12083, 1, 0xf9e7d9), (12084, 1, 0x4f13d), (12085, 1, 0x93c8ff), (12086, 1, 0xd6b4b1), (12087, 1, 0x3d6668), (12088, 1, 0x78726d), (12089, 1, 0x779351), (12090, 1, 0x6adaf3), (12091, 1, 0xc14631), (12092, 1, 0x2c71f9), (12093, 1, 0x9b3a7d), (12094, 1, 0x3eaf47), (12095, 1, 0x858df3), (12096, 1, 0x20212d), (12097, 1, 0xff610c), (12098, 1, 0x528702), (12099, 1, 0x897e7c), (12100, 1, 0x54f68c), (12101, 1, 0xa3edf0), (12102, 1, 0xa6f644), (12103, 1, 0xcd9d6b), (12104, 1, 0xc8a4ca), (12105, 1, 0x8701e9), (12106, 1, 0x3ad10e), (12107, 1, 0x51af36), (12108, 1, 0x7c20f9), (12109, 1, 0xab0123), (12110, 1, 0xe2b93), (12111, 1, 0x15b76d), (12112, 1, 0x709d00), (12113, 1, 0xf9221), (12114, 1, 0x2258cc), (12115, 1, 0x19f93e), (12116, 1, 0xa48f52), (12117, 1, 0xb396df), (12118, 1, 0x76ec4f), (12119, 1, 0x5df93a), (12120, 1, 0x18abdd), (12121, 1, 0x973334), (12122, 1, 0xabc62), (12123, 1, 0xe17b58), (12124, 1, 0xcce341), (12125, 1, 0xbbcc76), (12126, 1, 0xdeda4c), (12127, 1, 0xa58438), (12128, 1, 0xc06d44), (12129, 1, 0x1f0663), (12130, 1, 0xf29ced), (12131, 1, 0xa957aa), (12132, 1, 0xf4bc83), (12133, 1, 0xc3c33c), (12134, 1, 0x46968f), (12135, 1, 0xed786f), (12136, 1, 0x68856b), (12137, 1, 0xa72934), (12138, 1, 0xda9afc), (12139, 1, 0x71ac3f), (12140, 1, 0x1cbb68), (12141, 1, 0xcb9b09), (12142, 1, 0xaebed1), (12143, 1, 0x35f60c), (12144, 1, 0x10925d), (12145, 1, 0x2fbef1), (12146, 1, 0xc25513), (12147, 1, 0x399a87), (12148, 1, 0x447e55), (12149, 1, 0xd374b9), (12150, 1, 0x16f400), (12151, 1, 0x7d1ce2), (12152, 1, 0xb83379), (12153, 1, 0xb7e329), (12154, 1, 0xaa6d29), (12155, 1, 0x141d5), (12156, 1, 0x6ca642), (12157, 1, 0xdb6eac), (12158, 1, 0x7ed6be), (12159, 1, 0xc50be4), (12160, 1, 0x600af1), (12161, 1, 0x3fba2e), (12162, 1, 0x92822a), (12163, 1, 0xc9c0df), (12164, 1, 0x94d33c), (12165, 1, 0xe3a946), (12166, 1, 0xe605e1), (12167, 1, 0xde4ab), (12168, 1, 0x8b64b), (12169, 1, 0xc76196), (12170, 1, 0x7a3476), (12171, 1, 0x913942), (12172, 1, 0xbca5e4), (12173, 1, 0xeb4570), (12174, 1, 0x4e22f1), (12175, 1, 0x55c5f6), (12176, 1, 0xb0d6e3), (12177, 1, 0x4ffaba), (12178, 1, 0x622360), (12179, 1, 0x59cbfb), (12180, 1, 0xe4bcee), (12181, 1, 0xf36215), (12182, 1, 0xb6cbac), (12183, 1, 0x9dcf25), (12184, 1, 0x580c68), (12185, 1, 0xd7a33a), (12186, 1, 0x4aefaf), (12187, 1, 0x2196ef), (12188, 1, 0xcb9a3), (12189, 1, 0xfb20a6), (12190, 1, 0x1ea285), (12191, 1, 0xe522be), (12192, 1, 0xf75a), (12193, 1, 0x5f7e77), (12194, 1, 0x323821), (12195, 1, 0xe9b964), (12196, 1, 0x343a60), (12197, 1, 0x3a096), (12198, 1, 0x864521), (12199, 1, 0x2ddfe8), (12200, 1, 0xa83693), (12201, 1, 0xe7a917), (12202, 1, 0x1a9ee3), (12203, 1, 0xb15686), (12204, 1, 0x5ce014), (12205, 1, 0xb00df), (12206, 1, 0xee55d9), (12207, 1, 0x7524f3), (12208, 1, 0x506bbb), (12209, 1, 0x6f4685), (12210, 1, 0x2c11a), (12211, 1, 0x798ce3), (12212, 1, 0x844bc6), (12213, 1, 0x13617b), (12214, 1, 0x56733b), (12215, 1, 0xbd12ce), (12216, 1, 0xf834d2), (12217, 1, 0xf7736e), (12218, 1, 0xea405e), (12219, 1, 0x417bef), (12220, 1, 0xac1b0d), (12221, 1, 0x1be3eb), (12222, 1, 0xbe3d89), (12223, 1, 0x5ca8e), (12224, 1, 0xa033aa), (12225, 1, 0x7f5245), (12226, 1, 0xd2bd39), (12227, 1, 0x94381), (12228, 1, 0xd4f095), (12229, 1, 0x23a6b4), (12230, 1, 0x265538), (12231, 1, 0x4d6aee), (12232, 1, 0x48076a), (12233, 1, 0x702c0), (12234, 1, 0xbad7ac), (12235, 1, 0xd10354), (12236, 1, 0xfc6aa1), (12237, 1, 0x2bcadd), (12238, 1, 0x8e5972), (12239, 1, 0x9513ca), (12240, 1, 0xf04f0c), (12241, 1, 0x8fa258), (12242, 1, 0xa22eab), (12243, 1, 0x99dd86), (12244, 1, 0x242a84), (12245, 1, 0x336f73), (12246, 1, 0xf6ea94), (12247, 1, 0xdde5a2), (12248, 1, 0x98addf), (12249, 1, 0x1754cd), (12250, 1, 0x8a629c), (12251, 1, 0x61f01c), (12252, 1, 0x4cce26), (12253, 1, 0x3bb505), (12254, 1, 0x5ea9b1), (12255, 1, 0x25011e), (12256, 1, 0x40c006), (12257, 1, 0x9f36a0), (12258, 1, 0x7213dc), (12259, 1, 0x295c7d), (12260, 1, 0x74f785), (12261, 1, 0x43bc28), (12262, 1, 0xc6340e), (12263, 1, 0x6d8584), (12264, 1, 0xe827f8), (12265, 1, 0x276a97), (12266, 1, 0x5ae139), (12267, 1, 0xf140f3), (12268, 1, 0x9c4532), (12269, 1, 0x4ba4f4), (12270, 1, 0x2e2da4), (12271, 1, 0xb59243), (12272, 1, 0x9084fe), (12273, 1, 0xaf0e3d), (12274, 1, 0x426c79), (12275, 1, 0xb9be2d), (12276, 1, 0xc458d0), (12277, 1, 0x538d85), (12278, 1, 0x9632a1), (12279, 1, 0xfd486c), (12280, 1, 0x3876b8), (12281, 1, 0x37445f), (12282, 1, 0x2a54d2), (12283, 1, 0x81f5bf), (12284, 1, 0xecd098), (12285, 1, 0x5b977b), (12286, 1, 0xfee4e6), (12287, 1, 0x45c833), (12288, 1, 0xe09c98), (12289, 1, 0x3e003000), (12290, 1, 0x1), (12291, 1, 0x3e001800)]),
    (0x7f50, 1, 0x0, 0x607cf33aaa982393, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x7f50, 2, 0x3e006800, 0x607cf33aaa982393, &[(37, 1, 0x1), (38, 1, 0xa), (334, 1, 0x3e006800), (12032, 1, 0x10031880), (12033, 1, 0xbf499e), (12034, 1, 0x12cc81), (12035, 1, 0x497c17), (12036, 1, 0x145946), (12037, 1, 0x637173), (12038, 1, 0x662724), (12039, 1, 0x8d97ed), (12040, 1, 0x88d3a6), (12041, 1, 0x47e177), (12042, 1, 0xfaad36), (12043, 1, 0x1165f1), (12044, 1, 0x3cdb9e), (12045, 1, 0x6bfdb5), (12046, 1, 0xce7318), (12047, 1, 0xd5e8ee), (12048, 1, 0x30a422), (12049, 1, 0xcf694c), (12050, 1, 0xe2ccaf), (12051, 1, 0xd96610), (12052, 1, 0x64a26f), (12053, 1, 0x730a92), (12054, 1, 0x364d3e), (12055, 1, 0x1d63a2), (12056, 1, 0xd88900), (12057, 1, 0x57037a), (12058, 1, 0xcac874), (12059, 1, 0xa1a117), (12060, 1, 0x8c4ec1), (12061, 1, 0x7bb837), (12062, 1, 0x9e53c7), (12063, 1, 0x65264d), (12064, 1, 0x802483), (12065, 1, 0xdfcd22), (12066, 1, 0xb24101), (12067, 1, 0x69350e), (12068, 1, 0xb47fb0), (12069, 1, 0x8327db), (12070, 1, 0x62719), (12071, 1, 0xad52d8), (12072, 1, 0x281441), (12073, 1, 0x67e9ac), (12074, 1, 0x9ad744), (12075, 1, 0x3142df), (12076, 1, 0xdcd5ed), (12077, 1, 0x8b7734), (12078, 1, 0x6e674d), (12079, 1, 0xf50751), (12080, 1, 0xd0f8a4), (12081, 1, 0xef7542), (12082, 1, 0x822a23), (12083, 1, 0xf9e7d9), (12084, 1, 0x4f13d), (12085, 1, 0x93c8ff), (12086, 1, 0xd6b4b1), (12087, 1, 0x3d6668), (12088, 1, 0x78726d), (12089, 1, 0x779351), (12090, 1, 0x6adaf3), (12091, 1, 0xc14631), (12092, 1, 0x2c71f9), (12093, 1, 0x9b3a7d), (12094, 1, 0x3eaf47), (12095, 1, 0x858df3), (12096, 1, 0x20212d), (12097, 1, 0xff610c), (12098, 1, 0x528702), (12099, 1, 0x897e7c), (12100, 1, 0x54f68c), (12101, 1, 0xa3edf0), (12102, 1, 0xa6f644), (12103, 1, 0xcd9d6b), (12104, 1, 0xc8a4ca), (12105, 1, 0x8701e9), (12106, 1, 0x3ad10e), (12107, 1, 0x51af36), (12108, 1, 0x7c20f9), (12109, 1, 0xab0123), (12110, 1, 0xe2b93), (12111, 1, 0x15b76d), (12112, 1, 0x709d00), (12113, 1, 0xf9221), (12114, 1, 0x2258cc), (12115, 1, 0x19f93e), (12116, 1, 0xa48f52), (12117, 1, 0xb396df), (12118, 1, 0x76ec4f), (12119, 1, 0x5df93a), (12120, 1, 0x18abdd), (12121, 1, 0x973334), (12122, 1, 0xabc62), (12123, 1, 0xe17b58), (12124, 1, 0xcce341), (12125, 1, 0xbbcc76), (12126, 1, 0xdeda4c), (12127, 1, 0xa58438), (12128, 1, 0xc06d44), (12129, 1, 0x1f0663), (12130, 1, 0xf29ced), (12131, 1, 0xa957aa), (12132, 1, 0xf4bc83), (12133, 1, 0xc3c33c), (12134, 1, 0x46968f), (12135, 1, 0xed786f), (12136, 1, 0x68856b), (12137, 1, 0xa72934), (12138, 1, 0xda9afc), (12139, 1, 0x71ac3f), (12140, 1, 0x1cbb68), (12141, 1, 0xcb9b09), (12142, 1, 0xaebed1), (12143, 1, 0x35f60c), (12144, 1, 0x10925d), (12145, 1, 0x2fbef1), (12146, 1, 0xc25513), (12147, 1, 0x399a87), (12148, 1, 0x447e55), (12149, 1, 0xd374b9), (12150, 1, 0x16f400), (12151, 1, 0x7d1ce2), (12152, 1, 0xb83379), (12153, 1, 0xb7e329), (12154, 1, 0xaa6d29), (12155, 1, 0x141d5), (12156, 1, 0x6ca642), (12157, 1, 0xdb6eac), (12158, 1, 0x7ed6be), (12159, 1, 0xc50be4), (12160, 1, 0x600af1), (12161, 1, 0x3fba2e), (12162, 1, 0x92822a), (12163, 1, 0xc9c0df), (12164, 1, 0x94d33c), (12165, 1, 0xe3a946), (12166, 1, 0xe605e1), (12167, 1, 0xde4ab), (12168, 1, 0x8b64b), (12169, 1, 0xc76196), (12170, 1, 0x7a3476), (12171, 1, 0x913942), (12172, 1, 0xbca5e4), (12173, 1, 0xeb4570), (12174, 1, 0x4e22f1), (12175, 1, 0x55c5f6), (12176, 1, 0xb0d6e3), (12177, 1, 0x4ffaba), (12178, 1, 0x622360), (12179, 1, 0x59cbfb), (12180, 1, 0xe4bcee), (12181, 1, 0xf36215), (12182, 1, 0xb6cbac), (12183, 1, 0x9dcf25), (12184, 1, 0x580c68), (12185, 1, 0xd7a33a), (12186, 1, 0x4aefaf), (12187, 1, 0x2196ef), (12188, 1, 0xcb9a3), (12189, 1, 0xfb20a6), (12190, 1, 0x1ea285), (12191, 1, 0xe522be), (12192, 1, 0xf75a), (12193, 1, 0x5f7e77), (12194, 1, 0x323821), (12195, 1, 0xe9b964), (12196, 1, 0x343a60), (12197, 1, 0x3a096), (12198, 1, 0x864521), (12199, 1, 0x2ddfe8), (12200, 1, 0xa83693), (12201, 1, 0xe7a917), (12202, 1, 0x1a9ee3), (12203, 1, 0xb15686), (12204, 1, 0x5ce014), (12205, 1, 0xb00df), (12206, 1, 0xee55d9), (12207, 1, 0x7524f3), (12208, 1, 0x506bbb), (12209, 1, 0x6f4685), (12210, 1, 0x2c11a), (12211, 1, 0x798ce3), (12212, 1, 0x844bc6), (12213, 1, 0x13617b), (12214, 1, 0x56733b), (12215, 1, 0xbd12ce), (12216, 1, 0xf834d2), (12217, 1, 0xf7736e), (12218, 1, 0xea405e), (12219, 1, 0x417bef), (12220, 1, 0xac1b0d), (12221, 1, 0x1be3eb), (12222, 1, 0xbe3d89), (12223, 1, 0x5ca8e), (12224, 1, 0xa033aa), (12225, 1, 0x7f5245), (12226, 1, 0xd2bd39), (12227, 1, 0x94381), (12228, 1, 0xd4f095), (12229, 1, 0x23a6b4), (12230, 1, 0x265538), (12231, 1, 0x4d6aee), (12232, 1, 0x48076a), (12233, 1, 0x702c0), (12234, 1, 0xbad7ac), (12235, 1, 0xd10354), (12236, 1, 0xfc6aa1), (12237, 1, 0x2bcadd), (12238, 1, 0x8e5972), (12239, 1, 0x9513ca), (12240, 1, 0xf04f0c), (12241, 1, 0x8fa258), (12242, 1, 0xa22eab), (12243, 1, 0x99dd86), (12244, 1, 0x242a84), (12245, 1, 0x336f73), (12246, 1, 0xf6ea94), (12247, 1, 0xdde5a2), (12248, 1, 0x98addf), (12249, 1, 0x1754cd), (12250, 1, 0x8a629c), (12251, 1, 0x61f01c), (12252, 1, 0x4cce26), (12253, 1, 0x3bb505), (12254, 1, 0x5ea9b1), (12255, 1, 0x25011e), (12256, 1, 0x40c006), (12257, 1, 0x9f36a0), (12258, 1, 0x7213dc), (12259, 1, 0x295c7d), (12260, 1, 0x74f785), (12261, 1, 0x43bc28), (12262, 1, 0xc6340e), (12263, 1, 0x6d8584), (12264, 1, 0xe827f8), (12265, 1, 0x276a97), (12266, 1, 0x5ae139), (12267, 1, 0xf140f3), (12268, 1, 0x9c4532), (12269, 1, 0x4ba4f4), (12270, 1, 0x2e2da4), (12271, 1, 0xb59243), (12272, 1, 0x9084fe), (12273, 1, 0xaf0e3d), (12274, 1, 0x426c79), (12275, 1, 0xb9be2d), (12276, 1, 0xc458d0), (12277, 1, 0x538d85), (12278, 1, 0x9632a1), (12279, 1, 0xfd486c), (12280, 1, 0x3876b8), (12281, 1, 0x37445f), (12282, 1, 0x2a54d2), (12283, 1, 0x81f5bf), (12284, 1, 0xecd098), (12285, 1, 0x5b977b), (12286, 1, 0xfee4e6), (12287, 1, 0x45c833), (12288, 1, 0xe09c98), (12289, 1, 0x3e003000), (12290, 1, 0x1)]),
    (0x7f50, 3, 0x3e006800, 0x45e4ecfb251e2088, &[(37, 1, 0x4), (38, 1, 0x28), (334, 1, 0x3e006800), (12032, 1, 0x10031880), (12033, 1, 0xbf499e), (12034, 1, 0x12cc81), (12035, 1, 0x497c17), (12036, 1, 0x145946), (12037, 1, 0x637173), (12038, 1, 0x662724), (12039, 1, 0x8d97ed), (12040, 1, 0x88d3a6), (12041, 1, 0x47e177), (12042, 1, 0xfaad36), (12043, 1, 0x1165f1), (12044, 1, 0x3cdb9e), (12045, 1, 0x6bfdb5), (12046, 1, 0xce7318), (12047, 1, 0xd5e8ee), (12048, 1, 0x30a422), (12049, 1, 0xcf694c), (12050, 1, 0xe2ccaf), (12051, 1, 0xd96610), (12052, 1, 0x64a26f), (12053, 1, 0x730a92), (12054, 1, 0x364d3e), (12055, 1, 0x1d63a2), (12056, 1, 0xd88900), (12057, 1, 0x57037a), (12058, 1, 0xcac874), (12059, 1, 0xa1a117), (12060, 1, 0x8c4ec1), (12061, 1, 0x7bb837), (12062, 1, 0x9e53c7), (12063, 1, 0x65264d), (12064, 1, 0x802483), (12065, 1, 0xdfcd22), (12066, 1, 0xb24101), (12067, 1, 0x69350e), (12068, 1, 0xb47fb0), (12069, 1, 0x8327db), (12070, 1, 0x62719), (12071, 1, 0xad52d8), (12072, 1, 0x281441), (12073, 1, 0x67e9ac), (12074, 1, 0x9ad744), (12075, 1, 0x3142df), (12076, 1, 0xdcd5ed), (12077, 1, 0x8b7734), (12078, 1, 0x6e674d), (12079, 1, 0xf50751), (12080, 1, 0xd0f8a4), (12081, 1, 0xef7542), (12082, 1, 0x822a23), (12083, 1, 0xf9e7d9), (12084, 1, 0x4f13d), (12085, 1, 0x93c8ff), (12086, 1, 0xd6b4b1), (12087, 1, 0x3d6668), (12088, 1, 0x78726d), (12089, 1, 0x779351), (12090, 1, 0x6adaf3), (12091, 1, 0xc14631), (12092, 1, 0x2c71f9), (12093, 1, 0x9b3a7d), (12094, 1, 0x3eaf47), (12095, 1, 0x858df3), (12096, 1, 0x20212d), (12097, 1, 0xff610c), (12098, 1, 0x528702), (12099, 1, 0x897e7c), (12100, 1, 0x54f68c), (12101, 1, 0xa3edf0), (12102, 1, 0xa6f644), (12103, 1, 0xcd9d6b), (12104, 1, 0xc8a4ca), (12105, 1, 0x8701e9), (12106, 1, 0x3ad10e), (12107, 1, 0x51af36), (12108, 1, 0x7c20f9), (12109, 1, 0xab0123), (12110, 1, 0xe2b93), (12111, 1, 0x15b76d), (12112, 1, 0x709d00), (12113, 1, 0xf9221), (12114, 1, 0x2258cc), (12115, 1, 0x19f93e), (12116, 1, 0xa48f52), (12117, 1, 0xb396df), (12118, 1, 0x76ec4f), (12119, 1, 0x5df93a), (12120, 1, 0x18abdd), (12121, 1, 0x973334), (12122, 1, 0xabc62), (12123, 1, 0xe17b58), (12124, 1, 0xcce341), (12125, 1, 0xbbcc76), (12126, 1, 0xdeda4c), (12127, 1, 0xa58438), (12128, 1, 0xc06d44), (12129, 1, 0x1f0663), (12130, 1, 0xf29ced), (12131, 1, 0xa957aa), (12132, 1, 0xf4bc83), (12133, 1, 0xc3c33c), (12134, 1, 0x46968f), (12135, 1, 0xed786f), (12136, 1, 0x68856b), (12137, 1, 0xa72934), (12138, 1, 0xda9afc), (12139, 1, 0x71ac3f), (12140, 1, 0x1cbb68), (12141, 1, 0xcb9b09), (12142, 1, 0xaebed1), (12143, 1, 0x35f60c), (12144, 1, 0x10925d), (12145, 1, 0x2fbef1), (12146, 1, 0xc25513), (12147, 1, 0x399a87), (12148, 1, 0x447e55), (12149, 1, 0xd374b9), (12150, 1, 0x16f400), (12151, 1, 0x7d1ce2), (12152, 1, 0xb83379), (12153, 1, 0xb7e329), (12154, 1, 0xaa6d29), (12155, 1, 0x141d5), (12156, 1, 0x6ca642), (12157, 1, 0xdb6eac), (12158, 1, 0x7ed6be), (12159, 1, 0xc50be4), (12160, 1, 0x600af1), (12161, 1, 0x3fba2e), (12162, 1, 0x92822a), (12163, 1, 0xc9c0df), (12164, 1, 0x94d33c), (12165, 1, 0xe3a946), (12166, 1, 0xe605e1), (12167, 1, 0xde4ab), (12168, 1, 0x8b64b), (12169, 1, 0xc76196), (12170, 1, 0x7a3476), (12171, 1, 0x913942), (12172, 1, 0xbca5e4), (12173, 1, 0xeb4570), (12174, 1, 0x4e22f1), (12175, 1, 0x55c5f6), (12176, 1, 0xb0d6e3), (12177, 1, 0x4ffaba), (12178, 1, 0x622360), (12179, 1, 0x59cbfb), (12180, 1, 0xe4bcee), (12181, 1, 0xf36215), (12182, 1, 0xb6cbac), (12183, 1, 0x9dcf25), (12184, 1, 0x580c68), (12185, 1, 0xd7a33a), (12186, 1, 0x4aefaf), (12187, 1, 0x2196ef), (12188, 1, 0xcb9a3), (12189, 1, 0xfb20a6), (12190, 1, 0x1ea285), (12191, 1, 0xe522be), (12192, 1, 0xf75a), (12193, 1, 0x5f7e77), (12194, 1, 0x323821), (12195, 1, 0xe9b964), (12196, 1, 0x343a60), (12197, 1, 0x3a096), (12198, 1, 0x864521), (12199, 1, 0x2ddfe8), (12200, 1, 0xa83693), (12201, 1, 0xe7a917), (12202, 1, 0x1a9ee3), (12203, 1, 0xb15686), (12204, 1, 0x5ce014), (12205, 1, 0xb00df), (12206, 1, 0xee55d9), (12207, 1, 0x7524f3), (12208, 1, 0x506bbb), (12209, 1, 0x6f4685), (12210, 1, 0x2c11a), (12211, 1, 0x798ce3), (12212, 1, 0x844bc6), (12213, 1, 0x13617b), (12214, 1, 0x56733b), (12215, 1, 0xbd12ce), (12216, 1, 0xf834d2), (12217, 1, 0xf7736e), (12218, 1, 0xea405e), (12219, 1, 0x417bef), (12220, 1, 0xac1b0d), (12221, 1, 0x1be3eb), (12222, 1, 0xbe3d89), (12223, 1, 0x5ca8e), (12224, 1, 0xa033aa), (12225, 1, 0x7f5245), (12226, 1, 0xd2bd39), (12227, 1, 0x94381), (12228, 1, 0xd4f095), (12229, 1, 0x23a6b4), (12230, 1, 0x265538), (12231, 1, 0x4d6aee), (12232, 1, 0x48076a), (12233, 1, 0x702c0), (12234, 1, 0xbad7ac), (12235, 1, 0xd10354), (12236, 1, 0xfc6aa1), (12237, 1, 0x2bcadd), (12238, 1, 0x8e5972), (12239, 1, 0x9513ca), (12240, 1, 0xf04f0c), (12241, 1, 0x8fa258), (12242, 1, 0xa22eab), (12243, 1, 0x99dd86), (12244, 1, 0x242a84), (12245, 1, 0x336f73), (12246, 1, 0xf6ea94), (12247, 1, 0xdde5a2), (12248, 1, 0x98addf), (12249, 1, 0x1754cd), (12250, 1, 0x8a629c), (12251, 1, 0x61f01c), (12252, 1, 0x4cce26), (12253, 1, 0x3bb505), (12254, 1, 0x5ea9b1), (12255, 1, 0x25011e), (12256, 1, 0x40c006), (12257, 1, 0x9f36a0), (12258, 1, 0x7213dc), (12259, 1, 0x295c7d), (12260, 1, 0x74f785), (12261, 1, 0x43bc28), (12262, 1, 0xc6340e), (12263, 1, 0x6d8584), (12264, 1, 0xe827f8), (12265, 1, 0x276a97), (12266, 1, 0x5ae139), (12267, 1, 0xf140f3), (12268, 1, 0x9c4532), (12269, 1, 0x4ba4f4), (12270, 1, 0x2e2da4), (12271, 1, 0xb59243), (12272, 1, 0x9084fe), (12273, 1, 0xaf0e3d), (12274, 1, 0x426c79), (12275, 1, 0xb9be2d), (12276, 1, 0xc458d0), (12277, 1, 0x538d85), (12278, 1, 0x9632a1), (12279, 1, 0xfd486c), (12280, 1, 0x3876b8), (12281, 1, 0x37445f), (12282, 1, 0x2a54d2), (12283, 1, 0x81f5bf), (12284, 1, 0xecd098), (12285, 1, 0x5b977b), (12286, 1, 0xfee4e6), (12287, 1, 0x45c833), (12288, 1, 0xe09c98), (12289, 1, 0x3e003000), (12290, 1, 0x1), (12291, 1, 0x3e001800)]),
    (0x7f50, 4, 0x0, 0x6663358bace71521, &[(37, 1, 0x4), (38, 1, 0x28)]),
    (0x7f50, 5, 0x3e006800, 0x873a1e6a49ddadfa, &[(37, 1, 0x3), (38, 1, 0x1e), (334, 1, 0x3e006800), (12032, 1, 0x10031880), (12033, 1, 0xbf499e), (12034, 1, 0x12cc81), (12035, 1, 0x497c17), (12036, 1, 0x145946), (12037, 1, 0x637173), (12038, 1, 0x662724), (12039, 1, 0x8d97ed), (12040, 1, 0x88d3a6), (12041, 1, 0x47e177), (12042, 1, 0xfaad36), (12043, 1, 0x1165f1), (12044, 1, 0x3cdb9e), (12045, 1, 0x6bfdb5), (12046, 1, 0xce7318), (12047, 1, 0xd5e8ee), (12048, 1, 0x30a422), (12049, 1, 0xcf694c), (12050, 1, 0xe2ccaf), (12051, 1, 0xd96610), (12052, 1, 0x64a26f), (12053, 1, 0x730a92), (12054, 1, 0x364d3e), (12055, 1, 0x1d63a2), (12056, 1, 0xd88900), (12057, 1, 0x57037a), (12058, 1, 0xcac874), (12059, 1, 0xa1a117), (12060, 1, 0x8c4ec1), (12061, 1, 0x7bb837), (12062, 1, 0x9e53c7), (12063, 1, 0x65264d), (12064, 1, 0x802483), (12065, 1, 0xdfcd22), (12066, 1, 0xb24101), (12067, 1, 0x69350e), (12068, 1, 0xb47fb0), (12069, 1, 0x8327db), (12070, 1, 0x62719), (12071, 1, 0xad52d8), (12072, 1, 0x281441), (12073, 1, 0x67e9ac), (12074, 1, 0x9ad744), (12075, 1, 0x3142df), (12076, 1, 0xdcd5ed), (12077, 1, 0x8b7734), (12078, 1, 0x6e674d), (12079, 1, 0xf50751), (12080, 1, 0xd0f8a4), (12081, 1, 0xef7542), (12082, 1, 0x822a23), (12083, 1, 0xf9e7d9), (12084, 1, 0x4f13d), (12085, 1, 0x93c8ff), (12086, 1, 0xd6b4b1), (12087, 1, 0x3d6668), (12088, 1, 0x78726d), (12089, 1, 0x779351), (12090, 1, 0x6adaf3), (12091, 1, 0xc14631), (12092, 1, 0x2c71f9), (12093, 1, 0x9b3a7d), (12094, 1, 0x3eaf47), (12095, 1, 0x858df3), (12096, 1, 0x20212d), (12097, 1, 0xff610c), (12098, 1, 0x528702), (12099, 1, 0x897e7c), (12100, 1, 0x54f68c), (12101, 1, 0xa3edf0), (12102, 1, 0xa6f644), (12103, 1, 0xcd9d6b), (12104, 1, 0xc8a4ca), (12105, 1, 0x8701e9), (12106, 1, 0x3ad10e), (12107, 1, 0x51af36), (12108, 1, 0x7c20f9), (12109, 1, 0xab0123), (12110, 1, 0xe2b93), (12111, 1, 0x15b76d), (12112, 1, 0x709d00), (12113, 1, 0xf9221), (12114, 1, 0x2258cc), (12115, 1, 0x19f93e), (12116, 1, 0xa48f52), (12117, 1, 0xb396df), (12118, 1, 0x76ec4f), (12119, 1, 0x5df93a), (12120, 1, 0x18abdd), (12121, 1, 0x973334), (12122, 1, 0xabc62), (12123, 1, 0xe17b58), (12124, 1, 0xcce341), (12125, 1, 0xbbcc76), (12126, 1, 0xdeda4c), (12127, 1, 0xa58438), (12128, 1, 0xc06d44), (12129, 1, 0x1f0663), (12130, 1, 0xf29ced), (12131, 1, 0xa957aa), (12132, 1, 0xf4bc83), (12133, 1, 0xc3c33c), (12134, 1, 0x46968f), (12135, 1, 0xed786f), (12136, 1, 0x68856b), (12137, 1, 0xa72934), (12138, 1, 0xda9afc), (12139, 1, 0x71ac3f), (12140, 1, 0x1cbb68), (12141, 1, 0xcb9b09), (12142, 1, 0xaebed1), (12143, 1, 0x35f60c), (12144, 1, 0x10925d), (12145, 1, 0x2fbef1), (12146, 1, 0xc25513), (12147, 1, 0x399a87), (12148, 1, 0x447e55), (12149, 1, 0xd374b9), (12150, 1, 0x16f400), (12151, 1, 0x7d1ce2), (12152, 1, 0xb83379), (12153, 1, 0xb7e329), (12154, 1, 0xaa6d29), (12155, 1, 0x141d5), (12156, 1, 0x6ca642), (12157, 1, 0xdb6eac), (12158, 1, 0x7ed6be), (12159, 1, 0xc50be4), (12160, 1, 0x600af1), (12161, 1, 0x3fba2e), (12162, 1, 0x92822a), (12163, 1, 0xc9c0df), (12164, 1, 0x94d33c), (12165, 1, 0xe3a946), (12166, 1, 0xe605e1), (12167, 1, 0xde4ab), (12168, 1, 0x8b64b), (12169, 1, 0xc76196), (12170, 1, 0x7a3476), (12171, 1, 0x913942), (12172, 1, 0xbca5e4), (12173, 1, 0xeb4570), (12174, 1, 0x4e22f1), (12175, 1, 0x55c5f6), (12176, 1, 0xb0d6e3), (12177, 1, 0x4ffaba), (12178, 1, 0x622360), (12179, 1, 0x59cbfb), (12180, 1, 0xe4bcee), (12181, 1, 0xf36215), (12182, 1, 0xb6cbac), (12183, 1, 0x9dcf25), (12184, 1, 0x580c68), (12185, 1, 0xd7a33a), (12186, 1, 0x4aefaf), (12187, 1, 0x2196ef), (12188, 1, 0xcb9a3), (12189, 1, 0xfb20a6), (12190, 1, 0x1ea285), (12191, 1, 0xe522be), (12192, 1, 0xf75a), (12193, 1, 0x5f7e77), (12194, 1, 0x323821), (12195, 1, 0xe9b964), (12196, 1, 0x343a60), (12197, 1, 0x3a096), (12198, 1, 0x864521), (12199, 1, 0x2ddfe8), (12200, 1, 0xa83693), (12201, 1, 0xe7a917), (12202, 1, 0x1a9ee3), (12203, 1, 0xb15686), (12204, 1, 0x5ce014), (12205, 1, 0xb00df), (12206, 1, 0xee55d9), (12207, 1, 0x7524f3), (12208, 1, 0x506bbb), (12209, 1, 0x6f4685), (12210, 1, 0x2c11a), (12211, 1, 0x798ce3), (12212, 1, 0x844bc6), (12213, 1, 0x13617b), (12214, 1, 0x56733b), (12215, 1, 0xbd12ce), (12216, 1, 0xf834d2), (12217, 1, 0xf7736e), (12218, 1, 0xea405e), (12219, 1, 0x417bef), (12220, 1, 0xac1b0d), (12221, 1, 0x1be3eb), (12222, 1, 0xbe3d89), (12223, 1, 0x5ca8e), (12224, 1, 0xa033aa), (12225, 1, 0x7f5245), (12226, 1, 0xd2bd39), (12227, 1, 0x94381), (12228, 1, 0xd4f095), (12229, 1, 0x23a6b4), (12230, 1, 0x265538), (12231, 1, 0x4d6aee), (12232, 1, 0x48076a), (12233, 1, 0x702c0), (12234, 1, 0xbad7ac), (12235, 1, 0xd10354), (12236, 1, 0xfc6aa1), (12237, 1, 0x2bcadd), (12238, 1, 0x8e5972), (12239, 1, 0x9513ca), (12240, 1, 0xf04f0c), (12241, 1, 0x8fa258), (12242, 1, 0xa22eab), (12243, 1, 0x99dd86), (12244, 1, 0x242a84), (12245, 1, 0x336f73), (12246, 1, 0xf6ea94), (12247, 1, 0xdde5a2), (12248, 1, 0x98addf), (12249, 1, 0x1754cd), (12250, 1, 0x8a629c), (12251, 1, 0x61f01c), (12252, 1, 0x4cce26), (12253, 1, 0x3bb505), (12254, 1, 0x5ea9b1), (12255, 1, 0x25011e), (12256, 1, 0x40c006), (12257, 1, 0x9f36a0), (12258, 1, 0x7213dc), (12259, 1, 0x295c7d), (12260, 1, 0x74f785), (12261, 1, 0x43bc28), (12262, 1, 0xc6340e), (12263, 1, 0x6d8584), (12264, 1, 0xe827f8), (12265, 1, 0x276a97), (12266, 1, 0x5ae139), (12267, 1, 0xf140f3), (12268, 1, 0x9c4532), (12269, 1, 0x4ba4f4), (12270, 1, 0x2e2da4), (12271, 1, 0xb59243), (12272, 1, 0x9084fe), (12273, 1, 0xaf0e3d), (12274, 1, 0x426c79), (12275, 1, 0xb9be2d), (12276, 1, 0xc458d0), (12277, 1, 0x538d85), (12278, 1, 0x9632a1), (12279, 1, 0xfd486c), (12280, 1, 0x3876b8), (12281, 1, 0x37445f), (12282, 1, 0x2a54d2), (12283, 1, 0x81f5bf), (12284, 1, 0xecd098), (12285, 1, 0x5b977b), (12286, 1, 0xfee4e6), (12287, 1, 0x45c833), (12288, 1, 0xe09c98), (12289, 1, 0x3e003000), (12290, 1, 0x1), (12291, 1, 0x3e001800)]),
];
