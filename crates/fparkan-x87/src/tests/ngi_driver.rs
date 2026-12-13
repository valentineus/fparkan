//! Ngi32.dll Direct3D driver enumeration and selection (0x49d0..0x5640).
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//!
//! `launch_replay_matches_capture` replays the launch of the original on this
//! machine (CDB script tools/oracle/render-init/launch.cdb, Ngi32 at base
//! 0x02600000): the callback arguments DirectDraw and Direct3D passed to
//! 0x4c70, 0x5040 and 0x51d0 are the ENUMDRV/ENUMDEV/ENUMMODE lines of the
//! log, the heap returns the captured addresses for the blocks that survive,
//! and the services.dll 0x1040 call sequence runs. The record, its mode
//! nodes, the mode array and the enumeration globals are compared word for
//! word, pointer words included, with the memory dump taken after the
//! renderer constructor, and the COM and heap calls for the first driver are
//! compared in order with the sequence read from the ASM of 0x4c70, 0x5040,
//! 0x51d0 and 0x5280.
//!
//! The comparison is partly circular. Independent evidence (the input comes
//! from the log lines, the value is computed or copied by the port):
//! - record +0x00..+0x10 GUID, +0x18 description and +0x40 name (ENUMDRV),
//!   +0x68 device name and +0x418..+0x504 device descriptor (ENUMDEV), +0x414
//!   monitor;
//! - pointer words: +0x10, +0x14 (T&L GUID inside the record), +0x514 head,
//!   +0x518 next, the node links +0x80 and the heap blocks that survive;
//! - +0x504 hardware flag, +0x510 mode count;
//! - mode nodes +0x00..+0x7c (ENUMMODE) and the mode array width, height and
//!   bit depth.
//!
//! Computed by the port from inputs reconstructed from the record: +0x508
//! (from DDCAPS dwCaps2), +0x50c = 1 (from the assumed vendor/device), node
//! +0x7c and the mode array memory word (from +0x410). They check the
//! arithmetic on those inputs, not the inputs.
//!
//! Matching by construction (the mock answers with the expected words, so
//! only their offsets in the record are proven): +0x90..+0x290 szDescription,
//! +0x290 dwWHQLLevel, +0x294..+0x410 DDCAPS and +0x410 video memory.
//!
//! Answers the log does not contain are reconstructed from what the original
//! stored (each derivation is next to the value below):
//! - GetCaps: DDCAPS = record +0x294..+0x410 (the HW path passes rec+0x294
//!   as the driver caps and stores nothing else there);
//! - GetDisplayMode: 3440x1440x32 from SM_CXSCREEN/SM_CYSCREEN/BITSPIXEL;
//! - GetAvailableVidMem dwTotal: record +0x410 minus 3440*1440*4 = 0xc0000000;
//!   dwFree is never read and is 0;
//! - GetDeviceIdentifier: szDescription = record +0x90, dwWHQLLevel = +0x290.
//!   The vendor and device ids are not stored; record +0x50c = 1 and zero
//!   chip bytes only prove the pair is none of the special ones. 0x1002/0x6981
//!   (Radeon Pro WX 3200 in the public PCI id list) is an assumption;
//! - the second driver (\\.\DISPLAY8) got every answer of the primary: the
//!   original freed its record as a duplicate (count 1, while ENUMDEV and
//!   ENUMMODE lines show it got a T&L device and 20 modes), which requires
//!   equal mode count, DDCAPS, device desc, +0x410, device name and
//!   description;
//! - DirectDrawCreateEx/QueryInterface handles are opaque and not stored;
//! - the window services.dll passes is not stored after 0x4b60 (it zeroes
//!   0x3a49c); the renderer's window 0x00560640 from the dump is used.
//!
//! Globals written after the enumeration by the renderer constructor
//! (0x3a460, 0x3a464, 0x3a478, 0x3a480, 0x3a488, 0x3a49c) are not compared
//! with the dump; the constructor stores its own HRESULTs in 0x3a464 many
//! times, and the enumeration leaves the others 0.
//!
//! Branches the replay does not reach are covered only by the synthetic
//! vectors after it: both filters' rejections, the software path
//! (filter 0x5030, 0x53f0, HEL caps, software list), DirectDrawEnumerateA,
//! GetActiveWindow, every error HRESULT and the operator new failures, a
//! kept second hardware record, the 4 MB texture clamp, every vendor class
//! of 0x5280, the index range checks and default index of the exports,
//! 0x49d0 and the faults after it (stale count). Not covered by any vector:
//! the NULL re-tests of 0x3a480 after a failed QueryInterface or
//! GetAvailableVidMem (0x4ce3, 0x4d41; the pointer was dereferenced just
//! before) and the GeForce test after 0x5362 (always skipped).

use std::collections::{BTreeSet, VecDeque};

use crate::{
    ngi32::{
        driver::{
            device_identifier_5280, enum_device_5040, enum_driver_4c70, enum_driver_a_53f0,
            enum_mode_51d0, free_drivers_49d0, get_3d_render_5640, get_d3d_driver_amount_4b60,
            get_d3d_driver_caps_5460, get_d3d_video_mode_list_4a80, get_max_texture_size_55e0,
            hardware_filter_4bd0, select_d3d_driver_5410, software_filter_5030, Caps, DeviceDesc,
            DriverCom, Drivers, EnumDevice, EnumDriverA, EnumDriverEx, EnumMode, Heap, Identifier,
            SurfaceDesc, ENUM_DEVICE, ENUM_DRIVER, ENUM_DRIVER_A, ENUM_MODE, HAL_DEVICE,
            HARDWARE_FILTER, IID_DIRECT3D7, IID_DIRECT_DRAW7, SOFTWARE_FILTER, TNL_HAL_DEVICE,
        },
        render::Globals,
    },
    X87Stack,
};

const EMPTY: X87Stack = X87Stack {
    status: 0,
    tags: 0xffff,
    st: [[0; 10]; 8],
};

const DRAW: u32 = 0xdd00_0000;
const D3D: u32 = 0xd3d0_0000;
const RGB_DEVICE: [u32; 4] = [0xa466_5c60, 0x11cf_2673, 0xaa00_1aa3, 0x5633_b900];
const FAIL: u32 = 0x8000_4005;
// Desktop mode on this machine: SM_CXSCREEN 3440, SM_CYSCREEN 1440, BITSPIXEL 32.
const DESKTOP: (u32, u32, u32) = (3440, 1440, 32);
const DESKTOP_BYTES: u32 = DESKTOP.0 * DESKTOP.1 * (DESKTOP.2 / 8);
// The window of the renderer in the dump (0x3a49c), standing in for the
// services.dll argument, which the original does not keep.
const WINDOW: u32 = 0x0056_0640;

/// One DirectDraw driver as the fake DirectDraw reports it.
#[derive(Clone)]
struct Adapter {
    guid: u32,
    guid_data: [u32; 4],
    description: Vec<u8>,
    name: Vec<u8>,
    monitor: u32,
    create: u32,
    query: u32,
    vid_mem: u32,
    total: u32,
    display: SurfaceDesc,
    caps: Caps,
    hel: Caps,
    ident: Identifier,
    ident_hr: u32,
    devices: Vec<(Vec<u8>, Vec<u8>, DeviceDesc)>,
    modes: Vec<SurfaceDesc>,
}

fn display_mode(width: u32, height: u32, bpp: u32) -> SurfaceDesc {
    let mut desc = [0; 0x1f];
    desc[0] = 0x7c;
    desc[2] = height;
    desc[3] = width;
    desc[0x54 / 4] = bpp;
    desc
}

impl Adapter {
    /// A driver with the answers reconstructed from the capture.
    fn captured(guid: u32, guid_data: [u32; 4], description: &[u8], name: &[u8]) -> Self {
        // GetCaps answer: the DDCAPS the original kept at record +0x294.
        let caps: Caps = RECORD[0x294 / 4..0x294 / 4 + 0x5f].try_into().unwrap();
        // GetDeviceIdentifier answer: description and WHQL level from the
        // record; vendor/device not captured (see the module comment).
        let mut ident: Identifier = [0; 0x10c];
        ident[0x200 / 4..0x200 / 4 + 0x80].copy_from_slice(&RECORD[0x90 / 4..0x290 / 4]);
        ident[0x408 / 4] = 0x1002;
        ident[0x40c / 4] = 0x6981;
        ident[0x428 / 4] = RECORD[0x290 / 4];
        Adapter {
            guid,
            guid_data,
            description: description.to_vec(),
            name: name.to_vec(),
            monitor: 0,
            create: 0,
            query: 0,
            vid_mem: 0,
            // GetAvailableVidMem dwTotal: record +0x410 minus the desktop bytes.
            total: RECORD[0x410 / 4].wrapping_sub(DESKTOP_BYTES),
            display: display_mode(DESKTOP.0, DESKTOP.1, DESKTOP.2),
            caps,
            hel: [0; 0x5f],
            ident,
            ident_hr: 0,
            devices: vec![
                (RGB_DESCRIPTION.to_vec(), RGB_NAME.to_vec(), RGB_DESC),
                (HAL_DESCRIPTION.to_vec(), HAL_NAME.to_vec(), HAL_DESC),
                (TNL_DESCRIPTION.to_vec(), TNL_NAME.to_vec(), TNL_DESC),
            ],
            modes: MODES.to_vec(),
        }
    }

    fn primary() -> Self {
        Self::captured(0, [0; 4], DRIVER0_DESCRIPTION, DRIVER0_NAME)
    }

    fn display8() -> Self {
        let mut adapter = Self::captured(
            DRIVER1_GUID,
            DRIVER1_GUID_DATA,
            DRIVER1_DESCRIPTION,
            DRIVER1_NAME,
        );
        adapter.monitor = DRIVER1_MONITOR;
        adapter
    }
}

/// Fake DirectDraw, Direct3D, Win32 and CRT heap. Logs each call.
struct Mock {
    adapters: Vec<Adapter>,
    active_window: u32,
    /// Scripted operator new answers; `None` or an empty queue gives a fresh address.
    blocks: VecDeque<Option<u32>>,
    fresh: u32,
    log: Vec<String>,
}

impl Mock {
    fn new(adapters: Vec<Adapter>) -> Self {
        Mock {
            adapters,
            active_window: 0x0007_0001,
            blocks: VecDeque::new(),
            fresh: 0x0a00_0000,
            log: Vec::new(),
        }
    }

    fn adapter(&self, handle: u32) -> &Adapter {
        &self.adapters[(handle & 0xff) as usize]
    }

    fn calls(&self, prefix: &str) -> Vec<&str> {
        self.log
            .iter()
            .filter(|s| s.starts_with(prefix))
            .map(String::as_str)
            .collect()
    }
}

impl DriverCom for Mock {
    fn get_active_window(&mut self) -> u32 {
        self.log.push("GetActiveWindow".into());
        self.active_window
    }

