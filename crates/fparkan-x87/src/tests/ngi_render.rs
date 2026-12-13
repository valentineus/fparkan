//! Ngi32.dll renderer vtable 0x315e0 methods without object creation and the
//! driver caps helper 0x54b0, harness ABI `ngirender` (tools/oracle/ngi_render.inl).
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The fake COM adapter below mirrors the harness: every call is one log row
//! `[object handle, vtable offset or IAT RVA, a0..a5, data read through pointers]`
//! with pointers as tags, scripted replies per call, and `writes`/`fill` for
//! the Get* methods.
//!
//! Branches that crash in the original and have no live vector (the port
//! panics with the RVA; `ngi32::render` unit tests cover the panics):
//! - a null driver record (0x7ca0 after the rect checks, 0x7fb0 with caps
//!   through 0x54b0, 0x8ad0);
//! - RestoreAllSurfaces on a null IDirectDraw7 after IsLost failed (0x7ca0,
//!   0x6d00, 0x6e80, 0x6f70, 0x6fc0);
//! - table indexes of 0x7020 and 0x8940 and the world pointer of 0x8090
//!   outside the renderer object.
//!
//! Not representable in the port and therefore not vectored: aliasing out
//! pointers of 0x7d40 and 0x7fb0; out pointers of 0x7fb0 or the descriptor of
//! 0x73f0 inside the renderer fields they read (the original writes before it
//! reads); a matrix of 0x8090 inside the renderer overlapping +0x890 or the
//! world storage; a misaligned in-object world pointer at +0x7f0; and a record
//! GUID pointer (+0x14) that does not point at the record's own GUID in 0x54b0.
//! Game callers pass their own locals and buffers, never such pointers.

use crate::{
    ngi32::construct::FormatTable,
    ngi32::driver::{Heap, RECORD_BYTES},
    ngi32::render::{
        begin_scene_6f70, blend_supported_7020, clear_7ca0, driver_caps_54b0, end_scene_6fc0,
        flip_done_6e50, flip_to_gdi_7d60, get_camera_73f0, get_clip_plane_8a70, get_info_7fb0,
        get_interface_7db0, get_interfaces_7d40, get_light_8b80, get_light_enable_8ae0,
        get_material_8bd0, light_enable_8b20, max_lights_8ad0, present_6d00, present_rect_6e80,
        set_clip_plane_8aa0, set_light_8b50, set_material_8bb0, set_world_8090,
        technique_available_8940, Com, Globals, Renderer,
    },
    oracle::compare_abi,
    X87Stack,
};

const METHODS: [u32; 24] = [
    0x7db0, 0x7020, 0x73f0, 0x7ca0, 0x6d00, 0x6f70, 0x6fc0, 0x7d40, 0x7d60, 0x8aa0, 0x6e50, 0x6e80,
    0x7fb0, 0x54b0, 0x8090, 0x8940, 0x8a70, 0x8ad0, 0x8ae0, 0x8b20, 0x8b50, 0x8b80, 0x8bb0, 0x8bd0,
];

// .data 0x3a464, the HRESULT slot; the harness reaches the other globals from it.
const MEMORY: u32 = 0x3a464;

// Packet word indexes (1432 little-endian words).
const WORDS: usize = 1432;
const RVA: usize = 0;
const EDX: usize = 1;
const ARGS: usize = 2;
const EAX: usize = 6;
const CONTROL: usize = 7;
const STATUS: usize = 8;
const TAGS: usize = 9;
const HRESULT: usize = 10;
const DRIVER_PTR: usize = 11;
const DRAW: usize = 12;
const DEVICE: usize = 13;
const WINDOW: usize = 14;
const CALLS: usize = 15;
const FORMATS: usize = 16;
const WRITES: usize = 25;
const CLIENT: usize = 26;
const ORIGIN: usize = 30;
const REPLIES: usize = 32;
const ST: usize = 44;
const FILL: usize = 64;
const BUFFER: usize = 90;
const R: usize = 128;
const D: usize = 691;
const GUID: usize = 1019;
const LOG: usize = 1024;
const ROW: usize = 34;
const CALL_LIMIT: usize = 12;
const RENDERER_WORDS: usize = 0x8cc / 4;
const RECORD_WORDS: usize = RECORD_BYTES as usize / 4;

// Tags and handles.
const THIS: u32 = 0x00a0_0000;
const DRIVER: u32 = 0x00b0_0000;
const GUID_TAG: u32 = 0x00b0_0520;
const PACKET: u32 = 0x00c0_0000;
const VTABLE: u32 = 0x1003_15e0;
const DRAW_HANDLE: u32 = 0x1111_0000;
const DEVICE_HANDLE: u32 = 0x2222_0000;
const WINDOW_HANDLE: u32 = 0x3333_0000;
const PRIMARY: u32 = 0x4444_0000;
const BACK: u32 = 0x5555_0000;
// The callee's stack: ESP at the CALL minus the local's address.
const RECT_L1: u32 = 0x00d0_0014;
const RECT_L3: u32 = 0x00d0_000c;
const MATRIX_LOCAL: u32 = 0x00d0_0044;
const BOOL_LOCAL: u32 = 0x00d0_0008;

// Import table RVAs logged for the Win32 calls.
const SLEEP: u32 = 0x31064;
const CLIENT_RECT: u32 = 0x31144;
const CLIENT_TO_SCREEN: u32 = 0x3113c;

// Renderer words.
const R_PRIMARY: usize = 0x0c / 4;
const R_BACK: usize = 0x10 / 4;
const R_VIEW: usize = 0x18 / 4;
const R_WIDTH: usize = 0x28 / 4;
const R_HEIGHT: usize = 0x2c / 4;
const R_BPP: usize = 0x60 / 4;
const R_CREATE: usize = 0x64 / 4;
const R_WINDOWED: usize = 0x114 / 4;
const R_SCENE: usize = 0x118 / 4;
const R_WORLD_PTR: usize = 0x7f0 / 4;
const R_WORLD: usize = 0x800 / 4;
const R_INNER: usize = 0x840 / 4;
const R_WORLD_SET: usize = 0x890 / 4;

// Driver record words.
const D_CAPS2: usize = 0x29c / 4;
const D_DEVCAPS: usize = 0x418 / 4;
const D_RASTER: usize = 0x45c / 4;
const D_SHADE: usize = 0x470 / 4;
const D_TEXTURE: usize = 0x474 / 4;
const D_GUARD: usize = 0x4b0 / 4;
const D_TEXTURES: usize = 0x4d0 / 4;
const D_LIGHTS: usize = 0x4d4 / 4;

const LOST: u32 = 0x8876_01c2;
const STILL: u32 = 0x8876_021c;
const FAIL: u32 = 0x8000_4005;
const BAD_ARG: u32 = 0x8007_0057;
const TNL_HAL: [u32; 4] = [0xf504_9e78, 0x11d2_4861, 0xa000_07a4, 0xa829_06c9];
const HAL: [u32; 4] = [0x84e6_3de0, 0x11cf_46aa, 0x0000_6f81, 0x6e15_20c0];

fn tag(word: usize) -> u32 {
    PACKET | (word as u32 * 4)
}

// Packet word a pointer tag addresses.
fn word_of(tag: u32) -> usize {
    let offset = |base: u32| (tag - base) as usize / 4;
    match tag {
        0x00a0_0000..=0x00a0_08cb => R + offset(THIS),
        0x00b0_0000..=0x00b0_052f => D + offset(DRIVER),
        0x00c0_0000..=0x00c0_1660 => offset(PACKET),
        _ => panic!("pointer tag {tag:#x} outside the packet"),
    }
}

fn words<const N: usize>(w: &[u32], tag: u32) -> Option<[u32; N]> {
    (tag != 0).then(|| w[word_of(tag)..][..N].try_into().unwrap())
}

fn rect(words: Option<[u32; 4]>) -> Option<[i32; 4]> {
    words.map(|r| r.map(|v| v as i32))
}

/// The harness's fake objects and imports.
struct Fake {
    rows: Vec<[u32; ROW]>,
    replies: [u32; CALL_LIMIT],
    writes: u32,
    fill: [u32; 26],
    client: [u32; 4],
    origin: [u32; 2],
    // Tags of the pointers the original passes: rects in argument order,
    // ClientToScreen points in call order, the structure of the device call.
    rects: [u32; 2],
    points: [u32; 2],
    data: u32,
}

impl Fake {
    fn new(w: &[u32]) -> Self {
        Fake {
            rows: Vec::new(),
            replies: w[REPLIES..][..CALL_LIMIT].try_into().unwrap(),
            writes: w[WRITES],
            fill: w[FILL..][..26].try_into().unwrap(),
            client: w[CLIENT..][..4].try_into().unwrap(),
            origin: w[ORIGIN..][..2].try_into().unwrap(),
            rects: [0; 2],
            points: [0; 2],
            data: 0,
        }
    }

    // One log row; returns the scripted reply and whether a Get* call writes.
    fn record(&mut self, head: &[u32], data: &[(usize, &[u32])]) -> (u32, bool) {
        let i = self.rows.len();
        assert!(i < CALL_LIMIT, "more than {CALL_LIMIT} calls");
        let mut row = [0; ROW];
        row[..head.len()].copy_from_slice(head);
        for &(at, words) in data {
            row[8 + at..][..words.len()].copy_from_slice(words);
        }
        self.rows.push(row);
        (self.replies[i], self.writes >> i & 1 != 0)
    }

    fn pointer<T>(&self, tag: u32, value: &Option<T>) -> u32 {
        if value.is_some() {
            tag
        } else {
            0
        }
    }

    fn get<const N: usize>(&mut self, head: &[u32], out: Option<&mut [u32; N]>) -> u32 {
        let (reply, writes) = self.record(head, &[]);
        if let (true, Some(out)) = (writes, out) {
            out.copy_from_slice(&self.fill[..N]);
        }
        reply
    }
}

fn rect_words(r: &Option<[i32; 4]>) -> Vec<u32> {
    r.map(|r| r.map(|v| v as u32).to_vec()).unwrap_or_default()
}

impl Com for Fake {
    fn draw_flip_to_gdi(&mut self, draw: u32) -> u32 {
        self.record(&[draw, 0x28], &[]).0
    }
    fn draw_restore_all(&mut self, draw: u32) -> u32 {
        self.record(&[draw, 0x64], &[]).0
    }
    fn surface_blt(
        &mut self,
        surface: u32,
        dst: Option<[i32; 4]>,
        src: u32,
        src_rect: Option<[i32; 4]>,
        flags: u32,
        fx: u32,
    ) -> u32 {
        let head = [
            surface,
            0x14,
            self.pointer(self.rects[0], &dst),
            src,
            self.pointer(self.rects[1], &src_rect),
            flags,
            fx,
        ];
        let (a, b) = (rect_words(&dst), rect_words(&src_rect));
        self.record(&head, &[(0, a.as_slice()), (4, b.as_slice())])
            .0
    }
    fn surface_blt_fast(
        &mut self,
        surface: u32,
        x: u32,
        y: u32,
        src: u32,
        src_rect: Option<[i32; 4]>,
        flags: u32,
    ) -> u32 {
        let pointer = self.pointer(self.rects[0], &src_rect);
        let data = rect_words(&src_rect);
        let head = [surface, 0x1c, x, y, src, pointer, flags];
        self.record(&head, &[(0, data.as_slice())]).0
    }
    fn surface_flip(&mut self, surface: u32, target: u32, flags: u32) -> u32 {
        self.record(&[surface, 0x2c, target, flags], &[]).0
    }
    fn surface_flip_status(&mut self, surface: u32, flags: u32) -> u32 {
        self.record(&[surface, 0x48, flags], &[]).0
    }
    fn surface_is_lost(&mut self, surface: u32) -> u32 {
        self.record(&[surface, 0x60], &[]).0
    }
    fn device_begin_scene(&mut self, device: u32) -> u32 {
        self.record(&[device, 0x14], &[]).0
    }
    fn device_end_scene(&mut self, device: u32) -> u32 {
        self.record(&[device, 0x18], &[]).0
    }
    fn device_clear(
        &mut self,
        device: u32,
        count: u32,
        rect: Option<[i32; 4]>,
        flags: u32,
        color: u32,
        z: u32,
        stencil: u32,
    ) -> u32 {
        let pointer = self.pointer(self.rects[0], &rect);
        let data = rect_words(&rect);
        let head = [device, 0x28, count, pointer, flags, color, z, stencil];
        self.record(&head, &[(0, data.as_slice())]).0
    }
    fn device_set_transform(&mut self, device: u32, kind: u32, m: &[u32; 16]) -> u32 {
        self.record(&[device, 0x2c, kind, self.data], &[(0, m.as_slice())])
            .0
    }
    fn device_set_material(&mut self, device: u32, material: Option<&[u32; 17]>) -> u32 {
        let pointer = self.pointer(self.data, &material);
        let data = material.map(|m| m.to_vec()).unwrap_or_default();
        self.record(&[device, 0x40, pointer], &[(0, data.as_slice())])
            .0
    }
    fn device_get_material(&mut self, device: u32, material: Option<&mut [u32; 17]>) -> u32 {
        let pointer = self.pointer(self.data, &material);
        self.get(&[device, 0x44, pointer], material)
    }
    fn device_set_light(&mut self, device: u32, index: u32, light: Option<&[u32; 26]>) -> u32 {
        let pointer = self.pointer(self.data, &light);
        let data = light.map(|l| l.to_vec()).unwrap_or_default();
        self.record(&[device, 0x48, index, pointer], &[(0, data.as_slice())])
            .0
    }
    fn device_get_light(&mut self, device: u32, index: u32, light: Option<&mut [u32; 26]>) -> u32 {
        let pointer = self.pointer(self.data, &light);
        self.get(&[device, 0x4c, index, pointer], light)
    }
    fn device_light_enable(&mut self, device: u32, index: u32, enable: u32) -> u32 {
        self.record(&[device, 0xb0, index, enable], &[]).0
    }
    fn device_get_light_enable(&mut self, device: u32, index: u32, enable: &mut u32) -> u32 {
        let mut out = [*enable];
        let reply = self.get(&[device, 0xb4, index, self.data], Some(&mut out));
        *enable = out[0];
        reply
    }
    fn device_set_clip_plane(&mut self, device: u32, index: u32, plane: Option<&[u32; 4]>) -> u32 {
        let pointer = self.pointer(self.data, &plane);
        let data = plane.map(|p| p.to_vec()).unwrap_or_default();
        self.record(&[device, 0xb8, index, pointer], &[(0, data.as_slice())])
            .0
    }
    fn device_get_clip_plane(
        &mut self,
        device: u32,
        index: u32,
        plane: Option<&mut [u32; 4]>,
    ) -> u32 {
        let pointer = self.pointer(self.data, &plane);
        self.get(&[device, 0xbc, index, pointer], plane)
    }
    fn sleep(&mut self, ms: u32) {
        self.record(&[0, SLEEP, ms], &[]);
    }
    fn get_client_rect(&mut self, window: u32, rect: &mut [i32; 4]) -> u32 {
        let (reply, _) = self.record(&[0, CLIENT_RECT, window, self.rects[0]], &[]);
        *rect = self.client.map(|v| v as i32);
        reply
    }
    fn client_to_screen(&mut self, window: u32, point: &mut [i32; 2]) -> u32 {
        let calls = self
            .rows
            .iter()
            .filter(|row| row[1] == CLIENT_TO_SCREEN)
            .count();
        let pointer = self.points[calls];
        let input = point.map(|v| v as u32);
        let head = [0, CLIENT_TO_SCREEN, window, pointer];
        let (reply, _) = self.record(&head, &[(0, input.as_slice())]);
        point[0] = point[0].wrapping_add(self.origin[0] as i32);
        point[1] = point[1].wrapping_add(self.origin[1] as i32);
        reply
    }
}

