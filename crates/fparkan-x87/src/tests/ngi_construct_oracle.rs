//! Ngi32.dll renderer creation, construction and release against the
//! original, harness ABI `ngiconstruct` (tools/oracle/ngi_construct.inl):
//! the registry read 0x2b70, the aligned block 0x2a10 / 0x2b50,
//! niGetD3DDriverAmount 0x4b60, the DirectDrawEnumerateExA callback 0x4c70,
//! niCreate3DRender 0x5660, the constructor 0x5e10 and its steps 0x6620,
//! 0x8c50, 0x8e70, 0x9010, 0x6940, 0x6be0, Release 0x7d80, the destructor
//! body 0x6580 and the device teardown 0x9160.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The harness commits a 0x8000-byte arena at 0x3e000000 for records, mode
//! nodes, the renderer and the blocks the scripted allocators return, and
//! puts the fake COM objects at 0x3f000000 + kind * 0x100 + index * 0x10
//! (kinds: 1 IDirectDraw7, 2 IDirect3D7, 3 IDirect3DDevice7,
//! 4 IDirectDrawSurface7, 5 IDirectDrawClipper, 6 texture, 7 vertex buffer).
//! Every outside call (COM slot, Win32 import, CRT allocator, the
//! DirectDraw entry points in .data) appends a row `{key, this, seven
//! argument words, payload length, payload}` and is answered from the
//! script; the fake adapter below logs and answers the port's calls the same
//! way, so one comparison of the whole packet checks the outside calls with
//! their arguments and pointed-to data, the .data words, the arena (heap
//! blocks), EAX, MXCSR and the x87 state.
//!
//! A vector that faults (an access violation in the original, a panic with
//! an RVA in the port) or ends in ExitProcess compares the fault RVA, the
//! exit, the log and the .data, arena and renderer words written before
//! the stop; only EAX, MXCSR and the x87 state are left out, because the
//! harness returns them only from a call that returned.
//!
//! The vectors take every conditional jump of the sixteen functions both
//! ways in the original (checked by single-stepping the original over all
//! vectors), except directions no input reaches without an earlier fault:
//! 0x2b12 JNZ taken (0x2abe has just stored 0 to .data 0x3a384 and only
//! imports run in between); 0x4ce3 and 0x4d41 JZ taken (IDirectDraw7 was
//! dereferenced at 0x4cd3 just before and .data 0x3a480 is not written
//! since); 0x4ffd JZ taken (a null IDirect3D7 faults in EnumDevices at
//! 0x4e7f) and 0x5010 JZ taken (a null IDirectDraw7 faults in GetCaps at
//! 0x4e4a / 0x4e55); 0x569e and 0x5704 JNZ taken (the same list word
//! re-read after GetActiveWindow only); 0x8e0f JZ taken (a null clipper
//! faults in SetHWnd at 0x8deb); 0x8f83 JZ taken (the device was
//! dereferenced at 0x8f3b); 0x91fc JZ taken (repeats 0x91ed on EDI and EBX,
//! which the stdcall DeleteAttachedSurface preserves).
//!
//! `CAPTURED` holds the original's EAX and the packet words it changed. The
//! normal test runs the port on every vector and compares; the ignored test
//! re-runs the original and checks `CAPTURED` (set `FPARKAN_PRINT_CAPTURED=1`
//! to print fresh rows instead). Vectors in `KNOWN_MISMATCHES` are ones where
//! the port does not do what the original does; the normal test asserts that
//! they still differ, so a fix shows up. The log is kept as a hash; on a
//! mismatch run `construct_port_against_original` for the words.

use crate::ngi32::resource::ResourceLists;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::{
    ngi32::construct::{
        aligned_free_2b50, aligned_malloc_2a10, create_device_8e70, create_surfaces_8c50,
        create_z_buffer_9010, read_registry_2b70, set_viewport_6620, CtorCom, CtorData,
        EnumTextureFormat, EnumZFormat, PixelFormat, MATRIX_DIFFERS_SSE,
    },
    ngi32::create::{
        construct_5e10, create_3d_render_5660, destroy_6580, load_renderer, release_7d80,
        release_device_9160, store_renderer, RENDERER_BYTES, RENDERER_VTABLE,
    },
    ngi32::driver::{
        enum_driver_4c70, get_d3d_driver_amount_4b60, Caps, DeviceDesc, DriverCom, Drivers,
        EnumDevice, EnumDriverA, EnumDriverEx, EnumMode, Heap, Identifier, SurfaceDesc, HAL_DEVICE,
        HARDWARE_FILTER, SOFTWARE_FILTER, TNL_HAL_DEVICE,
    },
    ngi32::render::{Globals, Renderer},
    ngi32::technique::{resync_states_6be0, select_techniques_6940},
    oracle::original_results,
    X87Stack,
};

// The pixel copiers and the palette object, on the same ABI.
#[path = "ngi_resource_oracle.rs"]
mod resource;

// The texture objects, on the same ABI.
#[path = "ngi_texture_object_oracle.rs"]
mod texture_object;

// The renderer's SetView and the camera basis, on the same ABI.
#[path = "ngi_view_oracle.rs"]
mod view;

// The vertex buffer object, on the same ABI.
#[path = "ngi_vertex_buffer_oracle.rs"]
mod vertex_buffer;

// The renderer's draw slot +0x48, on the same ABI.
#[path = "ngi_draw_vb_oracle.rs"]
mod draw_vb;

// The font object, on the same ABI.
#[path = "ngi_font_object_oracle.rs"]
mod font_object;

// The resource libraries and the resource path, on the same ABI.
#[path = "ngi_resfile_oracle.rs"]
mod resfile;

const FUNCTIONS: [u32; 16] = [
    0x2b50, 0x2a10, 0x2b70, 0x6620, 0x8c50, 0x9010, 0x8e70, 0x6940, 0x6be0, 0x9160, 0x6580, 0x7d80,
    0x4c70, 0x4b60, 0x5e10, 0x5660,
];
const MEMORY: u32 = 0x3a058;

// Packet layout, in words (see ngi_construct.inl).
const WORDS: usize = 46336;
const RVA: usize = 0;
const ECX: usize = 1;
const EDX: usize = 2;
const ARGS: usize = 3;
const EAX: usize = 11;
const FAULT: usize = 12;
const CONTROL: usize = 13;
const STATUS: usize = 14;
const TAGS: usize = 15;
const ST: usize = 16;
const MXCSR: usize = 36;
const CALLS: usize = 37;
const LOG_USED: usize = 38;
const ARENA_WORD: usize = 39;
const DUMP: usize = 40;
const EXITED: usize = 41;
const EXIT_CODE: usize = 42;
const DATA: usize = 64;
const SELECTED: usize = 338;
const USE_FIRST: usize = 339;
const FORMATS: usize = 340;
const LISTS: usize = 493;
const DESCRIPTORS: usize = 2693;
const FILTERS: usize = 2913;
const RS: usize = 2949;
const TSS: usize = 3109;
const RS_FAIL: usize = 3309;
const TSS_FAIL: usize = 3314;
const SCRIPT: usize = 3328;
const SCRIPT_WORDS: usize = 2048;
const MEMORY_WORDS: usize = 5376;
const LOG: usize = 13568;
const LOG_WORDS: usize = 32768;
const HEADER: usize = 10;

const ARENA: u32 = 0x3e00_0000;
const ARENA_BYTES: u32 = 0x8000;
const OBJECTS: u32 = 0x3f00_0000;
const ENUM_GUID: u32 = OBJECTS + 0xf00;
const INVALID_CALL: u32 = 0x8876_086c;
const E_FAIL: u32 = 0x8000_4005;

// Object kinds.
const DRAW: u32 = 1;
const D3D: u32 = 2;
const DEVICE: u32 = 3;
const SURFACE: u32 = 4;
const CLIPPER: u32 = 5;
const TEXTURE: u32 = 6;
const BUFFER: u32 = 7;

// Row keys of the imports, the DirectDraw entry points and the CRT.
const REG_OPEN: u32 = 0x31000;
const REG_QUERY: u32 = 0x31004;
const REG_CLOSE: u32 = 0x31008;
const DEVICE_CAPS: u32 = 0x31014;
const CLOSE_HANDLE: u32 = 0x31038;
const WRITE_FILE: u32 = 0x3103c;
const CREATE_FILE: u32 = 0x31040;
const EXIT_PROCESS: u32 = 0x31044;
const FREE_LIBRARY: u32 = 0x31048;
const MESSAGE_BOX: u32 = 0x31140;
const CLIENT_RECT: u32 = 0x31144;
const ACTIVE_WINDOW: u32 = 0x31150;
const WSPRINTF: u32 = 0x31154;
const METRICS: u32 = 0x31158;
const GET_DC: u32 = 0x3115c;
const RELEASE_DC: u32 = 0x31160;
const CREATE_EX: u32 = 0x3a370;
const ENUMERATE_A: u32 = 0x3a374;
const ENUMERATE_EX: u32 = 0x3a378;
const MALLOC: u32 = 0x2a795;
const FREE: u32 = 0x2a847;
const NEW: u32 = 0x2a8b0;
const DELETE: u32 = 0x2a78a;

const fn key(kind: u32, offset: u32) -> u32 {
    kind * 0x1000 + offset
}

const fn obj(kind: u32, index: u32) -> u32 {
    OBJECTS + kind * 0x100 + index * 0x10
}

/// Packet word of the .data dword at `rva` (0x3a058..0x3a4a0).
const fn d(rva: u32) -> usize {
    DATA + ((rva - MEMORY) / 4) as usize
}

const G_RENDERER: usize = d(0x3a460);
const G_HRESULT: usize = d(0x3a464);
const G_CHIPS: usize = d(0x3a468);
const G_SOFTWARE: usize = d(0x3a470);
const G_HARDWARE: usize = d(0x3a474);
const G_DRIVER: usize = d(0x3a478);
const G_COUNT: usize = d(0x3a47c);
const G_DRAW: usize = d(0x3a480);
const G_FILTER: usize = d(0x3a484);
const G_DEVICE: usize = d(0x3a488);
const G_MODES: usize = d(0x3a498);
const G_WINDOW: usize = d(0x3a49c);

// Arena layout of the vectors.
const THIS: u32 = ARENA;
const RECORD: u32 = ARENA + 0x1000;
const RECORD2: u32 = ARENA + 0x1600;
const RECORD3: u32 = ARENA + 0x1c00;
const NEW_RENDERER: u32 = ARENA + 0x2400;
const ALIGNED: u32 = ARENA + 0x3000;
const MODES: u32 = ARENA + 0x3900;
const STRINGS: u32 = ARENA + 0x3e00;
const NEW_RECORDS: u32 = ARENA + 0x4000;

const RECORD_BYTES: u32 = 0x51c;
const NODE_BYTES: u32 = 0x84;

fn read_words(bytes: &[u8]) -> Vec<u32> {
    let (words, _) = bytes.as_chunks::<4>();
    words.iter().map(|&w| u32::from_le_bytes(w)).collect()
}

fn to_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn arena_index(address: u32) -> usize {
    assert!(
        (ARENA..ARENA + ARENA_BYTES).contains(&address) && address.is_multiple_of(4),
        "{address:#x} is not an arena dword"
    );
    MEMORY_WORDS + ((address - ARENA) / 4) as usize
}

/// A C string as NUL-terminated, zero-padded little-endian words.
fn text(bytes: &[u8]) -> Vec<u32> {
    let mut bytes = bytes.to_vec();
    bytes.push(0);
    bytes.resize(bytes.len().div_ceil(4) * 4, 0);
    read_words(&bytes)
}

/// `words` as a C string, up to the first NUL.
fn c_string(words: &[u32]) -> Vec<u8> {
    to_bytes(words)
        .into_iter()
        .take_while(|&b| b != 0)
        .collect()
}

/// A packet under construction and the heap blocks the port sees in it.
#[derive(Clone)]
struct V {
    w: Vec<u32>,
    blocks: Vec<(u32, u32)>,
    script: usize,
}

impl V {
    fn new(rva: u32) -> Self {
        let mut w = vec![0; WORDS];
        w[RVA] = rva;
        w[CONTROL] = 0x7f;
        w[TAGS] = 0xffff;
        w[MXCSR] = 0x1f80;
        w[ARENA_WORD] = ARENA;
        w[SELECTED] = u32::MAX;
        w[USE_FIRST] = 1;
        w[d(0x3a110)] = MATRIX_DIFFERS_SSE;
        let data = CtorData::default();
        for (i, entry) in data.formats.iter().enumerate() {
            w[FORMATS + 17 * i..][..17].copy_from_slice(entry);
        }
        w[LISTS..DESCRIPTORS].copy_from_slice(&data.record_lists);
        for (i, entry) in data.descriptors.iter().enumerate() {
            w[DESCRIPTORS + 11 * i..][..11].copy_from_slice(entry);
        }
        for (i, entry) in data.filter_rows.iter().enumerate() {
            w[FILTERS + 4 * i..][..4].copy_from_slice(entry);
        }
        Self {
            w,
            blocks: Vec::new(),
            script: 0,
        }
    }

    fn set(mut self, at: usize, value: u32) -> Self {
        self.w[at] = value;
        self
    }

    fn ecx(self, value: u32) -> Self {
        self.set(ECX, value)
    }

    fn edx(self, value: u32) -> Self {
        self.set(EDX, value)
    }

    fn args(mut self, values: &[u32]) -> Self {
        self.w[ARGS..ARGS + values.len()].copy_from_slice(values);
        self
    }

    fn mem(mut self, address: u32, values: &[u32]) -> Self {
        let at = arena_index(address);
        self.w[at..at + values.len()].copy_from_slice(values);
        self
    }

    /// A heap block of `bytes` at `address` (contents from the arena).
    fn block(mut self, address: u32, bytes: u32) -> Self {
        arena_index(address);
        arena_index(address + bytes.div_ceil(4) * 4 - 4);
        self.blocks.push((address, bytes));
        self
    }

    /// Script entry: the `occurrence`-th call of `key` (u32::MAX = every
    /// call) returns `reply` and writes `out`. The first matching entry
    /// answers, and entries are added in front: a later `on` overrides.
    fn on(mut self, key: u32, occurrence: u32, reply: u32, out: &[u32]) -> Self {
        let n = 4 + out.len();
        assert!(self.script + n <= SCRIPT_WORDS, "script full");
        self.w.copy_within(SCRIPT..SCRIPT + self.script, SCRIPT + n);
        self.w[SCRIPT..SCRIPT + 4].copy_from_slice(&[key, occurrence, reply, out.len() as u32]);
        self.w[SCRIPT + 4..SCRIPT + n].copy_from_slice(out);
        self.script += n;
        self
    }

    fn all(self, key: u32, reply: u32, out: &[u32]) -> Self {
        self.on(key, u32::MAX, reply, out)
    }

    /// The renderer object at THIS, with `fields` (byte offset, dword).
    fn renderer(self, fields: &[(u32, u32)]) -> Self {
        let mut v = self.block(THIS, RENDERER_BYTES);
        for &(offset, value) in fields {
            v = v.mem(THIS + offset, &[value]);
        }
        v
    }

    /// A driver record at `at`, with `fields` (byte offset, dword).
    fn record(self, at: u32, fields: &[(u32, u32)]) -> Self {
        let mut v = self.block(at, RECORD_BYTES);
        for &(offset, value) in fields {
            v = v.mem(at + offset, &[value]);
        }
        v
    }
}

// The outside calls of the port, logged and answered as the harness does.
struct Fake {
    log: Vec<u32>,
    calls: u32,
    script: Vec<u32>,
    counts: BTreeMap<u32, u32>,
    created: [u32; 10],
    rs: Vec<u32>,
    tss: Vec<u32>,
    rs_fail: Vec<u32>,
    tss_fail: Vec<u32>,
    // Blocks the scripted allocators handed out: (address, bytes).
    allocs: Vec<(u32, u32)>,
    // The memory each surface Lock handed out: surface -> (address, bytes),
    // logged by the next Unlock of that surface.
    locked: BTreeMap<u32, (u32, u32)>,
}

impl Fake {
    fn new(w: &[u32]) -> Self {
        Self {
            log: Vec::new(),
            calls: 0,
            script: w[SCRIPT..SCRIPT + SCRIPT_WORDS].to_vec(),
            counts: BTreeMap::new(),
            created: [8; 10],
            rs: w[RS..RS + 160].to_vec(),
            tss: w[TSS..TSS + 200].to_vec(),
            rs_fail: w[RS_FAIL..RS_FAIL + 5].to_vec(),
            tss_fail: w[TSS_FAIL..TSS_FAIL + 7].to_vec(),
            allocs: Vec::new(),
            locked: BTreeMap::new(),
        }
    }

    // The reply and output of the current call of `key`.
    fn answer(&mut self, key: u32) -> (u32, Vec<u32>, u32) {
        let count = self.counts.entry(key).or_insert(0);
        let occurrence = *count;
        *count += 1;
        let mut i = 0;
        while i + 4 <= SCRIPT_WORDS && self.script[i] != 0 {
            let n = self.script[i + 3] as usize;
            if self.script[i] == key
                && (self.script[i + 1] == occurrence || self.script[i + 1] == u32::MAX)
            {
                return (
                    self.script[i + 2],
                    self.script[i + 4..i + 4 + n].to_vec(),
                    occurrence,
                );
            }
            i += 4 + n;
        }
        (0, Vec::new(), occurrence)
    }

    // Appends a row; returns the log index of its payload.
    fn row(&mut self, key: u32, this: u32, args: &[u32], payload: &[u32]) -> usize {
        let mut r = vec![0; HEADER];
        r[0] = key;
        r[1] = this;
        r[2..2 + args.len()].copy_from_slice(args);
        r[HEADER - 1] = payload.len() as u32;
        self.log.extend_from_slice(&r);
        let at = self.log.len();
        self.log.extend_from_slice(payload);
        assert!(self.log.len() <= LOG_WORDS, "log full");
        self.calls += 1;
        at
    }

    fn made(&mut self, out: &[u32], kind: u32) -> u32 {
        if let Some(&object) = out.first() {
            return object;
        }
        let index = self.created[kind as usize];
        assert!(index < 16, "out of kind {kind} objects");
        self.created[kind as usize] += 1;
        obj(kind, index)
    }

    // The same as `row` + `answer` for a call with no output.
    fn simple(&mut self, key: u32, this: u32, args: &[u32]) -> u32 {
        let (reply, _, _) = self.answer(key);
        self.row(key, this, args, &[]);
        reply
    }
}

fn ptr<T>(p: &Option<T>) -> u32 {
    u32::from(p.is_some())
}

/// The scripted enumeration items: `size` words each.
fn items(out: &[u32], size: usize) -> Vec<Vec<u32>> {
    assert!(
        out.len().is_multiple_of(size),
        "enumeration items of {size} words"
    );
    out.chunks(size).map(<[u32]>::to_vec).collect()
}

impl DriverCom for Fake {
    fn get_active_window(&mut self) -> u32 {
        self.simple(ACTIVE_WINDOW, 0, &[])
    }
    fn direct_draw_enumerate_ex(
        &mut self,
        callback: u32,
        context: u32,
        flags: u32,
        each: &mut EnumDriverEx<'_, Self>,
    ) -> u32 {
        let (reply, out, _) = self.answer(ENUMERATE_EX);
        let at = self.row(ENUMERATE_EX, 0, &[callback, context, flags], &[0]);
        let mut offered = 0;
        for item in items(&out, 38) {
            offered += 1;
            let guid = if item[0] != 0 { ENUM_GUID } else { 0 };
            let data: [u32; 4] = item[1..5].try_into().unwrap();
            let description = c_string(&item[5..21]);
            let name = c_string(&item[21..37]);
            if each(self, guid, &data, &description, &name, context, item[37]) == 0 {
                break;
            }
        }
        self.log[at] = offered;
        reply
    }
    fn direct_draw_enumerate(
        &mut self,
        callback: u32,
        context: u32,
        each: &mut EnumDriverA<'_, Self>,
    ) -> u32 {
        let (reply, out, _) = self.answer(ENUMERATE_A);
        let at = self.row(ENUMERATE_A, 0, &[callback, context], &[0]);
        let mut offered = 0;
        for item in items(&out, 37) {
            offered += 1;
            let guid = if item[0] != 0 { ENUM_GUID } else { 0 };
            let data: [u32; 4] = item[1..5].try_into().unwrap();
            let description = c_string(&item[5..21]);
            let name = c_string(&item[21..37]);
            if each(self, guid, &data, &description, &name, context) == 0 {
                break;
            }
        }
        self.log[at] = offered;
        reply
    }
    fn direct_draw_create_ex(
        &mut self,
        guid: u32,
        out: &mut u32,
        iid: &[u32; 4],
        outer: u32,
    ) -> u32 {
        let (reply, o, _) = self.answer(CREATE_EX);
        self.row(CREATE_EX, 0, &[guid, 1, 1, outer], iid);
        *out = self.made(&o, DRAW);
        reply
    }
    fn draw_query_interface(&mut self, draw: u32, iid: &[u32; 4], out: &mut u32) -> u32 {
        let (reply, o, _) = self.answer(key(DRAW, 0));
        self.row(key(DRAW, 0), draw, &[1, 1], iid);
        *out = self.made(&o, D3D);
        reply
    }
    fn draw_release(&mut self, draw: u32) -> u32 {
        self.simple(key(DRAW, 8), draw, &[])
    }
    fn draw_enum_display_modes(
        &mut self,
        draw: u32,
        flags: u32,
        desc: Option<&SurfaceDesc>,
        context: u32,
        callback: u32,
        each: &mut EnumMode<'_, Self>,
    ) -> u32 {
        let k = key(DRAW, 0x20);
        let (reply, out, _) = self.answer(k);
        let at = self.row(k, draw, &[flags, ptr(&desc), context, callback], &[0]);
        let mut offered = 0;
        for item in items(&out, 31) {
            offered += 1;
            let mode: SurfaceDesc = item.try_into().unwrap();
            if each(self, &mode, context) == 0 {
                break;
            }
        }
        self.log[at] = offered;
        reply
    }
    fn draw_get_caps(
        &mut self,
        draw: u32,
        driver: Option<&mut Caps>,
        hel: Option<&mut Caps>,
    ) -> u32 {
        let k = key(DRAW, 0x2c);
        let (reply, out, _) = self.answer(k);
        let payload = [
            driver.as_ref().map_or(0, |c| c[0]),
            hel.as_ref().map_or(0, |c| c[0]),
        ];
        self.row(k, draw, &[ptr(&driver), ptr(&hel)], &payload);
        if !out.is_empty() {
            let caps: Caps = out.try_into().expect("DDCAPS answer");
            if let Some(c) = driver {
                *c = caps;
            }
            if let Some(c) = hel {
                *c = caps;
            }
        }
        reply
    }
    fn draw_get_display_mode(&mut self, draw: u32, desc: &mut SurfaceDesc) -> u32 {
        let k = key(DRAW, 0x30);
        let (reply, out, _) = self.answer(k);
        self.row(k, draw, &[1], desc);
        if !out.is_empty() {
            *desc = out.try_into().expect("DDSURFACEDESC2 answer");
        }
        reply
    }
    fn draw_get_available_vid_mem(
        &mut self,
        draw: u32,
        caps: &[u32; 4],
        total: &mut u32,
        free: &mut u32,
    ) -> u32 {
        let k = key(DRAW, 0x5c);
        let (reply, out, _) = self.answer(k);
        self.row(k, draw, &[1, 1, 1], caps);
        if !out.is_empty() {
            *total = out[0];
            *free = out[1];
        }
        reply
    }
    fn draw_get_device_identifier(&mut self, draw: u32, ident: &mut Identifier, flags: u32) -> u32 {
        let k = key(DRAW, 0x6c);
        let (reply, out, _) = self.answer(k);
        self.row(k, draw, &[1, flags], &[]);
        if !out.is_empty() {
            *ident = out.try_into().expect("identifier answer");
        }
        reply
    }
    fn d3d_enum_devices(
        &mut self,
        d3d: u32,
        callback: u32,
        context: u32,
        each: &mut EnumDevice<'_, Self>,
    ) -> u32 {
        let k = key(D3D, 0x0c);
        let (reply, out, _) = self.answer(k);
        let at = self.row(k, d3d, &[callback, context], &[0]);
        let mut offered = 0;
        for item in items(&out, 91) {
            offered += 1;
            let description = c_string(&item[..16]);
            let name = c_string(&item[16..32]);
            let desc: DeviceDesc = item[32..].try_into().unwrap();
            if each(self, &description, &name, &desc, context) == 0 {
                break;
            }
        }
        self.log[at] = offered;
        reply
    }
    fn d3d_release(&mut self, d3d: u32) -> u32 {
        self.simple(key(D3D, 8), d3d, &[])
    }
    fn operator_new(&mut self, size: u32) -> u32 {
        let block = self.simple(NEW, 0, &[size]);
        if block != 0 {
            self.allocs.push((block, size));
        }
        block
    }
    fn operator_delete(&mut self, block: u32) {
        self.simple(DELETE, 0, &[block]);
    }
}