    fn direct_draw_enumerate_ex(
        &mut self,
        callback: u32,
        context: u32,
        flags: u32,
        each: &mut EnumDriverEx<'_, Self>,
    ) -> u32 {
        self.log.push(format!(
            "DirectDrawEnumerateExA {callback:#x} {context:#x} {flags}"
        ));
        for k in 0..self.adapters.len() {
            let a = self.adapters[k].clone();
            let go = each(
                self,
                a.guid,
                &a.guid_data,
                &a.description,
                &a.name,
                context,
                a.monitor,
            );
            if go == 0 {
                break;
            }
        }
        0
    }

    fn direct_draw_enumerate(
        &mut self,
        callback: u32,
        context: u32,
        each: &mut EnumDriverA<'_, Self>,
    ) -> u32 {
        self.log
            .push(format!("DirectDrawEnumerateA {callback:#x} {context:#x}"));
        for k in 0..self.adapters.len() {
            let a = self.adapters[k].clone();
            if each(self, a.guid, &a.guid_data, &a.description, &a.name, context) == 0 {
                break;
            }
        }
        0
    }

    fn direct_draw_create_ex(
        &mut self,
        guid: u32,
        out: &mut u32,
        iid: &[u32; 4],
        outer: u32,
    ) -> u32 {
        assert_eq!((*iid, outer), (IID_DIRECT_DRAW7, 0));
        let k = self.adapters.iter().position(|a| a.guid == guid).unwrap();
        self.log.push(format!("DirectDrawCreateEx {guid:#x}"));
        let hr = self.adapters[k].create;
        if (hr as i32) >= 0 {
            *out = DRAW + k as u32;
        }
        hr
    }

    fn draw_query_interface(&mut self, draw: u32, iid: &[u32; 4], out: &mut u32) -> u32 {
        assert_eq!(*iid, IID_DIRECT3D7);
        self.log.push(format!("QueryInterface {draw:#x}"));
        let hr = self.adapter(draw).query;
        if (hr as i32) >= 0 {
            *out = D3D + (draw & 0xff);
        }
        hr
    }

    fn draw_release(&mut self, draw: u32) -> u32 {
        self.log.push(format!("Release {draw:#x}"));
        0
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
        assert_eq!((flags, desc.is_none(), callback), (0, true, ENUM_MODE));
        self.log
            .push(format!("EnumDisplayModes {draw:#x} {context:#x}"));
        for mode in self.adapter(draw).modes.clone() {
            if each(self, &mode, context) == 0 {
                break;
            }
        }
        0
    }

    fn draw_get_caps(
        &mut self,
        draw: u32,
        driver: Option<&mut Caps>,
        hel: Option<&mut Caps>,
    ) -> u32 {
        self.log.push(format!(
            "GetCaps {draw:#x} {} {}",
            driver.is_some(),
            hel.is_some()
        ));
        let a = self.adapter(draw).clone();
        if let Some(caps) = driver {
            assert_eq!(caps[0], 0x17c);
            *caps = a.caps;
        }
        if let Some(caps) = hel {
            assert_eq!(caps[0], 0x17c);
            *caps = a.hel;
        }
        0
    }

    fn draw_get_display_mode(&mut self, draw: u32, desc: &mut SurfaceDesc) -> u32 {
        assert_eq!(*desc, display_mode(0, 0, 0));
        self.log.push(format!("GetDisplayMode {draw:#x}"));
        *desc = self.adapter(draw).display;
        0
    }

    fn draw_get_available_vid_mem(
        &mut self,
        draw: u32,
        caps: &[u32; 4],
        total: &mut u32,
        free: &mut u32,
    ) -> u32 {
        assert_eq!(*caps, [0x1000_5000, 0, 0, 0]);
        self.log.push(format!("GetAvailableVidMem {draw:#x}"));
        let a = self.adapter(draw);
        if (a.vid_mem as i32) >= 0 {
            *total = a.total;
            *free = 0;
        }
        a.vid_mem
    }

    fn draw_get_device_identifier(&mut self, draw: u32, ident: &mut Identifier, flags: u32) -> u32 {
        assert!(ident.iter().all(|&w| w == 0));
        self.log
            .push(format!("GetDeviceIdentifier {draw:#x} {flags}"));
        let a = self.adapter(draw);
        *ident = a.ident;
        a.ident_hr
    }

    fn d3d_enum_devices(
        &mut self,
        d3d: u32,
        callback: u32,
        context: u32,
        each: &mut EnumDevice<'_, Self>,
    ) -> u32 {
        assert_eq!(callback, ENUM_DEVICE);
        self.log.push(format!("EnumDevices {d3d:#x} {context:#x}"));
        for (description, name, desc) in self.adapter(d3d).devices.clone() {
            if each(self, &description, &name, &desc, context) == 0 {
                break;
            }
        }
        0
    }

    fn d3d_release(&mut self, d3d: u32) -> u32 {
        self.log.push(format!("Release {d3d:#x}"));
        0
    }

    fn operator_new(&mut self, size: u32) -> u32 {
        let block = match self.blocks.pop_front() {
            Some(Some(block)) => block,
            _ => {
                self.fresh += 0x1000;
                self.fresh
            }
        };
        self.log.push(format!("new {size:#x} {block:#x}"));
        block
    }

    fn operator_delete(&mut self, block: u32) {
        self.log.push(format!("delete {block:#x}"));
    }
}

fn new_globals() -> Globals {
    Globals {
        hresult: 0,
        driver_ptr: 0,
        draw: 0,
        device: 0,
        window: 0,
    }
}

fn entry_points() -> Drivers {
    // ==DDRAW_FNPTRS: DirectDrawCreateEx, DirectDrawEnumerateA,
    // DirectDrawEnumerateExA as DllMain 0x2d70 stored them.
    Drivers {
        create_ex: 0x7304_0220,
        enumerate: 0x7304_0350,
        enumerate_ex: 0x7304_0390,
        ..Drivers::default()
    }
}

fn words(heap: &Heap, at: u32, count: u32) -> Vec<u32> {
    (0..count).map(|k| heap.word(at + k * 4, 0)).collect()
}

fn bytes(heap: &Heap, at: u32, count: u32) -> Vec<u8> {
    (0..count).map(|k| heap.byte(at + k, 0)).collect()
}

#[test]
fn launch_replay_matches_capture() {
    let mut globals = new_globals();
    let mut drivers = entry_points();
    let mut heap = Heap::default();
    let mut com = Mock::new(vec![Adapter::primary(), Adapter::display8()]);
    // Allocation order: primary record, 20 HAL nodes (freed when T&L
    // replaces HAL), 20 T&L nodes; DISPLAY8 record and its 40 nodes (freed
    // as a duplicate); the niGetD3DVideoModeList array.
    com.blocks.push_back(Some(RECORD_AT));
    com.blocks.extend(std::iter::repeat_n(None, 20));
    com.blocks.extend(NODES.iter().map(|&(at, _)| Some(at)));
    com.blocks.extend(std::iter::repeat_n(None, 41));
    com.blocks.push_back(Some(MODE_ARRAY_AT));

    // services.dll 0x10b9: no renderer exists yet.
    assert_eq!(get_3d_render_5640(&drivers, |_| unreachable!()), 0);
    // services.dll 0x10e4
    let n = get_d3d_driver_amount_4b60(&mut globals, &mut drivers, &mut heap, &mut com, WINDOW);
    assert_eq!(n, 1);
    for i in 0..n as i32 {
        // services.dll 0x1105, 0x115c, 0x117a, 0x120d
        assert_eq!(
            select_d3d_driver_5410(&mut drivers, &heap, i),
            RECORD_AT + 0x90
        );
        let mut x87 = EMPTY;
        let caps = get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, i);
        assert_eq!(caps, 0x0056_9400);
        let mut whql = 0;
        let size = get_max_texture_size_55e0(&mut drivers, &heap, i, Some(&mut whql));
        assert_eq!((size, whql), (0x4000, 1));
        let mut list = 0;
        let count = get_d3d_video_mode_list_4a80(&mut drivers, &mut heap, &mut com, 0, &mut list);
        assert_eq!((count, list), (20, MODE_ARRAY_AT));
    }
    // services.dll 0x4e38: the chosen driver.
    assert_eq!(
        select_d3d_driver_5410(&mut drivers, &heap, 0),
        RECORD_AT + 0x90
    );
    assert!(com.blocks.is_empty());

    // Heap: exactly the captured survivors.
    let live: BTreeSet<u32> = heap.blocks.keys().copied().collect();
    let mut expected: BTreeSet<u32> = NODES.iter().map(|&(at, _)| at).collect();
    expected.extend([RECORD_AT, MODE_ARRAY_AT]);
    assert_eq!(live, expected);
    assert_eq!(words(&heap, RECORD_AT, 0x147), RECORD[..0x147]);
    for &(at, node) in &NODES {
        assert_eq!(words(&heap, at, 0x21), node, "mode node {at:#x}");
    }
    assert_eq!(words(&heap, MODE_ARRAY_AT, 0x50), MODE_ARRAY);
    // DEVGUID: +0x14 points at the T&L HAL GUID inside the record.
    assert_eq!(heap.word(RECORD_AT + 0x14, 0), RECORD_AT + 0x4dc);

    // .data words of the enumeration.
    let global = |rva: u32| GLOBALS[((rva - 0x3a460) / 4) as usize];
    assert_eq!(
        u32::from_le_bytes([drivers.chips[0], drivers.chips[1], drivers.chips[2], 0]),
        global(0x3a468) & 0x00ff_ffff
    );
    assert_eq!(drivers.software, global(0x3a470));
    assert_eq!(drivers.hardware, global(0x3a474));
    assert_eq!(drivers.count as u32, global(0x3a47c));
    assert_eq!(drivers.filter, global(0x3a484));
    assert_eq!(drivers.modes, global(0x3a498));
    // ==SELECTED_INDEX 0, ==USEFIRSTCARD 1.
    assert_eq!((drivers.selected, drivers.use_first_card), (0, 1));
    assert_eq!(
        (globals.draw, globals.window, globals.driver_ptr),
        (0, 0, 0)
    );

    // Every COM and heap call for the primary driver, in the order of the
    // ASM of 0x4b60, 0x4c70, 0x5040, 0x51d0 and 0x5280.
    let record = format!("{RECORD_AT:#x}");
    let hal_nodes: Vec<u32> = (1..=20).map(|k| 0x0a00_0000 + k * 0x1000).collect();
    let mut expected = vec![
        // 0x4b9f: DirectDrawEnumerateExA(0x4c70, NULL, 5)
        "DirectDrawEnumerateExA 0x10004c70 0x0 5".to_string(),
        // 0x4cb6: DirectDrawCreateEx(NULL, 0x3a480, IID_IDirectDraw7, NULL)
        "DirectDrawCreateEx 0x0".into(),
        // 0x4cd6: IDirectDraw7::QueryInterface(IID_IDirect3D7)
        "QueryInterface 0xdd000000".into(),
        // 0x4d33: IDirectDraw7::GetAvailableVidMem
        "GetAvailableVidMem 0xdd000000".into(),
        // 0x4d87: IDirectDraw7::GetDisplayMode
        "GetDisplayMode 0xdd000000".into(),
        // 0x4dad: operator new(0x51c), the record
        format!("new 0x51c {record}"),
        // 0x4e50: IDirectDraw7::GetCaps(rec+0x294, NULL) on the HW path
        "GetCaps 0xdd000000 true false".into(),
        // 0x4e88: IDirect3D7::EnumDevices(0x5040, rec)
        format!("EnumDevices 0xd3d00000 {record}"),
    ];
    // RGB: 0x4bd0 rejects it at 0x507a, no call. HAL: the node list is
    // empty (0x50fe skips 0x5109), 0x5125 EnumDisplayModes, 0x5229 one node
    // per mode.
    expected.push(format!("EnumDisplayModes 0xdd000000 {record}"));
    expected.extend(hal_nodes.iter().map(|at| format!("new 0x84 {at:#x}")));
    // T&L: +0x14 is the HAL GUID (0x5099 not taken), 0x5109 frees the HAL
    // nodes in list order, then 0x5125 and 0x5229 again.
    expected.extend(hal_nodes.iter().map(|at| format!("delete {at:#x}")));
    expected.push(format!("EnumDisplayModes 0xdd000000 {record}"));
    expected.extend(NODES.iter().map(|(at, _)| format!("new 0x84 {at:#x}")));
    expected.extend([
        // 0x4e9f: 0x5280 before the duplicate scan (host identifier, guid NULL)
        "GetDeviceIdentifier 0xdd000000 1".into(),
        // 0x4eba: the hardware list is empty; 0x4fe2: 0x5280 after linking
        "GetDeviceIdentifier 0xdd000000 1".into(),
        // 0x5002: IDirect3D7::Release; 0x5015: IDirectDraw7::Release
        "Release 0xd3d00000".into(),
        "Release 0xdd000000".into(),
    ]);
    assert_eq!(com.log[..expected.len()], expected);
    assert_eq!(com.log[expected.len()], "DirectDrawCreateEx 0x1af928");

    // Call order: host identifier twice for the kept primary, device
    // identifier once for the duplicate.
    assert_eq!(
        com.calls("GetDeviceIdentifier"),
        [
            "GetDeviceIdentifier 0xdd000000 1",
            "GetDeviceIdentifier 0xdd000000 1",
            "GetDeviceIdentifier 0xdd000001 0"
        ]
    );
    assert_eq!(com.calls("EnumDisplayModes").len(), 4);
    assert_eq!(
        com.calls("GetCaps"),
        [
            "GetCaps 0xdd000000 true false",
            "GetCaps 0xdd000001 true false"
        ]
    );
    assert_eq!(com.calls("Release").len(), 4);
    assert_eq!(com.calls("new").len(), 83);
    // 40 HAL nodes, the 20 DISPLAY8 T&L nodes and its record, NULL array.
    assert_eq!(com.calls("delete").len(), 62);
}