fn read_words(bytes: &[u8]) -> Vec<u32> {
    let (words, _) = bytes.as_chunks::<4>();
    words.iter().map(|&w| u32::from_le_bytes(w)).collect()
}

fn write_words(bytes: &mut [u8], words: &[u32]) {
    let (slots, _) = bytes.as_chunks_mut::<4>();
    for (slot, word) in slots.iter_mut().zip(words) {
        *slot = word.to_le_bytes();
    }
}

fn x87_of(w: &[u32]) -> X87Stack {
    let mut area = [0; 80];
    write_words(&mut area, &w[ST..ST + 20]);
    X87Stack {
        status: w[STATUS] as u16,
        tags: w[TAGS] as u16,
        st: std::array::from_fn(|i| area[i * 10..][..10].try_into().unwrap()),
    }
}

fn run(packet: &mut [u8]) -> u32 {
    let mut w = read_words(packet);
    let (rva, edx) = (w[RVA], w[EDX]);
    let args: [u32; 4] = w[ARGS..][..4].try_into().unwrap();
    let mut renderer: Renderer = w[R..][..RENDERER_WORDS].try_into().unwrap();
    let mut globals = Globals {
        hresult: w[HRESULT],
        driver_ptr: w[DRIVER_PTR],
        draw: w[DRAW],
        device: w[DEVICE],
        window: w[WINDOW],
    };
    // The packet's driver record as the 0x51c-byte heap block at its tag and
    // the 16-byte device GUID its word 5 points at.
    let mut heap = Heap::default();
    heap.blocks.insert(DRIVER, w[D..][..RECORD_WORDS].to_vec());
    heap.blocks.insert(GUID_TAG, w[GUID..][..4].to_vec());
    // Packet words 16..24 are word 6 (+0x18) of the nine texture-format entries.
    let mut formats: FormatTable = [[0; 17]; 9];
    for (entry, &flag) in formats.iter_mut().zip(&w[FORMATS..][..9]) {
        entry[6] = flag;
    }
    let mut control = w[CONTROL] as u16;
    let mut x87 = x87_of(&w);
    let mut com = Fake::new(&w);
    // Words written through out pointers, stored after the renderer image.
    let mut outs: Vec<(usize, u32)> = Vec::new();
    let mut put = |tag: u32, values: &[u32]| {
        if tag != 0 {
            let at = word_of(tag);
            outs.extend(values.iter().enumerate().map(|(i, &v)| (at + i, v)));
        }
    };
    let eax = match rva {
        0x7db0 => {
            let mut out = w[word_of(args[0])];
            let eax = get_interface_7db0(THIS, edx, &mut out);
            put(args[0], &[out]);
            eax
        }
        0x7020 => blend_supported_7020(&renderer, edx),
        0x73f0 => {
            let mut desc = words::<25>(&w, edx).unwrap();
            let eax = get_camera_73f0(&renderer, renderer[0], &mut desc);
            put(edx, &desc);
            eax
        }
        0x7ca0 => {
            com.rects[0] = edx;
            let r = rect(words(&w, edx));
            clear_7ca0(&renderer, &mut globals, &heap, &mut com, r.as_ref())
        }
        0x6d00 => {
            com.rects = [RECT_L1, THIS + 0x18];
            com.points = [RECT_L1, RECT_L3];
            present_6d00(&mut renderer, &mut globals, &mut com, &mut control)
        }
        0x6f70 => begin_scene_6f70(&mut renderer, &mut globals, &mut com),
        0x6fc0 => end_scene_6fc0(&mut renderer, &mut globals, &mut com),
        0x7d40 => {
            let (mut a, mut b) = (w[word_of(args[0])], w[word_of(args[1])]);
            let eax = get_interfaces_7d40(&globals, &mut a, &mut b);
            put(args[0], &[a]);
            put(args[1], &[b]);
            eax
        }
        0x7d60 => flip_to_gdi_7d60(&globals, &mut com),
        0x8aa0 => {
            com.data = args[0];
            let plane = words::<4>(&w, args[0]);
            set_clip_plane_8aa0(&mut globals, &mut com, edx, plane.as_ref())
        }
        0x6e50 => flip_done_6e50(&renderer, &mut globals, &mut com),
        0x6e80 => {
            com.rects = [RECT_L1, RECT_L1];
            let r = rect(words(&w, edx));
            present_rect_6e80(&mut renderer, &mut globals, &mut com, r.as_ref(), args[0])
        }
        0x7fb0 => {
            let mut cells = args.map(|tag| words::<1>(&w, tag).map(|[v]| v));
            let [width, height, bpp, caps] = &mut cells;
            let eax = get_info_7fb0(
                &renderer,
                THIS,
                &globals,
                &heap,
                &formats,
                &mut x87,
                width.as_mut(),
                height.as_mut(),
                bpp.as_mut(),
                caps.as_mut(),
            );
            for (tag, cell) in args.iter().zip(cells) {
                if let Some(v) = cell {
                    put(*tag, &[v]);
                }
            }
            eax
        }
        // ECX is the record itself, whatever .data 0x3a478 holds.
        0x54b0 => driver_caps_54b0(&heap, DRIVER, &mut x87),
        0x8090 => {
            com.data = MATRIX_LOCAL;
            let matrix = words::<16>(&w, args[0]);
            set_world_8090(
                &mut renderer,
                THIS,
                &mut globals,
                &mut com,
                &mut x87,
                matrix,
            )
        }
        0x8940 => technique_available_8940(&renderer, edx),
        0x8a70 => {
            com.data = args[0];
            let mut plane = words::<4>(&w, args[0]);
            let eax = get_clip_plane_8a70(&mut globals, &mut com, edx, plane.as_mut());
            put(args[0], &plane.unwrap_or_default());
            eax
        }
        0x8ad0 => max_lights_8ad0(&globals, &heap),
        0x8ae0 => {
            com.data = BOOL_LOCAL;
            get_light_enable_8ae0(&mut globals, &mut com, edx)
        }
        0x8b20 => light_enable_8b20(&mut globals, &mut com, edx, args[0]),
        0x8b50 => {
            com.data = args[1];
            let light = words::<26>(&w, args[1]);
            set_light_8b50(&mut globals, &mut com, args[0], light.as_ref())
        }
        0x8b80 => {
            com.data = args[1];
            let mut light = words::<26>(&w, args[1]);
            let eax = get_light_8b80(&mut globals, &mut com, args[0], light.as_mut());
            put(args[1], &light.map(|l| l.to_vec()).unwrap_or_default());
            eax
        }
        0x8bb0 => {
            com.data = edx;
            let material = words::<17>(&w, edx);
            set_material_8bb0(&mut globals, &mut com, material.as_ref())
        }
        0x8bd0 => {
            com.data = edx;
            let mut material = words::<17>(&w, edx);
            let eax = get_material_8bd0(&mut globals, &mut com, material.as_mut());
            put(edx, &material.map(|m| m.to_vec()).unwrap_or_default());
            eax
        }
        _ => panic!("no renderer method at RVA {rva:#x}"),
    };
    w[R..][..RENDERER_WORDS].copy_from_slice(&renderer);
    for (at, value) in outs {
        w[at] = value;
    }
    w[EAX] = eax;
    w[CONTROL] = control.into();
    w[STATUS] = x87.status.into();
    w[TAGS] = x87.tags.into();
    let mut area = [0; 80];
    let (slots, _) = area.as_chunks_mut::<10>();
    for (slot, real) in slots.iter_mut().zip(&x87.st) {
        *slot = *real;
    }
    w[ST..ST + 20].copy_from_slice(&read_words(&area));
    w[HRESULT] = globals.hresult;
    w[DRIVER_PTR] = globals.driver_ptr;
    w[DRAW] = globals.draw;
    w[DEVICE] = globals.device;
    w[WINDOW] = globals.window;
    for (slot, entry) in w[FORMATS..][..9].iter_mut().zip(&formats) {
        *slot = entry[6];
    }
    w[CALLS] = com.rows.len() as u32;
    for (i, row) in com.rows.iter().enumerate() {
        w[LOG + i * ROW..][..ROW].copy_from_slice(row);
    }
    write_words(packet, &w);
    eax
}

/// One input packet.
#[derive(Clone)]
struct V(Vec<u32>);

impl V {
    fn new(rva: u32) -> Self {
        let mut w = vec![0; WORDS];
        w[RVA] = rva;
        w[CONTROL] = 0x007f;
        w[TAGS] = 0xffff;
        w[HRESULT] = 0x1234_5678;
        w[DRIVER_PTR] = DRIVER;
        w[DRAW] = DRAW_HANDLE;
        w[DEVICE] = DEVICE_HANDLE;
        w[WINDOW] = WINDOW_HANDLE;
        w[R] = VTABLE;
        w[R + R_BACK] = BACK;
        w[R + R_VIEW..][..4].copy_from_slice(&[8, 16, 648, 496]);
        w[R + R_WIDTH] = 640;
        w[R + R_HEIGHT] = 480;
        w[R + R_WORLD_PTR] = THIS + 0x800;
        w[D + 5] = GUID_TAG;
        V(w)
    }
    fn set(mut self, at: usize, values: &[u32]) -> Self {
        self.0[at..][..values.len()].copy_from_slice(values);
        self
    }
    fn r(self, at: usize, value: u32) -> Self {
        self.set(R + at, &[value])
    }
    fn d(self, at: usize, value: u32) -> Self {
        self.set(D + at, &[value])
    }
    fn edx(self, value: u32) -> Self {
        self.set(EDX, &[value])
    }
    fn args(self, values: &[u32]) -> Self {
        self.set(ARGS, values)
    }
    fn replies(self, values: &[u32]) -> Self {
        self.set(REPLIES, values)
    }
    fn control(self, value: u32) -> Self {
        self.set(CONTROL, &[value])
    }
    fn rect(self, at: usize, r: [i32; 4]) -> Self {
        self.set(at, &r.map(|v| v as u32))
    }
    fn primary(self) -> Self {
        self.r(R_PRIMARY, PRIMARY)
    }
    // Bytes +0x118..+0x11b: off-center flag, in scene, scene ended, spare.
    fn scene(self, bytes: [u8; 4]) -> Self {
        self.r(R_SCENE, u32::from_le_bytes(bytes))
    }
    // Two occupied registers (1.0 and 0.0) at TOP 5 with sticky PE and C1.
    fn occupied(self) -> Self {
        let mut area = [0_u8; 80];
        area[..10].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f]);
        self.set(STATUS, &[0x2a20, 0xd3ff])
            .set(ST, &read_words(&area))
    }
}

// Ordinary, signed zeros, denormals, infinities and NaNs as f32 bits.
const FLOATS: [u32; 16] = [
    0x3f80_0000,
    0xc500_0000,
    0x8000_0000,
    0x0000_0000,
    0x0000_0001,
    0x807f_ffff,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0xffc1_2345,
    0x7f80_0001,
    0xff81_2345,
    0x4500_0000,
    0x7f7f_ffff,
    0x0080_0000,
    0x3eaa_aaab,
];