impl CtorCom for Fake {
    fn reg_open_key_ex(
        &mut self,
        key: u32,
        sub_key: &[u8],
        options: u32,
        sam: u32,
        out: &mut u32,
    ) -> u32 {
        let (reply, o, _) = self.answer(REG_OPEN);
        self.row(REG_OPEN, 0, &[key, 1, options, sam, 1], &text(sub_key));
        if let Some(&k) = o.first() {
            *out = k;
        }
        reply
    }
    fn reg_query_value_ex(
        &mut self,
        key: u32,
        name: &[u8],
        reserved: u32,
        kind: Option<&mut u32>,
        data: &mut u32,
        size: &mut u32,
    ) -> u32 {
        let (reply, o, _) = self.answer(REG_QUERY);
        let mut payload = text(name);
        payload.extend([*data, *size]);
        self.row(
            REG_QUERY,
            0,
            &[key, 1, reserved, ptr(&kind), 1, 1],
            &payload,
        );
        if !o.is_empty() {
            let bytes = o[1];
            assert!(
                bytes <= 4,
                "Ngi32.dll RVA 0x2b70: RegQueryValueExA writes {bytes} bytes into the 4-byte local"
            );
            let mut value = data.to_le_bytes();
            value[..bytes as usize].copy_from_slice(&o[2].to_le_bytes()[..bytes as usize]);
            *data = u32::from_le_bytes(value);
            *size = o[0];
        }
        reply
    }
    fn reg_close_key(&mut self, key: u32) -> u32 {
        self.simple(REG_CLOSE, 0, &[key])
    }
    fn malloc(&mut self, size: u32) -> u32 {
        let block = self.simple(MALLOC, 0, &[size]);
        if block != 0 {
            self.allocs.push((block, size));
        }
        block
    }
    fn free(&mut self, block: u32) {
        self.simple(FREE, 0, &[block]);
    }
    fn wsprintf_a(&mut self, buffer: &mut [u8], format: &[u8], argument: u32) -> u32 {
        self.answer(WSPRINTF);
        self.row(WSPRINTF, 0, &[1, 1, argument], &text(format));
        let format = String::from_utf8_lossy(format);
        let out = format.replace("%ld", &(argument as i32).to_string());
        buffer[..out.len()].copy_from_slice(out.as_bytes());
        buffer[out.len()] = 0;
        out.len() as u32
    }
    fn free_library(&mut self, module: u32) -> u32 {
        self.simple(FREE_LIBRARY, 0, &[module])
    }
    fn create_file_a(
        &mut self,
        name: &[u8],
        access: u32,
        share: u32,
        security: u32,
        disposition: u32,
        attributes: u32,
        template: u32,
    ) -> u32 {
        let (reply, _, _) = self.answer(CREATE_FILE);
        let args = [
            1,
            access,
            share,
            security,
            disposition,
            attributes,
            template,
        ];
        self.row(CREATE_FILE, 0, &args, &text(name));
        reply
    }
    fn write_file(
        &mut self,
        file: u32,
        buffer: &[u8],
        count: u32,
        written: &mut u32,
        overlapped: u32,
    ) -> u32 {
        let (reply, o, _) = self.answer(WRITE_FILE);
        let mut bytes = buffer[..count as usize].to_vec();
        bytes.resize(bytes.len().div_ceil(4) * 4, 0);
        self.row(
            WRITE_FILE,
            0,
            &[file, 1, count, 1, overlapped],
            &read_words(&bytes),
        );
        if let Some(&n) = o.first() {
            *written = n;
        }
        reply
    }
    fn close_handle(&mut self, handle: u32) -> u32 {
        self.simple(CLOSE_HANDLE, 0, &[handle])
    }
    fn message_box_a(&mut self, window: u32, text_: &[u8], caption: &[u8], style: u32) -> u32 {
        let (reply, _, _) = self.answer(MESSAGE_BOX);
        let shown: Vec<u8> = text_.iter().copied().take_while(|&b| b != 0).collect();
        let mut payload = text(&shown);
        payload.extend(text(caption));
        self.row(MESSAGE_BOX, 0, &[window, 1, 1, style], &payload);
        reply
    }
    fn exit_process(&mut self, code: u32) -> ! {
        self.answer(EXIT_PROCESS);
        self.row(EXIT_PROCESS, 0, &[code], &[]);
        std::panic::panic_any(Exit(code))
    }
    fn get_client_rect(&mut self, window: u32, rect: &mut [i32; 4]) -> u32 {
        let (reply, o, _) = self.answer(CLIENT_RECT);
        let before = rect.map(|v| v as u32);
        self.row(CLIENT_RECT, 0, &[window, 1], &before);
        if !o.is_empty() {
            *rect = std::array::from_fn(|i| o[i] as i32);
        }
        reply
    }
    fn draw_create_clipper(&mut self, draw: u32, flags: u32, out: &mut u32, outer: u32) -> u32 {
        let k = key(DRAW, 0x10);
        let (reply, o, _) = self.answer(k);
        self.row(k, draw, &[flags, 1, outer], &[]);
        *out = self.made(&o, CLIPPER);
        reply
    }
    fn draw_create_surface(
        &mut self,
        draw: u32,
        desc: &SurfaceDesc,
        out: &mut u32,
        outer: u32,
    ) -> u32 {
        let k = key(DRAW, 0x18);
        let (reply, o, _) = self.answer(k);
        self.row(k, draw, &[1, 1, outer], desc);
        *out = self.made(&o, SURFACE);
        reply
    }
    fn draw_restore_display_mode(&mut self, draw: u32) -> u32 {
        self.simple(key(DRAW, 0x4c), draw, &[])
    }
    fn draw_set_cooperative_level(&mut self, draw: u32, window: u32, flags: u32) -> u32 {
        self.simple(key(DRAW, 0x50), draw, &[window, flags])
    }
    fn draw_set_display_mode(
        &mut self,
        draw: u32,
        width: u32,
        height: u32,
        bpp: u32,
        refresh: u32,
        flags: u32,
    ) -> u32 {
        self.simple(key(DRAW, 0x54), draw, &[width, height, bpp, refresh, flags])
    }
    fn clipper_release(&mut self, clipper: u32) -> u32 {
        self.simple(key(CLIPPER, 8), clipper, &[])
    }
    fn clipper_set_hwnd(&mut self, clipper: u32, flags: u32, window: u32) -> u32 {
        self.simple(key(CLIPPER, 0x20), clipper, &[flags, window])
    }
    fn surface_add_attached(&mut self, surface: u32, attached: u32) -> u32 {
        self.simple(key(SURFACE, 0x0c), surface, &[attached])
    }
    fn surface_get_attached(&mut self, surface: u32, caps: &[u32; 4], out: &mut u32) -> u32 {
        let k = key(SURFACE, 0x30);
        let (reply, o, _) = self.answer(k);
        self.row(k, surface, &[1, 1], caps);
        *out = self.made(&o, SURFACE);
        reply
    }
    fn surface_get_desc(&mut self, surface: u32, desc: &mut SurfaceDesc) -> u32 {
        let k = key(SURFACE, 0x58);
        let (reply, o, _) = self.answer(k);
        self.row(k, surface, &[1], desc);
        if !o.is_empty() {
            *desc = o.try_into().expect("DDSURFACEDESC2 answer");
        }
        reply
    }
    fn surface_set_clipper(&mut self, surface: u32, clipper: u32) -> u32 {
        self.simple(key(SURFACE, 0x70), surface, &[clipper])
    }
    fn d3d_create_device(&mut self, d3d: u32, guid: &[u32; 4], surface: u32, out: &mut u32) -> u32 {
        let k = key(D3D, 0x10);
        let (reply, o, _) = self.answer(k);
        self.row(k, d3d, &[1, surface, 1], guid);
        *out = self.made(&o, DEVICE);
        reply
    }
    fn d3d_enum_zbuffer_formats(
        &mut self,
        d3d: u32,
        guid: &[u32; 4],
        callback: u32,
        context: &mut PixelFormat,
        each: &mut EnumZFormat<'_>,
    ) -> u32 {
        let k = key(D3D, 0x18);
        let (reply, out, _) = self.answer(k);
        let mut payload = guid.to_vec();
        payload.extend_from_slice(context);
        payload.push(0);
        let at = self.row(k, d3d, &[1, callback, 1], &payload) + 12;
        let mut offered = 0;
        for item in items(&out, 8) {
            offered += 1;
            let format: PixelFormat = item.try_into().unwrap();
            if each(&format, context) == 0 {
                break;
            }
        }
        self.log[at] = offered;
        reply
    }
    fn device_enum_texture_formats(
        &mut self,
        device: u32,
        callback: u32,
        context: u32,
        each: &mut EnumTextureFormat<'_>,
    ) -> u32 {
        let k = key(DEVICE, 0x10);
        let (reply, out, _) = self.answer(k);
        let at = self.row(k, device, &[callback, context], &[0]);
        let mut offered = 0;
        for item in items(&out, 8) {
            offered += 1;
            let format: PixelFormat = item.try_into().unwrap();
            if each(&format, context) == 0 {
                break;
            }
        }
        self.log[at] = offered;
        reply
    }
    fn device_set_render_target(&mut self, device: u32, surface: u32, flags: u32) -> u32 {
        self.simple(key(DEVICE, 0x20), device, &[surface, flags])
    }
    fn device_set_transform(&mut self, device: u32, kind: u32, m: &[u32; 16]) -> u32 {
        let k = key(DEVICE, 0x2c);
        let (reply, _, _) = self.answer(k);
        self.row(k, device, &[kind, 1], m);
        reply
    }
    fn device_set_viewport(&mut self, device: u32, viewport: &[u32; 6]) -> u32 {
        let k = key(DEVICE, 0x34);
        let (reply, _, _) = self.answer(k);
        self.row(k, device, &[1], viewport);
        reply
    }
    fn get_system_metrics(&mut self, index: u32) -> u32 {
        self.simple(METRICS, 0, &[index])
    }
    fn get_dc(&mut self, window: u32) -> u32 {
        self.simple(GET_DC, 0, &[window])
    }
    fn get_device_caps(&mut self, dc: u32, index: u32) -> u32 {
        self.simple(DEVICE_CAPS, 0, &[dc, index])
    }
    fn release_dc(&mut self, window: u32, dc: u32) -> u32 {
        self.simple(RELEASE_DC, 0, &[window, dc])
    }
    fn surface_release(&mut self, surface: u32) -> u32 {
        self.simple(key(SURFACE, 8), surface, &[])
    }
    fn surface_delete_attached(&mut self, surface: u32, flags: u32, attached: u32) -> u32 {
        self.simple(key(SURFACE, 0x20), surface, &[flags, attached])
    }
    fn device_release(&mut self, device: u32) -> u32 {
        self.simple(key(DEVICE, 8), device, &[])
    }
    fn device_set_render_state(&mut self, device: u32, state: u32, value: u32) -> u32 {
        self.simple(key(DEVICE, 0x50), device, &[state, value])
    }
    fn device_get_render_state(&mut self, device: u32, state: u32, value: &mut u32) -> u32 {
        self.answer(key(DEVICE, 0x54));
        self.row(key(DEVICE, 0x54), device, &[state, 1], &[]);
        if state >= 160 || self.rs_fail[state as usize / 32] >> (state % 32) & 1 != 0 {
            return INVALID_CALL;
        }
        *value = self.rs[state as usize];
        0
    }
    fn device_begin_state_block(&mut self, device: u32) -> u32 {
        self.simple(key(DEVICE, 0x58), device, &[])
    }
    fn device_end_state_block(&mut self, device: u32, handle: &mut u32) -> u32 {
        let k = key(DEVICE, 0x5c);
        let (reply, o, occurrence) = self.answer(k);
        self.row(k, device, &[1], &[]);
        *handle = o.first().copied().unwrap_or(occurrence + 1);
        reply
    }
    fn device_get_texture_stage_state(
        &mut self,
        device: u32,
        stage: u32,
        kind: u32,
        value: &mut u32,
    ) -> u32 {
        self.answer(key(DEVICE, 0x90));
        self.row(key(DEVICE, 0x90), device, &[stage, kind, 1], &[]);
        if stage >= 8 || kind >= 25 {
            return INVALID_CALL;
        }
        let i = (stage * 25 + kind) as usize;
        if self.tss_fail[i / 32] >> (i % 32) & 1 != 0 {
            return INVALID_CALL;
        }
        *value = self.tss[i];
        0
    }
    fn device_set_texture_stage_state(
        &mut self,
        device: u32,
        stage: u32,
        kind: u32,
        value: u32,
    ) -> u32 {
        self.simple(key(DEVICE, 0x94), device, &[stage, kind, value])
    }
    fn device_validate(&mut self, device: u32, passes: &mut u32) -> u32 {
        let k = key(DEVICE, 0x98);
        let (reply, o, _) = self.answer(k);
        self.row(k, device, &[1], &[]);
        *passes = o.first().copied().unwrap_or(1);
        reply
    }
    fn device_delete_state_block(&mut self, device: u32, handle: u32) -> u32 {
        self.simple(key(DEVICE, 0xa4), device, &[handle])
    }
    fn vertex_buffer_release(&mut self, _: &mut Heap, buffer: u32) -> u32 {
        self.simple(key(BUFFER, 8), buffer, &[])
    }
    fn release_texture(&mut self, _: &mut ResourceLists, _: &mut Heap, texture: u32) -> u32 {
        self.simple(key(TEXTURE, 4), texture, &[])
    }
}

/// The panic payload of the fake ExitProcess.
struct Exit(u32);

/// The RVA a port panic names ("Ngi32.dll RVA 0x...: ..."), or the exit code.
fn outcome(payload: &(dyn std::any::Any + Send)) -> (u32, Option<u32>) {
    if let Some(Exit(code)) = payload.downcast_ref::<Exit>() {
        return (0, Some(*code));
    }
    let message = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
        .unwrap_or("");
    let rva = message
        .strip_prefix("Ngi32.dll RVA 0x")
        .and_then(|rest| rest.split(':').next())
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .unwrap_or_else(|| panic!("port panic without an RVA: {message}"));
    (rva, None)
}

// Functions whose EAX the port does not return (void in the port).
fn eax_compared(rva: u32) -> bool {
    !matches!(rva, 0x2b70 | 0x2b50 | 0x6940 | 0x6be0 | 0x6580 | 0x9160)
}

fn data_of(w: &[u32]) -> CtorData {
    CtorData {
        dispatch: w[d(0x3a058)..d(0x3a36c)].try_into().unwrap(),
        direct_draw_create: w[d(0x3a36c)],
        direct_sound: [w[d(0x3a37c)], w[d(0x3a380)]],
        deleted_block: w[d(0x3a384)],
        formats: std::array::from_fn(|i| w[FORMATS + 17 * i..][..17].try_into().unwrap()),
        record_lists: w[LISTS..DESCRIPTORS].try_into().unwrap(),
        descriptors: std::array::from_fn(|i| w[DESCRIPTORS + 11 * i..][..11].try_into().unwrap()),
        filter_rows: std::array::from_fn(|i| w[FILTERS + 4 * i..][..4].try_into().unwrap()),
    }
}

fn store_data(w: &mut [u32], data: &CtorData) {
    w[d(0x3a058)..d(0x3a36c)].copy_from_slice(&data.dispatch);
    w[d(0x3a36c)] = data.direct_draw_create;
    w[d(0x3a37c)] = data.direct_sound[0];
    w[d(0x3a380)] = data.direct_sound[1];
    w[d(0x3a384)] = data.deleted_block;
    for (i, entry) in data.formats.iter().enumerate() {
        w[FORMATS + 17 * i..][..17].copy_from_slice(entry);
    }
    w[LISTS..DESCRIPTORS].copy_from_slice(&data.record_lists);
    for (i, entry) in data.descriptors.iter().enumerate() {
        w[DESCRIPTORS + 11 * i..][..11].copy_from_slice(entry);
    }
    for (i, entry) in data.filter_rows.iter().enumerate() {
        w[FILTERS + 4 * i..][..4].copy_from_slice(entry);
    }
}

fn drivers_of(w: &[u32]) -> Drivers {
    let chips = w[G_CHIPS].to_le_bytes();
    Drivers {
        selected: w[SELECTED] as i32,
        use_first_card: w[USE_FIRST],
        create_ex: w[d(CREATE_EX)],
        enumerate: w[d(ENUMERATE_A)],
        enumerate_ex: w[d(ENUMERATE_EX)],
        renderer: w[G_RENDERER],
        chips: [chips[0], chips[1], chips[2]],
        software: w[G_SOFTWARE],
        hardware: w[G_HARDWARE],
        count: w[G_COUNT] as i32,
        filter: w[G_FILTER],
        modes: w[G_MODES],
    }
}

fn store_drivers(w: &mut [u32], drivers: &Drivers) {
    w[SELECTED] = drivers.selected as u32;
    w[USE_FIRST] = drivers.use_first_card;
    w[d(CREATE_EX)] = drivers.create_ex;
    w[d(ENUMERATE_A)] = drivers.enumerate;
    w[d(ENUMERATE_EX)] = drivers.enumerate_ex;
    w[G_RENDERER] = drivers.renderer;
    let mut chips = w[G_CHIPS].to_le_bytes();
    chips[..3].copy_from_slice(&drivers.chips);
    w[G_CHIPS] = u32::from_le_bytes(chips);
    w[G_SOFTWARE] = drivers.software;
    w[G_HARDWARE] = drivers.hardware;
    w[G_COUNT] = drivers.count as u32;
    w[G_FILTER] = drivers.filter;
    w[G_MODES] = drivers.modes;
}

