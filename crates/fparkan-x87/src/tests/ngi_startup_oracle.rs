//! Ngi32.dll startup-path functions against the original, harness ABI
//! `ngistartup` (tools/oracle/ngi_startup.inl): processor detection 0x15a90,
//! the driver enumeration callbacks 0x4bd0, 0x5030, 0x5040, 0x51d0, 0x5280,
//! the exports 0x4a80, 0x5410, 0x5460, 0x55e0, 0x5640 and the renderer
//! construction helpers 0x66c0, 0x6880, 0x8fa0, 0x9130.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The harness commits a 0x3000-byte arena at 0x3e000000, so records, mode
//! nodes, descriptors and the renderer object sit at the addresses written
//! in the vectors, and the port's [`Heap`] uses the same addresses. The fake
//! adapter below logs one row per outside call exactly as the harness does:
//! `[object handle or 0, vtable offset or hook id, six argument words]`,
//! hook ids being the IAT RVA (GetSystemInfo 0x3108c, GetVersionExA
//! 0x31088), 0x2a8b0 operator new (row word 3 is the block it returned),
//! 0x2a78a operator delete and 0xa20f CPUID (word 2 the leaf). CPUID answers
//! and a faulting MOVLHPS are scripted in the harness by patching the
//! instructions in the loaded image.
//!
//! `CAPTURED` holds the original's EAX and the packet words it changed. The
//! normal test runs the port on every vector and compares with `CAPTURED`;
//! the ignored test re-runs the original and checks `CAPTURED` (set
//! `FPARKAN_PRINT_CAPTURED=1` to print fresh rows instead).
//!
//! The vectors take every conditional jump of these functions both ways in
//! the original (checked by single-stepping the original over all vectors),
//! except two directions no input reaches: 0x5367 JC falls through only for
//! EAX >= 0x100, but it is reached from 0x5345 JC with EAX < 0x28; 0x6726 JZ
//! falls through only for EDX != 1, but every path to 0x6723 has EDX == 1
//! (0x6711 JNZ not taken). Every arm of the 0x66c0 jump table 0x10006818
//! runs. The MOVLHPS handler path 0x15ba3..0x15bb7 is shown by its result
//! (0x1000000 without 0x2000000), as single-stepping stops at the fault.
//!
//! Where the port returns less than EAX, only what callers read is compared:
//! AL for the device filters 0x4bd0 and 0x5030 (0x507c tests AL), nothing
//! for 0x5280 (both callers overwrite EAX at once, 0x4eaa and 0x4ff5).

use std::cell::RefCell;

use crate::{
    ngi32::construct::{
        blend_table_6880, technique_supported_66c0, texture_format_8fa0, z_format_9130,
        FormatTable, PixelFormat,
    },
    ngi32::cpu::{cpu_features_15a90, CpuWin32, OsVersionInfoA, Processor, SystemInfo},
    ngi32::driver::{
        device_identifier_5280, enum_device_5040, enum_mode_51d0, get_3d_render_5640,
        get_d3d_driver_caps_5460, get_d3d_video_mode_list_4a80, get_max_texture_size_55e0,
        hardware_filter_4bd0, select_d3d_driver_5410, software_filter_5030, Caps, DeviceDesc,
        DriverCom, Drivers, EnumDevice, EnumDriverA, EnumDriverEx, EnumMode, Heap, Identifier,
        SurfaceDesc, HAL_DEVICE, HARDWARE_FILTER, SOFTWARE_FILTER, TNL_HAL_DEVICE,
    },
    ngi32::render::{Globals, Renderer},
    oracle::original_results,
    X87Stack,
};

const FUNCTIONS: [u32; 15] = [
    0x15a90, 0x4bd0, 0x5030, 0x5040, 0x51d0, 0x5280, 0x4a80, 0x5410, 0x5460, 0x55e0, 0x5640,
    0x8fa0, 0x9130, 0x66c0, 0x6880,
];

// .data 0x3a460, the renderer singleton; the harness reaches the other globals from it.
const MEMORY: u32 = 0x3a460;

// Packet word indexes (4352 little-endian words).
const WORDS: usize = 4352;
const RVA: usize = 0;
const ECX: usize = 1;
const EDX: usize = 2;
const ARGS: usize = 3;
const EAX: usize = 7;
const CONTROL: usize = 8;
const STATUS: usize = 9;
const TAGS: usize = 10;
const ST: usize = 11;
const G_RENDERER: usize = 31;
const G_HRESULT: usize = 32;
const G_CHIPS: usize = 33;
const G_SOFTWARE: usize = 34;
const G_HARDWARE: usize = 35;
const G_DRIVER: usize = 36;
const G_COUNT: usize = 37;
const G_DRAW: usize = 38;
const G_FILTER: usize = 39;
const G_MODES: usize = 40;
const G_SELECTED: usize = 41;
const G_USE_FIRST: usize = 42;
const CALLS: usize = 43;
const MODE_COUNT: usize = 44;
const FAULT: usize = 45;
const IDENTIFY: usize = 46;
const ARENA_WORD: usize = 47;
const CPUID: usize = 48;
const SYSINFO: usize = 64;
const VERSION: usize = 73;
const REPLIES: usize = 110;
const DESCS: usize = 142;
const IDENT: usize = 328;
const FORMATS: usize = 596;
const BLOCKS: usize = 749;
const MEMORY_WORDS: usize = 1024;
const LOG: usize = 4096;
const ROW: usize = 8;
const ROW_LIMIT: usize = 32;
const BLOCK_LIMIT: usize = 24;

// Arena layout.
const ARENA: u32 = 0x3e00_0000;
const ARENA_BYTES: u32 = 0x3000;
const REC_A: u32 = ARENA;
const REC_B: u32 = ARENA + 0x600;
const REC_C: u32 = ARENA + 0xc00;
const DESC: u32 = ARENA + 0x2000;
const NAME: u32 = ARENA + 0x2100;
const TITLE: u32 = ARENA + 0x2140;
const PF: u32 = ARENA + 0x2180;
const CTX: u32 = ARENA + 0x21c0;
const OUT: u32 = ARENA + 0x2200;
const DESCRIPTOR: u32 = ARENA + 0x2240;
const RECORDS: u32 = ARENA + 0x2280;
const OLD: u32 = ARENA + 0x23e0;
const RENDERER: u32 = ARENA + 0x2700;

fn node_at(i: u32) -> u32 {
    ARENA + 0x1200 + i * 0x90
}

fn new_at(i: u32) -> u32 {
    ARENA + 0x2400 + i * 0x88
}

// Handles of the fake objects and the stack tags of the original's locals.
const DRAW_HANDLE: u32 = 0x1111_0000;
const RENDERER_HANDLE: u32 = 0x6666_0000;
const SYSINFO_TAG: u32 = 0x00d0_0044;
const VERSION_TAG: u32 = 0x00d0_00ec;
const IDENT_TAG: u32 = 0x00d0_0434;

// Hook ids in log rows.
const SYSTEM_INFO_ID: u32 = 0x3108c;
const VERSION_ID: u32 = 0x31088;
const NEW_ID: u32 = 0x2a8b0;
const DELETE_ID: u32 = 0x2a78a;
const CPUID_ID: u32 = 0xa20f;

// Record fields.
const R_GUID_PTR: u32 = 0x14;
const R_NAME: u32 = 0x68;
const R_DESCRIPTION: u32 = 0x90;
const R_WHQL: u32 = 0x290;
const R_CAPS2: u32 = 0x29c;
const R_VIDMEM: u32 = 0x410;
const R_RENDER_DEPTH: u32 = 0x48c;
const R_MAX_WIDTH: u32 = 0x49c;
const R_MAX_HEIGHT: u32 = 0x4a0;
const R_GUID: u32 = 0x4dc;
const R_MODES: u32 = 0x510;
const R_CLASS: u32 = 0x50c;
const R_HEAD: u32 = 0x514;
const R_NEXT: u32 = 0x518;

const INTEL: [u32; 3] = [0x756e_6547, 0x6c65_746e, 0x4965_6e69];
const AMD: [u32; 3] = [0x6874_7541, 0x444d_4163, 0x6974_6e65];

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

fn text(s: &str) -> Vec<u32> {
    let mut bytes = s.as_bytes().to_vec();
    bytes.push(0);
    bytes.resize(bytes.len().div_ceil(4) * 4, 0);
    read_words(&bytes)
}

/// A packet under construction.
#[derive(Clone)]
struct V(Vec<u32>);

impl V {
    fn new(rva: u32) -> Self {
        let mut w = vec![0; WORDS];
        w[RVA] = rva;
        w[CONTROL] = 0x7f;
        w[TAGS] = 0xffff;
        w[ARENA_WORD] = ARENA;
        w[G_SELECTED] = u32::MAX;
        w[G_USE_FIRST] = 1;
        Self(w)
    }

    fn set(mut self, at: usize, values: &[u32]) -> Self {
        self.0[at..at + values.len()].copy_from_slice(values);
        self
    }

    fn mem(mut self, address: u32, values: &[u32]) -> Self {
        let at = arena_index(address);
        self.0[at..at + values.len()].copy_from_slice(values);
        self
    }

    fn block(mut self, address: u32, bytes: u32) -> Self {
        let slot = (0..BLOCK_LIMIT)
            .find(|&i| self.0[BLOCKS + 2 * i] == 0)
            .expect("free block slot");
        self.0[BLOCKS + 2 * slot] = address;
        self.0[BLOCKS + 2 * slot + 1] = bytes;
        self
    }

    /// A 0x51c-byte driver record with its GUID pointer at its own +0x4dc
    /// when `guid` is given.
    fn record(self, at: u32, guid: Option<[u32; 4]>, fields: &[(u32, u32)]) -> Self {
        let mut v = self.block(at, 0x51c);
        if let Some(guid) = guid {
            v = v
                .mem(at + R_GUID_PTR, &[at + R_GUID])
                .mem(at + R_GUID, &guid);
        }
        for &(offset, value) in fields {
            v = v.mem(at + offset, &[value]);
        }
        v
    }

    /// A 0x84-byte display-mode node.
    fn node(self, at: u32, width: u32, height: u32, bpp: u32, memory: u32, next: u32) -> Self {
        self.block(at, 0x84)
            .mem(at, &[0x7c, 0x100f, height, width])
            .mem(at + 0x54, &[bpp])
            .mem(at + 0x7c, &[memory, next])
    }

    fn reply(self, row: usize, value: u32) -> Self {
        self.set(REPLIES + row, &[value])
    }

    fn bytes(&self) -> Vec<u8> {
        to_bytes(&self.0)
    }
}

fn surface(width: u32, height: u32, bpp: u32) -> SurfaceDesc {
    let mut d = [0; 31];
    d[0] = 0x7c;
    d[1] = 0x100f;
    d[2] = height;
    d[3] = width;
    d[4] = width * bpp / 8;
    d[0x48 / 4] = 0x20;
    d[0x4c / 4] = 0x40;
    d[0x54 / 4] = bpp;
    d
}

fn modes(v: V, list: &[SurfaceDesc]) -> V {
    let mut v = v.set(MODE_COUNT, &[list.len() as u32]);
    for (i, mode) in list.iter().enumerate() {
        v = v.set(DESCS + 31 * i, mode);
    }
    v
}