#[test]
fn software_filter_reads_only_hardware_rasterization() {
    let mut desc = RGB_DESC;
    assert_eq!(software_filter_5030(&desc), 1);
    desc[0] = 0x0008_0000;
    assert_eq!(software_filter_5030(&desc), 0);
    desc[0] = 0xfff7_ffff;
    assert_eq!(software_filter_5030(&desc), 1);
}

#[test]
fn hardware_filter_every_rejection() {
    assert_eq!(hardware_filter_4bd0(&HAL_DESC), 1);
    assert_eq!(hardware_filter_4bd0(&TNL_DESC), 1);
    assert_eq!(hardware_filter_4bd0(&RGB_DESC), 0);
    let guid = 0xc4 / 4;
    let mut desc = HAL_DESC;
    desc[0] &= !0x8_0000;
    assert_eq!(hardware_filter_4bd0(&desc), 0);
    let mut desc = HAL_DESC;
    desc[guid..guid + 4].copy_from_slice(&RGB_DEVICE);
    assert_eq!(hardware_filter_4bd0(&desc), 0);
    // No Z-buffer depth: rejected unless ZBUFFERLESSHSR.
    let mut desc = HAL_DESC;
    desc[0x78 / 4] = 0xf8ff;
    assert_eq!(hardware_filter_4bd0(&desc), 0);
    desc[0x44 / 4] |= 0x8000;
    assert_eq!(hardware_filter_4bd0(&desc), 1);
    for (offset, value, accepted) in [
        (0x84, 0xff, 0),
        (0x84, 0, 1),
        (0x84, 0x100, 1),
        (0x88, 1, 0),
        (0x88, 0, 1),
    ] {
        let mut desc = HAL_DESC;
        desc[offset / 4] = value;
        assert_eq!(
            hardware_filter_4bd0(&desc),
            accepted,
            "{offset:#x}={value:#x}"
        );
    }
    let mut desc = HAL_DESC;
    desc[0x5c / 4] &= !1;
    assert_eq!(hardware_filter_4bd0(&desc), 0);
    desc[0x5c / 4] = 1;
    assert_eq!(hardware_filter_4bd0(&desc), 0);
    desc[0x5c / 4] = 0xffff_ff05;
    assert_eq!(hardware_filter_4bd0(&desc), 1);
}

const REC: u32 = 0x0100_0000;

fn put(heap: &mut Heap, at: u32, size: u32, fields: &[(u32, u32)]) {
    heap.blocks.insert(at, vec![0; (size / 4) as usize]);
    for &(offset, value) in fields {
        heap.set_word(at + offset, value, 0);
    }
}

#[test]
fn mode_callback_depth_checks_and_append() {
    let mut heap = Heap::default();
    let mut com = Mock::new(Vec::new());
    for (depths, bpp, added) in [
        (0x0000, 32, false),
        (0x0100, 32, true),
        (0x0000, 24, false),
        (0x0200, 24, true),
        (0x0000, 16, false),
        (0x0400, 16, true),
        (0x0f00, 8, false),
        (0x0000, 15, true),
    ] {
        put(&mut heap, REC, 0x51c, &[(0x48c, depths)]);
        let mode = display_mode(640, 480, bpp);
        assert_eq!(enum_mode_51d0(&mut heap, &mut com, &mode, REC), 1);
        let head = heap.word(REC + 0x514, 0);
        assert_eq!(head != 0, added, "depths {depths:#x} bpp {bpp}");
        if added {
            let mut node = mode.to_vec();
            node.extend([0, 0]);
            assert_eq!(words(&heap, head, 0x21), node);
            heap.blocks.remove(&head);
        }
    }
    // Appends at the tail, in callback order.
    put(&mut heap, REC, 0x51c, &[(0x48c, 0x100)]);
    com.blocks
        .extend([Some(0x0200_0000), Some(0x0200_1000), Some(0x0200_2000)]);
    for width in [640, 800, 1024] {
        assert_eq!(
            enum_mode_51d0(&mut heap, &mut com, &display_mode(width, 480, 32), REC),
            1
        );
    }
    assert_eq!(heap.word(REC + 0x514, 0), 0x0200_0000);
    assert_eq!(heap.word(0x0200_0000 + 0x80, 0), 0x0200_1000);
    assert_eq!(heap.word(0x0200_1000 + 0x80, 0), 0x0200_2000);
    assert_eq!(heap.word(0x0200_2000 + 0xc, 0), 1024);
    assert_eq!(heap.word(0x0200_2000 + 0x80, 0), 0);
    // operator new failure cancels EnumDisplayModes.
    com.blocks.push_back(Some(0));
    assert_eq!(
        enum_mode_51d0(&mut heap, &mut com, &display_mode(1, 1, 32), REC),
        0
    );
    assert_eq!(heap.word(0x0200_2000 + 0x80, 0), 0);
}

fn identify(vendor: u32, device: u32, guid: u32) -> (u32, [u8; 3], Mock) {
    let mut globals = new_globals();
    let mut drivers = Drivers::default();
    let mut heap = Heap::default();
    let mut adapter = Adapter::primary();
    adapter.ident[0x408 / 4] = vendor;
    adapter.ident[0x40c / 4] = device;
    let mut com = Mock::new(vec![adapter]);
    globals.draw = DRAW;
    put(&mut heap, REC, 0x51c, &[]);
    device_identifier_5280(&mut globals, &mut drivers, &mut heap, &mut com, guid, REC);
    (heap.word(REC + 0x50c, 0), drivers.chips, com)
}

#[test]
fn identifier_vendor_classes() {
    for (vendor, device, class, chips) in [
        (0x12d2, 0x18, 2, [0, 0, 0]),
        (0x12d2, 0x19, 2, [0, 0, 0]),
        (0x12d2, 0x20, 1, [0, 0, 0]),
        (0x10de, 0x20, 4, [0, 0, 0]),
        (0x10de, 0x27, 1, [0, 0, 0]),
        (0x10de, 0x00, 1, [0, 0, 0]),
        (0x10de, 0x28, 8, [0, 0, 0]),
        (0x10de, 0xff, 8, [0, 0, 0]),
        (0x10de, 0x100, 0x10, [0, 0, 0]),
        (0x10de, 0x103, 0x10, [0, 0, 0]),
        (0x10de, 0x104, 1, [0, 0, 0]),
        (0x121a, 5, 0x20, [1, 0, 0]),
        (0x121a, 3, 0x20, [0, 1, 0]),
        (0x121a, 4, 0x20, [0, 0, 0]),
        (0x1002, 0x4750, 1, [0, 0, 1]),
        (0x1002, 0x4751, 1, [0, 0, 0]),
        (0x8086, 5, 1, [0, 0, 0]),
    ] {
        let (got, flags, _) = identify(vendor, device, 0);
        assert_eq!((got, flags), (class, chips), "{vendor:#x}:{device:#x}");
    }
    let (_, _, com) = identify(0x1002, 0x6981, 0x1234);
    assert_eq!(com.log, ["GetDeviceIdentifier 0xdd000000 0"]);
}