#[allow(clippy::too_many_lines)]
fn inputs(rva: u32) -> Vec<V> {
    let new = || V::new(rva);
    let buf = tag(BUFFER);
    let canary = |v: V, n: usize| v.set(BUFFER, &vec![0xcccc_cccc; n]);
    let mut v = Vec::new();
    match rva {
        0x7db0 => {
            for id in [0x101, 0, 0x100, 0x102, 0x24, 0x10d, 1, 0xffff_ffff] {
                v.push(canary(new(), 1).edx(id).args(&[buf]));
            }
            // An out pointer inside the renderer image.
            v.push(new().edx(0x101).args(&[THIS + 0x100]).r(0x40, 0xcccc_cccc));
        }
        0x7020 | 0x8940 => {
            let markers: Vec<u32> = (0..RENDERER_WORDS as u32)
                .map(|i| 0x5a00_0000 | i)
                .collect();
            let base = new()
                .set(R + 1, &markers[1..])
                .r(R_PRIMARY, PRIMARY)
                .r(R_WORLD_PTR, THIS + 0x800)
                .r(R_INNER, THIS + 0x840);
            let indexes: &[u32] = if rva == 0x7020 {
                let table = base.clone().set(R + 0x3e, &[1, 0, 1, 0, 1, 0x8000_0000]);
                for mode in 0..6 {
                    v.push(table.clone().edx(mode));
                }
                // Past the table, below it, the *4 wrap, word 3 (primary),
                // word 0 (vtable) and the in-object pointers +0x7f0, +0x840.
                &[
                    6,
                    7,
                    8,
                    500,
                    0xffff_ffff,
                    0xffff_ffc2,
                    0xffff_ffc3,
                    0xffff_ffc5,
                    0x4000_0000,
                    0xc000_0001,
                    0x1be,
                    0x1d2,
                ]
            } else {
                let table = base
                    .clone()
                    .set(R + 0x20, &[0, 1, 0x1003_6a30, 0x8000_0000]);
                for technique in 0..4 {
                    v.push(table.clone().edx(technique));
                }
                v.push(base.clone().r(0x20 + 14, 0).edx(14));
                &[
                    14,
                    28,
                    530,
                    0xffff_ffff,
                    0xffff_ffe0,
                    0xffff_ffe3,
                    0x4000_0006,
                ]
            };
            for &index in indexes {
                v.push(base.clone().edx(index));
            }
        }
        0x73f0 => {
            let view: Vec<u32> = (6..=0x15).map(|i| 0x3f00_0000 | i).collect();
            let base = canary(new(), 25)
                .edx(buf)
                .set(R + 6, &view)
                .r(0x13, 0x0abc_def0);
            for kind in [0, 99, 101, 0x164] {
                v.push(base.clone().set(BUFFER, &[kind]));
            }
            let camera = base.set(BUFFER, &[100]);
            v.push(camera.clone().scene([1, 0, 0, 0]));
            v.push(camera.clone().scene([0x80, 0, 0, 0]));
            v.push(camera.clone().scene([0, 1, 0xff, 1]));
            // SUB wrap of right - left and bottom - top; raw float copies.
            let wrap = camera
                .r(6, 0x7fff_ffff)
                .r(8, 0x8000_0000)
                .r(7, 5)
                .r(9, 3)
                .r(0x0e, 0x7f80_0001)
                .r(0x0f, 0x8000_0000)
                .r(0x15, 1)
                .r(0x14, 0xff81_2345);
            v.push(wrap.clone().scene([1, 0, 0, 0]));
            v.push(wrap.scene([0, 0, 0, 0]));
        }
        0x7ca0 => {
            let with = |r: [i32; 4]| new().rect(BUFFER, r).edx(buf);
            v.push(new());
            v.push(with([0, 0, 640, 480]));
            v.push(with([5, 7, 5, 7]));
            for r in [
                [2, 0, 1, 10],
                [0, 3, 10, 2],
                [-1, 0, 10, 10],
                [0, 0, 641, 10],
                [0, -1, 10, 10],
                [0, 0, 10, 481],
                [0, 0, -1, 10],
                [7, 0, 6, 0],
            ] {
                v.push(with(r));
                // Rejected before the driver record is read.
                v.push(with(r).set(DRIVER_PTR, &[0]).set(DEVICE, &[0]));
            }
            v.push(with([0, 0, 0, 0]).r(R_WIDTH, 0xffff_ffff));
            v.push(with([0, 0, 0, 0]).r(R_HEIGHT, 0xffff_ffff));
            v.push(with([0, 0, 640, 480]).r(R_WIDTH, 0x8000_0000));
            // ZBUFFERLESSHSR, other caps bits, no device.
            v.push(new().d(D_RASTER, 0x8000));
            v.push(with([1, 2, 3, 4]).d(D_RASTER, 0xffff_ffff).primary());
            v.push(new().d(D_RASTER, 0xffff_7fff).replies(&[1]));
            v.push(with([1, 2, 3, 4]).set(DEVICE, &[0]).primary());
            // Primary surface: IsLost ok, positive, lost with restore ok and failing.
            v.push(new().primary());
            v.push(with([0, 0, 640, 480]).primary().replies(&[1, 0x0000_0001]));
            v.push(new().primary().replies(&[LOST, 0, 0]));
            v.push(with([8, 16, 648, 496]).primary().replies(&[LOST, FAIL]));
            v.push(new().primary().replies(&[0x8000_0000, 1, STILL]));
            v.push(new().primary().replies(&[0x7fff_ffff, FAIL]));
            v.push(new().replies(&[FAIL]));
            // A rect inside the renderer image (the viewport).
            v.push(new().edx(THIS + 0x18).primary());
            v.push(
                new()
                    .edx(THIS + 0x18)
                    .primary()
                    .r(R_WIDTH, 648)
                    .r(R_HEIGHT, 496),
            );
            // IsLost succeeds, so a null IDirectDraw7 is never dereferenced.
            v.push(new().primary().set(DRAW, &[0]).replies(&[0, STILL]));
        }
        0x6d00 => {
            let idle = new().scene([0, 0, 1, 0]);
            for cw in [
                0x007f, 0x107f, 0x027f, 0x037f, 0x137f, 0x017f, 0x0072, 0x007e, 0x0040, 0x0c7f,
                0x047f, 0x087f, 0x0e7f, 0x1f72, 0x107e, 0x1c7f,
            ] {
                v.push(idle.clone().control(cw));
            }
            // In scene without a primary: EndScene, its device-null path.
            v.push(new().scene([0xa5, 1, 1, 0x5a]).replies(&[FAIL]));
            v.push(
                new()
                    .scene([0, 0x80, 0, 0])
                    .set(DEVICE, &[0])
                    .control(0x027f),
            );
            v.push(new().scene([0, 1, 0, 0]).replies(&[1]).control(0x0c7f));
            // Fullscreen: IsLost, Sleep(0), Flip(NULL, DDFLIP_WAIT).
            let full = new().primary().scene([0, 0, 1, 0]);
            v.push(full.clone());
            v.push(full.clone().replies(&[1, 0, STILL]));
            v.push(full.clone().replies(&[LOST, 0, 0, 1]));
            v.push(full.clone().replies(&[LOST, FAIL]));
            v.push(full.clone().replies(&[0x8000_0000, 0x7fff_ffff, 0, 0]));
            v.push(full.clone().set(DRAW, &[0]).control(0x037f));
            // In scene with a primary: IsLost twice; EndScene's restore failure.
            let scene = new().primary().scene([0xa5, 1, 0, 0x5a]);
            v.push(scene.clone().replies(&[0, 0, 0, 0, FAIL]).control(0x027f));
            v.push(scene.clone().replies(&[LOST, FAIL, 0, 0, 0]));
            v.push(scene.clone().set(DEVICE, &[0]).replies(&[0, LOST, FAIL]));
            // Windowed: GetClientRect, two ClientToScreen, Blt(DDBLT_WAIT).
            let window = full
                .clone()
                .r(R_WINDOWED, 1)
                .set(CLIENT, &[0, 0, 640, 480])
                .set(ORIGIN, &[100, 200]);
            v.push(window.clone());
            v.push(
                window
                    .clone()
                    .r(R_WINDOWED, 0x100)
                    .replies(&[0, 0, 0, 1, 0, STILL]),
            );
            v.push(
                window
                    .clone()
                    .set(ORIGIN, &[0x7fff_ffff, 0])
                    .set(CLIENT, &[5, 6, 100, 200]),
            );
            v.push(
                window
                    .clone()
                    .set(ORIGIN, &[0xffff_ff00, 0x8000_0000])
                    .r(R_VIEW, 0xffff_fff0)
                    .r(R_VIEW + 3, 0x7fff_ffff),
            );
            v.push(window.clone().replies(&[LOST, 0, 0, 1, 1, 1, FAIL]));
            v.push(window.clone().replies(&[LOST, FAIL]));
            v.push(
                window
                    .scene([0xa5, 1, 0, 0x5a])
                    .replies(&[LOST, FAIL, 0, 0, 0, 0, 0, 0])
                    .control(0x1c7f),
            );
        }
        0x6f70 | 0x6fc0 => {
            // Neighbouring bytes are non-zero to prove byte stores.
            let start = if rva == 0x6f70 {
                [0xa5, 0, 0xff, 1]
            } else {
                [0xa5, 1, 0, 0x5a]
            };
            let base = new().scene(start);
            v.push(base.clone().set(DEVICE, &[0]));
            v.push(base.clone());
            v.push(base.clone().replies(&[FAIL]));
            v.push(base.clone().primary().replies(&[0, 0]));
            v.push(base.clone().primary().replies(&[1, 0x0000_0002]));
            v.push(base.clone().primary().replies(&[LOST, 0, STILL]));
            v.push(base.clone().primary().replies(&[LOST, FAIL]));
            v.push(base.clone().primary().replies(&[0x8000_0000, 0x8000_0000]));
            v.push(base.clone().primary().set(DEVICE, &[0]));
            v.push(base.clone().primary().set(DEVICE, &[0]).replies(&[LOST, 0]));
            v.push(base.primary().set(DRAW, &[0]).replies(&[0, FAIL]));
        }
        0x7d40 => {
            let outs = canary(new(), 2).args(&[buf, tag(BUFFER + 1)]);
            for (draw, device) in [
                (0, 0),
                (DRAW_HANDLE, DEVICE_HANDLE),
                (DRAW_HANDLE, 0),
                (0, DEVICE_HANDLE),
            ] {
                v.push(outs.clone().set(DRAW, &[draw, device]));
            }
            v.push(new().args(&[THIS + 0x100, DRIVER + 0x10]));
        }
        0x7d60 => {
            v.push(new().set(DRAW, &[0]));
            v.push(new());
            v.push(new().replies(&[FAIL]));
            v.push(new().replies(&[1]).set(HRESULT, &[0]));
        }
        0x8aa0 => {
            let plane = new().set(BUFFER, &[0x3f80_0000, 0x7f80_0001, 0x8000_0000, 1]);
            v.push(plane.clone().set(DEVICE, &[0]).args(&[buf]));
            v.push(plane.clone().args(&[buf]));
            v.push(plane.clone().edx(5).replies(&[BAD_ARG]));
            v.push(plane.clone().edx(0xffff_ffff).args(&[buf]).replies(&[1]));
            v.push(plane.edx(2).args(&[THIS + 0x800]));
        }
        0x6e50 => {
            v.push(new());
            v.push(new().set(DEVICE, &[0]).set(DRAW, &[0]));
            v.push(new().primary());
            v.push(new().primary().replies(&[STILL]));
            v.push(new().primary().replies(&[1]));
            v.push(new().primary().replies(&[LOST]));
        }
        0x6e80 => {
            let rect = |v: V, r: [i32; 4]| v.rect(BUFFER, r).edx(buf);
            let base = new().primary().scene([0, 0, 1, 0]);
            v.push(base.clone());
            v.push(rect(base.clone(), [10, 20, 330, 260]));
            v.push(base.clone().edx(THIS + 0x18).args(&[1]));
            // Not in scene without a primary: EAX keeps bits of the rect.
            let idle = new().scene([0, 0, 1, 0]);
            v.push(idle.clone().r(R_VIEW + 3, 0x1234_5678));
            v.push(rect(idle.clone(), [1, 0xabcd_ef12_u32 as i32, 3, 4]));
            v.push(rect(idle, [1, 0x0000_00ff, 3, 4]).args(&[1]));
            // In scene: EndScene first, with and without a primary.
            v.push(new().scene([0xa5, 1, 0, 0x5a]).replies(&[FAIL]));
            v.push(new().scene([0, 0x80, 0, 0]).set(DEVICE, &[0]));
            v.push(
                base.clone()
                    .scene([0xa5, 1, 0, 0x5a])
                    .replies(&[0, 0, 0, 0, STILL]),
            );
            v.push(
                rect(base.clone().scene([0, 1, 0, 0]), [3, 4, 5, 6])
                    .replies(&[LOST, FAIL, LOST, 0])
                    .args(&[1]),
            );
            // IsLost and RestoreAllSurfaces.
            v.push(base.clone().replies(&[1]));
            v.push(base.clone().replies(&[LOST, 0, 0, 1]));
            v.push(base.clone().replies(&[LOST, FAIL]));
            v.push(base.clone().replies(&[LOST, FAIL]).args(&[1]));
            // BltFast: dword test of the flag, negative origin, failure.
            v.push(base.clone().args(&[1]));
            v.push(base.clone().args(&[0x100]).replies(&[0, 0, STILL]));
            v.push(rect(base.clone(), [-5, -7, 10, 10]).args(&[1]));
            v.push(base.clone().replies(&[0, 0, STILL]));
            v.push(base.set(DRAW, &[0]).args(&[0x8000_0000]));
        }
        0x7fb0 => {
            let outs = [buf, tag(BUFFER + 1), tag(BUFFER + 2), tag(BUFFER + 3)];
            let base = canary(new(), 4).r(R_BPP, 16).r(R_CREATE, 0x13);
            v.push(base.clone());
            v.push(base.clone().args(&outs));
            for i in 0..4 {
                let mut a = outs;
                a[i] = 0;
                v.push(base.clone().args(&a));
            }
            // No caps pointer: the driver record is never read.
            v.push(base.clone().args(&[buf, 0, 0, 0]).set(DRIVER_PTR, &[0]));
            let caps = base.clone().args(&[0, 0, 0, tag(BUFFER + 3)]);
            for i in 0..9 {
                let flag = [1, 0x8000_0000, 0x100][i % 3];
                v.push(caps.clone().set(FORMATS + i, &[flag]));
            }
            v.push(caps.clone().set(FORMATS, &[1; 9]));
            v.push(caps.clone().set(FORMATS + 8, &[0x1234_5678]).r(R_CREATE, 0));
            // 0x54b0 giving 0 (guard band equal, every "lacks" bit clear) and all bits.
            v.push(
                caps.clone()
                    .r(R_CREATE, 0)
                    .d(D_RASTER, 0x10)
                    .d(D_SHADE, 0x4200)
                    .set(D + D_GUARD, &[0]),
            );
            v.push(
                base.args(&outs)
                    .d(D_RASTER, 0x8180)
                    .d(D_TEXTURE, 0x20)
                    .d(D_SHADE, 0x10)
                    .d(D_CAPS2, 0x8_0200)
                    .set(
                        D + D_GUARD,
                        &[0xc500_0000, 0xc500_0000, 0x44ff_e000, 0x44ff_e000],
                    )
                    .d(D_DEVCAPS, 0x4000)
                    .d(D_TEXTURES, 0x0008_0000)
                    .set(GUID, &TNL_HAL)
                    .set(FORMATS, &[1; 9])
                    .control(0x027f)
                    .occupied(),
            );
        }
        0x54b0 => {
            let ordinary = [0xc500_0000, 0xc500_0000, 0x44ff_e000, 0x44ff_e000];
            let base = new().set(D + D_GUARD, &ordinary);
            for raster in [0x8000, 0, 0x10, 0x80, 0x100, 0x1_0000, 0xffff_ffff, 0x8190] {
                v.push(base.clone().d(D_RASTER, raster));
            }
            for texture in [0x20, 0xffff_ffdf, 0xffff_ffff] {
                v.push(base.clone().d(D_TEXTURE, texture));
            }
            for shade in [0x4210, 0x4000, 0x200, 0x10, 0xffff_ffff] {
                v.push(base.clone().d(D_SHADE, shade));
            }
            for caps2 in [0x8_0000, 0x200, 0x8_0200, 0xfff7_fdff] {
                v.push(base.clone().d(D_CAPS2, caps2));
            }
            // Guard band: the chain stops at the first equal compare.
            v.push(new());
            v.push(new().set(D + D_GUARD, &[0x8000_0000, 0x7fc0_0000, 0x7f80_0001, 1]));
            v.push(new().set(D + D_GUARD, &[0xc500_0000, 0, 0x7fc0_0000, 0]));
            v.push(new().set(D + D_GUARD, &[0xc500_0000, 1, 0x8000_0000, 0x7f80_0001]));
            v.push(new().set(D + D_GUARD, &[0x7f80_0000, 0xff80_0000, 1, 0]));
            for i in 0..4 {
                for value in [
                    0x7fc0_0000,
                    0x7f80_0001,
                    0xffc1_2345,
                    1,
                    0x807f_ffff,
                    0x7f80_0000,
                ] {
                    let mut guard = ordinary;
                    guard[i] = value;
                    v.push(new().set(D + D_GUARD, &guard));
                }
            }
            v.push(base.clone().d(D_DEVCAPS, 0x4000));
            v.push(base.clone().d(D_DEVCAPS, 0xffff_bfff));
            for textures in [
                0x0001_0000,
                0x0002_0000,
                0xffff_0000,
                0x0001_ffff,
                0x0003_0000,
            ] {
                v.push(base.clone().d(D_TEXTURES, textures));
            }
            v.push(base.clone().set(GUID, &TNL_HAL));
            v.push(base.clone().set(GUID, &HAL));
            for i in 0..4 {
                let mut guid = TNL_HAL;
                guid[i] ^= if i == 3 { 1 } else { 0x8000_0000 };
                v.push(base.clone().set(GUID, &guid));
            }
            // A null record pointer in .data does not matter: ECX is the record.
            v.push(base.clone().set(DRIVER_PTR, &[0]).set(GUID, &TNL_HAL));
            // Control words and a non-empty stack with sticky flags.
            v.push(
                base.clone()
                    .control(0x027f)
                    .set(D + D_GUARD + 1, &[0x7f80_0001]),
            );
            v.push(base.clone().control(0x0c7f).occupied());
            v.push(
                new()
                    .occupied()
                    .set(D + D_GUARD, &[0x0000_0001, 0x8000_0000]),
            );
            v.push(
                base.d(D_RASTER, 0x8180)
                    .d(D_TEXTURE, 0x20)
                    .d(D_SHADE, 0x10)
                    .d(D_CAPS2, 0x8_0200)
                    .d(D_DEVCAPS, 0x4000)
                    .d(D_TEXTURES, 0x0002_0000)
                    .set(GUID, &TNL_HAL),
            );
        }
        0x8090 => {
            let storage: Vec<u32> = (0..16).map(|i| 0x5a5a_0000 | i).collect();
            let base = new().set(R + R_WORLD, &storage).r(R_WORLD_SET, 1);
            let distinct: Vec<u32> = (0..16).map(|i| 0x3f80_0000 + (i << 16) + i).collect();
            // NULL: identity, flag cleared, storage and +0x7f0 untouched.
            v.push(base.clone().set(DEVICE, &[0]));
            v.push(base.clone());
            v.push(base.clone().replies(&[BAD_ARG]).r(R_WORLD_PTR, 0));
            v.push(
                base.clone()
                    .r(R_WORLD_PTR, 0xdead_beef)
                    .r(R_WORLD_SET, 0x8000_0001),
            );
            let matrix = base.args(&[buf]).set(BUFFER, &distinct);
            v.push(matrix.clone().set(DEVICE, &[0]));
            v.push(matrix.clone());
            v.push(matrix.clone().replies(&[BAD_ARG]).r(R_WORLD_SET, 0));
            for shift in 0..4 {
                let mut m = FLOATS;
                m.rotate_left(shift * 4 + 1);
                v.push(matrix.clone().set(BUFFER, &m));
                v.push(matrix.clone().set(BUFFER, &m).control(0x027f));
            }
            v.push(matrix.clone().set(BUFFER, &FLOATS).occupied());
            v.push(
                matrix
                    .clone()
                    .set(BUFFER, &FLOATS)
                    .control(0x0c7f)
                    .occupied(),
            );
            // Aliasing: the matrix is the world storage itself.
            v.push(
                matrix
                    .clone()
                    .args(&[THIS + 0x800])
                    .set(R + R_WORLD, &FLOATS),
            );
            // The world storage elsewhere inside the object.
            v.push(matrix.r(R_WORLD_PTR, THIS + 0x400));
        }
        0x8a70 => {
            let out = canary(new(), 4)
                .args(&[buf])
                .set(FILL, &[1, 0x7f80_0001, 3, 4]);
            v.push(out.clone().set(DEVICE, &[0]).set(WRITES, &[1]));
            v.push(out.clone().set(WRITES, &[1]).edx(3));
            v.push(out.clone().replies(&[BAD_ARG]).edx(0xffff_ffff));
            v.push(out.clone().replies(&[FAIL]).set(WRITES, &[1]));
            v.push(out.args(&[0]).set(WRITES, &[1]).edx(1));
        }
        0x8ad0 => {
            for lights in [0, 8, 0xffff_ffff] {
                v.push(new().d(D_LIGHTS, lights));
            }
        }
        0x8ae0 => {
            v.push(new().set(DEVICE, &[0]).set(WRITES, &[1]).set(FILL, &[1]));
            for value in [0, 1, 0x8000_0000, 0xffff_ffff, 0x100] {
                v.push(new().set(WRITES, &[1]).set(FILL, &[value]).edx(7));
            }
            v.push(new().replies(&[FAIL]).edx(0xffff_ffff));
            v.push(new().replies(&[FAIL]).set(WRITES, &[1]).set(FILL, &[1]));
            v.push(new().replies(&[1]));
        }
        0x8b20 => {
            v.push(new().set(DEVICE, &[0]).edx(1).args(&[1]));
            for enable in [0, 1, 0xffff_ffff] {
                v.push(new().edx(enable ^ 3).args(&[enable]));
            }
            v.push(new().edx(2).args(&[1]).replies(&[BAD_ARG]));
        }
        0x8b50 | 0x8b80 => {
            let light: Vec<u32> = (0..26).map(|i| 0x4000_0000 | i).collect();
            let fill: Vec<u32> = (0..26).map(|i| 0x3e00_0000 | i).collect();
            let base = new().set(BUFFER, &light).set(FILL, &fill).set(WRITES, &[1]);
            v.push(base.clone().set(DEVICE, &[0]).args(&[1, buf]));
            v.push(base.clone().args(&[1, buf]));
            v.push(base.clone().args(&[0xffff_ffff, buf]).replies(&[BAD_ARG]));
            v.push(
                base.clone()
                    .args(&[2, buf])
                    .replies(&[FAIL])
                    .set(WRITES, &[0]),
            );
            v.push(base.clone().args(&[3, 0]));
            v.push(base.args(&[4, THIS + 0x400]).replies(&[1]));
        }
        0x8bb0 | 0x8bd0 => {
            let material: Vec<u32> = (0..17).map(|i| 0x3f00_0000 | i).collect();
            let fill: Vec<u32> = (0..17).map(|i| 0x3d00_0000 | i).collect();
            let base = new()
                .set(BUFFER, &material)
                .set(FILL, &fill)
                .set(WRITES, &[1]);
            v.push(base.clone().set(DEVICE, &[0]).edx(buf));
            v.push(base.clone().edx(buf));
            v.push(base.clone().edx(buf).replies(&[BAD_ARG]));
            v.push(base.clone().edx(buf).replies(&[FAIL]).set(WRITES, &[0]));
            v.push(base.clone());
            v.push(base.edx(DRIVER + 0x400).replies(&[1]));
        }
        _ => panic!("no vectors for RVA {rva:#x}"),
    }
    v
}

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0
    }
}