/// D3DDEVICEDESC7 that the hardware filter accepts.
fn device(guid: [u32; 4]) -> DeviceDesc {
    let mut d = [0; 0xec / 4];
    d[0] = 0x0008_4000 | 0x2_0000;
    d[0x44 / 4] = 0x0000_00b1;
    d[0x5c / 4] = 0x5;
    d[0x74 / 4] = 0x500;
    d[0x78 / 4] = 0x600;
    d[0x84 / 4] = 0x800;
    d[0x88 / 4] = 0x800;
    d[0xc4 / 4..0xc4 / 4 + 4].copy_from_slice(&guid);
    d
}

// The outside calls of the vectored functions, logged as the harness does.
struct Fake {
    log: Vec<[u32; ROW]>,
    replies: Vec<u32>,
    modes: Vec<SurfaceDesc>,
    ident: Option<Identifier>,
    cpuid: [u32; 16],
    sysinfo: SystemInfo,
    version: OsVersionInfoA,
    fault: bool,
}

impl Fake {
    fn new(w: &[u32]) -> Self {
        Self {
            log: Vec::new(),
            replies: w[REPLIES..REPLIES + ROW_LIMIT].to_vec(),
            modes: (0..w[MODE_COUNT] as usize)
                .map(|i| w[DESCS + 31 * i..][..31].try_into().unwrap())
                .collect(),
            ident: (w[IDENTIFY] != 0).then(|| w[IDENT..IDENT + 0x430 / 4].try_into().unwrap()),
            cpuid: w[CPUID..CPUID + 16].try_into().unwrap(),
            sysinfo: w[SYSINFO..SYSINFO + 9].try_into().unwrap(),
            version: w[VERSION..VERSION + 37].try_into().unwrap(),
            fault: w[FAULT] != 0,
        }
    }

    fn row(&mut self, words: &[u32]) -> usize {
        let i = self.log.len();
        assert!(i < ROW_LIMIT, "more than {ROW_LIMIT} log rows");
        let mut r = [0; ROW];
        r[..words.len()].copy_from_slice(words);
        self.log.push(r);
        i
    }
}

impl DriverCom for Fake {
    fn get_active_window(&mut self) -> u32 {
        unreachable!("GetActiveWindow")
    }
    fn direct_draw_enumerate_ex(
        &mut self,
        _: u32,
        _: u32,
        _: u32,
        _: &mut EnumDriverEx<'_, Self>,
    ) -> u32 {
        unreachable!("DirectDrawEnumerateExA")
    }
    fn direct_draw_enumerate(&mut self, _: u32, _: u32, _: &mut EnumDriverA<'_, Self>) -> u32 {
        unreachable!("DirectDrawEnumerateA")
    }
    fn direct_draw_create_ex(&mut self, _: u32, _: &mut u32, _: &[u32; 4], _: u32) -> u32 {
        unreachable!("DirectDrawCreateEx")
    }
    fn draw_query_interface(&mut self, _: u32, _: &[u32; 4], _: &mut u32) -> u32 {
        unreachable!("IDirectDraw7::QueryInterface")
    }
    fn draw_release(&mut self, _: u32) -> u32 {
        unreachable!("IDirectDraw7::Release")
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
        assert!(desc.is_none(), "EnumDisplayModes with a filter desc");
        let i = self.row(&[draw, 0x20, flags, 0, context, callback]);
        let mut offered = 0;
        for k in 0..self.modes.len() {
            let mode = self.modes[k];
            offered += 1;
            if each(self, &mode, context) == 0 {
                break;
            }
        }
        self.log[i][6] = offered;
        self.replies[i]
    }
    fn draw_get_caps(&mut self, _: u32, _: Option<&mut Caps>, _: Option<&mut Caps>) -> u32 {
        unreachable!("IDirectDraw7::GetCaps")
    }
    fn draw_get_display_mode(&mut self, _: u32, _: &mut SurfaceDesc) -> u32 {
        unreachable!("IDirectDraw7::GetDisplayMode")
    }
    fn draw_get_available_vid_mem(
        &mut self,
        _: u32,
        _: &[u32; 4],
        _: &mut u32,
        _: &mut u32,
    ) -> u32 {
        unreachable!("IDirectDraw7::GetAvailableVidMem")
    }
    fn draw_get_device_identifier(&mut self, draw: u32, ident: &mut Identifier, flags: u32) -> u32 {
        let i = self.row(&[draw, 0x6c, IDENT_TAG, flags]);
        if let Some(data) = self.ident {
            *ident = data;
        }
        self.replies[i]
    }
    fn d3d_enum_devices(&mut self, _: u32, _: u32, _: u32, _: &mut EnumDevice<'_, Self>) -> u32 {
        unreachable!("IDirect3D7::EnumDevices")
    }
    fn d3d_release(&mut self, _: u32) -> u32 {
        unreachable!("IDirect3D7::Release")
    }
    fn operator_new(&mut self, size: u32) -> u32 {
        let i = self.row(&[0, NEW_ID, size]);
        let block = self.replies[i];
        self.log[i][3] = block;
        block
    }
    fn operator_delete(&mut self, block: u32) {
        self.row(&[0, DELETE_ID, block]);
    }
}

struct Win<'a>(&'a RefCell<Fake>);
struct Cpu<'a>(&'a RefCell<Fake>);

impl CpuWin32 for Win<'_> {
    fn get_system_info(&mut self, info: &mut SystemInfo) {
        let mut f = self.0.borrow_mut();
        f.row(&[0, SYSTEM_INFO_ID, SYSINFO_TAG]);
        *info = f.sysinfo;
    }
    fn get_version_ex_a(&mut self, info: &mut OsVersionInfoA) -> u32 {
        let mut f = self.0.borrow_mut();
        let i = f.row(&[0, VERSION_ID, VERSION_TAG, info[0]]);
        *info = f.version;
        f.replies[i]
    }
}

impl Processor for Cpu<'_> {
    fn cpuid(&mut self, leaf: u32) -> [u32; 4] {
        let mut f = self.0.borrow_mut();
        f.row(&[0, CPUID_ID, leaf]);
        let slot = match leaf {
            0 => 0,
            1 => 1,
            0x8000_0000 => 2,
            0x8000_0001 => 3,
            _ => panic!("CPUID leaf {leaf:#x} is not scripted"),
        };
        f.cpuid[slot * 4..][..4].try_into().unwrap()
    }
    fn movlhps_probe(&mut self) -> bool {
        !self.0.borrow().fault
    }
}

fn x87_of(w: &[u32]) -> X87Stack {
    let area = to_bytes(&w[ST..ST + 20]);
    X87Stack {
        status: w[STATUS] as u16,
        tags: w[TAGS] as u16,
        st: std::array::from_fn(|i| area[i * 10..][..10].try_into().unwrap()),
    }
}

fn words_at<const N: usize>(w: &[u32], address: u32) -> [u32; N] {
    let at = arena_index(address);
    w[at..at + N].try_into().unwrap()
}

fn string_at(w: &[u32], address: u32) -> Vec<u8> {
    let bytes = to_bytes(&w[arena_index(address)..MEMORY_WORDS + ARENA_BYTES as usize / 4]);
    bytes.into_iter().take_while(|&b| b != 0).collect()
}

/// The port on one packet: returns EAX as the port gives it and writes the
/// outputs into the packet the way the harness reports the original's.
fn run(packet: &mut [u8]) -> u32 {
    let mut w = read_words(packet);
    let rva = w[RVA];
    let (ecx, edx) = (w[ECX], w[EDX]);
    let args: [u32; 4] = w[ARGS..ARGS + 4].try_into().unwrap();
    let mut heap = Heap::default();
    for i in 0..BLOCK_LIMIT {
        let (start, bytes) = (w[BLOCKS + 2 * i], w[BLOCKS + 2 * i + 1]);
        if start != 0 {
            let at = arena_index(start);
            heap.blocks
                .insert(start, w[at..at + bytes.div_ceil(4) as usize].to_vec());
        }
    }
    let mut globals = Globals {
        hresult: w[G_HRESULT],
        driver_ptr: w[G_DRIVER],
        draw: w[G_DRAW],
        device: 0,
        window: 0,
    };
    let chips = w[G_CHIPS].to_le_bytes();
    let mut drivers = Drivers {
        selected: w[G_SELECTED] as i32,
        use_first_card: w[G_USE_FIRST],
        create_ex: 0,
        enumerate: 0,
        enumerate_ex: 0,
        renderer: w[G_RENDERER],
        chips: [chips[0], chips[1], chips[2]],
        software: w[G_SOFTWARE],
        hardware: w[G_HARDWARE],
        count: w[G_COUNT] as i32,
        filter: w[G_FILTER],
        modes: w[G_MODES],
    };
    let mut formats: FormatTable = std::array::from_fn(|i| {
        w[FORMATS + 17 * i..][..17]
            .try_into()
            .expect("17-word format entry")
    });
    let mut x87 = x87_of(&w);
    let fake = RefCell::new(Fake::new(&w));
    // Arena words written outside heap blocks.
    let mut writes: Vec<(u32, Vec<u32>)> = Vec::new();
    let eax = match rva {
        0x15a90 => cpu_features_15a90(&mut Win(&fake), &mut Cpu(&fake)),
        0x4bd0 => u32::from(hardware_filter_4bd0(&words_at(&w, ecx))),
        0x5030 => u32::from(software_filter_5030(&words_at(&w, ecx))),
        0x5040 => enum_device_5040(
            &mut globals,
            &mut drivers,
            &mut heap,
            &mut *fake.borrow_mut(),
            &[],
            &string_at(&w, args[1]),
            &words_at(&w, args[2]),
            args[3],
        ),
        0x51d0 => enum_mode_51d0(
            &mut heap,
            &mut *fake.borrow_mut(),
            &words_at(&w, args[0]),
            args[1],
        ),
        0x5280 => {
            device_identifier_5280(
                &mut globals,
                &mut drivers,
                &mut heap,
                &mut *fake.borrow_mut(),
                ecx,
                edx,
            );
            0
        }
        0x4a80 => {
            let [mut out] = words_at(&w, args[1]);
            let eax = get_d3d_video_mode_list_4a80(
                &mut drivers,
                &mut heap,
                &mut *fake.borrow_mut(),
                args[0],
                &mut out,
            );
            writes.push((args[1], vec![out]));
            eax
        }
        0x5410 => select_d3d_driver_5410(&mut drivers, &heap, args[0] as i32),
        0x5460 => get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, args[0] as i32),
        0x55e0 => {
            let mut out = (args[1] != 0).then(|| words_at::<1>(&w, args[1])[0]);
            let eax = get_max_texture_size_55e0(&mut drivers, &heap, args[0] as i32, out.as_mut());
            if let Some(out) = out {
                writes.push((args[1], vec![out]));
            }
            eax
        }
        0x5640 => get_3d_render_5640(&drivers, |this| {
            let mut f = fake.borrow_mut();
            let i = f.row(&[this, 0x08]);
            f.replies[i]
        }),
        0x8fa0 => {
            let pf: PixelFormat = words_at(&w, args[0]);
            texture_format_8fa0(&mut formats, &pf, args[1])
        }
        0x9130 => {
            let pf: PixelFormat = words_at(&w, args[0]);
            let mut context: PixelFormat = words_at(&w, args[1]);
            let eax = z_format_9130(&pf, &mut context);
            writes.push((args[1], context.to_vec()));
            eax
        }
        0x66c0 => {
            let renderer: Renderer = words_at(&w, ecx);
            let descriptor: [u32; 11] = words_at(&w, args[0]);
            let records: Vec<[u32; 3]> = (0..descriptor[3])
                .map(|i| words_at(&w, descriptor[2] + 12 * i))
                .collect();
            technique_supported_66c0(&renderer, &globals, &heap, &descriptor, &records)
        }
        0x6880 => {
            let mut renderer: Renderer = words_at(&w, ecx);
            let eax = blend_table_6880(&mut renderer, &globals, &heap);
            writes.push((ecx, renderer.to_vec()));
            eax
        }
        _ => panic!("no startup function at RVA {rva:#x}"),
    };
    for (&start, words) in &heap.blocks {
        let at = arena_index(start);
        w[at..at + words.len()].copy_from_slice(words);
    }
    for (address, words) in writes {
        let at = arena_index(address);
        w[at..at + words.len()].copy_from_slice(&words);
    }
    w[EAX] = eax;
    w[STATUS] = x87.status.into();
    w[TAGS] = x87.tags.into();
    let st: Vec<u8> = x87.st.iter().flatten().copied().collect();
    w[ST..ST + 20].copy_from_slice(&read_words(&st));
    w[G_HRESULT] = globals.hresult;
    w[G_DRIVER] = globals.driver_ptr;
    w[G_DRAW] = globals.draw;
    w[G_RENDERER] = drivers.renderer;
    let mut chips = w[G_CHIPS].to_le_bytes();
    chips[..3].copy_from_slice(&drivers.chips);
    w[G_CHIPS] = u32::from_le_bytes(chips);
    w[G_SOFTWARE] = drivers.software;
    w[G_HARDWARE] = drivers.hardware;
    w[G_COUNT] = drivers.count as u32;
    w[G_FILTER] = drivers.filter;
    w[G_MODES] = drivers.modes;
    w[G_SELECTED] = drivers.selected as u32;
    w[G_USE_FIRST] = drivers.use_first_card;
    for (i, entry) in formats.iter().enumerate() {
        w[FORMATS + 17 * i..][..17].copy_from_slice(entry);
    }
    let log = fake.into_inner().log;
    w[CALLS] = log.len() as u32;
    for (i, row) in log.iter().enumerate() {
        w[LOG + ROW * i..][..ROW].copy_from_slice(row);
    }
    packet.copy_from_slice(&to_bytes(&w));
    eax
}