#[test]
fn identifier_failure_keeps_zeroed_buffer() {
    let mut globals = new_globals();
    let mut drivers = Drivers::default();
    let mut heap = Heap::default();
    let mut adapter = Adapter::primary();
    adapter.ident = [0; 0x10c];
    adapter.ident_hr = FAIL;
    let mut com = Mock::new(vec![adapter]);
    globals.draw = DRAW;
    put(
        &mut heap,
        REC,
        0x51c,
        &[(0x90, 0x4141_4141), (0x290, 9), (0x50c, 0x20)],
    );
    device_identifier_5280(&mut globals, &mut drivers, &mut heap, &mut com, 0, REC);
    assert_eq!(globals.hresult, FAIL);
    assert_eq!(heap.word(REC + 0x90, 0), 0);
    assert_eq!(heap.word(REC + 0x290, 0), 0);
    assert_eq!(heap.word(REC + 0x50c, 0), 1);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x52a0")]
fn identifier_null_draw() {
    let mut heap = Heap::default();
    put(&mut heap, REC, 0x51c, &[]);
    device_identifier_5280(
        &mut new_globals(),
        &mut Drivers::default(),
        &mut heap,
        &mut Mock::new(Vec::new()),
        0,
        REC,
    );
}

/// Runs 0x5040 on a fresh record of adapter 0.
fn offer(heap: &mut Heap, com: &mut Mock, filter: u32, name: &[u8], desc: &DeviceDesc) -> u32 {
    let mut globals = new_globals();
    globals.draw = DRAW;
    let mut drivers = Drivers {
        filter,
        ..Drivers::default()
    };
    enum_device_5040(&mut globals, &mut drivers, heap, com, b"", name, desc, REC)
}

#[test]
fn device_callback_software_device_rules() {
    let mut com = Mock::new(vec![Adapter::primary()]);
    let mut heap = Heap::default();
    // A software device on a record that already has modes is skipped.
    put(&mut heap, REC, 0x51c, &[(0x510, 3)]);
    assert_eq!(offer(&mut heap, &mut com, 0, RGB_NAME, &RGB_DESC), 1);
    assert_eq!(heap.word(REC + 0x14, 0), 0);
    // ... and so is one on a secondary driver (+0x10 != 0).
    put(&mut heap, REC, 0x51c, &[(0x10, REC)]);
    assert_eq!(offer(&mut heap, &mut com, 0, RGB_NAME, &RGB_DESC), 1);
    assert_eq!(heap.word(REC + 0x14, 0), 0);
    assert!(com.log.is_empty());
    // On the primary with no filter it is taken; RGB renders 16/24/32.
    put(&mut heap, REC, 0x51c, &[(0x410, 0x0100_0000)]);
    assert_eq!(offer(&mut heap, &mut com, 0, RGB_NAME, &RGB_DESC), 1);
    assert_eq!(heap.word(REC + 0x504, 0), 0);
    assert_eq!(heap.word(REC + 0x14, 0), REC + 0x4dc);
    assert_eq!(words(&heap, REC + 0x418, 0x3b), RGB_DESC);
    assert_eq!(heap.word(REC + 0x510, 0), 20);
    assert_eq!(com.log[0], "EnumDisplayModes 0xdd000000 0x1000000");
    // The software filter takes it as well, the hardware filter does not.
    put(&mut heap, REC, 0x51c, &[]);
    assert_eq!(
        offer(&mut heap, &mut com, SOFTWARE_FILTER, RGB_NAME, &RGB_DESC),
        1
    );
    assert_eq!(heap.word(REC + 0x14, 0), REC + 0x4dc);
    put(&mut heap, REC, 0x51c, &[]);
    assert_eq!(
        offer(&mut heap, &mut com, SOFTWARE_FILTER, HAL_NAME, &HAL_DESC),
        1
    );
    assert_eq!(heap.word(REC + 0x14, 0), 0);
    assert_eq!(
        offer(&mut heap, &mut com, HARDWARE_FILTER, RGB_NAME, &RGB_DESC),
        1
    );
    assert_eq!(heap.word(REC + 0x14, 0), 0);
}

#[test]
fn device_callback_keeps_tnl_over_hal() {
    let mut com = Mock::new(vec![Adapter::primary()]);
    let mut heap = Heap::default();
    put(&mut heap, REC, 0x51c, &[(0x410, 0x0800_0000)]);
    assert_eq!(
        offer(&mut heap, &mut com, HARDWARE_FILTER, TNL_NAME, &TNL_DESC),
        1
    );
    let first = heap.word(REC + 0x514, 0);
    // HAL after T&L is refused; nothing changes.
    let before = heap.clone();
    assert_eq!(
        offer(&mut heap, &mut com, HARDWARE_FILTER, HAL_NAME, &HAL_DESC),
        1
    );
    assert_eq!(heap, before);
    // T&L after T&L replaces: the old nodes are freed in list order and
    // the shorter name is padded with NUL.
    com.log.clear();
    heap.set_word(REC + 0x68 + 0x24, 0x0058_5858, 0);
    assert_eq!(
        offer(&mut heap, &mut com, HARDWARE_FILTER, b"T&L", &TNL_DESC),
        1
    );
    assert_eq!(com.log[0], format!("delete {first:#x}"));
    assert_eq!(com.calls("delete").len(), 20);
    let mut name = b"T&L".to_vec();
    name.resize(0x28, 0);
    assert_eq!(bytes(&heap, REC + 0x68, 0x28), name);
    // A 40-byte name keeps byte 39 at 0.
    let long = [b'x'; 0x40];
    assert_eq!(
        offer(&mut heap, &mut com, HARDWARE_FILTER, &long, &TNL_DESC),
        1
    );
    let mut name = vec![b'x'; 0x27];
    name.push(0);
    assert_eq!(bytes(&heap, REC + 0x68, 0x28), name);
    // HAL over HAL is taken.
    put(&mut heap, REC, 0x51c, &[]);
    assert_eq!(
        offer(&mut heap, &mut com, HARDWARE_FILTER, HAL_NAME, &HAL_DESC),
        1
    );
    assert_eq!(
        offer(&mut heap, &mut com, HARDWARE_FILTER, b"again", &HAL_DESC),
        1
    );
    assert_eq!(bytes(&heap, REC + 0x68, 5), b"again");
}

#[test]
fn device_callback_texture_budget_clamp() {
    let mut adapter = Adapter::primary();
    adapter.modes = vec![
        display_mode(640, 480, 16),
        display_mode(1600, 1200, 32),
        display_mode(512, 512, 16),
    ];
    let mut com = Mock::new(vec![adapter]);
    let mut heap = Heap::default();
    // SEPARATETEXTUREMEMORIES, maxTexWidth 256, no CANRENDERWINDOWED, no 0x200.
    let mut desc = HAL_DESC;
    desc[0] |= 0x4000;
    desc[0x84 / 4] = 0x100;
    desc[0x74 / 4] = 0x500;
    put(&mut heap, REC, 0x51c, &[(0x410, 0x0080_0000), (0x29c, 0)]);
    assert_eq!(
        offer(&mut heap, &mut com, HARDWARE_FILTER, HAL_NAME, &desc),
        1
    );
    let head = heap.word(REC + 0x514, 0);
    let second = heap.word(head + 0x80, 0);
    let third = heap.word(second + 0x80, 0);
    // 640*480*(2*2+2) = 0x1c2000 fits under the 4 MB budget.
    assert_eq!(heap.word(head + 0x7c, 0), 0x40_0000 - 0x1c_2000);
    // 1600*1200*10 does not: +0x7c keeps 0.
    assert_eq!(heap.word(second + 0x7c, 0), 0);
    assert_eq!(heap.word(third + 0x7c, 0), 0x40_0000 - 512 * 512 * 6);
    assert_eq!(heap.word(REC + 0x410, 0), 0x0080_0000);
    assert_eq!(heap.word(REC + 0x510, 0), 3);
    // Any one condition missing keeps the full budget.
    for (offset, value) in [(0x29c, 0x8_0000), (0x29c, 0x200)] {
        put(
            &mut heap,
            REC,
            0x51c,
            &[(0x410, 0x0080_0000), (offset, value)],
        );
        offer(&mut heap, &mut com, HARDWARE_FILTER, HAL_NAME, &desc);
        let head = heap.word(REC + 0x514, 0);
        assert_eq!(heap.word(head + 0x7c, 0), 0x0080_0000 - 0x1c_2000);
    }
    let mut wide = desc;
    wide[0x84 / 4] = 0x200;
    let mut separate = desc;
    separate[0] &= !0x4000;
    for desc in [wide, separate] {
        put(&mut heap, REC, 0x51c, &[(0x410, 0x0080_0000)]);
        offer(&mut heap, &mut com, HARDWARE_FILTER, HAL_NAME, &desc);
        let head = heap.word(REC + 0x514, 0);
        assert_eq!(heap.word(head + 0x7c, 0), 0x0080_0000 - 0x1c_2000);
    }
    put(&mut heap, REC, 0x51c, &[(0x410, 0x40_0000)]);
    offer(&mut heap, &mut com, HARDWARE_FILTER, HAL_NAME, &desc);
    let head = heap.word(REC + 0x514, 0);
    assert_eq!(heap.word(head + 0x7c, 0), 0x40_0000 - 0x1c_2000);
    // ZBUFFERLESSHSR: no Z-buffer bytes.
    let mut zless = desc;
    zless[0x44 / 4] |= 0x8000;
    put(&mut heap, REC, 0x51c, &[(0x410, 0x0080_0000)]);
    offer(&mut heap, &mut com, HARDWARE_FILTER, HAL_NAME, &zless);
    let head = heap.word(REC + 0x514, 0);
    assert_eq!(heap.word(head + 0x7c, 0), 0x40_0000 - 640 * 480 * 4);
    // No modes: +0x510 stays 0.
    com.adapters[0].modes.clear();
    put(&mut heap, REC, 0x51c, &[(0x510, 7)]);
    offer(&mut heap, &mut com, HARDWARE_FILTER, HAL_NAME, &desc);
    assert_eq!(heap.word(REC + 0x510, 0), 0);
    assert_eq!(heap.word(REC + 0x514, 0), 0);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x507a")]
fn device_callback_unknown_filter() {
    let mut heap = Heap::default();
    put(&mut heap, REC, 0x51c, &[]);
    offer(
        &mut heap,
        &mut Mock::new(Vec::new()),
        0x1000_0000,
        b"",
        &HAL_DESC,
    );
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x511a")]
fn device_callback_null_draw() {
    let mut heap = Heap::default();
    put(&mut heap, REC, 0x51c, &[]);
    enum_device_5040(
        &mut new_globals(),
        &mut Drivers::default(),
        &mut heap,
        &mut Mock::new(Vec::new()),
        b"",
        b"",
        &HAL_DESC,
        REC,
    );
}

/// Runs 0x4c70 for adapter `k` of `com` with the hardware filter.
fn enumerate_one(
    drivers: &mut Drivers,
    heap: &mut Heap,
    com: &mut Mock,
    k: usize,
) -> (u32, Globals) {
    let mut globals = new_globals();
    let a = com.adapters[k].clone();
    let result = enum_driver_4c70(
        &mut globals,
        drivers,
        heap,
        com,
        a.guid,
        &a.guid_data,
        &a.description,
        &a.name,
        0x5555,
        a.monitor,
    );
    (result, globals)
}

fn hardware() -> Drivers {
    Drivers {
        filter: HARDWARE_FILTER,
        ..entry_points()
    }
}

#[test]
fn driver_callback_early_returns() {
    let mut heap = Heap::default();
    let mut com = Mock::new(vec![Adapter::display8()]);
    let mut drivers = Drivers {
        filter: SOFTWARE_FILTER,
        ..entry_points()
    };
    assert_eq!(enumerate_one(&mut drivers, &mut heap, &mut com, 0).0, 1);
    let mut drivers = Drivers {
        create_ex: 0,
        ..hardware()
    };
    assert_eq!(enumerate_one(&mut drivers, &mut heap, &mut com, 0).0, 1);
    assert!(com.log.is_empty());
    com.adapters[0].create = FAIL;
    let (result, globals) = enumerate_one(&mut hardware(), &mut heap, &mut com, 0);
    assert_eq!((result, globals.draw), (1, 0));
    assert_eq!(com.log, ["DirectDrawCreateEx 0x1af928"]);
    assert!(heap.blocks.is_empty());
}

#[test]
fn driver_callback_query_interface_failure() {
    let mut heap = Heap::default();
    let mut adapter = Adapter::primary();
    adapter.query = FAIL;
    let mut com = Mock::new(vec![adapter]);
    let (result, globals) = enumerate_one(&mut hardware(), &mut heap, &mut com, 0);
    assert_eq!((result, globals.draw), (1, 0));
    assert_eq!(
        com.log,
        [
            "DirectDrawCreateEx 0x0",
            "QueryInterface 0xdd000000",
            "Release 0xdd000000"
        ]
    );
}

#[test]
fn driver_callback_vid_mem_failure_leaks_d3d() {
    let mut heap = Heap::default();
    let mut adapter = Adapter::primary();
    adapter.vid_mem = FAIL;
    let mut com = Mock::new(vec![adapter]);
    let (result, globals) = enumerate_one(&mut hardware(), &mut heap, &mut com, 0);
    assert_eq!((result, globals.draw), (1, 0));
    // IDirect3D7 0xd3d00000 is never released.
    assert_eq!(
        com.log,
        [
            "DirectDrawCreateEx 0x0",
            "QueryInterface 0xdd000000",
            "GetAvailableVidMem 0xdd000000",
            "Release 0xdd000000"
        ]
    );
}

#[test]
fn driver_callback_new_failure_stops_enumeration() {
    let mut globals = new_globals();
    let mut drivers = entry_points();
    let mut heap = Heap::default();
    let mut com = Mock::new(vec![Adapter::primary(), Adapter::display8()]);
    com.blocks.push_back(Some(0));
    let n = get_d3d_driver_amount_4b60(&mut globals, &mut drivers, &mut heap, &mut com, 9);
    assert_eq!(n, 0);
    // Neither interface is released; DISPLAY8 is never offered.
    assert_eq!(com.calls("Release").len(), 0);
    assert_eq!(com.calls("DirectDrawCreateEx"), ["DirectDrawCreateEx 0x0"]);
    assert_eq!((globals.draw, drivers.filter, globals.window), (0, 0, 0));
}

#[test]
fn driver_callback_without_device_discards() {
    let mut heap = Heap::default();
    let mut adapter = Adapter::display8();
    adapter.devices.truncate(1);
    let mut com = Mock::new(vec![adapter]);
    let mut drivers = hardware();
    let (result, _) = enumerate_one(&mut drivers, &mut heap, &mut com, 0);
    assert_eq!((result, drivers.count, drivers.hardware), (1, 0, 0));
    assert!(heap.blocks.is_empty());
    assert!(com.calls("GetDeviceIdentifier").is_empty());
    let record = com.calls("new")[0][10..].to_string();
    assert_eq!(com.log.len(), 10);
    assert_eq!(com.log[7], format!("delete {record}"));
    assert_eq!(com.log[8..], ["Release 0xd3d00000", "Release 0xdd000000"]);
}

#[test]
fn driver_callback_keeps_a_different_second_record() {
    let mut heap = Heap::default();
    let mut second = Adapter::display8();
    second.ident[0x200 / 4] = 0x0032_3233;
    second.caps[2] = 0x0008_0000;
    let mut com = Mock::new(vec![Adapter::primary(), second]);
    com.blocks.extend([Some(0x0300_0000)]);
    com.blocks.extend(std::iter::repeat_n(None, 40));
    com.blocks.extend([Some(0x0310_0000)]);
    let mut drivers = hardware();
    assert_eq!(enumerate_one(&mut drivers, &mut heap, &mut com, 0).0, 1);
    assert_eq!(enumerate_one(&mut drivers, &mut heap, &mut com, 1).0, 1);
    assert_eq!((drivers.count, drivers.hardware), (2, 0x0300_0000));
    assert_eq!(heap.word(0x0300_0000 + 0x518, 0), 0x0310_0000);
    let r = 0x0310_0000;
    assert_eq!(words(&heap, r, 4), DRIVER1_GUID_DATA);
    assert_eq!(heap.word(r + 0x10, 0), r);
    assert_eq!(heap.word(r + 0x414, 0), DRIVER1_MONITOR);
    // CANRENDERWINDOWED, but not the primary: +0x508 stays 0.
    assert_eq!(heap.word(r + 0x508, 0), 0);
    assert_eq!(heap.word(0x0300_0000 + 0x508, 0), 1);
    assert_eq!(bytes(&heap, r + 0x40, 12), DRIVER1_NAME);
    assert_eq!(
        com.calls("GetDeviceIdentifier"),
        [
            "GetDeviceIdentifier 0xdd000000 1",
            "GetDeviceIdentifier 0xdd000000 1",
            "GetDeviceIdentifier 0xdd000001 0",
            "GetDeviceIdentifier 0xdd000001 0"
        ]
    );
    // Selecting index 1 walks the list.
    assert_eq!(select_d3d_driver_5410(&mut drivers, &heap, 1), r + 0x90);
    assert_eq!(drivers.selected, 1);
}

#[test]
fn software_path_through_enumerate_a() {
    let mut globals = new_globals();
    let mut heap = Heap::default();
    let mut primary = Adapter::primary();
    primary.hel = primary.caps;
    primary.hel[2] = 0;
    primary.caps = [0xffff_ffff; 0x5f];
    let mut com = Mock::new(vec![primary, Adapter::display8()]);
    let mut drivers = Drivers {
        filter: SOFTWARE_FILTER,
        count: 3,
        ..entry_points()
    };
    let mut results = Vec::new();
    for k in 0..2 {
        let a = com.adapters[k].clone();
        results.push(enum_driver_a_53f0(
            &mut globals,
            &mut drivers,
            &mut heap,
            &mut com,
            a.guid,
            &a.guid_data,
            &a.description,
            &a.name,
            0x7777,
        ));
    }
    assert_eq!(results, [1, 1]);
    // Only the primary: the secondary returns before DirectDrawCreateEx.
    assert_eq!(com.calls("DirectDrawCreateEx").len(), 1);
    assert_eq!(com.calls("GetCaps"), ["GetCaps 0xdd000000 false true"]);
    let r = drivers.software;
    assert_ne!(r, 0);
    assert_eq!((drivers.count, drivers.hardware), (3, 0));
    // RGB is the only device taken; its 32-bit modes are listed.
    assert_eq!(bytes(&heap, r + 0x68, 14), b"RGB Emulation\0");
    assert_eq!(heap.word(r + 0x504, 0), 0);
    assert_eq!(heap.word(r + 0x510, 0), 20);
    assert_eq!(heap.word(r + 0x29c, 0), 0);
    assert_eq!(heap.word(r + 0x508, 0), 0);
    assert_eq!(heap.word(r + 0x414, 0), 0);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x4e7f")]
fn driver_callback_null_d3d() {
    let mut heap = Heap::default();
    let mut com = QueryNull(Mock::new(vec![Adapter::primary()]));
    enum_driver_4c70(
        &mut new_globals(),
        &mut hardware(),
        &mut heap,
        &mut com,
        0,
        &[0; 4],
        b"",
        b"",
        0,
        0,
    );
}

/// Forwards to [`Mock`] but answers QueryInterface with S_OK and NULL.
struct QueryNull(Mock);

impl DriverCom for QueryNull {
    fn get_active_window(&mut self) -> u32 {
        self.0.get_active_window()
    }
    fn direct_draw_enumerate_ex(
        &mut self,
        _: u32,
        _: u32,
        _: u32,
        _: &mut EnumDriverEx<'_, Self>,
    ) -> u32 {
        unreachable!()
    }
    fn direct_draw_enumerate(&mut self, _: u32, _: u32, _: &mut EnumDriverA<'_, Self>) -> u32 {
        unreachable!()
    }
    fn direct_draw_create_ex(
        &mut self,
        guid: u32,
        out: &mut u32,
        iid: &[u32; 4],
        outer: u32,
    ) -> u32 {
        self.0.direct_draw_create_ex(guid, out, iid, outer)
    }
    fn draw_query_interface(&mut self, _: u32, _: &[u32; 4], out: &mut u32) -> u32 {
        *out = 0;
        0
    }
    fn draw_release(&mut self, draw: u32) -> u32 {
        self.0.draw_release(draw)
    }
    fn draw_enum_display_modes(
        &mut self,
        _: u32,
        _: u32,
        _: Option<&SurfaceDesc>,
        _: u32,
        _: u32,
        _: &mut EnumMode<'_, Self>,
    ) -> u32 {
        unreachable!()
    }
    fn draw_get_caps(
        &mut self,
        draw: u32,
        driver: Option<&mut Caps>,
        hel: Option<&mut Caps>,
    ) -> u32 {
        self.0.draw_get_caps(draw, driver, hel)
    }
    fn draw_get_display_mode(&mut self, draw: u32, desc: &mut SurfaceDesc) -> u32 {
        self.0.draw_get_display_mode(draw, desc)
    }
    fn draw_get_available_vid_mem(
        &mut self,
        draw: u32,
        caps: &[u32; 4],
        total: &mut u32,
        free: &mut u32,
    ) -> u32 {
        self.0.draw_get_available_vid_mem(draw, caps, total, free)
    }
    fn draw_get_device_identifier(&mut self, draw: u32, ident: &mut Identifier, flags: u32) -> u32 {
        self.0.draw_get_device_identifier(draw, ident, flags)
    }
    fn d3d_enum_devices(&mut self, _: u32, _: u32, _: u32, _: &mut EnumDevice<'_, Self>) -> u32 {
        unreachable!()
    }
    fn d3d_release(&mut self, d3d: u32) -> u32 {
        self.0.d3d_release(d3d)
    }
    fn operator_new(&mut self, size: u32) -> u32 {
        self.0.operator_new(size)
    }
    fn operator_delete(&mut self, block: u32) {
        self.0.operator_delete(block)
    }
}

#[test]
fn amount_uses_active_window_and_enumerate_a() {
    let mut globals = new_globals();
    globals.draw = 0x4444;
    let mut drivers = Drivers {
        enumerate_ex: 0,
        ..entry_points()
    };
    let mut heap = Heap::default();
    let mut com = Mock::new(vec![Adapter::primary()]);
    let n = get_d3d_driver_amount_4b60(&mut globals, &mut drivers, &mut heap, &mut com, 0);
    assert_eq!(n, 1);
    assert_eq!(com.log[0], "GetActiveWindow");
    assert_eq!(
        com.log[1],
        format!("DirectDrawEnumerateA {ENUM_DRIVER_A:#x} 0x0")
    );
    // 0x53f0 passes hMonitor 0.
    assert_eq!(heap.word(drivers.hardware + 0x414, 0), 0);
    assert_eq!((globals.draw, globals.window, drivers.filter), (0, 0, 0));
}

#[test]
fn amount_skips_enumeration_when_built() {
    let mut globals = new_globals();
    globals.draw = 0x4444;
    globals.window = 0x5555;
    let mut drivers = Drivers {
        hardware: REC,
        count: 7,
        filter: 0x1234,
        ..entry_points()
    };
    let mut heap = Heap::default();
    let mut com = Mock::new(Vec::new());
    let n = get_d3d_driver_amount_4b60(&mut globals, &mut drivers, &mut heap, &mut com, 0x66);
    assert_eq!(n, 7);
    assert!(com.log.is_empty());
    // The renderer's IDirectDraw7 pointer is dropped (original behaviour).
    assert_eq!((globals.draw, globals.window, drivers.filter), (0, 0, 0));
    // No entry point at all: an empty list.
    let mut drivers = Drivers {
        count: 4,
        ..Drivers::default()
    };
    let n = get_d3d_driver_amount_4b60(&mut globals, &mut drivers, &mut heap, &mut com, 0x66);
    assert_eq!(n, 0);
    assert!(com.log.is_empty());
    let mut drivers = entry_points();
    let n = get_d3d_driver_amount_4b60(&mut globals, &mut drivers, &mut heap, &mut com, 0x66);
    assert_eq!(n, 0);
    assert_eq!(
        com.log,
        [format!("DirectDrawEnumerateExA {ENUM_DRIVER:#x} 0x0 5")]
    );
}

const A: u32 = 0x0100_0000;
const B: u32 = 0x0100_1000;
const S: u32 = 0x0100_2000;

/// Two hardware records (A with one mode, B with two and an empty
/// description) and a software record with one mode.
fn built() -> (Globals, Drivers, Heap) {
    let mut heap = Heap::default();
    let node = |w: u32, h: u32, bpp: u32, memory: u32, next: u32| {
        let mut fields = vec![(0xc, w), (8, h), (0x54, bpp), (0x7c, memory), (0x80, next)];
        fields.push((0, 0x7c));
        fields
    };
    put(
        &mut heap,
        A,
        0x51c,
        &[
            (0x14, A + 0x4dc),
            (0x68, 0x0000_4148),
            (0x90, 0x0000_0041),
            (0x290, 7),
            (0x49c, 0x800),
            (0x4a0, 0x400),
            (0x4dc, TNL_HAL_DEVICE[0]),
            (0x4e0, TNL_HAL_DEVICE[1]),
            (0x4e4, TNL_HAL_DEVICE[2]),
            (0x4e8, TNL_HAL_DEVICE[3]),
            (0x514, 0x0110_0000),
            (0x518, B),
        ],
    );
    put(&mut heap, 0x0110_0000, 0x84, &node(640, 480, 16, 9, 0));
    put(
        &mut heap,
        B,
        0x51c,
        &[
            (0x14, B + 0x4dc),
            (0x68, 0x0000_4248),
            (0x290, 3),
            (0x4dc, HAL_DEVICE[0]),
            (0x4e0, HAL_DEVICE[1]),
            (0x4e4, HAL_DEVICE[2]),
            (0x4e8, HAL_DEVICE[3]),
            (0x514, 0x0120_0000),
        ],
    );
    put(
        &mut heap,
        0x0120_0000,
        0x84,
        &node(800, 600, 32, 0, 0x0120_1000),
    );
    put(&mut heap, 0x0120_1000, 0x84, &node(1024, 768, 32, 5, 0));
    put(&mut heap, S, 0x51c, &[(0x514, 0x0130_0000)]);
    put(&mut heap, 0x0130_0000, 0x84, &node(1, 1, 8, 1, 0));
    let mut globals = new_globals();
    globals.driver_ptr = A;
    globals.window = 0x99;
    let drivers = Drivers {
        hardware: A,
        software: S,
        count: 2,
        ..Drivers::default()
    };
    (globals, drivers, heap)
}

#[test]
fn free_drivers_order_and_stale_count() {
    let (mut globals, mut drivers, mut heap) = built();
    let mut com = Mock::new(Vec::new());
    free_drivers_49d0(&mut globals, &mut drivers, &mut heap, &mut com);
    assert_eq!(
        com.log,
        [
            "delete 0x1100000",
            "delete 0x1000000",
            "delete 0x1200000",
            "delete 0x1201000",
            "delete 0x1001000",
            "delete 0x1300000",
            "delete 0x1002000"
        ]
    );
    assert!(heap.blocks.is_empty());
    assert_eq!((drivers.hardware, drivers.software), (0, 0));
    assert_eq!((globals.driver_ptr, globals.window), (0, 0));
    // The count and the selection survive (original behaviour).
    assert_eq!((drivers.count, drivers.selected), (2, -1));
    // Index 0 of niGetD3DDriverCaps tests the NULL record and returns 0.
    let mut x87 = EMPTY;
    assert_eq!(
        get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, 0),
        0
    );
    assert_eq!(drivers.selected, 0);
    // A new niGetD3DDriverAmount enumerates again from 0.
    let mut drivers = Drivers {
        count: 2,
        ..entry_points()
    };
    let mut com = Mock::new(vec![Adapter::primary()]);
    let n = get_d3d_driver_amount_4b60(&mut globals, &mut drivers, &mut heap, &mut com, 1);
    assert_eq!(n, 1);
    // Nothing to free: only the globals are cleared.
    let mut drivers = Drivers::default();
    let mut com = Mock::new(Vec::new());
    globals.window = 5;
    free_drivers_49d0(&mut globals, &mut drivers, &mut Heap::default(), &mut com);
    assert!(com.log.is_empty());
    assert_eq!(globals.window, 0);
}

fn freed() -> (Globals, Drivers, Heap, Mock) {
    let (mut globals, mut drivers, mut heap) = built();
    let mut com = Mock::new(Vec::new());
    free_drivers_49d0(&mut globals, &mut drivers, &mut heap, &mut com);
    (globals, drivers, heap, com)
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x5439")]
fn select_after_free_index_0() {
    let (_, mut drivers, heap, _) = freed();
    select_d3d_driver_5410(&mut drivers, &heap, 0);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x5431")]
fn select_after_free_index_1() {
    let (_, mut drivers, heap, _) = freed();
    select_d3d_driver_5410(&mut drivers, &heap, 1);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x5483")]
fn caps_after_free_index_1() {
    let (globals, mut drivers, heap, _) = freed();
    let mut x87 = EMPTY;
    get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, 1);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x5609")]
fn max_size_after_free_index_0() {
    let (_, mut drivers, heap, _) = freed();
    get_max_texture_size_55e0(&mut drivers, &heap, 0, None);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x5601")]
fn max_size_after_free_index_1() {
    let (_, mut drivers, heap, _) = freed();
    get_max_texture_size_55e0(&mut drivers, &heap, 1, None);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x4ad9")]
fn mode_list_after_free_index_0() {
    let (_, mut drivers, mut heap, mut com) = freed();
    drivers.selected = 0;
    get_d3d_video_mode_list_4a80(&mut drivers, &mut heap, &mut com, 0, &mut 0);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x4ad1")]
fn mode_list_after_free_index_1() {
    let (_, mut drivers, mut heap, mut com) = freed();
    drivers.selected = 1;
    get_d3d_video_mode_list_4a80(&mut drivers, &mut heap, &mut com, 0, &mut 0);
}

#[test]
fn mode_list_paths() {
    let (_, mut drivers, mut heap) = built();
    let mut com = Mock::new(Vec::new());
    // Count 0: the old array pointer is returned untouched.
    let mut empty = Drivers {
        modes: 0x0abc_0000,
        ..Drivers::default()
    };
    let mut out = 1;
    assert_eq!(
        get_d3d_video_mode_list_4a80(&mut empty, &mut heap, &mut com, 0, &mut out),
        0
    );
    assert_eq!(out, 0x0abc_0000);
    assert!(com.log.is_empty());
    // Default index with UseFirstCard = 1: record A.
    com.blocks.push_back(Some(0x0400_0000));
    assert_eq!(
        get_d3d_video_mode_list_4a80(&mut drivers, &mut heap, &mut com, 0, &mut out),
        1
    );
    assert_eq!(out, 0x0400_0000);
    assert_eq!(words(&heap, out, 4), [640, 480, 16, 9]);
    // UseFirstCard = 0: the last record; the node with +0x7c = 0 is skipped
    // and the previous array is freed first.
    drivers.use_first_card = 0;
    com.blocks.push_back(Some(0x0400_1000));
    assert_eq!(
        get_d3d_video_mode_list_4a80(&mut drivers, &mut heap, &mut com, 0, &mut out),
        1
    );
    assert_eq!(words(&heap, out, 4), [1024, 768, 32, 5]);
    assert!(!heap.blocks.contains_key(&0x0400_0000));
    assert_eq!(com.log[2], "delete 0x4000000");
    assert_eq!(com.log[3], "new 0x10 0x4001000");
    // A negative index other than -1 takes the head without a walk.
    drivers.selected = -5;
    com.blocks.push_back(Some(0x0400_2000));
    get_d3d_video_mode_list_4a80(&mut drivers, &mut heap, &mut com, 0, &mut out);
    assert_eq!(words(&heap, out, 4), [640, 480, 16, 9]);
    // operator new fails: 0, the global is cleared, `out` is not written.
    com.blocks.push_back(Some(0));
    let mut out = 0x77;
    assert_eq!(
        get_d3d_video_mode_list_4a80(&mut drivers, &mut heap, &mut com, 0, &mut out),
        0
    );
    assert_eq!((out, drivers.modes), (0x77, 0));
}

#[test]
fn select_caps_and_texture_size_ranges() {
    let (mut globals, mut drivers, heap) = built();
    for index in [-2, -1, 2, i32::MIN, i32::MAX] {
        assert_eq!(select_d3d_driver_5410(&mut drivers, &heap, index), 0);
        let mut whql = 0x55;
        assert_eq!(
            get_max_texture_size_55e0(&mut drivers, &heap, index, Some(&mut whql)),
            0
        );
        assert_eq!(whql, 0x55);
    }
    assert_eq!(drivers.selected, -1);
    assert_eq!(select_d3d_driver_5410(&mut drivers, &heap, 0), A + 0x90);
    // Empty description: the device name.
    assert_eq!(select_d3d_driver_5410(&mut drivers, &heap, 1), B + 0x68);
    assert_eq!(drivers.selected, 1);
    // min(0x800, 0x400), WHQL 7; B has neither size: 0x100.
    let mut whql = 0;
    assert_eq!(
        get_max_texture_size_55e0(&mut drivers, &heap, 0, Some(&mut whql)),
        0x400
    );
    assert_eq!((whql, drivers.selected), (7, 0));
    assert_eq!(
        get_max_texture_size_55e0(&mut drivers, &heap, 1, None),
        0x100
    );
    // Caps: zero record words give the "lacks" bits; the guard band is
    // 0.0 and stops the chain; the GUID decides 0x400.
    let mut x87 = EMPTY;
    let lacks = 0x800 | 0x2000 | 0x4000;
    assert_eq!(
        get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, 0),
        lacks | 0x400
    );
    assert_eq!(
        get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, 1),
        lacks
    );
    assert_eq!(drivers.selected, 1);
    for index in [-2, 2, i32::MIN] {
        assert_eq!(
            get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, index),
            0
        );
    }
    // -1: the renderer's record, only while a renderer exists.
    assert_eq!(
        get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, -1),
        0
    );
    drivers.renderer = 0x0333_0000;
    assert_eq!(
        get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, -1),
        lacks | 0x400
    );
    globals.driver_ptr = 0;
    assert_eq!(
        get_d3d_driver_caps_5460(&globals, &mut drivers, &heap, &mut x87, -1),
        0
    );
    assert_eq!(drivers.selected, 1);
    assert_eq!(x87.tags, 0xffff);
}

#[test]
fn get_3d_render_adds_a_reference() {
    let mut drivers = Drivers::default();
    let mut calls = Vec::new();
    assert_eq!(
        get_3d_render_5640(&drivers, |r| {
            calls.push(r);
            0
        }),
        0
    );
    drivers.renderer = 0x0317_3f50;
    assert_eq!(
        get_3d_render_5640(&drivers, |r| {
            calls.push(r);
            2
        }),
        0x0317_3f50
    );
    assert_eq!(calls, [0x0317_3f50]);
}

// Read-only file views in Heap (the MapViewOfFile memory of niOpenResFileEx
// 0x11a80). A synthetic 10-byte file, not a multiple of 4, at a 64 KiB
// aligned base.
const VIEW: u32 = 0x4000_0000;
const VIEW_BYTES: [u8; 10] = [0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe, 0x01, 0x23];

fn heap_with_view() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(0x0a00_0000, vec![0x1122_3344; 4]);
    heap.map_view(VIEW, std::sync::Arc::from(&VIEW_BYTES[..]));
    heap
}

#[test]
fn view_reads_like_memory() {
    let heap = heap_with_view();
    assert_eq!(heap.word(VIEW, 1), 0x7654_3210);
    assert_eq!(heap.word(VIEW + 4, 1), 0xfedc_ba98);
    assert_eq!(heap.byte(VIEW + 9, 1), 0x23);
    // Bytes may be read at any address inside the view.
    assert_eq!(heap.byte(VIEW + 3, 1), 0x76);
    assert_eq!(heap.bytes(VIEW + 7, 1), [0xfe, 0x01, 0x23]);
    assert!(heap.mapped(VIEW) && heap.mapped(VIEW + 9));
    assert!(!heap.mapped(VIEW - 1) && !heap.mapped(VIEW + 10));
    // Blocks are untouched by the view.
    assert_eq!(heap.word(0x0a00_000c, 1), 0x1122_3344);
    assert_eq!(heap.views[&VIEW].len(), 10);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x2: access to unmapped address 0x4000000a")]
fn view_dword_past_the_file_end_faults() {
    // 0x40000008..0x4000000b runs off the 10 mapped bytes.
    heap_with_view().word(VIEW + 8, 2);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x3: unaligned dword at 0x40000002")]
fn view_dword_keeps_the_alignment_rule() {
    heap_with_view().word(VIEW + 2, 3);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x4: access to unmapped address 0x4000000a")]
fn view_byte_past_the_file_end_faults() {
    heap_with_view().byte(VIEW + 10, 4);
}

#[test]
#[should_panic(
    expected = "Ngi32.dll RVA 0x5: write to 0x40000004 in the read-only view at 0x40000000"
)]
fn view_set_word_faults() {
    heap_with_view().set_word(VIEW + 4, 0, 5);
}

#[test]
#[should_panic(
    expected = "Ngi32.dll RVA 0x6: write to 0x40000009 in the read-only view at 0x40000000"
)]
fn view_set_byte_faults() {
    heap_with_view().set_byte(VIEW + 9, 0, 6);
}

#[test]
#[should_panic(
    expected = "Ngi32.dll RVA 0x7: write to 0x40000001 in the read-only view at 0x40000000"
)]
fn view_bytes_mut_faults() {
    heap_with_view().bytes_mut(VIEW + 1, 7);
}

