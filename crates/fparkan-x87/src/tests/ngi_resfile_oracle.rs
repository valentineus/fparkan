//! Ngi32.dll resource libraries against the original on the `ngiconstruct`
//! ABI (tools/oracle/ngi_construct.inl): niOpenResFile 0x11a70,
//! niOpenResFileEx 0x11a80, the library constructor 0x11d80, Release
//! 0x12060, QueryInterface 0x120f0, the sweep 0x119f0, niGetResPath
//! 0x11700, the path object's SetPaths 0x11800, Resolve 0x118d0, Release
//! 0x11770, AddRef 0xdac0, QueryInterface 0x117e0, the sweep 0x11750, and
//! the library slots 0x11e60, 0x11f50, 0x11f80, 0x11f20, 0x11fc0 that the
//! port runs on fparkan-nres. This is a child module of
//! `ngi_construct_oracle` and shares its packet builder [`V`], its logging
//! fake [`Fake`] and the packet layout; packet words 43 and 44 carry .data
//! 0x3a668 (the path object) and 0x3a66c (the library list).
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! Library and path objects, names, directories, buffers and the strings
//! the callers pass are heap blocks in the arena. MapViewOfFile answers an
//! address the opening code never reads; the slots read a real NRes file
//! mapped at the arena start (the one 64 KiB-aligned address there).
//! _strdup, strlen, strcpy, _strrchr, _strncpy, __strcmpi and _access run
//! in the original; their kernel32 calls are logged.
//!
//! The vectors take every conditional jump of the eighteen functions both
//! ways in the original (checked by single-stepping the original over all
//! vectors), except these directions, which no input reaches:
//! - 0x11a26 JNZ taken, 0x11a38 and 0x11a47 both ways (the walk of 0x119f0):
//!   the library being deleted is always the head, as the loop takes the
//!   head each time;
//! - 0x1185d JBE taken (0x11800): the count was tested non-zero at 0x11840.
//!
//! Not run either: 0x11800 with an empty string (it reads the byte before
//! the new block; no caller passes one). Of the CRT helpers, _strdup with
//! NULL (0x30843; 0x11d80 tests the path first), _access with mode bit 1
//! (0x2a9e7; Resolve passes 4) and the __strcmpi locale branch (0x307c6;
//! the C locale) are not run.
//!
//! As in `ngi_construct_oracle`, `RESFILE_CAPTURED` holds the original's
//! EAX, log hash and the packet words it changed; the normal test runs the
//! port on every vector and compares, the ignored tests re-run the
//! original. The arena words of a block the port frees are not compared:
//! the port's [`Heap`] drops the block, the original's memory keeps it.

use std::sync::Arc;

use fparkan_nres::cmp_ascii_casefold;

use super::*;
use crate::ngi32::resfile::{
    add_ref_dac0, close_res_files_119f0, construct_11d80, data_11f80, entry_size_11f50, find_11e60,
    find_type_11f20, get_res_path_11700, open_res_file_11a70, open_res_file_ex_11a80,
    query_interface_120f0, query_path_interface_117e0, release_12060, release_path_11770,
    release_res_path_11750, resolve_118d0, set_paths_11800, writable_data_11fc0, LibraryDocuments,
    ResFileCom, ResFiles, LIBRARY_BYTES, LIBRARY_VTABLE, PATH_BYTES, PATH_VTABLE,
};

const RESFILE_FUNCTIONS: [u32; 18] = [
    0x11a70, 0x11a80, 0x11d80, 0x12060, 0x120f0, 0x119f0, 0x11700, 0x11800, 0x118d0, 0x11770,
    0xdac0, 0x117e0, 0x11750, 0x11e60, 0x11f50, 0x11f80, 0x11f20, 0x11fc0,
];
const SLOTS: [u32; 5] = [0x11e60, 0x11f50, 0x11f80, 0x11f20, 0x11fc0];

// Packet words of .data 0x3a668 and 0x3a66c.
const RES_PATH: usize = 43;
const RES_HEAD: usize = 44;

// Row keys of the imports.
const UNMAP_VIEW: u32 = 0x3106c;
const MAP_VIEW: u32 = 0x31070;
const CREATE_MAPPING: u32 = 0x31074;
const READ_FILE: u32 = 0x31078;
const FILE_SIZE: u32 = 0x3107c;
const LAST_ERROR: u32 = 0x31104;
const FILE_ATTRIBUTES: u32 = 0x31108;
const TIME: u32 = 0x31194;

const MAGIC: u32 = 0x7365_524e;
/// GOG sys.lib: 2 entries, 0x158d0 bytes.
const SYS_SIZE: u32 = 0x158d0;
const HANDLE: u32 = 0x0000_1234;
const MAPPING: u32 = 0x0000_5678;
const MAPPED: u32 = 0x4000_0000;
const ARCHIVE: u32 = 0x20;

// Arena layout of the vectors. The NRes file of the slot vectors is
// mapped at ARENA; everything else lies above it.
const VIEW: u32 = ARENA;
const STR: u32 = ARENA + 0x1000;
const STR_BYTES: u32 = 0x180;
const PATH: u32 = ARENA + 0x1200;
const LIBS: u32 = ARENA + 0x1300;
const NAMES: u32 = ARENA + 0x1600;
const NEW_LIB: u32 = ARENA + 0x1800;
const NAME: u32 = ARENA + 0x1880;
const BUF: u32 = ARENA + 0x1900;
const NEW_BUF: u32 = ARENA + 0x1a00;
const NEW_BUF2: u32 = ARENA + 0x1a80;
const DIRS: u32 = ARENA + 0x1b00;
const DIR1: u32 = ARENA + 0x1b40;
const DIR2: u32 = ARENA + 0x1b80;
const CALLER: u32 = ARENA + 0x1c00;
const NEW_DIRS: u32 = ARENA + 0x1d00;
const NEW_DIR1: u32 = ARENA + 0x1d40;
const NEW_DIR2: u32 = ARENA + 0x1d80;
const OUT: u32 = ARENA + 0x1e00;
const SLOT_LIB: u32 = ARENA + 0x2000;

// The strings at STR.
const S_SYS: u32 = STR;
const S_SYS_UPPER: u32 = STR + 0x10;
const S_ROOTED: u32 = STR + 0x20;
const S_DRIVE: u32 = STR + 0x30;
const S_NESTED: u32 = STR + 0x40;
const S_LONG: u32 = STR + 0x60;
const S_OTHER: u32 = STR + 0x90;
const S_THIRD: u32 = STR + 0xa0;
const S_GAMES: u32 = STR + 0xc0;
const S_DATA: u32 = STR + 0xe0;
const S_PAL: u32 = STR + 0x100;
const S_BETA: u32 = STR + 0x110;
const S_ALPHA: u32 = STR + 0x120;
const S_ZETA: u32 = STR + 0x130;
const S_NONE: u32 = STR + 0x140;
const S_GAMMA: u32 = STR + 0x150;
const S_AAA: u32 = STR + 0x160;
const S_DELTA: u32 = STR + 0x170;

const STRINGS: [(u32, &[u8]); 18] = [
    (S_SYS, b"sys.lib"),
    (S_SYS_UPPER, b"SYS.LIB"),
    (S_ROOTED, b"\\x.lib"),
    (S_DRIVE, b"C:x.lib"),
    (S_NESTED, b"a\\b\\name.lib"),
    (S_LONG, b"averyveryverylongresourcename_0123456789.lib"),
    (S_OTHER, b"other.lib"),
    (S_THIRD, b"third.lib"),
    (S_GAMES, b"C:\\Games\\Parkan"),
    (S_DATA, b"D:\\Parkan\\Data\\"),
    (S_PAL, b"PAL.PAL"),
    (S_BETA, b"beta"),
    (S_ALPHA, b"alpha.tex"),
    (S_ZETA, b"zeta.dat"),
    (S_NONE, b"none"),
    (S_GAMMA, b"gamma.bin"),
    (S_AAA, b"aaa"),
    (S_DELTA, b"delta"),
];