fn cpu(kind: u32, leaf0: [u32; 4], features: u32) -> V {
    let mut sysinfo = [0; 9];
    sysinfo[1] = 0x1000;
    sysinfo[5] = 4;
    sysinfo[6] = kind;
    sysinfo[7] = 0x1_0000;
    sysinfo[8] = 0x0006_0006;
    let leaf1 = [0x0006_0fb1, 0x0004_0801, 0x0000_0001, features];
    V::new(0x15a90)
        .set(SYSINFO, &sysinfo)
        .set(CPUID, &leaf0)
        .set(CPUID + 4, &leaf1)
        .set(CPUID + 8, &[0x8000_0008, 0, 0, 0])
        .set(CPUID + 12, &[0, 0, 0, 0x8000_0000])
}

fn version(platform: u32, major: u32, minor: u32, build: u32, ok: u32) -> Vec<u32> {
    let mut v = vec![0; 37];
    v[0] = 0x94;
    v[1] = major;
    v[2] = minor;
    v[3] = build;
    v[4] = platform;
    v[5] = 0x2041_2020;
    // GetVersionExA is row 3: GetSystemInfo, CPUID 0, CPUID 1 come first.
    v.push(ok);
    v
}

fn leaf0(max: u32, vendor: [u32; 3]) -> [u32; 4] {
    [max, vendor[0], vendor[1], vendor[2]]
}

fn with_version(v: V, platform: u32, major: u32, minor: u32, build: u32, ok: u32) -> V {
    let words = version(platform, major, minor, build, ok);
    v.set(VERSION, &words[..37]).reply(3, words[37])
}

fn cpu_vectors() -> Vec<V> {
    const MMX: u32 = 0x80_0000;
    const SSE: u32 = 0x200_0000;
    let intel =
        |features| with_version(cpu(0x24a, leaf0(0xd, INTEL), features), 2, 10, 0, 19045, 1);
    let mut v = vec![
        intel(MMX | SSE | 0x0178_bfbf),
        with_version(cpu(0x24a, leaf0(0x2, INTEL), MMX | SSE), 2, 10, 0, 19045, 1),
        with_version(cpu(0x24a, leaf0(0x16, INTEL), MMX), 2, 10, 0, 19045, 1),
        intel(0),
        intel(MMX),
        intel(SSE),
        intel(!(MMX | SSE)),
    ];
    // GetVersionExA and the Windows 95 test 0x15b4a..0x15b77.
    for (platform, major, minor, build, ok) in [
        (1, 4, 0, 0x3b6, 0),
        (1, 4, 0, 0x3b6, 1),
        (1, 4, 0, 0x0400_03b6, 1),
        (1, 4, 0, 0x456, 1),
        (1, 4, 0, 0x457, 1),
        (1, 4, 0, 0x0400_0457, 1),
        (1, 4, 0, 0xffff, 1),
        (1, 4, 10, 0x7ce, 1),
        (1, 4, 90, 0xbb8, 1),
        (1, 5, 0, 0x3b6, 1),
        (2, 4, 0, 0x3b6, 1),
        (0, 4, 0, 0x3b6, 1),
        (2, 5, 1, 2600, 1),
    ] {
        v.push(with_version(
            cpu(0x24a, leaf0(0xd, INTEL), MMX | SSE),
            platform,
            major,
            minor,
            build,
            ok,
        ));
    }
    // MOVLHPS raises #UD: handler 0x15ba3 reloads ESI from [EBP-0xe8].
    v.push(intel(MMX | SSE).set(FAULT, &[1]));
    v.push(
        with_version(cpu(0x24a, leaf0(0x2, INTEL), MMX | SSE), 2, 10, 0, 19045, 1).set(FAULT, &[1]),
    );
    // Vendor and extended leaves 0x15bbf..0x15c00.
    let amd = |ext_max: u32, ext_edx: u32| {
        with_version(cpu(0x24a, leaf0(0xd, AMD), MMX | SSE), 2, 10, 0, 19045, 1)
            .set(CPUID + 8, &[ext_max, 0x6874_7541, 0x444d_4163, 0x6974_6e65])
            .set(CPUID + 12, &[0x00a2_0f10, 0, 0x0000_35ff, ext_edx])
    };
    v.push(amd(0x8000_0008, 0x8000_0000));
    v.push(amd(0x8000_0008, 0xefd3_fbff));
    v.push(amd(0x8000_0008, 0x7fff_ffff));
    v.push(amd(0, 0x8000_0000));
    v.push(amd(1, 0xffff_ffff));
    // Partial vendor matches: EBX only, EBX and EDX.
    v.push(with_version(
        cpu(0x24a, [0xd, AMD[0], INTEL[1], INTEL[2]], MMX),
        2,
        10,
        0,
        19045,
        1,
    ));
    v.push(with_version(
        cpu(0x24a, [0xd, AMD[0], INTEL[1], AMD[2]], MMX),
        2,
        10,
        0,
        19045,
        1,
    ));
    v.push(with_version(
        cpu(0x24a, [0xd, INTEL[0], AMD[1], AMD[2]], MMX),
        2,
        10,
        0,
        19045,
        1,
    ));
    // AMD without SSE: no GetVersionExA, the extended leaves still run.
    v.push(
        cpu(0x24a, leaf0(0x1, AMD), MMX)
            .set(CPUID + 8, &[0x8000_0001, 0, 0, 0])
            .set(CPUID + 12, &[0, 0, 0, 0x8080_0000]),
    );
    // Processor types: 386, 486, just below and above 586, AMD64.
    for kind in [0, 0x182, 0x1e6, 0x249, 0x24b, 0x21d8, 0xffff_ffff] {
        v.push(with_version(
            cpu(kind, leaf0(0xd, AMD), MMX | SSE),
            2,
            10,
            0,
            19045,
            1,
        ));
    }
    v
}

fn filter_vectors(rva: u32) -> Vec<V> {
    let with = |desc: &DeviceDesc| V::new(rva).set(ECX, &[DESC]).mem(DESC, desc);
    let base = device(HAL_DEVICE);
    let mut v = vec![with(&base), with(&device(TNL_HAL_DEVICE))];
    let edit = |f: &dyn Fn(&mut DeviceDesc)| {
        let mut d = base;
        f(&mut d);
        with(&d)
    };
    let mut guid = HAL_DEVICE;
    guid[3] ^= 1;
    v.push(edit(&|d| d[0xc4 / 4..0xc4 / 4 + 4].copy_from_slice(&guid)));
    v.push(edit(&|d| d[0xc4 / 4..0xc4 / 4 + 4].fill(0)));
    v.push(edit(&|d| d[0] = 0x4000));
    v.push(edit(&|d| d[0] = 0xfff7_ffff));
    v.push(edit(&|d| d[0] = 0x8_0000));
    // Raster caps sign of CH (ZBUFFERLESSHSR) and Z-buffer depths.
    for (raster, depth) in [
        (0x8000, 0),
        (0x7fff, 0),
        (0x7fff, 0x100),
        (0x0, 0x200),
        (0x0, 0x400),
        (0x0, 0x800),
        (0x0, 0xf8ff),
        (0xffff_7fff, 0xffff_f8ff),
    ] {
        v.push(edit(&|d| {
            d[0x44 / 4] = raster;
            d[0x78 / 4] = depth;
        }));
    }
    for size in [0, 1, 0xff, 0x100, 0x101, 0xffff_ffff] {
        v.push(edit(&|d| d[0x84 / 4] = size));
        v.push(edit(&|d| d[0x88 / 4] = size));
    }
    for caps in [0, 1, 4, 5, 0xffff_fffa, 0xffff_fffb, 0xffff_ffff] {
        v.push(edit(&|d| d[0x5c / 4] = caps));
    }
    v
}

// 0x5040 with the record at REC_A and the device at DESC.
fn device_vector(filter: u32, desc: &DeviceDesc, fields: &[(u32, u32)]) -> V {
    V::new(0x5040)
        .set(ARGS, &[TITLE, NAME, DESC, REC_A])
        .set(G_FILTER, &[filter])
        .set(G_DRAW, &[DRAW_HANDLE])
        .mem(DESC, desc)
        .mem(NAME, &text("Direct3D HAL with a name longer than 39 bytes"))
        .mem(TITLE, &text("Microsoft Direct3D Hardware acceleration"))
        .record(REC_A, None, fields)
}

fn new_replies(mut v: V, first_row: usize, count: u32) -> V {
    for i in 0..count {
        v = v.reply(first_row + i as usize, new_at(i));
    }
    v
}