#[test]
#[should_panic(expected = "MapViewOfFile: the view 0xa000000..0xa00000a overlaps mapped memory")]
fn view_over_a_block_is_refused() {
    let mut heap = heap_with_view();
    heap.map_view(0x0a00_0000, std::sync::Arc::from(&VIEW_BYTES[..]));
}

#[test]
#[should_panic(expected = "MapViewOfFile: the view 0x40000000..0x4000000a overlaps mapped memory")]
fn view_over_a_view_is_refused() {
    let mut heap = heap_with_view();
    heap.map_view(VIEW, std::sync::Arc::from(&VIEW_BYTES[..]));
}

#[test]
#[should_panic(expected = "MapViewOfFile: a view of 0xa bytes at 0x40001000 does not fit")]
fn view_base_is_allocation_aligned() {
    Heap::default().map_view(VIEW + 0x1000, std::sync::Arc::from(&VIEW_BYTES[..]));
}

#[test]
#[should_panic(
    expected = "Ngi32.dll RVA 0x4dad: operator new returned 0x40000008 inside a file view"
)]
fn operator_new_never_returns_view_memory() {
    // niGetD3DDriverAmount allocates the first driver record (0x4dad).
    let mut globals = new_globals();
    let mut drivers = entry_points();
    let mut heap = Heap::default();
    heap.map_view(VIEW, std::sync::Arc::from(&VIEW_BYTES[..]));
    let mut com = Mock::new(vec![Adapter::primary()]);
    com.blocks.push_back(Some(VIEW + 8));
    get_d3d_driver_amount_4b60(&mut globals, &mut drivers, &mut heap, &mut com, 9);
}

