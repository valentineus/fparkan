//! Ngi32.dll font object against the original on the `ngiconstruct` ABI
//! (tools/oracle/ngi_construct.inl): the renderer's CreateFont 0x7dd0, the
//! constructor 0x10c10, the colours slot +0x08 0x10cc0 and Release 0x10d80.
//! This is a child module of
//! `ngi_construct_oracle` and shares its packet builder [`V`], its logging
//! fake [`Fake`] and the packet layout.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The font, its texture, the driver record, the NGI palette object, the
//! texel table of .data 0x3a198, the source data and the memory a surface
//! Lock hands out are heap blocks in the arena. The source is raw data
//! (flag 0x400000, as World3D 0x134d0 and services 0x7c50 / 0x92a0 pass the
//! loaded library entry): the five header words, the 0x400-dword glyph
//! table that 0xfb30 copies to the font +0x38, then the Texm header and the
//! pixels. The glyph table holds runs of 16 equal dwords, so a shifted copy
//! shows at every run boundary and the captured rows stay short.
//!
//! The texture constructor 0xf3d0 and Release 0x10120 run in the original
//! and in the port (`texture_object::construct_f3d0`, `release_heap`). A
//! texture object of the harness (kind 6) has a logging slot +4; the port
//! stops at the call 0x10d96 there (`Known::Stops`).
//!
//! The vectors take every conditional jump of the three functions both
//! ways in the original (checked by single-stepping the original over all
//! vectors): 0x7ddf, 0x10c79, 0x10cb0, 0x10d85 and 0x10d92. The 0x10cc0
//! vectors take its two NULL tests (0x10cca, 0x10d19) both ways, with both
//! arrays in the arena; two more fault on an unmapped `this` at the first
//! store of each branch (0x10cd4, 0x10d1d).
//!
//! As in `ngi_construct_oracle`, `FONT_CAPTURED` holds the original's EAX,
//! log hash and the packet words it changed; the normal test runs the port
//! on every vector and compares, the ignored tests re-run the original. The
//! arena words of a block the port frees are not compared: the port's
//! [`Heap`] drops the block, the original's memory keeps it.

use super::*;
use crate::ngi32::font_object::{
    construct_10c10, create_font_7dd0, release_10d80, set_colors_10cc0,
};
use crate::ngi32::palette::{PALETTE_BYTES, PALETTE_VTABLE};
use crate::ngi32::resource::ResourceLists;
use crate::ngi32::texture_object::{EMMS_HELPER, FONT_BYTES, LOCKABLE_VTABLE, TEXTURE_VTABLE};

const FONT_FUNCTIONS: [u32; 4] = [0x7dd0, 0x10c10, 0x10cc0, 0x10d80];

const LOCK: u32 = key(SURFACE, 0x64);
const ATTACHED: u32 = key(SURFACE, 0x30);
const NO_MORE: u32 = 0x8876_00ff;

const G_TABLE: usize = d(0x3a198);
const G_FINISH: usize = d(0x3a19c);
const G_TEXTURES: usize = d(0x3a48c);
const G_PALETTES: usize = d(0x3a490);
const G_BUFFERS: usize = d(0x3a494);

// Arena layout of the vectors.
const FONT: u32 = ARENA;
const TEX: u32 = ARENA + 0x1100;
const DRV: u32 = ARENA + 0x1200;
const DRV_BYTES: u32 = 0x4a0;
const NPAL: u32 = ARENA + 0x1700;
const RECORDS: u32 = ARENA + 0x1b80;
const OLD_RECORDS: u32 = ARENA + 0x1bc0;
const TABLE: u32 = ARENA + 0x1c00;
const TABLE_BYTES: u32 = 0x800;
const DATA: u32 = ARENA + 0x2400;
const DATA_BYTES: u32 = 0x1200;
const SURF: u32 = ARENA + 0x3800;
const SURF_BYTES: u32 = 0x400;
const POINTS: u32 = ARENA + 0x4000;
const SPANS: u32 = ARENA + 0x4040;
const T2: u32 = ARENA + 0x4100;
/// The two six-dword arrays of 0x10cc0.
const FIRST: u32 = ARENA + 0x4200;
const SECOND: u32 = ARENA + 0x4240;
const RENDER: u32 = 0x5eed_0001;

/// Live driver caps +0x474.
const CAPS: u32 = 0x1ec4d;
/// Live availability of the format rows (+0x18 of each row).
const AVAILABLE: [u32; 9] = [0, 1, 1, 1, 1, 0, 1, 1, 0];
/// The font's words before 0x10c10 writes them.
const SENTINEL: u32 = 0x5eed_f017;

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