fn enum_device_vectors() -> Vec<V> {
    let hal = device(HAL_DEVICE);
    let tnl = device(TNL_HAL_DEVICE);
    let mut software = hal;
    software[0] = 0x4000;
    let three = [
        surface(640, 480, 32),
        surface(800, 600, 16),
        surface(1024, 768, 8),
    ];
    let budget = [(R_VIDMEM, 0x80_0000)];
    // Software device: +0x510 and +0x10 early returns, then filter 0.
    let mut v = vec![
        device_vector(0, &software, &[(R_MODES, 1)]),
        device_vector(0, &software, &[(0x10, REC_A)]),
        new_replies(modes(device_vector(0, &software, &budget), &three), 1, 2),
        device_vector(SOFTWARE_FILTER, &hal, &budget),
        new_replies(
            modes(device_vector(SOFTWARE_FILTER, &software, &budget), &three),
            1,
            2,
        ),
    ];
    // Hardware filter rejects and accepts.
    let mut rejected = hal;
    rejected[0x78 / 4] = 0;
    v.push(device_vector(HARDWARE_FILTER, &rejected, &budget));
    // Accepted HAL replacing an older device and freeing its two modes.
    let old = device_vector(
        HARDWARE_FILTER,
        &hal,
        &[(R_VIDMEM, 0x80_0000), (R_HEAD, node_at(0))],
    )
    .node(node_at(0), 320, 200, 16, 5, node_at(1))
    .node(node_at(1), 640, 480, 16, 6, 0);
    v.push(new_replies(modes(old, &three), 3, 2));
    // Current device T&L: a HAL device is skipped, a T&L one replaces it.
    let current = |desc: &DeviceDesc, guid: [u32; 4]| {
        let base = device_vector(HARDWARE_FILTER, desc, &budget);
        let v = base.mem(REC_A + R_GUID_PTR, &[REC_A + R_GUID]);
        new_replies(modes(v.mem(REC_A + R_GUID, &guid), &three), 1, 2)
    };
    v.push(current(&hal, TNL_HAL_DEVICE));
    v.push(current(&tnl, TNL_HAL_DEVICE));
    v.push(current(&hal, HAL_DEVICE));
    v.push(current(&tnl, HAL_DEVICE));
    let mut near = TNL_HAL_DEVICE;
    near[0] ^= 0x100;
    v.push(current(&hal, near));
    // No display modes.
    v.push(device_vector(HARDWARE_FILTER, &hal, &budget));
    // Texture budget clamp 0x5145..0x5168 and its five exits.
    let clamp = |caps2: u32, devcaps: u32, width: u32, total: u32| {
        let mut d = hal;
        d[0] = devcaps;
        d[0x84 / 4] = width;
        let v = device_vector(HARDWARE_FILTER, &d, &[(R_CAPS2, caps2), (R_VIDMEM, total)]);
        new_replies(
            modes(v, &[surface(640, 480, 32), surface(1024, 768, 32)]),
            1,
            2,
        )
    };
    v.push(clamp(0, 0x8_4000, 0x100, 0x80_0000));
    v.push(clamp(0x8_0000, 0x8_4000, 0x100, 0x80_0000));
    v.push(clamp(0, 0x8_0000, 0x100, 0x80_0000));
    v.push(clamp(0x200, 0x8_4000, 0x100, 0x80_0000));
    v.push(clamp(0, 0x8_4000, 0x200, 0x80_0000));
    v.push(clamp(0, 0x8_4000, 0x100, 0x40_0000));
    v.push(clamp(0, 0x8_4000, 0x100, 0x40_0001));
    // ZBUFFERLESSHSR drops the Z share; a mode over the budget keeps +0x7c.
    let mut hsr = hal;
    hsr[0x44 / 4] |= 0x8000;
    v.push(new_replies(
        modes(
            device_vector(HARDWARE_FILTER, &hsr, &[(R_VIDMEM, 0x30_0000)]),
            &[
                surface(640, 480, 32),
                surface(800, 600, 16),
                surface(1024, 768, 32),
            ],
        ),
        1,
        3,
    ));
    v.push(new_replies(
        modes(
            device_vector(HARDWARE_FILTER, &hal, &[(R_VIDMEM, 0x30_0000)]),
            &[
                surface(640, 480, 32),
                surface(800, 600, 16),
                surface(1024, 768, 32),
            ],
        ),
        1,
        3,
    ));
    // operator new fails in the mode callback: enumeration stops.
    v.push(
        modes(device_vector(HARDWARE_FILTER, &hal, &budget), &three)
            .reply(1, new_at(0))
            .reply(2, 0),
    );
    // Render depths without 32 bits; an EnumDisplayModes failure HRESULT.
    let mut sixteen = hal;
    sixteen[0x74 / 4] = 0x400;
    v.push(new_replies(
        modes(device_vector(HARDWARE_FILTER, &sixteen, &budget), &three),
        1,
        1,
    ));
    v.push(
        new_replies(
            modes(device_vector(HARDWARE_FILTER, &hal, &budget), &three),
            1,
            2,
        )
        .reply(0, 0x8876_0064),
    );
    // strncpy 0x50ce (CALL 0x2a8c0) of names shorter than 0x27 bytes over a
    // name field pre-filled with 0x5a: the copy stops at the NUL and pads
    // with NUL up to 0x27 bytes, byte +0x8f keeps its 0x5a. A 38-byte name
    // leaves one pad byte.
    for (desc, name) in [
        (&hal, "Direct3D HAL"),
        (&tnl, "Direct3D T&L HAL"),
        (&hal, ""),
        (&hal, "Direct3D HAL with a 38-byte long name!"),
    ] {
        v.push(
            device_vector(HARDWARE_FILTER, desc, &budget)
                .mem(REC_A + R_NAME, &[0x5a5a_5a5a; 10])
                .mem(NAME, &[0x7777_7777; 16])
                .mem(NAME, &text(name)),
        );
    }
    v
}

fn enum_mode_vectors() -> Vec<V> {
    let with = |depths: u32, mode: SurfaceDesc| {
        V::new(0x51d0)
            .set(ARGS, &[DESC, REC_A])
            .mem(DESC, &mode)
            .record(REC_A, None, &[(R_RENDER_DEPTH, depths)])
            .reply(0, new_at(0))
    };
    let mut v = Vec::new();
    for bpp in [32, 24, 16, 8, 15, 0, 4] {
        v.push(with(0x700 | 0x800, surface(640, 480, bpp)));
        v.push(with(0x0f8ff, surface(640, 480, bpp)));
    }
    for depths in [0x100, 0x200, 0x400] {
        for bpp in [32, 24, 16] {
            v.push(with(depths, surface(800, 600, bpp)));
        }
    }
    // Appends after two nodes; operator new fails.
    v.push(
        with(0x100, surface(1024, 768, 32))
            .mem(REC_A + R_HEAD, &[node_at(0)])
            .node(node_at(0), 320, 200, 32, 0, node_at(1))
            .node(node_at(1), 640, 480, 32, 0, 0),
    );
    v.push(with(0x100, surface(640, 480, 32)).reply(0, 0));
    v
}

fn identifier(vendor: u32, device: u32, whql: u32) -> Vec<u32> {
    let mut ident = vec![0; 0x430 / 4];
    let driver = text("ati2dvag.dll");
    ident[..driver.len()].copy_from_slice(&driver);
    let description = text("Radeon X1950 Series");
    ident[0x200 / 4..0x200 / 4 + description.len()].copy_from_slice(&description);
    ident[0x1fc / 4] = 0x5a5a_5a5a;
    ident[0x3fc / 4] = 0xa5a5_a5a5;
    ident[0x400 / 4] = 0x0006_000e;
    ident[0x404 / 4] = 0x000a_1234;
    ident[0x408 / 4] = vendor;
    ident[0x40c / 4] = device;
    ident[0x410 / 4] = 0x0d02_1002;
    ident[0x414 / 4] = 0x9a;
    ident[0x418 / 4..0x418 / 4 + 4].copy_from_slice(&[1, 2, 3, 4]);
    ident[0x428 / 4] = whql;
    ident
}

fn identifier_vectors() -> Vec<V> {
    let with = |guid: u32, vendor: u32, device: u32| {
        V::new(0x5280)
            .set(ECX, &[guid])
            .set(EDX, &[REC_A])
            .set(G_DRAW, &[DRAW_HANDLE])
            .set(G_CHIPS, &[0xa500_0000])
            .set(G_HRESULT, &[0x1234])
            .set(IDENTIFY, &[1])
            .set(IDENT, &identifier(vendor, device, 0x0001_0203))
            .record(
                REC_A,
                None,
                &[(R_CLASS, 0x77), (R_DESCRIPTION, 0x3333_3333)],
            )
    };
    let mut v = Vec::new();
    for (vendor, device) in [
        (0x12d2, 0x18),
        (0x12d2, 0x19),
        (0x12d2, 0x20),
        (0x10de, 0x20),
        (0x10de, 0x10),
        (0x10de, 0x27),
        (0x10de, 0x28),
        (0x10de, 0xff),
        (0x10de, 0x100),
        (0x10de, 0x103),
        (0x10de, 0x104),
        (0x10de, 0x0),
        (0x121a, 5),
        (0x121a, 3),
        (0x121a, 1),
        (0x1002, 0x4750),
        (0x1002, 0x6981),
        (0x8086, 0x4750),
        (0x5333, 0x8a22),
    ] {
        v.push(with(0, vendor, device));
    }
    v.push(with(REC_B, 0x1002, 0x4750));
    v.push(with(0xffff_ffff, 0x121a, 5));
    // GetDeviceIdentifier fails without writing: the zeroed buffer counts.
    v.push(with(0, 0x121a, 5).set(IDENTIFY, &[0]).reply(0, 0x8007_0057));
    v.push(with(0, 0x10de, 0x20).reply(0, 0x8876_0064));
    v
}

// Three hardware records A -> B -> C with mode lists and texture limits.
fn driver_list(rva: u32) -> V {
    let guard = [0xc500_0000, 0xc500_0000, 0x44ff_e000, 0x44ff_e000];
    V::new(rva)
        .set(G_HARDWARE, &[REC_A])
        .set(G_COUNT, &[3])
        .record(
            REC_A,
            Some(HAL_DEVICE),
            &[
                (R_NEXT, REC_B),
                (R_HEAD, node_at(0)),
                (R_WHQL, 0x11),
                (R_MAX_WIDTH, 0x800),
                (R_MAX_HEIGHT, 0x400),
                (0x45c, 0x8190),
                (0x470, 0x4210),
                (0x474, 0x20),
                (R_CAPS2, 0x8_0000),
            ],
        )
        .mem(REC_A + R_DESCRIPTION, &text("RADEON"))
        .mem(REC_A + R_NAME, &text("Direct3D HAL"))
        .mem(REC_A + 0x4b0, &guard)
        .node(node_at(0), 640, 480, 32, 0x10_0000, node_at(1))
        .node(node_at(1), 800, 600, 16, 0, node_at(2))
        .node(node_at(2), 1024, 768, 32, 0x8_0000, 0)
        .record(
            REC_B,
            Some(TNL_HAL_DEVICE),
            &[
                (R_NEXT, REC_C),
                (R_HEAD, node_at(3)),
                (R_WHQL, 0x22),
                (R_MAX_WIDTH, 0x100),
                (R_MAX_HEIGHT, 0x800),
                (0x45c, 0x10),
                (0x470, 0x200),
                (R_CAPS2, 0x200),
            ],
        )
        .mem(REC_B + R_NAME, &text("Direct3D T&L HAL"))
        .mem(REC_B + 0x4b0, &[0, 0, 0, 0])
        .node(node_at(3), 640, 480, 16, 0x2000, node_at(4))
        .node(node_at(4), 512, 384, 16, 0, 0)
        .record(
            REC_C,
            Some(HAL_DEVICE),
            &[
                (R_NEXT, 0),
                (R_HEAD, 0),
                (R_WHQL, 0x33),
                (R_MAX_WIDTH, 0x4000),
                (R_MAX_HEIGHT, 0x4000),
                (0x45c, 0x1_0000),
                (0x474, 0xffff_ffff),
            ],
        )
        .mem(REC_C + R_DESCRIPTION, &text("Voodoo3"))
        .mem(REC_C + 0x4b0, &guard)
}