#[test]
fn palette_constructor_reads_a_view() {
    use crate::ngi32::palette::{construct_113a0, PALETTE_BYTES, PALETTE_VTABLE};
    use crate::ngi32::resource::ResourceLists;
    // 256 BGRX dwords after a 0x10-byte header, as an entry of a library.
    let mut file = vec![0xee_u8; 0x10];
    for i in 0..0x100_u32 {
        file.extend_from_slice(&[i as u8, (i * 3) as u8, (i * 7) as u8, 0x5a]);
    }
    let mut heap = Heap::default();
    heap.map_view(VIEW, std::sync::Arc::from(file));
    const PAL: u32 = 0x0a00_0000;
    heap.blocks
        .insert(PAL, vec![0xbaad_f00d; PALETTE_BYTES as usize / 4]);
    let mut lists = ResourceLists::default();
    assert_eq!(
        construct_113a0(&mut lists, &mut heap, PAL, VIEW + 0x10, 0x0303_0000),
        PAL
    );
    assert_eq!(lists.palettes, PAL);
    assert_eq!(heap.word(PAL, 0), PALETTE_VTABLE);
    for i in 0..0x100_u32 {
        let entry = heap.word(PAL + 4 + 4 * i, 0).to_le_bytes();
        assert_eq!(entry, [(i * 7) as u8, (i * 3) as u8, i as u8, 0]);
    }
    assert_eq!(heap.word(PAL + 0x404, 0), 0x0303_0000);
    assert_eq!(heap.word(PAL + 0x408, 0), 1);
    assert_eq!(heap.word(PAL + 0x40c, 0), 0);
}