/// The port on one vector: the packet as the harness would return it, and
/// the heap blocks the port freed.
fn run_font(v: &V) -> (Vec<u32>, Vec<(u32, u32)>) {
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
    let data = data_of(&w);
    let mut heap = Heap::default();
    for &(address, bytes) in &v.blocks {
        let at = arena_index(address);
        heap.blocks
            .insert(address, w[at..at + bytes.div_ceil(4) as usize].to_vec());
    }
    // The harness texture object: its vtable is not a texture's.
    heap.blocks.insert(obj(TEXTURE, 0), vec![0; 4]);
    let mut fake = Fake::new(&w);
    let mut x87 = X87Stack {
        status: w[STATUS] as u16,
        tags: w[TAGS] as u16,
        st: std::array::from_fn(|k| {
            let bytes = to_bytes(&w[ST..ST + 20]);
            bytes[10 * k..10 * k + 10].try_into().unwrap()
        }),
    };
    let ecx = w[ECX];
    let a: [u32; 8] = w[ARGS..ARGS + 8].try_into().unwrap();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let (lists, globals, heap, fake, x87) =
            (&mut lists, &mut globals, &mut heap, &mut fake, &mut x87);
        match rva {
            0x7dd0 => create_font_7dd0(
                lists, globals, &data, heap, fake, x87, a[0], a[1], a[2], a[3],
            ),
            0x10c10 => construct_10c10(
                lists, globals, &data, heap, fake, x87, ecx, a[0], a[1], a[2], a[3],
            ),
            0x10cc0 => {
                // The caller's arrays, read whole before the call (the
                // vectors keep them mapped).
                let array = |heap: &Heap, at: u32, rva: u32| {
                    (at != 0).then(|| std::array::from_fn(|k| heap.word(at + 4 * k as u32, rva)))
                };
                let first: Option<[u32; 6]> = array(heap, a[1], 0x10ccc);
                let second: Option<[u32; 6]> = array(heap, a[2], 0x10d1b);
                set_colors_10cc0(heap, a[0], first.as_ref(), second.as_ref())
            }
            0x10d80 => release_10d80(lists, heap, fake, ecx),
            _ => panic!("no font function at RVA {rva:#x}"),
        }
    }));
    store_data(&mut w, &data);
    w[G_TEXTURES] = lists.textures;
    w[G_PALETTES] = lists.palettes;
    w[G_BUFFERS] = lists.vertex_buffers;
    w[G_HRESULT] = globals.hresult;
    w[G_DRIVER] = globals.driver_ptr;
    w[G_DRAW] = globals.draw;
    w[G_DEVICE] = globals.device;
    w[G_WINDOW] = globals.window;
    for (&start, words) in heap.blocks.range(ARENA..ARENA + ARENA_BYTES) {
        let at = arena_index(start);
        w[at..at + words.len()].copy_from_slice(words);
    }
    match result {
        Ok(eax) => {
            w[EAX] = eax;
            w[STATUS] = u32::from(x87.status);
            w[TAGS] = u32::from(x87.tags);
            let bytes: Vec<u8> = x87.st.concat();
            w[ST..ST + 20].copy_from_slice(&read_words(&bytes));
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

/// The words below the log that differ: (word, port, original).
fn font_differences(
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
    port[..LOG]
        .iter()
        .zip(&original[..LOG])
        .enumerate()
        .filter(|&(at, (p, o))| p != o && (!partial || ending_word(at)) && !freed_word(at))
        .map(|(at, (&p, &o))| (at, p, o))
        .collect()
}

/// Vectors in which the port does not do what the original does: (rva,
/// index, how). 0x10d80 with a harness texture object calls a slot +4 that
/// is not 0x10120.
const FONT_KNOWN: &[(u32, usize, Known)] = &[(0x10d80, 7, Known::Stops(0x10d96))];

fn font_check(
    rva: u32,
    index: usize,
    port: &(Vec<u32>, Vec<(u32, u32)>),
    original: &[u32],
    hash: u64,
) {
    let mut diff = font_differences(port, original);
    if log_hash(&port.0) != hash {
        diff.push((LOG, 0, 0));
    }
    match FONT_KNOWN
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

/// The common state: IDirectDraw7, the driver record, the texel table
/// (zero), the live format availability and the EMMS helper.
fn base(rva: u32) -> V {
    let mut v = V::new(rva)
        .set(G_DRAW, obj(DRAW, 0))
        .set(G_DRIVER, DRV)
        .set(G_TABLE, TABLE)
        .set(G_FINISH, EMMS_HELPER)
        .mem(DRV, &Lcg(DRV).words(DRV_BYTES as usize / 4))
        .mem(DRV + 0x418, &[0x1000])
        .mem(DRV + 0x474, &[CAPS])
        .mem(DRV + 0x494, &[1, 1, 0x4000])
        .block(DRV, DRV_BYTES)
        .block(TABLE, TABLE_BYTES);
    for (row, &available) in AVAILABLE.iter().enumerate() {
        v = v.set(FORMATS + 17 * row + 6, available);
    }
    v
}

/// The NGI palette object at NPAL with `refs`, entries in runs of 16.
fn npal(v: V, refs: u32) -> V {
    let mut words = vec![PALETTE_VTABLE];
    words.extend((0..0x100_u32).map(|i| 0x0010_2030_u32.wrapping_mul(1 + (i >> 4))));
    words.extend([RENDER, refs, 0]);
    v.mem(NPAL, &words)
        .block(NPAL, PALETTE_BYTES)
        .set(G_PALETTES, NPAL)
}

/// Font source data at DATA: five header words, the glyph table, the Texm
/// header of a `side` x `side` single-level texture in `format`, pixels.
fn source(v: V, side: u32, format: u32) -> V {
    let mut words = Lcg(DATA ^ format).words(DATA_BYTES as usize / 4);
    words[..5].copy_from_slice(&[0x746e_6654, 0x10, 0xc, 0x20, 0x8]);
    for k in 0..0x400_usize {
        words[5 + k] = 0x4700_0000 | ((k as u32 >> 4) * 0x0001_0101);
    }
    let texm = 0x1014 / 4;
    words[texm..texm + 8].copy_from_slice(&[
        0x6d78_6554,
        side,
        side,
        1,
        0xdead_0048,
        0,
        0xdead_0050,
        format,
    ]);
    v.mem(DATA, &words).block(DATA, DATA_BYTES)
}

/// Lock answers {SURF, pitch, rows} for the one level; the chain ends
/// after it (live: 0x887600ff, no surface).
fn chain(v: V, side: u32) -> V {
    v.on(LOCK, 0, 0, &[SURF, side * 4, side])
        .on(ATTACHED, 0, NO_MORE, &[0])
        .mem(SURF, &Lcg(SURF).words(SURF_BYTES as usize / 4))
        .block(SURF, SURF_BYTES)
}

/// A texture at `at`: sentinel words, then `fields` (byte offset, dword).
fn tex(v: V, at: u32, bytes: u32, fields: &[(u32, u32)]) -> V {
    let mut v = v.mem(at, &Lcg(at ^ 0x7e47).words(bytes as usize / 4));
    for &(offset, value) in fields {
        v = v.mem(at + offset, &[value]);
    }
    v.block(at, bytes)
}

/// The raw flags of a source entry of `size` bytes.
const fn raw(size: u32) -> u32 {
    0x40_0000 | size
}

/// The size of the source entry: header, glyphs, Texm header, pixels.
const fn entry(side: u32, bpp: u32) -> u32 {
    0x1034 + side * side * bpp
}

fn create_vectors() -> Vec<V> {
    // CreateFont(renderer, src, flags, palette): the font at FONT, the
    // texture at TEX, the records at RECORDS.
    let one = |src: u32, flags: u32, palette: u32| {
        base(0x7dd0)
            .args(&[RENDER, src, flags, palette])
            .on(NEW, 0, FONT, &[])
            .on(NEW, 1, TEX, &[])
            .on(NEW, 2, RECORDS, &[])
    };
    let font = |side: u32, format: u32, size: u32, palette: u32| {
        chain(source(one(DATA, raw(size), palette), side, format), side)
    };
    vec![
        // operator new fails.
        font(8, 0x115c, entry(8, 2), 0).on(NEW, 0, 0, &[]),
        // The services fonts: a 4444 entry without a palette, with its
        // size (no Page search) and with size 0 (Page searched, none).
        font(8, 0x115c, entry(8, 2), 0),
        font(8, 0x115c, 0, 0),
        // The World3D system font with a palette: 0xfb30 drops it for a
        // 16-bit source, keeps and AddRefs it for an indexed one.
        npal(font(8, 0x235, entry(8, 2), NPAL), 1),
        npal(font(8, 1, entry(8, 1), NPAL), 1),
        // The texture's operator new fails: the font has no texture.
        font(8, 0x115c, entry(8, 2), 0).on(NEW, 1, 0, &[]),
        // No IDirectDraw7: 0xfb30 returns at once, no glyph header.
        one(DATA, raw(entry(8, 2)), 0).set(G_DRAW, 0),
        // No source: no glyph header.
        one(0, 0, 0),
        // The texture pushed in front of another.
        tex(
            font(8, 0x115c, entry(8, 2), 0),
            T2,
            0x60,
            &[(0, TEXTURE_VTABLE), (0x1c, 0)],
        )
        .set(G_TEXTURES, T2),
    ]
}

fn constructor_vectors() -> Vec<V> {
    // 0x10c10(src, flags, palette, renderer) on the font at FONT.
    let one = |src: u32, flags: u32, palette: u32, renderer: u32| {
        base(0x10c10)
            .ecx(FONT)
            .mem(FONT, &vec![SENTINEL; FONT_BYTES as usize / 4])
            .block(FONT, FONT_BYTES)
            .args(&[src, flags, palette, renderer])
            .on(NEW, 0, TEX, &[])
            .on(NEW, 1, RECORDS, &[])
    };
    let font = |side: u32, format: u32, size: u32, palette: u32| {
        chain(
            source(one(DATA, raw(size), palette, RENDER), side, format),
            side,
        )
    };
    vec![
        // The texture's operator new fails.
        font(8, 0x115c, entry(8, 2), 0).on(NEW, 0, 0, &[]),
        // A 4444 font; an indexed one through the palette.
        font(8, 0x115c, entry(8, 2), 0),
        npal(font(8, 1, entry(8, 1), NPAL), 1),
        // No source; no renderer.
        one(0, 0, 0, RENDER),
        one(0, 0, 0, 0),
    ]
}

/// A live texture at `at` in the list (next `next`), with a surface, the
/// records at OLD_RECORDS and `palette`.
fn live(v: V, at: u32, next: u32, refs: u32, palette: u32, lockable: bool) -> V {
    let (bytes, vtable) = if lockable {
        (0x88, LOCKABLE_VTABLE)
    } else {
        (0x60, TEXTURE_VTABLE)
    };
    let mut fields = vec![
        (0x0, vtable),
        (0x4, refs),
        (0x8, palette),
        (0x1c, next),
        (0x20, FONT),
        (0x24, OLD_RECORDS),
        (0x34, obj(SURFACE, 0)),
    ];
    if lockable {
        fields.extend([(0x60, POINTS), (0x64, SPANS)]);
    }
    tex(v, at, bytes, &fields)
        .mem(OLD_RECORDS, &[1, 2, 3])
        .block(OLD_RECORDS, 0x40)
        .mem(POINTS, &[4, 5])
        .block(POINTS, 0x40)
        .mem(SPANS, &[6, 7])
        .block(SPANS, 0x40)
}

fn release_vectors() -> Vec<V> {
    // Release of the font at FONT whose +4 is `texture`; a vtable word
    // other than the one 0x10d80 writes. The stores show only where the
    // font is not freed (vector 8 faults before the delete); a freed block
    // is not compared.
    let one = |texture: u32| {
        let mut words = Lcg(FONT).words(FONT_BYTES as usize / 4);
        words[0] = 0x5eed_0bad;
        words[1] = texture;
        base(0x10d80)
            .ecx(FONT)
            .mem(FONT, &words)
            .block(FONT, FONT_BYTES)
    };
    vec![
        // NULL font.
        base(0x10d80),
        // No texture.
        one(0),
        // The texture's last reference: it is destroyed (head of the list,
        // and second in it).
        live(one(TEX), TEX, 0, 1, 0, false).set(G_TEXTURES, TEX),
        live(
            tex(one(TEX), T2, 0x60, &[(0, TEXTURE_VTABLE), (0x1c, TEX)]),
            TEX,
            0,
            1,
            0,
            false,
        )
        .set(G_TEXTURES, T2),
        // Two references: only one dropped, the font deleted all the same.
        live(one(TEX), TEX, 0, 2, 0, false).set(G_TEXTURES, TEX),
        // A lockable texture; a texture holding the palette.
        live(one(TEX), TEX, 0, 1, 0, true).set(G_TEXTURES, TEX),
        npal(live(one(TEX), TEX, 0, 1, NPAL, false), 2).set(G_TEXTURES, TEX),
        // A harness texture object: its slot +4 is logged (known stop).
        one(obj(TEXTURE, 0)),
        // The texture not in the list: 0xf510 faults walking from NULL.
        live(one(TEX), TEX, 0, 1, 0, false),
    ]
}

fn colour_vectors() -> Vec<V> {
    // 0x10cc0(this, first, second) on the font at FONT: sentinel words,
    // arrays whose alpha bytes vary (0x00, 0xff, others).
    let one = |this: u32, first: u32, second: u32| {
        base(0x10cc0)
            .args(&[this, first, second])
            .mem(FONT, &vec![SENTINEL; FONT_BYTES as usize / 4])
            .block(FONT, FONT_BYTES)
            .mem(
                FIRST,
                &[
                    0x000f_ff0f,
                    0xff80_8080,
                    0x1234_5678,
                    0x7f00_0001,
                    0x80ff_fffe,
                    0,
                ],
            )
            .block(FIRST, 0x18)
            .mem(SECOND, &Lcg(SECOND).words(6))
            .block(SECOND, 0x18)
    };
    vec![
        // Both arrays (World3D 0x134d0 @0x1366e passes both).
        one(FONT, FIRST, SECOND),
        // Only the colours; only the six words; neither.
        one(FONT, FIRST, 0),
        one(FONT, 0, SECOND),
        one(FONT, 0, 0),
        // `this` unmapped: the first store of each branch faults.
        one(0, FIRST, SECOND),
        one(0, 0, SECOND),
    ]
}

fn font_vectors(rva: u32) -> Vec<V> {
    match rva {
        0x7dd0 => create_vectors(),
        0x10c10 => constructor_vectors(),
        0x10cc0 => colour_vectors(),
        0x10d80 => release_vectors(),
        _ => Vec::new(),
    }
}

#[test]
fn font_port_matches_captured_vectors() {
    let mut seen = 0;
    for &rva in &FONT_FUNCTIONS {
        let inputs = font_vectors(rva);
        let captured: Vec<_> = FONT_CAPTURED.iter().filter(|c| c.0 == rva).collect();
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
            font_check(rva, index, &run_font(&inputs[index]), &expected, hash);
            seen += 1;
        }
    }
    assert_eq!(seen, FONT_CAPTURED.len());
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn font_captured_matches_original() {
    let print = std::env::var_os("FPARKAN_PRINT_CAPTURED").is_some();
    for &rva in &FONT_FUNCTIONS {
        let inputs = font_vectors(rva);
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
            let captured = FONT_CAPTURED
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

/// Port against the original directly, without `FONT_CAPTURED`; prints
/// every difference (`FPARKAN_RVA=7dd0` limits it to one function).
#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn font_port_against_original() {
    let only = std::env::var("FPARKAN_RVA")
        .ok()
        .map(|s| u32::from_str_radix(&s, 16).unwrap());
    let mut failed = Vec::new();
    for &rva in FONT_FUNCTIONS
        .iter()
        .filter(|&&rva| only.is_none_or(|o| o == rva))
    {
        let inputs = font_vectors(rva);
        let ports: Vec<_> = inputs.iter().map(run_font).collect();
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_results("Ngi32.dll", rva, MEMORY, "ngiconstruct", &packets);
        for (index, (eax, output)) in results.iter().enumerate() {
            let mut original = read_words(output);
            original[EAX] = *eax;
            let diff = font_differences(&ports[index], &original);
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
        .filter(|&&(rva, index)| !FONT_KNOWN.iter().any(|k| k.0 == rva && k.1 == index))
        .collect();
    assert!(
        unknown.is_empty(),
        "port differs from the original: {unknown:x?}"
    );
}

// EAX, log hash and the words each vector changes, captured from the
// original DLL through `ngiconstruct`.
#[rustfmt::skip]
const FONT_CAPTURED: &[Captured] = &[
    (0x7dd0, 0, 0x0, 0x97465b91dd03075f, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x7dd0, 1, 0x3e000000, 0x999b665c97d481ab, &[(37, 1, 0x8), (38, 1, 0xd2), (323, 1, 0x887600ff), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5390, 16, 0x47000000), (5406, 16, 0x47010101), (5422, 16, 0x47020202), (5438, 16, 0x47030303), (5454, 16, 0x47040404), (5470, 16, 0x47050505), (5486, 16, 0x47060606), (5502, 16, 0x47070707), (5518, 16, 0x47080808), (5534, 16, 0x47090909), (5550, 16, 0x470a0a0a), (5566, 16, 0x470b0b0b), (5582, 16, 0x470c0c0c), (5598, 16, 0x470d0d0d), (5614, 16, 0x470e0e0e), (5630, 16, 0x470f0f0f), (5646, 16, 0x47101010), (5662, 16, 0x47111111), (5678, 16, 0x47121212), (5694, 16, 0x47131313), (5710, 16, 0x47141414), (5726, 16, 0x47151515), (5742, 16, 0x47161616), (5758, 16, 0x47171717), (5774, 16, 0x47181818), (5790, 16, 0x47191919), (5806, 16, 0x471a1a1a), (5822, 16, 0x471b1b1b), (5838, 16, 0x471c1c1c), (5854, 16, 0x471d1d1d), (5870, 16, 0x471e1e1e), (5886, 16, 0x471f1f1f), (5902, 16, 0x47202020), (5918, 16, 0x47212121), (5934, 16, 0x47222222), (5950, 16, 0x47232323), (5966, 16, 0x47242424), (5982, 16, 0x47252525), (5998, 16, 0x47262626), (6014, 16, 0x47272727), (6030, 16, 0x47282828), (6046, 16, 0x47292929), (6062, 16, 0x472a2a2a), (6078, 16, 0x472b2b2b), (6094, 16, 0x472c2c2c), (6110, 16, 0x472d2d2d), (6126, 16, 0x472e2e2e), (6142, 16, 0x472f2f2f), (6158, 16, 0x47303030), (6174, 16, 0x47313131), (6190, 16, 0x47323232), (6206, 16, 0x47333333), (6222, 16, 0x47343434), (6238, 16, 0x47353535), (6254, 16, 0x47363636), (6270, 16, 0x47373737), (6286, 16, 0x47383838), (6302, 16, 0x47393939), (6318, 16, 0x473a3a3a), (6334, 16, 0x473b3b3b), (6350, 16, 0x473c3c3c), (6366, 16, 0x473d3d3d), (6382, 16, 0x473e3e3e), (6398, 16, 0x473f3f3f), (6414, 1, 0x10), (6415, 1, 0xc), (6416, 1, 0x8), (6417, 1, 0x5eed0001), (6418, 1, 0x20), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6467, 1, 0x1), (6468, 1, 0x3e002400), (6469, 1, 0x4010b4), (6472, 1, 0x3e000000), (6473, 1, 0x3e001b80), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6478, 1, 0x6d786554), (6479, 2, 0x8), (6481, 1, 0x1), (6482, 1, 0x3e003434), (6484, 1, 0xdead0050), (6485, 1, 0x115c), (6486, 1, 0x4), (6487, 1, 0xbaad0001), (7138, 2, 0x8), (7141, 1, 0x3f800000), (7143, 1, 0x3f800000), (8960, 1, 0xf7581ea), (8961, 1, 0x8703c841), (8962, 1, 0x27c304ac), (8963, 1, 0x69feb81b), (8968, 1, 0x165c0ebe), (8969, 1, 0x7d896705), (8970, 1, 0x6af22ca0), (8971, 1, 0x8422f77f), (8976, 1, 0xc391ed2), (8977, 1, 0xa01f3009), (8978, 1, 0x7c08f9d4), (8979, 1, 0x82221b23), (8984, 1, 0x15654626), (8985, 1, 0x863ca74d), (8986, 1, 0x8eb12048), (8987, 1, 0x35524707), (8992, 1, 0xa99858ba), (8993, 1, 0x36af90d1), (8994, 1, 0x1b7593fc), (8995, 1, 0xedf9df2b), (9000, 1, 0xac3d6a8e), (9001, 1, 0xdbdff095), (9002, 1, 0x1f3688f0), (9003, 1, 0xec33878f), (9008, 1, 0x6cfa2), (9009, 1, 0x3a540a99), (9010, 1, 0xb7dd7324), (9011, 1, 0xd122433), (9016, 1, 0xa9c21bf6), (9017, 1, 0xed7462dd), (9018, 1, 0x52510698), (9019, 1, 0x5804d917)]),
    (0x7dd0, 2, 0x3e000000, 0x999b665c97d481ab, &[(37, 1, 0x8), (38, 1, 0xd2), (323, 1, 0x887600ff), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5390, 16, 0x47000000), (5406, 16, 0x47010101), (5422, 16, 0x47020202), (5438, 16, 0x47030303), (5454, 16, 0x47040404), (5470, 16, 0x47050505), (5486, 16, 0x47060606), (5502, 16, 0x47070707), (5518, 16, 0x47080808), (5534, 16, 0x47090909), (5550, 16, 0x470a0a0a), (5566, 16, 0x470b0b0b), (5582, 16, 0x470c0c0c), (5598, 16, 0x470d0d0d), (5614, 16, 0x470e0e0e), (5630, 16, 0x470f0f0f), (5646, 16, 0x47101010), (5662, 16, 0x47111111), (5678, 16, 0x47121212), (5694, 16, 0x47131313), (5710, 16, 0x47141414), (5726, 16, 0x47151515), (5742, 16, 0x47161616), (5758, 16, 0x47171717), (5774, 16, 0x47181818), (5790, 16, 0x47191919), (5806, 16, 0x471a1a1a), (5822, 16, 0x471b1b1b), (5838, 16, 0x471c1c1c), (5854, 16, 0x471d1d1d), (5870, 16, 0x471e1e1e), (5886, 16, 0x471f1f1f), (5902, 16, 0x47202020), (5918, 16, 0x47212121), (5934, 16, 0x47222222), (5950, 16, 0x47232323), (5966, 16, 0x47242424), (5982, 16, 0x47252525), (5998, 16, 0x47262626), (6014, 16, 0x47272727), (6030, 16, 0x47282828), (6046, 16, 0x47292929), (6062, 16, 0x472a2a2a), (6078, 16, 0x472b2b2b), (6094, 16, 0x472c2c2c), (6110, 16, 0x472d2d2d), (6126, 16, 0x472e2e2e), (6142, 16, 0x472f2f2f), (6158, 16, 0x47303030), (6174, 16, 0x47313131), (6190, 16, 0x47323232), (6206, 16, 0x47333333), (6222, 16, 0x47343434), (6238, 16, 0x47353535), (6254, 16, 0x47363636), (6270, 16, 0x47373737), (6286, 16, 0x47383838), (6302, 16, 0x47393939), (6318, 16, 0x473a3a3a), (6334, 16, 0x473b3b3b), (6350, 16, 0x473c3c3c), (6366, 16, 0x473d3d3d), (6382, 16, 0x473e3e3e), (6398, 16, 0x473f3f3f), (6414, 1, 0x10), (6415, 1, 0xc), (6416, 1, 0x8), (6417, 1, 0x5eed0001), (6418, 1, 0x20), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6467, 1, 0x1), (6468, 1, 0x3e002400), (6469, 1, 0x400000), (6472, 1, 0x3e000000), (6473, 1, 0x3e001b80), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6478, 1, 0x6d786554), (6479, 2, 0x8), (6481, 1, 0x1), (6482, 1, 0x3e003434), (6484, 1, 0xdead0050), (6485, 1, 0x115c), (6486, 1, 0x4), (6487, 1, 0xbaad0001), (7138, 2, 0x8), (7141, 1, 0x3f800000), (7143, 1, 0x3f800000), (8960, 1, 0xf7581ea), (8961, 1, 0x8703c841), (8962, 1, 0x27c304ac), (8963, 1, 0x69feb81b), (8968, 1, 0x165c0ebe), (8969, 1, 0x7d896705), (8970, 1, 0x6af22ca0), (8971, 1, 0x8422f77f), (8976, 1, 0xc391ed2), (8977, 1, 0xa01f3009), (8978, 1, 0x7c08f9d4), (8979, 1, 0x82221b23), (8984, 1, 0x15654626), (8985, 1, 0x863ca74d), (8986, 1, 0x8eb12048), (8987, 1, 0x35524707), (8992, 1, 0xa99858ba), (8993, 1, 0x36af90d1), (8994, 1, 0x1b7593fc), (8995, 1, 0xedf9df2b), (9000, 1, 0xac3d6a8e), (9001, 1, 0xdbdff095), (9002, 1, 0x1f3688f0), (9003, 1, 0xec33878f), (9008, 1, 0x6cfa2), (9009, 1, 0x3a540a99), (9010, 1, 0xb7dd7324), (9011, 1, 0xd122433), (9016, 1, 0xa9c21bf6), (9017, 1, 0xed7462dd), (9018, 1, 0x52510698), (9019, 1, 0x5804d917)]),
    (0x7dd0, 3, 0x3e000000, 0x658b19c5486380a7, &[(37, 1, 0x8), (38, 1, 0xd2), (323, 1, 0x887600ff), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5390, 16, 0x47000000), (5406, 16, 0x47010101), (5422, 16, 0x47020202), (5438, 16, 0x47030303), (5454, 16, 0x47040404), (5470, 16, 0x47050505), (5486, 16, 0x47060606), (5502, 16, 0x47070707), (5518, 16, 0x47080808), (5534, 16, 0x47090909), (5550, 16, 0x470a0a0a), (5566, 16, 0x470b0b0b), (5582, 16, 0x470c0c0c), (5598, 16, 0x470d0d0d), (5614, 16, 0x470e0e0e), (5630, 16, 0x470f0f0f), (5646, 16, 0x47101010), (5662, 16, 0x47111111), (5678, 16, 0x47121212), (5694, 16, 0x47131313), (5710, 16, 0x47141414), (5726, 16, 0x47151515), (5742, 16, 0x47161616), (5758, 16, 0x47171717), (5774, 16, 0x47181818), (5790, 16, 0x47191919), (5806, 16, 0x471a1a1a), (5822, 16, 0x471b1b1b), (5838, 16, 0x471c1c1c), (5854, 16, 0x471d1d1d), (5870, 16, 0x471e1e1e), (5886, 16, 0x471f1f1f), (5902, 16, 0x47202020), (5918, 16, 0x47212121), (5934, 16, 0x47222222), (5950, 16, 0x47232323), (5966, 16, 0x47242424), (5982, 16, 0x47252525), (5998, 16, 0x47262626), (6014, 16, 0x47272727), (6030, 16, 0x47282828), (6046, 16, 0x47292929), (6062, 16, 0x472a2a2a), (6078, 16, 0x472b2b2b), (6094, 16, 0x472c2c2c), (6110, 16, 0x472d2d2d), (6126, 16, 0x472e2e2e), (6142, 16, 0x472f2f2f), (6158, 16, 0x47303030), (6174, 16, 0x47313131), (6190, 16, 0x47323232), (6206, 16, 0x47333333), (6222, 16, 0x47343434), (6238, 16, 0x47353535), (6254, 16, 0x47363636), (6270, 16, 0x47373737), (6286, 16, 0x47383838), (6302, 16, 0x47393939), (6318, 16, 0x473a3a3a), (6334, 16, 0x473b3b3b), (6350, 16, 0x473c3c3c), (6366, 16, 0x473d3d3d), (6382, 16, 0x473e3e3e), (6398, 16, 0x473f3f3f), (6414, 1, 0x10), (6415, 1, 0xc), (6416, 1, 0x8), (6417, 1, 0x5eed0001), (6418, 1, 0x20), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6467, 1, 0x1), (6468, 1, 0x3e002400), (6469, 1, 0x4010b4), (6472, 1, 0x3e000000), (6473, 1, 0x3e001b80), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6478, 1, 0x6d786554), (6479, 2, 0x8), (6481, 1, 0x1), (6482, 1, 0x3e003434), (6484, 1, 0xdead0050), (6485, 1, 0x235), (6486, 1, 0x2), (6487, 1, 0xbaad0000), (7138, 2, 0x8), (7141, 1, 0x3f800000), (7143, 1, 0x3f800000), (8960, 1, 0xf39562db), (8961, 1, 0xc7cb3a7e), (8962, 1, 0x115d1fc5), (8963, 1, 0x530f0e60), (8968, 1, 0xdb4cee3f), (8969, 1, 0x4a6b2692), (8970, 1, 0x798014c9), (8971, 1, 0x77d91794), (8976, 1, 0x1f4e1de3), (8977, 1, 0xde79e9e6), (8978, 1, 0xf347780d), (8979, 1, 0xca2a3a08), (8984, 1, 0xfe7b15c7), (8985, 1, 0x53cb587a), (8986, 1, 0x26ed0d91), (8987, 1, 0xfd0969bc), (8992, 1, 0x296639eb), (8993, 1, 0xb9a6864e), (8994, 1, 0x2104d955), (8995, 1, 0x1192dab0), (9000, 1, 0xff362e4f), (9001, 1, 0x4e59c762), (9002, 1, 0x75011f59), (9003, 1, 0xafac00e4), (9008, 1, 0xc6c9d6f3), (9009, 1, 0xbe0eafb6), (9010, 1, 0xe5f6639d), (9011, 1, 0xcff79058), (9016, 1, 0x881c57d7), (9017, 1, 0x4de134a), (9018, 1, 0xd99f6a21), (9019, 1, 0x2b097d0c)]),
    (0x7dd0, 4, 0x3e000000, 0xdcdb25c14ca66dd6, &[(37, 1, 0x8), (38, 1, 0xd2), (323, 1, 0x887600ff), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5390, 16, 0x47000000), (5406, 16, 0x47010101), (5422, 16, 0x47020202), (5438, 16, 0x47030303), (5454, 16, 0x47040404), (5470, 16, 0x47050505), (5486, 16, 0x47060606), (5502, 16, 0x47070707), (5518, 16, 0x47080808), (5534, 16, 0x47090909), (5550, 16, 0x470a0a0a), (5566, 16, 0x470b0b0b), (5582, 16, 0x470c0c0c), (5598, 16, 0x470d0d0d), (5614, 16, 0x470e0e0e), (5630, 16, 0x470f0f0f), (5646, 16, 0x47101010), (5662, 16, 0x47111111), (5678, 16, 0x47121212), (5694, 16, 0x47131313), (5710, 16, 0x47141414), (5726, 16, 0x47151515), (5742, 16, 0x47161616), (5758, 16, 0x47171717), (5774, 16, 0x47181818), (5790, 16, 0x47191919), (5806, 16, 0x471a1a1a), (5822, 16, 0x471b1b1b), (5838, 16, 0x471c1c1c), (5854, 16, 0x471d1d1d), (5870, 16, 0x471e1e1e), (5886, 16, 0x471f1f1f), (5902, 16, 0x47202020), (5918, 16, 0x47212121), (5934, 16, 0x47222222), (5950, 16, 0x47232323), (5966, 16, 0x47242424), (5982, 16, 0x47252525), (5998, 16, 0x47262626), (6014, 16, 0x47272727), (6030, 16, 0x47282828), (6046, 16, 0x47292929), (6062, 16, 0x472a2a2a), (6078, 16, 0x472b2b2b), (6094, 16, 0x472c2c2c), (6110, 16, 0x472d2d2d), (6126, 16, 0x472e2e2e), (6142, 16, 0x472f2f2f), (6158, 16, 0x47303030), (6174, 16, 0x47313131), (6190, 16, 0x47323232), (6206, 16, 0x47333333), (6222, 16, 0x47343434), (6238, 16, 0x47353535), (6254, 16, 0x47363636), (6270, 16, 0x47373737), (6286, 16, 0x47383838), (6302, 16, 0x47393939), (6318, 16, 0x473a3a3a), (6334, 16, 0x473b3b3b), (6350, 16, 0x473c3c3c), (6366, 16, 0x473d3d3d), (6382, 16, 0x473e3e3e), (6398, 16, 0x473f3f3f), (6414, 1, 0x10), (6415, 1, 0xc), (6416, 1, 0x8), (6417, 1, 0x5eed0001), (6418, 1, 0x20), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6466, 1, 0x3e001700), (6467, 1, 0x1), (6468, 1, 0x3e002400), (6469, 1, 0x401074), (6472, 1, 0x3e000000), (6473, 1, 0x3e001b80), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6478, 1, 0x6d786554), (6479, 2, 0x8), (6481, 1, 0x1), (6482, 1, 0x3e003434), (6484, 1, 0xdead0050), (6485, 1, 0x1), (6486, 1, 0x2), (6487, 1, 0xbaad0000), (7106, 1, 0x2), (7138, 2, 0x8), (7141, 1, 0x3f800000), (7143, 1, 0x3f800000), (7168, 1, 0x3102), (7170, 1, 0x3102), (7172, 1, 0x3102), (7174, 1, 0x3102), (7176, 1, 0x3102), (7178, 1, 0x3102), (7180, 1, 0x3102), (7182, 1, 0x3102), (7184, 1, 0x3102), (7186, 1, 0x3102), (7188, 1, 0x3102), (7190, 1, 0x3102), (7192, 1, 0x3102), (7194, 1, 0x3102), (7196, 1, 0x3102), (7198, 1, 0x3102), (7200, 1, 0x6204), (7202, 1, 0x6204), (7204, 1, 0x6204), (7206, 1, 0x6204), (7208, 1, 0x6204), (7210, 1, 0x6204), (7212, 1, 0x6204), (7214, 1, 0x6204), (7216, 1, 0x6204), (7218, 1, 0x6204), (7220, 1, 0x6204), (7222, 1, 0x6204), (7224, 1, 0x6204), (7226, 1, 0x6204), (7228, 1, 0x6204), (7230, 1, 0x6204), (7232, 1, 0x9306), (7234, 1, 0x9306), (7236, 1, 0x9306), (7238, 1, 0x9306), (7240, 1, 0x9306), (7242, 1, 0x9306), (7244, 1, 0x9306), (7246, 1, 0x9306), (7248, 1, 0x9306), (7250, 1, 0x9306), (7252, 1, 0x9306), (7254, 1, 0x9306), (7256, 1, 0x9306), (7258, 1, 0x9306), (7260, 1, 0x9306), (7262, 1, 0x9306), (7264, 1, 0xc408), (7266, 1, 0xc408), (7268, 1, 0xc408), (7270, 1, 0xc408), (7272, 1, 0xc408), (7274, 1, 0xc408), (7276, 1, 0xc408), (7278, 1, 0xc408), (7280, 1, 0xc408), (7282, 1, 0xc408), (7284, 1, 0xc408), (7286, 1, 0xc408), (7288, 1, 0xc408), (7290, 1, 0xc408), (7292, 1, 0xc408), (7294, 1, 0xc408), (7296, 1, 0xf50a), (7298, 1, 0xf50a), (7300, 1, 0xf50a), (7302, 1, 0xf50a), (7304, 1, 0xf50a), (7306, 1, 0xf50a), (7308, 1, 0xf50a), (7310, 1, 0xf50a), (7312, 1, 0xf50a), (7314, 1, 0xf50a), (7316, 1, 0xf50a), (7318, 1, 0xf50a), (7320, 1, 0xf50a), (7322, 1, 0xf50a), (7324, 1, 0xf50a), (7326, 1, 0xf50a), (7328, 1, 0x260c), (7330, 1, 0x260c), (7332, 1, 0x260c), (7334, 1, 0x260c), (7336, 1, 0x260c), (7338, 1, 0x260c), (7340, 1, 0x260c), (7342, 1, 0x260c), (7344, 1, 0x260c), (7346, 1, 0x260c), (7348, 1, 0x260c), (7350, 1, 0x260c), (7352, 1, 0x260c), (7354, 1, 0x260c), (7356, 1, 0x260c), (7358, 1, 0x260c), (7360, 1, 0x570e), (7362, 1, 0x570e), (7364, 1, 0x570e), (7366, 1, 0x570e), (7368, 1, 0x570e), (7370, 1, 0x570e), (7372, 1, 0x570e), (7374, 1, 0x570e), (7376, 1, 0x570e), (7378, 1, 0x570e), (7380, 1, 0x570e), (7382, 1, 0x570e), (7384, 1, 0x570e), (7386, 1, 0x570e), (7388, 1, 0x570e), (7390, 1, 0x570e), (7392, 1, 0x8010), (7394, 1, 0x8010), (7396, 1, 0x8010), (7398, 1, 0x8010), (7400, 1, 0x8010), (7402, 1, 0x8010), (7404, 1, 0x8010), (7406, 1, 0x8010), (7408, 1, 0x8010), (7410, 1, 0x8010), (7412, 1, 0x8010), (7414, 1, 0x8010), (7416, 1, 0x8010), (7418, 1, 0x8010), (7420, 1, 0x8010), (7422, 1, 0x8010), (7424, 1, 0xb112), (7426, 1, 0xb112), (7428, 1, 0xb112), (7430, 1, 0xb112), (7432, 1, 0xb112), (7434, 1, 0xb112), (7436, 1, 0xb112), (7438, 1, 0xb112), (7440, 1, 0xb112), (7442, 1, 0xb112), (7444, 1, 0xb112), (7446, 1, 0xb112), (7448, 1, 0xb112), (7450, 1, 0xb112), (7452, 1, 0xb112), (7454, 1, 0xb112), (7456, 1, 0xe214), (7458, 1, 0xe214), (7460, 1, 0xe214), (7462, 1, 0xe214), (7464, 1, 0xe214), (7466, 1, 0xe214), (7468, 1, 0xe214), (7470, 1, 0xe214), (7472, 1, 0xe214), (7474, 1, 0xe214), (7476, 1, 0xe214), (7478, 1, 0xe214), (7480, 1, 0xe214), (7482, 1, 0xe214), (7484, 1, 0xe214), (7486, 1, 0xe214), (7488, 1, 0x1316), (7490, 1, 0x1316), (7492, 1, 0x1316), (7494, 1, 0x1316), (7496, 1, 0x1316), (7498, 1, 0x1316), (7500, 1, 0x1316), (7502, 1, 0x1316), (7504, 1, 0x1316), (7506, 1, 0x1316), (7508, 1, 0x1316), (7510, 1, 0x1316), (7512, 1, 0x1316), (7514, 1, 0x1316), (7516, 1, 0x1316), (7518, 1, 0x1316), (7520, 1, 0x4418), (7522, 1, 0x4418), (7524, 1, 0x4418), (7526, 1, 0x4418), (7528, 1, 0x4418), (7530, 1, 0x4418), (7532, 1, 0x4418), (7534, 1, 0x4418), (7536, 1, 0x4418), (7538, 1, 0x4418), (7540, 1, 0x4418), (7542, 1, 0x4418), (7544, 1, 0x4418), (7546, 1, 0x4418), (7548, 1, 0x4418), (7550, 1, 0x4418), (7552, 1, 0x751a), (7554, 1, 0x751a), (7556, 1, 0x751a), (7558, 1, 0x751a), (7560, 1, 0x751a), (7562, 1, 0x751a), (7564, 1, 0x751a), (7566, 1, 0x751a), (7568, 1, 0x751a), (7570, 1, 0x751a), (7572, 1, 0x751a), (7574, 1, 0x751a), (7576, 1, 0x751a), (7578, 1, 0x751a), (7580, 1, 0x751a), (7582, 1, 0x751a), (7584, 1, 0xa61c), (7586, 1, 0xa61c), (7588, 1, 0xa61c), (7590, 1, 0xa61c), (7592, 1, 0xa61c), (7594, 1, 0xa61c), (7596, 1, 0xa61c), (7598, 1, 0xa61c), (7600, 1, 0xa61c), (7602, 1, 0xa61c), (7604, 1, 0xa61c), (7606, 1, 0xa61c), (7608, 1, 0xa61c), (7610, 1, 0xa61c), (7612, 1, 0xa61c), (7614, 1, 0xa61c), (7616, 1, 0xd71e), (7618, 1, 0xd71e), (7620, 1, 0xd71e), (7622, 1, 0xd71e), (7624, 1, 0xd71e), (7626, 1, 0xd71e), (7628, 1, 0xd71e), (7630, 1, 0xd71e), (7632, 1, 0xd71e), (7634, 1, 0xd71e), (7636, 1, 0xd71e), (7638, 1, 0xd71e), (7640, 1, 0xd71e), (7642, 1, 0xd71e), (7644, 1, 0xd71e), (7646, 1, 0xd71e), (8960, 1, 0xa61c751a), (8961, 1, 0x6204f50a), (8962, 1, 0xa61c8010), (8963, 1, 0x9306d71e), (8968, 1, 0xb112e214), (8969, 1, 0x570ed71e), (8970, 1, 0xf50a4418), (8971, 1, 0x1316a61c), (8976, 1, 0x9306d71e), (8977, 1, 0x1316260c), (8978, 1, 0x8010f50a), (8979, 1, 0x570ea61c), (8984, 1, 0x260c), (8985, 1, 0x751a8010), (8986, 1, 0x13164418), (8987, 1, 0x80108010), (8992, 1, 0xf50af50a), (8993, 1, 0x13166204), (8994, 1, 0x9306570e), (8995, 1, 0xd71e), (9000, 1, 0x260c), (9001, 1, 0xf50ad71e), (9002, 1, 0x4418d71e), (9003, 1, 0x751aa61c), (9008, 1, 0x93060000), (9009, 1, 0x1316e214), (9010, 1, 0x80104418), (9011, 1, 0x4418), (9016, 1, 0xd71ee214), (9017, 1, 0x44183102), (9018, 1, 0xc408260c), (9019, 1, 0x93068010)]),
    (0x7dd0, 5, 0x3e000000, 0xc86d37bfc3a18385, &[(37, 1, 0x2), (38, 1, 0x14), (5376, 1, 0x10031858), (5378, 6, 0xff808080), (5390, 1024, 0xbaadf00d), (6417, 1, 0x5eed0001), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6423, 1, 0x3f800000)]),
    (0x7dd0, 6, 0x3e000000, 0xc86d37bfc3a18385, &[(37, 1, 0x2), (38, 1, 0x14), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5390, 1024, 0xbaadf00d), (6417, 1, 0x5eed0001), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6467, 1, 0x1), (6468, 1, 0x3e002400), (6469, 1, 0x4010b4), (6472, 1, 0x3e000000), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6486, 1, 0xbaadf00d), (6487, 1, 0xbaad000d)]),
    (0x7dd0, 7, 0x3e000000, 0xe061c87d0379a560, &[(37, 1, 0x3), (38, 1, 0x3d), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5390, 1024, 0xbaadf00d), (6417, 1, 0x5eed0001), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6467, 1, 0x1), (6472, 1, 0x3e000000), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6486, 1, 0x2), (6487, 1, 0xbaad0000)]),
    (0x7dd0, 8, 0x3e000000, 0x999b665c97d481ab, &[(37, 1, 0x8), (38, 1, 0xd2), (323, 1, 0x887600ff), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5390, 16, 0x47000000), (5406, 16, 0x47010101), (5422, 16, 0x47020202), (5438, 16, 0x47030303), (5454, 16, 0x47040404), (5470, 16, 0x47050505), (5486, 16, 0x47060606), (5502, 16, 0x47070707), (5518, 16, 0x47080808), (5534, 16, 0x47090909), (5550, 16, 0x470a0a0a), (5566, 16, 0x470b0b0b), (5582, 16, 0x470c0c0c), (5598, 16, 0x470d0d0d), (5614, 16, 0x470e0e0e), (5630, 16, 0x470f0f0f), (5646, 16, 0x47101010), (5662, 16, 0x47111111), (5678, 16, 0x47121212), (5694, 16, 0x47131313), (5710, 16, 0x47141414), (5726, 16, 0x47151515), (5742, 16, 0x47161616), (5758, 16, 0x47171717), (5774, 16, 0x47181818), (5790, 16, 0x47191919), (5806, 16, 0x471a1a1a), (5822, 16, 0x471b1b1b), (5838, 16, 0x471c1c1c), (5854, 16, 0x471d1d1d), (5870, 16, 0x471e1e1e), (5886, 16, 0x471f1f1f), (5902, 16, 0x47202020), (5918, 16, 0x47212121), (5934, 16, 0x47222222), (5950, 16, 0x47232323), (5966, 16, 0x47242424), (5982, 16, 0x47252525), (5998, 16, 0x47262626), (6014, 16, 0x47272727), (6030, 16, 0x47282828), (6046, 16, 0x47292929), (6062, 16, 0x472a2a2a), (6078, 16, 0x472b2b2b), (6094, 16, 0x472c2c2c), (6110, 16, 0x472d2d2d), (6126, 16, 0x472e2e2e), (6142, 16, 0x472f2f2f), (6158, 16, 0x47303030), (6174, 16, 0x47313131), (6190, 16, 0x47323232), (6206, 16, 0x47333333), (6222, 16, 0x47343434), (6238, 16, 0x47353535), (6254, 16, 0x47363636), (6270, 16, 0x47373737), (6286, 16, 0x47383838), (6302, 16, 0x47393939), (6318, 16, 0x473a3a3a), (6334, 16, 0x473b3b3b), (6350, 16, 0x473c3c3c), (6366, 16, 0x473d3d3d), (6382, 16, 0x473e3e3e), (6398, 16, 0x473f3f3f), (6414, 1, 0x10), (6415, 1, 0xc), (6416, 1, 0x8), (6417, 1, 0x5eed0001), (6418, 1, 0x20), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6467, 1, 0x1), (6468, 1, 0x3e002400), (6469, 1, 0x4010b4), (6471, 1, 0x3e004100), (6472, 1, 0x3e000000), (6473, 1, 0x3e001b80), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6478, 1, 0x6d786554), (6479, 2, 0x8), (6481, 1, 0x1), (6482, 1, 0x3e003434), (6484, 1, 0xdead0050), (6485, 1, 0x115c), (6486, 1, 0x4), (6487, 1, 0xbaad0001), (7138, 2, 0x8), (7141, 1, 0x3f800000), (7143, 1, 0x3f800000), (8960, 1, 0xf7581ea), (8961, 1, 0x8703c841), (8962, 1, 0x27c304ac), (8963, 1, 0x69feb81b), (8968, 1, 0x165c0ebe), (8969, 1, 0x7d896705), (8970, 1, 0x6af22ca0), (8971, 1, 0x8422f77f), (8976, 1, 0xc391ed2), (8977, 1, 0xa01f3009), (8978, 1, 0x7c08f9d4), (8979, 1, 0x82221b23), (8984, 1, 0x15654626), (8985, 1, 0x863ca74d), (8986, 1, 0x8eb12048), (8987, 1, 0x35524707), (8992, 1, 0xa99858ba), (8993, 1, 0x36af90d1), (8994, 1, 0x1b7593fc), (8995, 1, 0xedf9df2b), (9000, 1, 0xac3d6a8e), (9001, 1, 0xdbdff095), (9002, 1, 0x1f3688f0), (9003, 1, 0xec33878f), (9008, 1, 0x6cfa2), (9009, 1, 0x3a540a99), (9010, 1, 0xb7dd7324), (9011, 1, 0xd122433), (9016, 1, 0xa9c21bf6), (9017, 1, 0xed7462dd), (9018, 1, 0x52510698), (9019, 1, 0x5804d917)]),
    (0x10c10, 0, 0x3e000000, 0xda7c1f3e8a24370f, &[(37, 1, 0x1), (38, 1, 0xa), (5376, 1, 0x10031858), (5377, 1, 0x0), (5378, 6, 0xff808080), (5384, 6, 0x0), (6414, 3, 0x0), (6417, 1, 0x5eed0001), (6418, 1, 0x0), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6422, 1, 0x0), (6423, 1, 0x3f800000)]),
    (0x10c10, 1, 0x3e000000, 0xd8eff44049e8b4e9, &[(37, 1, 0x7), (38, 1, 0xc8), (323, 1, 0x887600ff), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5384, 6, 0x0), (5390, 16, 0x47000000), (5406, 16, 0x47010101), (5422, 16, 0x47020202), (5438, 16, 0x47030303), (5454, 16, 0x47040404), (5470, 16, 0x47050505), (5486, 16, 0x47060606), (5502, 16, 0x47070707), (5518, 16, 0x47080808), (5534, 16, 0x47090909), (5550, 16, 0x470a0a0a), (5566, 16, 0x470b0b0b), (5582, 16, 0x470c0c0c), (5598, 16, 0x470d0d0d), (5614, 16, 0x470e0e0e), (5630, 16, 0x470f0f0f), (5646, 16, 0x47101010), (5662, 16, 0x47111111), (5678, 16, 0x47121212), (5694, 16, 0x47131313), (5710, 16, 0x47141414), (5726, 16, 0x47151515), (5742, 16, 0x47161616), (5758, 16, 0x47171717), (5774, 16, 0x47181818), (5790, 16, 0x47191919), (5806, 16, 0x471a1a1a), (5822, 16, 0x471b1b1b), (5838, 16, 0x471c1c1c), (5854, 16, 0x471d1d1d), (5870, 16, 0x471e1e1e), (5886, 16, 0x471f1f1f), (5902, 16, 0x47202020), (5918, 16, 0x47212121), (5934, 16, 0x47222222), (5950, 16, 0x47232323), (5966, 16, 0x47242424), (5982, 16, 0x47252525), (5998, 16, 0x47262626), (6014, 16, 0x47272727), (6030, 16, 0x47282828), (6046, 16, 0x47292929), (6062, 16, 0x472a2a2a), (6078, 16, 0x472b2b2b), (6094, 16, 0x472c2c2c), (6110, 16, 0x472d2d2d), (6126, 16, 0x472e2e2e), (6142, 16, 0x472f2f2f), (6158, 16, 0x47303030), (6174, 16, 0x47313131), (6190, 16, 0x47323232), (6206, 16, 0x47333333), (6222, 16, 0x47343434), (6238, 16, 0x47353535), (6254, 16, 0x47363636), (6270, 16, 0x47373737), (6286, 16, 0x47383838), (6302, 16, 0x47393939), (6318, 16, 0x473a3a3a), (6334, 16, 0x473b3b3b), (6350, 16, 0x473c3c3c), (6366, 16, 0x473d3d3d), (6382, 16, 0x473e3e3e), (6398, 16, 0x473f3f3f), (6414, 1, 0x10), (6415, 1, 0xc), (6416, 1, 0x8), (6417, 1, 0x5eed0001), (6418, 1, 0x20), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6422, 1, 0x0), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6467, 1, 0x1), (6468, 1, 0x3e002400), (6469, 1, 0x4010b4), (6472, 1, 0x3e000000), (6473, 1, 0x3e001b80), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6478, 1, 0x6d786554), (6479, 2, 0x8), (6481, 1, 0x1), (6482, 1, 0x3e003434), (6484, 1, 0xdead0050), (6485, 1, 0x115c), (6486, 1, 0x4), (6487, 1, 0xbaad0001), (7138, 2, 0x8), (7141, 1, 0x3f800000), (7143, 1, 0x3f800000), (8960, 1, 0xf7581ea), (8961, 1, 0x8703c841), (8962, 1, 0x27c304ac), (8963, 1, 0x69feb81b), (8968, 1, 0x165c0ebe), (8969, 1, 0x7d896705), (8970, 1, 0x6af22ca0), (8971, 1, 0x8422f77f), (8976, 1, 0xc391ed2), (8977, 1, 0xa01f3009), (8978, 1, 0x7c08f9d4), (8979, 1, 0x82221b23), (8984, 1, 0x15654626), (8985, 1, 0x863ca74d), (8986, 1, 0x8eb12048), (8987, 1, 0x35524707), (8992, 1, 0xa99858ba), (8993, 1, 0x36af90d1), (8994, 1, 0x1b7593fc), (8995, 1, 0xedf9df2b), (9000, 1, 0xac3d6a8e), (9001, 1, 0xdbdff095), (9002, 1, 0x1f3688f0), (9003, 1, 0xec33878f), (9008, 1, 0x6cfa2), (9009, 1, 0x3a540a99), (9010, 1, 0xb7dd7324), (9011, 1, 0xd122433), (9016, 1, 0xa9c21bf6), (9017, 1, 0xed7462dd), (9018, 1, 0x52510698), (9019, 1, 0x5804d917)]),
    (0x10c10, 2, 0x3e000000, 0x795468e35b670220, &[(37, 1, 0x7), (38, 1, 0xc8), (323, 1, 0x887600ff), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5384, 6, 0x0), (5390, 16, 0x47000000), (5406, 16, 0x47010101), (5422, 16, 0x47020202), (5438, 16, 0x47030303), (5454, 16, 0x47040404), (5470, 16, 0x47050505), (5486, 16, 0x47060606), (5502, 16, 0x47070707), (5518, 16, 0x47080808), (5534, 16, 0x47090909), (5550, 16, 0x470a0a0a), (5566, 16, 0x470b0b0b), (5582, 16, 0x470c0c0c), (5598, 16, 0x470d0d0d), (5614, 16, 0x470e0e0e), (5630, 16, 0x470f0f0f), (5646, 16, 0x47101010), (5662, 16, 0x47111111), (5678, 16, 0x47121212), (5694, 16, 0x47131313), (5710, 16, 0x47141414), (5726, 16, 0x47151515), (5742, 16, 0x47161616), (5758, 16, 0x47171717), (5774, 16, 0x47181818), (5790, 16, 0x47191919), (5806, 16, 0x471a1a1a), (5822, 16, 0x471b1b1b), (5838, 16, 0x471c1c1c), (5854, 16, 0x471d1d1d), (5870, 16, 0x471e1e1e), (5886, 16, 0x471f1f1f), (5902, 16, 0x47202020), (5918, 16, 0x47212121), (5934, 16, 0x47222222), (5950, 16, 0x47232323), (5966, 16, 0x47242424), (5982, 16, 0x47252525), (5998, 16, 0x47262626), (6014, 16, 0x47272727), (6030, 16, 0x47282828), (6046, 16, 0x47292929), (6062, 16, 0x472a2a2a), (6078, 16, 0x472b2b2b), (6094, 16, 0x472c2c2c), (6110, 16, 0x472d2d2d), (6126, 16, 0x472e2e2e), (6142, 16, 0x472f2f2f), (6158, 16, 0x47303030), (6174, 16, 0x47313131), (6190, 16, 0x47323232), (6206, 16, 0x47333333), (6222, 16, 0x47343434), (6238, 16, 0x47353535), (6254, 16, 0x47363636), (6270, 16, 0x47373737), (6286, 16, 0x47383838), (6302, 16, 0x47393939), (6318, 16, 0x473a3a3a), (6334, 16, 0x473b3b3b), (6350, 16, 0x473c3c3c), (6366, 16, 0x473d3d3d), (6382, 16, 0x473e3e3e), (6398, 16, 0x473f3f3f), (6414, 1, 0x10), (6415, 1, 0xc), (6416, 1, 0x8), (6417, 1, 0x5eed0001), (6418, 1, 0x20), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6422, 1, 0x0), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6466, 1, 0x3e001700), (6467, 1, 0x1), (6468, 1, 0x3e002400), (6469, 1, 0x401074), (6472, 1, 0x3e000000), (6473, 1, 0x3e001b80), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6478, 1, 0x6d786554), (6479, 2, 0x8), (6481, 1, 0x1), (6482, 1, 0x3e003434), (6484, 1, 0xdead0050), (6485, 1, 0x1), (6486, 1, 0x2), (6487, 1, 0xbaad0000), (7106, 1, 0x2), (7138, 2, 0x8), (7141, 1, 0x3f800000), (7143, 1, 0x3f800000), (7168, 1, 0x3102), (7170, 1, 0x3102), (7172, 1, 0x3102), (7174, 1, 0x3102), (7176, 1, 0x3102), (7178, 1, 0x3102), (7180, 1, 0x3102), (7182, 1, 0x3102), (7184, 1, 0x3102), (7186, 1, 0x3102), (7188, 1, 0x3102), (7190, 1, 0x3102), (7192, 1, 0x3102), (7194, 1, 0x3102), (7196, 1, 0x3102), (7198, 1, 0x3102), (7200, 1, 0x6204), (7202, 1, 0x6204), (7204, 1, 0x6204), (7206, 1, 0x6204), (7208, 1, 0x6204), (7210, 1, 0x6204), (7212, 1, 0x6204), (7214, 1, 0x6204), (7216, 1, 0x6204), (7218, 1, 0x6204), (7220, 1, 0x6204), (7222, 1, 0x6204), (7224, 1, 0x6204), (7226, 1, 0x6204), (7228, 1, 0x6204), (7230, 1, 0x6204), (7232, 1, 0x9306), (7234, 1, 0x9306), (7236, 1, 0x9306), (7238, 1, 0x9306), (7240, 1, 0x9306), (7242, 1, 0x9306), (7244, 1, 0x9306), (7246, 1, 0x9306), (7248, 1, 0x9306), (7250, 1, 0x9306), (7252, 1, 0x9306), (7254, 1, 0x9306), (7256, 1, 0x9306), (7258, 1, 0x9306), (7260, 1, 0x9306), (7262, 1, 0x9306), (7264, 1, 0xc408), (7266, 1, 0xc408), (7268, 1, 0xc408), (7270, 1, 0xc408), (7272, 1, 0xc408), (7274, 1, 0xc408), (7276, 1, 0xc408), (7278, 1, 0xc408), (7280, 1, 0xc408), (7282, 1, 0xc408), (7284, 1, 0xc408), (7286, 1, 0xc408), (7288, 1, 0xc408), (7290, 1, 0xc408), (7292, 1, 0xc408), (7294, 1, 0xc408), (7296, 1, 0xf50a), (7298, 1, 0xf50a), (7300, 1, 0xf50a), (7302, 1, 0xf50a), (7304, 1, 0xf50a), (7306, 1, 0xf50a), (7308, 1, 0xf50a), (7310, 1, 0xf50a), (7312, 1, 0xf50a), (7314, 1, 0xf50a), (7316, 1, 0xf50a), (7318, 1, 0xf50a), (7320, 1, 0xf50a), (7322, 1, 0xf50a), (7324, 1, 0xf50a), (7326, 1, 0xf50a), (7328, 1, 0x260c), (7330, 1, 0x260c), (7332, 1, 0x260c), (7334, 1, 0x260c), (7336, 1, 0x260c), (7338, 1, 0x260c), (7340, 1, 0x260c), (7342, 1, 0x260c), (7344, 1, 0x260c), (7346, 1, 0x260c), (7348, 1, 0x260c), (7350, 1, 0x260c), (7352, 1, 0x260c), (7354, 1, 0x260c), (7356, 1, 0x260c), (7358, 1, 0x260c), (7360, 1, 0x570e), (7362, 1, 0x570e), (7364, 1, 0x570e), (7366, 1, 0x570e), (7368, 1, 0x570e), (7370, 1, 0x570e), (7372, 1, 0x570e), (7374, 1, 0x570e), (7376, 1, 0x570e), (7378, 1, 0x570e), (7380, 1, 0x570e), (7382, 1, 0x570e), (7384, 1, 0x570e), (7386, 1, 0x570e), (7388, 1, 0x570e), (7390, 1, 0x570e), (7392, 1, 0x8010), (7394, 1, 0x8010), (7396, 1, 0x8010), (7398, 1, 0x8010), (7400, 1, 0x8010), (7402, 1, 0x8010), (7404, 1, 0x8010), (7406, 1, 0x8010), (7408, 1, 0x8010), (7410, 1, 0x8010), (7412, 1, 0x8010), (7414, 1, 0x8010), (7416, 1, 0x8010), (7418, 1, 0x8010), (7420, 1, 0x8010), (7422, 1, 0x8010), (7424, 1, 0xb112), (7426, 1, 0xb112), (7428, 1, 0xb112), (7430, 1, 0xb112), (7432, 1, 0xb112), (7434, 1, 0xb112), (7436, 1, 0xb112), (7438, 1, 0xb112), (7440, 1, 0xb112), (7442, 1, 0xb112), (7444, 1, 0xb112), (7446, 1, 0xb112), (7448, 1, 0xb112), (7450, 1, 0xb112), (7452, 1, 0xb112), (7454, 1, 0xb112), (7456, 1, 0xe214), (7458, 1, 0xe214), (7460, 1, 0xe214), (7462, 1, 0xe214), (7464, 1, 0xe214), (7466, 1, 0xe214), (7468, 1, 0xe214), (7470, 1, 0xe214), (7472, 1, 0xe214), (7474, 1, 0xe214), (7476, 1, 0xe214), (7478, 1, 0xe214), (7480, 1, 0xe214), (7482, 1, 0xe214), (7484, 1, 0xe214), (7486, 1, 0xe214), (7488, 1, 0x1316), (7490, 1, 0x1316), (7492, 1, 0x1316), (7494, 1, 0x1316), (7496, 1, 0x1316), (7498, 1, 0x1316), (7500, 1, 0x1316), (7502, 1, 0x1316), (7504, 1, 0x1316), (7506, 1, 0x1316), (7508, 1, 0x1316), (7510, 1, 0x1316), (7512, 1, 0x1316), (7514, 1, 0x1316), (7516, 1, 0x1316), (7518, 1, 0x1316), (7520, 1, 0x4418), (7522, 1, 0x4418), (7524, 1, 0x4418), (7526, 1, 0x4418), (7528, 1, 0x4418), (7530, 1, 0x4418), (7532, 1, 0x4418), (7534, 1, 0x4418), (7536, 1, 0x4418), (7538, 1, 0x4418), (7540, 1, 0x4418), (7542, 1, 0x4418), (7544, 1, 0x4418), (7546, 1, 0x4418), (7548, 1, 0x4418), (7550, 1, 0x4418), (7552, 1, 0x751a), (7554, 1, 0x751a), (7556, 1, 0x751a), (7558, 1, 0x751a), (7560, 1, 0x751a), (7562, 1, 0x751a), (7564, 1, 0x751a), (7566, 1, 0x751a), (7568, 1, 0x751a), (7570, 1, 0x751a), (7572, 1, 0x751a), (7574, 1, 0x751a), (7576, 1, 0x751a), (7578, 1, 0x751a), (7580, 1, 0x751a), (7582, 1, 0x751a), (7584, 1, 0xa61c), (7586, 1, 0xa61c), (7588, 1, 0xa61c), (7590, 1, 0xa61c), (7592, 1, 0xa61c), (7594, 1, 0xa61c), (7596, 1, 0xa61c), (7598, 1, 0xa61c), (7600, 1, 0xa61c), (7602, 1, 0xa61c), (7604, 1, 0xa61c), (7606, 1, 0xa61c), (7608, 1, 0xa61c), (7610, 1, 0xa61c), (7612, 1, 0xa61c), (7614, 1, 0xa61c), (7616, 1, 0xd71e), (7618, 1, 0xd71e), (7620, 1, 0xd71e), (7622, 1, 0xd71e), (7624, 1, 0xd71e), (7626, 1, 0xd71e), (7628, 1, 0xd71e), (7630, 1, 0xd71e), (7632, 1, 0xd71e), (7634, 1, 0xd71e), (7636, 1, 0xd71e), (7638, 1, 0xd71e), (7640, 1, 0xd71e), (7642, 1, 0xd71e), (7644, 1, 0xd71e), (7646, 1, 0xd71e), (8960, 1, 0xa61c751a), (8961, 1, 0x6204f50a), (8962, 1, 0xa61c8010), (8963, 1, 0x9306d71e), (8968, 1, 0xb112e214), (8969, 1, 0x570ed71e), (8970, 1, 0xf50a4418), (8971, 1, 0x1316a61c), (8976, 1, 0x9306d71e), (8977, 1, 0x1316260c), (8978, 1, 0x8010f50a), (8979, 1, 0x570ea61c), (8984, 1, 0x260c), (8985, 1, 0x751a8010), (8986, 1, 0x13164418), (8987, 1, 0x80108010), (8992, 1, 0xf50af50a), (8993, 1, 0x13166204), (8994, 1, 0x9306570e), (8995, 1, 0xd71e), (9000, 1, 0x260c), (9001, 1, 0xf50ad71e), (9002, 1, 0x4418d71e), (9003, 1, 0x751aa61c), (9008, 1, 0x93060000), (9009, 1, 0x1316e214), (9010, 1, 0x80104418), (9011, 1, 0x4418), (9016, 1, 0xd71ee214), (9017, 1, 0x44183102), (9018, 1, 0xc408260c), (9019, 1, 0x93068010)]),
    (0x10c10, 3, 0x3e000000, 0xbf90bb00be241d1a, &[(37, 1, 0x2), (38, 1, 0x33), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5384, 6, 0x0), (6414, 3, 0x0), (6417, 1, 0x5eed0001), (6418, 1, 0x0), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6422, 1, 0x0), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6467, 1, 0x1), (6472, 1, 0x3e000000), (6475, 1, 0x5eed0001), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6486, 1, 0x2), (6487, 1, 0xbaad0000)]),
    (0x10c10, 4, 0x3e000000, 0xbf90bb00be241d1a, &[(37, 1, 0x2), (38, 1, 0x33), (333, 1, 0x3e001100), (5376, 1, 0x10031858), (5377, 1, 0x3e001100), (5378, 6, 0xff808080), (5384, 6, 0x0), (6414, 5, 0x0), (6419, 1, 0x1), (6420, 1, 0x3f800000), (6421, 1, 0x42c80000), (6422, 1, 0x0), (6423, 1, 0x3f800000), (6464, 1, 0x100317dc), (6465, 1, 0x1), (6467, 1, 0x1), (6472, 1, 0x3e000000), (6476, 1, 0xffffffff), (6477, 1, 0x3f000480), (6486, 1, 0x2), (6487, 1, 0xbaad0000)]),
    (0x10cc0, 0, 0x3e000000, 0xcbf29ce484222325, &[(5378, 1, 0xff0fff0f), (5379, 1, 0xff808080), (5380, 1, 0xff345678), (5381, 1, 0xff000001), (5382, 1, 0xfffffffe), (5383, 1, 0xff000000), (5384, 1, 0xf517d09f), (5385, 1, 0x8b4ae572), (5386, 1, 0x8eca0629), (5387, 1, 0x95269974), (5388, 1, 0x2cdcf643), (5389, 1, 0x9a5126c6)]),
    (0x10cc0, 1, 0x3e000000, 0xcbf29ce484222325, &[(5378, 1, 0xff0fff0f), (5379, 1, 0xff808080), (5380, 1, 0xff345678), (5381, 1, 0xff000001), (5382, 1, 0xfffffffe), (5383, 1, 0xff000000)]),
    (0x10cc0, 2, 0x3e000000, 0xcbf29ce484222325, &[(5384, 1, 0xf517d09f), (5385, 1, 0x8b4ae572), (5386, 1, 0x8eca0629), (5387, 1, 0x95269974), (5388, 1, 0x2cdcf643), (5389, 1, 0x9a5126c6)]),
    (0x10cc0, 3, 0x3e000000, 0xcbf29ce484222325, &[]),
    (0x10cc0, 4, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x10cd4)]),
    (0x10cc0, 5, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x10d1d)]),
    (0x10d80, 0, 0x0, 0xcbf29ce484222325, &[]),
    (0x10d80, 1, 0x0, 0x5f03e9dff5d1a24e, &[(37, 1, 0x1), (38, 1, 0xa), (5376, 1, 0x10031858)]),
    (0x10d80, 2, 0x0, 0x6f687861ba10fdf1, &[(37, 1, 0x4), (38, 1, 0x28), (333, 1, 0x0), (5376, 1, 0x10031858), (5377, 1, 0x0), (6465, 1, 0x0), (6477, 1, 0x0)]),
    (0x10d80, 3, 0x0, 0x6f687861ba10fdf1, &[(37, 1, 0x4), (38, 1, 0x28), (5376, 1, 0x10031858), (5377, 1, 0x0), (6465, 1, 0x0), (6477, 1, 0x0), (9543, 1, 0x0)]),
    (0x10d80, 4, 0x0, 0x5f03e9dff5d1a24e, &[(37, 1, 0x1), (38, 1, 0xa), (5376, 1, 0x10031858), (5377, 1, 0x0), (6465, 1, 0x1)]),
    (0x10d80, 5, 0x0, 0x9e7b15d311f238d1, &[(37, 1, 0x6), (38, 1, 0x3c), (333, 1, 0x0), (5376, 1, 0x10031858), (5377, 1, 0x0), (6464, 1, 0x100317dc), (6465, 1, 0x0), (6477, 1, 0x0)]),
    (0x10d80, 6, 0x0, 0x6f687861ba10fdf1, &[(37, 1, 0x4), (38, 1, 0x28), (333, 1, 0x0), (5376, 1, 0x10031858), (5377, 1, 0x0), (6465, 2, 0x0), (6477, 1, 0x0), (7106, 1, 0x1)]),
    (0x10d80, 7, 0x0, 0x750b74af990bc16d, &[(37, 1, 0x2), (38, 1, 0x14), (5376, 1, 0x10031858), (5377, 1, 0x0)]),
    (0x10d80, 8, 0x0, 0xa7c8e2dddb5c230e, &[(12, 1, 0xf560), (37, 1, 0x2), (38, 1, 0x14), (5376, 1, 0x10031858), (6465, 1, 0x0), (6477, 1, 0x0)]),
];