fn mode_list_vectors() -> Vec<V> {
    let with = |selected: u32, first: u32| {
        driver_list(0x4a80)
            .set(ARGS, &[0x55aa, OUT])
            .mem(OUT, &[0xdead_beef])
            .set(G_SELECTED, &[selected])
            .set(G_USE_FIRST, &[first])
            .reply(1, new_at(0))
    };
    vec![
        with(u32::MAX, 1).set(G_COUNT, &[0]).set(G_MODES, &[0x77]),
        with(u32::MAX, 1),
        with(u32::MAX, 0),
        with(u32::MAX, 0).set(G_COUNT, &[2]),
        with(0, 0),
        with(1, 1),
        with(2, 1),
        with(u32::MAX, 0x8000_0000),
        with(0, 1).reply(1, 0),
        with(1, 1)
            .set(G_MODES, &[OLD])
            .block(OLD, 0x20)
            .mem(OLD, &[1, 2, 3, 4, 5, 6, 7, 8]),
        // All nodes without a texture budget: operator new(0).
        with(1, 1).mem(node_at(3) + 0x7c, &[0]),
    ]
}

fn select_vectors() -> Vec<V> {
    let with = |index: u32| {
        driver_list(0x5410)
            .set(ARGS, &[index])
            .set(G_SELECTED, &[7])
    };
    vec![
        with(0),
        with(1),
        with(2),
        with(3),
        with(u32::MAX),
        with(0xffff_fffe),
        with(0x8000_0000),
        with(2).set(G_COUNT, &[0x7fff_ffff]),
    ]
}

// An x87 register image (FNSAVE order) of distinct non-zero bytes 0xa0..0xef,
// so that a register the port writes, or fails to, differs from the original.
fn seeded_image() -> [u32; 20] {
    let bytes: Vec<u8> = (0..80).map(|i| 0xa0 + i).collect();
    read_words(&bytes).try_into().unwrap()
}

fn caps_vectors() -> Vec<V> {
    // The FLD 0.0 / FCOMP pairs of 0x54b0 push into and pop from the empty
    // register below TOP; the seeded image shows which one they leave 0.0.
    let with = |index: u32| {
        driver_list(0x5460)
            .set(ARGS, &[index])
            .set(G_SELECTED, &[7])
            .set(ST, &seeded_image())
    };
    vec![
        with(0),
        with(1),
        with(2),
        with(3),
        with(0xffff_fffe),
        with(0x8000_0000),
        with(u32::MAX),
        with(u32::MAX).set(G_RENDERER, &[RENDERER_HANDLE]),
        with(u32::MAX)
            .set(G_RENDERER, &[RENDERER_HANDLE])
            .set(G_DRIVER, &[REC_B]),
        with(u32::MAX).set(G_DRIVER, &[REC_A]),
        // A list shorter than the count: the walk ends on a null record.
        with(2).mem(REC_B + R_NEXT, &[0]),
        // x87 stack not empty on entry: ST(0) = 1.0 in physical register 7,
        // the seeded bytes of ST(1) from byte 10 on.
        with(0)
            .set(TAGS, &[0x3fff])
            .set(STATUS, &[0x3800])
            .set(ST, &[0, 0x8000_0000, 0xabaa_3fff]),
    ]
}

fn texture_size_vectors() -> Vec<V> {
    let with = |index: u32, out: u32| {
        driver_list(0x55e0)
            .set(ARGS, &[index, out])
            .mem(OUT, &[0xdead_beef])
            .set(G_SELECTED, &[7])
    };
    vec![
        with(0, OUT),
        with(1, OUT),
        with(2, OUT),
        with(0, 0),
        with(3, OUT),
        with(u32::MAX, OUT),
        with(0x8000_0000, OUT),
        with(0, OUT).mem(REC_A + R_MAX_WIDTH, &[0]),
        with(0, OUT).mem(REC_A + R_MAX_HEIGHT, &[0]),
        with(1, OUT).mem(REC_B + R_MAX_WIDTH, &[0x800]),
    ]
}

fn render_vectors() -> Vec<V> {
    vec![
        V::new(0x5640),
        V::new(0x5640)
            .set(G_RENDERER, &[RENDERER_HANDLE])
            .reply(0, 2),
    ]
}

fn texture_format_vectors() -> Vec<V> {
    // RGB565, no alpha.
    let pf = [0x20, 0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0];
    let entry = |found: u32, edit: usize, value: u32| {
        let mut e = [0_u32; 17];
        e[..6].copy_from_slice(&[0x40, 16, 0xf800, 0x7e0, 0x1f, 0]);
        if edit < 6 {
            e[edit] = value;
        }
        e[6] = found;
        e[7] = 0x1000_5900;
        e[8] = 0x1000_5930;
        e[9..17].copy_from_slice(&[9, 9, 9, 9, 9, 9, 9, 9]);
        e
    };
    let table: Vec<u32> = [
        entry(1, 6, 0),
        entry(0, 0, 0x41),
        entry(0, 1, 15),
        entry(0, 2, 0x7c00),
        entry(0, 3, 0x3e0),
        entry(0, 4, 0x1e),
        entry(0, 5, 0x8000),
        entry(0, 6, 0),
        entry(0, 6, 0),
    ]
    .concat();
    let with = |pf: &[u32; 8]| {
        V::new(0x8fa0)
            .set(ARGS, &[PF, 0xc0de])
            .set(FORMATS, &table)
            .mem(PF, pf)
    };
    let mut other = pf;
    other[5] = 0x3e0;
    let mut a = pf;
    a[7] = 0x8000;
    vec![with(&pf), with(&other), with(&a), with(&[0; 8])]
}

fn z_format_vectors() -> Vec<V> {
    let with = |pf: [u32; 8], ctx: [u32; 8]| {
        V::new(0x9130)
            .set(ARGS, &[PF, CTX])
            .mem(PF, &pf)
            .mem(CTX, &ctx)
    };
    let z16 = [0x20, 0x400, 0, 16, 0, 0xffff, 0, 0];
    let z24 = [0x20, 0x400, 0, 24, 8, 0xff_ffff, 0, 0];
    let ctx = [0, 0, 0, 16, 0, 0, 0, 0];
    vec![
        with(z16, ctx),
        with(z24, ctx),
        with(z24, [7, 7, 7, 24, 7, 7, 7, 7]),
        with([0; 8], [0; 8]),
    ]
}

fn technique_vectors() -> Vec<V> {
    let with = |mask: u32, class: u32, ops: u32, stages: u32, records: &[[u32; 3]]| {
        let mut descriptor = [0_u32; 11];
        descriptor[0] = 0x1234;
        descriptor[2] = RECORDS;
        descriptor[3] = records.len() as u32;
        descriptor[4] = mask;
        V::new(0x66c0)
            .set(ECX, &[RENDERER])
            .set(ARGS, &[DESCRIPTOR])
            .set(G_DRIVER, &[REC_A])
            .record(REC_A, None, &[(R_CLASS, class), (0x4cc, ops)])
            .mem(RENDERER + 0x7c, &[stages])
            .mem(DESCRIPTOR, &descriptor)
            .mem(RECORDS, &records.concat())
    };
    let mut v = vec![
        with(0x1c, 0x2, 0xffff_ffff, 8, &[]),
        with(0x1c, 0x1, 0xffff_ffff, 8, &[]),
        with(0x1c, 0x4, 0xffff_ffff, 8, &[]),
        with(0x1c, 0x4, 0xffff_ffff, 7, &[]),
        with(0x1c, 0x4, 0xffff_ffff, 0xffff_ffff, &[]),
    ];
    // Stage limit: skips, the SETL both ways, and a stage equal to the limit.
    let list = [
        [u32::MAX, 1, 1],
        [3, 1, 1],
        [5, 1, 1],
        [2, 2, 1],
        [1, 4, 0x19],
        [1, 4, 1],
        [1, 4, 0],
        [0, 3, 5],
    ];
    for stages in [3, 2, 0x8000_0000] {
        v.push(with(0x4, 0x4, 0xffff_ffff, stages, &list));
    }
    v.push(with(0x4, 0x4, 0, 8, &[[7, 1, 1]]));
    v.push(with(0x4, 0x4, 0, 6, &[[7, 1, 1]]));
    v.push(with(0x4, 0x4, 0, 7, &[[8, 1, 1], [0x8000_0000, 1, 1]]));
    // Every switch arm passing, then each arm failing alone (kinds 1 and 4).
    let all: Vec<[u32; 3]> = (2..=0x18)
        .map(|value| [0, 1 + 3 * (value & 1), value])
        .collect();
    v.push(with(0x4, 0x4, 0xffff_ffff, 8, &all));
    v.push(with(0x4, 0x4, 0x01ff_fffe, 8, &all));
    for value in 2..=0x18_u32 {
        let kind = if value % 2 == 0 { 1 } else { 4 };
        v.push(with(
            0x4,
            0x4,
            !(1 << (value - 1)),
            8,
            &[[0, kind, value], [1, 2, value]],
        ));
    }
    v
}

fn blend_vectors() -> Vec<V> {
    let with = |src: u32, dst: u32, class: u32| {
        V::new(0x6880)
            .set(ECX, &[RENDERER])
            .set(G_DRIVER, &[REC_A])
            .record(REC_A, None, &[(0x464, src), (0x468, dst), (R_CLASS, class)])
            .mem(RENDERER + 0xf4, &[0xcccc_cccc; 8])
    };
    let mut v = Vec::new();
    for (src, dst) in [
        (0, 0),
        (0x111, 0x27),
        (0x10, 0),
        (0x10, 1),
        (0x10, 2),
        (0x10, 0x20),
        (0x10, 0x23),
        (1, 4),
        (1, 0x23),
        (0x100, 4),
        (0x100, 0x23),
        (0xffff_ffff, 0xffff_ffff),
        (0xffff_feee, 0xffff_ffd8),
    ] {
        v.push(with(src, dst, 1));
    }
    v.push(with(0x111, 0x27, 2));
    v.push(with(0x10, 0x2, 2));
    v.push(with(0x111, 0x27, 0x102));
    v
}

fn vectors(rva: u32) -> Vec<Vec<u8>> {
    let list = match rva {
        0x15a90 => cpu_vectors(),
        0x4bd0 | 0x5030 => filter_vectors(rva),
        0x5040 => enum_device_vectors(),
        0x51d0 => enum_mode_vectors(),
        0x5280 => identifier_vectors(),
        0x4a80 => mode_list_vectors(),
        0x5410 => select_vectors(),
        0x5460 => caps_vectors(),
        0x55e0 => texture_size_vectors(),
        0x5640 => render_vectors(),
        0x8fa0 => texture_format_vectors(),
        0x9130 => z_format_vectors(),
        0x66c0 => technique_vectors(),
        0x6880 => blend_vectors(),
        _ => panic!("no vectors for RVA {rva:#x}"),
    };
    list.iter().map(V::bytes).collect()
}

// The port's EAX and EAX word against the original's: AL for the filters,
// nothing for 0x5280 (see the module comment).
fn eax_mask(rva: u32) -> u32 {
    match rva {
        0x4bd0 | 0x5030 => 0xff,
        0x5280 => 0,
        _ => u32::MAX,
    }
}