// Capture constants (launch.log, generated from the CDB lines named above each).

// ENUMDRV 0: lpGUID NULL, description (CP1251), name, hMonitor 0x0.
const DRIVER0_DESCRIPTION: &[u8] =
    b"\xcf\xe5\xf0\xe2\xe8\xf7\xed\xfb\xe9 \xe2\xe8\xe4\xe5\xee\xe4\xf0\xe0\xe9\xe2\xe5\xf0";
const DRIVER0_NAME: &[u8] = b"display";
// ENUMDRV 1: lpGUID, the 16 bytes it points to, description, name, hMonitor.
const DRIVER1_GUID: u32 = 0x001af928;
const DRIVER1_GUID_DATA: [u32; 4] = [0x67685559, 0x11d03106, 0xaa0071b9, 0x9f2f3400];
const DRIVER1_DESCRIPTION: &[u8] = b"AMD Radeon Pro WX 3200 Series";
const DRIVER1_NAME: &[u8] = b"\x5c\x5c.\x5cDISPLAY8";
const DRIVER1_MONITOR: u32 = 0x00010001;
const RGB_DESCRIPTION: &[u8] = b"Microsoft Direct3D RGB Software Emulation";
const RGB_NAME: &[u8] = b"RGB Emulation";
// ENUMDEV 0: D3DDEVICEDESC7, identical for both drivers.
const RGB_DESC: DeviceDesc = [
    0x00000551, 0x00000038, 0x00000070, 0x002121f7, 0x000000ff, 0x00001fff, 0x000007ff, 0x000000ff,
    0x000c528a, 0x000000df, 0x0303033f, 0x000000cf, 0x0000001f, 0x00000004, 0x00000004, 0x00000038,
    0x00000070, 0x002121f7, 0x000000ff, 0x00001fff, 0x000007ff, 0x000000ff, 0x000c528a, 0x000000df,
    0x0303033f, 0x000000cf, 0x0000001f, 0x00000004, 0x00000004, 0x00000f00, 0x00000400, 0x00000001,
    0x00000001, 0x00000400, 0x00000400, 0x00000100, 0x00000000, 0x00000001, 0xc5800000, 0xc5800000,
    0x457ff000, 0x457ff000, 0x00000000, 0x000000ff, 0x00000008, 0x000078ff, 0x00080008, 0xffffffff,
    0x461c4000, 0xa4665c60, 0x11cf2673, 0xaa001aa3, 0x5633b900, 0x00040006, 0x0000003f, 0x00000000,
    0x00000000, 0x00000000, 0x00000000,
];
const HAL_DESCRIPTION: &[u8] = b"Microsoft Direct3D Hardware acceleration through Direct3D HAL";
const HAL_NAME: &[u8] = b"Direct3D HAL";
// ENUMDEV 1: D3DDEVICEDESC7, identical for both drivers.
const HAL_DESC: DeviceDesc = [
    0x061abef1, 0x00000038, 0x003fac83, 0x0c7361b3, 0x000000ff, 0x00001fff, 0x00001fff, 0x000000ff,
    0x000c528a, 0x0001ec4d, 0x0703073f, 0x000000cf, 0x0000003f, 0x00000000, 0x00000000, 0x00000038,
    0x003facf3, 0x0c7361b3, 0x000000ff, 0x00001fff, 0x00001fff, 0x000000ff, 0x000c528a, 0x0001ec4d,
    0x0703073f, 0x000000cf, 0x0000003f, 0x00000000, 0x00000000, 0x00000500, 0x00000500, 0x00000001,
    0x00000001, 0x00004000, 0x00004000, 0x00002000, 0x00002000, 0x00000010, 0xc7000000, 0xc7000000,
    0x47000000, 0x47000000, 0x00000000, 0x000000ff, 0x00100008, 0x03ffffff, 0x00080008, 0xffffffff,
    0x501502f9, 0x84e63de0, 0x11cf46aa, 0x00006f81, 0x6e1520c0, 0x00040006, 0x0000003f, 0x00000000,
    0x00000000, 0x00000000, 0x00000000,
];
const TNL_DESCRIPTION: &[u8] =
    b"Microsoft Direct3D Hardware Transform and Lighting acceleration capable device";