fn vectors(rva: u32) -> Vec<Vec<u8>> {
    let mut rng = Lcg(rva);
    inputs(rva)
        .into_iter()
        .map(|V(mut w)| {
            // Arbitrary contents in the registers of an empty stack; FNSAVE keeps them.
            if w[TAGS] == 0xffff {
                for word in &mut w[ST..ST + 20] {
                    *word = rng.next();
                }
            }
            let mut bytes = vec![0; WORDS * 4];
            write_words(&mut bytes, &w);
            bytes
        })
        .collect()
}

// (RVA, index into vectors(RVA), EAX, words of the packet after the call that
// differ from the input), captured from the original DLL through `ngirender`.
type Captured = (u32, usize, u32, &'static [(u16, u32)]);

#[rustfmt::skip]
const CAPTURED: &[Captured] = &[
    (0x7db0, 0, 0x1, &[(6, 0x1), (90, 0xa00000)]),
    (0x7db0, 1, 0x1, &[(6, 0x1), (90, 0xa00000)]),
    (0x7db0, 2, 0x0, &[]),
    (0x7db0, 3, 0x0, &[]),
    (0x7db0, 4, 0x0, &[]),
    (0x7db0, 5, 0x0, &[]),
    (0x7db0, 6, 0x0, &[]),
    (0x7db0, 7, 0x0, &[]),
    (0x7db0, 8, 0x1, &[(6, 0x1), (192, 0xa00000)]),
    (0x7020, 0, 0x1, &[(6, 0x1)]),
    (0x7020, 1, 0x0, &[]),
    (0x7020, 2, 0x1, &[(6, 0x1)]),
    (0x7020, 3, 0x0, &[]),
    (0x7020, 4, 0x1, &[(6, 0x1)]),
    (0x7020, 5, 0x80000000, &[(6, 0x80000000)]),
    (0x7020, 6, 0x5a000044, &[(6, 0x5a000044)]),
    (0x7020, 7, 0x5a000045, &[(6, 0x5a000045)]),
    (0x7020, 8, 0x5a000046, &[(6, 0x5a000046)]),
    (0x7020, 9, 0x5a000232, &[(6, 0x5a000232)]),
    (0x7020, 10, 0x5a00003d, &[(6, 0x5a00003d)]),
    (0x7020, 11, 0x100315e0, &[(6, 0x100315e0)]),
    (0x7020, 12, 0x5a000001, &[(6, 0x5a000001)]),
    (0x7020, 13, 0x44440000, &[(6, 0x44440000)]),
    (0x7020, 14, 0x5a00003e, &[(6, 0x5a00003e)]),
    (0x7020, 15, 0x5a00003f, &[(6, 0x5a00003f)]),
    (0x7020, 16, 0xa00800, &[(6, 0xa00800)]),
    (0x7020, 17, 0xa00840, &[(6, 0xa00840)]),
    (0x73f0, 0, 0x100315e0, &[(6, 0x100315e0)]),
    (0x73f0, 1, 0x100315e0, &[(6, 0x100315e0)]),
    (0x73f0, 2, 0x100315e0, &[(6, 0x100315e0)]),
    (0x73f0, 3, 0x100315e0, &[(6, 0x100315e0)]),
    (0x73f0, 4, 0xabcde01, &[(6, 0xabcde01), (91, 0x3f00000e), (92, 0x3f00000f), (93, 0x3f000015), (94, 0x0), (95, 0x0), (105, 0x3f000006), (106, 0x3f000007), (107, 0x2), (108, 0x2), (109, 0x3f00000c), (110, 0x3f00000d), (111, 0x3f000010), (112, 0x3f000011), (113, 0x3f000012), (114, 0xabcdef0)]),
    (0x73f0, 5, 0xabcde80, &[(6, 0xabcde80), (91, 0x3f00000e), (92, 0x3f00000f), (93, 0x3f000015), (94, 0x0), (95, 0x0), (105, 0x3f000006), (106, 0x3f000007), (107, 0x2), (108, 0x2), (109, 0x3f00000c), (110, 0x3f00000d), (111, 0x3f000010), (112, 0x3f000011), (113, 0x3f000012), (114, 0xabcdef0)]),
    (0x73f0, 6, 0xabcde00, &[(6, 0xabcde00), (91, 0x3f00000e), (92, 0x3f00000f), (93, 0x3f000014), (94, 0x0), (95, 0x0), (105, 0x3f000006), (106, 0x3f000007), (107, 0x2), (108, 0x2), (109, 0x3f00000c), (110, 0x3f00000d), (111, 0x3f000010), (112, 0x3f000011), (113, 0x3f000012), (114, 0xabcdef0)]),
    (0x73f0, 7, 0xabcde01, &[(6, 0xabcde01), (91, 0x7f800001), (92, 0x80000000), (93, 0x1), (94, 0x0), (95, 0x0), (105, 0x7fffffff), (106, 0x5), (107, 0x1), (108, 0xfffffffe), (109, 0x3f00000c), (110, 0x3f00000d), (111, 0x3f000010), (112, 0x3f000011), (113, 0x3f000012), (114, 0xabcdef0)]),
    (0x73f0, 8, 0xabcde00, &[(6, 0xabcde00), (91, 0x7f800001), (92, 0x80000000), (93, 0xff812345), (94, 0x0), (95, 0x0), (105, 0x7fffffff), (106, 0x5), (107, 0x1), (108, 0xfffffffe), (109, 0x3f00000c), (110, 0x3f00000d), (111, 0x3f000010), (112, 0x3f000011), (113, 0x3f000012), (114, 0xabcdef0)]),
    (0x7ca0, 0, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0x28), (1028, 0x2), (1030, 0x3f800000)]),
    (0x7ca0, 1, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0x28), (1026, 0x1), (1027, 0xc00168), (1028, 0x2), (1030, 0x3f800000), (1034, 0x280), (1035, 0x1e0)]),
    (0x7ca0, 2, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0x28), (1026, 0x1), (1027, 0xc00168), (1028, 0x2), (1030, 0x3f800000), (1032, 0x5), (1033, 0x7), (1034, 0x5), (1035, 0x7)]),
    (0x7ca0, 3, 0x2, &[(6, 0x2)]),
    (0x7ca0, 4, 0x2, &[(6, 0x2)]),
    (0x7ca0, 5, 0x0, &[]),
    (0x7ca0, 6, 0x0, &[]),
    (0x7ca0, 7, 0xffffffff, &[(6, 0xffffffff)]),
    (0x7ca0, 8, 0xffffffff, &[(6, 0xffffffff)]),
    (0x7ca0, 9, 0x0, &[]),
    (0x7ca0, 10, 0x0, &[]),
    (0x7ca0, 11, 0x0, &[]),
    (0x7ca0, 12, 0x0, &[]),
    (0x7ca0, 13, 0x0, &[]),
    (0x7ca0, 14, 0x0, &[]),
    (0x7ca0, 15, 0x0, &[]),
    (0x7ca0, 16, 0x0, &[]),
    (0x7ca0, 17, 0x7, &[(6, 0x7)]),
    (0x7ca0, 18, 0x7, &[(6, 0x7)]),
    (0x7ca0, 19, 0x0, &[]),
    (0x7ca0, 20, 0x0, &[]),
    (0x7ca0, 21, 0x0, &[]),
    (0x7ca0, 22, 0xb00000, &[(6, 0xb00000)]),
    (0x7ca0, 23, 0xb00000, &[(6, 0xb00000)]),
    (0x7ca0, 24, 0x1, &[(6, 0x1), (10, 0x1), (15, 0x1), (1024, 0x22220000), (1025, 0x28), (1028, 0x2), (1030, 0x3f800000)]),
    (0x7ca0, 25, 0xb00000, &[(6, 0xb00000)]),
    (0x7ca0, 26, 0x0, &[(10, 0x0), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x28), (1062, 0x2), (1064, 0x3f800000)]),
    (0x7ca0, 27, 0x1, &[(6, 0x1), (10, 0x1), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x28), (1060, 0x1), (1061, 0xc00168), (1062, 0x2), (1064, 0x3f800000), (1068, 0x280), (1069, 0x1e0)]),
    (0x7ca0, 28, 0x0, &[(10, 0x0), (15, 0x3), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1092, 0x22220000), (1093, 0x28), (1096, 0x2), (1098, 0x3f800000)]),
    (0x7ca0, 29, 0x8, &[(6, 0x8)]),
    (0x7ca0, 30, 0x8876021c, &[(6, 0x8876021c), (10, 0x8876021c), (15, 0x3), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1092, 0x22220000), (1093, 0x28), (1096, 0x2), (1098, 0x3f800000)]),
    (0x7ca0, 31, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x28), (1062, 0x2), (1064, 0x3f800000)]),
    (0x7ca0, 32, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (1024, 0x22220000), (1025, 0x28), (1028, 0x2), (1030, 0x3f800000)]),
    (0x7ca0, 33, 0x8, &[(6, 0x8)]),
    (0x7ca0, 34, 0x0, &[(10, 0x0), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x28), (1060, 0x1), (1061, 0xa00018), (1062, 0x2), (1064, 0x3f800000), (1066, 0x8), (1067, 0x10), (1068, 0x288), (1069, 0x1f0)]),
    (0x7ca0, 35, 0x8876021c, &[(6, 0x8876021c), (10, 0x8876021c), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x28), (1062, 0x2), (1064, 0x3f800000)]),
    (0x6d00, 0, 0x0, &[(198, 0x0)]),
    (0x6d00, 1, 0x1000, &[(6, 0x1000), (198, 0x0)]),
    (0x6d00, 2, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 3, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 4, 0x1000, &[(6, 0x1000), (7, 0x107f), (198, 0x0)]),
    (0x6d00, 5, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 6, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 7, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 8, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 9, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 10, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 11, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 12, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 13, 0x1000, &[(6, 0x1000), (7, 0x107f), (198, 0x0)]),
    (0x6d00, 14, 0x1000, &[(6, 0x1000), (7, 0x107f), (198, 0x0)]),
    (0x6d00, 15, 0x1000, &[(6, 0x1000), (7, 0x107f), (198, 0x0)]),
    (0x6d00, 16, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (198, 0x5a0000a5), (1024, 0x22220000), (1025, 0x18)]),
    (0x6d00, 17, 0x0, &[(7, 0x7f), (198, 0x0)]),
    (0x6d00, 18, 0x1, &[(6, 0x1), (7, 0x7f), (10, 0x1), (15, 0x1), (198, 0x0), (1024, 0x22220000), (1025, 0x18)]),
    (0x6d00, 19, 0x0, &[(10, 0x0), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x2c), (1095, 0x1)]),
    (0x6d00, 20, 0x8876021c, &[(6, 0x8876021c), (10, 0x8876021c), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x2c), (1095, 0x1)]),
    (0x6d00, 21, 0x1, &[(6, 0x1), (10, 0x1), (15, 0x4), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1093, 0x31064), (1126, 0x44440000), (1127, 0x2c), (1129, 0x1)]),
    (0x6d00, 22, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6d00, 23, 0x0, &[(10, 0x0), (15, 0x4), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1093, 0x31064), (1126, 0x44440000), (1127, 0x2c), (1129, 0x1)]),
    (0x6d00, 24, 0x0, &[(7, 0x7f), (10, 0x0), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x2c), (1095, 0x1)]),
    (0x6d00, 25, 0x80004005, &[(6, 0x80004005), (7, 0x7f), (10, 0x80004005), (15, 0x5), (198, 0x5a0000a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x18), (1092, 0x44440000), (1093, 0x60), (1127, 0x31064), (1160, 0x44440000), (1161, 0x2c), (1163, 0x1)]),
    (0x6d00, 26, 0x0, &[(10, 0x0), (15, 0x5), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1092, 0x44440000), (1093, 0x60), (1127, 0x31064), (1160, 0x44440000), (1161, 0x2c), (1163, 0x1)]),
    (0x6d00, 27, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x3), (198, 0x5a0100a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x44440000), (1059, 0x60), (1092, 0x11110000), (1093, 0x64)]),
    (0x6d00, 28, 0x0, &[(10, 0x0), (15, 0x6), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1093, 0x31144), (1094, 0x33330000), (1095, 0xd00014), (1127, 0x3113c), (1128, 0x33330000), (1129, 0xd00014), (1161, 0x3113c), (1162, 0x33330000), (1163, 0xd0000c), (1168, 0x280), (1169, 0x1e0), (1194, 0x44440000), (1195, 0x14), (1196, 0xd00014), (1197, 0x55550000), (1198, 0xa00018), (1199, 0x1000000), (1202, 0x6c), (1203, 0xd8), (1204, 0x2ec), (1205, 0x2b8), (1206, 0x8), (1207, 0x10), (1208, 0x288), (1209, 0x1f0)]),
    (0x6d00, 29, 0x8876021c, &[(6, 0x8876021c), (10, 0x8876021c), (15, 0x6), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1093, 0x31144), (1094, 0x33330000), (1095, 0xd00014), (1127, 0x3113c), (1128, 0x33330000), (1129, 0xd00014), (1161, 0x3113c), (1162, 0x33330000), (1163, 0xd0000c), (1168, 0x280), (1169, 0x1e0), (1194, 0x44440000), (1195, 0x14), (1196, 0xd00014), (1197, 0x55550000), (1198, 0xa00018), (1199, 0x1000000), (1202, 0x6c), (1203, 0xd8), (1204, 0x2ec), (1205, 0x2b8), (1206, 0x8), (1207, 0x10), (1208, 0x288), (1209, 0x1f0)]),
    (0x6d00, 30, 0x0, &[(10, 0x0), (15, 0x6), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1093, 0x31144), (1094, 0x33330000), (1095, 0xd00014), (1127, 0x3113c), (1128, 0x33330000), (1129, 0xd00014), (1134, 0x5), (1135, 0x6), (1161, 0x3113c), (1162, 0x33330000), (1163, 0xd0000c), (1168, 0x64), (1169, 0xc8), (1194, 0x44440000), (1195, 0x14), (1196, 0xd00014), (1197, 0x55550000), (1198, 0xa00018), (1199, 0x1000000), (1202, 0x8000000c), (1203, 0x16), (1204, 0x8000028c), (1205, 0x1f6), (1206, 0x8), (1207, 0x10), (1208, 0x288), (1209, 0x1f0)]),
    (0x6d00, 31, 0x0, &[(10, 0x0), (15, 0x6), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1093, 0x31144), (1094, 0x33330000), (1095, 0xd00014), (1127, 0x3113c), (1128, 0x33330000), (1129, 0xd00014), (1161, 0x3113c), (1162, 0x33330000), (1163, 0xd0000c), (1168, 0x280), (1169, 0x1e0), (1194, 0x44440000), (1195, 0x14), (1196, 0xd00014), (1197, 0x55550000), (1198, 0xa00018), (1199, 0x1000000), (1202, 0xfffffef0), (1203, 0x80000010), (1204, 0x188), (1205, 0xffffffff), (1206, 0xfffffff0), (1207, 0x10), (1208, 0x288), (1209, 0x7fffffff)]),
    (0x6d00, 32, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x7), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1093, 0x31064), (1127, 0x31144), (1128, 0x33330000), (1129, 0xd00014), (1161, 0x3113c), (1162, 0x33330000), (1163, 0xd00014), (1195, 0x3113c), (1196, 0x33330000), (1197, 0xd0000c), (1202, 0x280), (1203, 0x1e0), (1228, 0x44440000), (1229, 0x14), (1230, 0xd00014), (1231, 0x55550000), (1232, 0xa00018), (1233, 0x1000000), (1236, 0x6c), (1237, 0xd8), (1238, 0x2ec), (1239, 0x2b8), (1240, 0x8), (1241, 0x10), (1242, 0x288), (1243, 0x1f0)]),
    (0x6d00, 33, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6d00, 34, 0x0, &[(7, 0x107f), (10, 0x0), (15, 0x8), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1092, 0x44440000), (1093, 0x60), (1127, 0x31064), (1161, 0x31144), (1162, 0x33330000), (1163, 0xd00014), (1195, 0x3113c), (1196, 0x33330000), (1197, 0xd00014), (1229, 0x3113c), (1230, 0x33330000), (1231, 0xd0000c), (1236, 0x280), (1237, 0x1e0), (1262, 0x44440000), (1263, 0x14), (1264, 0xd00014), (1265, 0x55550000), (1266, 0xa00018), (1267, 0x1000000), (1270, 0x6c), (1271, 0xd8), (1272, 0x2ec), (1273, 0x2b8), (1274, 0x8), (1275, 0x10), (1276, 0x288), (1277, 0x1f0)]),
    (0x6f70, 0, 0x0, &[(198, 0x1ff01a5)]),
    (0x6f70, 1, 0x0, &[(10, 0x0), (15, 0x1), (198, 0x1ff01a5), (1024, 0x22220000), (1025, 0x14)]),
    (0x6f70, 2, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (198, 0x1ff01a5), (1024, 0x22220000), (1025, 0x14)]),
    (0x6f70, 3, 0x0, &[(10, 0x0), (15, 0x2), (198, 0x1ff01a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x14)]),
    (0x6f70, 4, 0x2, &[(6, 0x2), (10, 0x2), (15, 0x2), (198, 0x1ff01a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x14)]),
    (0x6f70, 5, 0x8876021c, &[(6, 0x8876021c), (10, 0x8876021c), (15, 0x3), (198, 0x1ff01a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1092, 0x22220000), (1093, 0x14)]),
    (0x6f70, 6, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6f70, 7, 0x80000000, &[(6, 0x80000000), (10, 0x80000000), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6f70, 8, 0x0, &[(10, 0x0), (15, 0x1), (198, 0x1ff01a5), (1024, 0x44440000), (1025, 0x60)]),
    (0x6f70, 9, 0x0, &[(10, 0x0), (15, 0x2), (198, 0x1ff01a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6f70, 10, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x2), (198, 0x1ff01a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x14)]),
    (0x6fc0, 0, 0x0, &[(198, 0x5a0100a5)]),
    (0x6fc0, 1, 0x0, &[(10, 0x0), (15, 0x1), (198, 0x5a0100a5), (1024, 0x22220000), (1025, 0x18)]),
    (0x6fc0, 2, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (198, 0x5a0100a5), (1024, 0x22220000), (1025, 0x18)]),
    (0x6fc0, 3, 0x0, &[(10, 0x0), (15, 0x2), (198, 0x5a0100a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x18)]),
    (0x6fc0, 4, 0x2, &[(6, 0x2), (10, 0x2), (15, 0x2), (198, 0x5a0100a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x18)]),
    (0x6fc0, 5, 0x8876021c, &[(6, 0x8876021c), (10, 0x8876021c), (15, 0x3), (198, 0x5a0100a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1092, 0x22220000), (1093, 0x18)]),
    (0x6fc0, 6, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6fc0, 7, 0x80000000, &[(6, 0x80000000), (10, 0x80000000), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6fc0, 8, 0x0, &[(10, 0x0), (15, 0x1), (198, 0x5a0100a5), (1024, 0x44440000), (1025, 0x60)]),
    (0x6fc0, 9, 0x0, &[(10, 0x0), (15, 0x2), (198, 0x5a0100a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6fc0, 10, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x2), (198, 0x5a0100a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x18)]),
    (0x7d40, 0, 0x0, &[(90, 0x0), (91, 0x0)]),
    (0x7d40, 1, 0x22220000, &[(6, 0x22220000), (90, 0x11110000), (91, 0x22220000)]),
    (0x7d40, 2, 0x0, &[(90, 0x11110000), (91, 0x0)]),
    (0x7d40, 3, 0x22220000, &[(6, 0x22220000), (90, 0x0), (91, 0x22220000)]),
    (0x7d40, 4, 0x22220000, &[(6, 0x22220000), (192, 0x11110000), (695, 0x22220000)]),
    (0x7d60, 0, 0x0, &[]),
    (0x7d60, 1, 0x0, &[(15, 0x1), (1024, 0x11110000), (1025, 0x28)]),
    (0x7d60, 2, 0x80004005, &[(6, 0x80004005), (15, 0x1), (1024, 0x11110000), (1025, 0x28)]),
    (0x7d60, 3, 0x1, &[(6, 0x1), (15, 0x1), (1024, 0x11110000), (1025, 0x28)]),
    (0x8aa0, 0, 0x0, &[]),
    (0x8aa0, 1, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb8), (1027, 0xc00168), (1032, 0x3f800000), (1033, 0x7f800001), (1034, 0x80000000), (1035, 0x1)]),
    (0x8aa0, 2, 0x80070057, &[(6, 0x80070057), (10, 0x80070057), (15, 0x1), (1024, 0x22220000), (1025, 0xb8), (1026, 0x5)]),
    (0x8aa0, 3, 0x1, &[(6, 0x1), (10, 0x1), (15, 0x1), (1024, 0x22220000), (1025, 0xb8), (1026, 0xffffffff), (1027, 0xc00168), (1032, 0x3f800000), (1033, 0x7f800001), (1034, 0x80000000), (1035, 0x1)]),
    (0x8aa0, 4, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb8), (1026, 0x2), (1027, 0xa00800)]),
    (0x6e50, 0, 0x1, &[(6, 0x1), (10, 0x0)]),
    (0x6e50, 1, 0x1, &[(6, 0x1), (10, 0x0)]),
    (0x6e50, 2, 0x1, &[(6, 0x1), (10, 0x0), (15, 0x1), (1024, 0x44440000), (1025, 0x48), (1026, 0x2)]),
    (0x6e50, 3, 0x0, &[(10, 0x8876021c), (15, 0x1), (1024, 0x44440000), (1025, 0x48), (1026, 0x2)]),
    (0x6e50, 4, 0x0, &[(10, 0x1), (15, 0x1), (1024, 0x44440000), (1025, 0x48), (1026, 0x2)]),
    (0x6e50, 5, 0x0, &[(10, 0x887601c2), (15, 0x1), (1024, 0x44440000), (1025, 0x48), (1026, 0x2)]),
    (0x6e80, 0, 0x0, &[(10, 0x0), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x14), (1094, 0xd00014), (1095, 0x55550000), (1096, 0xd00014), (1097, 0x1000000), (1100, 0x8), (1101, 0x10), (1102, 0x288), (1103, 0x1f0), (1104, 0x8), (1105, 0x10), (1106, 0x288), (1107, 0x1f0)]),
    (0x6e80, 1, 0x0, &[(10, 0x0), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x14), (1094, 0xd00014), (1095, 0x55550000), (1096, 0xd00014), (1097, 0x1000000), (1100, 0xa), (1101, 0x14), (1102, 0x14a), (1103, 0x104), (1104, 0xa), (1105, 0x14), (1106, 0x14a), (1107, 0x104)]),
    (0x6e80, 2, 0x0, &[(10, 0x0), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x1c), (1094, 0x8), (1095, 0x10), (1096, 0x55550000), (1097, 0xd00014), (1098, 0x10), (1100, 0x8), (1101, 0x10), (1102, 0x288), (1103, 0x1f0)]),
    (0x6e80, 3, 0x12345600, &[(6, 0x12345600), (198, 0x0)]),
    (0x6e80, 4, 0xabcdef00, &[(6, 0xabcdef00), (198, 0x0)]),
    (0x6e80, 5, 0x0, &[(198, 0x0)]),
    (0x6e80, 6, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (198, 0x5a0000a5), (1024, 0x22220000), (1025, 0x18)]),
    (0x6e80, 7, 0x0, &[(198, 0x0)]),
    (0x6e80, 8, 0x8876021c, &[(6, 0x8876021c), (10, 0x8876021c), (15, 0x5), (198, 0x5a0000a5), (1024, 0x44440000), (1025, 0x60), (1058, 0x22220000), (1059, 0x18), (1092, 0x44440000), (1093, 0x60), (1127, 0x31064), (1160, 0x44440000), (1161, 0x14), (1162, 0xd00014), (1163, 0x55550000), (1164, 0xd00014), (1165, 0x1000000), (1168, 0x8), (1169, 0x10), (1170, 0x288), (1171, 0x1f0), (1172, 0x8), (1173, 0x10), (1174, 0x288), (1175, 0x1f0)]),
    (0x6e80, 9, 0x0, &[(10, 0x0), (15, 0x6), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1092, 0x44440000), (1093, 0x60), (1126, 0x11110000), (1127, 0x64), (1161, 0x31064), (1194, 0x44440000), (1195, 0x1c), (1196, 0x3), (1197, 0x4), (1198, 0x55550000), (1199, 0xd00014), (1200, 0x10), (1202, 0x3), (1203, 0x4), (1204, 0x5), (1205, 0x6)]),
    (0x6e80, 10, 0x0, &[(10, 0x0), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x14), (1094, 0xd00014), (1095, 0x55550000), (1096, 0xd00014), (1097, 0x1000000), (1100, 0x8), (1101, 0x10), (1102, 0x288), (1103, 0x1f0), (1104, 0x8), (1105, 0x10), (1106, 0x288), (1107, 0x1f0)]),
    (0x6e80, 11, 0x1, &[(6, 0x1), (10, 0x1), (15, 0x4), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64), (1093, 0x31064), (1126, 0x44440000), (1127, 0x14), (1128, 0xd00014), (1129, 0x55550000), (1130, 0xd00014), (1131, 0x1000000), (1134, 0x8), (1135, 0x10), (1136, 0x288), (1137, 0x1f0), (1138, 0x8), (1139, 0x10), (1140, 0x288), (1141, 0x1f0)]),
    (0x6e80, 12, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6e80, 13, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x2), (1024, 0x44440000), (1025, 0x60), (1058, 0x11110000), (1059, 0x64)]),
    (0x6e80, 14, 0x0, &[(10, 0x0), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x1c), (1094, 0x8), (1095, 0x10), (1096, 0x55550000), (1097, 0xd00014), (1098, 0x10), (1100, 0x8), (1101, 0x10), (1102, 0x288), (1103, 0x1f0)]),
    (0x6e80, 15, 0x8876021c, &[(6, 0x8876021c), (10, 0x8876021c), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x1c), (1094, 0x8), (1095, 0x10), (1096, 0x55550000), (1097, 0xd00014), (1098, 0x10), (1100, 0x8), (1101, 0x10), (1102, 0x288), (1103, 0x1f0)]),
    (0x6e80, 16, 0x0, &[(10, 0x0), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x1c), (1094, 0xfffffffb), (1095, 0xfffffff9), (1096, 0x55550000), (1097, 0xd00014), (1098, 0x10), (1100, 0xfffffffb), (1101, 0xfffffff9), (1102, 0xa), (1103, 0xa)]),
    (0x6e80, 17, 0x8876021c, &[(6, 0x8876021c), (10, 0x8876021c), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x14), (1094, 0xd00014), (1095, 0x55550000), (1096, 0xd00014), (1097, 0x1000000), (1100, 0x8), (1101, 0x10), (1102, 0x288), (1103, 0x1f0), (1104, 0x8), (1105, 0x10), (1106, 0x288), (1107, 0x1f0)]),
    (0x6e80, 18, 0x0, &[(10, 0x0), (15, 0x3), (198, 0x0), (1024, 0x44440000), (1025, 0x60), (1059, 0x31064), (1092, 0x44440000), (1093, 0x1c), (1094, 0x8), (1095, 0x10), (1096, 0x55550000), (1097, 0xd00014), (1098, 0x10), (1100, 0x8), (1101, 0x10), (1102, 0x288), (1103, 0x1f0)]),
    (0x7fb0, 0, 0xa00000, &[(6, 0xa00000)]),
    (0x7fb0, 1, 0x0, &[(8, 0x4000), (61, 0x1456), (62, 0x0), (63, 0x0), (90, 0x280), (91, 0x1e0), (92, 0x10), (93, 0x6813)]),
    (0x7fb0, 2, 0x0, &[(8, 0x4000), (61, 0x48ba), (62, 0x0), (63, 0x0), (91, 0x1e0), (92, 0x10), (93, 0x6813)]),
    (0x7fb0, 3, 0x0, &[(8, 0x4000), (61, 0xea5e), (62, 0x0), (63, 0x0), (90, 0x280), (92, 0x10), (93, 0x6813)]),
    (0x7fb0, 4, 0x0, &[(8, 0x4000), (61, 0x7d42), (62, 0x0), (63, 0x0), (90, 0x280), (91, 0x1e0), (93, 0x6813)]),
    (0x7fb0, 5, 0xa00000, &[(6, 0xa00000), (90, 0x280), (91, 0x1e0), (92, 0x10)]),
    (0x7fb0, 6, 0xa00000, &[(6, 0xa00000), (90, 0x280)]),
    (0x7fb0, 7, 0x0, &[(8, 0x4000), (61, 0xc56e), (62, 0x0), (63, 0x0), (93, 0x2006813)]),
    (0x7fb0, 8, 0x0, &[(8, 0x4000), (61, 0x4552), (62, 0x0), (63, 0x0), (93, 0x4006813)]),
    (0x7fb0, 9, 0x0, &[(8, 0x4000), (61, 0xa76), (62, 0x0), (63, 0x0), (93, 0x8006813)]),
    (0x7fb0, 10, 0x0, &[(8, 0x4000), (61, 0x18da), (62, 0x0), (63, 0x0), (93, 0x10006813)]),
    (0x7fb0, 11, 0x0, &[(8, 0x4000), (61, 0xb47e), (62, 0x0), (63, 0x0), (93, 0x20006813)]),
    (0x7fb0, 12, 0x0, &[(8, 0x4000), (61, 0x6162), (62, 0x0), (63, 0x0), (93, 0x40006813)]),
    (0x7fb0, 13, 0x0, &[(8, 0x4000), (61, 0xe386), (62, 0x0), (63, 0x0), (93, 0x80006813)]),
    (0x7fb0, 14, 0x0, &[(8, 0x4000), (61, 0x3eea), (62, 0x0), (63, 0x0), (93, 0x806813)]),
    (0x7fb0, 15, 0x100, &[(6, 0x100), (8, 0x4000), (61, 0xb78e), (62, 0x0), (63, 0x0), (93, 0x1006813)]),
    (0x7fb0, 16, 0x1, &[(6, 0x1), (8, 0x4000), (61, 0xd172), (62, 0x0), (63, 0x0), (93, 0xff806813)]),
    (0x7fb0, 17, 0x12345678, &[(6, 0x12345678), (8, 0x4000), (61, 0x5096), (62, 0x0), (63, 0x0), (93, 0x1006800)]),
    (0x7fb0, 18, 0x0, &[(8, 0x4000), (61, 0x38fa), (62, 0x0), (63, 0x0), (93, 0x0)]),
    (0x7fb0, 19, 0x1, &[(6, 0x1), (8, 0x2920), (90, 0x280), (91, 0x1e0), (92, 0x10), (93, 0xfffeff13)]),
    (0x54b0, 0, 0x26900, &[(6, 0x26900), (8, 0x100), (61, 0xe632), (62, 0x0), (63, 0x0)]),
    (0x54b0, 1, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0x8156), (62, 0x0), (63, 0x0)]),
    (0x54b0, 2, 0x26000, &[(6, 0x26000), (8, 0x100), (61, 0x45ba), (62, 0x0), (63, 0x0)]),
    (0x54b0, 3, 0x2e800, &[(6, 0x2e800), (8, 0x100), (61, 0x775e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 4, 0x27800, &[(6, 0x27800), (8, 0x100), (61, 0x9a42), (62, 0x0), (63, 0x0)]),
    (0x54b0, 5, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0x7266), (62, 0x0), (63, 0x0)]),
    (0x54b0, 6, 0x2f100, &[(6, 0x2f100), (8, 0x100), (61, 0x3ca), (62, 0x0), (63, 0x0)]),
    (0x54b0, 7, 0x2f100, &[(6, 0x2f100), (8, 0x100), (61, 0x926e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 8, 0x26a00, &[(6, 0x26a00), (8, 0x100), (61, 0xa252), (62, 0x0), (63, 0x0)]),
    (0x54b0, 9, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0xf776), (62, 0x0), (63, 0x0)]),
    (0x54b0, 10, 0x26a00, &[(6, 0x26a00), (8, 0x100), (61, 0x95da), (62, 0x0), (63, 0x0)]),
    (0x54b0, 11, 0xa0800, &[(6, 0xa0800), (8, 0x100), (61, 0xc17e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 12, 0x24800, &[(6, 0x24800), (8, 0x100), (61, 0xfe62), (62, 0x0), (63, 0x0)]),
    (0x54b0, 13, 0x22800, &[(6, 0x22800), (8, 0x100), (61, 0x1086), (62, 0x0), (63, 0x0)]),
    (0x54b0, 14, 0xa6800, &[(6, 0xa6800), (8, 0x100), (61, 0xfbea), (62, 0x0), (63, 0x0)]),
    (0x54b0, 15, 0xa0800, &[(6, 0xa0800), (8, 0x100), (61, 0x48e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 16, 0x126800, &[(6, 0x126800), (8, 0x100), (61, 0xae72), (62, 0x0), (63, 0x0)]),
    (0x54b0, 17, 0x66800, &[(6, 0x66800), (8, 0x100), (61, 0xbd96), (62, 0x0), (63, 0x0)]),
    (0x54b0, 18, 0x166800, &[(6, 0x166800), (8, 0x100), (61, 0x35fa), (62, 0x0), (63, 0x0)]),
    (0x54b0, 19, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0x5b9e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 20, 0x6800, &[(6, 0x6800), (8, 0x4000), (61, 0xb282), (62, 0x0), (63, 0x0)]),
    (0x54b0, 21, 0x6800, &[(6, 0x6800), (8, 0x4000), (61, 0xfea6), (62, 0x0), (63, 0x0)]),
    (0x54b0, 22, 0x6800, &[(6, 0x6800), (8, 0x4000), (61, 0x440a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 23, 0x6800, &[(6, 0x6800), (8, 0x4002), (61, 0xc6ae), (62, 0x0), (63, 0x0)]),
    (0x54b0, 24, 0x6800, &[(6, 0x6800), (8, 0x4002), (61, 0xa92), (62, 0x0), (63, 0x0)]),
    (0x54b0, 25, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0xd3b6), (62, 0x0), (63, 0x0)]),
    (0x54b0, 26, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0x261a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 27, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0x45be), (62, 0x0), (63, 0x0)]),
    (0x54b0, 28, 0x26800, &[(6, 0x26800), (8, 0x102), (61, 0xb6a2), (62, 0x0), (63, 0x0)]),
    (0x54b0, 29, 0x26800, &[(6, 0x26800), (8, 0x102), (61, 0x3cc6), (62, 0x0), (63, 0x0)]),
    (0x54b0, 30, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0xdc2a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 31, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0xd8ce), (62, 0x0), (63, 0x0)]),
    (0x54b0, 32, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0xb6b2), (62, 0x0), (63, 0x0)]),
    (0x54b0, 33, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0x39d6), (62, 0x0), (63, 0x0)]),
    (0x54b0, 34, 0x26800, &[(6, 0x26800), (8, 0x102), (61, 0x663a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 35, 0x26800, &[(6, 0x26800), (8, 0x102), (61, 0x7fde), (62, 0x0), (63, 0x0)]),
    (0x54b0, 36, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0xac2), (62, 0x0), (63, 0x0)]),
    (0x54b0, 37, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0xcae6), (62, 0x0), (63, 0x0)]),
    (0x54b0, 38, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0xc44a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 39, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0x3aee), (62, 0x0), (63, 0x0)]),
    (0x54b0, 40, 0x26800, &[(6, 0x26800), (8, 0x102), (61, 0xb2d2), (62, 0x0), (63, 0x0)]),
    (0x54b0, 41, 0x26800, &[(6, 0x26800), (8, 0x102), (61, 0xeff6), (62, 0x0), (63, 0x0)]),
    (0x54b0, 42, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0xf65a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 43, 0x26800, &[(6, 0x26800), (8, 0x4501), (61, 0x9fe), (62, 0x0), (63, 0x0)]),
    (0x54b0, 44, 0x26800, &[(6, 0x26800), (8, 0x4501), (61, 0xaee2), (62, 0x0), (63, 0x0)]),
    (0x54b0, 45, 0x26800, &[(6, 0x26800), (8, 0x4501), (61, 0xa906), (62, 0x0), (63, 0x0)]),
    (0x54b0, 46, 0x26800, &[(6, 0x26800), (8, 0x102), (61, 0xfc6a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 47, 0x26800, &[(6, 0x26800), (8, 0x2), (61, 0xed0e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 48, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0xfef2), (62, 0x0), (63, 0x0)]),
    (0x54b0, 49, 0x226800, &[(6, 0x226800), (8, 0x100), (61, 0xf616), (62, 0x0), (63, 0x0)]),
    (0x54b0, 50, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0xd67a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 51, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0xe41e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 52, 0x426800, &[(6, 0x426800), (8, 0x100), (61, 0xa302), (62, 0x0), (63, 0x0)]),
    (0x54b0, 53, 0x426800, &[(6, 0x426800), (8, 0x100), (61, 0xd726), (62, 0x0), (63, 0x0)]),
    (0x54b0, 54, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0x848a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 55, 0x426800, &[(6, 0x426800), (8, 0x100), (61, 0xef2e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 56, 0x26c00, &[(6, 0x26c00), (8, 0x100), (61, 0x9b12), (62, 0x0), (63, 0x0)]),
    (0x54b0, 57, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0x4c36), (62, 0x0), (63, 0x0)]),
    (0x54b0, 58, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0x69a), (62, 0x0), (63, 0x0)]),
    (0x54b0, 59, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0xe3e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 60, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0xe722), (62, 0x0), (63, 0x0)]),
    (0x54b0, 61, 0x26800, &[(6, 0x26800), (8, 0x100), (61, 0x5546), (62, 0x0), (63, 0x0)]),
    (0x54b0, 62, 0x26c00, &[(6, 0x26c00), (8, 0x100), (61, 0x5caa), (62, 0x0), (63, 0x0)]),
    (0x54b0, 63, 0x26800, &[(6, 0x26800), (8, 0x101), (61, 0x414e), (62, 0x0), (63, 0x0)]),
    (0x54b0, 64, 0x26800, &[(6, 0x26800), (8, 0x2920)]),
    (0x54b0, 65, 0x6800, &[(6, 0x6800), (8, 0x6822)]),
    (0x54b0, 66, 0x7eff00, &[(6, 0x7eff00), (8, 0x100), (61, 0x8732), (62, 0x0), (63, 0x0)]),
    (0x8090, 0, 0x0, &[(676, 0x0)]),
    (0x8090, 1, 0x0, &[(10, 0x0), (15, 0x1), (676, 0x0), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x3f800000), (1037, 0x3f800000), (1042, 0x3f800000), (1047, 0x3f800000)]),
    (0x8090, 2, 0x80070057, &[(6, 0x80070057), (10, 0x80070057), (15, 0x1), (676, 0x0), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x3f800000), (1037, 0x3f800000), (1042, 0x3f800000), (1047, 0x3f800000)]),
    (0x8090, 3, 0x0, &[(10, 0x0), (15, 0x1), (676, 0x0), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x3f800000), (1037, 0x3f800000), (1042, 0x3f800000), (1047, 0x3f800000)]),
    (0x8090, 4, 0x0, &[(61, 0x6122), (62, 0xf000000), (63, 0x3fff8f00), (640, 0x3f800000), (641, 0x3f810001), (642, 0x3f820002), (643, 0x3f830003), (644, 0x3f840004), (645, 0x3f850005), (646, 0x3f860006), (647, 0x3f870007), (648, 0x3f880008), (649, 0x3f890009), (650, 0x3f8a000a), (651, 0x3f8b000b), (652, 0x3f8c000c), (653, 0x3f8d000d), (654, 0x3f8e000e), (655, 0x3f8f000f)]),
    (0x8090, 5, 0x0, &[(10, 0x0), (15, 0x1), (61, 0xef46), (62, 0xf000000), (63, 0x3fff8f00), (640, 0x3f800000), (641, 0x3f810001), (642, 0x3f820002), (643, 0x3f830003), (644, 0x3f840004), (645, 0x3f850005), (646, 0x3f860006), (647, 0x3f870007), (648, 0x3f880008), (649, 0x3f890009), (650, 0x3f8a000a), (651, 0x3f8b000b), (652, 0x3f8c000c), (653, 0x3f8d000d), (654, 0x3f8e000e), (655, 0x3f8f000f), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x3f800000), (1033, 0x3f840004), (1034, 0x3f880008), (1035, 0x3f8c000c), (1036, 0x3f810001), (1037, 0x3f850005), (1038, 0x3f890009), (1039, 0x3f8d000d), (1040, 0x3f820002), (1041, 0x3f860006), (1042, 0x3f8a000a), (1043, 0x3f8e000e), (1044, 0x3f830003), (1045, 0x3f870007), (1046, 0x3f8b000b), (1047, 0x3f8f000f)]),
    (0x8090, 6, 0x80070057, &[(6, 0x80070057), (10, 0x80070057), (15, 0x1), (61, 0x16aa), (62, 0xf000000), (63, 0x3fff8f00), (640, 0x3f800000), (641, 0x3f810001), (642, 0x3f820002), (643, 0x3f830003), (644, 0x3f840004), (645, 0x3f850005), (646, 0x3f860006), (647, 0x3f870007), (648, 0x3f880008), (649, 0x3f890009), (650, 0x3f8a000a), (651, 0x3f8b000b), (652, 0x3f8c000c), (653, 0x3f8d000d), (654, 0x3f8e000e), (655, 0x3f8f000f), (676, 0x1), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x3f800000), (1033, 0x3f840004), (1034, 0x3f880008), (1035, 0x3f8c000c), (1036, 0x3f810001), (1037, 0x3f850005), (1038, 0x3f890009), (1039, 0x3f8d000d), (1040, 0x3f820002), (1041, 0x3f860006), (1042, 0x3f8a000a), (1043, 0x3f8e000e), (1044, 0x3f830003), (1045, 0x3f870007), (1046, 0x3f8b000b), (1047, 0x3f8f000f)]),
    (0x8090, 7, 0x0, &[(8, 0x3), (10, 0x0), (15, 0x1), (61, 0x1b4e), (62, 0x0), (63, 0x3fff8000), (640, 0xc5000000), (641, 0x80000000), (642, 0x0), (643, 0x1), (644, 0x807fffff), (645, 0x7f800000), (646, 0xff800000), (647, 0x7fc00000), (648, 0xffc12345), (649, 0x7fc00001), (650, 0xffc12345), (651, 0x45000000), (652, 0x7f7fffff), (653, 0x800000), (654, 0x3eaaaaab), (655, 0x3f800000), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0xc5000000), (1033, 0x807fffff), (1034, 0xffc12345), (1035, 0x7f7fffff), (1036, 0x80000000), (1037, 0x7f800000), (1038, 0x7fc00001), (1039, 0x800000), (1041, 0xff800000), (1042, 0xffc12345), (1043, 0x3eaaaaab), (1044, 0x1), (1045, 0x7fc00000), (1046, 0x45000000), (1047, 0x3f800000)]),
    (0x8090, 8, 0x0, &[(8, 0x3), (10, 0x0), (15, 0x1), (61, 0x8132), (62, 0x0), (63, 0x3fff8000), (640, 0xc5000000), (641, 0x80000000), (642, 0x0), (643, 0x1), (644, 0x807fffff), (645, 0x7f800000), (646, 0xff800000), (647, 0x7fc00000), (648, 0xffc12345), (649, 0x7fc00001), (650, 0xffc12345), (651, 0x45000000), (652, 0x7f7fffff), (653, 0x800000), (654, 0x3eaaaaab), (655, 0x3f800000), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0xc5000000), (1033, 0x807fffff), (1034, 0xffc12345), (1035, 0x7f7fffff), (1036, 0x80000000), (1037, 0x7f800000), (1038, 0x7fc00001), (1039, 0x800000), (1041, 0xff800000), (1042, 0xffc12345), (1043, 0x3eaaaaab), (1044, 0x1), (1045, 0x7fc00000), (1046, 0x45000000), (1047, 0x3f800000)]),
    (0x8090, 9, 0x0, &[(8, 0x3), (10, 0x0), (15, 0x1), (61, 0xc56), (62, 0x0), (63, 0x3f6a8000), (640, 0x807fffff), (641, 0x7f800000), (642, 0xff800000), (643, 0x7fc00000), (644, 0xffc12345), (645, 0x7fc00001), (646, 0xffc12345), (647, 0x45000000), (648, 0x7f7fffff), (649, 0x800000), (650, 0x3eaaaaab), (651, 0x3f800000), (652, 0xc5000000), (653, 0x80000000), (654, 0x0), (655, 0x1), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x807fffff), (1033, 0xffc12345), (1034, 0x7f7fffff), (1035, 0xc5000000), (1036, 0x7f800000), (1037, 0x7fc00001), (1038, 0x800000), (1039, 0x80000000), (1040, 0xff800000), (1041, 0xffc12345), (1042, 0x3eaaaaab), (1044, 0x7fc00000), (1045, 0x45000000), (1046, 0x3f800000), (1047, 0x1)]),
    (0x8090, 10, 0x0, &[(8, 0x3), (10, 0x0), (15, 0x1), (61, 0xc0ba), (62, 0x0), (63, 0x3f6a8000), (640, 0x807fffff), (641, 0x7f800000), (642, 0xff800000), (643, 0x7fc00000), (644, 0xffc12345), (645, 0x7fc00001), (646, 0xffc12345), (647, 0x45000000), (648, 0x7f7fffff), (649, 0x800000), (650, 0x3eaaaaab), (651, 0x3f800000), (652, 0xc5000000), (653, 0x80000000), (654, 0x0), (655, 0x1), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x807fffff), (1033, 0xffc12345), (1034, 0x7f7fffff), (1035, 0xc5000000), (1036, 0x7f800000), (1037, 0x7fc00001), (1038, 0x800000), (1039, 0x80000000), (1040, 0xff800000), (1041, 0xffc12345), (1042, 0x3eaaaaab), (1044, 0x7fc00000), (1045, 0x45000000), (1046, 0x3f800000), (1047, 0x1)]),
    (0x8090, 11, 0x0, &[(8, 0x3), (10, 0x0), (15, 0x1), (61, 0xe25e), (62, 0x0), (63, 0x7fffc000), (640, 0xffc12345), (641, 0x7fc00001), (642, 0xffc12345), (643, 0x45000000), (644, 0x7f7fffff), (645, 0x800000), (646, 0x3eaaaaab), (647, 0x3f800000), (648, 0xc5000000), (649, 0x80000000), (650, 0x0), (651, 0x1), (652, 0x807fffff), (653, 0x7f800000), (654, 0xff800000), (655, 0x7fc00000), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0xffc12345), (1033, 0x7f7fffff), (1034, 0xc5000000), (1035, 0x807fffff), (1036, 0x7fc00001), (1037, 0x800000), (1038, 0x80000000), (1039, 0x7f800000), (1040, 0xffc12345), (1041, 0x3eaaaaab), (1043, 0xff800000), (1044, 0x45000000), (1045, 0x3f800000), (1046, 0x1), (1047, 0x7fc00000)]),
    (0x8090, 12, 0x0, &[(8, 0x3), (10, 0x0), (15, 0x1), (61, 0xf542), (62, 0x0), (63, 0x7fffc000), (640, 0xffc12345), (641, 0x7fc00001), (642, 0xffc12345), (643, 0x45000000), (644, 0x7f7fffff), (645, 0x800000), (646, 0x3eaaaaab), (647, 0x3f800000), (648, 0xc5000000), (649, 0x80000000), (650, 0x0), (651, 0x1), (652, 0x807fffff), (653, 0x7f800000), (654, 0xff800000), (655, 0x7fc00000), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0xffc12345), (1033, 0x7f7fffff), (1034, 0xc5000000), (1035, 0x807fffff), (1036, 0x7fc00001), (1037, 0x800000), (1038, 0x80000000), (1039, 0x7f800000), (1040, 0xffc12345), (1041, 0x3eaaaaab), (1043, 0xff800000), (1044, 0x45000000), (1045, 0x3f800000), (1046, 0x1), (1047, 0x7fc00000)]),
    (0x8090, 13, 0x0, &[(8, 0x3), (10, 0x0), (15, 0x1), (61, 0xbd66), (62, 0x0), (63, 0x400a8000), (640, 0x7f7fffff), (641, 0x800000), (642, 0x3eaaaaab), (643, 0x3f800000), (644, 0xc5000000), (645, 0x80000000), (646, 0x0), (647, 0x1), (648, 0x807fffff), (649, 0x7f800000), (650, 0xff800000), (651, 0x7fc00000), (652, 0xffc12345), (653, 0x7fc00001), (654, 0xffc12345), (655, 0x45000000), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x7f7fffff), (1033, 0xc5000000), (1034, 0x807fffff), (1035, 0xffc12345), (1036, 0x800000), (1037, 0x80000000), (1038, 0x7f800000), (1039, 0x7fc00001), (1040, 0x3eaaaaab), (1042, 0xff800000), (1043, 0xffc12345), (1044, 0x3f800000), (1045, 0x1), (1046, 0x7fc00000), (1047, 0x45000000)]),
    (0x8090, 14, 0x0, &[(8, 0x3), (10, 0x0), (15, 0x1), (61, 0x3eca), (62, 0x0), (63, 0x400a8000), (640, 0x7f7fffff), (641, 0x800000), (642, 0x3eaaaaab), (643, 0x3f800000), (644, 0xc5000000), (645, 0x80000000), (646, 0x0), (647, 0x1), (648, 0x807fffff), (649, 0x7f800000), (650, 0xff800000), (651, 0x7fc00000), (652, 0xffc12345), (653, 0x7fc00001), (654, 0xffc12345), (655, 0x45000000), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x7f7fffff), (1033, 0xc5000000), (1034, 0x807fffff), (1035, 0xffc12345), (1036, 0x800000), (1037, 0x80000000), (1038, 0x7f800000), (1039, 0x7fc00001), (1040, 0x3eaaaaab), (1042, 0xff800000), (1043, 0xffc12345), (1044, 0x3f800000), (1045, 0x1), (1046, 0x7fc00000), (1047, 0x45000000)]),
    (0x8090, 15, 0x0, &[(8, 0x2823), (10, 0x0), (15, 0x1), (62, 0xab000000), (63, 0x3ffdaaaa), (640, 0x3f800000), (641, 0xc5000000), (642, 0x80000000), (643, 0x0), (644, 0x1), (645, 0x807fffff), (646, 0x7f800000), (647, 0xff800000), (648, 0x7fc00000), (649, 0xffc12345), (650, 0x7fc00001), (651, 0xffc12345), (652, 0x45000000), (653, 0x7f7fffff), (654, 0x800000), (655, 0x3eaaaaab), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x3f800000), (1033, 0x1), (1034, 0x7fc00000), (1035, 0x45000000), (1036, 0xc5000000), (1037, 0x807fffff), (1038, 0xffc12345), (1039, 0x7f7fffff), (1040, 0x80000000), (1041, 0x7f800000), (1042, 0x7fc00001), (1043, 0x800000), (1045, 0xff800000), (1046, 0xffc12345), (1047, 0x3eaaaaab)]),
    (0x8090, 16, 0x0, &[(8, 0x2823), (10, 0x0), (15, 0x1), (62, 0xab000000), (63, 0x3ffdaaaa), (640, 0x3f800000), (641, 0xc5000000), (642, 0x80000000), (643, 0x0), (644, 0x1), (645, 0x807fffff), (646, 0x7f800000), (647, 0xff800000), (648, 0x7fc00000), (649, 0xffc12345), (650, 0x7fc00001), (651, 0xffc12345), (652, 0x45000000), (653, 0x7f7fffff), (654, 0x800000), (655, 0x3eaaaaab), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x3f800000), (1033, 0x1), (1034, 0x7fc00000), (1035, 0x45000000), (1036, 0xc5000000), (1037, 0x807fffff), (1038, 0xffc12345), (1039, 0x7f7fffff), (1040, 0x80000000), (1041, 0x7f800000), (1042, 0x7fc00001), (1043, 0x800000), (1045, 0xff800000), (1046, 0xffc12345), (1047, 0x3eaaaaab)]),
    (0x8090, 17, 0x0, &[(8, 0x3), (10, 0x0), (15, 0x1), (61, 0xbd6e), (62, 0xab000000), (63, 0x3ffdaaaa), (650, 0x7fc00001), (651, 0xffc12345), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x3f800000), (1033, 0x1), (1034, 0x7fc00000), (1035, 0x45000000), (1036, 0xc5000000), (1037, 0x807fffff), (1038, 0xffc12345), (1039, 0x7f7fffff), (1040, 0x80000000), (1041, 0x7f800000), (1042, 0x7fc00001), (1043, 0x800000), (1045, 0xff800000), (1046, 0xffc12345), (1047, 0x3eaaaaab)]),
    (0x8090, 18, 0x0, &[(10, 0x0), (15, 0x1), (61, 0xbd52), (62, 0xf000000), (63, 0x3fff8f00), (384, 0x3f800000), (385, 0x3f810001), (386, 0x3f820002), (387, 0x3f830003), (388, 0x3f840004), (389, 0x3f850005), (390, 0x3f860006), (391, 0x3f870007), (392, 0x3f880008), (393, 0x3f890009), (394, 0x3f8a000a), (395, 0x3f8b000b), (396, 0x3f8c000c), (397, 0x3f8d000d), (398, 0x3f8e000e), (399, 0x3f8f000f), (1024, 0x22220000), (1025, 0x2c), (1026, 0x1), (1027, 0xd00044), (1032, 0x3f800000), (1033, 0x3f840004), (1034, 0x3f880008), (1035, 0x3f8c000c), (1036, 0x3f810001), (1037, 0x3f850005), (1038, 0x3f890009), (1039, 0x3f8d000d), (1040, 0x3f820002), (1041, 0x3f860006), (1042, 0x3f8a000a), (1043, 0x3f8e000e), (1044, 0x3f830003), (1045, 0x3f870007), (1046, 0x3f8b000b), (1047, 0x3f8f000f)]),
    (0x8940, 0, 0x0, &[]),
    (0x8940, 1, 0x1, &[(6, 0x1)]),
    (0x8940, 2, 0x1, &[(6, 0x1)]),
    (0x8940, 3, 0x1, &[(6, 0x1)]),
    (0x8940, 4, 0x0, &[]),
    (0x8940, 5, 0x1, &[(6, 0x1)]),
    (0x8940, 6, 0x1, &[(6, 0x1)]),
    (0x8940, 7, 0x1, &[(6, 0x1)]),
    (0x8940, 8, 0x1, &[(6, 0x1)]),
    (0x8940, 9, 0x1, &[(6, 0x1)]),
    (0x8940, 10, 0x1, &[(6, 0x1)]),
    (0x8940, 11, 0x1, &[(6, 0x1)]),
    (0x8a70, 0, 0x0, &[]),
    (0x8a70, 1, 0x0, &[(10, 0x0), (15, 0x1), (90, 0x1), (91, 0x7f800001), (92, 0x3), (93, 0x4), (1024, 0x22220000), (1025, 0xbc), (1026, 0x3), (1027, 0xc00168)]),
    (0x8a70, 2, 0x80070057, &[(6, 0x80070057), (10, 0x80070057), (15, 0x1), (1024, 0x22220000), (1025, 0xbc), (1026, 0xffffffff), (1027, 0xc00168)]),
    (0x8a70, 3, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (90, 0x1), (91, 0x7f800001), (92, 0x3), (93, 0x4), (1024, 0x22220000), (1025, 0xbc), (1027, 0xc00168)]),
    (0x8a70, 4, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xbc), (1026, 0x1)]),
    (0x8ad0, 0, 0x0, &[]),
    (0x8ad0, 1, 0x8, &[(6, 0x8)]),
    (0x8ad0, 2, 0xffffffff, &[(6, 0xffffffff)]),
    (0x8ae0, 0, 0x0, &[]),
    (0x8ae0, 1, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb4), (1026, 0x7), (1027, 0xd00008)]),
    (0x8ae0, 2, 0x1, &[(6, 0x1), (10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb4), (1026, 0x7), (1027, 0xd00008)]),
    (0x8ae0, 3, 0x1, &[(6, 0x1), (10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb4), (1026, 0x7), (1027, 0xd00008)]),
    (0x8ae0, 4, 0x1, &[(6, 0x1), (10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb4), (1026, 0x7), (1027, 0xd00008)]),
    (0x8ae0, 5, 0x1, &[(6, 0x1), (10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb4), (1026, 0x7), (1027, 0xd00008)]),
    (0x8ae0, 6, 0x0, &[(10, 0x80004005), (15, 0x1), (1024, 0x22220000), (1025, 0xb4), (1026, 0xffffffff), (1027, 0xd00008)]),
    (0x8ae0, 7, 0x1, &[(6, 0x1), (10, 0x80004005), (15, 0x1), (1024, 0x22220000), (1025, 0xb4), (1027, 0xd00008)]),
    (0x8ae0, 8, 0x0, &[(10, 0x1), (15, 0x1), (1024, 0x22220000), (1025, 0xb4), (1027, 0xd00008)]),
    (0x8b20, 0, 0x0, &[]),
    (0x8b20, 1, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb0), (1026, 0x3)]),
    (0x8b20, 2, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb0), (1026, 0x2), (1027, 0x1)]),
    (0x8b20, 3, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0xb0), (1026, 0xfffffffc), (1027, 0xffffffff)]),
    (0x8b20, 4, 0x80070057, &[(6, 0x80070057), (10, 0x80070057), (15, 0x1), (1024, 0x22220000), (1025, 0xb0), (1026, 0x2), (1027, 0x1)]),
    (0x8b50, 0, 0x0, &[]),
    (0x8b50, 1, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0x48), (1026, 0x1), (1027, 0xc00168), (1032, 0x40000000), (1033, 0x40000001), (1034, 0x40000002), (1035, 0x40000003), (1036, 0x40000004), (1037, 0x40000005), (1038, 0x40000006), (1039, 0x40000007), (1040, 0x40000008), (1041, 0x40000009), (1042, 0x4000000a), (1043, 0x4000000b), (1044, 0x4000000c), (1045, 0x4000000d), (1046, 0x4000000e), (1047, 0x4000000f), (1048, 0x40000010), (1049, 0x40000011), (1050, 0x40000012), (1051, 0x40000013), (1052, 0x40000014), (1053, 0x40000015), (1054, 0x40000016), (1055, 0x40000017), (1056, 0x40000018), (1057, 0x40000019)]),
    (0x8b50, 2, 0x80070057, &[(6, 0x80070057), (10, 0x80070057), (15, 0x1), (1024, 0x22220000), (1025, 0x48), (1026, 0xffffffff), (1027, 0xc00168), (1032, 0x40000000), (1033, 0x40000001), (1034, 0x40000002), (1035, 0x40000003), (1036, 0x40000004), (1037, 0x40000005), (1038, 0x40000006), (1039, 0x40000007), (1040, 0x40000008), (1041, 0x40000009), (1042, 0x4000000a), (1043, 0x4000000b), (1044, 0x4000000c), (1045, 0x4000000d), (1046, 0x4000000e), (1047, 0x4000000f), (1048, 0x40000010), (1049, 0x40000011), (1050, 0x40000012), (1051, 0x40000013), (1052, 0x40000014), (1053, 0x40000015), (1054, 0x40000016), (1055, 0x40000017), (1056, 0x40000018), (1057, 0x40000019)]),
    (0x8b50, 3, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (1024, 0x22220000), (1025, 0x48), (1026, 0x2), (1027, 0xc00168), (1032, 0x40000000), (1033, 0x40000001), (1034, 0x40000002), (1035, 0x40000003), (1036, 0x40000004), (1037, 0x40000005), (1038, 0x40000006), (1039, 0x40000007), (1040, 0x40000008), (1041, 0x40000009), (1042, 0x4000000a), (1043, 0x4000000b), (1044, 0x4000000c), (1045, 0x4000000d), (1046, 0x4000000e), (1047, 0x4000000f), (1048, 0x40000010), (1049, 0x40000011), (1050, 0x40000012), (1051, 0x40000013), (1052, 0x40000014), (1053, 0x40000015), (1054, 0x40000016), (1055, 0x40000017), (1056, 0x40000018), (1057, 0x40000019)]),
    (0x8b50, 4, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0x48), (1026, 0x3)]),
    (0x8b50, 5, 0x1, &[(6, 0x1), (10, 0x1), (15, 0x1), (1024, 0x22220000), (1025, 0x48), (1026, 0x4), (1027, 0xa00400)]),
    (0x8b80, 0, 0x0, &[]),
    (0x8b80, 1, 0x0, &[(10, 0x0), (15, 0x1), (90, 0x3e000000), (91, 0x3e000001), (92, 0x3e000002), (93, 0x3e000003), (94, 0x3e000004), (95, 0x3e000005), (96, 0x3e000006), (97, 0x3e000007), (98, 0x3e000008), (99, 0x3e000009), (100, 0x3e00000a), (101, 0x3e00000b), (102, 0x3e00000c), (103, 0x3e00000d), (104, 0x3e00000e), (105, 0x3e00000f), (106, 0x3e000010), (107, 0x3e000011), (108, 0x3e000012), (109, 0x3e000013), (110, 0x3e000014), (111, 0x3e000015), (112, 0x3e000016), (113, 0x3e000017), (114, 0x3e000018), (115, 0x3e000019), (1024, 0x22220000), (1025, 0x4c), (1026, 0x1), (1027, 0xc00168)]),
    (0x8b80, 2, 0x80070057, &[(6, 0x80070057), (10, 0x80070057), (15, 0x1), (90, 0x3e000000), (91, 0x3e000001), (92, 0x3e000002), (93, 0x3e000003), (94, 0x3e000004), (95, 0x3e000005), (96, 0x3e000006), (97, 0x3e000007), (98, 0x3e000008), (99, 0x3e000009), (100, 0x3e00000a), (101, 0x3e00000b), (102, 0x3e00000c), (103, 0x3e00000d), (104, 0x3e00000e), (105, 0x3e00000f), (106, 0x3e000010), (107, 0x3e000011), (108, 0x3e000012), (109, 0x3e000013), (110, 0x3e000014), (111, 0x3e000015), (112, 0x3e000016), (113, 0x3e000017), (114, 0x3e000018), (115, 0x3e000019), (1024, 0x22220000), (1025, 0x4c), (1026, 0xffffffff), (1027, 0xc00168)]),
    (0x8b80, 3, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (1024, 0x22220000), (1025, 0x4c), (1026, 0x2), (1027, 0xc00168)]),
    (0x8b80, 4, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0x4c), (1026, 0x3)]),
    (0x8b80, 5, 0x1, &[(6, 0x1), (10, 0x1), (15, 0x1), (384, 0x3e000000), (385, 0x3e000001), (386, 0x3e000002), (387, 0x3e000003), (388, 0x3e000004), (389, 0x3e000005), (390, 0x3e000006), (391, 0x3e000007), (392, 0x3e000008), (393, 0x3e000009), (394, 0x3e00000a), (395, 0x3e00000b), (396, 0x3e00000c), (397, 0x3e00000d), (398, 0x3e00000e), (399, 0x3e00000f), (400, 0x3e000010), (401, 0x3e000011), (402, 0x3e000012), (403, 0x3e000013), (404, 0x3e000014), (405, 0x3e000015), (406, 0x3e000016), (407, 0x3e000017), (408, 0x3e000018), (409, 0x3e000019), (1024, 0x22220000), (1025, 0x4c), (1026, 0x4), (1027, 0xa00400)]),
    (0x8bb0, 0, 0x0, &[]),
    (0x8bb0, 1, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0x40), (1026, 0xc00168), (1032, 0x3f000000), (1033, 0x3f000001), (1034, 0x3f000002), (1035, 0x3f000003), (1036, 0x3f000004), (1037, 0x3f000005), (1038, 0x3f000006), (1039, 0x3f000007), (1040, 0x3f000008), (1041, 0x3f000009), (1042, 0x3f00000a), (1043, 0x3f00000b), (1044, 0x3f00000c), (1045, 0x3f00000d), (1046, 0x3f00000e), (1047, 0x3f00000f), (1048, 0x3f000010)]),
    (0x8bb0, 2, 0x80070057, &[(6, 0x80070057), (10, 0x80070057), (15, 0x1), (1024, 0x22220000), (1025, 0x40), (1026, 0xc00168), (1032, 0x3f000000), (1033, 0x3f000001), (1034, 0x3f000002), (1035, 0x3f000003), (1036, 0x3f000004), (1037, 0x3f000005), (1038, 0x3f000006), (1039, 0x3f000007), (1040, 0x3f000008), (1041, 0x3f000009), (1042, 0x3f00000a), (1043, 0x3f00000b), (1044, 0x3f00000c), (1045, 0x3f00000d), (1046, 0x3f00000e), (1047, 0x3f00000f), (1048, 0x3f000010)]),
    (0x8bb0, 3, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (1024, 0x22220000), (1025, 0x40), (1026, 0xc00168), (1032, 0x3f000000), (1033, 0x3f000001), (1034, 0x3f000002), (1035, 0x3f000003), (1036, 0x3f000004), (1037, 0x3f000005), (1038, 0x3f000006), (1039, 0x3f000007), (1040, 0x3f000008), (1041, 0x3f000009), (1042, 0x3f00000a), (1043, 0x3f00000b), (1044, 0x3f00000c), (1045, 0x3f00000d), (1046, 0x3f00000e), (1047, 0x3f00000f), (1048, 0x3f000010)]),
    (0x8bb0, 4, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0x40)]),
    (0x8bb0, 5, 0x1, &[(6, 0x1), (10, 0x1), (15, 0x1), (1024, 0x22220000), (1025, 0x40), (1026, 0xb00400)]),
    (0x8bd0, 0, 0x0, &[]),
    (0x8bd0, 1, 0x0, &[(10, 0x0), (15, 0x1), (90, 0x3d000000), (91, 0x3d000001), (92, 0x3d000002), (93, 0x3d000003), (94, 0x3d000004), (95, 0x3d000005), (96, 0x3d000006), (97, 0x3d000007), (98, 0x3d000008), (99, 0x3d000009), (100, 0x3d00000a), (101, 0x3d00000b), (102, 0x3d00000c), (103, 0x3d00000d), (104, 0x3d00000e), (105, 0x3d00000f), (106, 0x3d000010), (1024, 0x22220000), (1025, 0x44), (1026, 0xc00168)]),
    (0x8bd0, 2, 0x80070057, &[(6, 0x80070057), (10, 0x80070057), (15, 0x1), (90, 0x3d000000), (91, 0x3d000001), (92, 0x3d000002), (93, 0x3d000003), (94, 0x3d000004), (95, 0x3d000005), (96, 0x3d000006), (97, 0x3d000007), (98, 0x3d000008), (99, 0x3d000009), (100, 0x3d00000a), (101, 0x3d00000b), (102, 0x3d00000c), (103, 0x3d00000d), (104, 0x3d00000e), (105, 0x3d00000f), (106, 0x3d000010), (1024, 0x22220000), (1025, 0x44), (1026, 0xc00168)]),
    (0x8bd0, 3, 0x80004005, &[(6, 0x80004005), (10, 0x80004005), (15, 0x1), (1024, 0x22220000), (1025, 0x44), (1026, 0xc00168)]),
    (0x8bd0, 4, 0x0, &[(10, 0x0), (15, 0x1), (1024, 0x22220000), (1025, 0x44)]),
    (0x8bd0, 5, 0x1, &[(6, 0x1), (10, 0x1), (15, 0x1), (947, 0x3d000000), (948, 0x3d000001), (949, 0x3d000002), (950, 0x3d000003), (951, 0x3d000004), (952, 0x3d000005), (953, 0x3d000006), (954, 0x3d000007), (955, 0x3d000008), (956, 0x3d000009), (957, 0x3d00000a), (958, 0x3d00000b), (959, 0x3d00000c), (960, 0x3d00000d), (961, 0x3d00000e), (962, 0x3d00000f), (963, 0x3d000010), (1024, 0x22220000), (1025, 0x44), (1026, 0xb00400)]),
];

#[test]
fn render_matches_captured_vectors() {
    let mut seen = 0;
    for &rva in &METHODS {
        let inputs = vectors(rva);
        let captured: Vec<_> = CAPTURED.iter().filter(|c| c.0 == rva).collect();
        assert_eq!(
            captured.len(),
            inputs.len(),
            "RVA {rva:#x}: captured vectors"
        );
        for &&(_, index, eax, changes) in &captured {
            let mut packet = inputs[index].clone();
            let mut expected = read_words(&packet);
            for &(at, value) in changes {
                expected[usize::from(at)] = value;
            }
            assert_eq!(run(&mut packet), eax, "RVA {rva:#x}, vector {index}, EAX");
            let actual = read_words(&packet);
            for (at, (a, e)) in actual.iter().zip(&expected).enumerate() {
                assert_eq!(a, e, "RVA {rva:#x}, vector {index}, word {at}");
            }
            seen += 1;
        }
    }
    assert_eq!(seen, CAPTURED.len());
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn render_matches_original() {
    for rva in METHODS {
        let inputs = vectors(rva);
        for batch in inputs.chunks(100) {
            compare_abi("Ngi32.dll", rva, MEMORY, "ngirender", batch, run);
        }
    }
}