type Captured = (u32, usize, u32, &'static [(u16, u32)]);

/// The 0x15a90 vectors whose MOVLHPS raises #UD. Their x87 register image is
/// not compared: the exception dispatch of the harness process (the UD2 at
/// 0x15b91 unwinding through the original's __try handler 0x15ba3) leaves
/// its own values in the empty registers, different from run to run. The tag,
/// status and control words are still compared. Every other vector compares
/// the image.
fn movlhps_fault(w: &[u32]) -> bool {
    w[RVA] == 0x15a90 && w[FAULT] != 0
}

#[test]
fn startup_port_matches_captured_vectors() {
    let mut seen = 0;
    for &rva in &FUNCTIONS {
        let inputs = vectors(rva);
        let captured: Vec<_> = CAPTURED.iter().filter(|c| c.0 == rva).collect();
        assert_eq!(
            captured.len(),
            inputs.len(),
            "RVA {rva:#x}: captured vectors"
        );
        let mask = eax_mask(rva);
        for &&(_, index, eax, changes) in &captured {
            let mut packet = inputs[index].clone();
            let mut expected = read_words(&packet);
            for &(at, value) in changes {
                expected[usize::from(at)] = value;
            }
            let port = run(&mut packet);
            assert_eq!(port & mask, eax & mask, "RVA {rva:#x}, vector {index}, EAX");
            let actual = read_words(&packet);
            let skip_image = movlhps_fault(&expected);
            for (at, (a, e)) in actual.iter().zip(&expected).enumerate() {
                if skip_image && (ST..ST + 20).contains(&at) {
                    continue;
                }
                let m = if at == EAX { mask } else { u32::MAX };
                assert_eq!(
                    a & m,
                    e & m,
                    "RVA {rva:#x}, vector {index}, word {at}: port {a:#x}, original {e:#x}"
                );
            }
            seen += 1;
        }
    }
    assert_eq!(seen, CAPTURED.len());
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn startup_captured_matches_original() {
    let print = std::env::var_os("FPARKAN_PRINT_CAPTURED").is_some();
    for &rva in &FUNCTIONS {
        let inputs = vectors(rva);
        let results = original_results("Ngi32.dll", rva, MEMORY, "ngistartup", &inputs);
        for (index, (input, (eax, output))) in inputs.iter().zip(&results).enumerate() {
            let before = read_words(input);
            let after = read_words(output);
            let skip_image = movlhps_fault(&before);
            let changes: Vec<(u16, u32)> = before
                .iter()
                .zip(&after)
                .enumerate()
                .filter(|&(at, (b, a))| b != a && !(skip_image && (ST..ST + 20).contains(&at)))
                .map(|(at, (_, &a))| (at as u16, a))
                .collect();
            if print {
                let list: Vec<String> = changes
                    .iter()
                    .map(|(at, value)| format!("({at}, {value:#x})"))
                    .collect();
                println!("    ({rva:#x}, {index}, {eax:#x}, &[{}]),", list.join(", "));
                continue;
            }
            let captured = CAPTURED
                .iter()
                .find(|c| c.0 == rva && c.1 == index)
                .unwrap_or_else(|| panic!("RVA {rva:#x}, vector {index}: not captured"));
            assert_eq!(captured.2, *eax, "RVA {rva:#x}, vector {index}: EAX");
            assert_eq!(
                captured.3,
                changes.as_slice(),
                "RVA {rva:#x}, vector {index}: changed words"
            );
        }
    }
}

// EAX and the words each vector changes (index, value), captured from the
// original DLL through `ngistartup`.
#[rustfmt::skip]
const CAPTURED: &[Captured] = &[
    (0x15a90, 0, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 1, 0x3068000, &[(7, 0x3068000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 2, 0x68000, &[(7, 0x68000), (43, 0x3), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1)]),
    (0x15a90, 3, 0x20000, &[(7, 0x20000), (43, 0x3), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1)]),
    (0x15a90, 4, 0x28000, &[(7, 0x28000), (43, 0x3), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1)]),
    (0x15a90, 5, 0x3020000, &[(7, 0x3020000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 6, 0x20000, &[(7, 0x20000), (43, 0x3), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1)]),
    (0x15a90, 7, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 8, 0x28000, &[(7, 0x28000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 9, 0x28000, &[(7, 0x28000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 10, 0x28000, &[(7, 0x28000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 11, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 12, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 13, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 14, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 15, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 16, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 17, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 18, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 19, 0x3028000, &[(7, 0x3028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 20, 0x1028000, &[(7, 0x1028000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 21, 0x1068000, &[(7, 0x1068000), (43, 0x4), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94)]),
    (0x15a90, 22, 0x3828000, &[(7, 0x3828000), (43, 0x6), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94), (4129, 0xa20f), (4130, 0x80000000), (4137, 0xa20f), (4138, 0x80000001)]),
    (0x15a90, 23, 0x3828000, &[(7, 0x3828000), (43, 0x6), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94), (4129, 0xa20f), (4130, 0x80000000), (4137, 0xa20f), (4138, 0x80000001)]),
    (0x15a90, 24, 0x3028000, &[(7, 0x3028000), (43, 0x6), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94), (4129, 0xa20f), (4130, 0x80000000), (4137, 0xa20f), (4138, 0x80000001)]),
    (0x15a90, 25, 0x3028000, &[(7, 0x3028000), (43, 0x5), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94), (4129, 0xa20f), (4130, 0x80000000)]),
    (0x15a90, 26, 0x3828000, &[(7, 0x3828000), (43, 0x6), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94), (4129, 0xa20f), (4130, 0x80000000), (4137, 0xa20f), (4138, 0x80000001)]),
    (0x15a90, 27, 0x28000, &[(7, 0x28000), (43, 0x3), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1)]),
    (0x15a90, 28, 0x28000, &[(7, 0x28000), (43, 0x3), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1)]),
    (0x15a90, 29, 0x28000, &[(7, 0x28000), (43, 0x3), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1)]),
    (0x15a90, 30, 0x828000, &[(7, 0x828000), (43, 0x5), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0xa20f), (4122, 0x80000000), (4129, 0xa20f), (4130, 0x80000001)]),
    (0x15a90, 31, 0x0, &[(43, 0x1), (4097, 0x3108c), (4098, 0xd00044)]),
    (0x15a90, 32, 0x0, &[(43, 0x1), (4097, 0x3108c), (4098, 0xd00044)]),
    (0x15a90, 33, 0x10000, &[(7, 0x10000), (43, 0x1), (4097, 0x3108c), (4098, 0xd00044)]),
    (0x15a90, 34, 0x0, &[(43, 0x1), (4097, 0x3108c), (4098, 0xd00044)]),
    (0x15a90, 35, 0x3808000, &[(7, 0x3808000), (43, 0x6), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94), (4129, 0xa20f), (4130, 0x80000000), (4137, 0xa20f), (4138, 0x80000001)]),
    (0x15a90, 36, 0x3808000, &[(7, 0x3808000), (43, 0x6), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94), (4129, 0xa20f), (4130, 0x80000000), (4137, 0xa20f), (4138, 0x80000001)]),
    (0x15a90, 37, 0x3808000, &[(7, 0x3808000), (43, 0x6), (4097, 0x3108c), (4098, 0xd00044), (4105, 0xa20f), (4113, 0xa20f), (4114, 0x1), (4121, 0x31088), (4122, 0xd000ec), (4123, 0x94), (4129, 0xa20f), (4130, 0x80000000), (4137, 0xa20f), (4138, 0x80000001)]),
    (0x4bd0, 0, 0x1, &[(7, 0x1)]),
    (0x4bd0, 1, 0x1, &[(7, 0x1)]),
    (0x4bd0, 2, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 3, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 4, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 5, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 6, 0x1, &[(7, 0x1)]),
    (0x4bd0, 7, 0x1, &[(7, 0x1)]),
    (0x4bd0, 8, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 9, 0x1, &[(7, 0x1)]),
    (0x4bd0, 10, 0x1, &[(7, 0x1)]),
    (0x4bd0, 11, 0x1, &[(7, 0x1)]),
    (0x4bd0, 12, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 13, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 14, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 15, 0x1, &[(7, 0x1)]),
    (0x4bd0, 16, 0x1, &[(7, 0x1)]),
    (0x4bd0, 17, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 18, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 19, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 20, 0x3e002000, &[(7, 0x3e002000)]),
    (0x4bd0, 21, 0x1, &[(7, 0x1)]),
    (0x4bd0, 22, 0x1, &[(7, 0x1)]),
    (0x4bd0, 23, 0x1, &[(7, 0x1)]),
    (0x4bd0, 24, 0x1, &[(7, 0x1)]),
    (0x4bd0, 25, 0x1, &[(7, 0x1)]),
    (0x4bd0, 26, 0x1, &[(7, 0x1)]),
    (0x4bd0, 27, 0x0, &[]),
    (0x4bd0, 28, 0x0, &[]),
    (0x4bd0, 29, 0x0, &[]),
    (0x4bd0, 30, 0x1, &[(7, 0x1)]),
    (0x4bd0, 31, 0xffffff00, &[(7, 0xffffff00)]),
    (0x4bd0, 32, 0xffffff00, &[(7, 0xffffff00)]),
    (0x4bd0, 33, 0xffffff01, &[(7, 0xffffff01)]),
    (0x5030, 0, 0x0, &[]),
    (0x5030, 1, 0x0, &[]),
    (0x5030, 2, 0x0, &[]),
    (0x5030, 3, 0x0, &[]),
    (0x5030, 4, 0x1, &[(7, 0x1)]),
    (0x5030, 5, 0x1f01, &[(7, 0x1f01)]),
    (0x5030, 6, 0x0, &[]),
    (0x5030, 7, 0x0, &[]),
    (0x5030, 8, 0x0, &[]),
    (0x5030, 9, 0x0, &[]),
    (0x5030, 10, 0x0, &[]),
    (0x5030, 11, 0x0, &[]),
    (0x5030, 12, 0x0, &[]),
    (0x5030, 13, 0x0, &[]),
    (0x5030, 14, 0x0, &[]),
    (0x5030, 15, 0x0, &[]),
    (0x5030, 16, 0x0, &[]),
    (0x5030, 17, 0x0, &[]),
    (0x5030, 18, 0x0, &[]),
    (0x5030, 19, 0x0, &[]),
    (0x5030, 20, 0x0, &[]),
    (0x5030, 21, 0x0, &[]),
    (0x5030, 22, 0x0, &[]),
    (0x5030, 23, 0x0, &[]),
    (0x5030, 24, 0x0, &[]),
    (0x5030, 25, 0x0, &[]),
    (0x5030, 26, 0x0, &[]),
    (0x5030, 27, 0x0, &[]),
    (0x5030, 28, 0x0, &[]),
    (0x5030, 29, 0x0, &[]),
    (0x5030, 30, 0x0, &[]),
    (0x5030, 31, 0x0, &[]),
    (0x5030, 32, 0x0, &[]),
    (0x5030, 33, 0x0, &[]),
    (0x5040, 0, 0x1, &[(7, 0x1)]),
    (0x5040, 1, 0x1, &[(7, 0x1)]),
    (0x5040, 2, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0x4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x540e00), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 3, 0x1, &[(7, 0x1)]),
    (0x5040, 4, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0x4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x540e00), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 5, 0x1, &[(7, 0x1)]),
    (0x5040, 6, 0x1, &[(7, 0x1), (43, 0x5), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x540e00), (4097, 0x2a78a), (4098, 0x3e001200), (4105, 0x2a78a), (4106, 0x3e001290), (4112, 0x11110000), (4113, 0x20), (4116, 0x3e000000), (4117, 0x100051d0), (4118, 0x3), (4121, 0x2a8b0), (4122, 0x84), (4123, 0x3e002400), (4129, 0x2a8b0), (4130, 0x84), (4131, 0x3e002488)]),
    (0x5040, 7, 0x1, &[(7, 0x1)]),
    (0x5040, 8, 0x1, &[(7, 0x1), (43, 0x3), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x540e00), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 9, 0x1, &[(7, 0x1), (43, 0x3), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x540e00), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 10, 0x1, &[(7, 0x1), (43, 0x3), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0xf5049e78), (1336, 0x11d24861), (1337, 0xa00007a4), (1338, 0xa82906c9), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x540e00), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 11, 0x1, &[(7, 0x1), (43, 0x3), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x540e00), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 12, 0x1, &[(7, 0x1), (43, 0x1), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0)]),
    (0x5040, 13, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0x84000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x100), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x112000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x300), (3365, 0x400), (3366, 0x1000), (3380, 0x20), (3381, 0x40), (3383, 0x20), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x2), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 14, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0x84000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x100), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x300), (3365, 0x400), (3366, 0x1000), (3380, 0x20), (3381, 0x40), (3383, 0x20), (3393, 0x80000), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x2), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 15, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0x80000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x100), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x300), (3365, 0x400), (3366, 0x1000), (3380, 0x20), (3381, 0x40), (3383, 0x20), (3393, 0x80000), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x2), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 16, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0x84000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x100), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x300), (3365, 0x400), (3366, 0x1000), (3380, 0x20), (3381, 0x40), (3383, 0x20), (3393, 0x80000), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x2), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 17, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0x84000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x200), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x300), (3365, 0x400), (3366, 0x1000), (3380, 0x20), (3381, 0x40), (3383, 0x20), (3393, 0x80000), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x2), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 18, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0x84000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x100), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x112000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x300), (3365, 0x400), (3366, 0x1000), (3380, 0x20), (3381, 0x40), (3383, 0x20), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x2), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 19, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0x84000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x100), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x112000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x300), (3365, 0x400), (3366, 0x1000), (3380, 0x20), (3381, 0x40), (3383, 0x20), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x2), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 20, 0x1, &[(7, 0x1), (43, 0x4), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0x80b1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x3), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0xa8000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x12b400), (3394, 0x3e002510), (3396, 0x7c), (3397, 0x100f), (3398, 0x300), (3399, 0x400), (3400, 0x1000), (3414, 0x20), (3415, 0x40), (3417, 0x20), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488), (4121, 0x2a8b0), (4122, 0x84), (4123, 0x3e002510)]),
    (0x5040, 21, 0x1, &[(7, 0x1), (43, 0x4), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x3), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x12000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x40e00), (3394, 0x3e002510), (3396, 0x7c), (3397, 0x100f), (3398, 0x300), (3399, 0x400), (3400, 0x1000), (3414, 0x20), (3415, 0x40), (3417, 0x20), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488), (4121, 0x2a8b0), (4122, 0x84), (4123, 0x3e002510)]),
    (0x5040, 22, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x2), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84)]),
    (0x5040, 23, 0x1, &[(7, 0x1), (43, 0x2), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x400), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x258), (3331, 0x320), (3332, 0x640), (3346, 0x20), (3347, 0x40), (3349, 0x10), (3359, 0x540e00), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400)]),
    (0x5040, 24, 0x1, &[(7, 0x1), (43, 0x3), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x656d616e), (1056, 0x6e6f6c20), (1057, 0x20726567), (1058, 0x6e616874), (1059, 0x393320), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (1348, 0x2), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (3359, 0x512000), (3360, 0x3e002488), (3362, 0x7c), (3363, 0x100f), (3364, 0x258), (3365, 0x320), (3366, 0x640), (3380, 0x20), (3381, 0x40), (3383, 0x10), (3393, 0x540e00), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0), (4102, 0x3), (4105, 0x2a8b0), (4106, 0x84), (4107, 0x3e002400), (4113, 0x2a8b0), (4114, 0x84), (4115, 0x3e002488)]),
    (0x5040, 25, 0x1, &[(7, 0x1), (43, 0x1), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x0), (1054, 0x0), (1055, 0x0), (1056, 0x0), (1057, 0x0), (1058, 0x0), (1059, 0x5a000000), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0)]),
    (0x5040, 26, 0x1, &[(7, 0x1), (43, 0x1), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c265420), (1053, 0x4c414820), (1054, 0x0), (1055, 0x0), (1056, 0x0), (1057, 0x0), (1058, 0x0), (1059, 0x5a000000), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0xf5049e78), (1336, 0x11d24861), (1337, 0xa00007a4), (1338, 0xa82906c9), (1345, 0x1), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0)]),
    (0x5040, 27, 0x1, &[(7, 0x1), (43, 0x1), (1029, 0x3e0004dc), (1050, 0x0), (1051, 0x0), (1052, 0x0), (1053, 0x0), (1054, 0x0), (1055, 0x0), (1056, 0x0), (1057, 0x0), (1058, 0x0), (1059, 0x5a000000), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0)]),
    (0x5040, 28, 0x1, &[(7, 0x1), (43, 0x1), (1029, 0x3e0004dc), (1050, 0x65726944), (1051, 0x44337463), (1052, 0x4c414820), (1053, 0x74697720), (1054, 0x20612068), (1055, 0x622d3833), (1056, 0x20657479), (1057, 0x676e6f6c), (1058, 0x6d616e20), (1059, 0x5a002165), (1286, 0xa4000), (1303, 0xb1), (1309, 0x5), (1315, 0x500), (1316, 0x600), (1319, 0x800), (1320, 0x800), (1335, 0x84e63de0), (1336, 0x11cf46aa), (1337, 0x6f81), (1338, 0x6e1520c0), (1345, 0x1), (4096, 0x11110000), (4097, 0x20), (4100, 0x3e000000), (4101, 0x100051d0)]),
    (0x51d0, 0, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0xa00), (3346, 0x20), (3347, 0x40), (3349, 0x20), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 1, 0x1, &[(7, 0x1)]),
    (0x51d0, 2, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0x780), (3346, 0x20), (3347, 0x40), (3349, 0x18), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 3, 0x1, &[(7, 0x1)]),
    (0x51d0, 4, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0x500), (3346, 0x20), (3347, 0x40), (3349, 0x10), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 5, 0x1, &[(7, 0x1)]),
    (0x51d0, 6, 0x1, &[(7, 0x1)]),
    (0x51d0, 7, 0x1, &[(7, 0x1)]),
    (0x51d0, 8, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0x4b0), (3346, 0x20), (3347, 0x40), (3349, 0xf), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 9, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0x4b0), (3346, 0x20), (3347, 0x40), (3349, 0xf), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 10, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3346, 0x20), (3347, 0x40), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 11, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3346, 0x20), (3347, 0x40), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 12, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0x140), (3346, 0x20), (3347, 0x40), (3349, 0x4), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 13, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x1e0), (3331, 0x280), (3332, 0x140), (3346, 0x20), (3347, 0x40), (3349, 0x4), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 14, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x258), (3331, 0x320), (3332, 0xc80), (3346, 0x20), (3347, 0x40), (3349, 0x20), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 15, 0x1, &[(7, 0x1)]),
    (0x51d0, 16, 0x1, &[(7, 0x1)]),
    (0x51d0, 17, 0x1, &[(7, 0x1)]),
    (0x51d0, 18, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x258), (3331, 0x320), (3332, 0x960), (3346, 0x20), (3347, 0x40), (3349, 0x18), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 19, 0x1, &[(7, 0x1)]),
    (0x51d0, 20, 0x1, &[(7, 0x1)]),
    (0x51d0, 21, 0x1, &[(7, 0x1)]),
    (0x51d0, 22, 0x1, &[(7, 0x1), (43, 0x1), (1349, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x258), (3331, 0x320), (3332, 0x640), (3346, 0x20), (3347, 0x40), (3349, 0x10), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 23, 0x1, &[(7, 0x1), (43, 0x1), (2244, 0x3e002400), (3328, 0x7c), (3329, 0x100f), (3330, 0x300), (3331, 0x400), (3332, 0x1000), (3346, 0x20), (3347, 0x40), (3349, 0x20), (4097, 0x2a8b0), (4098, 0x84), (4099, 0x3e002400)]),
    (0x51d0, 24, 0x0, &[(43, 0x1), (4097, 0x2a8b0), (4098, 0x84)]),
    (0x5280, 0, 0x18, &[(7, 0x18), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x2), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 1, 0x19, &[(7, 0x19), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x2), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 2, 0x20, &[(7, 0x20), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 3, 0x20, &[(7, 0x20), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x4), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 4, 0x10, &[(7, 0x10), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 5, 0x27, &[(7, 0x27), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 6, 0x28, &[(7, 0x28), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x8), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 7, 0xff, &[(7, 0xff), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x8), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 8, 0x100, &[(7, 0x100), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x10), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 9, 0x103, &[(7, 0x103), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x10), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 10, 0x104, &[(7, 0x104), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 11, 0x0, &[(32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 12, 0x5, &[(7, 0x5), (32, 0x0), (33, 0xa5000001), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x20), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 13, 0x3, &[(7, 0x3), (32, 0x0), (33, 0xa5000100), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x20), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 14, 0x1, &[(7, 0x1), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x20), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 15, 0x1002, &[(7, 0x1002), (32, 0x0), (33, 0xa5010000), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 16, 0x1002, &[(7, 0x1002), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 17, 0x8086, &[(7, 0x8086), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 18, 0x5333, &[(7, 0x5333), (32, 0x0), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 19, 0x1002, &[(7, 0x1002), (32, 0x0), (33, 0xa5010000), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434)]),
    (0x5280, 20, 0x5, &[(7, 0x5), (32, 0x0), (33, 0xa5000001), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x20), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434)]),
    (0x5280, 21, 0x0, &[(32, 0x80070057), (43, 0x1), (1060, 0x0), (1347, 0x1), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x5280, 22, 0x20, &[(7, 0x20), (32, 0x88760064), (43, 0x1), (1060, 0x65646152), (1061, 0x58206e6f), (1062, 0x30353931), (1063, 0x72655320), (1064, 0x736569), (1187, 0xa5a5a5a5), (1188, 0x10203), (1347, 0x4), (4096, 0x11110000), (4097, 0x6c), (4098, 0xd00434), (4099, 0x1)]),
    (0x4a80, 0, 0x0, &[(3200, 0x77)]),
    (0x4a80, 1, 0x2, &[(7, 0x2), (40, 0x3e002400), (43, 0x2), (3200, 0x3e002400), (3328, 0x280), (3329, 0x1e0), (3330, 0x20), (3331, 0x100000), (3332, 0x400), (3333, 0x300), (3334, 0x20), (3335, 0x80000), (4097, 0x2a78a), (4105, 0x2a8b0), (4106, 0x20), (4107, 0x3e002400)]),
    (0x4a80, 2, 0x0, &[(40, 0x3e002400), (43, 0x2), (3200, 0x3e002400), (4097, 0x2a78a), (4105, 0x2a8b0), (4107, 0x3e002400)]),
    (0x4a80, 3, 0x1, &[(7, 0x1), (40, 0x3e002400), (43, 0x2), (3200, 0x3e002400), (3328, 0x280), (3329, 0x1e0), (3330, 0x10), (3331, 0x2000), (4097, 0x2a78a), (4105, 0x2a8b0), (4106, 0x10), (4107, 0x3e002400)]),
    (0x4a80, 4, 0x2, &[(7, 0x2), (40, 0x3e002400), (43, 0x2), (3200, 0x3e002400), (3328, 0x280), (3329, 0x1e0), (3330, 0x20), (3331, 0x100000), (3332, 0x400), (3333, 0x300), (3334, 0x20), (3335, 0x80000), (4097, 0x2a78a), (4105, 0x2a8b0), (4106, 0x20), (4107, 0x3e002400)]),
    (0x4a80, 5, 0x1, &[(7, 0x1), (40, 0x3e002400), (43, 0x2), (3200, 0x3e002400), (3328, 0x280), (3329, 0x1e0), (3330, 0x10), (3331, 0x2000), (4097, 0x2a78a), (4105, 0x2a8b0), (4106, 0x10), (4107, 0x3e002400)]),
    (0x4a80, 6, 0x0, &[(40, 0x3e002400), (43, 0x2), (3200, 0x3e002400), (4097, 0x2a78a), (4105, 0x2a8b0), (4107, 0x3e002400)]),
    (0x4a80, 7, 0x2, &[(7, 0x2), (40, 0x3e002400), (43, 0x2), (3200, 0x3e002400), (3328, 0x280), (3329, 0x1e0), (3330, 0x20), (3331, 0x100000), (3332, 0x400), (3333, 0x300), (3334, 0x20), (3335, 0x80000), (4097, 0x2a78a), (4105, 0x2a8b0), (4106, 0x20), (4107, 0x3e002400)]),
    (0x4a80, 8, 0x0, &[(43, 0x2), (4097, 0x2a78a), (4105, 0x2a8b0), (4106, 0x20)]),
    (0x4a80, 9, 0x1, &[(7, 0x1), (40, 0x3e002400), (43, 0x2), (3200, 0x3e002400), (3328, 0x280), (3329, 0x1e0), (3330, 0x10), (3331, 0x2000), (4097, 0x2a78a), (4098, 0x3e0023e0), (4105, 0x2a8b0), (4106, 0x10), (4107, 0x3e002400)]),
    (0x4a80, 10, 0x0, &[(40, 0x3e002400), (43, 0x2), (3200, 0x3e002400), (4097, 0x2a78a), (4105, 0x2a8b0), (4107, 0x3e002400)]),
    (0x5410, 0, 0x3e000090, &[(7, 0x3e000090), (41, 0x0)]),
    (0x5410, 1, 0x3e000668, &[(7, 0x3e000668), (41, 0x1)]),
    (0x5410, 2, 0x3e000c90, &[(7, 0x3e000c90), (41, 0x2)]),
    (0x5410, 3, 0x0, &[]),
    (0x5410, 4, 0x0, &[]),
    (0x5410, 5, 0x0, &[]),
    (0x5410, 6, 0x0, &[]),
    (0x5410, 7, 0x3e000c90, &[(7, 0x3e000c90), (41, 0x2)]),
    (0x5460, 0, 0x1a9300, &[(7, 0x1a9300), (9, 0x100), (28, 0xe5e4), (29, 0x0), (30, 0x0), (41, 0x0)]),
    (0x5460, 1, 0x42400, &[(7, 0x42400), (9, 0x4000), (28, 0xe5e4), (29, 0x0), (30, 0x0), (41, 0x1)]),
    (0x5460, 2, 0x26a00, &[(7, 0x26a00), (9, 0x100), (28, 0xe5e4), (29, 0x0), (30, 0x0), (41, 0x2)]),
    (0x5460, 3, 0x0, &[]),
    (0x5460, 4, 0x0, &[]),
    (0x5460, 5, 0x0, &[]),
    (0x5460, 6, 0x0, &[]),
    (0x5460, 7, 0x0, &[]),
    (0x5460, 8, 0x42400, &[(7, 0x42400), (9, 0x4000), (28, 0xe5e4), (29, 0x0), (30, 0x0)]),
    (0x5460, 9, 0x0, &[]),
    (0x5460, 10, 0x0, &[(41, 0x2)]),
    (0x5460, 11, 0x1a9300, &[(7, 0x1a9300), (9, 0x3900), (28, 0xe5e4), (29, 0x0), (30, 0x0), (41, 0x0)]),
    (0x55e0, 0, 0x400, &[(7, 0x400), (41, 0x0), (3200, 0x11)]),
    (0x55e0, 1, 0x100, &[(7, 0x100), (41, 0x1), (3200, 0x22)]),
    (0x55e0, 2, 0x4000, &[(7, 0x4000), (41, 0x2), (3200, 0x33)]),
    (0x55e0, 3, 0x400, &[(7, 0x400), (41, 0x0)]),
    (0x55e0, 4, 0x0, &[]),
    (0x55e0, 5, 0x0, &[]),
    (0x55e0, 6, 0x0, &[]),
    (0x55e0, 7, 0x100, &[(7, 0x100), (41, 0x0), (3200, 0x11)]),
    (0x55e0, 8, 0x100, &[(7, 0x100), (41, 0x0), (3200, 0x11)]),
    (0x55e0, 9, 0x800, &[(7, 0x800), (41, 0x1), (3200, 0x22)]),
    (0x5640, 0, 0x0, &[]),
    (0x5640, 1, 0x66660000, &[(7, 0x66660000), (43, 0x1), (4096, 0x66660000), (4097, 0x8)]),
    (0x8fa0, 0, 0x1, &[(7, 0x1), (721, 0x1), (724, 0x20), (725, 0x40), (726, 0x0), (727, 0x10), (728, 0xf800), (729, 0x7e0), (730, 0x1f), (731, 0x0), (738, 0x1), (741, 0x20), (742, 0x40), (743, 0x0), (744, 0x10), (745, 0xf800), (746, 0x7e0), (747, 0x1f), (748, 0x0)]),
    (0x8fa0, 1, 0x1, &[(7, 0x1), (670, 0x1), (673, 0x20), (674, 0x40), (675, 0x0), (676, 0x10), (677, 0xf800), (678, 0x3e0), (679, 0x1f), (680, 0x0)]),
    (0x8fa0, 2, 0x1, &[(7, 0x1), (704, 0x1), (707, 0x20), (708, 0x40), (709, 0x0), (710, 0x10), (711, 0xf800), (712, 0x7e0), (713, 0x1f), (714, 0x8000)]),
    (0x8fa0, 3, 0x1, &[(7, 0x1)]),
    (0x9130, 0, 0x0, &[(3184, 0x20), (3185, 0x400), (3189, 0xffff)]),
    (0x9130, 1, 0x1, &[(7, 0x1)]),
    (0x9130, 2, 0x0, &[(3184, 0x20), (3185, 0x400), (3186, 0x0), (3188, 0x8), (3189, 0xffffff), (3190, 0x0), (3191, 0x0)]),
    (0x9130, 3, 0x0, &[]),
    (0x66c0, 0, 0x0, &[]),
    (0x66c0, 1, 0x0, &[]),
    (0x66c0, 2, 0x1, &[(7, 0x1)]),
    (0x66c0, 3, 0x0, &[]),
    (0x66c0, 4, 0x0, &[]),
    (0x66c0, 5, 0x1, &[(7, 0x1)]),
    (0x66c0, 6, 0x0, &[]),
    (0x66c0, 7, 0x0, &[]),
    (0x66c0, 8, 0x1, &[(7, 0x1)]),
    (0x66c0, 9, 0x0, &[]),
    (0x66c0, 10, 0x0, &[]),
    (0x66c0, 11, 0x1, &[(7, 0x1)]),
    (0x66c0, 12, 0x1, &[(7, 0x1)]),
    (0x66c0, 13, 0x0, &[]),
    (0x66c0, 14, 0x0, &[]),
    (0x66c0, 15, 0x0, &[]),
    (0x66c0, 16, 0x0, &[]),
    (0x66c0, 17, 0x0, &[]),
    (0x66c0, 18, 0x0, &[]),
    (0x66c0, 19, 0x0, &[]),
    (0x66c0, 20, 0x0, &[]),
    (0x66c0, 21, 0x0, &[]),
    (0x66c0, 22, 0x0, &[]),
    (0x66c0, 23, 0x0, &[]),
    (0x66c0, 24, 0x0, &[]),
    (0x66c0, 25, 0x0, &[]),
    (0x66c0, 26, 0x0, &[]),
    (0x66c0, 27, 0x0, &[]),
    (0x66c0, 28, 0x0, &[]),
    (0x66c0, 29, 0x0, &[]),
    (0x66c0, 30, 0x0, &[]),
    (0x66c0, 31, 0x0, &[]),
    (0x66c0, 32, 0x0, &[]),
    (0x66c0, 33, 0x0, &[]),
    (0x66c0, 34, 0x0, &[]),
    (0x66c0, 35, 0x0, &[]),
    (0x6880, 0, 0x0, &[(3582, 0x1), (3583, 0x0), (3584, 0x0), (3585, 0x0), (3586, 0x0), (3587, 0x0)]),
    (0x6880, 1, 0x20, &[(7, 0x20), (3582, 0x1), (3583, 0x1), (3584, 0x1), (3585, 0x1), (3586, 0x1), (3587, 0x1)]),
    (0x6880, 2, 0x0, &[(3582, 0x1), (3583, 0x0), (3584, 0x0), (3585, 0x0), (3586, 0x0), (3587, 0x0)]),
    (0x6880, 3, 0x0, &[(3582, 0x1), (3583, 0x1), (3584, 0x0), (3585, 0x0), (3586, 0x0), (3587, 0x0)]),
    (0x6880, 4, 0x0, &[(3582, 0x1), (3583, 0x0), (3584, 0x1), (3585, 0x0), (3586, 0x0), (3587, 0x0)]),
    (0x6880, 5, 0x20, &[(7, 0x20), (3582, 0x1), (3583, 0x0), (3584, 0x0), (3585, 0x0), (3586, 0x1), (3587, 0x0)]),
    (0x6880, 6, 0x20, &[(7, 0x20), (3582, 0x1), (3583, 0x1), (3584, 0x1), (3585, 0x0), (3586, 0x1), (3587, 0x0)]),
    (0x6880, 7, 0x0, &[(3582, 0x1), (3583, 0x0), (3584, 0x0), (3585, 0x1), (3586, 0x0), (3587, 0x0)]),
    (0x6880, 8, 0x0, &[(3582, 0x1), (3583, 0x0), (3584, 0x0), (3585, 0x0), (3586, 0x0), (3587, 0x0)]),
    (0x6880, 9, 0x0, &[(3582, 0x1), (3583, 0x0), (3584, 0x0), (3585, 0x0), (3586, 0x0), (3587, 0x1)]),
    (0x6880, 10, 0x0, &[(3582, 0x1), (3583, 0x0), (3584, 0x0), (3585, 0x0), (3586, 0x0), (3587, 0x0)]),
    (0x6880, 11, 0x20, &[(7, 0x20), (3582, 0x1), (3583, 0x1), (3584, 0x1), (3585, 0x1), (3586, 0x1), (3587, 0x1)]),
    (0x6880, 12, 0x0, &[(3582, 0x1), (3583, 0x0), (3584, 0x0), (3585, 0x0), (3586, 0x0), (3587, 0x0)]),
    (0x6880, 13, 0x20, &[(7, 0x20), (3582, 0x1), (3583, 0x1), (3584, 0x0), (3585, 0x1), (3586, 0x1), (3587, 0x1)]),
    (0x6880, 14, 0x0, &[(3582, 0x1), (3583, 0x0), (3584, 0x0), (3585, 0x0), (3586, 0x0), (3587, 0x0)]),
    (0x6880, 15, 0x20, &[(7, 0x20), (3582, 0x1), (3583, 0x1), (3584, 0x1), (3585, 0x1), (3586, 0x1), (3587, 0x1)]),
];