const TNL_NAME: &[u8] = b"Direct3D T&L HAL";
// ENUMDEV 2: D3DDEVICEDESC7, identical for both drivers.
const TNL_DESC: DeviceDesc = [
    0x061bbef1, 0x00000038, 0x003fac83, 0x0c7361b3, 0x000000ff, 0x00001fff, 0x00001fff, 0x000000ff,
    0x000c528a, 0x0001ec4d, 0x0703073f, 0x000000cf, 0x0000003f, 0x00000000, 0x00000000, 0x00000038,
    0x003facf3, 0x0c7361b3, 0x000000ff, 0x00001fff, 0x00001fff, 0x000000ff, 0x000c528a, 0x0001ec4d,
    0x0703073f, 0x000000cf, 0x0000003f, 0x00000000, 0x00000000, 0x00000500, 0x00000500, 0x00000001,
    0x00000001, 0x00004000, 0x00004000, 0x00002000, 0x00002000, 0x00000010, 0xc7000000, 0xc7000000,
    0x47000000, 0x47000000, 0x00000000, 0x000000ff, 0x00100008, 0x03ffffff, 0x00080008, 0x00000008,
    0x501502f9, 0xf5049e78, 0x11d24861, 0xa00007a4, 0xa82906c9, 0x00040006, 0x0000007f, 0x00000000,
    0x00000000, 0x00000000, 0x00000000,
];
// ENUMMODE: the 20 DDSURFACEDESC2 of every EnumDisplayModes (identical for the
// HAL and T&L devices of both drivers).
const MODES: [SurfaceDesc; 20] = [
    [
        0x0000007c, 0x0004100e, 0x000001e0, 0x00000280, 0x00000a00, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x000001e0, 0x000002d0, 0x00000b40, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000258, 0x00000320, 0x00000c80, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000300, 0x00000400, 0x00001000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000360, 0x00000480, 0x00001200, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x000002d0, 0x00000500, 0x00001400, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000320, 0x00000500, 0x00001400, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000400, 0x00000500, 0x00001400, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000384, 0x00000640, 0x00001900, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x000004b0, 0x00000640, 0x00001900, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x000002d0, 0x00000690, 0x00001a40, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x0000041a, 0x00000690, 0x00001a40, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000334, 0x00000780, 0x00001e00, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000438, 0x00000780, 0x00001e00, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x000004b0, 0x00000780, 0x00001e00, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x000003de, 0x00000834, 0x000020d0, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x000003de, 0x00000906, 0x00002418, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000438, 0x00000a00, 0x00002800, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x00000510, 0x00000bd0, 0x00002f40, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
    [
        0x0000007c, 0x0004100e, 0x000005a0, 0x00000d70, 0x000035c0, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
        0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000,
    ],
];
// ==GLOBALS: .data 0x3a460..0x3a4a0 after the renderer constructor.
pub(super) const GLOBALS: [u32; 0x11] = [
    0x03173f50, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x031738c8, 0x031738c8, 0x00000001,
    0x00713d88, 0x00000000, 0x0072c1a0, 0x00000000, 0x00000000, 0x00000000, 0x03171070, 0x00560640,
    0x00000000,
];
pub(super) const RECORD_AT: u32 = 0x031738c8;
// ==REC 0: 0x148 dwords from the record; the last one lies past the allocation.
pub(super) const RECORD: [u32; 0x148] = [
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x03173da4, 0xe2f0e5cf, 0xfbedf7e8,
    0xe8e220e9, 0xe4eee5e4, 0xe2e9e0f0, 0x0000f0e5, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x70736964, 0x0079616c, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x65726944, 0x44337463, 0x4c265420, 0x4c414820, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x20444d41, 0x65646152, 0x50206e6f, 0x57206f72,
    0x32332058, 0x53203030, 0x65697265, 0x00000073, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x0000017c, 0x95d007c1, 0x806ab200,
    0x00000201, 0x00015420, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0xffff0000, 0xfed0a800, 0x00000000, 0x00000000,
    0x0000001a, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00001000, 0x00000000, 0x3046727c, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000040, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00001000, 0x00000000, 0x00000040, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00001000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x95d007c1, 0x8062b200, 0x00000201, 0x00015420,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00001000, 0x00000000,
    0x3046727c, 0x00000200, 0x00000000, 0x00000000, 0xc12e5800, 0x00000000, 0x061bbef1, 0x00000038,
    0x003fac83, 0x0c7361b3, 0x000000ff, 0x00001fff, 0x00001fff, 0x000000ff, 0x000c528a, 0x0001ec4d,
    0x0703073f, 0x000000cf, 0x0000003f, 0x00000000, 0x00000000, 0x00000038, 0x003facf3, 0x0c7361b3,
    0x000000ff, 0x00001fff, 0x00001fff, 0x000000ff, 0x000c528a, 0x0001ec4d, 0x0703073f, 0x000000cf,
    0x0000003f, 0x00000000, 0x00000000, 0x00000500, 0x00000500, 0x00000001, 0x00000001, 0x00004000,
    0x00004000, 0x00002000, 0x00002000, 0x00000010, 0xc7000000, 0xc7000000, 0x47000000, 0x47000000,
    0x00000000, 0x000000ff, 0x00100008, 0x03ffffff, 0x00080008, 0x00000008, 0x501502f9, 0xf5049e78,
    0x11d24861, 0xa00007a4, 0xa82906c9, 0x00040006, 0x0000007f, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000001, 0x00000001, 0x00000001, 0x00000014, 0x03173e00, 0x00000000, 0xbaadf00d,
];
// ==MODE 0 k: the mode nodes in list order, address and 0x21 dwords.
pub(super) const NODES: [(u32, [u32; 0x21]); 20] = [
    (
        0x03173e00,
        [
            0x0000007c, 0x0004100e, 0x000001e0, 0x00000280, 0x00000a00, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0ff7800, 0x03173ea8,
        ],
    ),
    (
        0x03173ea8,
        [
            0x0000007c, 0x0004100e, 0x000001e0, 0x000002d0, 0x00000b40, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0f99c00, 0x031704a0,
        ],
    ),
    (
        0x031704a0,
        [
            0x0000007c, 0x0004100e, 0x00000258, 0x00000320, 0x00000c80, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0e51a00, 0x03170548,
        ],
    ),
    (
        0x03170548,
        [
            0x0000007c, 0x0004100e, 0x00000300, 0x00000400, 0x00001000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0b65800, 0x031705f0,
        ],
    ),
    (
        0x031705f0,
        [
            0x0000007c, 0x0004100e, 0x00000360, 0x00000480, 0x00001200, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0967800, 0x03170698,
        ],
    ),
    (
        0x03170698,
        [
            0x0000007c, 0x0004100e, 0x000002d0, 0x00000500, 0x00001400, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0a1b800, 0x03170740,
        ],
    ),
    (
        0x03170740,
        [
            0x0000007c, 0x0004100e, 0x00000320, 0x00000500, 0x00001400, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0921800, 0x031707e8,
        ],
    ),
    (
        0x031707e8,
        [
            0x0000007c, 0x0004100e, 0x00000400, 0x00000500, 0x00001400, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0665800, 0x03170890,
        ],
    ),
    (
        0x03170890,
        [
            0x0000007c, 0x0004100e, 0x00000384, 0x00000640, 0x00001900, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0529e00, 0x03170938,
        ],
    ),
    (
        0x03170938,
        [
            0x0000007c, 0x0004100e, 0x000004b0, 0x00000640, 0x00001900, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0096000, 0x031709e0,
        ],
    ),
    (
        0x031709e0,
        [
            0x0000007c, 0x0004100e, 0x000002d0, 0x00000690, 0x00001a40, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc075c600, 0x03170a88,
        ],
    ),
    (
        0x03170a88,
        [
            0x0000007c, 0x0004100e, 0x0000041a, 0x00000690, 0x00001a40, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc0212dc0, 0x03170b30,
        ],
    ),
    (
        0x03170b30,
        [
            0x0000007c, 0x0004100e, 0x00000334, 0x00000780, 0x00001e00, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xc03e1c00, 0x03170bd8,
        ],
    ),
    (
        0x03170bd8,
        [
            0x0000007c, 0x0004100e, 0x00000438, 0x00000780, 0x00001e00, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xbff1f000, 0x03170c80,
        ],
    ),
    (
        0x03170c80,
        [
            0x0000007c, 0x0004100e, 0x000004b0, 0x00000780, 0x00001e00, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xbfcec800, 0x03170d28,
        ],
    ),
    (
        0x03170d28,
        [
            0x0000007c, 0x0004100e, 0x000003de, 0x00000834, 0x000020d0, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xbff11d10, 0x03170dd0,
        ],
    ),
    (
        0x03170dd0,
        [
            0x0000007c, 0x0004100e, 0x000003de, 0x00000906, 0x00002418, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xbfd163f8, 0x03170e78,
        ],
    ),
    (
        0x03170e78,
        [
            0x0000007c, 0x0004100e, 0x00000438, 0x00000a00, 0x00002800, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xbf887800, 0x03170f20,
        ],
    ),
    (
        0x03170f20,
        [
            0x0000007c, 0x0004100e, 0x00000510, 0x00000bd0, 0x00002f40, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xbed85600, 0x03170fc8,
        ],
    ),
    (
        0x03170fc8,
        [
            0x0000007c, 0x0004100e, 0x000005a0, 0x00000d70, 0x000035c0, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000,
            0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0xbe3a7c00, 0x00000000,
        ],
    ),
];
pub(super) const MODE_ARRAY_AT: u32 = 0x03171070;
// ==MODE_ARRAY: niGetD3DVideoModeList output, 20 entries of 16 bytes.
pub(super) const MODE_ARRAY: [u32; 0x50] = [
    0x00000280, 0x000001e0, 0x00000020, 0xc0ff7800, 0x000002d0, 0x000001e0, 0x00000020, 0xc0f99c00,
    0x00000320, 0x00000258, 0x00000020, 0xc0e51a00, 0x00000400, 0x00000300, 0x00000020, 0xc0b65800,
    0x00000480, 0x00000360, 0x00000020, 0xc0967800, 0x00000500, 0x000002d0, 0x00000020, 0xc0a1b800,
    0x00000500, 0x00000320, 0x00000020, 0xc0921800, 0x00000500, 0x00000400, 0x00000020, 0xc0665800,
    0x00000640, 0x00000384, 0x00000020, 0xc0529e00, 0x00000640, 0x000004b0, 0x00000020, 0xc0096000,
    0x00000690, 0x000002d0, 0x00000020, 0xc075c600, 0x00000690, 0x0000041a, 0x00000020, 0xc0212dc0,
    0x00000780, 0x00000334, 0x00000020, 0xc03e1c00, 0x00000780, 0x00000438, 0x00000020, 0xbff1f000,
    0x00000780, 0x000004b0, 0x00000020, 0xbfcec800, 0x00000834, 0x000003de, 0x00000020, 0xbff11d10,
    0x00000906, 0x000003de, 0x00000020, 0xbfd163f8, 0x00000a00, 0x00000438, 0x00000020, 0xbf887800,
    0x00000bd0, 0x00000510, 0x00000020, 0xbed85600, 0x00000d70, 0x000005a0, 0x00000020, 0xbe3a7c00,
];