/// The port on one vector: the packet as the harness would return it, and
/// the heap blocks the port freed. The arena words of a freed block are not
/// compared: the original's memory keeps what was written before the free,
/// the port's [`Heap`] drops the block.
fn run(v: &V) -> (Vec<u32>, Vec<(u32, u32)>) {
    let mut w = v.w.clone();
    let rva = w[RVA];
    let mut data = data_of(&w);
    let mut drivers = drivers_of(&w);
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
    let arena = w[MEMORY_WORDS..MEMORY_WORDS + ARENA_BYTES as usize / 4].to_vec();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let heap = &mut heap;
        let this_based = |heap: &mut Heap, f: &mut dyn FnMut(&mut Renderer, &mut Heap) -> u32| {
            // The renderer goes back to the heap also when the port stops,
            // so the writes before the stop are compared.
            let mut renderer = load_renderer(heap, ecx, rva);
            let result = catch_unwind(AssertUnwindSafe(|| f(&mut renderer, &mut *heap)));
            store_renderer(heap, ecx, &renderer, rva);
            result.unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        };
        match rva {
            0x2b70 => {
                read_registry_2b70(&mut data, &mut drivers, &mut fake, ecx);
                0
            }
            0x2a10 => aligned_malloc_2a10(&mut data, heap, &mut fake, ecx, edx),
            0x2b50 => {
                aligned_free_2b50(heap, &mut fake, ecx);
                0
            }
            0x4b60 => get_d3d_driver_amount_4b60(&mut globals, &mut drivers, heap, &mut fake, a[0]),
            0x4c70 => {
                let word = |address: u32| arena[(address - ARENA) as usize / 4];
                let guid = if a[0] == 0 {
                    [0; 4]
                } else {
                    std::array::from_fn(|k| word(a[0] + 4 * k as u32))
                };
                let string = |address: u32| {
                    let at = (address - ARENA) as usize / 4;
                    c_string(&arena[at..at + 16])
                };
                let (description, name) = (string(a[1]), string(a[2]));
                enum_driver_4c70(
                    &mut globals,
                    &mut drivers,
                    heap,
                    &mut fake,
                    a[0],
                    &guid,
                    &description,
                    &name,
                    a[3],
                    a[4],
                )
            }
            0x5660 => create_3d_render_5660(
                &mut globals,
                &mut drivers,
                &mut data,
                heap,
                &mut fake,
                &mut mxcsr,
                &mut x87,
                a[0],
                a[1],
                a[2],
                a[3],
                a[4],
            ),
            0x5e10 => this_based(heap, &mut |r, heap| {
                construct_5e10(
                    r,
                    &mut globals,
                    &drivers,
                    &mut data,
                    heap,
                    &mut fake,
                    ecx,
                    &mut mxcsr,
                    &mut x87,
                    a[0],
                    a[1],
                    a[2],
                    a[3],
                    a[4],
                )
            }),
            0x6620 => this_based(heap, &mut |r, _| {
                set_viewport_6620(r, &mut globals, &mut fake)
            }),
            0x8c50 => this_based(heap, &mut |r, _| {
                create_surfaces_8c50(r, &mut globals, &mut fake)
            }),
            0x8e70 => this_based(heap, &mut |r, heap| {
                create_device_8e70(
                    r,
                    &mut globals,
                    &mut data,
                    heap,
                    &mut fake,
                    ecx,
                    &mut mxcsr,
                    &mut x87,
                )
            }),
            0x9010 => this_based(heap, &mut |r, heap| {
                create_z_buffer_9010(r, &mut globals, heap, &mut fake)
            }),
            0x6940 => this_based(heap, &mut |r, heap| {
                select_techniques_6940(r, &mut globals, &mut data, heap, &mut fake);
                0
            }),
            0x6be0 => this_based(heap, &mut |r, _| {
                resync_states_6be0(r, &mut globals, &mut fake, ecx);
                0
            }),
            0x7d80 => release_7d80(
                &mut globals,
                &mut drivers,
                &mut data,
                heap,
                &mut ResourceLists::default(),
                &mut fake,
                ecx,
            ),
            0x6580 => this_based(heap, &mut |r, heap| {
                destroy_6580(
                    r,
                    &mut globals,
                    &mut drivers,
                    &mut data,
                    heap,
                    &mut ResourceLists::default(),
                    &mut fake,
                );
                0
            }),
            0x9160 => this_based(heap, &mut |r, heap| {
                release_device_9160(
                    r,
                    &mut globals,
                    heap,
                    &mut ResourceLists::default(),
                    &mut fake,
                );
                0
            }),
            _ => panic!("no construction function at RVA {rva:#x}"),
        }
    }));
    // The harness copies .data and the arena back after a fault or an
    // exit as well, so the port's state is stored in every case.
    store_data(&mut w, &data);
    store_drivers(&mut w, &drivers);
    w[G_HRESULT] = globals.hresult;
    w[G_DRIVER] = globals.driver_ptr;
    w[G_DRAW] = globals.draw;
    w[G_DEVICE] = globals.device;
    w[G_WINDOW] = globals.window;
    for (&start, words) in &heap.blocks {
        let at = arena_index(start);
        w[at..at + words.len()].copy_from_slice(words);
    }
    match result {
        Ok(eax) => {
            if eax_compared(rva) {
                w[EAX] = eax;
            }
            w[MXCSR] = mxcsr;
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

/// Words a faulting or exiting vector compares: all but EAX, MXCSR and the
/// x87 state, which the harness returns only from a call that returned.
fn ending_word(at: usize) -> bool {
    !matches!(at, EAX | MXCSR) && !(CONTROL..ST + 20).contains(&at)
}

/// The words that differ: (word, port, original).
fn differences(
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
    // niCreate3DRender runs the constructor 0x5e10 on a copy of the new
    // renderer and stores it back when 0x5e10 returns (create.rs
    // construct_at); when 0x5e10 stops, the port's heap keeps the block as
    // operator new left it, while the original has written its fields.
    let constructor_copy = |at: usize| {
        rva == 0x5660
            && partial
            && (arena_index(NEW_RENDERER)..arena_index(NEW_RENDERER) + RENDERER_BYTES as usize / 4)
                .contains(&at)
    };
    port.iter()
        .zip(original)
        .enumerate()
        .filter(|&(at, (p, o))| {
            p != o
                && !(at == EAX && !eax_compared(rva))
                && (!partial || ending_word(at))
                && !freed_word(at)
                && !constructor_copy(at)
        })
        .map(|(at, (&p, &o))| (at, p, o))
        .collect()
}

// ---------------------------------------------------------------------------
// Vectors.

/// A minimal renderer object: `this` at THIS with the given fields.
fn base(rva: u32) -> V {
    V::new(rva).ecx(THIS)
}

fn vectors(rva: u32) -> Vec<V> {
    match rva {
        0x2b50 => free_vectors(),
        0x2a10 => malloc_vectors(),
        0x2b70 => registry_vectors(),
        0x6620 => viewport_vectors(),
        0x8c50 => surface_vectors(),
        0x9010 => z_buffer_vectors(),
        0x8e70 => device_vectors(),
        0x6940 => technique_vectors(),
        0x6be0 => resync_vectors(),
        0x9160 => release_device_vectors(),
        0x6580 => destroy_vectors(),
        0x7d80 => release_vectors(),
        0x4c70 => enum_driver_vectors(),
        0x4b60 => driver_amount_vectors(),
        0x5e10 => constructor_vectors(),
        0x5660 => create_vectors(),
        _ => Vec::new(),
    }
}

const ONE: u32 = 0x3f80_0000;

/// DDSURFACEDESC2 of a display mode or surface: flags, size and bit depth.
fn mode(flags: u32, width: u32, height: u32, bpp: u32) -> Vec<u32> {
    let mut m = vec![0; 31];
    m[0] = 0x7c;
    m[1] = flags;
    m[2] = height;
    m[3] = width;
    m[18] = 0x20;
    m[19] = 0x40;
    m[21] = bpp;
    m
}

/// DDPIXELFORMAT of a Z buffer of `bits`.
fn z_format(bits: u32, mask: u32) -> Vec<u32> {
    vec![0x20, 0x400, 0, bits, 0, mask, 0, 0]
}

// D3DDEVICEDESC7 byte offsets (record + 0x418 + offset).
const DD_CAPS: usize = 0;
const DD_RASTER: usize = 0x44 / 4;
const DD_SRC_BLEND: usize = 0x4c / 4;
const DD_DEST_BLEND: usize = 0x50 / 4;
const DD_TEXTURE_CAPS: usize = 0x5c / 4;
const DD_FILTER: usize = 0x60 / 4;
const DD_RENDER_DEPTH: usize = 0x74 / 4;
const DD_MAX_WIDTH: usize = 0x84 / 4;
const DD_MAX_HEIGHT: usize = 0x88 / 4;
const DD_OPS: usize = 0xb4 / 4;
const DD_STAGES: usize = 0xb8 / 4;
const DD_GUID: usize = 0xc4 / 4;

/// A HAL device the hardware filter 0x4bd0 accepts.
fn hal_desc() -> Vec<u32> {
    let mut desc = vec![0; 59];
    desc[DD_CAPS] = 0x0008_0000;
    desc[DD_RASTER] = 0x8000;
    desc[DD_SRC_BLEND] = 0x1fff;
    desc[DD_DEST_BLEND] = 0x1fff;
    desc[DD_TEXTURE_CAPS] = 5;
    desc[DD_FILTER] = 0x0303_0f00;
    desc[DD_RENDER_DEPTH] = 0x700;
    desc[DD_MAX_WIDTH] = 0x800;
    desc[DD_MAX_HEIGHT] = 0x800;
    desc[DD_OPS] = 0x00ff_ffff;
    desc[DD_STAGES] = 0x0008_0008;
    desc[DD_GUID..DD_GUID + 4].copy_from_slice(&HAL_DEVICE);
    desc
}

/// A software (RGB) device the software filter 0x5030 accepts.
fn software_desc() -> Vec<u32> {
    let mut desc = hal_desc();
    desc[DD_CAPS] = 0;
    desc[DD_GUID..DD_GUID + 4].copy_from_slice(&[0xa4665c60, 0x11cf2717, 0xa000268d, 0x56ca1ac9]);
    desc
}

/// EnumDevices item: description, name, D3DDEVICEDESC7.
fn device_item(description: &[u8], name: &[u8], desc: &[u32]) -> Vec<u32> {
    let mut item = vec![0; 91];
    let d = text(description);
    let n = text(name);
    item[..d.len()].copy_from_slice(&d);
    item[16..16 + n.len()].copy_from_slice(&n);
    item[32..].copy_from_slice(desc);
    item
}

/// DirectDrawEnumerateExA item (38 words) or, without the monitor, the
/// DirectDrawEnumerateA item (37 words).
fn driver_item(
    guid: Option<[u32; 4]>,
    description: &[u8],
    name: &[u8],
    monitor: Option<u32>,
) -> Vec<u32> {
    let mut item = vec![0; 37];
    if let Some(g) = guid {
        item[0] = 1;
        item[1..5].copy_from_slice(&g);
    }
    let d = text(description);
    let n = text(name);
    item[5..5 + d.len()].copy_from_slice(&d);
    item[21..21 + n.len()].copy_from_slice(&n);
    if let Some(m) = monitor {
        item.push(m);
    }
    item
}

/// DDCAPS answer with dwCaps2.
fn caps(caps2: u32) -> Vec<u32> {
    let mut c = vec![0; 95];
    c[0] = 0x17c;
    c[1] = 0x8000_0041;
    c[2] = caps2;
    c[3] = 0x1234;
    c
}

/// DDDEVICEIDENTIFIER2 answer (0x430 bytes).
fn ident(vendor: u32, device: u32, whql: u32) -> Vec<u32> {
    let mut i = vec![0; 0x430 / 4];
    let driver = text(b"nv4_disp.dll");
    i[..driver.len()].copy_from_slice(&driver);
    let description = text(b"NVIDIA GeForce2 MX");
    i[128..128 + description.len()].copy_from_slice(&description);
    i[0x408 / 4] = vendor;
    i[0x40c / 4] = device;
    i[0x428 / 4] = whql;
    i
}

/// A display-mode node (0x84 bytes) of a record's list.
fn node(v: V, at: u32, width: u32, height: u32, bpp: u32, next: u32) -> V {
    v.block(at, NODE_BYTES)
        .mem(at, &mode(0x1006, width, height, bpp))
        .mem(at + 0x80, &[next])
}

/// The record of the constructor chain at RECORD: HAL device GUID at
/// +0x4dc, `desc` at +0x418, `class` at +0x50c.
fn chain_record(v: V, desc: &[u32], class: u32) -> V {
    v.record(
        RECORD,
        &[(0x14, RECORD + 0x4dc), (0x50c, class), (0x508, 1)],
    )
    .mem(RECORD + 0x418, desc)
    .set(G_DRIVER, RECORD)
}

fn surface_vectors() -> Vec<V> {
    let r = |hardware: u32, windowed: u32| {
        base(0x8c50)
            .renderer(&[
                (0x110, hardware),
                (0x114, windowed),
                (0x28, 800),
                (0x2c, 600),
                (0x60, 16),
            ])
            .set(G_DRAW, obj(DRAW, 0))
            .set(G_WINDOW, 0x5000)
    };
    let mut v = Vec::new();
    for windowed in [0, 1] {
        // Hardware: no display-mode check.
        v.push(r(1, windowed).all(key(DRAW, 0x18), 0x1111, &[]).on(
            key(DRAW, 0x54),
            0,
            0x2222,
            &[],
        ));
        // Software: the current mode decides SetDisplayMode.
        for current in [
            mode(0x1006, 800, 600, 16),
            mode(0x1007, 800, 600, 16),
            mode(0x1004, 800, 600, 16),
            mode(0x0006, 800, 600, 16),
            mode(0x1006, 800, 601, 16),
            mode(0x1006, 801, 600, 16),
            mode(0x1006, 800, 600, 32),
        ] {
            v.push(r(0, windowed).on(key(DRAW, 0x30), 0, 0x3333, &current));
        }
        // GetDisplayMode fails without writing the desc.
        v.push(r(0, windowed).on(key(DRAW, 0x30), 0, E_FAIL, &[]));
    }
    // Byte +0x11b already set, other bytes of its dword kept.
    v.push(r(1, 0).mem(THIS + 0x118, &[0x0400_0201]));
    // Windowed: the clipper is released only when created.
    v.push(r(1, 1).on(key(DRAW, 0x10), 0, E_FAIL, &[0]));
    // Null primary surface (fullscreen and windowed), null IDirectDraw7.
    v.push(r(1, 0).on(key(DRAW, 0x18), 0, E_FAIL, &[0]));
    v.push(r(1, 1).on(key(DRAW, 0x18), 0, E_FAIL, &[0]));
    v.push(r(0, 0).set(G_DRAW, 0));
    v.push(r(1, 0).set(G_DRAW, 0));
    v.push(r(1, 1).set(G_DRAW, 0));
    v
}

fn z_buffer_vectors() -> Vec<V> {
    let r = |hardware: u32| {
        chain_record(
            base(0x9010).renderer(&[
                (0x110, hardware),
                (0x10, obj(SURFACE, 1)),
                (0x14, obj(D3D, 0)),
                (0x08, 0x5555),
            ]),
            &{
                let mut d = hal_desc();
                d[DD_RASTER] = 0;
                d
            },
            1,
        )
        .set(G_DRAW, obj(DRAW, 0))
        .set(G_DEVICE, obj(DEVICE, 0))
        .on(key(SURFACE, 0x58), 0, 0x4444, &mode(0x100f, 800, 600, 32))
    };
    let z32 = z_format(32, 0xffff_ffff);
    let z24 = z_format(24, 0x00ff_ffff);
    let z16 = z_format(16, 0xffff);
    let mut v = vec![
        // ZBUFFERLESSHSR: no Z buffer.
        r(1).mem(RECORD + 0x45c, &[0x8000]),
        r(1).mem(RECORD + 0x45c, &[0xffff_7fff]),
    ];
    for hardware in [0, 1] {
        // Same depth as the back buffer, the first and a later format.
        v.push(r(hardware).on(key(D3D, 0x18), 0, 0, &z32));
        v.push(r(hardware).on(
            key(D3D, 0x18),
            0,
            0,
            &[z16.clone(), z24.clone(), z32.clone(), z16.clone()].concat(),
        ));
        // Retry with 16 bits: found, and not found (DDERR_NOZBUFFERHW).
        v.push(r(hardware).on(key(D3D, 0x18), 0, 0, &z24).on(
            key(D3D, 0x18),
            1,
            0,
            &[z24.clone(), z16.clone()].concat(),
        ));
        v.push(
            r(hardware)
                .on(key(D3D, 0x18), 0, 1, &z24)
                .on(key(D3D, 0x18), 1, 2, &z24),
        );
    }
    // A failing GetSurfaceDesc leaves the desc, then the null objects.
    v.push(r(1).on(key(SURFACE, 0x58), 0, E_FAIL, &[]));
    v.push(r(1).mem(THIS + 0x10, &[0]));
    v.push(r(1).mem(THIS + 0x14, &[0]));
    v.push(r(1).on(key(D3D, 0x18), 0, 0, &z32).set(G_DRAW, 0));
    v.push(r(1).on(key(D3D, 0x18), 0, 0, &z32).set(G_DEVICE, 0));
    v
}

/// Texture formats the table 0x34478 knows (5551, 565, 4444, 8888) and one it does not.
fn texture_formats() -> Vec<u32> {
    [
        vec![0x20, 0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0],
        vec![0x20, 0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0],
        vec![0x20, 0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000],
        vec![0x20, 0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000],
        vec![0x20, 0x41, 0, 32, 0xff_0000, 0xff00, 0xff, 0xff00_0000],
        vec![0x20, 0x40, 0, 32, 0xff_0000, 0xff00, 0xff, 0],
        vec![0x20, 0x60, 0, 8, 0, 0, 0, 0],
        vec![0x20, 0x4, 0x3154_5844, 0, 0, 0, 0, 0],
    ]
    .concat()
}

fn device_vectors() -> Vec<V> {
    let projection = |v: V, fields: &[(u32, u32)]| {
        let mut v = v
            .mem(THIS + 0x18, &[0, 0, 640, 480, 0, ONE])
            .mem(
                THIS + 0x38,
                &[ONE, 0x42c8_0000, 0, 0, 0, 0, ONE, ONE, 0x3c23_d70a],
            )
            .mem(THIS + 0x118, &[1]);
        for &(offset, value) in fields {
            v = v.mem(THIS + offset, &[value]);
        }
        v
    };
    let r = |fields: &[(u32, u32)]| {
        let v = chain_record(
            base(0x8e70).renderer(&[(0x10, obj(SURFACE, 1))]),
            &hal_desc(),
            1,
        )
        .set(G_DRAW, obj(DRAW, 0))
        .set(d(0x3a110), MATRIX_DIFFERS_SSE)
        .on(key(DEVICE, 0x10), 0, 0, &texture_formats());
        projection(v, fields)
    };
    let identity = [
        ONE,
        0,
        0,
        0,
        0,
        ONE,
        0,
        0,
        0,
        0,
        ONE,
        0x1234_5678,
        0,
        0,
        0,
        ONE,
    ];
    let basis = |v: V, m: &[u32]| v.mem(THIS + 0x840, &[THIS + 0x850]).mem(THIS + 0x850, m);
    let mut v = vec![
        // No camera basis.
        r(&[]),
        // Camera basis: identity, and a rotation.
        basis(r(&[]), &identity),
        basis(
            r(&[]),
            &[
                0,
                ONE,
                0,
                0,
                0xbf80_0000,
                0,
                0,
                0,
                0,
                0,
                ONE,
                0,
                0x4120_0000,
                0,
                0,
                ONE,
            ],
        ),
        basis(r(&[]), &[0x7fc0_0000; 16]),
        // Other projections: byte +0x118 clear, a narrow field of view,
        // an off-centre viewport.
        r(&[(0x118, 0)]),
        r(&[
            (0x38, 0x3f00_0000),
            (0x3c, 0x4479_8000),
            (0x58, 0x3a83_126f),
        ]),
        r(&[
            (0x18, 100),
            (0x1c, 50),
            (0x20, 740),
            (0x24, 530),
            (0x30, 0x3e80_0000),
            (0x34, 0x3f40_0000),
        ]),
        // MXCSR with flags set and exceptions unmasked bits as the game has them.
        basis(r(&[]), &identity).set(MXCSR, 0x1fbf),
        // A null device after CreateDevice: no SetViewport, then the fault in EnumTextureFormats.
        r(&[]).on(key(D3D, 0x10), 0, E_FAIL, &[0]),
        // QueryInterface gives no IDirect3D7; no IDirectDraw7.
        r(&[]).on(key(DRAW, 0), 0, E_FAIL, &[0]),
        r(&[]).set(G_DRAW, 0),
    ];
    // Formats already marked found are cleared first.
    let mut stale = r(&[]);
    for i in 0..9 {
        stale = stale.set(FORMATS + 17 * i + 6, 1);
    }
    v.push(stale);
    v
}

/// The renderer and record for 0x6940: every descriptor supported.
fn technique_base(rva: u32, ops: u32, stages: u32) -> V {
    let mut desc = hal_desc();
    desc[DD_OPS] = ops;
    chain_record(base(rva).renderer(&[(0x7c, stages)]), &desc, 0xffff_ffff)
        .set(G_DEVICE, obj(DEVICE, 0))
}

fn technique_vectors() -> Vec<V> {
    let t = |ops: u32, stages: u32| technique_base(0x6940, ops, stages);
    let mut v = vec![
        // Everything validates at once.
        t(0x00ff_ffff, 8),
        // One stage, few texture ops: some descriptors unsupported.
        t(0x0000_00ff, 1),
        t(0x00ff_ffff, 2),
        // No class matches.
        t(0x00ff_ffff, 8).mem(RECORD + 0x50c, &[0]),
    ];
    // Validation fails for the first rows, then passes; or always fails
    // (only descriptors 0..3 left, to keep the log short).
    let few = |v: V| (4..20).fold(v, |v, i| v.set(DESCRIPTORS + 11 * i + 4, 0));
    v.push(
        few(t(0x00ff_ffff, 8))
            .on(key(DEVICE, 0x98), 0, E_FAIL, &[])
            .on(key(DEVICE, 0x98), 1, E_FAIL, &[]),
    );
    v.push(
        few(t(0x00ff_ffff, 8))
            .on(key(DEVICE, 0x98), 0, E_FAIL, &[2])
            .on(key(DEVICE, 0x98), 2, 0x8000_0001, &[]),
    );
    v.push(
        few(t(0x00ff_ffff, 8))
            .set(DESCRIPTORS + 4, 0)
            .set(DESCRIPTORS + 15, 0)
            .all(key(DEVICE, 0x98), E_FAIL, &[0]),
    );
    // Filter rows switched off, a descriptor starting at row 8 and one past
    // the rows (index 9), a descriptor marked unsupported.
    let mut rows = t(0x00ff_ffff, 8);
    for row in [0, 1, 2, 3, 5] {
        rows = rows.set(FILTERS + 4 * row + 3, 0);
    }
    v.push(
        rows.set(DESCRIPTORS + 5, 8)
            .set(DESCRIPTORS + 11 + 5, 9)
            .set(DESCRIPTORS + 22 + 10, 0),
    );
    // No filter row usable at all.
    let mut none = t(0x00ff_ffff, 8);
    for row in 0..9 {
        none = none.set(FILTERS + 4 * row + 3, 0);
    }
    v.push(none);
    // A descriptor without records (technique 0 first in the table).
    v.push(t(0x00ff_ffff, 8).set(DESCRIPTORS + 3, 0));
    // A null device.
    v.push(t(0x00ff_ffff, 8).set(G_DEVICE, 0));
    v
}

fn resync_vectors() -> Vec<V> {
    let r = |stages: u32| {
        let mut v = base(0x6be0)
            .renderer(&[(0x7c, stages), (0x110, 1)])
            .set(G_DEVICE, obj(DEVICE, 0));
        // Unmanaged-state bytes for a few states, cache values.
        for state in [3_u32, 7, 0x20, 0x9b] {
            v = v.mem(THIS + ((0x38c + state) & !3), &[0x0101_0101]);
        }
        for state in 1..0x9c_u32 {
            v = v
                .mem(THIS + 0x11c + 4 * state, &[state % 5])
                .set(RS + state as usize, state % 3);
        }
        for i in 0..200 {
            v = v.set(TSS + i, 0x100 + i as u32);
        }
        v
    };
    let mut fails = r(8);
    // GetRenderState fails for some states: the previous answer stays in
    // the local (for state 1, the renderer address).
    fails = fails
        .set(RS_FAIL, 0x0000_0006)
        .set(RS_FAIL + 1, 0x8000_0001)
        .set(TSS_FAIL, 0x10);
    vec![
        r(8),
        r(1).mem(THIS + 0x110, &[0]),
        // No stages: the stage loop does not run.
        r(0),
        fails,
        // The cache holds the renderer address where state 1 fails.
        r(2).set(RS_FAIL, 2).mem(THIS + 0x120, &[THIS]),
        r(8).set(G_DEVICE, 0),
    ]
}

fn release_device_vectors() -> Vec<V> {
    let full = |windowed: u32, byte: u32| {
        let mut v = base(0x9160)
            .renderer(&[
                (0x68, obj(TEXTURE, 0)),
                (0x6c, obj(TEXTURE, 1)),
                (0x70, obj(TEXTURE, 2)),
                (0x74, obj(TEXTURE, 3)),
                (0x08, obj(SURFACE, 2)),
                (0x0c, obj(SURFACE, 0)),
                (0x10, obj(SURFACE, 1)),
                (0x14, obj(D3D, 0)),
                (0x114, windowed),
                (0x118, byte << 24 | 0x0001_0101),
            ])
            .set(G_DRAW, obj(DRAW, 0))
            .set(G_DEVICE, obj(DEVICE, 0))
            .set(G_WINDOW, 0x5000);
        for k in 0..14 {
            v = v
                .mem(THIS + 0x80 + 4 * k, &[0x1003_6a30 + 0x2c * k])
                .mem(THIS + 0xb8 + 4 * k, &[100 + k]);
        }
        for k in 0..6 {
            v = v.mem(
                THIS + 0x748 + 0x1c * k,
                &[obj(BUFFER, k), 0x10, 0x1_0000, 7, 8, 9, 10],
            );
        }
        v
    };
    let mut sparse = base(0x9160)
        .renderer(&[(0x6c, obj(TEXTURE, 1)), (0x10, obj(SURFACE, 1))])
        .set(G_DEVICE, obj(DEVICE, 0));
    sparse = sparse
        .mem(THIS + 0x88, &[1])
        .mem(THIS + 0xc0, &[5])
        .mem(THIS + 0x748 + 0x1c * 2, &[obj(BUFFER, 2), 1, 2, 3, 4, 5, 6]);
    vec![
        full(0, 1),
        full(0, 0),
        full(1, 1),
        full(1, 0).set(G_DRAW, 0),
        // Sparse: only some slots set, no IDirectDraw7.
        sparse,
        // Nothing at all.
        base(0x9160).renderer(&[]),
        // A Z buffer without a back buffer; a technique without a device.
        base(0x9160).renderer(&[(0x08, obj(SURFACE, 2))]),
        base(0x9160).renderer(&[(0x90, 1)]),
    ]
}

/// An aligned block at `raw` + 0x10 for 0x6580 (raw pointer below it).
fn aligned(v: V, raw: u32) -> V {
    v.block(raw, 0x814).mem(raw + 0xc, &[raw])
}

fn destroy_vectors() -> Vec<V> {
    let r = |d3d_calls: u32| {
        let v = base(0x6580)
            .renderer(&[
                (0x898, ALIGNED + 0x10),
                (0x8a0, ALIGNED + 0x410),
                (0x10, obj(SURFACE, 1)),
                (0x0c, obj(SURFACE, 0)),
                (0x114, 1),
            ])
            .set(G_DRAW, obj(DRAW, 0))
            .set(G_DEVICE, obj(DEVICE, 0))
            .set(d(0x3a178), d3d_calls)
            .set(d(0x3a198), ARENA + 0x5010)
            .set(G_MODES, MODES)
            .block(MODES, 0x40);
        let v = aligned(v, ALIGNED);
        let v = v
            .block(ALIGNED + 0x400, 0x414)
            .mem(ALIGNED + 0x40c, &[ALIGNED + 0x400]);
        aligned(v, ARENA + 0x5000)
    };
    vec![
        r(0),
        r(1),
        // Nothing to free: no blocks, no IDirectDraw7, no mode array.
        base(0x6580).renderer(&[(0x114, 1)]),
        base(0x6580).renderer(&[(0x114, 1)]).set(d(0x3a178), 1),
    ]
}

fn release_vectors() -> Vec<V> {
    let r = |count: u32| {
        base(0x7d80)
            .renderer(&[(0x04, count), (0x114, 1)])
            .set(G_RENDERER, THIS)
            .set(G_DRAW, obj(DRAW, 0))
            .set(d(0x3a178), 1)
    };
    vec![r(2), r(5), r(1), r(0), r(0x8000_0001)]
}

const GUID_A: [u32; 4] = [0x1111_1111, 0x2222_2222, 0x3333_3333, 0x4444_4444];

/// 0x4c70 called with a driver: GUID (or none), description, name.
fn enum_driver(guid: bool, filter: u32) -> V {
    let guid_at = STRINGS + 0x100;
    V::new(0x4c70)
        .args(&[
            if guid { guid_at } else { 0 },
            STRINGS,
            STRINGS + 0x40,
            0x99,
            0x77,
        ])
        .mem(STRINGS, &text(b"Primary Display Driver"))
        .mem(STRINGS + 0x40, &text(b"display"))
        .mem(guid_at, &GUID_A)
        .set(d(CREATE_EX), 1)
        .set(G_FILTER, filter)
}

/// The answers of a driver that is kept: video memory, mode, record,
/// caps, one device, two modes, identifier.
fn driver_answers(v: V, caps2: u32, device: &[u32], record: u32) -> V {
    v.on(key(DRAW, 0x5c), 0, 0, &[0x0100_0000, 0x00c0_0000])
        .on(key(DRAW, 0x30), 0, 0, &mode(0x1006, 1024, 768, 32))
        .on(NEW, 0, record, &[])
        .on(NEW, 1, record + 0x600, &[])
        .on(NEW, 2, record + 0x690, &[])
        .on(key(DRAW, 0x2c), 0, 0, &caps(caps2))
        .on(
            key(D3D, 0x0c),
            0,
            0,
            &device_item(b"Direct3D HAL", b"HAL device", device),
        )
        .on(
            key(DRAW, 0x20),
            0,
            0,
            &[
                mode(0x1006, 640, 480, 16),
                mode(0x1006, 800, 600, 32),
                mode(0x1006, 640, 480, 8),
            ]
            .concat(),
        )
        .all(key(DRAW, 0x6c), 0, &ident(0x10de, 0x110, 1))
}

/// Fields of a record equal to the one `driver_answers` builds.
fn twin(v: V, at: u32, desc: &[u32], caps2: u32) -> V {
    let i = ident(0x10de, 0x110, 1);
    v.record(at, &[(0x510, 2), (0x410, 0x0100_0000 + 4 * 1024 * 768)])
        .mem(at + 0x294, &caps(caps2))
        .mem(at + 0x418, desc)
        .mem(at + 0x68, &text(b"HAL device"))
        .mem(at + 0x90, &i[128..256])
}

fn enum_driver_vectors() -> Vec<V> {
    let hw = || enum_driver(true, HARDWARE_FILTER);
    let kept = |v: V| driver_answers(v, 0x80000, &hal_desc(), NEW_RECORDS);
    let mut v = vec![
        // Software filter with a GUID: skipped at once.
        enum_driver(true, SOFTWARE_FILTER),
        // No DirectDrawCreateEx.
        hw().set(d(CREATE_EX), 0),
        // DirectDrawCreateEx, QueryInterface, GetAvailableVidMem failing.
        hw().on(CREATE_EX, 0, E_FAIL, &[]),
        hw().on(key(DRAW, 0), 0, E_FAIL, &[]),
        hw().on(key(DRAW, 0x5c), 0, E_FAIL, &[]),
        // operator new fails: the enumeration stops.
        hw().on(key(DRAW, 0x5c), 0, 0, &[1, 2]),
        // Kept: hardware with and without GUID, CANRENDERWINDOWED or not.
        kept(hw()),
        kept(enum_driver(false, HARDWARE_FILTER)),
        driver_answers(
            enum_driver(false, HARDWARE_FILTER),
            0,
            &hal_desc(),
            NEW_RECORDS,
        ),
        // Software filter without GUID: HEL caps, a software device.
        driver_answers(
            enum_driver(false, SOFTWARE_FILTER),
            0x80000,
            &software_desc(),
            NEW_RECORDS,
        ),
        // No device passes the filter: dropped without an identifier.
        driver_answers(hw(), 0x80000, &software_desc(), NEW_RECORDS),
        // Appended after one and after two records.
        kept(hw())
            .record(RECORD, &[])
            .set(G_HARDWARE, RECORD)
            .set(G_COUNT, 1),
        kept(hw())
            .record(RECORD, &[(0x518, RECORD2)])
            .record(RECORD2, &[])
            .set(G_HARDWARE, RECORD)
            .set(G_COUNT, 2),
    ];
    // Duplicates: the same driver is dropped (modes deleted); each compared
    // field differing keeps it.
    let dup = |change: &dyn Fn(V) -> V| {
        let v = kept(hw()).set(G_HARDWARE, RECORD).set(G_COUNT, 1);
        change(twin(v, RECORD, &hal_desc(), 0x80000))
    };
    v.push(dup(&|v| v));
    v.push(dup(&|v| v.mem(RECORD + 0x510, &[3])));
    v.push(dup(&|v| v.mem(RECORD + 0x294 + 0x100, &[1])));
    v.push(dup(&|v| v.mem(RECORD + 0x418 + 0xe8, &[1])));
    v.push(dup(&|v| v.mem(RECORD + 0x410, &[0])));
    v.push(dup(&|v| v.mem(RECORD + 0x68 + 0x24, &[1])));
    v.push(dup(&|v| v.mem(RECORD + 0x90 + 0x1fc, &[1])));
    // A duplicate second in the list.
    v.push(dup(&|v| {
        let v = v
            .record(RECORD2, &[(0x518, RECORD)])
            .set(G_HARDWARE, RECORD2);
        v
    }));
    // Software duplicate in the software list.
    let soft = driver_answers(
        enum_driver(false, SOFTWARE_FILTER),
        0x80000,
        &software_desc(),
        NEW_RECORDS,
    )
    .set(G_SOFTWARE, RECORD);
    v.push(twin(soft, RECORD, &software_desc(), 0x80000));
    v
}

fn driver_amount_vectors() -> Vec<V> {
    let r = |window: u32| {
        V::new(0x4b60)
            .args(&[window])
            .set(G_DRAW, obj(DRAW, 0))
            .set(G_FILTER, 0x1234)
    };
    vec![
        // Hardware list present: no enumeration.
        r(0x5000).set(G_HARDWARE, RECORD).set(G_COUNT, 3),
        r(0).on(ACTIVE_WINDOW, 0, 0x6000, &[])
            .set(G_HARDWARE, RECORD)
            .set(G_COUNT, 2),
        // DirectDrawEnumerateExA, DirectDrawEnumerateA, neither.
        r(0x5000).set(d(ENUMERATE_EX), 1).set(d(ENUMERATE_A), 1),
        r(0x5000).set(d(ENUMERATE_A), 1),
        r(0x5000),
        // One driver from each enumeration, skipped (no DirectDrawCreateEx).
        r(0x5000).set(d(ENUMERATE_EX), 1).on(
            ENUMERATE_EX,
            0,
            0,
            &driver_item(None, b"Primary", b"display", Some(0x42)),
        ),
        r(0x5000).set(d(ENUMERATE_A), 1).on(
            ENUMERATE_A,
            0,
            0,
            &driver_item(Some(GUID_A), b"Secondary", b"card2", None),
        ),
        // One driver kept through DirectDrawEnumerateExA.
        driver_answers(
            r(0x5000).set(d(ENUMERATE_EX), 1).set(d(CREATE_EX), 1).on(
                ENUMERATE_EX,
                0,
                0,
                &driver_item(None, b"Primary", b"display", Some(0x42)),
            ),
            0x80000,
            &hal_desc(),
            NEW_RECORDS,
        ),
    ]
}

/// The constructor 0x5e10 on THIS with the chain record; `d3d_calls` set
/// stops it before DirectDraw.
fn constructor(flags: u32, d3d_calls: u32) -> V {
    chain_record(base(0x5e10).renderer(&[]), &hal_desc(), 1)
        .args(&[800, 600, 16, flags, 0x5000])
        .set(d(0x3a178), d3d_calls)
        .set(d(CREATE_EX), 1)
        .all(MALLOC, ALIGNED, &[])
        .on(CLIENT_RECT, 0, 0, &[0, 0, 800, 600])
        .on(key(DRAW, 0x30), 0, 0, &mode(0x1006, 1024, 768, 16))
        .on(key(DEVICE, 0x10), 0, 0, &texture_formats())
        .on(key(SURFACE, 0x58), 0, 0, &mode(0x100f, 800, 600, 16))
        .on(key(D3D, 0x18), 0, 0, &z_format(16, 0xffff))
}

fn constructor_vectors() -> Vec<V> {
    let short = |change: &dyn Fn(V) -> V| change(constructor(0, 1));
    let mut v = vec![
        // The whole chain: hardware fullscreen, hardware windowed, software.
        constructor(0, 0),
        constructor(0x10, 0),
        constructor(0x12, 0),
        // No DirectDrawCreateEx: stops after the tables.
        constructor(0, 0).set(d(CREATE_EX), 0),
        // DisableD3DCalls: stops before DirectDraw.
        short(&|v| v),
        // The device GUID is HAL / TnLHal / differs only in the last dword.
        short(&|v| v.mem(RECORD + 0x4dc, &HAL_DEVICE)),
        short(&|v| v.mem(RECORD + 0x4dc, &TNL_HAL_DEVICE)),
        short(&|v| {
            v.mem(
                RECORD + 0x4dc,
                &[HAL_DEVICE[0], HAL_DEVICE[1], HAL_DEVICE[2], 0],
            )
        }),
        // Driver class 4 (8 stages), DisableMultiTexturing, the chip flags.
        short(&|v| v.mem(RECORD + 0x50c, &[4])),
        short(&|v| v.set(d(0x3a184), 1)),
        short(&|v| v.set(G_CHIPS, 0x0000_0001)),
        short(&|v| v.set(G_CHIPS, 0x0000_0100)),
        short(&|v| v.set(G_CHIPS, 0x0001_0000)),
        short(&|v| v.mem(RECORD + 0x4d0, &[0x0003_0005])),
    ];
    // Filter rows against the filter caps: every MAG/MIN/MIP value with the
    // cap present and absent.
    let rows = |v: V| {
        let mut v = v;
        for (i, row) in [
            [2, 2, 2],
            [5, 3, 3],
            [1, 1, 1],
            [3, 4, 4],
            [2, 3, 2],
            [5, 2, 3],
            [1, 2, 1],
            [2, 1, 3],
            [5, 5, 5],
        ]
        .iter()
        .enumerate()
        {
            v = v
                .set(FILTERS + 4 * i, row[0])
                .set(FILTERS + 4 * i + 1, row[1])
                .set(FILTERS + 4 * i + 2, row[2]);
        }
        v
    };
    for caps in [
        0,
        0xffff_ffff,
        0x0200_0000 | 0x200 | 0x1_0000,
        0x0400_0000 | 0x400 | 0x2_0000,
    ] {
        v.push(short(&|v| rows(v).mem(RECORD + 0x478, &[caps])));
    }
    v
}

/// niCreate3DRender with the hardware list at RECORD (one mode node per
/// record in MODES) and DisableD3DCalls clear.
fn create(flags: u32, w: u32, h: u32, bpp: u32) -> V {
    let v = chain_record(V::new(0x5660), &hal_desc(), 1)
        .args(&[w, h, bpp, flags, 0x5000])
        .set(G_HARDWARE, RECORD)
        .set(G_COUNT, 1)
        .set(d(CREATE_EX), 1)
        .mem(RECORD + 0x514, &[MODES])
        .on(REG_OPEN, 0, 2, &[])
        .all(MALLOC, ALIGNED, &[])
        .on(NEW, 0, NEW_RENDERER, &[])
        .on(CLIENT_RECT, 0, 0, &[0, 0, 800, 600])
        .on(key(DRAW, 0x30), 0, 0, &mode(0x1006, 1024, 768, 16))
        .on(key(DEVICE, 0x10), 0, 0, &texture_formats())
        .on(key(SURFACE, 0x58), 0, 0, &mode(0x100f, 800, 600, 16))
        .on(key(D3D, 0x18), 0, 0, &z_format(16, 0xffff));
    node(
        node(v, MODES, 640, 480, 16, MODES + 0x84),
        MODES + 0x84,
        800,
        600,
        16,
        0,
    )
}

fn create_vectors() -> Vec<V> {
    let short = |v: V| v.set(d(0x3a178), 1);
    let renderer_at = |v: V, at: u32, count: u32| {
        let v = v
            .block(at, RENDERER_BYTES)
            .mem(at, &[RENDERER_VTABLE, count]);
        v.set(G_RENDERER, at)
    };
    vec![
        // The full chain, fullscreen hardware on the second mode.
        create(0, 800, 600, 16),
        // Windowed: the desktop size from GetSystemMetrics / GetDeviceCaps.
        create(0x10, 640, 480, 16)
            .mem(RECORD + 0x508, &[1])
            .on(METRICS, 0, 800, &[])
            .on(METRICS, 1, 600, &[])
            .on(GET_DC, 0, 0x7777, &[])
            .on(DEVICE_CAPS, 0, 16, &[]),
        // Windowed asked, the driver cannot: the flag is dropped (then no
        // mode of 1024 x 768).
        create(0x10, 1024, 768, 16).mem(RECORD + 0x508, &[0]),
        // No mode matches width, height or depth; an empty mode list.
        create(0, 1024, 600, 16),
        create(0, 800, 768, 16),
        create(0, 800, 600, 32),
        create(0, 800, 600, 16).mem(RECORD + 0x514, &[0]),
        // operator new fails.
        create(0, 800, 600, 16).on(NEW, 0, 0, &[]),
        short(create(0, 800, 600, 16)).on(NEW, 0, 0, &[]),
        // DisableD3DCalls: built without the mode check.
        short(create(0, 1, 2, 3)),
        // An existing renderer: AddRef.
        renderer_at(create(0, 800, 600, 16), NEW_RENDERER, 1),
        renderer_at(create(2, 800, 600, 16), NEW_RENDERER, 7).set(G_SOFTWARE, RECORD),
        // Card selection: .data 0x34470, UseFirstCard, the count.
        short(create(0, 800, 600, 16))
            .mem(RECORD + 0x518, &[RECORD2])
            .record(RECORD2, &[(0x518, RECORD3)])
            .record(RECORD3, &[])
            .set(SELECTED, 2),
        short(create(0, 800, 600, 16))
            .mem(RECORD + 0x518, &[RECORD2])
            .record(RECORD2, &[])
            .set(USE_FIRST, 0)
            .set(G_COUNT, 2),
        short(create(0, 800, 600, 16)).set(SELECTED, 0),
        short(create(0, 800, 600, 16))
            .set(USE_FIRST, 0)
            .set(G_COUNT, 1),
        // No hardware driver: enumerations that find none.
        create(0, 800, 600, 16)
            .set(G_HARDWARE, 0)
            .set(d(ENUMERATE_EX), 1),
        create(0, 800, 600, 16)
            .set(G_HARDWARE, 0)
            .set(d(ENUMERATE_A), 1)
            .args(&[800, 600, 16, 0, 0])
            .on(ACTIVE_WINDOW, 0, 0x6000, &[]),
        create(0, 800, 600, 16).set(G_HARDWARE, 0),
        // Software: list present, enumerated empty, not enumerable.
        short(create(2, 800, 600, 16)).set(G_SOFTWARE, RECORD),
        create(2, 800, 600, 16).set(d(ENUMERATE_A), 1),
        create(2, 800, 600, 16)
            .args(&[800, 600, 16, 2, 0])
            .on(ACTIVE_WINDOW, 0, 0x6000, &[]),
        // The registry is read first (key present, nothing set).
        short(create(0, 800, 600, 16))
            .on(REG_OPEN, 0, 0, &[0x0bad_0001])
            .all(REG_QUERY, 2, &[]),
        // A hardware driver found by DirectDrawEnumerateExA, a software one
        // by DirectDrawEnumerateA (records from operator new).
        short(driver_answers(
            create(0, 800, 600, 16)
                .set(G_HARDWARE, 0)
                .set(G_COUNT, 0)
                .set(d(ENUMERATE_EX), 1)
                .on(
                    ENUMERATE_EX,
                    0,
                    0,
                    &driver_item(None, b"Primary", b"display", Some(0x42)),
                ),
            0x80000,
            &hal_desc(),
            NEW_RECORDS,
        ))
        .on(NEW, 3, NEW_RENDERER, &[]),
        short(driver_answers(
            create(2, 800, 600, 16).set(d(ENUMERATE_A), 1).on(
                ENUMERATE_A,
                0,
                0,
                &driver_item(None, b"Primary", b"display", None),
            ),
            0x80000,
            &software_desc(),
            NEW_RECORDS,
        ))
        .on(NEW, 3, NEW_RENDERER, &[]),
    ]
}

fn free_vectors() -> Vec<V> {
    vec![
        // NULL: nothing freed.
        V::new(0x2b50),
        // The raw pointer below the block goes to free.
        V::new(0x2b50)
            .ecx(ALIGNED + 0x10)
            .mem(ALIGNED, &[0, 0, 0, ALIGNED])
            .block(ALIGNED, 0x824),
    ]
}

fn malloc_vectors() -> Vec<V> {
    let ok =
        |size: u32, align: u32, raw: u32| V::new(0x2a10).ecx(size).edx(align).all(MALLOC, raw, &[]);
    vec![
        // The renderer's 0x800-byte, 16-aligned block: _malloc(0x814).
        ok(0x800, 0x10, ALIGNED),
        ok(0x800, 0x10, ALIGNED + 4),
        ok(0x800, 0x10, ALIGNED + 0xc),
        ok(0x10, 0x20, ALIGNED + 8),
        ok(1, 4, ALIGNED),
        // Size 0: the error exit (wsprintfA, the five engine shutdown
        // calls, mailslot, MessageBoxA, ExitProcess(4)).
        ok(0, 0x10, ALIGNED)
            .on(CREATE_FILE, 0, 0x1234, &[])
            .on(WRITE_FILE, 0, 1, &[13]),
        ok(0, 0x10, ALIGNED).on(CREATE_FILE, 0, u32::MAX, &[]),
        ok(0, 0x10, ALIGNED)
            .on(CREATE_FILE, 0, u32::MAX, &[])
            .set(d(0x3a188), 1),
        ok(0, 0x10, ALIGNED)
            .on(CREATE_FILE, 0, u32::MAX, &[])
            .set(d(0x3a18c), 0x7000_0000)
            .set(d(0x3a190), 0x7100_0000)
            .set(d(0x3a384), ALIGNED + 0x100),
    ]
}

fn registry_vectors() -> Vec<V> {
    let open = |full: u32| V::new(0x2b70).ecx(full).on(REG_OPEN, 0, 0, &[0x0bad_0001]);
    let value = |v: V, occurrence: u32, value: u32| v.on(REG_QUERY, occurrence, 0, &[4, 4, value]);
    let mut v = vec![
        // No key.
        V::new(0x2b70).ecx(1).on(REG_OPEN, 0, 2, &[]),
        // Key without any value, not full and full.
        open(0).all(REG_QUERY, 2, &[]),
        open(1).all(REG_QUERY, 2, &[]),
    ];
    // Every value present.
    let mut all = open(1);
    for (i, x) in [1, 1, 1, 0, 1, 1, 6].into_iter().enumerate() {
        all = value(all, i as u32, x);
    }
    v.push(all);
    // ForceCpu 0..8 after DisableDSound present and absent.
    for cpu in 0..9 {
        v.push(value(open(1).on(REG_QUERY, 5, 2, &[]), 6, cpu));
        v.push(value(value(open(1), 5, 1), 6, cpu));
    }
    // A size answer above 4 carries over to the next queries; a 2-byte
    // write keeps the upper half of the local.
    v.push(
        open(1)
            .on(REG_QUERY, 0, 0, &[8, 4, 1])
            .on(REG_QUERY, 1, 0, &[2, 2, 0xffff_ffff])
            .set(d(0x3a174), 0x1234_5678),
    );
    // Oversized writes: 8 bytes overwrite the key handle, 12 also the size.
    v.push(open(1).on(REG_QUERY, 0, 0, &[8, 8, 1, 0x0bad_0002]));
    v.push(open(1).on(REG_QUERY, 3, 0, &[12, 12, 1, 0x0bad_0003, 4]));
    v
}

fn viewport_vectors() -> Vec<V> {
    let mut v = Vec::new();
    for windowed in [0, 1] {
        for flags in [0, 1, 4, 5, 0x10] {
            v.push(
                base(0x6620)
                    .renderer(&[
                        (0x114, windowed),
                        (0x64, flags),
                        (0x18, 3),
                        (0x1c, 4),
                        (0x20, 5),
                        (0x24, 6),
                        (0x28, 640),
                        (0x2c, 480),
                    ])
                    .set(G_DRAW, obj(DRAW, 0))
                    .set(G_WINDOW, 0x5000)
                    .on(CLIENT_RECT, 0, 1, &[10, 20, 810, 620])
                    .on(key(DRAW, 0x50), 0, 0x1234, &[]),
            );
        }
    }
    // No IDirectDraw7.
    v.push(base(0x6620).renderer(&[]));
    v
}

/// How a known mismatch differs.
#[derive(Clone, Copy, PartialEq)]
enum Known {
    /// The port stops with a panic where the original goes on: 0x2a10 with
    /// size 0 calls the unported 0x4990 (the original runs its error exit to
    /// ExitProcess); 0x2b70 refuses a registry value longer than its 4-byte
    /// local (the original overwrites the key handle and size locals).
    /// The word is the RVA the port's panic names.
    Stops(u32),
}

/// Vectors in which the port does not do what the original does: (rva,
/// index, how).
const KNOWN_MISMATCHES: &[(u32, usize, Known)] = &[
    (0x2a10, 5, Known::Stops(0x2a4d)),
    (0x2a10, 6, Known::Stops(0x2a4d)),
    (0x2a10, 7, Known::Stops(0x2a4d)),
    (0x2a10, 8, Known::Stops(0x2a4d)),
    (0x2b70, 23, Known::Stops(0x2b70)),
    (0x2b70, 24, Known::Stops(0x2b70)),
];

/// FNV-1a 64 of the log words (the log is too long to keep word by word).
fn log_hash(w: &[u32]) -> u64 {
    w[LOG..LOG + w[LOG_USED] as usize]
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        })
}