/// The NRes files of the slot vectors: (name, type, size) in directory
/// order.
type Entry = (&'static [u8], u32, u32);
const ONE: [Entry; 1] = [(b"beta", 2, 8)];
const ENTRIES: [Entry; 5] = [
    (b"pal.pal", 0x6c61_7050, 0x20),
    (b"Alpha.tex", 2, 0x10),
    (b"zeta.dat", 3, 0x18),
    (b"beta", 2, 8),
    (b"Gamma.bin", 5, 0x0c),
];

/// The port on one vector: the packet as the harness would return it, and
/// the heap blocks the port freed.
fn run_resfile(v: &V) -> (Vec<u32>, Vec<(u32, u32)>) {
    let mut w = v.w.clone();
    let rva = w[RVA];
    let mut files = ResFiles {
        path: w[RES_PATH],
        head: w[RES_HEAD],
    };
    let mut heap = Heap::default();
    for &(address, bytes) in &v.blocks {
        let at = arena_index(address);
        heap.blocks
            .insert(address, w[at..at + bytes.div_ceil(4) as usize].to_vec());
    }
    if SLOTS.contains(&rva) {
        // The NRes file at VIEW, as long as its header says.
        let at = arena_index(VIEW);
        let total = w[at + 3] as usize;
        let bytes = to_bytes(&w[at..at + total.div_ceil(4)]);
        heap.map_view(VIEW, Arc::from(&bytes[..total]));
    }
    let mut fake = Fake::new(&w);
    let ecx = w[ECX];
    let edx = w[EDX];
    let a: [u32; 8] = w[ARGS..ARGS + 8].try_into().unwrap();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let (files, heap, fake) = (&mut files, &mut heap, &mut fake);
        let mut documents = LibraryDocuments::default();
        let query = |heap: &mut Heap, f: fn(u32, u32, &mut u32) -> u32| {
            let mut out = heap.word(a[0], 0);
            let eax = f(ecx, edx, &mut out);
            if eax != 0 {
                heap.set_word(a[0], out, 0);
            }
            eax
        };
        match rva {
            0x11a70 => open_res_file_11a70(files, heap, fake, a[0]),
            0x11a80 => open_res_file_ex_11a80(files, heap, fake, a[0], a[1]),
            0x11d80 => construct_11d80(
                files, heap, fake, ecx, a[0], a[1], a[2], a[3], a[4] as u8, a[5] as u8, a[6] as u8,
            ),
            0x12060 => release_12060(files, heap, fake, ecx),
            0x120f0 => query(heap, query_interface_120f0),
            0x119f0 => {
                close_res_files_119f0(files, heap, fake);
                0
            }
            0x11700 => get_res_path_11700(files, heap, fake),
            0x11800 => {
                set_paths_11800(heap, fake, a[0], a[1], a[2]);
                0
            }
            0x118d0 => resolve_118d0(heap, fake, a[0], a[1]),
            0x11770 => release_path_11770(files, heap, fake, ecx),
            0xdac0 => add_ref_dac0(heap, a[0]),
            0x117e0 => query(heap, query_path_interface_117e0),
            0x11750 => {
                release_res_path_11750(files, heap, fake);
                0
            }
            0x11e60 => find_11e60(&mut documents, heap, a[0], a[1]),
            0x11f50 => entry_size_11f50(&mut documents, heap, a[0], a[1]),
            0x11f80 => data_11f80(&mut documents, heap, a[0], a[1], a[2]),
            0x11f20 => find_type_11f20(&mut documents, heap, a[0], a[1]),
            0x11fc0 => writable_data_11fc0(&mut documents, heap, a[0], a[1], a[2]),
            _ => panic!("no resource file function at RVA {rva:#x}"),
        }
    }));
    w[RES_PATH] = files.path;
    w[RES_HEAD] = files.head;
    for (&start, words) in heap.blocks.range(ARENA..ARENA + ARENA_BYTES) {
        let at = arena_index(start);
        w[at..at + words.len()].copy_from_slice(words);
    }
    match result {
        Ok(eax) => w[EAX] = eax,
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

impl ResFileCom for Fake {
    fn get_file_size(&mut self, file: u32, high: u32) -> u32 {
        self.simple(FILE_SIZE, 0, &[file, u32::from(high != 0)])
    }
    fn read_file(
        &mut self,
        file: u32,
        buffer: &mut [u8; 16],
        count: u32,
        read: &mut u32,
        overlapped: u32,
    ) -> u32 {
        let (reply, o, _) = self.answer(READ_FILE);
        self.row(READ_FILE, 0, &[file, 1, count, 1, overlapped], &[*read]);
        if let Some((&bytes, words)) = o.split_first() {
            assert!(
                words.len() as u32 <= count / 4,
                "ReadFile writes past the buffer"
            );
            *read = bytes;
            for (k, word) in words.iter().enumerate() {
                buffer[4 * k..4 * k + 4].copy_from_slice(&word.to_le_bytes());
            }
        }
        reply
    }
    fn create_file_mapping_a(
        &mut self,
        file: u32,
        security: u32,
        protect: u32,
        high: u32,
        low: u32,
        name: u32,
    ) -> u32 {
        let args = [
            file,
            u32::from(security != 0),
            protect,
            high,
            low,
            u32::from(name != 0),
        ];
        self.simple(CREATE_MAPPING, 0, &args)
    }
    fn map_view_of_file(
        &mut self,
        _heap: &mut Heap,
        mapping: u32,
        access: u32,
        high: u32,
        low: u32,
        bytes: u32,
    ) -> u32 {
        // The opening code never reads the view: nothing is mapped.
        self.simple(MAP_VIEW, 0, &[mapping, access, high, low, bytes])
    }
    fn unmap_view_of_file(&mut self, heap: &mut Heap, base: u32) -> u32 {
        let reply = self.simple(UNMAP_VIEW, 0, &[base]);
        if heap.views.contains_key(&base) {
            heap.unmap_view(base, 0x3106c);
        }
        reply
    }
    fn time_get_time(&mut self) -> u32 {
        self.simple(TIME, 0, &[])
    }
    fn get_file_attributes_a(&mut self, name: &[u8]) -> u32 {
        let (reply, _, _) = self.answer(FILE_ATTRIBUTES);
        self.row(FILE_ATTRIBUTES, 0, &[1], &text(name));
        reply
    }
    fn get_last_error(&mut self) -> u32 {
        self.simple(LAST_ERROR, 0, &[])
    }
}

// Functions whose EAX the port does not return (void in the port).
fn resfile_eax_compared(rva: u32) -> bool {
    !matches!(rva, 0x11800 | 0x119f0 | 0x11750)
}

/// The words below the log that differ: (word, port, original).
fn resfile_differences(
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
    port[..LOG]
        .iter()
        .zip(&original[..LOG])
        .enumerate()
        .filter(|&(at, (p, o))| {
            p != o
                && (!partial || ending_word(at))
                && !freed_word(at)
                && (at != EAX || resfile_eax_compared(rva))
        })
        .map(|(at, (&p, &o))| (at, p, o))
        .collect()
}

fn resfile_check(
    rva: u32,
    index: usize,
    port: &(Vec<u32>, Vec<(u32, u32)>),
    original: &[u32],
    hash: u64,
) {
    let mut diff = resfile_differences(rva, port, original);
    if log_hash(&port.0) != hash {
        diff.push((LOG, 0, 0));
    }
    if let Some(&(at, p, o)) = diff.first() {
        panic!(
            "RVA {rva:#x}, vector {index}: word {at}: port {p:#x}, original {o:#x} \
             ({} words differ; word {LOG} = log hash)",
            diff.len()
        );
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

/// The callers' strings at STR.
fn base(rva: u32) -> V {
    let mut v = V::new(rva);
    for &(at, s) in &STRINGS {
        v = v.mem(at, &text(s));
    }
    v.block(STR, STR_BYTES).all(CLOSE_HANDLE, 1, &[])
}

/// The library node `i` (at LIBS + i * 0x80) with the name block `name`
/// (a copy of `name` at NAMES + i * 0x20, or none), its reference count,
/// the keep byte, the next node and the time of its last release.
fn lib(v: V, i: u32, name: Option<&[u8]>, refs: u32, keep: u32, next: u32, released: u32) -> V {
    let at = LIBS + i * 0x80;
    let mut words = Lcg(at).words(LIBRARY_BYTES as usize / 4);
    let mut v = v;
    let name_at = match name {
        Some(s) => {
            let block = NAMES + i * 0x20;
            v = v.mem(block, &text(s)).block(block, 0x20);
            block
        }
        None => 0,
    };
    words[0] = LIBRARY_VTABLE;
    words[1] = 2;
    words[2] = MAPPED + (i + 1) * 0x1_0000;
    words[3] = words[2] + SYS_SIZE - 0x80;
    words[4] = name_at;
    words[5] = refs;
    words[6] = released;
    words[0x5c / 4] = next;
    words[0x64 / 4] = (words[0x64 / 4] & 0xffff_0000) | (keep << 8);
    v.mem(at, &words).block(at, LIBRARY_BYTES)
}

const fn node(i: u32) -> u32 {
    LIBS + i * 0x80
}

/// The path object at PATH: reference count, directories (each a
/// `new(n + 2)` block with its length), and the buffer of `cap`
/// characters.
fn path_object(v: V, refs: u32, dirs: &[&[u8]], cap: u32) -> V {
    let mut v = v;
    let array = if dirs.is_empty() {
        0
    } else {
        let mut entries = Vec::new();
        for (k, dir) in dirs.iter().enumerate() {
            let at = [DIR1, DIR2][k];
            v = v.mem(at, &text(dir)).block(at, dir.len() as u32 + 2);
            entries.extend([at, dir.len() as u32]);
        }
        v = v.mem(DIRS, &entries).block(DIRS, 8 * dirs.len() as u32);
        DIRS
    };
    let buffer = if cap == 0 {
        0
    } else {
        v = v.mem(BUF, &Lcg(BUF).words(0x40 / 4)).block(BUF, cap + 1);
        BUF
    };
    v.mem(
        PATH,
        &[PATH_VTABLE, refs, dirs.len() as u32, array, buffer, cap],
    )
    .block(PATH, PATH_BYTES)
    .set(RES_PATH, PATH)
}

/// The script of a whole open of the GOG sys.lib header.
fn opens(v: V) -> V {
    v.on(CREATE_FILE, 0, HANDLE, &[])
        .on(FILE_SIZE, 0, SYS_SIZE, &[])
        .on(READ_FILE, 0, 1, &[0x10, MAGIC, 0x100, 2, SYS_SIZE])
        .on(CREATE_MAPPING, 0, MAPPING, &[])
        .on(MAP_VIEW, 0, MAPPED, &[])
        .on(NEW, 0, NEW_LIB, &[])
        .on(MALLOC, 0, NAME, &[])
}

fn open_res_file_vectors() -> Vec<V> {
    vec![opens(base(0x11a70).args(&[S_SYS]))]
}

/// Four named nodes, the last at count `refs` and kept or not.
fn four(v: V, refs: u32, keep: u32) -> V {
    let v = lib(v, 0, Some(b"other.lib"), 1, 0, node(1), 0);
    let v = lib(v, 1, Some(b"third.lib"), 1, 0, node(2), 0);
    let v = lib(v, 2, Some(b"fourth.lib"), 1, 0, node(3), 0);
    lib(v, 3, Some(b"fifth.lib"), refs, keep, 0, 0).set(RES_HEAD, node(0))
}

fn open_ex_vectors() -> Vec<V> {
    let one = |path: u32, flags: u32| base(0x11a80).args(&[path, flags]);
    let missing = |v: V| v.on(CREATE_FILE, 0, u32::MAX, &[]);
    let three = |v: V, keep: u32, released: u32| {
        lib(
            lib(
                lib(v, 0, Some(b"other.lib"), 1, 0, node(1), 0),
                1,
                Some(b"third.lib"),
                1,
                0,
                node(2),
                0,
            ),
            2,
            Some(b"fourth.lib"),
            0,
            keep,
            0,
            released,
        )
        .set(RES_HEAD, node(0))
    };
    vec![
        // 0: no path object, empty list: the GOG sys.lib opened.
        opens(one(S_SYS, 0)),
        // 1, 2: a path object, a rooted name and a drive name: no Resolve.
        missing(path_object(one(S_ROOTED, 0), 1, &[], 0x1f)),
        missing(path_object(one(S_DRIVE, 0), 1, &[], 0x1f)),
        // 3: a relative name found as it is: the buffer's copy is opened.
        opens(path_object(one(S_SYS, 0), 1, &[], 0x1f)).on(FILE_ATTRIBUTES, 0, ARCHIVE, &[]),
        // 4: Resolve finds nothing.
        path_object(one(S_SYS, 0), 1, &[], 0x1f)
            .on(FILE_ATTRIBUTES, 0, u32::MAX, &[])
            .on(LAST_ERROR, 0, 2, &[]),
        // 5, 6: NULL path without and with a path object (faults at
        // 0x11a9c).
        one(0, 0),
        path_object(one(0, 0), 1, &[], 0x1f),
        // 7: a node without a name is passed over.
        missing(lib(one(S_SYS, 0), 0, None, 1, 0, 0, 0).set(RES_HEAD, node(0))),
        // 8: a hit, other case: one more reference.
        lib(one(S_SYS, 0), 0, Some(b"SYS.LIB"), 1, 0, 0, 0).set(RES_HEAD, node(0)),
        // 9: a hit after a miss.
        lib(
            lib(one(S_SYS, 0), 0, Some(b"other.lib"), 1, 0, node(1), 0),
            1,
            Some(b"sys.lib"),
            3,
            0,
            0,
            0,
        )
        .set(RES_HEAD, node(0)),
        // 10: a miss over three nodes, none kept.
        missing(three(one(S_SYS, 0), 0, 0)),
        // 11: a kept node still referenced.
        missing(lib(one(S_SYS, 0), 0, Some(b"other.lib"), 1, 1, 0, 0).set(RES_HEAD, node(0))),
        // 12, 13: a kept node at count 0 released 10000 and 10001 ms ago:
        // kept, evicted (the head, named).
        missing(lib(one(S_SYS, 0), 0, Some(b"other.lib"), 0, 1, 0, 5000).set(RES_HEAD, node(0)))
            .on(TIME, 0, 15000, &[]),
        missing(lib(one(S_SYS, 0), 0, Some(b"other.lib"), 0, 1, 0, 5000).set(RES_HEAD, node(0)))
            .on(TIME, 0, 15001, &[]),
        // 14: the clock wrapped since the release (count -1): kept.
        missing(
            lib(
                one(S_SYS, 0),
                0,
                Some(b"other.lib"),
                u32::MAX,
                1,
                0,
                0xffff_fff0,
            )
            .set(RES_HEAD, node(0)),
        )
        .on(TIME, 0, 0x10, &[]),
        // 15: the second node evicted.
        missing(
            lib(
                lib(one(S_SYS, 0), 0, Some(b"other.lib"), 1, 0, node(1), 0),
                1,
                Some(b"third.lib"),
                0,
                1,
                0,
                0,
            )
            .set(RES_HEAD, node(0)),
        )
        .on(TIME, 0, 20000, &[]),
        // 16: the third node evicted (the walk goes on once).
        missing(three(one(S_SYS, 0), 1, 0)).on(TIME, 0, 20000, &[]),
        // 17: a kept node without a name evicted: no free, no unmap.
        missing(lib(one(S_SYS, 0), 0, None, 0, 1, 0, 0).set(RES_HEAD, node(0))).on(
            TIME,
            0,
            20000,
            &[],
        ),
        // 18..21: flags 1, 2, 3 and 4 (random access, writable, kept).
        opens(one(S_SYS, 1)),
        opens(one(S_SYS, 2)),
        opens(one(S_SYS, 3)),
        opens(one(S_SYS, 4)),
        // 22: CreateFileA fails.
        missing(one(S_SYS, 0)),
        // 23, 24: raw mode (flags 8, 0xc): no header read.
        opens(one(S_SYS, 8)),
        opens(one(S_NESTED, 0xc)),
        // 25..29: ReadFile fails, reads 15 bytes, bad magic, bad version,
        // size mismatch.
        opens(one(S_SYS, 0)).on(READ_FILE, 0, 0, &[]),
        opens(one(S_SYS, 0)).on(READ_FILE, 0, 1, &[15, MAGIC, 0x100, 2, SYS_SIZE]),
        opens(one(S_SYS, 0)).on(READ_FILE, 0, 1, &[0x10, MAGIC + 1, 0x100, 2, SYS_SIZE]),
        opens(one(S_SYS, 0)).on(READ_FILE, 0, 1, &[0x10, MAGIC, 0x101, 2, SYS_SIZE]),
        opens(one(S_SYS, 0)).on(READ_FILE, 0, 1, &[0x10, MAGIC, 0x100, 2, SYS_SIZE + 1]),
        // 30: CreateFileMappingA -1.
        opens(one(S_SYS, 0)).on(CREATE_MAPPING, 0, u32::MAX, &[]),
        // 31: CreateFileMappingA NULL: MapViewOfFile(NULL) fails.
        opens(one(S_SYS, 0))
            .on(CREATE_MAPPING, 0, 0, &[])
            .on(MAP_VIEW, 0, 0, &[]),
        // 32: operator new fails (the view stays mapped).
        opens(one(S_SYS, 0)).on(NEW, 0, 0, &[]),
        // 33: flags 0x400: (flags >> 2) & 0xffffff01 has a zero low byte.
        opens(one(S_SYS, 0x400)),
        // 34: the fourth node evicted (the walk goes on twice).
        missing(four(one(S_SYS, 0), 0, 1)).on(TIME, 0, 20000, &[]),
    ]
}

fn constructor_vectors() -> Vec<V> {
    // 0x11d80(base, count, size, path, write, keep, raw) on NEW_LIB, with
    // one library already in the list.
    let one = |path: u32, write: u32, keep: u32, raw: u32| {
        let v = base(0x11d80)
            .ecx(NEW_LIB)
            .mem(NEW_LIB, &Lcg(NEW_LIB).words(LIBRARY_BYTES as usize / 4))
            .block(NEW_LIB, LIBRARY_BYTES)
            .args(&[MAPPED, 2, SYS_SIZE, path, write, keep, raw])
            .on(MALLOC, 0, NAME, &[]);
        lib(v, 0, Some(b"other.lib"), 1, 0, 0, 0).set(RES_HEAD, node(0))
    };
    vec![
        // 0: an NRes library.
        one(S_SYS, 0, 0, 0),
        // 1, 2: raw, the name after the last '\' and without one.
        one(S_NESTED, 0, 0, 1),
        one(S_SYS, 1, 1, 1),
        // 3: raw, a name of 0x23 characters and more: cut, +0x53 = 0.
        one(S_LONG, 0, 0, 1),
        // 4: no path (niOpenResInMem): no name.
        one(0, 0, 0, 0),
        // 5: _strdup's _malloc fails: no name.
        one(S_SYS, 0, 0, 0).on(MALLOC, 0, 0, &[]),
        // 6: raw without a path: _strrchr faults at 0x2aa1c.
        one(0, 0, 0, 1),
        // 7: the flag bytes of wider words.
        one(S_SYS, 0x201, 0x100, 0x300),
    ]
}

fn release_vectors() -> Vec<V> {
    let one = |i: u32| base(0x12060).ecx(node(i));
    vec![
        // 0: count 2 -> 1.
        lib(one(0), 0, Some(b"sys.lib"), 2, 0, 0, 0).set(RES_HEAD, node(0)),
        // 1, 2: kept at count 1 -> 0 and 0 -> -1: the time stored only.
        lib(one(0), 0, Some(b"sys.lib"), 1, 1, 0, 0)
            .set(RES_HEAD, node(0))
            .on(TIME, 0, 777, &[]),
        lib(one(0), 0, Some(b"sys.lib"), 0, 1, 0, 0)
            .set(RES_HEAD, node(0))
            .on(TIME, 0, 778, &[]),
        // 3: the head without a name: unlinked and deleted, not unmapped.
        lib(one(0), 0, None, 1, 0, 0, 0).set(RES_HEAD, node(0)),
        // 4: the named head.
        lib(
            lib(one(0), 0, Some(b"sys.lib"), 1, 0, node(1), 0),
            1,
            Some(b"other.lib"),
            1,
            0,
            0,
            0,
        )
        .set(RES_HEAD, node(0)),
        // 5: the second node.
        lib(
            lib(one(1), 0, Some(b"other.lib"), 1, 0, node(1), 0),
            1,
            Some(b"sys.lib"),
            1,
            0,
            0,
            0,
        )
        .set(RES_HEAD, node(0)),
        // 6: the third node (the walk goes on once).
        lib(
            lib(
                lib(one(2), 0, Some(b"other.lib"), 1, 0, node(1), 0),
                1,
                Some(b"third.lib"),
                1,
                0,
                node(2),
                0,
            ),
            2,
            Some(b"sys.lib"),
            1,
            0,
            0,
            0,
        )
        .set(RES_HEAD, node(0)),
        // 7: not in the (empty) list: faults at 0x120b6.
        lib(one(0), 0, Some(b"sys.lib"), 1, 0, 0, 0),
        // 8: the fourth node, released for good (the walk goes on twice).
        four(one(3), 1, 0),
    ]
}

fn query_vectors() -> Vec<V> {
    let one = |id: u32| {
        base(0x120f0)
            .ecx(node(0))
            .edx(id)
            .args(&[OUT])
            .mem(OUT, &[0x5eed_0001])
            .block(OUT, 4)
    };
    vec![one(0x105), one(0), one(0x106)]
}

fn close_vectors() -> Vec<V> {
    vec![
        // 0: empty list.
        base(0x119f0),
        // 1: one named library, count 2.
        lib(base(0x119f0), 0, Some(b"sys.lib"), 2, 0, 0, 0).set(RES_HEAD, node(0)),
        // 2: a library without a name, then a named one.
        lib(
            lib(base(0x119f0), 0, None, 1, 1, node(1), 0),
            1,
            Some(b"other.lib"),
            1,
            0,
            0,
            0,
        )
        .set(RES_HEAD, node(0)),
    ]
}

fn get_res_path_vectors() -> Vec<V> {
    vec![
        // 0: the object exists: AddRef.
        path_object(base(0x11700), 1, &[], 0),
        // 1: made.
        base(0x11700).on(NEW, 0, PATH, &[]),
        // 2: operator new fails.
        base(0x11700).on(NEW, 0, 0, &[]),
    ]
}

fn set_paths_vectors() -> Vec<V> {
    let one = |count: u32, strings: &[u32]| {
        base(0x11800)
            .args(&[PATH, count, CALLER])
            .mem(CALLER, strings)
            .block(CALLER, 0x10)
            .on(NEW, 0, NEW_DIRS, &[])
            .on(NEW, 1, NEW_DIR1, &[])
            .on(NEW, 2, NEW_DIR2, &[])
    };
    vec![
        // 0: none before, none set.
        path_object(one(0, &[S_GAMES]), 1, &[], 0),
        // 1: two before, one set without a trailing '\'.
        path_object(one(1, &[S_GAMES]), 1, &[b"C:\\Old\\", b"D:\\Older\\"], 0x1f),
        // 2: none before, two set (with and without the '\').
        path_object(one(2, &[S_DATA, S_GAMES]), 1, &[], 0),
    ]
}

fn resolve_vectors() -> Vec<V> {
    let one = |path: u32| base(0x118d0).args(&[PATH, path]);
    let dirs: &[&[u8]] = &[b"C:\\Games\\", b"D:\\Parkan\\Data\\"];
    vec![
        // 0, 1: found as it is, in the buffer and in a new one.
        path_object(one(S_SYS), 1, &[], 0x1f).on(FILE_ATTRIBUTES, 0, ARCHIVE, &[]),
        path_object(one(S_SYS), 1, &[], 4)
            .on(FILE_ATTRIBUTES, 0, ARCHIVE, &[])
            .on(NEW, 0, NEW_BUF, &[]),
        // 2: not found, no directories.
        path_object(one(S_SYS), 1, &[], 0x1f)
            .on(FILE_ATTRIBUTES, 0, u32::MAX, &[])
            .on(LAST_ERROR, 0, 2, &[]),
        // 3: found in the first directory.
        path_object(one(S_SYS), 1, dirs, 0x1f)
            .on(FILE_ATTRIBUTES, 0, u32::MAX, &[])
            .on(FILE_ATTRIBUTES, 1, ARCHIVE, &[])
            .all(LAST_ERROR, 2, &[]),
        // 4: found in the second, the buffer grown for each.
        path_object(one(S_SYS), 1, dirs, 0xf)
            .on(FILE_ATTRIBUTES, 0, u32::MAX, &[])
            .on(FILE_ATTRIBUTES, 1, u32::MAX, &[])
            .on(FILE_ATTRIBUTES, 2, ARCHIVE, &[])
            .all(LAST_ERROR, 3, &[])
            .on(NEW, 0, NEW_BUF, &[])
            .on(NEW, 1, NEW_BUF2, &[]),
        // 5: found nowhere.
        path_object(one(S_SYS), 1, dirs, 0x1f)
            .all(FILE_ATTRIBUTES, u32::MAX, &[])
            .all(LAST_ERROR, 2, &[]),
        // 6: a read-only file is found (mode 4 asks no writing).
        path_object(one(S_SYS), 1, &[], 0x1f).on(FILE_ATTRIBUTES, 0, 0x21, &[]),
    ]
}

fn path_release_vectors() -> Vec<V> {
    let one = || base(0x11770).ecx(PATH);
    vec![
        // 0: count 2 -> 1.
        path_object(one(), 2, &[], 0x1f),
        // 1: the last reference, no directories, no buffer.
        path_object(one(), 1, &[], 0),
        // 2: the last reference, two directories and the buffer.
        path_object(one(), 1, &[b"C:\\Games\\", b"D:\\Data\\"], 0x1f),
    ]
}

fn add_ref_vectors() -> Vec<V> {
    vec![path_object(base(0xdac0).args(&[PATH]), 1, &[], 0)]
}

fn path_query_vectors() -> Vec<V> {
    let one = |id: u32| {
        base(0x117e0)
            .ecx(PATH)
            .edx(id)
            .args(&[OUT])
            .mem(OUT, &[0x5eed_0001])
            .block(OUT, 4)
    };
    vec![one(0x10b), one(0), one(0x10c)]
}

fn release_path_vectors() -> Vec<V> {
    vec![
        // 0: no object.
        base(0x11750),
        // 1: one reference.
        path_object(base(0x11750), 1, &[b"C:\\Games\\"], 0x1f),
        // 2: two references: Release twice.
        path_object(base(0x11750), 2, &[], 0),
    ]
}

/// An NRes file of `entries`: header, payloads, directory.
fn nres_file(entries: &[Entry]) -> Vec<u8> {
    let mut bytes = b"NRes".to_vec();
    bytes.extend([0; 12]);
    let mut offsets = Vec::new();
    for (k, &(_, _, size)) in entries.iter().enumerate() {
        offsets.push(bytes.len() as u32);
        bytes.extend((0..size).map(|i| (k as u32 * 0x31 + i) as u8));
        bytes.resize(bytes.len().div_ceil(8) * 8, 0);
    }
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by(|&l, &r| cmp_ascii_casefold(entries[l].0, entries[r].0));
    for (k, &(name, kind, size)) in entries.iter().enumerate() {
        let mut row = [0_u8; 64];
        row[0..4].copy_from_slice(&kind.to_le_bytes());
        row[4..8].copy_from_slice(&(k as u32 + 0x100).to_le_bytes());
        row[0xc..0x10].copy_from_slice(&size.to_le_bytes());
        row[0x14..0x14 + name.len()].copy_from_slice(name);
        row[0x38..0x3c].copy_from_slice(&offsets[k].to_le_bytes());
        row[0x3c..0x40].copy_from_slice(&(order[k] as u32).to_le_bytes());
        bytes.extend(row);
    }
    let total = bytes.len() as u32;
    bytes[4..8].copy_from_slice(&0x100_u32.to_le_bytes());
    bytes[8..12].copy_from_slice(&(entries.len() as u32).to_le_bytes());
    bytes[12..16].copy_from_slice(&total.to_le_bytes());
    bytes
}

/// The library at SLOT_LIB over the NRes file of `entries` at VIEW,
/// writable or not.
fn slot_library(rva: u32, write: u32, entries: &[Entry]) -> V {
    let file = nres_file(entries);
    let total = file.len() as u32;
    let count = entries.len() as u32;
    let mut words = Lcg(SLOT_LIB).words(LIBRARY_BYTES as usize / 4);
    words[0] = LIBRARY_VTABLE;
    words[1] = count;
    words[2] = VIEW;
    words[3] = VIEW + total - count * 0x40;
    words[4] = 0;
    words[5] = 1;
    words[0x5c / 4] = 0;
    words[0x64 / 4] = (words[0x64 / 4] & 0xffff_ff00) | write;
    base(rva)
        .mem(VIEW, &read_words(&file))
        .mem(SLOT_LIB, &words)
        .block(SLOT_LIB, LIBRARY_BYTES)
        .set(RES_HEAD, SLOT_LIB)
}

/// The library at SLOT_LIB over the five-entry file.
fn slot_base(rva: u32, write: u32) -> V {
    slot_library(rva, write, &ENTRIES)
}

fn find_vectors() -> Vec<V> {
    let one = |name: u32| slot_base(0x11e60, 0).args(&[SLOT_LIB, name]);
    vec![
        // 0: NULL name.
        one(0),
        // 1..5: every name (one in another case), found at each depth.
        one(S_PAL),
        one(S_BETA),
        one(S_ALPHA),
        one(S_ZETA),
        one(S_GAMMA),
        // 6..8: missing names, below every name, among them, and where
        // the search ends on one row.
        one(S_AAA),
        one(S_NONE),
        one(S_DELTA),
        // 9, 10: a one-entry file, the name found and missing.
        slot_library(0x11e60, 0, &ONE).args(&[SLOT_LIB, S_BETA]),
        slot_library(0x11e60, 0, &ONE).args(&[SLOT_LIB, S_ALPHA]),
        // 11: an empty file.
        slot_library(0x11e60, 0, &[]).args(&[SLOT_LIB, S_BETA]),
    ]
}

fn size_vectors() -> Vec<V> {
    let one = |index: u32| slot_base(0x11f50, 0).args(&[SLOT_LIB, index]);
    vec![one(0), one(4), one(5), one(u32::MAX)]
}

fn data_vectors() -> Vec<V> {
    let one = |index: u32, touch: u32| slot_base(0x11f80, 0).args(&[SLOT_LIB, index, touch]);
    vec![one(0, 0), one(3, 1), one(5, 0), one(u32::MAX, 1)]
}

fn type_vectors() -> Vec<V> {
    let one = |kind: u32| slot_base(0x11f20, 0).args(&[SLOT_LIB, kind]);
    vec![
        one(0x6c61_7050),
        one(2),
        one(5),
        one(7),
        // 4: an empty file.
        slot_library(0x11f20, 0, &[]).args(&[SLOT_LIB, 2]),
    ]
}

fn writable_vectors() -> Vec<V> {
    let one = |write: u32, index: u32, touch: u32| {
        slot_base(0x11fc0, write).args(&[SLOT_LIB, index, touch])
    };
    vec![
        one(1, 2, 0),
        one(1, 4, 1),
        one(0, 2, 0),
        one(1, 5, 0),
        one(1, u32::MAX, 0),
    ]
}

fn resfile_vectors(rva: u32) -> Vec<V> {
    match rva {
        0x11a70 => open_res_file_vectors(),
        0x11a80 => open_ex_vectors(),
        0x11d80 => constructor_vectors(),
        0x12060 => release_vectors(),
        0x120f0 => query_vectors(),
        0x119f0 => close_vectors(),
        0x11700 => get_res_path_vectors(),
        0x11800 => set_paths_vectors(),
        0x118d0 => resolve_vectors(),
        0x11770 => path_release_vectors(),
        0xdac0 => add_ref_vectors(),
        0x117e0 => path_query_vectors(),
        0x11750 => release_path_vectors(),
        0x11e60 => find_vectors(),
        0x11f50 => size_vectors(),
        0x11f80 => data_vectors(),
        0x11f20 => type_vectors(),
        0x11fc0 => writable_vectors(),
        _ => Vec::new(),
    }
}

#[test]
fn resfile_port_matches_captured_vectors() {
    let mut seen = 0;
    for &rva in &RESFILE_FUNCTIONS {
        let inputs = resfile_vectors(rva);
        let captured: Vec<_> = RESFILE_CAPTURED.iter().filter(|c| c.0 == rva).collect();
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
            resfile_check(rva, index, &run_resfile(&inputs[index]), &expected, hash);
            seen += 1;
        }
    }
    assert_eq!(seen, RESFILE_CAPTURED.len());
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn resfile_captured_matches_original() {
    let print = std::env::var_os("FPARKAN_PRINT_CAPTURED").is_some();
    for &rva in &RESFILE_FUNCTIONS {
        let inputs = resfile_vectors(rva);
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
            let captured = RESFILE_CAPTURED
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

/// Port against the original directly, without `RESFILE_CAPTURED`; prints
/// every difference (`FPARKAN_RVA=11a80` limits it to one function).
#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn resfile_port_against_original() {
    let only = std::env::var("FPARKAN_RVA")
        .ok()
        .map(|s| u32::from_str_radix(&s, 16).unwrap());
    let mut failed = Vec::new();
    for &rva in RESFILE_FUNCTIONS
        .iter()
        .filter(|&&rva| only.is_none_or(|o| o == rva))
    {
        let inputs = resfile_vectors(rva);
        let ports: Vec<_> = inputs.iter().map(run_resfile).collect();
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_results("Ngi32.dll", rva, MEMORY, "ngiconstruct", &packets);
        for (index, (eax, output)) in results.iter().enumerate() {
            let mut original = read_words(output);
            original[EAX] = *eax;
            let diff = resfile_differences(rva, &ports[index], &original);
            let log_differs = log_hash(&ports[index].0) != log_hash(&original);
            if !diff.is_empty() || log_differs {
                println!(
                    "RVA {rva:#x}, vector {index}: {} words differ, log {}",
                    diff.len(),
                    if log_differs { "differs" } else { "same" }
                );
                for (at, p, o) in diff.iter().take(20) {
                    println!("  word {at}: port {p:#x}, original {o:#x}");
                }
                if log_differs {
                    let port = &ports[index].0;
                    let p = &port[LOG..LOG + port[LOG_USED] as usize];
                    let o = &original[LOG..LOG + original[LOG_USED] as usize];
                    println!("  port log     {p:x?}");
                    println!("  original log {o:x?}");
                }
                failed.push((rva, index));
            }
        }
    }
    assert!(failed.is_empty(), "differences: {failed:?}");
}

/// (rva, vector, EAX, log hash, changed words below the log).
const RESFILE_CAPTURED: &[Captured] = &[
    (
        0x11a70,
        0,
        0x3e001800,
        0x290bb7747d6b4bd0,
        &[
            (37, 1, 0x9),
            (38, 1, 0x5d),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 17, 0xbaadf00d),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0000),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11a80,
        0,
        0x3e001800,
        0x290bb7747d6b4bd0,
        &[
            (37, 1, 0x9),
            (38, 1, 0x5d),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 17, 0xbaadf00d),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0000),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11a80,
        1,
        0x0,
        0x6fc0eaf27a7c9dce,
        &[(37, 1, 0x1), (38, 1, 0xc)],
    ),
    (
        0x11a80,
        2,
        0x0,
        0x061166f43946f045,
        &[(37, 1, 0x1), (38, 1, 0xc)],
    ),
    (
        0x11a80,
        3,
        0x3e001800,
        0xa55a32540cb4ffa3,
        &[
            (37, 1, 0xa),
            (38, 1, 0x69),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 17, 0xbaadf00d),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0000),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
            (6976, 1, 0x2e737973),
            (6977, 1, 0x62696c),
        ],
    ),
    (
        0x11a80,
        4,
        0x0,
        0x535cbf5147f7559e,
        &[(37, 1, 0x2), (38, 1, 0x16)],
    ),
    (0x11a80, 5, 0x0, 0xcbf29ce484222325, &[]),
    (0x11a80, 6, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x11a9c)]),
    (
        0x11a80,
        7,
        0x0,
        0x0d046d9528198bbf,
        &[(37, 1, 0x1), (38, 1, 0xc)],
    ),
    (
        0x11a80,
        8,
        0x3e001300,
        0xcbf29ce484222325,
        &[(6597, 1, 0x2)],
    ),
    (
        0x11a80,
        9,
        0x3e001380,
        0xcbf29ce484222325,
        &[(6629, 1, 0x4)],
    ),
    (
        0x11a80,
        10,
        0x0,
        0x0d046d9528198bbf,
        &[(37, 1, 0x1), (38, 1, 0xc)],
    ),
    (
        0x11a80,
        11,
        0x0,
        0x0d046d9528198bbf,
        &[(37, 1, 0x1), (38, 1, 0xc)],
    ),
    (
        0x11a80,
        12,
        0x0,
        0x4f470e5c36df1d87,
        &[(37, 1, 0x2), (38, 1, 0x16)],
    ),
    (
        0x11a80,
        13,
        0x0,
        0xe0bdb9a14e678bda,
        &[(37, 1, 0x5), (38, 1, 0x34), (44, 1, 0x0)],
    ),
    (
        0x11a80,
        14,
        0x0,
        0x4f470e5c36df1d87,
        &[(37, 1, 0x2), (38, 1, 0x16)],
    ),
    (
        0x11a80,
        15,
        0x0,
        0x0203179c70575221,
        &[(37, 1, 0x5), (38, 1, 0x34), (6615, 1, 0x0)],
    ),
    (
        0x11a80,
        16,
        0x0,
        0x958f97a8a46f9d15,
        &[(37, 1, 0x5), (38, 1, 0x34), (6647, 1, 0x0)],
    ),
    (
        0x11a80,
        17,
        0x0,
        0x7c35f34480cd0381,
        &[(37, 1, 0x3), (38, 1, 0x20), (44, 1, 0x0)],
    ),
    (
        0x11a80,
        18,
        0x3e001800,
        0x23cf995bcea1f349,
        &[
            (37, 1, 0x9),
            (38, 1, 0x5d),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 17, 0xbaadf00d),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0000),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11a80,
        19,
        0x3e001800,
        0x4a9714f92e8f0068,
        &[
            (37, 1, 0x9),
            (38, 1, 0x5d),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 17, 0xbaadf00d),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0001),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11a80,
        20,
        0x3e001800,
        0x539982e820b9c2e9,
        &[
            (37, 1, 0x9),
            (38, 1, 0x5d),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 17, 0xbaadf00d),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0001),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11a80,
        21,
        0x3e001800,
        0x70d18d91f7273acc,
        &[
            (37, 1, 0x9),
            (38, 1, 0x5d),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 17, 0xbaadf00d),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0100),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11a80,
        22,
        0x0,
        0x0d046d9528198bbf,
        &[(37, 1, 0x1), (38, 1, 0xc)],
    ),
    (
        0x11a80,
        23,
        0x3e001800,
        0x625e74f025dacf84,
        &[
            (37, 1, 0x8),
            (38, 1, 0x52),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x1),
            (6914, 1, 0x40000000),
            (6915, 1, 0x3e00181c),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 1, 0xbaadf00d),
            (6919, 1, 0x656c6946),
            (6922, 1, 0x158d0),
            (6923, 1, 0x1),
            (6924, 1, 0x2e737973),
            (6925, 1, 0x62696c),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0000),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11a80,
        24,
        0x3e001800,
        0xa49e0048b6d7f422,
        &[
            (37, 1, 0x8),
            (38, 1, 0x54),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x1),
            (6914, 1, 0x40000000),
            (6915, 1, 0x3e00181c),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 1, 0xbaadf00d),
            (6919, 1, 0x656c6946),
            (6922, 1, 0x158d0),
            (6923, 1, 0x1),
            (6924, 1, 0x656d616e),
            (6925, 1, 0x62696c2e),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0100),
            (6944, 1, 0x5c625c61),
            (6945, 1, 0x656d616e),
            (6946, 1, 0x62696c2e),
            (6947, 1, 0xbaadf000),
        ],
    ),
    (
        0x11a80,
        25,
        0x0,
        0xc1331eaf0df884c3,
        &[(37, 1, 0x4), (38, 1, 0x2b)],
    ),
    (
        0x11a80,
        26,
        0x0,
        0xc1331eaf0df884c3,
        &[(37, 1, 0x4), (38, 1, 0x2b)],
    ),
    (
        0x11a80,
        27,
        0x0,
        0xc1331eaf0df884c3,
        &[(37, 1, 0x4), (38, 1, 0x2b)],
    ),
    (
        0x11a80,
        28,
        0x0,
        0xc1331eaf0df884c3,
        &[(37, 1, 0x4), (38, 1, 0x2b)],
    ),
    (
        0x11a80,
        29,
        0x0,
        0xc1331eaf0df884c3,
        &[(37, 1, 0x4), (38, 1, 0x2b)],
    ),
    (
        0x11a80,
        30,
        0x0,
        0xfc8661e3ce393e84,
        &[(37, 1, 0x5), (38, 1, 0x35)],
    ),
    (
        0x11a80,
        31,
        0x0,
        0xc8f25a9b538da578,
        &[(37, 1, 0x7), (38, 1, 0x49)],
    ),
    (
        0x11a80,
        32,
        0x0,
        0x3c38e7da507e5256,
        &[(37, 1, 0x8), (38, 1, 0x53)],
    ),
    (
        0x11a80,
        33,
        0x3e001800,
        0x7767e9c0e089dafc,
        &[
            (37, 1, 0x9),
            (38, 1, 0x5d),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6918, 17, 0xbaadf00d),
            (6936, 1, 0xbaadf00d),
            (6937, 1, 0xbaad0000),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11a80,
        34,
        0x0,
        0x238ca2acf390b11e,
        &[(37, 1, 0x5), (38, 1, 0x34), (6679, 1, 0x0)],
    ),
    (
        0x11d80,
        0,
        0x3e001800,
        0x1bf71aaacdface77,
        &[
            (37, 1, 0x1),
            (38, 1, 0xa),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6935, 1, 0x3e001300),
            (6937, 1, 0xeeb40000),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11d80,
        1,
        0x3e001800,
        0x013b9c299f2b8bf2,
        &[
            (37, 1, 0x1),
            (38, 1, 0xa),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x3e00181c),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6919, 1, 0x656c6946),
            (6920, 2, 0x0),
            (6922, 1, 0x158d0),
            (6923, 1, 0x1),
            (6924, 1, 0x656d616e),
            (6925, 1, 0x62696c2e),
            (6926, 9, 0x0),
            (6935, 1, 0x3e001300),
            (6937, 1, 0xeeb40000),
            (6944, 1, 0x5c625c61),
            (6945, 1, 0x656d616e),
            (6946, 1, 0x62696c2e),
            (6947, 1, 0xbaadf000),
        ],
    ),
    (
        0x11d80,
        2,
        0x3e001800,
        0x1bf71aaacdface77,
        &[
            (37, 1, 0x1),
            (38, 1, 0xa),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x3e00181c),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6919, 1, 0x656c6946),
            (6920, 2, 0x0),
            (6922, 1, 0x158d0),
            (6923, 1, 0x1),
            (6924, 1, 0x2e737973),
            (6925, 1, 0x62696c),
            (6926, 9, 0x0),
            (6935, 1, 0x3e001300),
            (6937, 1, 0xeeb40101),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (
        0x11d80,
        3,
        0x3e001800,
        0x56253f5540637bd2,
        &[
            (37, 1, 0x1),
            (38, 1, 0xa),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x3e00181c),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6919, 1, 0x656c6946),
            (6920, 2, 0x0),
            (6922, 1, 0x158d0),
            (6923, 1, 0x1),
            (6924, 1, 0x72657661),
            (6925, 2, 0x72657679),
            (6927, 1, 0x6e6f6c79),
            (6928, 1, 0x73657267),
            (6929, 1, 0x6372756f),
            (6930, 1, 0x6d616e65),
            (6931, 1, 0x31305f65),
            (6932, 1, 0x343332),
            (6933, 2, 0x0),
            (6935, 1, 0x3e001300),
            (6937, 1, 0xeeb40000),
            (6944, 1, 0x72657661),
            (6945, 2, 0x72657679),
            (6947, 1, 0x6e6f6c79),
            (6948, 1, 0x73657267),
            (6949, 1, 0x6372756f),
            (6950, 1, 0x6d616e65),
            (6951, 1, 0x31305f65),
            (6952, 1, 0x35343332),
            (6953, 1, 0x39383736),
            (6954, 1, 0x62696c2e),
            (6955, 1, 0xbaadf000),
        ],
    ),
    (
        0x11d80,
        4,
        0x3e001800,
        0xcbf29ce484222325,
        &[
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x0),
            (6917, 1, 0x1),
            (6935, 1, 0x3e001300),
            (6937, 1, 0xeeb40000),
        ],
    ),
    (
        0x11d80,
        5,
        0x3e001800,
        0x1bf71aaacdface77,
        &[
            (37, 1, 0x1),
            (38, 1, 0xa),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x0),
            (6917, 1, 0x1),
            (6935, 1, 0x3e001300),
            (6937, 1, 0xeeb40000),
        ],
    ),
    (
        0x11d80,
        6,
        0x0,
        0xcbf29ce484222325,
        &[
            (12, 1, 0x2aa1c),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x3e00181c),
            (6916, 1, 0x0),
            (6917, 1, 0x1),
            (6919, 1, 0x656c6946),
            (6920, 2, 0x0),
            (6922, 1, 0x158d0),
            (6923, 1, 0x1),
            (6932, 1, 0x339e13),
            (6933, 3, 0x0),
            (6937, 1, 0xeeb40000),
        ],
    ),
    (
        0x11d80,
        7,
        0x3e001800,
        0x1bf71aaacdface77,
        &[
            (37, 1, 0x1),
            (38, 1, 0xa),
            (44, 1, 0x3e001800),
            (6912, 1, 0x100318bc),
            (6913, 1, 0x2),
            (6914, 1, 0x40000000),
            (6915, 1, 0x40015850),
            (6916, 1, 0x3e001880),
            (6917, 1, 0x1),
            (6935, 1, 0x3e001300),
            (6937, 1, 0xeeb40001),
            (6944, 1, 0x2e737973),
            (6945, 1, 0x62696c),
        ],
    ),
    (0x12060, 0, 0x1, 0xcbf29ce484222325, &[(6597, 1, 0x1)]),
    (
        0x12060,
        1,
        0x0,
        0x70692a13c073ceed,
        &[(37, 1, 0x1), (38, 1, 0xa), (6597, 1, 0x0), (6598, 1, 0x309)],
    ),
    (
        0x12060,
        2,
        0xffffffff,
        0x70692a13c073ceed,
        &[
            (37, 1, 0x1),
            (38, 1, 0xa),
            (6597, 1, 0xffffffff),
            (6598, 1, 0x30a),
        ],
    ),
    (
        0x12060,
        3,
        0x0,
        0x24ee157d5cbe92fb,
        &[(37, 1, 0x2), (38, 1, 0x14), (44, 1, 0x0), (6597, 1, 0x0)],
    ),
    (
        0x12060,
        4,
        0x0,
        0xd61690da85a101ec,
        &[
            (37, 1, 0x4),
            (38, 1, 0x28),
            (44, 1, 0x3e001380),
            (6597, 1, 0x0),
            (6615, 1, 0x0),
        ],
    ),
    (
        0x12060,
        5,
        0x0,
        0x9b45c7272a635a5b,
        &[(37, 1, 0x4), (38, 1, 0x28), (6615, 1, 0x0), (6629, 1, 0x0)],
    ),
    (
        0x12060,
        6,
        0x0,
        0x7d2b14ab01ee8e9f,
        &[(37, 1, 0x4), (38, 1, 0x28), (6647, 1, 0x0), (6661, 1, 0x0)],
    ),
    (
        0x12060,
        7,
        0x0,
        0xa63230705d02f346,
        &[
            (12, 1, 0x120b6),
            (37, 1, 0x3),
            (38, 1, 0x1e),
            (6597, 1, 0x0),
        ],
    ),
    (
        0x12060,
        8,
        0x0,
        0x13600a4e2a450da0,
        &[(37, 1, 0x4), (38, 1, 0x28), (6679, 1, 0x0), (6693, 1, 0x0)],
    ),
    (
        0x120f0,
        0,
        0x1,
        0xcbf29ce484222325,
        &[(7296, 1, 0x3e001300)],
    ),
    (
        0x120f0,
        1,
        0x1,
        0xcbf29ce484222325,
        &[(7296, 1, 0x3e001300)],
    ),
    (0x120f0, 2, 0x0, 0xcbf29ce484222325, &[]),
    (0x119f0, 0, 0x0, 0xcbf29ce484222325, &[]),
    (
        0x119f0,
        1,
        0x0,
        0x64d9929b03575ed4,
        &[(37, 1, 0x3), (38, 1, 0x1e), (44, 1, 0x0)],
    ),
    (
        0x119f0,
        2,
        0x0,
        0x4c66fd710b0bd5a5,
        &[(37, 1, 0x4), (38, 1, 0x28), (44, 1, 0x0), (6615, 1, 0x0)],
    ),
    (
        0x11700,
        0,
        0x3e001200,
        0xcbf29ce484222325,
        &[(6529, 1, 0x2)],
    ),
    (
        0x11700,
        1,
        0x3e001200,
        0x0684ccf0be2e6b77,
        &[
            (37, 1, 0x1),
            (38, 1, 0xa),
            (43, 1, 0x3e001200),
            (6528, 1, 0x100318a8),
            (6529, 1, 0x1),
        ],
    ),
    (
        0x11700,
        2,
        0x0,
        0x0684ccf0be2e6b77,
        &[(37, 1, 0x1), (38, 1, 0xa)],
    ),
    (
        0x11800,
        0,
        0x0,
        0x76b20f9bed39a96c,
        &[(37, 1, 0x1), (38, 1, 0xa)],
    ),
    (
        0x11800,
        1,
        0x1,
        0xba27bb9e61260e12,
        &[
            (37, 1, 0x5),
            (38, 1, 0x32),
            (6530, 1, 0x1),
            (6531, 1, 0x3e001d00),
            (7232, 1, 0x3e001d40),
            (7233, 1, 0x10),
            (7248, 1, 0x475c3a43),
            (7249, 1, 0x73656d61),
            (7250, 1, 0x7261505c),
            (7251, 1, 0x5c6e616b),
            (7252, 1, 0xbaadf000),
        ],
    ),
    (
        0x11800,
        2,
        0x2,
        0xabee1e400148e2c6,
        &[
            (37, 1, 0x4),
            (38, 1, 0x28),
            (6530, 1, 0x2),
            (6531, 1, 0x3e001d00),
            (7232, 1, 0x3e001d40),
            (7233, 1, 0xf),
            (7234, 1, 0x3e001d80),
            (7235, 1, 0x10),
            (7248, 1, 0x505c3a44),
            (7249, 1, 0x616b7261),
            (7250, 1, 0x61445c6e),
            (7251, 1, 0x5c6174),
            (7252, 1, 0xbaadf000),
            (7264, 1, 0x475c3a43),
            (7265, 1, 0x73656d61),
            (7266, 1, 0x7261505c),
            (7267, 1, 0x5c6e616b),
            (7268, 1, 0xbaadf000),
        ],
    ),
    (
        0x118d0,
        0,
        0x3e001900,
        0x0f0a8bd513ee289e,
        &[
            (37, 1, 0x1),
            (38, 1, 0xc),
            (6976, 1, 0x2e737973),
            (6977, 1, 0x62696c),
        ],
    ),
    (
        0x118d0,
        1,
        0x3e001a00,
        0x1e18ce14daf8c630,
        &[
            (37, 1, 0x3),
            (38, 1, 0x20),
            (6532, 1, 0x3e001a00),
            (6533, 1, 0x7),
            (7040, 1, 0x2e737973),
            (7041, 1, 0x62696c),
        ],
    ),
    (
        0x118d0,
        2,
        0x0,
        0x535cbf5147f7559e,
        &[(37, 1, 0x2), (38, 1, 0x16)],
    ),
    (
        0x118d0,
        3,
        0x3e001900,
        0x469d522797a5b120,
        &[
            (37, 1, 0x3),
            (38, 1, 0x25),
            (6976, 1, 0x475c3a43),
            (6977, 1, 0x73656d61),
            (6978, 1, 0x7379735c),
            (6979, 1, 0x62696c2e),
            (6980, 1, 0x4aa3fa00),
        ],
    ),
    (
        0x118d0,
        4,
        0x3e001a80,
        0xd003c931840447cf,
        &[
            (37, 1, 0x9),
            (38, 1, 0x67),
            (6532, 1, 0x3e001a80),
            (6533, 1, 0x16),
            (7040, 1, 0x475c3a43),
            (7041, 1, 0x73656d61),
            (7042, 1, 0x7379735c),
            (7043, 1, 0x62696c2e),
            (7044, 1, 0xbaadf000),
            (7072, 1, 0x505c3a44),
            (7073, 1, 0x616b7261),
            (7074, 1, 0x61445c6e),
            (7075, 1, 0x735c6174),
            (7076, 1, 0x6c2e7379),
            (7077, 1, 0xba006269),
        ],
    ),
    (
        0x118d0,
        5,
        0x0,
        0xe9e29af4e378486c,
        &[
            (37, 1, 0x6),
            (38, 1, 0x49),
            (6976, 1, 0x505c3a44),
            (6977, 1, 0x616b7261),
            (6978, 1, 0x61445c6e),
            (6979, 1, 0x735c6174),
            (6980, 1, 0x6c2e7379),
            (6981, 1, 0xc6006269),
        ],
    ),
    (
        0x118d0,
        6,
        0x3e001900,
        0x0f0a8bd513ee289e,
        &[
            (37, 1, 0x1),
            (38, 1, 0xc),
            (6976, 1, 0x2e737973),
            (6977, 1, 0x62696c),
        ],
    ),
    (0x11770, 0, 0x1, 0xcbf29ce484222325, &[(6529, 1, 0x1)]),
    (
        0x11770,
        1,
        0x0,
        0xb152b89de9ac4ea8,
        &[(37, 1, 0x3), (38, 1, 0x1e), (43, 1, 0x0), (6529, 1, 0x0)],
    ),
    (
        0x11770,
        2,
        0x0,
        0x21b9cbda4296ada6,
        &[
            (37, 1, 0x5),
            (38, 1, 0x32),
            (43, 1, 0x0),
            (6529, 1, 0x0),
            (6531, 3, 0x0),
        ],
    ),
    (0xdac0, 0, 0x2, 0xcbf29ce484222325, &[(6529, 1, 0x2)]),
    (
        0x117e0,
        0,
        0x1,
        0xcbf29ce484222325,
        &[(7296, 1, 0x3e001200)],
    ),
    (
        0x117e0,
        1,
        0x1,
        0xcbf29ce484222325,
        &[(7296, 1, 0x3e001200)],
    ),
    (0x117e0, 2, 0x0, 0xcbf29ce484222325, &[]),
    (0x11750, 0, 0x0, 0xcbf29ce484222325, &[]),
    (
        0x11750,
        1,
        0x0,
        0xc881710eb5e59544,
        &[
            (37, 1, 0x4),
            (38, 1, 0x28),
            (43, 1, 0x0),
            (6529, 1, 0x0),
            (6531, 3, 0x0),
        ],
    ),
    (
        0x11750,
        2,
        0x0,
        0xb152b89de9ac4ea8,
        &[(37, 1, 0x3), (38, 1, 0x1e), (43, 1, 0x0), (6529, 1, 0x0)],
    ),
    (0x11e60, 0, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11e60, 1, 0x0, 0xcbf29ce484222325, &[]),
    (0x11e60, 2, 0x3, 0xcbf29ce484222325, &[]),
    (0x11e60, 3, 0x1, 0xcbf29ce484222325, &[]),
    (0x11e60, 4, 0x2, 0xcbf29ce484222325, &[]),
    (0x11e60, 5, 0x4, 0xcbf29ce484222325, &[]),
    (0x11e60, 6, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11e60, 7, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11e60, 8, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11e60, 9, 0x0, 0xcbf29ce484222325, &[]),
    (0x11e60, 10, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11e60, 11, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11f50, 0, 0x20, 0xcbf29ce484222325, &[]),
    (0x11f50, 1, 0xc, 0xcbf29ce484222325, &[]),
    (0x11f50, 2, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11f50, 3, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11f80, 0, 0x3e000010, 0xcbf29ce484222325, &[]),
    (0x11f80, 1, 0x3e000058, 0xcbf29ce484222325, &[]),
    (0x11f80, 2, 0x0, 0xcbf29ce484222325, &[]),
    (0x11f80, 3, 0x0, 0xcbf29ce484222325, &[]),
    (0x11f20, 0, 0x0, 0xcbf29ce484222325, &[]),
    (0x11f20, 1, 0x1, 0xcbf29ce484222325, &[]),
    (0x11f20, 2, 0x4, 0xcbf29ce484222325, &[]),
    (0x11f20, 3, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11f20, 4, 0xffffffff, 0xcbf29ce484222325, &[]),
    (0x11fc0, 0, 0x3e000040, 0xcbf29ce484222325, &[]),
    (0x11fc0, 1, 0x3e000060, 0xcbf29ce484222325, &[]),
    (0x11fc0, 2, 0x0, 0xcbf29ce484222325, &[]),
    (0x11fc0, 3, 0x0, 0xcbf29ce484222325, &[]),
    (0x11fc0, 4, 0x0, 0xcbf29ce484222325, &[]),
];