/// The port against the original's output words (log compared by hash).
fn check(rva: u32, index: usize, port: &(Vec<u32>, Vec<(u32, u32)>), original: &[u32], hash: u64) {
    let mut diff: Vec<_> = differences(rva, port, original)
        .into_iter()
        .filter(|d| d.0 < LOG)
        .collect();
    if log_hash(&port.0) != hash {
        diff.push((LOG, 0, 0));
    }
    match KNOWN_MISMATCHES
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
                let rows: Vec<String> = port.0[LOG..LOG + port.0[LOG_USED] as usize]
                    .iter()
                    .take(40)
                    .map(|x| format!("{x:#x}"))
                    .collect();
                panic!(
                    "RVA {rva:#x}, vector {index}: word {at}: port {p:#x}, original {o:#x} \
                     ({} words differ; word {LOG} = log hash; port log starts {})",
                    diff.len(),
                    rows.join(" ")
                );
            }
        }
    }
}

/// (rva, vector, EAX, log hash, changed words below the log as runs
/// (first word, count, value)).
type Captured = (u32, usize, u32, u64, &'static [(u16, u16, u32)]);

/// The words of `after` that differ from `before` below the log, as runs
/// of one value.
fn changed_runs(before: &[u32], after: &[u32]) -> Vec<(u16, u16, u32)> {
    let mut runs: Vec<(u16, u16, u32)> = Vec::new();
    for at in (0..LOG).filter(|&at| at != EAX && before[at] != after[at]) {
        match runs.last_mut() {
            Some((start, n, value)) if usize::from(*start + *n) == at && *value == after[at] => {
                *n += 1
            }
            _ => runs.push((at as u16, 1, after[at])),
        }
    }
    runs
}

#[test]
fn construct_port_matches_captured_vectors() {
    let mut seen = 0;
    for &rva in &FUNCTIONS {
        let inputs = vectors(rva);
        let captured: Vec<_> = CAPTURED.iter().filter(|c| c.0 == rva).collect();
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
            check(rva, index, &run(&inputs[index]), &expected, hash);
            seen += 1;
        }
    }
    assert_eq!(seen, CAPTURED.len());
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn construct_captured_matches_original() {
    let print = std::env::var_os("FPARKAN_PRINT_CAPTURED").is_some();
    for &rva in &FUNCTIONS {
        let inputs = vectors(rva);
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
            let captured = CAPTURED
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

/// Port against the original directly, without `CAPTURED`; prints every
/// difference (`FPARKAN_RVA=2b70` limits it to one function).
#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn construct_port_against_original() {
    let only = std::env::var("FPARKAN_RVA")
        .ok()
        .map(|s| u32::from_str_radix(&s, 16).unwrap());
    let mut failed = Vec::new();
    for &rva in FUNCTIONS
        .iter()
        .filter(|&&rva| only.is_none_or(|o| o == rva))
    {
        let inputs = vectors(rva);
        if inputs.is_empty() {
            continue;
        }
        let ports: Vec<_> = inputs.iter().map(run).collect();
        let sizes: Vec<u32> = ports.iter().map(|p| p.0[LOG_USED]).collect();
        println!("RVA {rva:#x}: port log words {sizes:?}");
        let packets: Vec<Vec<u8>> = inputs.iter().map(|v| to_bytes(&v.w)).collect();
        let results = original_results("Ngi32.dll", rva, MEMORY, "ngiconstruct", &packets);
        for (index, (input, (eax, output))) in inputs.iter().zip(&results).enumerate() {
            let _ = input;
            let mut original = read_words(output);
            original[EAX] = *eax;
            let port = &ports[index];
            let diff = differences(rva, port, &original);
            if !diff.is_empty() {
                let list: Vec<String> = diff
                    .iter()
                    .take(12)
                    .map(|(at, p, o)| format!("{at}: port {p:#x} original {o:#x}"))
                    .collect();
                println!(
                    "RVA {rva:#x} vector {index}: {} differ: {}",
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
        .filter(|&&(rva, index)| !KNOWN_MISMATCHES.iter().any(|k| k.0 == rva && k.1 == index))
        .collect();
    assert!(
        unknown.is_empty(),
        "port differs from the original: {unknown:x?}"
    );
}

/// The image's .data tables are the port's defaults.
#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn construct_image_tables_match_defaults() {
    let v = V::new(0x2b50).set(DUMP, 1);
    let results = original_results(
        "Ngi32.dll",
        0x2b50,
        MEMORY,
        "ngiconstruct",
        &[to_bytes(&v.w)],
    );
    let image = read_words(&results[0].1);
    let mut expected = V::new(0x2b50).set(DUMP, 1).w;
    expected[d(0x3a110)] = 0;
    store_data(&mut expected, &CtorData::default());
    store_drivers(&mut expected, &Drivers::default());
    for at in DATA..RS {
        assert_eq!(image[at], expected[at], "word {at}");
    }
}

// EAX, log hash and the words each vector changes, captured from the
// original DLL through `ngiconstruct`.
#[rustfmt::skip]
const CAPTURED: &[Captured] = &[
    (0x2b50, 0, 0x0, 0xcbf29ce484222325, &[]),
    (0x2b50, 1, 0x0, 0x1246268871a42e62, &[(37, 1, 0x1), (38, 1, 0xa)]),
    (0x2a10, 0, 0x3e003010, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8452, 513, 0xbaadf00d)]),
    (0x2a10, 1, 0x3e003010, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (8449, 2, 0xbaadf00d), (8451, 1, 0x3e003004), (8452, 514, 0xbaadf00d)]),
    (0x2a10, 2, 0x3e003020, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (8451, 4, 0xbaadf00d), (8455, 1, 0x3e00300c), (8456, 512, 0xbaadf00d)]),
    (0x2a10, 3, 0x3e003020, 0x30b85b06cba7b84b, &[(37, 1, 0x1), (38, 1, 0xa), (8450, 5, 0xbaadf00d), (8455, 1, 0x3e003008), (8456, 7, 0xbaadf00d)]),
    (0x2a10, 4, 0x3e003008, 0x169e67c42b048df6, &[(37, 1, 0x1), (38, 1, 0xa), (8448, 1, 0xbaadf00d), (8449, 1, 0x3e003000), (8450, 1, 0xbaadf00d)]),
    (0x2a10, 5, 0x0, 0xd296bfffc1373882, &[(37, 1, 0xd), (38, 1, 0x99), (41, 1, 0x1), (42, 1, 0x4), (8448, 5, 0xbaadf00d)]),
    (0x2a10, 6, 0x0, 0x6c23841e998b574d, &[(37, 1, 0xb), (38, 1, 0x82), (41, 1, 0x1), (42, 1, 0x4), (8448, 5, 0xbaadf00d)]),
    (0x2a10, 7, 0x0, 0xd3f81888bbd0c195, &[(37, 1, 0xa), (38, 1, 0x6d), (41, 1, 0x1), (42, 1, 0x4), (8448, 5, 0xbaadf00d)]),
    (0x2a10, 8, 0x0, 0x64cbb22b1e549347, &[(37, 1, 0xd), (38, 1, 0x96), (41, 1, 0x1), (42, 1, 0x4), (141, 2, 0x0), (267, 1, 0x0), (8448, 5, 0xbaadf00d)]),
    (0x2b70, 0, 0x2, 0x8cbbdc0c5746e0c5, &[(37, 1, 0x1), (38, 1, 0x10)]),
    (0x2b70, 1, 0x0, 0xb01c20ff6c6ee4a5, &[(37, 1, 0x7), (38, 1, 0x6e)]),
    (0x2b70, 2, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d)]),
    (0x2b70, 3, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (129, 2, 0x1), (132, 8, 0x1), (339, 1, 0x0)]),
    (0x2b70, 4, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d), (134, 1, 0x1)]),
    (0x2b70, 5, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (134, 1, 0x1), (137, 1, 0x1)]),
    (0x2b70, 6, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d), (134, 1, 0x1)]),
    (0x2b70, 7, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (134, 1, 0x1), (137, 1, 0x1)]),
    (0x2b70, 8, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d), (129, 1, 0x1), (134, 1, 0x1)]),
    (0x2b70, 9, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (129, 1, 0x1), (134, 1, 0x1), (137, 1, 0x1)]),
    (0x2b70, 10, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d), (130, 1, 0x1), (134, 1, 0x1)]),
    (0x2b70, 11, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (130, 1, 0x1), (134, 1, 0x1), (137, 1, 0x1)]),
    (0x2b70, 12, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d), (129, 2, 0x1), (134, 1, 0x1)]),
    (0x2b70, 13, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (129, 2, 0x1), (134, 1, 0x1), (137, 1, 0x1)]),
    (0x2b70, 14, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d), (129, 2, 0x1), (132, 1, 0x1), (134, 1, 0x1)]),
    (0x2b70, 15, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (129, 2, 0x1), (132, 1, 0x1), (134, 1, 0x1), (137, 1, 0x1)]),
    (0x2b70, 16, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d), (129, 2, 0x1), (132, 3, 0x1)]),
    (0x2b70, 17, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (129, 2, 0x1), (132, 3, 0x1), (137, 1, 0x1)]),
    (0x2b70, 18, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d), (131, 1, 0x1), (134, 1, 0x1)]),
    (0x2b70, 19, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (131, 1, 0x1), (134, 1, 0x1), (137, 1, 0x1)]),
    (0x2b70, 20, 0x0, 0x9a808c302b819da4, &[(37, 1, 0x9), (38, 1, 0x8d), (134, 1, 0x1)]),
    (0x2b70, 21, 0x0, 0xc57f36271f77ed15, &[(37, 1, 0x9), (38, 1, 0x8d), (134, 1, 0x1), (137, 1, 0x1)]),
    (0x2b70, 22, 0x0, 0x3d9fdbd19b7812fe, &[(37, 1, 0x9), (38, 1, 0x8d), (134, 1, 0x1), (135, 1, 0x1234ffff), (139, 1, 0x1)]),
    (0x2b70, 23, 0x0, 0xcd8bfa66842c54b3, &[(37, 1, 0x9), (38, 1, 0x8d), (134, 1, 0x1), (139, 1, 0x1)]),
    (0x2b70, 24, 0x0, 0xcdd72f9d63cd9608, &[(37, 1, 0x9), (38, 1, 0x8d), (134, 1, 0x1)]),
    (0x6620, 0, 0x1234, 0x93c5c631e427b658, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x1234), (5382, 2, 0x0), (5384, 1, 0x280), (5385, 1, 0x1e0)]),
    (0x6620, 1, 0x1234, 0x9821f790bbc2dd6c, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x1234), (5382, 2, 0x0), (5384, 1, 0x280), (5385, 1, 0x1e0)]),
    (0x6620, 2, 0x1234, 0x696fbe7c5b72e984, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x1234), (5382, 2, 0x0), (5384, 1, 0x280), (5385, 1, 0x1e0)]),
    (0x6620, 3, 0x1234, 0xc277ff464477aa40, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x1234), (5382, 2, 0x0), (5384, 1, 0x280), (5385, 1, 0x1e0)]),
    (0x6620, 4, 0x1234, 0x93c5c631e427b658, &[(37, 1, 0x1), (38, 1, 0xa), (323, 1, 0x1234), (5382, 2, 0x0), (5384, 1, 0x280), (5385, 1, 0x1e0)]),
    (0x6620, 5, 0x1234, 0x757a7307fa98c5c6, &[(37, 1, 0x2), (38, 1, 0x18), (323, 1, 0x1234), (5382, 1, 0xa), (5383, 1, 0x14), (5384, 1, 0x32a), (5385, 1, 0x26c), (5386, 1, 0x320), (5387, 1, 0x258)]),
    (0x6620, 6, 0x1234, 0x1a76607f45d0d202, &[(37, 1, 0x2), (38, 1, 0x18), (323, 1, 0x1234), (5382, 1, 0xa), (5383, 1, 0x14), (5384, 1, 0x32a), (5385, 1, 0x26c), (5386, 1, 0x320), (5387, 1, 0x258)]),
    (0x6620, 7, 0x1234, 0x4b246b5271e3f8f2, &[(37, 1, 0x2), (38, 1, 0x18), (323, 1, 0x1234), (5382, 1, 0xa), (5383, 1, 0x14), (5384, 1, 0x32a), (5385, 1, 0x26c), (5386, 1, 0x320), (5387, 1, 0x258)]),
    (0x6620, 8, 0x1234, 0x44cc6834ce859ed6, &[(37, 1, 0x2), (38, 1, 0x18), (323, 1, 0x1234), (5382, 1, 0xa), (5383, 1, 0x14), (5384, 1, 0x32a), (5385, 1, 0x26c), (5386, 1, 0x320), (5387, 1, 0x258)]),
    (0x6620, 9, 0x1234, 0x757a7307fa98c5c6, &[(37, 1, 0x2), (38, 1, 0x18), (323, 1, 0x1234), (5382, 1, 0xa), (5383, 1, 0x14), (5384, 1, 0x32a), (5385, 1, 0x26c), (5386, 1, 0x320), (5387, 1, 0x258)]),
    (0x6620, 10, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x66a3)]),
    (0x8c50, 0, 0x0, 0x7a688ab0e86e85f2, &[(37, 1, 0x3), (38, 1, 0x41), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5446, 1, 0x1000000)]),
    (0x8c50, 1, 0x0, 0x7a783386af12fc3f, &[(37, 1, 0x3), (38, 1, 0x60), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 2, 0x0, 0x7a783386af12fc3f, &[(37, 1, 0x3), (38, 1, 0x60), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 3, 0x0, 0x77a3206a10655f26, &[(37, 1, 0x4), (38, 1, 0x6a), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5446, 1, 0x1000000)]),
    (0x8c50, 4, 0x0, 0x77a3206a10655f26, &[(37, 1, 0x4), (38, 1, 0x6a), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5446, 1, 0x1000000)]),
    (0x8c50, 5, 0x0, 0x77a3206a10655f26, &[(37, 1, 0x4), (38, 1, 0x6a), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5446, 1, 0x1000000)]),
    (0x8c50, 6, 0x0, 0x77a3206a10655f26, &[(37, 1, 0x4), (38, 1, 0x6a), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5446, 1, 0x1000000)]),
    (0x8c50, 7, 0x0, 0x77a3206a10655f26, &[(37, 1, 0x4), (38, 1, 0x6a), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5446, 1, 0x1000000)]),
    (0x8c50, 8, 0x0, 0x77a3206a10655f26, &[(37, 1, 0x4), (38, 1, 0x6a), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5446, 1, 0x1000000)]),
    (0x8c50, 9, 0x1111, 0x971aeff05785af2a, &[(37, 1, 0x6), (38, 1, 0x7a), (323, 1, 0x1111), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 10, 0x0, 0x8805467a852cccd6, &[(37, 1, 0x7), (38, 1, 0xa3), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 11, 0x0, 0x8805467a852cccd6, &[(37, 1, 0x7), (38, 1, 0xa3), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 12, 0x0, 0x8805467a852cccd6, &[(37, 1, 0x7), (38, 1, 0xa3), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 13, 0x0, 0x8805467a852cccd6, &[(37, 1, 0x7), (38, 1, 0xa3), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 14, 0x0, 0x8805467a852cccd6, &[(37, 1, 0x7), (38, 1, 0xa3), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 15, 0x0, 0x8805467a852cccd6, &[(37, 1, 0x7), (38, 1, 0xa3), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 16, 0x0, 0x8805467a852cccd6, &[(37, 1, 0x7), (38, 1, 0xa3), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 17, 0x0, 0x8805467a852cccd6, &[(37, 1, 0x7), (38, 1, 0xa3), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490)]),
    (0x8c50, 18, 0x0, 0x7a688ab0e86e85f2, &[(37, 1, 0x3), (38, 1, 0x41), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5446, 1, 0x1000201)]),
    (0x8c50, 19, 0x0, 0xf5b8d130802cc234, &[(12, 1, 0x8deb), (37, 1, 0x2), (38, 1, 0x33), (323, 1, 0x80004005), (5379, 1, 0x3f000480)]),
    (0x8c50, 20, 0x0, 0x7418764c46e2f947, &[(12, 1, 0x8d8c), (37, 1, 0x2), (38, 1, 0x33), (323, 1, 0x80004005), (5446, 1, 0x1000000)]),
    (0x8c50, 21, 0x0, 0xfde0a5642463ca7a, &[(12, 1, 0x8df4), (37, 1, 0x3), (38, 1, 0x3d)]),
    (0x8c50, 22, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x8caa)]),
    (0x8c50, 23, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x8cfa)]),
    (0x8c50, 24, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x8dba)]),
    (0x9010, 0, 0x3e001000, 0xcbf29ce484222325, &[]),
    (0x9010, 1, 0x0, 0x4762445d4530fbcc, &[(37, 1, 0x6), (38, 1, 0x94), (5378, 1, 0x3f000480)]),
    (0x9010, 2, 0x0, 0x0a57d442a2f066da, &[(37, 1, 0x5), (38, 1, 0x7d), (5378, 1, 0x3f000480)]),
    (0x9010, 3, 0x0, 0x9f578cfb2fd53b90, &[(37, 1, 0x5), (38, 1, 0x7d), (5378, 1, 0x3f000480)]),
    (0x9010, 4, 0x0, 0xfb1c97305a4b79d1, &[(37, 1, 0x6), (38, 1, 0x94), (5378, 1, 0x3f000480)]),
    (0x9010, 5, 0x0, 0x556f5daef0fc45f4, &[(37, 1, 0x6), (38, 1, 0x94), (5378, 1, 0x3f000480)]),
    (0x9010, 6, 0x0, 0x5681ec7720dcfd42, &[(37, 1, 0x5), (38, 1, 0x7d), (5378, 1, 0x3f000480)]),
    (0x9010, 7, 0x0, 0x39a7dbcb33bd8428, &[(37, 1, 0x5), (38, 1, 0x7d), (5378, 1, 0x3f000480)]),
    (0x9010, 8, 0x0, 0xbada26e36f45bfb9, &[(37, 1, 0x6), (38, 1, 0x94), (5378, 1, 0x3f000480)]),
    (0x9010, 9, 0x0, 0x5807cf33724a6cfc, &[(37, 1, 0x6), (38, 1, 0x94), (5378, 1, 0x3f000480)]),
    (0x9010, 10, 0x0, 0xe212e8e5ff7dd34b, &[(37, 1, 0x6), (38, 1, 0x94), (5378, 1, 0x3f000480)]),
    (0x9010, 11, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x9047)]),
    (0x9010, 12, 0x0, 0x5bf34f989592f61e, &[(12, 1, 0x9097), (37, 1, 0x1), (38, 1, 0x29), (323, 1, 0x4444)]),
    (0x9010, 13, 0x0, 0x1dd430a9e386cff4, &[(12, 1, 0x90e9), (37, 1, 0x2), (38, 1, 0x40)]),
    (0x9010, 14, 0x0, 0x87f11f709f12e35b, &[(12, 1, 0x9117), (37, 1, 0x4), (38, 1, 0x73), (5378, 1, 0x3f000480)]),
    (0x8e70, 0, 0x0, 0xab5b5463aad680bf, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x5), (38, 1, 0x51), (332, 1, 0x3f000380), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (5381, 1, 0x3f000280)]),
    (0x8e70, 1, 0x0, 0xab5b5463aad680bf, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x5), (38, 1, 0x51), (332, 1, 0x3f000380), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (5381, 1, 0x3f000280)]),
    (0x8e70, 2, 0x0, 0xab5b5463aad680bf, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x5), (38, 1, 0x51), (332, 1, 0x3f000380), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (5381, 1, 0x3f000280)]),
    (0x8e70, 3, 0x0, 0xfcc7649b8dc20411, &[(14, 1, 0x20), (32, 1, 0xc0000000), (33, 1, 0x7fff), (35, 1, 0xffffc000), (37, 1, 0x6), (38, 1, 0x6b), (332, 1, 0x3f000380), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (5381, 1, 0x3f000280)]),
    (0x8e70, 4, 0x0, 0x6b9670a8efb9847f, &[(14, 1, 0x25), (32, 1, 0xc0000000), (33, 1, 0x7fff), (34, 1, 0xfd000000), (35, 1, 0xbfff814a), (37, 1, 0x5), (38, 1, 0x51), (332, 1, 0x3f000380), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (5381, 1, 0x3f000280)]),
    (0x8e70, 5, 0x0, 0xd7986702e991fdef, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0xc3000000), (35, 1, 0xbffcf596), (37, 1, 0x5), (38, 1, 0x51), (332, 1, 0x3f000380), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (5381, 1, 0x3f000280), (5398, 1, 0x3a8355ad)]),
    (0x8e70, 6, 0x0, 0xc64ea593478ad58e, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x5), (38, 1, 0x51), (332, 1, 0x3f000380), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (5381, 1, 0x3f000280)]),
    (0x8e70, 7, 0x0, 0xab5b5463aad680bf, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x5), (38, 1, 0x51), (332, 1, 0x3f000380), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (5381, 1, 0x3f000280)]),
    (0x8e70, 8, 0x0, 0xbd47696d1d8f337a, &[(12, 1, 0x8f18), (37, 1, 0x2), (38, 1, 0x1c), (323, 1, 0x80004005), (5381, 1, 0x3f000280)]),
    (0x8e70, 9, 0x0, 0xc83b1e0d1402a716, &[(12, 1, 0x8e95), (37, 1, 0x1), (38, 1, 0xe)]),
    (0x8e70, 10, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x8e7f)]),
    (0x8e70, 11, 0x0, 0xab5b5463aad680bf, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x5), (38, 1, 0x51), (332, 1, 0x3f000380), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (431, 1, 0x0), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (465, 1, 0x0), (482, 1, 0x0), (5381, 1, 0x3f000280)]),
    (0x6940, 0, 0xe, 0x9fdea6dbc3e228fd, &[(37, 1, 0x3a6), (38, 1, 0x247c), (495, 1, 0x3), (498, 1, 0x3), (501, 1, 0x5), (559, 1, 0x3), (562, 1, 0x3), (565, 1, 0x5), (807, 1, 0x3), (810, 1, 0x3), (813, 1, 0x5), (883, 1, 0x3), (886, 1, 0x3), (889, 1, 0x5), (916, 1, 0x3), (919, 1, 0x3), (922, 1, 0x5), (1097, 1, 0x3), (1100, 1, 0x3), (1103, 1, 0x5), (1130, 1, 0x3), (1133, 1, 0x3), (1136, 1, 0x5), (1157, 1, 0x3), (1160, 1, 0x3), (1163, 1, 0x5), (1437, 1, 0x3), (1440, 1, 0x3), (1443, 1, 0x5), (1470, 1, 0x3), (1473, 1, 0x3), (1476, 1, 0x5), (1497, 1, 0x3), (1500, 1, 0x3), (1503, 1, 0x5), (1777, 1, 0x3), (1780, 1, 0x3), (1783, 1, 0x5), (1807, 1, 0x3), (1810, 1, 0x3), (1813, 1, 0x5), (1834, 1, 0x3), (1837, 1, 0x3), (1840, 1, 0x5), (1855, 1, 0x3), (1858, 1, 0x3), (1861, 1, 0x5), (1901, 1, 0x3), (1904, 1, 0x3), (1907, 1, 0x5), (2053, 1, 0x3), (2056, 1, 0x3), (2059, 1, 0x5), (2086, 1, 0x3), (2089, 1, 0x3), (2092, 1, 0x5), (2267, 1, 0x3), (2270, 1, 0x3), (2273, 1, 0x5), (2300, 1, 0x3), (2303, 1, 0x3), (2306, 1, 0x5), (2363, 1, 0x3), (2366, 1, 0x3), (2369, 1, 0x5), (2396, 1, 0x3), (2399, 1, 0x3), (2402, 1, 0x5), (2459, 1, 0x3), (2462, 1, 0x3), (2465, 1, 0x5), (2492, 1, 0x3), (2495, 1, 0x3), (2498, 1, 0x5), (2519, 1, 0x3), (2522, 1, 0x3), (2525, 1, 0x5), (2577, 1, 0x3), (2580, 1, 0x3), (2583, 1, 0x5), (2610, 1, 0x3), (2613, 1, 0x3), (2616, 1, 0x5), (2637, 1, 0x3), (2640, 1, 0x3), (2643, 1, 0x5), (5408, 1, 0x10036a30), (5409, 1, 0x10036a5c), (5410, 1, 0x10036a88), (5411, 1, 0x10036ae0), (5412, 1, 0x10036b38), (5413, 1, 0x10036b90), (5414, 1, 0x10036be8), (5415, 1, 0x10036c14), (5416, 1, 0x10036c6c), (5417, 1, 0x10036c98), (5418, 1, 0x10036cf0), (5419, 1, 0x10036d1c), (5420, 1, 0x10036d48), (5421, 1, 0x10036d74), (5422, 1, 0x1), (5423, 1, 0x2), (5424, 1, 0x3), (5425, 1, 0x4), (5426, 1, 0x5), (5427, 1, 0x6), (5428, 1, 0x7), (5429, 1, 0x8), (5430, 1, 0x9), (5431, 1, 0xa), (5432, 1, 0xb), (5433, 1, 0xc), (5434, 1, 0xd), (5435, 1, 0xe), (5462, 1, 0x1), (5472, 1, 0x7), (5643, 1, 0x4), (5644, 1, 0x2), (5646, 2, 0x2), (5658, 1, 0x5), (5659, 2, 0x3), (5668, 1, 0x16), (5669, 1, 0x2), (5670, 1, 0x1), (5671, 2, 0x2), (5673, 1, 0x1), (5678, 1, 0x1), (5683, 1, 0x5), (5684, 2, 0x3), (5693, 1, 0x7), (5694, 1, 0x2), (5696, 1, 0x2), (5697, 1, 0x1), (5708, 1, 0x5), (5709, 2, 0x3), (5718, 1, 0x1), (5719, 1, 0x2), (5720, 2, 0x1), (5733, 1, 0x5), (5734, 2, 0x3), (5743, 1, 0x1), (5746, 1, 0x1), (5768, 1, 0x1), (5771, 1, 0x1), (5793, 1, 0x1), (5796, 1, 0x1), (5818, 1, 0x1), (5821, 1, 0x1)]),
    (0x6940, 1, 0xe, 0x06781fc83f424935, &[(37, 1, 0x101), (38, 1, 0xa0a), (495, 1, 0x3), (498, 1, 0x3), (501, 1, 0x5), (559, 1, 0x3), (562, 1, 0x3), (565, 1, 0x5), (807, 1, 0x3), (810, 1, 0x3), (813, 1, 0x5), (1901, 1, 0x3), (1904, 1, 0x3), (1907, 1, 0x5), (2736, 1, 0x0), (2747, 1, 0x0), (2758, 1, 0x0), (2769, 1, 0x0), (2780, 1, 0x0), (2791, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2857, 1, 0x0), (2868, 1, 0x0), (2879, 1, 0x0), (2890, 1, 0x0), (2901, 1, 0x0), (2912, 1, 0x0), (5408, 1, 0x10036a30), (5409, 1, 0x10036a5c), (5410, 1, 0x10036a88), (5415, 1, 0x10036c14), (5416, 1, 0x10036c6c), (5422, 1, 0x1), (5423, 1, 0x2), (5424, 1, 0x3), (5429, 1, 0x4), (5430, 1, 0x5), (5462, 1, 0x1), (5472, 1, 0x7), (5643, 1, 0x4), (5644, 1, 0x2), (5646, 2, 0x2), (5658, 3, 0x1), (5668, 1, 0x1), (5671, 1, 0x1), (5693, 1, 0x1), (5696, 1, 0x1), (5718, 1, 0x1), (5721, 1, 0x1), (5743, 1, 0x1), (5746, 1, 0x1), (5768, 1, 0x1), (5771, 1, 0x1), (5793, 1, 0x1), (5796, 1, 0x1), (5818, 1, 0x1), (5821, 1, 0x1)]),
    (0x6940, 2, 0xe, 0xcba61e983a1e45dd, &[(37, 1, 0x20d), (38, 1, 0x1482), (495, 1, 0x3), (498, 1, 0x3), (501, 1, 0x5), (559, 1, 0x3), (562, 1, 0x3), (565, 1, 0x5), (807, 1, 0x3), (810, 1, 0x3), (813, 1, 0x5), (883, 1, 0x3), (886, 1, 0x3), (889, 1, 0x5), (916, 1, 0x3), (919, 1, 0x3), (922, 1, 0x5), (1901, 1, 0x3), (1904, 1, 0x3), (1907, 1, 0x5), (2053, 1, 0x3), (2056, 1, 0x3), (2059, 1, 0x5), (2086, 1, 0x3), (2089, 1, 0x3), (2092, 1, 0x5), (2267, 1, 0x3), (2270, 1, 0x3), (2273, 1, 0x5), (2300, 1, 0x3), (2303, 1, 0x3), (2306, 1, 0x5), (2363, 1, 0x3), (2366, 1, 0x3), (2369, 1, 0x5), (2396, 1, 0x3), (2399, 1, 0x3), (2402, 1, 0x5), (2758, 1, 0x0), (2769, 1, 0x0), (2780, 1, 0x0), (2791, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2868, 1, 0x0), (2901, 1, 0x0), (2912, 1, 0x0), (5408, 1, 0x10036a30), (5409, 1, 0x10036a5c), (5410, 1, 0x10036a88), (5411, 1, 0x10036ae0), (5415, 1, 0x10036c14), (5416, 1, 0x10036c6c), (5417, 1, 0x10036c98), (5418, 1, 0x10036cf0), (5419, 1, 0x10036d1c), (5422, 1, 0x1), (5423, 1, 0x2), (5424, 1, 0x3), (5425, 1, 0x4), (5429, 1, 0x5), (5430, 1, 0x6), (5431, 1, 0x7), (5432, 1, 0x8), (5433, 1, 0x9), (5462, 1, 0x1), (5472, 1, 0x7), (5643, 1, 0x17), (5644, 1, 0x2), (5645, 1, 0x1), (5646, 2, 0x2), (5648, 1, 0x1), (5658, 1, 0x5), (5659, 2, 0x3), (5668, 1, 0x4), (5669, 1, 0x2), (5671, 1, 0x3), (5672, 1, 0x2), (5683, 1, 0x5), (5684, 2, 0x3), (5693, 1, 0x1), (5696, 1, 0x1), (5718, 1, 0x1), (5721, 1, 0x1), (5743, 1, 0x1), (5746, 1, 0x1), (5768, 1, 0x1), (5771, 1, 0x1), (5793, 1, 0x1), (5796, 1, 0x1), (5818, 1, 0x1), (5821, 1, 0x1)]),
    (0x6940, 3, 0xe, 0xcbf29ce484222325, &[(2703, 1, 0x0), (2714, 1, 0x0), (2725, 1, 0x0), (2736, 1, 0x0), (2747, 1, 0x0), (2758, 1, 0x0), (2769, 1, 0x0), (2780, 1, 0x0), (2791, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2824, 1, 0x0), (2835, 1, 0x0), (2846, 1, 0x0), (2857, 1, 0x0), (2868, 1, 0x0), (2879, 1, 0x0), (2890, 1, 0x0), (2901, 1, 0x0), (2912, 1, 0x0)]),
    (0x6940, 4, 0xe, 0x9842a2202e921da3, &[(37, 1, 0xbe), (38, 1, 0x76c), (495, 1, 0x3), (498, 1, 0x2), (501, 1, 0x2), (559, 1, 0x3), (562, 1, 0x3), (565, 1, 0x5), (807, 1, 0x3), (810, 1, 0x3), (813, 1, 0x5), (2747, 1, 0x0), (2758, 1, 0x0), (2769, 1, 0x0), (2780, 1, 0x0), (2791, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2824, 1, 0x0), (2835, 1, 0x0), (2846, 1, 0x0), (2857, 1, 0x0), (2868, 1, 0x0), (2879, 1, 0x0), (2890, 1, 0x0), (2901, 1, 0x0), (2912, 1, 0x0), (5408, 1, 0x10036a30), (5409, 1, 0x10036a5c), (5410, 1, 0x10036a88), (5422, 1, 0x1), (5423, 1, 0x2), (5424, 1, 0x3), (5462, 1, 0x1), (5472, 1, 0x7), (5643, 1, 0x4), (5644, 1, 0x2), (5646, 1, 0x4), (5647, 1, 0x2), (5658, 1, 0x5), (5659, 2, 0x3), (5668, 1, 0x1), (5671, 1, 0x1), (5693, 1, 0x1), (5696, 1, 0x1), (5718, 1, 0x1), (5721, 1, 0x1), (5743, 1, 0x1), (5746, 1, 0x1), (5768, 1, 0x1), (5771, 1, 0x1), (5793, 1, 0x1), (5796, 1, 0x1), (5818, 1, 0x1), (5821, 1, 0x1)]),
    (0x6940, 5, 0xe, 0xb7a477c2cd5c43eb, &[(37, 1, 0xe5), (38, 1, 0x8f2), (495, 1, 0x3), (501, 1, 0x2), (559, 1, 0x3), (562, 1, 0x3), (565, 1, 0x5), (807, 1, 0x3), (810, 1, 0x3), (813, 1, 0x5), (2747, 1, 0x0), (2758, 1, 0x0), (2769, 1, 0x0), (2780, 1, 0x0), (2791, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2824, 1, 0x0), (2835, 1, 0x0), (2846, 1, 0x0), (2857, 1, 0x0), (2868, 1, 0x0), (2879, 1, 0x0), (2890, 1, 0x0), (2901, 1, 0x0), (2912, 1, 0x0), (5408, 1, 0x10036a30), (5409, 1, 0x10036a5c), (5410, 1, 0x10036a88), (5422, 1, 0x1), (5423, 1, 0x2), (5424, 1, 0x3), (5462, 1, 0x1), (5472, 1, 0x7), (5643, 1, 0x4), (5644, 1, 0x2), (5646, 1, 0x4), (5647, 1, 0x2), (5658, 1, 0x5), (5659, 2, 0x3), (5668, 1, 0x1), (5671, 1, 0x1), (5693, 1, 0x1), (5696, 1, 0x1), (5718, 1, 0x1), (5721, 1, 0x1), (5743, 1, 0x1), (5746, 1, 0x1), (5768, 1, 0x1), (5771, 1, 0x1), (5793, 1, 0x1), (5796, 1, 0x1), (5818, 1, 0x1), (5821, 1, 0x1)]),
    (0x6940, 6, 0xe, 0x434bc999a54aaa00, &[(37, 1, 0x345), (38, 1, 0x20b2), (323, 1, 0x80004005), (2703, 1, 0x0), (2714, 1, 0x0), (2747, 1, 0x0), (2758, 1, 0x0), (2769, 1, 0x0), (2780, 1, 0x0), (2791, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2824, 1, 0x0), (2835, 1, 0x0), (2846, 1, 0x0), (2857, 1, 0x0), (2868, 1, 0x0), (2879, 1, 0x0), (2890, 1, 0x0), (2901, 1, 0x0), (2912, 1, 0x0), (5462, 1, 0x1), (5472, 1, 0x7), (5643, 2, 0x2), (5646, 2, 0x2), (5658, 3, 0x1), (5668, 1, 0x4), (5669, 1, 0x1), (5671, 1, 0x4), (5672, 1, 0x1), (5683, 3, 0x1), (5693, 1, 0x1), (5696, 1, 0x1), (5718, 1, 0x1), (5721, 1, 0x1), (5743, 1, 0x1), (5746, 1, 0x1), (5768, 1, 0x1), (5771, 1, 0x1), (5793, 1, 0x1), (5796, 1, 0x1), (5818, 1, 0x1), (5821, 1, 0x1)]),
    (0x6940, 7, 0xe, 0x4016bea291cfd4e5, &[(37, 1, 0x371), (38, 1, 0x226a), (810, 1, 0x2), (813, 1, 0x2), (886, 1, 0x2), (889, 1, 0x2), (919, 1, 0x2), (922, 1, 0x2), (1100, 1, 0x2), (1103, 1, 0x2), (1133, 1, 0x2), (1136, 1, 0x2), (1160, 1, 0x2), (1163, 1, 0x2), (1440, 1, 0x2), (1443, 1, 0x2), (1473, 1, 0x2), (1476, 1, 0x2), (1500, 1, 0x2), (1503, 1, 0x2), (1780, 1, 0x2), (1783, 1, 0x2), (1810, 1, 0x2), (1813, 1, 0x2), (1837, 1, 0x2), (1840, 1, 0x2), (1858, 1, 0x2), (1861, 1, 0x2), (1904, 1, 0x2), (1907, 1, 0x2), (2056, 1, 0x2), (2059, 1, 0x2), (2089, 1, 0x2), (2092, 1, 0x2), (2270, 1, 0x2), (2273, 1, 0x2), (2303, 1, 0x2), (2306, 1, 0x2), (2366, 1, 0x2), (2369, 1, 0x2), (2399, 1, 0x2), (2402, 1, 0x2), (2462, 1, 0x2), (2465, 1, 0x2), (2495, 1, 0x2), (2498, 1, 0x2), (2522, 1, 0x2), (2525, 1, 0x2), (2580, 1, 0x2), (2583, 1, 0x2), (2613, 1, 0x2), (2616, 1, 0x2), (2640, 1, 0x2), (2643, 1, 0x2), (2725, 1, 0x1), (5408, 1, 0x10036a30), (5410, 1, 0x10036a88), (5411, 1, 0x10036ae0), (5412, 1, 0x10036b38), (5413, 1, 0x10036b90), (5414, 1, 0x10036be8), (5415, 1, 0x10036c14), (5416, 1, 0x10036c6c), (5417, 1, 0x10036c98), (5418, 1, 0x10036cf0), (5419, 1, 0x10036d1c), (5420, 1, 0x10036d48), (5421, 1, 0x10036d74), (5422, 1, 0x1), (5424, 1, 0x2), (5425, 1, 0x3), (5426, 1, 0x4), (5427, 1, 0x5), (5428, 1, 0x6), (5429, 1, 0x7), (5430, 1, 0x8), (5431, 1, 0x9), (5432, 1, 0xa), (5433, 1, 0xb), (5434, 1, 0xc), (5435, 1, 0xd), (5462, 1, 0x1), (5472, 1, 0x7), (5643, 1, 0x4), (5644, 1, 0x2), (5646, 2, 0x2), (5658, 2, 0x2), (5660, 1, 0x1), (5668, 1, 0x16), (5669, 1, 0x2), (5670, 1, 0x1), (5671, 2, 0x2), (5673, 1, 0x1), (5678, 1, 0x1), (5683, 2, 0x2), (5685, 1, 0x1), (5693, 1, 0x7), (5694, 1, 0x2), (5696, 1, 0x2), (5697, 1, 0x1), (5708, 2, 0x2), (5710, 1, 0x1), (5718, 1, 0x1), (5719, 1, 0x2), (5720, 2, 0x1), (5733, 2, 0x2), (5735, 1, 0x1), (5743, 1, 0x1), (5746, 1, 0x1), (5768, 1, 0x1), (5771, 1, 0x1), (5793, 1, 0x1), (5796, 1, 0x1), (5818, 1, 0x1), (5821, 1, 0x1)]),
    (0x6940, 8, 0xe, 0xcbf29ce484222325, &[]),
    (0x6940, 9, 0xe, 0x3ff68f81e506535d, &[(37, 1, 0x37c), (38, 1, 0x22d8), (559, 1, 0x3), (562, 1, 0x3), (565, 1, 0x5), (807, 1, 0x3), (810, 1, 0x3), (813, 1, 0x5), (883, 1, 0x3), (886, 1, 0x3), (889, 1, 0x5), (916, 1, 0x3), (919, 1, 0x3), (922, 1, 0x5), (1097, 1, 0x3), (1100, 1, 0x3), (1103, 1, 0x5), (1130, 1, 0x3), (1133, 1, 0x3), (1136, 1, 0x5), (1157, 1, 0x3), (1160, 1, 0x3), (1163, 1, 0x5), (1437, 1, 0x3), (1440, 1, 0x3), (1443, 1, 0x5), (1470, 1, 0x3), (1473, 1, 0x3), (1476, 1, 0x5), (1497, 1, 0x3), (1500, 1, 0x3), (1503, 1, 0x5), (1777, 1, 0x3), (1780, 1, 0x3), (1783, 1, 0x5), (1807, 1, 0x3), (1810, 1, 0x3), (1813, 1, 0x5), (1834, 1, 0x3), (1837, 1, 0x3), (1840, 1, 0x5), (1855, 1, 0x3), (1858, 1, 0x3), (1861, 1, 0x5), (1901, 1, 0x3), (1904, 1, 0x3), (1907, 1, 0x5), (2053, 1, 0x3), (2056, 1, 0x3), (2059, 1, 0x5), (2086, 1, 0x3), (2089, 1, 0x3), (2092, 1, 0x5), (2267, 1, 0x3), (2270, 1, 0x3), (2273, 1, 0x5), (2300, 1, 0x3), (2303, 1, 0x3), (2306, 1, 0x5), (2363, 1, 0x3), (2366, 1, 0x3), (2369, 1, 0x5), (2396, 1, 0x3), (2399, 1, 0x3), (2402, 1, 0x5), (2459, 1, 0x3), (2462, 1, 0x3), (2465, 1, 0x5), (2492, 1, 0x3), (2495, 1, 0x3), (2498, 1, 0x5), (2519, 1, 0x3), (2522, 1, 0x3), (2525, 1, 0x5), (2577, 1, 0x3), (2580, 1, 0x3), (2583, 1, 0x5), (2610, 1, 0x3), (2613, 1, 0x3), (2616, 1, 0x5), (2637, 1, 0x3), (2640, 1, 0x3), (2643, 1, 0x5), (5408, 1, 0x10036a30), (5409, 1, 0x10036a5c), (5410, 1, 0x10036a88), (5411, 1, 0x10036ae0), (5412, 1, 0x10036b38), (5413, 1, 0x10036b90), (5414, 1, 0x10036be8), (5415, 1, 0x10036c14), (5416, 1, 0x10036c6c), (5417, 1, 0x10036c98), (5418, 1, 0x10036cf0), (5419, 1, 0x10036d1c), (5420, 1, 0x10036d48), (5421, 1, 0x10036d74), (5422, 1, 0x1), (5423, 1, 0x2), (5424, 1, 0x3), (5425, 1, 0x4), (5426, 1, 0x5), (5427, 1, 0x6), (5428, 1, 0x7), (5429, 1, 0x8), (5430, 1, 0x9), (5431, 1, 0xa), (5432, 1, 0xb), (5433, 1, 0xc), (5434, 1, 0xd), (5435, 1, 0xe), (5462, 1, 0x1), (5472, 1, 0x7), (5643, 1, 0x4), (5644, 1, 0x2), (5646, 2, 0x2), (5658, 1, 0x5), (5659, 2, 0x3), (5668, 1, 0x16), (5669, 1, 0x2), (5670, 1, 0x1), (5671, 2, 0x2), (5673, 1, 0x1), (5678, 1, 0x1), (5683, 1, 0x5), (5684, 2, 0x3), (5693, 1, 0x7), (5694, 1, 0x2), (5696, 1, 0x2), (5697, 1, 0x1), (5708, 1, 0x5), (5709, 2, 0x3), (5718, 1, 0x1), (5719, 1, 0x2), (5720, 2, 0x1), (5733, 1, 0x5), (5734, 2, 0x3), (5743, 1, 0x1), (5746, 1, 0x1), (5768, 1, 0x1), (5771, 1, 0x1), (5793, 1, 0x1), (5796, 1, 0x1), (5818, 1, 0x1), (5821, 1, 0x1)]),
    (0x6940, 10, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x6a43), (495, 1, 0x3), (5660, 1, 0x3)]),
    (0x6be0, 0, 0x8, 0x9ad74b9d5041ad47, &[(37, 1, 0x1bd), (38, 1, 0x1162), (5454, 1, 0x1), (5462, 1, 0x1), (5463, 1, 0x0), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5471, 1, 0x1), (5472, 1, 0x7), (5474, 1, 0x0), (5476, 1, 0x1), (5584, 1, 0x0), (5643, 1, 0x101), (5644, 1, 0x102), (5645, 1, 0x103), (5646, 1, 0x104), (5647, 1, 0x105), (5648, 1, 0x106), (5649, 1, 0x107), (5650, 1, 0x108), (5651, 1, 0x109), (5652, 1, 0x10a), (5653, 1, 0x10b), (5654, 1, 0x10c), (5655, 1, 0x10d), (5656, 1, 0x10e), (5657, 1, 0x10f), (5658, 1, 0x110), (5659, 1, 0x111), (5660, 1, 0x112), (5661, 1, 0x113), (5662, 1, 0x114), (5663, 1, 0x115), (5664, 1, 0x116), (5665, 1, 0x117), (5666, 1, 0x118), (5668, 1, 0x11a), (5669, 1, 0x11b), (5670, 1, 0x11c), (5671, 1, 0x11d), (5672, 1, 0x11e), (5673, 1, 0x11f), (5674, 1, 0x120), (5675, 1, 0x121), (5676, 1, 0x122), (5677, 1, 0x123), (5678, 1, 0x124), (5679, 1, 0x125), (5680, 1, 0x126), (5681, 1, 0x127), (5682, 1, 0x128), (5683, 1, 0x129), (5684, 1, 0x12a), (5685, 1, 0x12b), (5686, 1, 0x12c), (5687, 1, 0x12d), (5688, 1, 0x12e), (5689, 1, 0x12f), (5690, 1, 0x130), (5691, 1, 0x131), (5693, 1, 0x133), (5694, 1, 0x134), (5695, 1, 0x135), (5696, 1, 0x136), (5697, 1, 0x137), (5698, 1, 0x138), (5699, 1, 0x139), (5700, 1, 0x13a), (5701, 1, 0x13b), (5702, 1, 0x13c), (5703, 1, 0x13d), (5704, 1, 0x13e), (5705, 1, 0x13f), (5706, 1, 0x140), (5707, 1, 0x141), (5708, 1, 0x142), (5709, 1, 0x143), (5710, 1, 0x144), (5711, 1, 0x145), (5712, 1, 0x146), (5713, 1, 0x147), (5714, 1, 0x148), (5715, 1, 0x149), (5716, 1, 0x14a), (5718, 1, 0x14c), (5719, 1, 0x14d), (5720, 1, 0x14e), (5721, 1, 0x14f), (5722, 1, 0x150), (5723, 1, 0x151), (5724, 1, 0x152), (5725, 1, 0x153), (5726, 1, 0x154), (5727, 1, 0x155), (5728, 1, 0x156), (5729, 1, 0x157), (5730, 1, 0x158), (5731, 1, 0x159), (5732, 1, 0x15a), (5733, 1, 0x15b), (5734, 1, 0x15c), (5735, 1, 0x15d), (5736, 1, 0x15e), (5737, 1, 0x15f), (5738, 1, 0x160), (5739, 1, 0x161), (5740, 1, 0x162), (5741, 1, 0x163), (5743, 1, 0x165), (5744, 1, 0x166), (5745, 1, 0x167), (5746, 1, 0x168), (5747, 1, 0x169), (5748, 1, 0x16a), (5749, 1, 0x16b), (5750, 1, 0x16c), (5751, 1, 0x16d), (5752, 1, 0x16e), (5753, 1, 0x16f), (5754, 1, 0x170), (5755, 1, 0x171), (5756, 1, 0x172), (5757, 1, 0x173), (5758, 1, 0x174), (5759, 1, 0x175), (5760, 1, 0x176), (5761, 1, 0x177), (5762, 1, 0x178), (5763, 1, 0x179), (5764, 1, 0x17a), (5765, 1, 0x17b), (5766, 1, 0x17c), (5768, 1, 0x17e), (5769, 1, 0x17f), (5770, 1, 0x180), (5771, 1, 0x181), (5772, 1, 0x182), (5773, 1, 0x183), (5774, 1, 0x184), (5775, 1, 0x185), (5776, 1, 0x186), (5777, 1, 0x187), (5778, 1, 0x188), (5779, 1, 0x189), (5780, 1, 0x18a), (5781, 1, 0x18b), (5782, 1, 0x18c), (5783, 1, 0x18d), (5784, 1, 0x18e), (5785, 1, 0x18f), (5786, 1, 0x190), (5787, 1, 0x191), (5788, 1, 0x192), (5789, 1, 0x193), (5790, 1, 0x194), (5791, 1, 0x195), (5793, 1, 0x197), (5794, 1, 0x198), (5795, 1, 0x199), (5796, 1, 0x19a), (5797, 1, 0x19b), (5798, 1, 0x19c), (5799, 1, 0x19d), (5800, 1, 0x19e), (5801, 1, 0x19f), (5802, 1, 0x1a0), (5803, 1, 0x1a1), (5804, 1, 0x1a2), (5805, 1, 0x1a3), (5806, 1, 0x1a4), (5807, 1, 0x1a5), (5808, 1, 0x1a6), (5809, 1, 0x1a7), (5810, 1, 0x1a8), (5811, 1, 0x1a9), (5812, 1, 0x1aa), (5813, 1, 0x1ab), (5814, 1, 0x1ac), (5815, 1, 0x1ad), (5816, 1, 0x1ae), (5818, 1, 0x1b0), (5819, 1, 0x1b1), (5820, 1, 0x1b2), (5821, 1, 0x1b3), (5822, 1, 0x1b4), (5823, 1, 0x1b5), (5824, 1, 0x1b6), (5825, 1, 0x1b7), (5826, 1, 0x1b8), (5827, 1, 0x1b9), (5828, 1, 0x1ba), (5829, 1, 0x1bb), (5830, 1, 0x1bc), (5831, 1, 0x1bd), (5832, 1, 0x1be), (5833, 1, 0x1bf), (5834, 1, 0x1c0), (5835, 1, 0x1c1), (5836, 1, 0x1c2), (5837, 1, 0x1c3), (5838, 1, 0x1c4), (5839, 1, 0x1c5), (5840, 1, 0x1c6), (5841, 1, 0x1c7)]),
    (0x6be0, 1, 0x1, 0x6dd2386b538d044e, &[(37, 1, 0x115), (38, 1, 0xad2), (5454, 1, 0x1), (5462, 1, 0x1), (5463, 1, 0x0), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 2, 0x0), (5476, 1, 0x1), (5584, 1, 0x0), (5643, 1, 0x101), (5644, 1, 0x102), (5645, 1, 0x103), (5646, 1, 0x104), (5647, 1, 0x105), (5648, 1, 0x106), (5649, 1, 0x107), (5650, 1, 0x108), (5651, 1, 0x109), (5652, 1, 0x10a), (5653, 1, 0x10b), (5654, 1, 0x10c), (5655, 1, 0x10d), (5656, 1, 0x10e), (5657, 1, 0x10f), (5658, 1, 0x110), (5659, 1, 0x111), (5660, 1, 0x112), (5661, 1, 0x113), (5662, 1, 0x114), (5663, 1, 0x115), (5664, 1, 0x116), (5665, 1, 0x117), (5666, 1, 0x118)]),
    (0x6be0, 2, 0x0, 0xe045045cb608b747, &[(37, 1, 0xfd), (38, 1, 0x9e2), (5454, 1, 0x1), (5462, 1, 0x1), (5463, 1, 0x0), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5471, 1, 0x1), (5472, 1, 0x7), (5474, 1, 0x0), (5476, 1, 0x1), (5584, 1, 0x0)]),
    (0x6be0, 3, 0x8, 0x9ad74b9d5041ad47, &[(37, 1, 0x1bd), (38, 1, 0x1162), (5454, 1, 0x1), (5462, 1, 0x1), (5463, 1, 0x0), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5471, 1, 0x1), (5472, 1, 0x7), (5474, 1, 0x0), (5476, 1, 0x1), (5584, 1, 0x0), (5643, 1, 0x101), (5644, 1, 0x102), (5645, 1, 0x103), (5647, 1, 0x105), (5648, 1, 0x106), (5649, 1, 0x107), (5650, 1, 0x108), (5651, 1, 0x109), (5652, 1, 0x10a), (5653, 1, 0x10b), (5654, 1, 0x10c), (5655, 1, 0x10d), (5656, 1, 0x10e), (5657, 1, 0x10f), (5658, 1, 0x110), (5659, 1, 0x111), (5660, 1, 0x112), (5661, 1, 0x113), (5662, 1, 0x114), (5663, 1, 0x115), (5664, 1, 0x116), (5665, 1, 0x117), (5666, 1, 0x118), (5668, 1, 0x11a), (5669, 1, 0x11b), (5670, 1, 0x11c), (5671, 1, 0x11d), (5672, 1, 0x11e), (5673, 1, 0x11f), (5674, 1, 0x120), (5675, 1, 0x121), (5676, 1, 0x122), (5677, 1, 0x123), (5678, 1, 0x124), (5679, 1, 0x125), (5680, 1, 0x126), (5681, 1, 0x127), (5682, 1, 0x128), (5683, 1, 0x129), (5684, 1, 0x12a), (5685, 1, 0x12b), (5686, 1, 0x12c), (5687, 1, 0x12d), (5688, 1, 0x12e), (5689, 1, 0x12f), (5690, 1, 0x130), (5691, 1, 0x131), (5693, 1, 0x133), (5694, 1, 0x134), (5695, 1, 0x135), (5696, 1, 0x136), (5697, 1, 0x137), (5698, 1, 0x138), (5699, 1, 0x139), (5700, 1, 0x13a), (5701, 1, 0x13b), (5702, 1, 0x13c), (5703, 1, 0x13d), (5704, 1, 0x13e), (5705, 1, 0x13f), (5706, 1, 0x140), (5707, 1, 0x141), (5708, 1, 0x142), (5709, 1, 0x143), (5710, 1, 0x144), (5711, 1, 0x145), (5712, 1, 0x146), (5713, 1, 0x147), (5714, 1, 0x148), (5715, 1, 0x149), (5716, 1, 0x14a), (5718, 1, 0x14c), (5719, 1, 0x14d), (5720, 1, 0x14e), (5721, 1, 0x14f), (5722, 1, 0x150), (5723, 1, 0x151), (5724, 1, 0x152), (5725, 1, 0x153), (5726, 1, 0x154), (5727, 1, 0x155), (5728, 1, 0x156), (5729, 1, 0x157), (5730, 1, 0x158), (5731, 1, 0x159), (5732, 1, 0x15a), (5733, 1, 0x15b), (5734, 1, 0x15c), (5735, 1, 0x15d), (5736, 1, 0x15e), (5737, 1, 0x15f), (5738, 1, 0x160), (5739, 1, 0x161), (5740, 1, 0x162), (5741, 1, 0x163), (5743, 1, 0x165), (5744, 1, 0x166), (5745, 1, 0x167), (5746, 1, 0x168), (5747, 1, 0x169), (5748, 1, 0x16a), (5749, 1, 0x16b), (5750, 1, 0x16c), (5751, 1, 0x16d), (5752, 1, 0x16e), (5753, 1, 0x16f), (5754, 1, 0x170), (5755, 1, 0x171), (5756, 1, 0x172), (5757, 1, 0x173), (5758, 1, 0x174), (5759, 1, 0x175), (5760, 1, 0x176), (5761, 1, 0x177), (5762, 1, 0x178), (5763, 1, 0x179), (5764, 1, 0x17a), (5765, 1, 0x17b), (5766, 1, 0x17c), (5768, 1, 0x17e), (5769, 1, 0x17f), (5770, 1, 0x180), (5771, 1, 0x181), (5772, 1, 0x182), (5773, 1, 0x183), (5774, 1, 0x184), (5775, 1, 0x185), (5776, 1, 0x186), (5777, 1, 0x187), (5778, 1, 0x188), (5779, 1, 0x189), (5780, 1, 0x18a), (5781, 1, 0x18b), (5782, 1, 0x18c), (5783, 1, 0x18d), (5784, 1, 0x18e), (5785, 1, 0x18f), (5786, 1, 0x190), (5787, 1, 0x191), (5788, 1, 0x192), (5789, 1, 0x193), (5790, 1, 0x194), (5791, 1, 0x195), (5793, 1, 0x197), (5794, 1, 0x198), (5795, 1, 0x199), (5796, 1, 0x19a), (5797, 1, 0x19b), (5798, 1, 0x19c), (5799, 1, 0x19d), (5800, 1, 0x19e), (5801, 1, 0x19f), (5802, 1, 0x1a0), (5803, 1, 0x1a1), (5804, 1, 0x1a2), (5805, 1, 0x1a3), (5806, 1, 0x1a4), (5807, 1, 0x1a5), (5808, 1, 0x1a6), (5809, 1, 0x1a7), (5810, 1, 0x1a8), (5811, 1, 0x1a9), (5812, 1, 0x1aa), (5813, 1, 0x1ab), (5814, 1, 0x1ac), (5815, 1, 0x1ad), (5816, 1, 0x1ae), (5818, 1, 0x1b0), (5819, 1, 0x1b1), (5820, 1, 0x1b2), (5821, 1, 0x1b3), (5822, 1, 0x1b4), (5823, 1, 0x1b5), (5824, 1, 0x1b6), (5825, 1, 0x1b7), (5826, 1, 0x1b8), (5827, 1, 0x1b9), (5828, 1, 0x1ba), (5829, 1, 0x1bb), (5830, 1, 0x1bc), (5831, 1, 0x1bd), (5832, 1, 0x1be), (5833, 1, 0x1bf), (5834, 1, 0x1c0), (5835, 1, 0x1c1), (5836, 1, 0x1c2), (5837, 1, 0x1c3), (5838, 1, 0x1c4), (5839, 1, 0x1c5), (5840, 1, 0x1c6), (5841, 1, 0x1c7)]),
    (0x6be0, 4, 0x2, 0x0fb45c53cf8f60a7, &[(37, 1, 0x12d), (38, 1, 0xbc2), (5454, 1, 0x1), (5462, 1, 0x1), (5463, 1, 0x0), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5471, 1, 0x1), (5472, 1, 0x7), (5474, 1, 0x0), (5476, 1, 0x1), (5584, 1, 0x0), (5643, 1, 0x101), (5644, 1, 0x102), (5645, 1, 0x103), (5646, 1, 0x104), (5647, 1, 0x105), (5648, 1, 0x106), (5649, 1, 0x107), (5650, 1, 0x108), (5651, 1, 0x109), (5652, 1, 0x10a), (5653, 1, 0x10b), (5654, 1, 0x10c), (5655, 1, 0x10d), (5656, 1, 0x10e), (5657, 1, 0x10f), (5658, 1, 0x110), (5659, 1, 0x111), (5660, 1, 0x112), (5661, 1, 0x113), (5662, 1, 0x114), (5663, 1, 0x115), (5664, 1, 0x116), (5665, 1, 0x117), (5666, 1, 0x118), (5668, 1, 0x11a), (5669, 1, 0x11b), (5670, 1, 0x11c), (5671, 1, 0x11d), (5672, 1, 0x11e), (5673, 1, 0x11f), (5674, 1, 0x120), (5675, 1, 0x121), (5676, 1, 0x122), (5677, 1, 0x123), (5678, 1, 0x124), (5679, 1, 0x125), (5680, 1, 0x126), (5681, 1, 0x127), (5682, 1, 0x128), (5683, 1, 0x129), (5684, 1, 0x12a), (5685, 1, 0x12b), (5686, 1, 0x12c), (5687, 1, 0x12d), (5688, 1, 0x12e), (5689, 1, 0x12f), (5690, 1, 0x130), (5691, 1, 0x131)]),
    (0x6be0, 5, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x6c62), (5454, 1, 0x1), (5462, 1, 0x1), (5463, 1, 0x0), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5471, 1, 0x1), (5472, 1, 0x7), (5474, 1, 0x0), (5476, 1, 0x1), (5584, 1, 0x0)]),
    (0x9160, 0, 0x0, 0x538e66df09d9e85e, &[(37, 1, 0x20), (38, 1, 0x140), (332, 1, 0x0), (5378, 4, 0x0), (5402, 4, 0x0), (5422, 14, 0x0), (5842, 1, 0x0), (5846, 1, 0x0), (5848, 2, 0x0), (5853, 1, 0x0), (5855, 2, 0x0), (5860, 1, 0x0), (5862, 2, 0x0), (5867, 1, 0x0), (5869, 2, 0x0), (5874, 1, 0x0), (5876, 2, 0x0), (5881, 1, 0x0), (5883, 1, 0x0)]),
    (0x9160, 1, 0x0, 0x85d57540cba72730, &[(37, 1, 0x1f), (38, 1, 0x136), (332, 1, 0x0), (5378, 4, 0x0), (5402, 4, 0x0), (5422, 14, 0x0), (5842, 1, 0x0), (5846, 1, 0x0), (5848, 2, 0x0), (5853, 1, 0x0), (5855, 2, 0x0), (5860, 1, 0x0), (5862, 2, 0x0), (5867, 1, 0x0), (5869, 2, 0x0), (5874, 1, 0x0), (5876, 2, 0x0), (5881, 1, 0x0), (5883, 1, 0x0)]),
    (0x9160, 2, 0x3f000100, 0x087e41ea3618a1bc, &[(37, 1, 0x1f), (38, 1, 0x136), (332, 1, 0x0), (5378, 4, 0x0), (5402, 4, 0x0), (5422, 14, 0x0), (5842, 1, 0x0), (5846, 1, 0x0), (5848, 2, 0x0), (5853, 1, 0x0), (5855, 2, 0x0), (5860, 1, 0x0), (5862, 2, 0x0), (5867, 1, 0x0), (5869, 2, 0x0), (5874, 1, 0x0), (5876, 2, 0x0), (5881, 1, 0x0), (5883, 1, 0x0)]),
    (0x9160, 3, 0x0, 0x67cc14811cd8abfa, &[(37, 1, 0x1e), (38, 1, 0x12c), (332, 1, 0x0), (5378, 4, 0x0), (5402, 4, 0x0), (5422, 14, 0x0), (5842, 1, 0x0), (5846, 1, 0x0), (5848, 2, 0x0), (5853, 1, 0x0), (5855, 2, 0x0), (5860, 1, 0x0), (5862, 2, 0x0), (5867, 1, 0x0), (5869, 2, 0x0), (5874, 1, 0x0), (5876, 2, 0x0), (5881, 1, 0x0), (5883, 1, 0x0)]),
    (0x9160, 4, 0x0, 0x9a52fdbc700db622, &[(37, 1, 0x5), (38, 1, 0x32), (332, 1, 0x0), (5380, 1, 0x0), (5403, 1, 0x0), (5424, 1, 0x0), (5856, 1, 0x0), (5860, 1, 0x0), (5862, 1, 0x0)]),
    (0x9160, 5, 0x0, 0xcbf29ce484222325, &[]),
    (0x9160, 6, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x91f2)]),
    (0x9160, 7, 0x0, 0xcbf29ce484222325, &[(12, 1, 0x91bc)]),
    (0x6580, 0, 0x0, 0x55a07d48c16555dc, &[(37, 1, 0x8), (38, 1, 0x50), (144, 1, 0x0), (330, 1, 0x0), (332, 1, 0x0), (336, 1, 0x0), (5376, 1, 0x100315e0), (5379, 2, 0x0), (5926, 1, 0x0), (5928, 1, 0x0)]),
    (0x6580, 1, 0x0, 0x81cb00a8b12a3208, &[(37, 1, 0x5), (38, 1, 0x32), (144, 1, 0x0), (330, 1, 0x0), (336, 1, 0x0), (5376, 1, 0x100315e0), (5926, 1, 0x0), (5928, 1, 0x0)]),
    (0x6580, 2, 0x0, 0x76b20f9bed39a96c, &[(37, 1, 0x1), (38, 1, 0xa), (5376, 1, 0x100315e0)]),
    (0x6580, 3, 0x0, 0x76b20f9bed39a96c, &[(37, 1, 0x1), (38, 1, 0xa), (5376, 1, 0x100315e0)]),
    (0x7d80, 0, 0x1, 0xcbf29ce484222325, &[(5377, 1, 0x1)]),
    (0x7d80, 1, 0x4, 0xcbf29ce484222325, &[(5377, 1, 0x4)]),
    (0x7d80, 2, 0x0, 0x69ebe5da68a1d0f5, &[(37, 1, 0x3), (38, 1, 0x1e), (322, 1, 0x0), (330, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x0)]),
    (0x7d80, 3, 0xffffffff, 0x69ebe5da68a1d0f5, &[(37, 1, 0x3), (38, 1, 0x1e), (322, 1, 0x0), (330, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0xffffffff)]),
    (0x7d80, 4, 0x80000000, 0x69ebe5da68a1d0f5, &[(37, 1, 0x3), (38, 1, 0x1e), (322, 1, 0x0), (330, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x80000000)]),
    (0x4c70, 0, 0x1, 0xcbf29ce484222325, &[]),
    (0x4c70, 1, 0x1, 0xcbf29ce484222325, &[]),
    (0x4c70, 2, 0x1, 0x3a265aed93016a66, &[(37, 1, 0x1), (38, 1, 0xe), (330, 1, 0x3f000180)]),
    (0x4c70, 3, 0x1, 0x0fad8879c9b7500b, &[(37, 1, 0x3), (38, 1, 0x26)]),
    (0x4c70, 4, 0x1, 0x8ea4ed9d2a52ee70, &[(37, 1, 0x4), (38, 1, 0x34)]),
    (0x4c70, 5, 0x0, 0x051195225a58af5b, &[(37, 1, 0x5), (38, 1, 0x5d), (330, 1, 0x3f000180)]),
    (0x4c70, 6, 0x1, 0x066941bd31285628, &[(37, 1, 0xe), (38, 1, 0xbb), (327, 1, 0x3e004000), (329, 1, 0x1), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 7, 0x1, 0xf9776a110bf53e77, &[(37, 1, 0xe), (38, 1, 0xbb), (327, 1, 0x3e004000), (329, 1, 0x1), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 3, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 8, 0x1, 0xf9776a110bf53e77, &[(37, 1, 0xe), (38, 1, 0xbb), (327, 1, 0x3e004000), (329, 1, 0x1), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 9, 0x1, 0xc3262ec056e2c617, &[(37, 1, 0xe), (38, 1, 0xbb), (326, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0xa4665c60), (9784, 1, 0x11cf2717), (9785, 1, 0xa000268d), (9786, 1, 0x56ca1ac9), (9794, 2, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 10, 0x1, 0x93c8996982744066, &[(37, 1, 0xa), (38, 1, 0x92), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77)]),
    (0x4c70, 11, 0x1, 0x066941bd31285628, &[(37, 1, 0xe), (38, 1, 0xbb), (329, 1, 0x2), (6726, 1, 0x3e004000), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 12, 0x1, 0x066941bd31285628, &[(37, 1, 0xe), (38, 1, 0xbb), (329, 1, 0x3), (7110, 1, 0x3e004000), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 13, 0x1, 0x154fa74184a2623c, &[(37, 1, 0x10), (38, 1, 0xcf), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 14, 0x1, 0x066941bd31285628, &[(37, 1, 0xe), (38, 1, 0xbb), (329, 1, 0x2), (6726, 1, 0x3e004000), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 15, 0x1, 0x066941bd31285628, &[(37, 1, 0xe), (38, 1, 0xbb), (329, 1, 0x2), (6726, 1, 0x3e004000), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 16, 0x1, 0x066941bd31285628, &[(37, 1, 0xe), (38, 1, 0xbb), (329, 1, 0x2), (6726, 1, 0x3e004000), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 17, 0x1, 0x066941bd31285628, &[(37, 1, 0xe), (38, 1, 0xbb), (329, 1, 0x2), (6726, 1, 0x3e004000), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 18, 0x1, 0x066941bd31285628, &[(37, 1, 0xe), (38, 1, 0xbb), (329, 1, 0x2), (6726, 1, 0x3e004000), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 19, 0x1, 0x066941bd31285628, &[(37, 1, 0xe), (38, 1, 0xbb), (329, 1, 0x2), (6726, 1, 0x3e004000), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 20, 0x1, 0x154fa74184a2623c, &[(37, 1, 0x10), (38, 1, 0xcf), (9472, 1, 0x11111111), (9473, 1, 0x22222222), (9474, 1, 0x33333333), (9475, 1, 0x44444444), (9476, 1, 0x3e004000), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 1, 0x1), (9795, 1, 0x1), (9796, 1, 0x2), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4c70, 21, 0x1, 0x174d54bb3aa7f186, &[(37, 1, 0x10), (38, 1, 0xcf), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x20797261), (9480, 1, 0x70736944), (9481, 1, 0x2079616c), (9482, 1, 0x76697244), (9483, 1, 0x7265), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x77), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0xa4665c60), (9784, 1, 0x11cf2717), (9785, 1, 0xa000268d), (9786, 1, 0x56ca1ac9), (9794, 2, 0x1), (9796, 1, 0x2), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x4b60, 0, 0x3, 0xcbf29ce484222325, &[(330, 2, 0x0)]),
    (0x4b60, 1, 0x2, 0x43d71aa0d7179131, &[(37, 1, 0x1), (38, 1, 0xa), (330, 2, 0x0)]),
    (0x4b60, 2, 0x0, 0xaa066169e36d82a7, &[(37, 1, 0x1), (38, 1, 0xb), (330, 2, 0x0)]),
    (0x4b60, 3, 0x0, 0x39ffe2cefd0f73f7, &[(37, 1, 0x1), (38, 1, 0xb), (330, 2, 0x0)]),
    (0x4b60, 4, 0x0, 0xcbf29ce484222325, &[(330, 2, 0x0)]),
    (0x4b60, 5, 0x0, 0x0a0bb5618d37c616, &[(37, 1, 0x1), (38, 1, 0xb), (330, 2, 0x0)]),
    (0x4b60, 6, 0x0, 0x9a0536c6a6d9b766, &[(37, 1, 0x1), (38, 1, 0xb), (330, 2, 0x0)]),
    (0x4b60, 7, 0x1, 0xc2ca44e5cf818780, &[(37, 1, 0xf), (38, 1, 0xc6), (327, 1, 0x3e004000), (329, 1, 0x1), (330, 2, 0x0), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x797261), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x42), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 3, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x5e10, 0, 0x3e000000, 0x8a8111dd77ad97b4, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x477), (38, 1, 0x2cec), (144, 1, 0x3e003010), (330, 1, 0x3f000180), (332, 1, 0x3f000380), (337, 1, 0x5000), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (495, 1, 0x3), (498, 1, 0x2), (501, 1, 0x2), (559, 1, 0x3), (562, 1, 0x2), (565, 1, 0x2), (807, 1, 0x3), (810, 1, 0x2), (813, 1, 0x2), (883, 1, 0x3), (886, 1, 0x2), (889, 1, 0x2), (916, 1, 0x3), (919, 1, 0x2), (922, 1, 0x2), (1097, 1, 0x3), (1100, 1, 0x2), (1103, 1, 0x2), (1130, 1, 0x3), (1133, 1, 0x2), (1136, 1, 0x2), (1157, 1, 0x3), (1160, 1, 0x2), (1163, 1, 0x2), (1437, 1, 0x3), (1440, 1, 0x2), (1443, 1, 0x2), (1470, 1, 0x3), (1473, 1, 0x2), (1476, 1, 0x2), (1497, 1, 0x3), (1500, 1, 0x2), (1503, 1, 0x2), (1901, 1, 0x3), (1904, 1, 0x2), (1907, 1, 0x2), (2053, 1, 0x3), (2056, 1, 0x2), (2059, 1, 0x2), (2086, 1, 0x3), (2089, 1, 0x2), (2092, 1, 0x2), (2267, 1, 0x3), (2270, 1, 0x2), (2273, 1, 0x2), (2300, 1, 0x3), (2303, 1, 0x2), (2306, 1, 0x2), (2363, 1, 0x3), (2366, 1, 0x2), (2369, 1, 0x2), (2396, 1, 0x3), (2399, 1, 0x2), (2402, 1, 0x2), (2459, 1, 0x3), (2462, 1, 0x2), (2465, 1, 0x2), (2492, 1, 0x3), (2495, 1, 0x2), (2498, 1, 0x2), (2519, 1, 0x3), (2522, 1, 0x2), (2525, 1, 0x2), (2577, 1, 0x3), (2580, 1, 0x2), (2583, 1, 0x2), (2610, 1, 0x3), (2613, 1, 0x2), (2616, 1, 0x2), (2637, 1, 0x3), (2640, 1, 0x2), (2643, 1, 0x2), (2780, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5381, 1, 0x3f000280), (5384, 1, 0x320), (5385, 1, 0x258), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5408, 1, 0x10036a30), (5409, 1, 0x10036a5c), (5410, 1, 0x10036a88), (5411, 1, 0x10036ae0), (5412, 1, 0x10036b38), (5413, 1, 0x10036b90), (5415, 1, 0x10036c14), (5416, 1, 0x10036c6c), (5417, 1, 0x10036c98), (5418, 1, 0x10036cf0), (5419, 1, 0x10036d1c), (5420, 1, 0x10036d48), (5421, 1, 0x10036d74), (5422, 1, 0x1), (5423, 1, 0x2), (5424, 1, 0x3), (5425, 1, 0x4), (5426, 1, 0x5), (5427, 1, 0x6), (5429, 1, 0x7), (5430, 1, 0x8), (5431, 1, 0x9), (5432, 1, 0xa), (5433, 1, 0xb), (5434, 1, 0xc), (5435, 1, 0xd), (5438, 7, 0x1), (5446, 1, 0x1000001), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 1, 0x3e000000, 0x71d1d2f3f1efd7d6, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x47b), (38, 1, 0x2d33), (144, 1, 0x3e003010), (330, 1, 0x3f000180), (332, 1, 0x3f000380), (337, 1, 0x5000), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (495, 1, 0x3), (498, 1, 0x2), (501, 1, 0x2), (559, 1, 0x3), (562, 1, 0x2), (565, 1, 0x2), (807, 1, 0x3), (810, 1, 0x2), (813, 1, 0x2), (883, 1, 0x3), (886, 1, 0x2), (889, 1, 0x2), (916, 1, 0x3), (919, 1, 0x2), (922, 1, 0x2), (1097, 1, 0x3), (1100, 1, 0x2), (1103, 1, 0x2), (1130, 1, 0x3), (1133, 1, 0x2), (1136, 1, 0x2), (1157, 1, 0x3), (1160, 1, 0x2), (1163, 1, 0x2), (1437, 1, 0x3), (1440, 1, 0x2), (1443, 1, 0x2), (1470, 1, 0x3), (1473, 1, 0x2), (1476, 1, 0x2), (1497, 1, 0x3), (1500, 1, 0x2), (1503, 1, 0x2), (1901, 1, 0x3), (1904, 1, 0x2), (1907, 1, 0x2), (2053, 1, 0x3), (2056, 1, 0x2), (2059, 1, 0x2), (2086, 1, 0x3), (2089, 1, 0x2), (2092, 1, 0x2), (2267, 1, 0x3), (2270, 1, 0x2), (2273, 1, 0x2), (2300, 1, 0x3), (2303, 1, 0x2), (2306, 1, 0x2), (2363, 1, 0x3), (2366, 1, 0x2), (2369, 1, 0x2), (2396, 1, 0x3), (2399, 1, 0x2), (2402, 1, 0x2), (2459, 1, 0x3), (2462, 1, 0x2), (2465, 1, 0x2), (2492, 1, 0x3), (2495, 1, 0x2), (2498, 1, 0x2), (2519, 1, 0x3), (2522, 1, 0x2), (2525, 1, 0x2), (2577, 1, 0x3), (2580, 1, 0x2), (2583, 1, 0x2), (2610, 1, 0x3), (2613, 1, 0x2), (2616, 1, 0x2), (2637, 1, 0x3), (2640, 1, 0x2), (2643, 1, 0x2), (2780, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5381, 1, 0x3f000280), (5384, 1, 0x320), (5385, 1, 0x258), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 2, 0x10), (5407, 1, 0x8), (5408, 1, 0x10036a30), (5409, 1, 0x10036a5c), (5410, 1, 0x10036a88), (5411, 1, 0x10036ae0), (5412, 1, 0x10036b38), (5413, 1, 0x10036b90), (5415, 1, 0x10036c14), (5416, 1, 0x10036c6c), (5417, 1, 0x10036c98), (5418, 1, 0x10036cf0), (5419, 1, 0x10036d1c), (5420, 1, 0x10036d48), (5421, 1, 0x10036d74), (5422, 1, 0x1), (5423, 1, 0x2), (5424, 1, 0x3), (5425, 1, 0x4), (5426, 1, 0x5), (5427, 1, 0x6), (5429, 1, 0x7), (5430, 1, 0x8), (5431, 1, 0x9), (5432, 1, 0xa), (5433, 1, 0xb), (5434, 1, 0xc), (5435, 1, 0xd), (5438, 9, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 2, 0x3e000000, 0x62a89d4740400b98, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x47a), (38, 1, 0x2d48), (144, 1, 0x3e003010), (330, 1, 0x3f000180), (332, 1, 0x3f000380), (337, 1, 0x5000), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (495, 1, 0x3), (498, 1, 0x2), (501, 1, 0x2), (559, 1, 0x3), (562, 1, 0x2), (565, 1, 0x2), (807, 1, 0x3), (810, 1, 0x2), (813, 1, 0x2), (883, 1, 0x3), (886, 1, 0x2), (889, 1, 0x2), (916, 1, 0x3), (919, 1, 0x2), (922, 1, 0x2), (1097, 1, 0x3), (1100, 1, 0x2), (1103, 1, 0x2), (1130, 1, 0x3), (1133, 1, 0x2), (1136, 1, 0x2), (1157, 1, 0x3), (1160, 1, 0x2), (1163, 1, 0x2), (1437, 1, 0x3), (1440, 1, 0x2), (1443, 1, 0x2), (1470, 1, 0x3), (1473, 1, 0x2), (1476, 1, 0x2), (1497, 1, 0x3), (1500, 1, 0x2), (1503, 1, 0x2), (1901, 1, 0x3), (1904, 1, 0x2), (1907, 1, 0x2), (2053, 1, 0x3), (2056, 1, 0x2), (2059, 1, 0x2), (2086, 1, 0x3), (2089, 1, 0x2), (2092, 1, 0x2), (2267, 1, 0x3), (2270, 1, 0x2), (2273, 1, 0x2), (2300, 1, 0x3), (2303, 1, 0x2), (2306, 1, 0x2), (2363, 1, 0x3), (2366, 1, 0x2), (2369, 1, 0x2), (2396, 1, 0x3), (2399, 1, 0x2), (2402, 1, 0x2), (2459, 1, 0x3), (2462, 1, 0x2), (2465, 1, 0x2), (2492, 1, 0x3), (2495, 1, 0x2), (2498, 1, 0x2), (2519, 1, 0x3), (2522, 1, 0x2), (2525, 1, 0x2), (2577, 1, 0x3), (2580, 1, 0x2), (2583, 1, 0x2), (2610, 1, 0x3), (2613, 1, 0x2), (2616, 1, 0x2), (2637, 1, 0x3), (2640, 1, 0x2), (2643, 1, 0x2), (2780, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5379, 1, 0x3f000480), (5380, 1, 0x3f000490), (5381, 1, 0x3f000280), (5384, 1, 0x320), (5385, 1, 0x258), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5401, 1, 0x12), (5407, 1, 0x8), (5408, 1, 0x10036a30), (5409, 1, 0x10036a5c), (5410, 1, 0x10036a88), (5411, 1, 0x10036ae0), (5412, 1, 0x10036b38), (5413, 1, 0x10036b90), (5415, 1, 0x10036c14), (5416, 1, 0x10036c6c), (5417, 1, 0x10036c98), (5418, 1, 0x10036cf0), (5419, 1, 0x10036d1c), (5420, 1, 0x10036d48), (5421, 1, 0x10036d74), (5422, 1, 0x1), (5423, 1, 0x2), (5424, 1, 0x3), (5425, 1, 0x4), (5426, 1, 0x5), (5427, 1, 0x6), (5429, 1, 0x7), (5430, 1, 0x8), (5431, 1, 0x9), (5432, 1, 0xa), (5433, 1, 0xb), (5434, 1, 0xc), (5435, 1, 0xd), (5438, 6, 0x1), (5445, 2, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 3, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 4, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 5, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 6, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10000), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10000), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10000), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10000), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 7, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10000), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10000), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10000), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10000), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 8, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 9, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x1), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 10, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x1), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 11, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x1), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 12, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 13, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x5), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 14, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (2920, 1, 0x0), (2932, 1, 0x0), (2936, 1, 0x0), (2940, 1, 0x0), (2944, 1, 0x0), (2948, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 15, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 16, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2920, 1, 0x0), (2932, 1, 0x0), (2936, 1, 0x0), (2944, 1, 0x0), (2948, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5e10, 17, 0x3e000000, 0x7d6999b181006043, &[(37, 1, 0x1), (38, 1, 0xa), (144, 1, 0x3e003010), (337, 1, 0x5000), (2916, 1, 0x0), (2932, 1, 0x0), (2936, 1, 0x0), (2940, 1, 0x0), (2944, 1, 0x0), (5376, 1, 0x100315e0), (5377, 1, 0x1), (5386, 1, 0x320), (5387, 1, 0x258), (5389, 2, 0x3f800000), (5391, 1, 0x42c80000), (5396, 2, 0x3f800000), (5398, 1, 0x3c23d70a), (5400, 1, 0x10), (5407, 1, 0x8), (5444, 1, 0x1), (5446, 1, 0x1), (5451, 1, 0x1), (5454, 1, 0x1), (5455, 1, 0x3), (5456, 1, 0x2), (5461, 2, 0x1), (5466, 1, 0x2), (5467, 1, 0x1), (5469, 1, 0x1), (5470, 1, 0x4), (5471, 1, 0x1), (5472, 1, 0x7), (5473, 1, 0x1), (5476, 1, 0x1), (5483, 1, 0x3f800000), (5484, 1, 0x42c80000), (5485, 1, 0x3f800000), (5500, 3, 0x1), (5503, 1, 0x8), (5505, 2, 0xffffffff), (5583, 1, 0x1), (5596, 2, 0x1), (5600, 3, 0x1), (5603, 1, 0x1000101), (5604, 1, 0x10100), (5605, 1, 0x1010000), (5606, 1, 0x101), (5607, 1, 0x10100), (5608, 1, 0x100), (5610, 1, 0x1010000), (5611, 1, 0x101), (5612, 1, 0x1000000), (5613, 1, 0x1010100), (5614, 1, 0x1010101), (5615, 1, 0x1010100), (5618, 1, 0x1010100), (5619, 16, 0x1010101), (5843, 1, 0x10), (5844, 1, 0x10800), (5845, 1, 0x1c2), (5847, 1, 0x1c), (5850, 1, 0x10), (5851, 1, 0x10800), (5852, 1, 0x2c2), (5854, 1, 0x24), (5857, 1, 0x10), (5858, 1, 0x10000), (5859, 1, 0x1c4), (5861, 1, 0x20), (5864, 1, 0x10), (5865, 1, 0x10000), (5866, 1, 0x2c4), (5868, 1, 0x28), (5871, 1, 0x10), (5872, 1, 0x10800), (5873, 1, 0x112), (5875, 1, 0x20), (5878, 1, 0x10), (5879, 1, 0x10800), (5880, 1, 0x212), (5882, 1, 0x28), (5884, 1, 0x3e000800), (5904, 1, 0x3e000850), (5908, 1, 0x3f800000), (5913, 1, 0x3f800000), (5923, 1, 0x3f800000), (5938, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5660, 0, 0x3e002400, 0x6c78ecb757ffcb2e, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x479), (38, 1, 0x2d06), (144, 1, 0x3e003010), (322, 1, 0x3e002400), (330, 1, 0x3f000180), (332, 1, 0x3f000380), (337, 1, 0x5000), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (495, 1, 0x3), (498, 1, 0x2), (501, 1, 0x2), (559, 1, 0x3), (562, 1, 0x2), (565, 1, 0x2), (807, 1, 0x3), (810, 1, 0x2), (813, 1, 0x2), (883, 1, 0x3), (886, 1, 0x2), (889, 1, 0x2), (916, 1, 0x3), (919, 1, 0x2), (922, 1, 0x2), (1097, 1, 0x3), (1100, 1, 0x2), (1103, 1, 0x2), (1130, 1, 0x3), (1133, 1, 0x2), (1136, 1, 0x2), (1157, 1, 0x3), (1160, 1, 0x2), (1163, 1, 0x2), (1437, 1, 0x3), (1440, 1, 0x2), (1443, 1, 0x2), (1470, 1, 0x3), (1473, 1, 0x2), (1476, 1, 0x2), (1497, 1, 0x3), (1500, 1, 0x2), (1503, 1, 0x2), (1901, 1, 0x3), (1904, 1, 0x2), (1907, 1, 0x2), (2053, 1, 0x3), (2056, 1, 0x2), (2059, 1, 0x2), (2086, 1, 0x3), (2089, 1, 0x2), (2092, 1, 0x2), (2267, 1, 0x3), (2270, 1, 0x2), (2273, 1, 0x2), (2300, 1, 0x3), (2303, 1, 0x2), (2306, 1, 0x2), (2363, 1, 0x3), (2366, 1, 0x2), (2369, 1, 0x2), (2396, 1, 0x3), (2399, 1, 0x2), (2402, 1, 0x2), (2459, 1, 0x3), (2462, 1, 0x2), (2465, 1, 0x2), (2492, 1, 0x3), (2495, 1, 0x2), (2498, 1, 0x2), (2519, 1, 0x3), (2522, 1, 0x2), (2525, 1, 0x2), (2577, 1, 0x3), (2580, 1, 0x2), (2583, 1, 0x2), (2610, 1, 0x3), (2613, 1, 0x2), (2616, 1, 0x2), (2637, 1, 0x3), (2640, 1, 0x2), (2643, 1, 0x2), (2780, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2916, 1, 0x0), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7683, 1, 0x3f000480), (7684, 1, 0x3f000490), (7685, 1, 0x3f000280), (7688, 1, 0x320), (7689, 1, 0x258), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x10), (7711, 1, 0x8), (7712, 1, 0x10036a30), (7713, 1, 0x10036a5c), (7714, 1, 0x10036a88), (7715, 1, 0x10036ae0), (7716, 1, 0x10036b38), (7717, 1, 0x10036b90), (7719, 1, 0x10036c14), (7720, 1, 0x10036c6c), (7721, 1, 0x10036c98), (7722, 1, 0x10036cf0), (7723, 1, 0x10036d1c), (7724, 1, 0x10036d48), (7725, 1, 0x10036d74), (7726, 1, 0x1), (7727, 1, 0x2), (7728, 1, 0x3), (7729, 1, 0x4), (7730, 1, 0x5), (7731, 1, 0x6), (7733, 1, 0x7), (7734, 1, 0x8), (7735, 1, 0x9), (7736, 1, 0xa), (7737, 1, 0xb), (7738, 1, 0xc), (7739, 1, 0xd), (7742, 7, 0x1), (7750, 1, 0x1000001), (7755, 1, 0x1), (7758, 1, 0x1), (7759, 1, 0x3), (7760, 1, 0x2), (7765, 2, 0x1), (7770, 1, 0x2), (7771, 1, 0x1), (7773, 1, 0x1), (7774, 1, 0x4), (7775, 1, 0x1), (7776, 1, 0x7), (7777, 1, 0x1), (7780, 1, 0x1), (7787, 1, 0x3f800000), (7788, 1, 0x42c80000), (7789, 1, 0x3f800000), (7804, 3, 0x1), (7807, 1, 0x8), (7809, 2, 0xffffffff), (7887, 1, 0x1), (7900, 2, 0x1), (7904, 3, 0x1), (7907, 1, 0x1000101), (7908, 1, 0x10100), (7909, 1, 0x1010000), (7910, 1, 0x101), (7911, 1, 0x10100), (7912, 1, 0x100), (7914, 1, 0x1010000), (7915, 1, 0x101), (7916, 1, 0x1000000), (7917, 1, 0x1010100), (7918, 1, 0x1010101), (7919, 1, 0x1010100), (7922, 1, 0x1010100), (7923, 16, 0x1010101), (7946, 1, 0xbaadf00d), (7971, 1, 0xbaadf00d), (7996, 1, 0xbaadf00d), (8021, 1, 0xbaadf00d), (8046, 1, 0xbaadf00d), (8071, 1, 0xbaadf00d), (8096, 1, 0xbaadf00d), (8121, 1, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10800), (8149, 1, 0x1c2), (8151, 1, 0x1c), (8154, 1, 0x10), (8155, 1, 0x10800), (8156, 1, 0x2c2), (8158, 1, 0x24), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0x1c4), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0x2c4), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10800), (8177, 1, 0x112), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10800), (8184, 1, 0x212), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 3, 0xbaadf00d), (8212, 1, 0x3f800000), (8217, 1, 0x3f800000), (8223, 1, 0xbaadf00d), (8227, 1, 0x3f800000), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5660, 1, 0x3e002400, 0x062be0c2b2944266, &[(14, 1, 0x20), (32, 1, 0x95c62b00), (33, 1, 0x3fff), (34, 1, 0x1000000), (35, 1, 0xbffdf7f2), (37, 1, 0x482), (38, 1, 0x2d7f), (144, 1, 0x3e003010), (322, 1, 0x3e002400), (330, 1, 0x3f000180), (332, 1, 0x3f000380), (337, 1, 0x5000), (346, 1, 0x1), (349, 1, 0x20), (350, 1, 0x60), (352, 1, 0x8), (363, 1, 0x1), (366, 1, 0x20), (367, 1, 0x40), (369, 1, 0x10), (370, 1, 0x7c00), (371, 1, 0x3e0), (372, 1, 0x1f), (380, 1, 0x1), (383, 1, 0x20), (384, 1, 0x40), (386, 1, 0x10), (387, 1, 0xf800), (388, 1, 0x7e0), (389, 1, 0x1f), (397, 1, 0x1), (400, 1, 0x20), (401, 1, 0x41), (403, 1, 0x10), (404, 1, 0x7c00), (405, 1, 0x3e0), (406, 1, 0x1f), (407, 1, 0x8000), (414, 1, 0x1), (417, 1, 0x20), (418, 1, 0x41), (420, 1, 0x10), (421, 1, 0xf00), (422, 1, 0xf0), (423, 1, 0xf), (424, 1, 0xf000), (448, 1, 0x1), (451, 1, 0x20), (452, 1, 0x41), (454, 1, 0x20), (455, 1, 0xff0000), (456, 1, 0xff00), (457, 1, 0xff), (458, 1, 0xff000000), (495, 1, 0x3), (498, 1, 0x2), (501, 1, 0x2), (559, 1, 0x3), (562, 1, 0x2), (565, 1, 0x2), (807, 1, 0x3), (810, 1, 0x2), (813, 1, 0x2), (883, 1, 0x3), (886, 1, 0x2), (889, 1, 0x2), (916, 1, 0x3), (919, 1, 0x2), (922, 1, 0x2), (1097, 1, 0x3), (1100, 1, 0x2), (1103, 1, 0x2), (1130, 1, 0x3), (1133, 1, 0x2), (1136, 1, 0x2), (1157, 1, 0x3), (1160, 1, 0x2), (1163, 1, 0x2), (1437, 1, 0x3), (1440, 1, 0x2), (1443, 1, 0x2), (1470, 1, 0x3), (1473, 1, 0x2), (1476, 1, 0x2), (1497, 1, 0x3), (1500, 1, 0x2), (1503, 1, 0x2), (1901, 1, 0x3), (1904, 1, 0x2), (1907, 1, 0x2), (2053, 1, 0x3), (2056, 1, 0x2), (2059, 1, 0x2), (2086, 1, 0x3), (2089, 1, 0x2), (2092, 1, 0x2), (2267, 1, 0x3), (2270, 1, 0x2), (2273, 1, 0x2), (2300, 1, 0x3), (2303, 1, 0x2), (2306, 1, 0x2), (2363, 1, 0x3), (2366, 1, 0x2), (2369, 1, 0x2), (2396, 1, 0x3), (2399, 1, 0x2), (2402, 1, 0x2), (2459, 1, 0x3), (2462, 1, 0x2), (2465, 1, 0x2), (2492, 1, 0x3), (2495, 1, 0x2), (2498, 1, 0x2), (2519, 1, 0x3), (2522, 1, 0x2), (2525, 1, 0x2), (2577, 1, 0x3), (2580, 1, 0x2), (2583, 1, 0x2), (2610, 1, 0x3), (2613, 1, 0x2), (2616, 1, 0x2), (2637, 1, 0x3), (2640, 1, 0x2), (2643, 1, 0x2), (2780, 1, 0x0), (2802, 1, 0x0), (2813, 1, 0x0), (2916, 1, 0x0), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7683, 1, 0x3f000480), (7684, 1, 0x3f000490), (7685, 1, 0x3f000280), (7688, 1, 0x320), (7689, 1, 0x258), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 2, 0x10), (7711, 1, 0x8), (7712, 1, 0x10036a30), (7713, 1, 0x10036a5c), (7714, 1, 0x10036a88), (7715, 1, 0x10036ae0), (7716, 1, 0x10036b38), (7717, 1, 0x10036b90), (7719, 1, 0x10036c14), (7720, 1, 0x10036c6c), (7721, 1, 0x10036c98), (7722, 1, 0x10036cf0), (7723, 1, 0x10036d1c), (7724, 1, 0x10036d48), (7725, 1, 0x10036d74), (7726, 1, 0x1), (7727, 1, 0x2), (7728, 1, 0x3), (7729, 1, 0x4), (7730, 1, 0x5), (7731, 1, 0x6), (7733, 1, 0x7), (7734, 1, 0x8), (7735, 1, 0x9), (7736, 1, 0xa), (7737, 1, 0xb), (7738, 1, 0xc), (7739, 1, 0xd), (7742, 9, 0x1), (7755, 1, 0x1), (7758, 1, 0x1), (7759, 1, 0x3), (7760, 1, 0x2), (7765, 2, 0x1), (7770, 1, 0x2), (7771, 1, 0x1), (7773, 1, 0x1), (7774, 1, 0x4), (7775, 1, 0x1), (7776, 1, 0x7), (7777, 1, 0x1), (7780, 1, 0x1), (7787, 1, 0x3f800000), (7788, 1, 0x42c80000), (7789, 1, 0x3f800000), (7804, 3, 0x1), (7807, 1, 0x8), (7809, 2, 0xffffffff), (7887, 1, 0x1), (7900, 2, 0x1), (7904, 3, 0x1), (7907, 1, 0x1000101), (7908, 1, 0x10100), (7909, 1, 0x1010000), (7910, 1, 0x101), (7911, 1, 0x10100), (7912, 1, 0x100), (7914, 1, 0x1010000), (7915, 1, 0x101), (7916, 1, 0x1000000), (7917, 1, 0x1010100), (7918, 1, 0x1010101), (7919, 1, 0x1010100), (7922, 1, 0x1010100), (7923, 16, 0x1010101), (7946, 1, 0xbaadf00d), (7971, 1, 0xbaadf00d), (7996, 1, 0xbaadf00d), (8021, 1, 0xbaadf00d), (8046, 1, 0xbaadf00d), (8071, 1, 0xbaadf00d), (8096, 1, 0xbaadf00d), (8121, 1, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10800), (8149, 1, 0x1c2), (8151, 1, 0x1c), (8154, 1, 0x10), (8155, 1, 0x10800), (8156, 1, 0x2c2), (8158, 1, 0x24), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0x1c4), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0x2c4), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10800), (8177, 1, 0x112), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10800), (8184, 1, 0x212), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 3, 0xbaadf00d), (8212, 1, 0x3f800000), (8217, 1, 0x3f800000), (8223, 1, 0xbaadf00d), (8227, 1, 0x3f800000), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5660, 2, 0x0, 0x8cbbdc0c5746e0c5, &[(37, 1, 0x1), (38, 1, 0x10)]),
    (0x5660, 3, 0x0, 0x8cbbdc0c5746e0c5, &[(37, 1, 0x1), (38, 1, 0x10)]),
    (0x5660, 4, 0x0, 0x8cbbdc0c5746e0c5, &[(37, 1, 0x1), (38, 1, 0x10)]),
    (0x5660, 5, 0x0, 0x8cbbdc0c5746e0c5, &[(37, 1, 0x1), (38, 1, 0x10)]),
    (0x5660, 6, 0x0, 0x8cbbdc0c5746e0c5, &[(37, 1, 0x1), (38, 1, 0x10)]),
    (0x5660, 7, 0x0, 0x1388d16fd5c9edeb, &[(37, 1, 0x2), (38, 1, 0x1a)]),
    (0x5660, 8, 0x0, 0x1388d16fd5c9edeb, &[(37, 1, 0x2), (38, 1, 0x1a)]),
    (0x5660, 9, 0x3e002400, 0x7cd0ccb63c8a7ad1, &[(37, 1, 0x3), (38, 1, 0x24), (144, 1, 0x3e003010), (322, 1, 0x3e002400), (337, 1, 0x5000), (2916, 1, 0x0), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7686, 4, 0xbaadf00d), (7690, 1, 0x1), (7691, 1, 0x2), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x3), (7711, 1, 0x8), (7712, 28, 0xbaadf00d), (7742, 6, 0xbaadf00d), (7748, 1, 0x1), (7750, 1, 0x1), (7755, 1, 0x1), (7758, 1, 0x1), (7759, 1, 0x3), (7760, 1, 0x2), (7765, 2, 0x1), (7770, 1, 0x2), (7771, 1, 0x1), (7773, 1, 0x1), (7774, 1, 0x4), (7775, 1, 0x1), (7776, 1, 0x7), (7777, 1, 0x1), (7780, 1, 0x1), (7787, 1, 0x3f800000), (7788, 1, 0x42c80000), (7789, 1, 0x3f800000), (7804, 3, 0x1), (7807, 1, 0x8), (7809, 2, 0xffffffff), (7887, 1, 0x1), (7900, 2, 0x1), (7904, 3, 0x1), (7907, 1, 0x1000101), (7908, 1, 0x10100), (7909, 1, 0x1010000), (7910, 1, 0x101), (7911, 1, 0x10100), (7912, 1, 0x100), (7914, 1, 0x1010000), (7915, 1, 0x101), (7916, 1, 0x1000000), (7917, 1, 0x1010100), (7918, 1, 0x1010101), (7919, 1, 0x1010100), (7922, 1, 0x1010100), (7923, 16, 0x1010101), (7946, 200, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10800), (8149, 1, 0x1c2), (8151, 1, 0x1c), (8154, 1, 0x10), (8155, 1, 0x10800), (8156, 1, 0x2c2), (8158, 1, 0x24), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0x1c4), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0x2c4), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10800), (8177, 1, 0x112), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10800), (8184, 1, 0x212), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 3, 0xbaadf00d), (8212, 1, 0x3f800000), (8217, 1, 0x3f800000), (8223, 1, 0xbaadf00d), (8227, 1, 0x3f800000), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5660, 10, 0x3e002400, 0x8cbbdc0c5746e0c5, &[(37, 1, 0x1), (38, 1, 0x10), (7681, 1, 0x2)]),
    (0x5660, 11, 0x3e002400, 0x8cbbdc0c5746e0c5, &[(37, 1, 0x1), (38, 1, 0x10), (7681, 1, 0x8)]),
    (0x5660, 12, 0x0, 0x1388d16fd5c9edeb, &[(12, 1, 0x5f52), (37, 1, 0x2), (38, 1, 0x1a), (328, 1, 0x3e001c00), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7686, 4, 0xbaadf00d), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x10), (7706, 4, 0xbaadf00d), (7711, 29, 0xbaadf00d), (7742, 8, 0xbaadf00d), (7750, 1, 0x1), (7751, 395, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10000), (8149, 1, 0xbaadf00d), (8151, 1, 0xbaadf00d), (8154, 1, 0x10), (8155, 1, 0x10000), (8156, 1, 0xbaadf00d), (8158, 1, 0xbaadf00d), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0xbaadf00d), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0xbaadf00d), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10000), (8177, 1, 0xbaadf00d), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10000), (8184, 1, 0xbaadf00d), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 19, 0xbaadf00d), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000)]),
    (0x5660, 13, 0x0, 0x1388d16fd5c9edeb, &[(12, 1, 0x5f52), (37, 1, 0x2), (38, 1, 0x1a), (328, 1, 0x3e001600), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7686, 4, 0xbaadf00d), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x10), (7706, 4, 0xbaadf00d), (7711, 29, 0xbaadf00d), (7742, 8, 0xbaadf00d), (7750, 1, 0x1), (7751, 395, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10000), (8149, 1, 0xbaadf00d), (8151, 1, 0xbaadf00d), (8154, 1, 0x10), (8155, 1, 0x10000), (8156, 1, 0xbaadf00d), (8158, 1, 0xbaadf00d), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0xbaadf00d), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0xbaadf00d), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10000), (8177, 1, 0xbaadf00d), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10000), (8184, 1, 0xbaadf00d), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 19, 0xbaadf00d), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000)]),
    (0x5660, 14, 0x3e002400, 0x7cd0ccb63c8a7ad1, &[(37, 1, 0x3), (38, 1, 0x24), (144, 1, 0x3e003010), (322, 1, 0x3e002400), (337, 1, 0x5000), (2916, 1, 0x0), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7686, 4, 0xbaadf00d), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x10), (7711, 1, 0x8), (7712, 28, 0xbaadf00d), (7742, 6, 0xbaadf00d), (7748, 1, 0x1), (7750, 1, 0x1), (7755, 1, 0x1), (7758, 1, 0x1), (7759, 1, 0x3), (7760, 1, 0x2), (7765, 2, 0x1), (7770, 1, 0x2), (7771, 1, 0x1), (7773, 1, 0x1), (7774, 1, 0x4), (7775, 1, 0x1), (7776, 1, 0x7), (7777, 1, 0x1), (7780, 1, 0x1), (7787, 1, 0x3f800000), (7788, 1, 0x42c80000), (7789, 1, 0x3f800000), (7804, 3, 0x1), (7807, 1, 0x8), (7809, 2, 0xffffffff), (7887, 1, 0x1), (7900, 2, 0x1), (7904, 3, 0x1), (7907, 1, 0x1000101), (7908, 1, 0x10100), (7909, 1, 0x1010000), (7910, 1, 0x101), (7911, 1, 0x10100), (7912, 1, 0x100), (7914, 1, 0x1010000), (7915, 1, 0x101), (7916, 1, 0x1000000), (7917, 1, 0x1010100), (7918, 1, 0x1010101), (7919, 1, 0x1010100), (7922, 1, 0x1010100), (7923, 16, 0x1010101), (7946, 200, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10800), (8149, 1, 0x1c2), (8151, 1, 0x1c), (8154, 1, 0x10), (8155, 1, 0x10800), (8156, 1, 0x2c2), (8158, 1, 0x24), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0x1c4), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0x2c4), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10800), (8177, 1, 0x112), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10800), (8184, 1, 0x212), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 3, 0xbaadf00d), (8212, 1, 0x3f800000), (8217, 1, 0x3f800000), (8223, 1, 0xbaadf00d), (8227, 1, 0x3f800000), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5660, 15, 0x3e002400, 0x7cd0ccb63c8a7ad1, &[(37, 1, 0x3), (38, 1, 0x24), (144, 1, 0x3e003010), (322, 1, 0x3e002400), (337, 1, 0x5000), (2916, 1, 0x0), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7686, 4, 0xbaadf00d), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x10), (7711, 1, 0x8), (7712, 28, 0xbaadf00d), (7742, 6, 0xbaadf00d), (7748, 1, 0x1), (7750, 1, 0x1), (7755, 1, 0x1), (7758, 1, 0x1), (7759, 1, 0x3), (7760, 1, 0x2), (7765, 2, 0x1), (7770, 1, 0x2), (7771, 1, 0x1), (7773, 1, 0x1), (7774, 1, 0x4), (7775, 1, 0x1), (7776, 1, 0x7), (7777, 1, 0x1), (7780, 1, 0x1), (7787, 1, 0x3f800000), (7788, 1, 0x42c80000), (7789, 1, 0x3f800000), (7804, 3, 0x1), (7807, 1, 0x8), (7809, 2, 0xffffffff), (7887, 1, 0x1), (7900, 2, 0x1), (7904, 3, 0x1), (7907, 1, 0x1000101), (7908, 1, 0x10100), (7909, 1, 0x1010000), (7910, 1, 0x101), (7911, 1, 0x10100), (7912, 1, 0x100), (7914, 1, 0x1010000), (7915, 1, 0x101), (7916, 1, 0x1000000), (7917, 1, 0x1010100), (7918, 1, 0x1010101), (7919, 1, 0x1010100), (7922, 1, 0x1010100), (7923, 16, 0x1010101), (7946, 200, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10800), (8149, 1, 0x1c2), (8151, 1, 0x1c), (8154, 1, 0x10), (8155, 1, 0x10800), (8156, 1, 0x2c2), (8158, 1, 0x24), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0x1c4), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0x2c4), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10800), (8177, 1, 0x112), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10800), (8184, 1, 0x212), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 3, 0xbaadf00d), (8212, 1, 0x3f800000), (8217, 1, 0x3f800000), (8223, 1, 0xbaadf00d), (8227, 1, 0x3f800000), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5660, 16, 0x0, 0xd42d422a1d4d2187, &[(37, 1, 0x2), (38, 1, 0x1b), (329, 1, 0x0)]),
    (0x5660, 17, 0x0, 0xdb636a44cb11436b, &[(37, 1, 0x3), (38, 1, 0x25), (329, 1, 0x0)]),
    (0x5660, 18, 0x0, 0x8cbbdc0c5746e0c5, &[(37, 1, 0x1), (38, 1, 0x10), (329, 1, 0x0)]),
    (0x5660, 19, 0x3e002400, 0x7cd0ccb63c8a7ad1, &[(37, 1, 0x3), (38, 1, 0x24), (144, 1, 0x3e003010), (322, 1, 0x3e002400), (337, 1, 0x5000), (2916, 1, 0x0), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7686, 4, 0xbaadf00d), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x10), (7705, 1, 0x2), (7711, 1, 0x8), (7712, 28, 0xbaadf00d), (7742, 6, 0xbaadf00d), (7750, 1, 0x1), (7758, 1, 0x1), (7759, 1, 0x3), (7760, 1, 0x2), (7765, 2, 0x1), (7770, 1, 0x2), (7771, 1, 0x1), (7773, 1, 0x1), (7774, 1, 0x4), (7775, 1, 0x1), (7776, 1, 0x7), (7780, 1, 0x1), (7787, 1, 0x3f800000), (7788, 1, 0x42c80000), (7789, 1, 0x3f800000), (7804, 3, 0x1), (7807, 1, 0x8), (7809, 2, 0xffffffff), (7887, 1, 0x1), (7900, 2, 0x1), (7904, 3, 0x1), (7907, 1, 0x1000101), (7908, 1, 0x10100), (7909, 1, 0x1010000), (7910, 1, 0x101), (7911, 1, 0x10100), (7912, 1, 0x100), (7914, 1, 0x1010000), (7915, 1, 0x101), (7916, 1, 0x1000000), (7917, 1, 0x1010100), (7918, 1, 0x1010101), (7919, 1, 0x1010100), (7922, 1, 0x1010100), (7923, 16, 0x1010101), (7946, 200, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10800), (8149, 1, 0x1c2), (8151, 1, 0x1c), (8154, 1, 0x10), (8155, 1, 0x10800), (8156, 1, 0x2c2), (8158, 1, 0x24), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0x1c4), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0x2c4), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10800), (8177, 1, 0x112), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10800), (8184, 1, 0x212), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 3, 0xbaadf00d), (8212, 1, 0x3f800000), (8217, 1, 0x3f800000), (8223, 1, 0xbaadf00d), (8227, 1, 0x3f800000), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5660, 20, 0x0, 0xb4151e2c74999c57, &[(37, 1, 0x2), (38, 1, 0x1b)]),
    (0x5660, 21, 0x0, 0xdd7d934c1f37c251, &[(37, 1, 0x2), (38, 1, 0x1a)]),
    (0x5660, 22, 0x3e002400, 0xae41009feec5c2f0, &[(37, 1, 0x9), (38, 1, 0x82), (144, 1, 0x3e003010), (322, 1, 0x3e002400), (337, 1, 0x5000), (2916, 1, 0x0), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7686, 4, 0xbaadf00d), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x10), (7711, 1, 0x8), (7712, 28, 0xbaadf00d), (7742, 6, 0xbaadf00d), (7748, 1, 0x1), (7750, 1, 0x1), (7755, 1, 0x1), (7758, 1, 0x1), (7759, 1, 0x3), (7760, 1, 0x2), (7765, 2, 0x1), (7770, 1, 0x2), (7771, 1, 0x1), (7773, 1, 0x1), (7774, 1, 0x4), (7775, 1, 0x1), (7776, 1, 0x7), (7777, 1, 0x1), (7780, 1, 0x1), (7787, 1, 0x3f800000), (7788, 1, 0x42c80000), (7789, 1, 0x3f800000), (7804, 3, 0x1), (7807, 1, 0x8), (7809, 2, 0xffffffff), (7887, 1, 0x1), (7900, 2, 0x1), (7904, 3, 0x1), (7907, 1, 0x1000101), (7908, 1, 0x10100), (7909, 1, 0x1010000), (7910, 1, 0x101), (7911, 1, 0x10100), (7912, 1, 0x100), (7914, 1, 0x1010000), (7915, 1, 0x101), (7916, 1, 0x1000000), (7917, 1, 0x1010100), (7918, 1, 0x1010101), (7919, 1, 0x1010100), (7922, 1, 0x1010100), (7923, 16, 0x1010101), (7946, 200, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10800), (8149, 1, 0x1c2), (8151, 1, 0x1c), (8154, 1, 0x10), (8155, 1, 0x10800), (8156, 1, 0x2c2), (8158, 1, 0x24), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0x1c4), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0x2c4), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10800), (8177, 1, 0x112), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10800), (8184, 1, 0x212), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 3, 0xbaadf00d), (8212, 1, 0x3f800000), (8217, 1, 0x3f800000), (8223, 1, 0xbaadf00d), (8227, 1, 0x3f800000), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d)]),
    (0x5660, 23, 0x3e002400, 0x2ac1adeefd29a8cc, &[(37, 1, 0x12), (38, 1, 0xea), (144, 1, 0x3e003010), (322, 1, 0x3e002400), (327, 2, 0x3e004000), (329, 1, 0x1), (337, 1, 0x5000), (2916, 1, 0x0), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7686, 4, 0xbaadf00d), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x10), (7711, 1, 0x8), (7712, 28, 0xbaadf00d), (7742, 6, 0xbaadf00d), (7748, 1, 0x1), (7750, 1, 0x1), (7755, 1, 0x1), (7758, 1, 0x1), (7759, 1, 0x3), (7760, 1, 0x2), (7765, 2, 0x1), (7770, 1, 0x2), (7771, 1, 0x1), (7773, 1, 0x1), (7774, 1, 0x4), (7775, 1, 0x1), (7776, 1, 0x7), (7777, 1, 0x1), (7780, 1, 0x1), (7787, 1, 0x3f800000), (7788, 1, 0x42c80000), (7789, 1, 0x3f800000), (7804, 3, 0x1), (7807, 1, 0x8), (7809, 2, 0xffffffff), (7887, 1, 0x1), (7900, 2, 0x1), (7904, 3, 0x1), (7907, 1, 0x1000101), (7908, 1, 0x10100), (7909, 1, 0x1010000), (7910, 1, 0x101), (7911, 1, 0x10100), (7912, 1, 0x100), (7914, 1, 0x1010000), (7915, 1, 0x101), (7916, 1, 0x1000000), (7917, 1, 0x1010100), (7918, 1, 0x1010101), (7919, 1, 0x1010100), (7922, 1, 0x1010100), (7923, 16, 0x1010101), (7946, 200, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10800), (8149, 1, 0x1c2), (8151, 1, 0x1c), (8154, 1, 0x10), (8155, 1, 0x10800), (8156, 1, 0x2c2), (8158, 1, 0x24), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0x1c4), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0x2c4), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10800), (8177, 1, 0x112), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10800), (8184, 1, 0x212), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 3, 0xbaadf00d), (8212, 1, 0x3f800000), (8217, 1, 0x3f800000), (8223, 1, 0xbaadf00d), (8227, 1, 0x3f800000), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x797261), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9733, 1, 0x42), (9734, 1, 0x80000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0x84e63de0), (9784, 1, 0x11cf46aa), (9785, 1, 0x6f81), (9786, 1, 0x6e1520c0), (9793, 3, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
    (0x5660, 24, 0x3e002400, 0xf144493271da9d3c, &[(37, 1, 0x12), (38, 1, 0xea), (144, 1, 0x3e003010), (322, 1, 0x3e002400), (326, 1, 0x3e004000), (328, 1, 0x3e004000), (337, 1, 0x5000), (2916, 1, 0x0), (7680, 1, 0x100315e0), (7681, 1, 0x1), (7686, 4, 0xbaadf00d), (7690, 1, 0x320), (7691, 1, 0x258), (7693, 2, 0x3f800000), (7695, 1, 0x42c80000), (7700, 2, 0x3f800000), (7702, 1, 0x3c23d70a), (7704, 1, 0x10), (7705, 1, 0x2), (7711, 1, 0x8), (7712, 28, 0xbaadf00d), (7742, 6, 0xbaadf00d), (7750, 1, 0x1), (7758, 1, 0x1), (7759, 1, 0x3), (7760, 1, 0x2), (7765, 2, 0x1), (7770, 1, 0x2), (7771, 1, 0x1), (7773, 1, 0x1), (7774, 1, 0x4), (7775, 1, 0x1), (7776, 1, 0x7), (7780, 1, 0x1), (7787, 1, 0x3f800000), (7788, 1, 0x42c80000), (7789, 1, 0x3f800000), (7804, 3, 0x1), (7807, 1, 0x8), (7809, 2, 0xffffffff), (7887, 1, 0x1), (7900, 2, 0x1), (7904, 3, 0x1), (7907, 1, 0x1000101), (7908, 1, 0x10100), (7909, 1, 0x1010000), (7910, 1, 0x101), (7911, 1, 0x10100), (7912, 1, 0x100), (7914, 1, 0x1010000), (7915, 1, 0x101), (7916, 1, 0x1000000), (7917, 1, 0x1010100), (7918, 1, 0x1010101), (7919, 1, 0x1010100), (7922, 1, 0x1010100), (7923, 16, 0x1010101), (7946, 200, 0xbaadf00d), (8147, 1, 0x10), (8148, 1, 0x10000), (8149, 1, 0x1c2), (8151, 1, 0x1c), (8154, 1, 0x10), (8155, 1, 0x10000), (8156, 1, 0x2c2), (8158, 1, 0x24), (8161, 1, 0x10), (8162, 1, 0x10000), (8163, 1, 0x1c4), (8165, 1, 0x20), (8168, 1, 0x10), (8169, 1, 0x10000), (8170, 1, 0x2c4), (8172, 1, 0x28), (8175, 1, 0x10), (8176, 1, 0x10000), (8177, 1, 0x112), (8179, 1, 0x20), (8182, 1, 0x10), (8183, 1, 0x10000), (8184, 1, 0x212), (8186, 1, 0x28), (8188, 1, 0x3e002c00), (8189, 19, 0xbaadf00d), (8208, 1, 0x3e002c50), (8209, 3, 0xbaadf00d), (8212, 1, 0x3f800000), (8217, 1, 0x3f800000), (8223, 1, 0xbaadf00d), (8227, 1, 0x3f800000), (8234, 8, 0xbaadf00d), (8242, 1, 0x3a800000), (8448, 3, 0xbaadf00d), (8451, 1, 0x3e003000), (8964, 1, 0xbaadf00d), (9477, 1, 0x3e0044dc), (9478, 1, 0x6d697250), (9479, 1, 0x797261), (9488, 1, 0x70736964), (9489, 1, 0x79616c), (9498, 1, 0x204c4148), (9499, 1, 0x69766564), (9500, 1, 0x6563), (9508, 1, 0x4449564e), (9509, 1, 0x47204149), (9510, 1, 0x726f4665), (9511, 1, 0x20326563), (9512, 1, 0x584d), (9636, 1, 0x1), (9637, 1, 0x17c), (9638, 1, 0x80000041), (9639, 1, 0x80000), (9640, 1, 0x1234), (9732, 1, 0x1300000), (9751, 1, 0x8000), (9753, 2, 0x1fff), (9757, 1, 0x5), (9758, 1, 0x3030f00), (9763, 1, 0x700), (9767, 2, 0x800), (9779, 1, 0xffffff), (9780, 1, 0x80008), (9783, 1, 0xa4665c60), (9784, 1, 0x11cf2717), (9785, 1, 0xa000268d), (9786, 1, 0x56ca1ac9), (9794, 2, 0x1), (9796, 1, 0x2), (9797, 1, 0x3e004600), (9856, 1, 0x7c), (9857, 1, 0x1006), (9858, 1, 0x1e0), (9859, 1, 0x280), (9874, 1, 0x20), (9875, 1, 0x40), (9877, 1, 0x10), (9887, 1, 0x11d4000), (9888, 1, 0x3e004690), (9892, 1, 0x7c), (9893, 1, 0x1006), (9894, 1, 0x258), (9895, 1, 0x320), (9910, 1, 0x20), (9911, 1, 0x40), (9913, 1, 0x20), (9923, 1, 0xf56800)]),
];
