//! Ngi32.dll helpers of the renderer constructor 0x5e10 (0x2a10, 0x2b50,
//! 0x2b70, 0x6620, 0x66c0, 0x6880, 0x8c50, 0x8e70, 0x8fa0, 0x9010, 0x9130).
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//!
//! `launch_replay_matches_capture` replays 0x6620, 0x8c50, 0x8e70 (with
//! 0x8fa0 over the 26 formats Direct3D offered), 0x9010 (with 0x9130 over the
//! 3 Z formats) and 0x6880 on the windowed 800x600 launch of the original on
//! this machine (CDB log `render-init/capture/launch.log`, Ngi32 at base
//! 0x02600000, debug heap on). The renderer starts as the `==CTOR_DONE` image
//! with the words these functions write set back to what the constructor left
//! there; afterwards the 0x8cc-byte object is compared with the image and the
//! texture-format table with the `==FORMATS` dump (converter pointers
//! relocated). Not every part of that comparison is independent evidence.
//!
//! Proven against the capture: the format table (from the 26 captured ENUMTEX
//! formats); +0xf8..+0x10c (0x6880 from the captured record words +0x464,
//! +0x468, +0x50c); the callback counts; the stop after the 3rd ENUMZ format
//! (D24X8, no 16-bit retry); the CreateDevice and GetSurfaceDesc HRESULTs; the
//! breakpoint order; the control word 0x007f at 0x8eb0 and 0x8f31.
//!
//! Mock-fed or circular: +0x08..+0x14 (handles taken from the same image);
//! +0x18..+0x2c (client rect taken from the image); +0x58 (starts at its final
//! value, because the constructor already stores 0x3c23d70a at 0x5e7e; the
//! write of 0x7030 is covered by a separate synthetic test with a canary); the
//! projection matrix (computed by the port's own 0x7030, verified separately);
//! the expected COM call list (written from the ASM). The end-to-end proof of
//! the object is the full niCreate3DRender replay of the next step.
//!
//! Read from the capture: the 26 ENUMTEX and 3 ENUMZ DDPIXELFORMATs, the
//! back buffer's DDSURFACEDESC2 (SURFDESC_BACK, hr 0), CreateDevice hr 0, the
//! handles stored in the object (primary, back, IDirect3D7, Z surface) and the
//! globals (IDirectDraw7 0x00713d88, device 0x0072c1a0, window 0x00560640),
//! the driver record words +0x10, +0x45c, +0x464, +0x468, +0x478, +0x4cc,
//! +0x4d0, +0x4dc (T&L HAL GUID), +0x508, +0x50c, and GetClientRect
//! {0, 0, 800, 600} (object +0x18..+0x24).
//!
//! Reconstructed (not in the log): every HRESULT other than CreateDevice and
//! GetSurfaceDesc is S_OK (the log only shows 0x3a464 = 0 after 0x6be0); the
//! GetClientRect BOOL; the clipper handle 0x00715f00 (released inside 0x8c50,
//! never stored); the Release count of the clipper; the return values of
//! EnumTextureFormats and EnumZBufferFormats; MXCSR 0x1f80 at the 0x1dff0 call.
//!
//! The other tests are synthetic branch vectors for the paths the launch does
//! not reach (fullscreen, software device, failing and null COM results, the
//! 16-bit Z retry, registry key present with each value, ForceCpu, the error
//! exit of 0x2a10). Their expected values are written from the ASM: they check
//! the port against the reading of the disassembly, not against the original.

use crate::ngi32::resource::ResourceLists;
use std::collections::{BTreeMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::ngi32::construct::{
    aligned_free_2b50, aligned_malloc_2a10, blend_table_6880, create_device_8e70,
    create_surfaces_8c50, create_z_buffer_9010, read_registry_2b70, set_viewport_6620,
    technique_supported_66c0, texture_format_8fa0, z_format_9130, CtorCom, CtorData,
    EnumTextureFormat, EnumZFormat, FormatTable, PixelFormat, DISABLE_D3D_CALLS, DISABLE_DSOUND,
    DISABLE_MIPMAP, DISABLE_MULTITEXTURING, ENUM_TEXTURE_FORMAT, ENUM_Z_FORMAT, FORCE_16_BIT,
    FORCE_CPU, MATRIX_DIFFERS, MATRIX_DIFFERS_SSE,
};
use crate::ngi32::driver::{
    Caps, DriverCom, Drivers, EnumDevice, EnumDriverA, EnumDriverEx, EnumMode, Heap, Identifier,
    SurfaceDesc, IID_DIRECT3D7, TNL_HAL_DEVICE,
};
use crate::ngi32::projection_matrix;
use crate::ngi32::render::{Globals, Renderer};
use crate::X87Stack;

// ==CTOR_DONE renderer=03173f50
pub(super) const THIS: u32 = 0x0317_3f50;
// ==GLOBALS: 0x3a478, 0x3a480, 0x3a488, 0x3a49c
pub(super) const RECORD: u32 = 0x0317_38c8;
pub(super) const DRAW: u32 = 0x0071_3d88;
pub(super) const DEVICE: u32 = 0x0072_c1a0;
pub(super) const WINDOW: u32 = 0x0056_0640;
// Object +0x08, +0x0c, +0x10, +0x14
pub(super) const Z: u32 = 0x0071_8260;
pub(super) const PRIMARY: u32 = 0x0071_4a98;
pub(super) const BACK: u32 = 0x0071_72d8;
pub(super) const D3D: u32 = 0x0072_c0e0;
// Reconstructed: released inside 0x8c50, never stored.
pub(super) const CLIPPER: u32 = 0x0071_5f00;
// Ngi32 base of the capture.
pub(super) const BASE: u32 = 0x0260_0000;
// Heap fill of the debug heap for never-written words.
pub(super) const FILL: u32 = 0xbaad_f00d;

// ENUMTEX: DDPIXELFORMATs Direct3D passed to 0x8fa0, in order.
pub(super) const TEXTURE_FORMATS: [[u32; 8]; 26] = [
    [0x20, 0x40, 0x0, 0x10, 0x7c00, 0x3e0, 0x1f, 0x0],
    [0x20, 0x41, 0x0, 0x10, 0x7c00, 0x3e0, 0x1f, 0x8000],
    [0x20, 0x41, 0x0, 0x10, 0xf00, 0xf0, 0xf, 0xf000],
    [0x20, 0x40, 0x0, 0x10, 0xf800, 0x7e0, 0x1f, 0x0],
    [0x20, 0x40, 0x0, 0x20, 0xff0000, 0xff00, 0xff, 0x0],
    [0x20, 0x41, 0x0, 0x20, 0xff0000, 0xff00, 0xff, 0xff000000],
    [0x20, 0x4, 0x21, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x20000, 0x0, 0x8, 0xff, 0x0, 0x0, 0x0],
    [0x20, 0x80000, 0x0, 0x10, 0xff, 0xff00, 0x0, 0x0],
    [0x20, 0xc0000, 0x0, 0x20, 0xff, 0xff00, 0xff0000, 0x0],
    [0x20, 0x4, 0x31545844, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x32545844, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x33545844, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x34545844, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x35545844, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x31495441, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x32495441, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x20001, 0x0, 0x8, 0xf, 0x0, 0x0, 0xf0],
    [0x20, 0x20001, 0x0, 0x10, 0xff, 0x0, 0x0, 0xff00],
    [0x20, 0x4, 0x5a534552, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x36314644, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x36315344, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x34324644, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x5a544e49, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x4, 0x4c4c554e, 0x0, 0x0, 0x0, 0x0, 0x0],
    [0x20, 0x2, 0x0, 0x8, 0x0, 0x0, 0x0, 0x0],
];
// ENUMZ: DDPIXELFORMATs passed to 0x9130 in the first EnumZBufferFormats.
pub(super) const Z_FORMATS: [[u32; 8]; 3] = [
    [0x20, 0x400, 0x0, 0x10, 0x0, 0xffff, 0x0, 0x0],
    [0x20, 0x400, 0x0, 0x10, 0x0, 0xffff, 0x0, 0x0],
    [0x20, 0x400, 0x0, 0x20, 0x0, 0xffffff, 0x0, 0x0],
];
// SURFDESC_BACK: DDSURFACEDESC2 GetSurfaceDesc returned for the back buffer.
pub(super) const BACK_DESC: [u32; 31] = [
    0x0000007c, 0x0000100f, 0x00000258, 0x00000320, 0x00000c80, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000020, 0x00000040, 0x00000000, 0x00000020, 0x00ff0000, 0x0000ff00,
    0x000000ff, 0x00000000, 0x10006040, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
];
// ==FORMATS: .data 0x34478 after the constructor (pointers relocated to BASE).
pub(super) const FORMATS_AFTER: [u32; 0x99] = [
    0x00000060, 0x00000008, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000040, 0x00000010, 0x00007c00, 0x000003e0, 0x0000001f, 0x00000000, 0x00000001,
    0x02605b70, 0x02605ba0, 0x00000020, 0x00000040, 0x00000000, 0x00000010, 0x00007c00, 0x000003e0,
    0x0000001f, 0x00000000, 0x00000040, 0x00000010, 0x0000f800, 0x000007e0, 0x0000001f, 0x00000000,
    0x00000001, 0x02605c90, 0x02605cc0, 0x00000020, 0x00000040, 0x00000000, 0x00000010, 0x0000f800,
    0x000007e0, 0x0000001f, 0x00000000, 0x00000041, 0x00000010, 0x00007c00, 0x000003e0, 0x0000001f,
    0x00008000, 0x00000001, 0x02605a40, 0x02605a70, 0x00000020, 0x00000041, 0x00000000, 0x00000010,
    0x00007c00, 0x000003e0, 0x0000001f, 0x00008000, 0x00000041, 0x00000010, 0x00000f00, 0x000000f0,
    0x0000000f, 0x0000f000, 0x00000001, 0x02605900, 0x02605930, 0x00000020, 0x00000041, 0x00000000,
    0x00000010, 0x00000f00, 0x000000f0, 0x0000000f, 0x0000f000, 0x00000041, 0x00000020, 0x00ff0000,
    0x0000ff00, 0x000000ff, 0x00000000, 0x00000000, 0x02605db0, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000041, 0x00000020,
    0x00ff0000, 0x0000ff00, 0x000000ff, 0xff000000, 0x00000001, 0x02605de0, 0x00000000, 0x00000020,
    0x00000041, 0x00000000, 0x00000020, 0x00ff0000, 0x0000ff00, 0x000000ff, 0xff000000, 0x00080000,
    0x00000010, 0x000000ff, 0x0000ff00, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000,
    0x00000020, 0x00080000, 0x00000000, 0x00000010, 0x000000ff, 0x0000ff00, 0x00000000, 0x00000000,
    0x000c0000, 0x00000010, 0x0000001f, 0x000003e0, 0x0000fc00, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000,
];
// ==CTOR_DONE: the 0x8cc-byte object after niCreate3DRender.
pub(super) const CTOR_DONE: [u32; 0x233] = [
    0x026315e0, 0x00000001, 0x00718260, 0x00714a98, 0x007172d8, 0x0072c0e0, 0x00000000, 0x00000000,
    0x00000320, 0x00000258, 0x00000320, 0x00000258, 0x00000000, 0x3f800000, 0x3f800000, 0x42c80000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000, 0x3c23d70a, 0x00000000,
    0x00000020, 0x00000010, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000008,
    0x02636a30, 0x02636a5c, 0x02636a88, 0x02636ae0, 0x02636b38, 0x02636b90, 0x00000000, 0x02636c14,
    0x02636c6c, 0x02636c98, 0x02636cf0, 0x02636d1c, 0x02636d48, 0x02636d74, 0x00000001, 0x00000002,
    0x00000003, 0x00000004, 0x00000005, 0x00000006, 0x00000000, 0x00000007, 0x00000008, 0x00000009,
    0x0000000a, 0x0000000b, 0x0000000c, 0x0000000d, 0x00000000, 0x00000000, 0x00000001, 0x00000001,
    0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000003,
    0x00000002, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x00000000,
    0x00000000, 0x00000000, 0x00000002, 0x00000001, 0x00000000, 0x00000001, 0x00000004, 0x00000001,
    0x00000007, 0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x42c80000, 0x3f800000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x00000001, 0x00000008,
    0x00000000, 0xffffffff, 0xffffffff, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x00000000, 0x00000000,
    0x00000001, 0x00000001, 0x00000001, 0x01000101, 0x00010100, 0x01010000, 0x00000101, 0x00010100,
    0x00000100, 0x00000000, 0x01010000, 0x00000101, 0x01000000, 0x01010100, 0x01010101, 0x01010100,
    0x00000000, 0x00000000, 0x01010100, 0x01010101, 0x01010101, 0x01010101, 0x01010101, 0x01010101,
    0x01010101, 0x01010101, 0x01010101, 0x01010101, 0x01010101, 0x01010101, 0x01010101, 0x01010101,
    0x01010101, 0x01010101, 0x01010101, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0xbaadf00d, 0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001,
    0x00000001, 0x00000000, 0x00000005, 0x00000003, 0x00000003, 0x00000000, 0x00000000, 0x00000001,
    0x00000000, 0x00000000, 0x00000000, 0xbaadf00d, 0x00000016, 0x00000002, 0x00000001, 0x00000002,
    0x00000002, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001,
    0x00000001, 0x00000001, 0x00000000, 0x00000005, 0x00000003, 0x00000003, 0x00000000, 0x00000000,
    0x00000001, 0x00000000, 0x00000000, 0x00000000, 0xbaadf00d, 0x00000007, 0x00000002, 0x00000000,
    0x00000002, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000001, 0x00000001, 0x00000001, 0x00000000, 0x00000005, 0x00000003, 0x00000003, 0x00000000,
    0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0xbaadf00d, 0x00000001, 0x00000002,
    0x00000001, 0x00000001, 0x00000002, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000001, 0x00000001, 0x00000001, 0x00000000, 0x00000001, 0x00000001, 0x00000001,
    0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0xbaadf00d, 0x00000001,
    0x00000002, 0x00000001, 0x00000001, 0x00000002, 0x00000001, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x00000001, 0x00000000, 0x00000001, 0x00000001,
    0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0xbaadf00d,
    0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000002, 0x00000001, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x00000001, 0x00000000, 0x00000001,
    0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000, 0x00000000,
    0xbaadf00d, 0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000002, 0x00000001, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x00000001, 0x00000000,
    0x00000001, 0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x00000000,
    0x00000000, 0xbaadf00d, 0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000002, 0x00000001,
    0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000001, 0x00000001,
    0x00000000, 0x00000001, 0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000000,
    0x00000000, 0x00000000, 0x00000000, 0x00000010, 0x00010000, 0x000001c2, 0x00000000, 0x0000001c,
    0x00000000, 0x00000000, 0x00000010, 0x00010000, 0x000002c2, 0x00000000, 0x00000024, 0x00000000,
    0x00000000, 0x00000010, 0x00010000, 0x000001c4, 0x00000000, 0x00000020, 0x00000000, 0x00000000,
    0x00000010, 0x00010000, 0x000002c4, 0x00000000, 0x00000028, 0x00000000, 0x00000000, 0x00000010,
    0x00010000, 0x00000112, 0x00000000, 0x00000020, 0x00000000, 0x00000000, 0x00000010, 0x00010000,
    0x00000212, 0x00000000, 0x00000028, 0x00000000, 0x03174750, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d,
    0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d,
    0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d,
    0x031747a0, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0x3f800000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x3f800000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0xbaadf00d,
    0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
    0x00000000, 0x00000000, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d,
    0xbaadf00d, 0xbaadf00d, 0x3a800000,
];

// Driver record words read by these functions (==REC 0 031738c8).
const RECORD_WORDS: [(u32, u32); 14] = [
    (0x10, 0),
    (0x14, 0x0317_3da4),
    (0x45c, 0x0c73_61b3),
    (0x464, 0x1fff),
    (0x468, 0x1fff),
    (0x478, 0x0703_073f),
    (0x4cc, 0x03ff_ffff),
    (0x4d0, 0x0008_0008),
    (0x4dc, TNL_HAL_DEVICE[0]),
    (0x4e0, TNL_HAL_DEVICE[1]),
    (0x4e4, TNL_HAL_DEVICE[2]),
    (0x4e8, TNL_HAL_DEVICE[3]),
    (0x508, 1),
    (0x50c, 1),
];

fn rect_text(window: u32) -> String {
    format!("GetClientRect {window:#x}")
}
fn cooperative(draw: u32, window: u32, flags: u32) -> String {
    format!("SetCooperativeLevel {draw:#x} {window:#x} {flags:#x}")
}
fn create_surface(draw: u32, desc: &SurfaceDesc, outer: u32) -> String {
    format!("CreateSurface {draw:#x} {desc:x?} {outer:#x}")
}
fn create_clipper(draw: u32, flags: u32, outer: u32) -> String {
    format!("CreateClipper {draw:#x} {flags:#x} {outer:#x}")
}
fn display_mode(draw: u32, desc: &SurfaceDesc) -> String {
    format!("GetDisplayMode {draw:#x} {desc:x?}")
}
fn set_display_mode(draw: u32, w: u32, h: u32, bpp: u32, refresh: u32, flags: u32) -> String {
    format!("SetDisplayMode {draw:#x} {w} {h} {bpp} {refresh} {flags:#x}")
}
fn set_hwnd(clipper: u32, flags: u32, window: u32) -> String {
    format!("SetHWnd {clipper:#x} {flags:#x} {window:#x}")
}
fn release_clipper(clipper: u32) -> String {
    format!("ReleaseClipper {clipper:#x}")
}
fn set_clipper(surface: u32, clipper: u32) -> String {
    format!("SetClipper {surface:#x} {clipper:#x}")
}
fn get_attached(surface: u32, caps: &[u32; 4]) -> String {
    format!("GetAttachedSurface {surface:#x} {caps:x?}")
}
fn query_interface(draw: u32, iid: &[u32; 4]) -> String {
    format!("QueryInterface {draw:#x} {iid:x?}")
}
fn create_device(d3d: u32, guid: &[u32; 4], surface: u32) -> String {
    format!("CreateDevice {d3d:#x} {guid:x?} {surface:#x}")
}
fn set_viewport(device: u32, viewport: &[u32; 6]) -> String {
    format!("SetViewport {device:#x} {viewport:x?}")
}
fn enum_textures(device: u32, callback: u32, context: u32) -> String {
    format!("EnumTextureFormats {device:#x} {callback:#x} {context:#x}")
}
fn callback(result: u32) -> String {
    format!("  callback {result}")
}
fn set_transform(device: u32, kind: u32, m: &[u32; 16]) -> String {
    format!("SetTransform {device:#x} {kind} {m:x?}")
}
fn surface_desc(surface: u32, desc: &SurfaceDesc) -> String {
    format!("GetSurfaceDesc {surface:#x} {desc:x?}")
}
fn enum_z(d3d: u32, guid: &[u32; 4], callback: u32, context: &PixelFormat) -> String {
    format!("EnumZBufferFormats {d3d:#x} {guid:x?} {callback:#x} {context:x?}")
}
fn add_attached(surface: u32, attached: u32) -> String {
    format!("AddAttachedSurface {surface:#x} {attached:#x}")
}
fn render_target(device: u32, surface: u32, flags: u32) -> String {
    format!("SetRenderTarget {device:#x} {surface:#x} {flags:#x}")
}

#[derive(Default)]
struct Mock {
    log: Vec<String>,
    // (HRESULT, out value) per method in call order; missing = (0, no write).
    answers: BTreeMap<&'static str, VecDeque<(u32, Option<u32>)>>,
    client_rect: [i32; 4],
    display_mode: SurfaceDesc,
    surface_desc: SurfaceDesc,
    texture_formats: Vec<PixelFormat>,
    z_formats: Vec<PixelFormat>,
    // Registry value name -> (result, value written when result is 0).
    values: BTreeMap<Vec<u8>, (u32, u32)>,
}

impl Mock {
    fn with(mut self, method: &'static str, hr: u32, out: Option<u32>) -> Self {
        self.answers.entry(method).or_default().push_back((hr, out));
        self
    }

    fn answer(&mut self, method: &'static str) -> (u32, Option<u32>) {
        self.answers
            .get_mut(method)
            .and_then(VecDeque::pop_front)
            .unwrap_or((0, None))
    }

    fn out(&mut self, method: &'static str, out: &mut u32) -> u32 {
        let (hr, value) = self.answer(method);
        if let Some(value) = value {
            *out = value;
        }
        hr
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn c_text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    text(&bytes[..end])
}

impl CtorCom for Mock {
    fn reg_open_key_ex(
        &mut self,
        key: u32,
        sub_key: &[u8],
        options: u32,
        sam: u32,
        out: &mut u32,
    ) -> u32 {
        self.log.push(format!(
            "RegOpenKeyExA {key:#x} {} {options:#x} {sam:#x}",
            text(sub_key)
        ));
        self.out("RegOpenKeyExA", out)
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
        self.log.push(format!(
            "RegQueryValueExA {key:#x} {} {reserved:#x} {} {:#x} {}",
            text(name),
            kind.is_some(),
            *data,
            *size
        ));
        match self.values.get(name) {
            Some(&(0, value)) => {
                *data = value;
                *size = 4;
                0
            }
            // ERROR_MORE_DATA: the required size is reported, nothing written.
            Some(&(234, needed)) => {
                *size = needed;
                234
            }
            Some(&(result, _)) => result,
            None => 2,
        }
    }

    fn reg_close_key(&mut self, key: u32) -> u32 {
        self.log.push(format!("RegCloseKey {key:#x}"));
        0
    }

    fn malloc(&mut self, size: u32) -> u32 {
        self.log.push(format!("_malloc {size:#x}"));
        self.answer("_malloc").1.unwrap_or(0)
    }

    fn free(&mut self, block: u32) {
        self.log.push(format!("free {block:#x}"));
    }

    fn wsprintf_a(&mut self, buffer: &mut [u8], format: &[u8], argument: u32) -> u32 {
        self.log
            .push(format!("wsprintfA {:?} {argument:#x}", text(format)));
        let out = b"Error No.16\n\0";
        buffer[..out.len()].copy_from_slice(out);
        12
    }

    fn free_library(&mut self, module: u32) -> u32 {
        self.log.push(format!("FreeLibrary {module:#x}"));
        1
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
        self.log.push(format!(
            "CreateFileA {} {access:#x} {share:#x} {security:#x} {disposition:#x} {attributes:#x} {template:#x}",
            text(name)
        ));
        self.answer("CreateFileA").1.unwrap_or(0xffff_ffff)
    }

    fn write_file(
        &mut self,
        file: u32,
        buffer: &[u8],
        count: u32,
        written: &mut u32,
        overlapped: u32,
    ) -> u32 {
        self.log.push(format!(
            "WriteFile {file:#x} {:?} {count} {overlapped:#x}",
            text(&buffer[..count as usize])
        ));
        *written = count;
        1
    }

    fn close_handle(&mut self, handle: u32) -> u32 {
        self.log.push(format!("CloseHandle {handle:#x}"));
        1
    }

    fn message_box_a(&mut self, window: u32, text_: &[u8], caption: &[u8], style: u32) -> u32 {
        self.log.push(format!(
            "MessageBoxA {window:#x} {:?} {} {style:#x}",
            c_text(text_),
            text(caption)
        ));
        1
    }

    fn exit_process(&mut self, code: u32) -> ! {
        self.log.push(format!("ExitProcess {code}"));
        panic!("ExitProcess {code}");
    }

    fn get_client_rect(&mut self, window: u32, rect: &mut [i32; 4]) -> u32 {
        self.log.push(rect_text(window));
        *rect = self.client_rect;
        1
    }

    fn draw_create_clipper(&mut self, draw: u32, flags: u32, out: &mut u32, outer: u32) -> u32 {
        self.log.push(create_clipper(draw, flags, outer));
        self.out("CreateClipper", out)
    }

    fn draw_create_surface(
        &mut self,
        draw: u32,
        desc: &SurfaceDesc,
        out: &mut u32,
        outer: u32,
    ) -> u32 {
        self.log.push(create_surface(draw, desc, outer));
        self.out("CreateSurface", out)
    }

    fn draw_set_cooperative_level(&mut self, draw: u32, window: u32, flags: u32) -> u32 {
        self.log.push(cooperative(draw, window, flags));
        self.answer("SetCooperativeLevel").0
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
        self.log
            .push(set_display_mode(draw, width, height, bpp, refresh, flags));
        self.answer("SetDisplayMode").0
    }

    fn clipper_release(&mut self, clipper: u32) -> u32 {
        self.log.push(release_clipper(clipper));
        0
    }

    fn clipper_set_hwnd(&mut self, clipper: u32, flags: u32, window: u32) -> u32 {
        self.log.push(set_hwnd(clipper, flags, window));
        self.answer("SetHWnd").0
    }

    fn surface_add_attached(&mut self, surface: u32, attached: u32) -> u32 {
        self.log.push(add_attached(surface, attached));
        self.answer("AddAttachedSurface").0
    }

    fn surface_get_attached(&mut self, surface: u32, caps: &[u32; 4], out: &mut u32) -> u32 {
        self.log.push(get_attached(surface, caps));
        self.out("GetAttachedSurface", out)
    }

    fn surface_get_desc(&mut self, surface: u32, desc: &mut SurfaceDesc) -> u32 {
        self.log.push(surface_desc(surface, desc));
        *desc = self.surface_desc;
        self.answer("GetSurfaceDesc").0
    }

    fn surface_set_clipper(&mut self, surface: u32, clipper: u32) -> u32 {
        self.log.push(set_clipper(surface, clipper));
        self.answer("SetClipper").0
    }

    fn d3d_create_device(&mut self, d3d: u32, guid: &[u32; 4], surface: u32, out: &mut u32) -> u32 {
        self.log.push(create_device(d3d, guid, surface));
        self.out("CreateDevice", out)
    }

    fn d3d_enum_zbuffer_formats(
        &mut self,
        d3d: u32,
        guid: &[u32; 4],
        callback_: u32,
        context: &mut PixelFormat,
        each: &mut EnumZFormat<'_>,
    ) -> u32 {
        self.log.push(enum_z(d3d, guid, callback_, context));
        for pf in self.z_formats.clone() {
            let result = each(&pf, context);
            self.log.push(callback(result));
            if result == 0 {
                break;
            }
        }
        self.answer("EnumZBufferFormats").0
    }

    fn device_enum_texture_formats(
        &mut self,
        device: u32,
        callback_: u32,
        context: u32,
        each: &mut EnumTextureFormat<'_>,
    ) -> u32 {
        self.log.push(enum_textures(device, callback_, context));
        for pf in self.texture_formats.clone() {
            let result = each(&pf, context);
            self.log.push(callback(result));
            if result == 0 {
                break;
            }
        }
        self.answer("EnumTextureFormats").0
    }

    fn device_set_render_target(&mut self, device: u32, surface: u32, flags: u32) -> u32 {
        self.log.push(render_target(device, surface, flags));
        self.answer("SetRenderTarget").0
    }

    fn device_set_transform(&mut self, device: u32, kind: u32, m: &[u32; 16]) -> u32 {
        self.log.push(set_transform(device, kind, m));
        self.answer("SetTransform").0
    }

    fn device_set_viewport(&mut self, device: u32, viewport: &[u32; 6]) -> u32 {
        self.log.push(set_viewport(device, viewport));
        self.answer("SetViewport").0
    }

    // Not called by these helpers.
    fn draw_restore_display_mode(&mut self, _: u32) -> u32 {
        unreachable!()
    }
    fn get_system_metrics(&mut self, _: u32) -> u32 {
        unreachable!()
    }
    fn get_dc(&mut self, _: u32) -> u32 {
        unreachable!()
    }
    fn get_device_caps(&mut self, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn release_dc(&mut self, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn surface_release(&mut self, _: u32) -> u32 {
        unreachable!()
    }
    fn surface_delete_attached(&mut self, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn device_release(&mut self, _: u32) -> u32 {
        unreachable!()
    }
    fn device_set_render_state(&mut self, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn device_get_render_state(&mut self, _: u32, _: u32, _: &mut u32) -> u32 {
        unreachable!()
    }
    fn device_begin_state_block(&mut self, _: u32) -> u32 {
        unreachable!()
    }
    fn device_end_state_block(&mut self, _: u32, _: &mut u32) -> u32 {
        unreachable!()
    }
    fn device_get_texture_stage_state(&mut self, _: u32, _: u32, _: u32, _: &mut u32) -> u32 {
        unreachable!()
    }
    fn device_set_texture_stage_state(&mut self, _: u32, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn device_validate(&mut self, _: u32, _: &mut u32) -> u32 {
        unreachable!()
    }
    fn device_delete_state_block(&mut self, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn vertex_buffer_release(&mut self, _: &mut Heap, _: u32) -> u32 {
        unreachable!()
    }
    fn release_texture(&mut self, _: &mut ResourceLists, _: &mut Heap, _: u32) -> u32 {
        unreachable!()
    }
}

impl DriverCom for Mock {
    fn operator_delete(&mut self, block: u32) {
        self.log.push(format!("delete {block:#x}"));
    }

    fn draw_query_interface(&mut self, draw: u32, iid: &[u32; 4], out: &mut u32) -> u32 {
        self.log.push(query_interface(draw, iid));
        self.out("QueryInterface", out)
    }

    fn draw_get_display_mode(&mut self, draw: u32, desc: &mut SurfaceDesc) -> u32 {
        self.log.push(display_mode(draw, desc));
        *desc = self.display_mode;
        self.answer("GetDisplayMode").0
    }

    // Not called by these helpers.
    fn get_active_window(&mut self) -> u32 {
        unreachable!()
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
    fn direct_draw_create_ex(&mut self, _: u32, _: &mut u32, _: &[u32; 4], _: u32) -> u32 {
        unreachable!()
    }
    fn draw_release(&mut self, _: u32) -> u32 {
        unreachable!()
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
    fn draw_get_caps(&mut self, _: u32, _: Option<&mut Caps>, _: Option<&mut Caps>) -> u32 {
        unreachable!()
    }
    fn draw_get_available_vid_mem(
        &mut self,
        _: u32,
        _: &[u32; 4],
        _: &mut u32,
        _: &mut u32,
    ) -> u32 {
        unreachable!()
    }
    fn draw_get_device_identifier(&mut self, _: u32, _: &mut Identifier, _: u32) -> u32 {
        unreachable!()
    }
    fn d3d_enum_devices(&mut self, _: u32, _: u32, _: u32, _: &mut EnumDevice<'_, Self>) -> u32 {
        unreachable!()
    }
    fn d3d_release(&mut self, _: u32) -> u32 {
        unreachable!()
    }
    fn operator_new(&mut self, _: u32) -> u32 {
        unreachable!()
    }
}

fn globals() -> Globals {
    Globals {
        hresult: 0x1234_5678,
        driver_ptr: RECORD,
        draw: DRAW,
        device: 0,
        window: WINDOW,
    }
}

fn heap_with_record(words: &[(u32, u32)]) -> Heap {
    let mut record = vec![0; 0x51c / 4];
    for &(offset, value) in RECORD_WORDS.iter().chain(words) {
        record[offset as usize / 4] = value;
    }
    let mut heap = Heap::default();
    heap.blocks.insert(RECORD, record);
    heap
}

fn data() -> CtorData {
    let mut data = CtorData::default();
    data.dispatch[MATRIX_DIFFERS] = MATRIX_DIFFERS_SSE;
    data
}

fn panic_text(run: impl FnOnce()) -> String {
    let error = catch_unwind(AssertUnwindSafe(run)).expect_err("the call panics");
    error
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| error.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default()
}

fn byte(renderer: &Renderer, offset: usize) -> u8 {
    (renderer[offset / 4] >> (offset % 4 * 8)) as u8
}

// The object before 0x6620: the image with every word this chain writes set
// back to what the constructor left (+0x08..+0x14 zero, +0x18..+0x24 never
// written, +0x28/+0x2c the desktop 3440x1440 of SM_CXSCREEN/SM_CYSCREEN,
// +0xf8..+0x10c never written before 0x6880).
fn object_before_chain() -> Renderer {
    let mut renderer = CTOR_DONE;
    renderer[0x08 / 4..0x18 / 4].fill(0);
    renderer[0x18 / 4..0x28 / 4].fill(FILL);
    renderer[0x28 / 4] = 3440;
    renderer[0x2c / 4] = 1440;
    renderer[0xf8 / 4..0x110 / 4].fill(FILL);
    renderer
}

fn projection_of(renderer: &Renderer) -> ([u32; 16], u32) {
    let viewport = std::array::from_fn(|k| renderer[0x18 / 4 + k] as i32);
    let params = std::array::from_fn(|k| f32::from_bits(renderer[0x38 / 4 + k]));
    let mut inverse_far = 0.0;
    let mut matrix = [0.0; 16];
    projection_matrix(
        &mut { X87Stack::EMPTY },
        viewport,
        &params,
        byte(renderer, 0x118),
        &mut inverse_far,
        &mut matrix,
    );
    (matrix.map(f32::to_bits), inverse_far.to_bits())
}

#[test]
fn launch_replay_matches_capture() {
    let mut renderer = object_before_chain();
    let mut globals = globals();
    let mut data = data();
    let heap = heap_with_record(&[]);
    let mut com = Mock {
        client_rect: [0, 0, 800, 600],
        surface_desc: BACK_DESC,
        texture_formats: TEXTURE_FORMATS.to_vec(),
        z_formats: Z_FORMATS.to_vec(),
        ..Mock::default()
    }
    .with("CreateSurface", 0, Some(PRIMARY))
    .with("CreateClipper", 0, Some(CLIPPER))
    .with("CreateSurface", 0, Some(BACK))
    .with("QueryInterface", 0, Some(D3D))
    .with("CreateDevice", 0, Some(DEVICE))
    .with("CreateSurface", 0, Some(Z));
    let mut mxcsr = 0x1f80;

    set_viewport_6620(&mut renderer, &mut globals, &mut com);
    create_surfaces_8c50(&mut renderer, &mut globals, &mut com);
    let eax = create_device_8e70(
        &mut renderer,
        &mut globals,
        &mut data,
        &heap,
        &mut com,
        THIS,
        &mut mxcsr,
        &mut { X87Stack::EMPTY },
    );
    // 0x1dff0 found the basis equal to itself: no view matrix.
    assert_eq!(eax, 0);
    create_z_buffer_9010(&mut renderer, &mut globals, &heap, &mut com);
    blend_table_6880(&mut renderer, &globals, &heap);

    for (offset, (port, original)) in renderer.iter().zip(CTOR_DONE).enumerate() {
        assert_eq!(*port, original, "object word +{:#x}", offset * 4);
    }
    let relocated: Vec<u32> = FORMATS_AFTER
        .iter()
        .enumerate()
        .map(|(k, &w)| {
            if matches!(k % 17, 7 | 8) && w != 0 {
                w - BASE + 0x1000_0000
            } else {
                w
            }
        })
        .collect();
    assert_eq!(data.formats.concat(), relocated, "texture-format table");
    assert_eq!(globals.device, DEVICE);
    assert_eq!(globals.hresult, 0);
    assert_eq!(mxcsr, 0x1f80);

    let (projection, inverse_far) = projection_of(&CTOR_DONE);
    assert_eq!(inverse_far, CTOR_DONE[0x58 / 4]);
    assert_eq!(projection, PROJECTION);

    let mut primary = [0; 31];
    primary[0] = 0x7c;
    primary[1] = 1;
    primary[18] = 0x20;
    primary[26] = 0x200;
    let mut back = primary;
    back[1] = 7;
    back[2] = 600;
    back[3] = 800;
    back[26] = 0x2040;
    let mut request = [0; 31];
    request[0] = 0x7c;
    let mut z_request = BACK_DESC;
    z_request[1] = 0x1007;
    z_request[26] = 0x2_4000;
    let mut context = [0; 8];
    context.copy_from_slice(&BACK_DESC[18..26]);
    context[0] = 0;
    z_request[18..26].copy_from_slice(&Z_FORMATS[2]);

    let mut expected = vec![
        rect_text(WINDOW),
        cooperative(DRAW, WINDOW, 0x808),
        create_surface(DRAW, &primary, 0),
        create_clipper(DRAW, 0, 0),
        set_hwnd(CLIPPER, 0, WINDOW),
        set_clipper(PRIMARY, CLIPPER),
        release_clipper(CLIPPER),
        create_surface(DRAW, &back, 0),
        query_interface(DRAW, &IID_DIRECT3D7),
        create_device(D3D, &TNL_HAL_DEVICE, BACK),
        set_viewport(DEVICE, &[0, 0, 800, 600, 0, 0x3f80_0000]),
        enum_textures(DEVICE, 0x1000_8fa0, 0),
    ];
    expected.extend((0..26).map(|_| callback(1)));
    expected.extend([
        set_transform(DEVICE, 3, &PROJECTION),
        surface_desc(BACK, &request),
        enum_z(D3D, &TNL_HAL_DEVICE, 0x1000_9130, &context),
        callback(1),
        callback(1),
        callback(0),
        create_surface(DRAW, &z_request, 0),
        add_attached(BACK, Z),
        render_target(DEVICE, BACK, 0),
    ]);
    assert_eq!(com.log, expected);
}

// Words 0x7030 computes from the captured object (viewport {0, 0, 800,
// 600}, near 1.0, far 100.0, fov 1.0, byte +0x118 = 1) under CW 0x007f.
pub(super) const PROJECTION: [u32; 16] = [
    0x3f60_a940,
    0,
    0,
    0,
    0,
    0x3f95_c62b,
    0,
    0,
    0,
    0,
    0x3ef7_f201,
    0x3ef5_7744,
    0,
    0,
    0xbef7_f201,
    0,
];

#[test]
#[ignore = "requires the GOG Ngi32.dll (FPARKAN_GOG_ROOT)"]
fn image_tables_match_gog_dll() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let image = std::fs::read(root.join("Ngi32.dll")).unwrap();
    let word = |rva: u32| -> u32 {
        let pe = u32::from_le_bytes(image[0x3c..0x40].try_into().unwrap()) as usize;
        let sections = u16::from_le_bytes(image[pe + 6..pe + 8].try_into().unwrap()) as usize;
        let optional = u16::from_le_bytes(image[pe + 20..pe + 22].try_into().unwrap()) as usize;
        let table = pe + 24 + optional;
        for k in 0..sections {
            let s = &image[table + 40 * k..table + 40 * k + 40];
            let at = |o: usize| u32::from_le_bytes(s[o..o + 4].try_into().unwrap());
            let (size, va, raw_size, raw) = (at(8), at(12), at(16), at(20));
            if rva >= va && rva < va + size.max(raw_size) {
                let offset = rva - va;
                if offset + 4 > raw_size {
                    return 0;
                }
                let o = (raw + offset) as usize;
                return u32::from_le_bytes(image[o..o + 4].try_into().unwrap());
            }
        }
        panic!("RVA {rva:#x} outside the image");
    };
    let formats: Vec<u32> = (0..9 * 17).map(|k| word(0x34478 + 4 * k)).collect();
    assert_eq!(CtorData::default().formats.concat(), formats);
    for rva in [
        0x3a110, 0x3a15c, 0x3a160, 0x3a164, 0x3a168, 0x3a16c, 0x3a170, 0x3a174, 0x3a178, 0x3a17c,
        0x3a180, 0x3a184, 0x3a188, 0x3a18c, 0x3a190, 0x3a198, 0x3a384,
    ] {
        assert_eq!(word(rva), 0, ".data {rva:#x}");
    }
    assert_eq!(word(0x340ec), 1);

    // 0x66c0 over the 20 descriptors with the captured driver record: the
    // supported words (+0x28) after the constructor (==DESCRIPTORS) are 0 for
    // descriptors 7, 9 and 10 only.
    let renderer = CTOR_DONE;
    let globals = globals();
    let heap = heap_with_record(&[]);
    for index in 0..20 {
        let base = 0x36a30 + 0x2c * index;
        let descriptor: [u32; 11] = std::array::from_fn(|k| word(base + 4 * k as u32));
        let list = descriptor[2] - 0x1000_0000;
        let records: Vec<[u32; 3]> = (0..descriptor[3])
            .map(|j| std::array::from_fn(|k| word(list + 12 * j + 4 * k as u32)))
            .collect();
        let supported = technique_supported_66c0(&renderer, &globals, &heap, &descriptor, &records);
        assert_eq!(
            supported,
            u32::from(![7, 9, 10].contains(&index)),
            "descriptor {index}"
        );
    }
}

// Synthetic vectors from here on: expected values follow the ASM reading.

fn blank() -> Renderer {
    [0; 0x8cc / 4]
}

fn mode_request() -> SurfaceDesc {
    let mut desc = [0; 31];
    desc[0] = 0x7c;
    desc[18] = 0x20;
    desc
}

fn flip_request() -> SurfaceDesc {
    let mut desc = mode_request();
    desc[1] = 0x21;
    desc[5] = 1;
    desc[26] = 0x2218;
    desc
}

#[test]
fn viewport_6620_windowed_uses_client_rect() {
    let mut renderer = blank();
    renderer[0x114 / 4] = 1;
    renderer[0x64 / 4] = 5;
    renderer[0x28 / 4] = 3440;
    let mut globals = globals();
    let mut com = Mock {
        client_rect: [10, 20, 110, 70],
        ..Mock::default()
    }
    .with("SetCooperativeLevel", 0x8876_0091, None);
    let eax = set_viewport_6620(&mut renderer, &mut globals, &mut com);
    assert_eq!(eax, 0x8876_0091);
    assert_eq!(globals.hresult, 0x8876_0091);
    assert_eq!(renderer[0x18 / 4..0x30 / 4], [10, 20, 110, 70, 100, 50]);
    assert_eq!(
        com.log,
        [rect_text(WINDOW), cooperative(DRAW, WINDOW, 0xc0c)]
    );
}

#[test]
fn viewport_6620_fullscreen_levels() {
    for (flags, level) in [
        (0, 0x813),
        (1, 0x817),
        (4, 0xc13),
        (5, 0xc17),
        (0x10, 0x813),
    ] {
        let mut renderer = blank();
        renderer[0x64 / 4] = flags;
        renderer[0x18 / 4..0x28 / 4].fill(FILL);
        renderer[0x28 / 4] = 1024;
        renderer[0x2c / 4] = 768;
        let mut globals = globals();
        let mut com = Mock::default();
        set_viewport_6620(&mut renderer, &mut globals, &mut com);
        assert_eq!(renderer[0x18 / 4..0x30 / 4], [0, 0, 1024, 768, 1024, 768]);
        assert_eq!(
            com.log,
            [cooperative(DRAW, WINDOW, level)],
            "flags {flags:#x}"
        );
        assert_eq!(globals.hresult, 0);
    }
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x66a3")]
fn viewport_6620_null_draw_faults() {
    let mut globals = globals();
    globals.draw = 0;
    set_viewport_6620(&mut blank(), &mut globals, &mut Mock::default());
}

#[test]
fn surfaces_8c50_fullscreen_hardware_sets_mode_and_flip_chain() {
    let mut renderer = blank();
    renderer[0x110 / 4] = 1;
    renderer[0x118 / 4] = 1;
    renderer[0x28 / 4] = 640;
    renderer[0x2c / 4] = 480;
    renderer[0x60 / 4] = 16;
    let mut globals = globals();
    let mut com = Mock::default()
        .with("SetDisplayMode", 0x8876_0001, None)
        .with("CreateSurface", 0x8876_0002, Some(0x100))
        .with("GetAttachedSurface", 0x8876_0003, Some(0x200));
    let eax = create_surfaces_8c50(&mut renderer, &mut globals, &mut com);
    assert_eq!(eax, 0x8876_0003);
    assert_eq!(globals.hresult, 0x8876_0003);
    assert_eq!(renderer[0x0c / 4], 0x100);
    assert_eq!(renderer[0x10 / 4], 0x200);
    assert_eq!(renderer[0x118 / 4], 0x0100_0001);
    assert_eq!(
        com.log,
        [
            set_display_mode(DRAW, 640, 480, 16, 0, 0),
            create_surface(DRAW, &flip_request(), 0),
            get_attached(0x100, &[4, 0, 0, 0]),
        ]
    );
}

#[test]
fn surfaces_8c50_software_device_compares_display_mode() {
    // (mode flags, height, width, bpp, SetDisplayMode expected)
    for (flags, height, width, bpp, set) in [
        (0x1006, 480, 640, 16, false),
        (0x100f, 480, 640, 16, false),
        (0x1004, 480, 640, 16, true),
        (0x0006, 480, 640, 16, true),
        (0x1006, 481, 640, 16, true),
        (0x1006, 480, 641, 16, true),
        (0x1006, 480, 640, 32, true),
    ] {
        let mut renderer = blank();
        renderer[0x28 / 4] = 640;
        renderer[0x2c / 4] = 480;
        renderer[0x60 / 4] = 16;
        let mut mode = [0; 31];
        mode[1] = flags;
        mode[2] = height;
        mode[3] = width;
        mode[21] = bpp;
        let mut globals = globals();
        let mut com = Mock {
            display_mode: mode,
            ..Mock::default()
        }
        .with("CreateSurface", 0, Some(0x100))
        .with("GetAttachedSurface", 0, Some(0x200));
        create_surfaces_8c50(&mut renderer, &mut globals, &mut com);
        let mut expected = vec![display_mode(DRAW, &mode_request())];
        if set {
            expected.push(set_display_mode(DRAW, 640, 480, 16, 0, 0));
        }
        expected.push(create_surface(DRAW, &flip_request(), 0));
        expected.push(get_attached(0x100, &[4, 0, 0, 0]));
        assert_eq!(com.log, expected, "mode {flags:#x} {width}x{height}x{bpp}");
        assert_eq!(byte(&renderer, 0x11b), u8::from(set));
    }
}

#[test]
fn surfaces_8c50_software_windowed_never_sets_mode() {
    let mut renderer = blank();
    renderer[0x114 / 4] = 1;
    renderer[0x28 / 4] = 320;
    renderer[0x2c / 4] = 200;
    let mut globals = globals();
    let mut com = Mock::default()
        .with("GetDisplayMode", 0x8876_0005, None)
        .with("CreateSurface", 0x8876_0006, Some(0x100))
        .with("CreateClipper", 0x8876_0007, Some(0x300))
        .with("SetHWnd", 0x8876_0008, None)
        .with("SetClipper", 0x8876_0009, None)
        .with("CreateSurface", 0x8876_000a, None);
    let eax = create_surfaces_8c50(&mut renderer, &mut globals, &mut com);
    assert_eq!(eax, 0x8876_000a);
    assert_eq!(globals.hresult, 0x8876_000a);
    assert_eq!(renderer[0x0c / 4], 0x100);
    // A failed CreateSurface that writes nothing leaves the field as it was.
    assert_eq!(renderer[0x10 / 4], 0);
    assert_eq!(byte(&renderer, 0x11b), 0);
    let mut primary = mode_request();
    primary[1] = 1;
    primary[26] = 0x200;
    let mut back = primary;
    back[1] = 7;
    back[2] = 200;
    back[3] = 320;
    back[26] = 0x2040;
    assert_eq!(
        com.log,
        [
            display_mode(DRAW, &mode_request()),
            create_surface(DRAW, &primary, 0),
            create_clipper(DRAW, 0, 0),
            set_hwnd(0x300, 0, WINDOW),
            set_clipper(0x100, 0x300),
            release_clipper(0x300),
            create_surface(DRAW, &back, 0),
        ]
    );
}

#[test]
fn surfaces_8c50_null_results_fault() {
    let fullscreen = |com: &mut Mock| {
        let mut renderer = blank();
        renderer[0x110 / 4] = 1;
        create_surfaces_8c50(&mut renderer, &mut globals(), com);
    };
    let windowed = |com: &mut Mock| {
        let mut renderer = blank();
        renderer[0x110 / 4] = 1;
        renderer[0x114 / 4] = 1;
        create_surfaces_8c50(&mut renderer, &mut globals(), com);
    };
    let mut com = Mock::default().with("CreateSurface", 0x8876_0233, None);
    assert!(panic_text(|| fullscreen(&mut com)).contains("RVA 0x8d8c"));
    let mut com = Mock::default().with("CreateSurface", 0, Some(0x100)).with(
        "CreateClipper",
        0x8876_0233,
        None,
    );
    assert!(panic_text(|| windowed(&mut com)).contains("RVA 0x8deb"));
    let mut com = Mock::default()
        .with("CreateSurface", 0x8876_0233, None)
        .with("CreateClipper", 0, Some(0x300));
    assert!(panic_text(|| windowed(&mut com)).contains("RVA 0x8df4"));
    // SetHWnd is still called before the null primary faults.
    assert_eq!(com.log.last(), Some(&set_hwnd(0x300, 0, WINDOW)));
    let mut renderer = blank();
    renderer[0x114 / 4] = 1;
    let mut no_draw = globals();
    no_draw.draw = 0;
    let text = panic_text(|| {
        create_surfaces_8c50(&mut renderer, &mut no_draw, &mut Mock::default());
    });
    assert!(text.contains("RVA 0x8caa"), "{text}");
}

fn device_object() -> Renderer {
    let mut renderer = CTOR_DONE;
    renderer[0x14 / 4] = 0;
    renderer
}

fn device_mock() -> Mock {
    Mock::default()
        .with("QueryInterface", 0x11, Some(D3D))
        .with("CreateDevice", 0x22, Some(DEVICE))
        .with("SetViewport", 0x33, None)
        .with("EnumTextureFormats", 0x44, None)
        .with("SetTransform", 0x55, None)
        .with("SetTransform", 0x66, None)
}

fn device_prefix() -> Vec<String> {
    vec![
        query_interface(DRAW, &IID_DIRECT3D7),
        create_device(D3D, &TNL_HAL_DEVICE, BACK),
        set_viewport(DEVICE, &[0, 0, 800, 600, 0, 0x3f80_0000]),
        enum_textures(DEVICE, ENUM_TEXTURE_FORMAT, 0),
        set_transform(DEVICE, 3, &PROJECTION),
    ]
}

#[test]
fn device_8e70_sends_view_when_basis_has_nan() {
    // (basis word 11, MXCSR after 0x1dff0): a quiet NaN compares unordered
    // silently, a signalling NaN raises the invalid flag.
    for (word, mxcsr_after) in [(0x7fc0_0000, 0x1f80), (0x7f80_0001, 0x1f81)] {
        let mut renderer = device_object();
        renderer[0x87c / 4] = word;
        let mut globals = globals();
        let mut data = data();
        let heap = heap_with_record(&[]);
        let mut com = device_mock();
        let mut mxcsr = 0x1f80;
        let eax = create_device_8e70(
            &mut renderer,
            &mut globals,
            &mut data,
            &heap,
            &mut com,
            THIS,
            &mut mxcsr,
            &mut { X87Stack::EMPTY },
        );
        assert_eq!(eax, 0x66);
        assert_eq!(globals.hresult, 0x66);
        assert_eq!(mxcsr, mxcsr_after);
        let camera = std::array::from_fn(|k| f32::from_bits(renderer[0x850 / 4 + k]));
        let mut view = [0.0; 16];
        crate::ngi32::view_matrix(&mut { X87Stack::EMPTY }, &camera, &mut view);
        let mut expected = device_prefix();
        expected.push(set_transform(DEVICE, 2, &view.map(f32::to_bits)));
        assert_eq!(com.log, expected);
        // The self copy of the basis changes nothing.
        assert_eq!(
            renderer[0x850 / 4..0x890 / 4],
            {
                let mut basis = CTOR_DONE;
                basis[0x87c / 4] = word;
                basis
            }[0x850 / 4..0x890 / 4]
        );
    }
}

#[test]
fn device_8e70_without_basis_skips_fastproc() {
    let mut renderer = device_object();
    renderer[0x840 / 4] = 0;
    // A canary in +0x58 shows 0x7030 rewrites it.
    renderer[0x58 / 4] = FILL;
    let mut globals = globals();
    let mut data = data();
    data.dispatch[MATRIX_DIFFERS] = 0;
    let heap = heap_with_record(&[]);
    let mut com = device_mock();
    let eax = create_device_8e70(
        &mut renderer,
        &mut globals,
        &mut data,
        &heap,
        &mut com,
        THIS,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
    );
    assert_eq!(eax, 0x55);
    assert_eq!(globals.hresult, 0x55);
    assert_eq!(renderer[0x58 / 4], 0x3c23_d70a);
    assert_eq!(renderer[0x14 / 4], D3D);
    assert_eq!(com.log, device_prefix());
}

#[test]
fn device_8e70_flat_projection_when_byte_118_is_zero() {
    let mut renderer = device_object();
    renderer[0x118 / 4] = 0;
    renderer[0x40 / 4..0x50 / 4].copy_from_slice(&[
        0xc2c8_0000,
        0xc248_0000,
        0x4348_0000,
        0x42c8_0000,
    ]);
    let mut globals = globals();
    let mut data = data();
    let heap = heap_with_record(&[]);
    let mut com = device_mock();
    create_device_8e70(
        &mut renderer,
        &mut globals,
        &mut data,
        &heap,
        &mut com,
        THIS,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
    );
    let (projection, _) = projection_of(&renderer);
    assert_eq!(projection[11], 0x3f80_0000);
    assert_eq!(com.log[4], set_transform(DEVICE, 3, &projection));
}

#[test]
fn device_8e70_failures() {
    let run = |com: &mut Mock, data: &mut CtorData, matrix_differs: u32| {
        let mut renderer = device_object();
        data.dispatch[MATRIX_DIFFERS] = matrix_differs;
        create_device_8e70(
            &mut renderer,
            &mut globals(),
            data,
            &heap_with_record(&[]),
            com,
            THIS,
            &mut 0x1f80,
            &mut { X87Stack::EMPTY },
        );
    };
    // CreateDevice fails without a device: no SetViewport, the found flags are
    // still cleared, then EnumTextureFormats faults on the null device.
    let mut data = data();
    for entry in data.formats.iter_mut() {
        entry[6] = 1;
    }
    let mut com = Mock::default().with("QueryInterface", 0, Some(D3D)).with(
        "CreateDevice",
        0x8876_0001,
        None,
    );
    let text = panic_text(|| run(&mut com, &mut data, MATRIX_DIFFERS_SSE));
    assert!(text.contains("RVA 0x8f18"), "{text}");
    assert!(data.formats.iter().all(|entry| entry[6] == 0));
    assert_eq!(
        com.log,
        [
            query_interface(DRAW, &IID_DIRECT3D7),
            create_device(D3D, &TNL_HAL_DEVICE, BACK)
        ]
    );
    let mut com = Mock::default().with("QueryInterface", 0x8000_4002, None);
    let text = panic_text(|| run(&mut com, &mut CtorData::default(), MATRIX_DIFFERS_SSE));
    assert!(text.contains("RVA 0x8e95"), "{text}");
    let mut com = device_mock();
    let text = panic_text(|| run(&mut com, &mut CtorData::default(), 0x1002_5f70));
    assert!(
        text.contains("RVA 0x8f5b") && text.contains("0x10025f70"),
        "{text}"
    );
    let mut no_draw = globals();
    no_draw.draw = 0;
    let text = panic_text(|| {
        create_device_8e70(
            &mut device_object(),
            &mut no_draw,
            &mut CtorData::default(),
            &heap_with_record(&[]),
            &mut Mock::default(),
            THIS,
            &mut 0x1f80,
            &mut { X87Stack::EMPTY },
        );
    });
    assert!(text.contains("RVA 0x8e7f"), "{text}");
}

#[test]
fn texture_format_8fa0_marks_every_free_match() {
    let mut formats: FormatTable = [[0; 17]; 9];
    let template = [0x41, 0x10, 0xf00, 0xf0, 0xf, 0xf000];
    formats[1][..6].copy_from_slice(&template);
    formats[2][..6].copy_from_slice(&template);
    formats[3][..6].copy_from_slice(&template);
    formats[3][6] = 1;
    formats[4][..6].copy_from_slice(&[0x41, 0x10, 0xf00, 0xf0, 0xf, 0]);
    // dwFourCC (word 2) is not compared.
    let pf = [0x20, 0x41, 0x1234, 0x10, 0xf00, 0xf0, 0xf, 0xf000];
    assert_eq!(texture_format_8fa0(&mut formats, &pf, 0x77), 1);
    for (index, entry) in formats.iter().enumerate() {
        let found = matches!(index, 1..=3);
        assert_eq!(entry[6], u32::from(found), "entry {index}");
        let copied = if matches!(index, 1 | 2) { pf } else { [0; 8] };
        assert_eq!(entry[9..17], copied, "entry {index}");
    }
    let before = formats;
    assert_eq!(
        texture_format_8fa0(&mut formats, &[0x20, 0x40, 0, 0x10, 0, 0, 0, 0], 0),
        1
    );
    assert_eq!(formats, before);
}

#[test]
fn z_format_9130_takes_the_first_equal_depth() {
    let mut context = [0, 0x40, 0, 0x20, 0xff_0000, 0xff00, 0xff, 0];
    assert_eq!(z_format_9130(&Z_FORMATS[0], &mut context), 1);
    assert_eq!(context, [0, 0x40, 0, 0x20, 0xff_0000, 0xff00, 0xff, 0]);
    assert_eq!(z_format_9130(&Z_FORMATS[2], &mut context), 0);
    assert_eq!(context, Z_FORMATS[2]);
}

fn z_object(hardware: u32) -> Renderer {
    let mut renderer = blank();
    renderer[0x10 / 4] = BACK;
    renderer[0x14 / 4] = D3D;
    renderer[0x110 / 4] = hardware;
    renderer
}

fn z_globals() -> Globals {
    let mut globals = globals();
    globals.device = DEVICE;
    globals
}

#[test]
fn z_buffer_9010_skips_without_z_on_zbufferless_hsr() {
    let heap = heap_with_record(&[(0x45c, 0x0c73_e1b3)]);
    let mut renderer = z_object(1);
    let mut globals = z_globals();
    let mut com = Mock::default();
    let eax = create_z_buffer_9010(&mut renderer, &mut globals, &heap, &mut com);
    assert_eq!(eax, RECORD);
    assert!(com.log.is_empty());
    assert_eq!(globals.hresult, 0x1234_5678);
}

#[test]
fn z_buffer_9010_retries_with_16_bits() {
    let heap = heap_with_record(&[]);
    let mut renderer = z_object(1);
    let mut globals = z_globals();
    let mut com = Mock {
        surface_desc: BACK_DESC,
        z_formats: vec![Z_FORMATS[0]],
        ..Mock::default()
    }
    .with("EnumZBufferFormats", 0x8876_0001, None)
    .with("EnumZBufferFormats", 0x8876_0002, None)
    .with("CreateSurface", 0x8876_0003, Some(Z))
    .with("AddAttachedSurface", 0x8876_0004, None)
    .with("SetRenderTarget", 0x8876_0005, None);
    let eax = create_z_buffer_9010(&mut renderer, &mut globals, &heap, &mut com);
    assert_eq!(eax, 0x8876_0005);
    assert_eq!(globals.hresult, 0x8876_0005);
    assert_eq!(renderer[0x08 / 4], Z);
    let mut request = [0; 31];
    request[0] = 0x7c;
    let first = [0, 0x40, 0, 0x20, 0xff_0000, 0xff00, 0xff, 0];
    let mut second = first;
    second[3] = 16;
    let mut z_request = BACK_DESC;
    z_request[1] = 0x1007;
    z_request[26] = 0x2_4000;
    z_request[18..26].copy_from_slice(&Z_FORMATS[0]);
    assert_eq!(
        com.log,
        [
            surface_desc(BACK, &request),
            enum_z(D3D, &TNL_HAL_DEVICE, ENUM_Z_FORMAT, &first),
            callback(1),
            enum_z(D3D, &TNL_HAL_DEVICE, ENUM_Z_FORMAT, &second),
            callback(0),
            create_surface(DRAW, &z_request, 0),
            add_attached(BACK, Z),
            render_target(DEVICE, BACK, 0),
        ]
    );
}

#[test]
fn z_buffer_9010_creates_the_surface_without_a_format() {
    // Software device: system memory. No format matches either pass; the
    // DDERR_NOZBUFFERHW store is overwritten by CreateSurface's result.
    let heap = heap_with_record(&[]);
    let mut renderer = z_object(0);
    let mut globals = z_globals();
    let mut com = Mock {
        surface_desc: BACK_DESC,
        z_formats: vec![[0x20, 0x400, 0, 24, 0, 0xff_ffff, 0, 0]],
        ..Mock::default()
    }
    .with("CreateSurface", 0x8876_0003, None);
    create_z_buffer_9010(&mut renderer, &mut globals, &heap, &mut com);
    assert_eq!(globals.hresult, 0);
    let mut z_request = BACK_DESC;
    z_request[1] = 0x1007;
    z_request[26] = 0x2_0800;
    z_request[18] = 0;
    z_request[21] = 16;
    assert_eq!(com.log[5], create_surface(DRAW, &z_request, 0));
    assert_eq!(com.log[6], add_attached(BACK, 0));
}

#[test]
fn z_buffer_9010_null_interfaces_fault() {
    let heap = heap_with_record(&[]);
    for (field, rva) in [(0x10, "0x9047"), (0x14, "0x9097")] {
        let mut renderer = z_object(1);
        renderer[field / 4] = 0;
        let text = panic_text(|| {
            create_z_buffer_9010(&mut renderer, &mut z_globals(), &heap, &mut Mock::default());
        });
        assert!(text.contains(rva), "{text}");
    }
    let mut no_device = z_globals();
    no_device.device = 0;
    let text = panic_text(|| {
        create_z_buffer_9010(
            &mut z_object(1),
            &mut no_device,
            &heap,
            &mut Mock::default(),
        );
    });
    assert!(text.contains("0x9117"), "{text}");
    let mut no_draw = z_globals();
    no_draw.draw = 0;
    let text = panic_text(|| {
        create_z_buffer_9010(&mut z_object(1), &mut no_draw, &heap, &mut Mock::default());
    });
    assert!(text.contains("0x90e9"), "{text}");
}

#[test]
fn technique_66c0_branches() {
    let heap = heap_with_record(&[(0x4cc, !0x10)]);
    let globals = globals();
    let mut renderer = blank();
    renderer[0x7c / 4] = 4;
    let descriptor = |mask: u32, count: u32| [0, 0, 0, count, mask, 0, 0, 0, 0, 0, 0];
    let check = |renderer: &Renderer, mask: u32, records: &[[u32; 3]]| {
        technique_supported_66c0(
            renderer,
            &globals,
            &heap,
            &descriptor(mask, records.len() as u32),
            records,
        )
    };
    let render_state = u32::MAX;
    // Driver class 1 against the mask.
    assert_eq!(check(&renderer, 2, &[]), 0);
    assert_eq!(check(&renderer, 1, &[]), 0);
    renderer[0x7c / 4] = 8;
    assert_eq!(check(&renderer, 1, &[]), 1);
    renderer[0x7c / 4] = 4;
    // COLOROP DISABLE lowers the last stage; a later higher one does not.
    assert_eq!(check(&renderer, 0x3f, &[[2, 1, 1]]), 1);
    assert_eq!(check(&renderer, 0x3f, &[[5, 1, 1]]), 0);
    assert_eq!(check(&renderer, 0x3f, &[[5, 1, 1], [6, 1, 1]]), 0);
    assert_eq!(check(&renderer, 0x3f, &[[3, 1, 1], [2, 1, 1]]), 1);
    assert_eq!(check(&renderer, 0x3f, &[[render_state, 1, 1]]), 0);
    // ALPHAOP DISABLE does not lower it.
    assert_eq!(check(&renderer, 0x3f, &[[0, 4, 1]]), 0);
    // Op caps: value 5 needs bit 4.
    assert_eq!(check(&renderer, 0x3f, &[[0, 1, 1], [0, 4, 5]]), 0);
    assert_eq!(check(&renderer, 0x3f, &[[0, 1, 1], [0, 1, 5]]), 0);
    assert_eq!(check(&renderer, 0x3f, &[[0, 1, 1], [0, 2, 5]]), 1);
    assert_eq!(
        check(&renderer, 0x3f, &[[0, 1, 1], [render_state, 4, 5]]),
        1
    );
    // Values 0 and above 0x18 are not checked, 0x18 tests bit 23.
    assert_eq!(
        check(&renderer, 0x3f, &[[0, 1, 1], [0, 1, 0], [0, 1, 0x19]]),
        1
    );
    let no_bit_23 = heap_with_record(&[(0x4cc, !0x80_0000)]);
    let records = [[0, 1, 1], [0, 4, 0x18]];
    assert_eq!(
        technique_supported_66c0(&renderer, &globals, &no_bit_23, &descriptor(1, 2), &records),
        0
    );
    let text = panic_text(|| {
        technique_supported_66c0(&renderer, &globals, &heap, &descriptor(1, 3), &records);
    });
    assert!(text.contains("RVA 0x6700"), "{text}");
}

#[test]
fn blend_table_6880_branches() {
    // (src blend caps, dst blend caps, class, words +0xf8..+0x10c, EAX)
    for (src, dst, class, words, eax) in [
        (0x1fff, 0x1fff, 1, [1, 1, 1, 1, 1, 1], 0x20),
        (0x10, 0x01, 1, [1, 1, 0, 0, 0, 0], 0),
        (0x10, 0x22, 1, [1, 0, 1, 0, 1, 0], 0x20),
        (0x01, 0x04, 1, [1, 0, 0, 1, 0, 0], 0),
        (0x100, 0x04, 1, [1, 0, 0, 0, 0, 1], 0),
        (0x10, 0x02, 2, [1, 0, 0, 0, 0, 0], 0),
        (0, 0x3f, 1, [1, 0, 0, 0, 0, 0], 0),
    ] {
        let heap = heap_with_record(&[(0x464, src), (0x468, dst), (0x50c, class)]);
        let mut renderer = blank();
        renderer[0xf8 / 4..0x110 / 4].fill(FILL);
        let result = blend_table_6880(&mut renderer, &globals(), &heap);
        assert_eq!(
            renderer[0xf8 / 4..0x110 / 4],
            words,
            "{src:#x} {dst:#x} {class}"
        );
        assert_eq!(result, eax, "{src:#x} {dst:#x} {class}");
    }
}

#[test]
fn aligned_block_2a10_and_2b50() {
    let mut data = data();
    let mut heap = Heap::default();
    let mut com = Mock::default().with("_malloc", 0, Some(0x0317_4834));
    let block = aligned_malloc_2a10(&mut data, &mut heap, &mut com, 0x800, 0x10);
    assert_eq!(block, 0x0317_4840);
    assert_eq!(heap.word(0x0317_483c, 0), 0x0317_4834);
    assert_eq!(heap.blocks[&0x0317_4834].len(), 0x814 / 4);
    aligned_free_2b50(&mut heap, &mut com, 0);
    aligned_free_2b50(&mut heap, &mut com, block);
    assert!(heap.blocks.is_empty());
    assert_eq!(com.log, ["_malloc 0x814", "free 0x3174834"]);
}

#[test]
fn aligned_malloc_2a10_failed_malloc_faults() {
    let mut com = Mock::default();
    let text = panic_text(|| {
        aligned_malloc_2a10(&mut data(), &mut Heap::default(), &mut com, 0x800, 0x10);
    });
    assert!(
        text.contains("RVA 0x2b3c") && text.contains("0xc"),
        "{text}"
    );
}

#[test]
fn aligned_malloc_2a10_zero_size_reaches_the_error_exit() {
    let mut com = Mock::default().with("_malloc", 0, Some(0x0040_0000));
    let text = panic_text(|| {
        aligned_malloc_2a10(&mut data(), &mut Heap::default(), &mut com, 0, 0x10);
    });
    // The engine shutdown calls after wsprintfA have no port yet.
    assert!(
        text.contains("RVA 0x2a4d") && text.contains("0x4990"),
        "{text}"
    );
    assert_eq!(
        com.log,
        ["_malloc 0x14", "wsprintfA \"Error No.%ld\\n\" 0x10"]
    );
}

fn query(key: u32, name: &str, value: u32, size: u32) -> String {
    format!("RegQueryValueExA {key:#x} {name} 0x0 false {value:#x} {size}")
}

#[test]
fn registry_2b70_without_key_changes_nothing() {
    let mut data = data();
    let mut drivers = Drivers::default();
    let mut com = Mock::default().with("RegOpenKeyExA", 2, None);
    read_registry_2b70(&mut data, &mut drivers, &mut com, 1);
    assert_eq!(data, self::data());
    assert_eq!(drivers, Drivers::default());
    assert_eq!(
        com.log,
        ["RegOpenKeyExA 0x80000001 Software\\Nikita\\NgiTool 0x0 0x20019"]
    );
}

#[test]
fn registry_2b70_reads_each_value() {
    let mut data = data();
    data.dispatch[DISABLE_DSOUND] = 0x33;
    let mut drivers = Drivers::default();
    let mut com = Mock::default().with("RegOpenKeyExA", 0, Some(0x1234));
    for (name, value) in [
        ("Disable MultiTexturing", 5),
        ("DisableMipmap", 6),
        ("Force 16-bit textures", 7),
        ("UseFirstCard", 0),
        ("DisableD3DCalls", 9),
        ("DisableDSound", 10),
    ] {
        com.values.insert(name.as_bytes().to_vec(), (0, value));
    }
    read_registry_2b70(&mut data, &mut drivers, &mut com, 0);
    assert_eq!(
        [
            data.dispatch[DISABLE_MULTITEXTURING],
            data.dispatch[DISABLE_MIPMAP],
            data.dispatch[FORCE_16_BIT],
            drivers.use_first_card,
            data.dispatch[DISABLE_D3D_CALLS],
            data.dispatch[DISABLE_DSOUND],
        ],
        [5, 6, 7, 0, 9, 0x33]
    );
    assert_eq!(
        com.log,
        [
            "RegOpenKeyExA 0x80000001 Software\\Nikita\\NgiTool 0x0 0x20019".to_owned(),
            query(0x1234, "Disable MultiTexturing", 0, 4),
            query(0x1234, "DisableMipmap", 0, 4),
            query(0x1234, "Force 16-bit textures", 0, 4),
            query(0x1234, "UseFirstCard", 1, 4),
            query(0x1234, "DisableD3DCalls", 0, 4),
            "RegCloseKey 0x1234".to_owned(),
        ]
    );
}

#[test]
fn registry_2b70_shares_the_size_word() {
    let mut data = data();
    data.dispatch[DISABLE_MIPMAP] = 3;
    let mut drivers = Drivers::default();
    let mut com = Mock::default().with("RegOpenKeyExA", 0, Some(0x1234));
    com.values
        .insert(b"Disable MultiTexturing".to_vec(), (234, 8));
    read_registry_2b70(&mut data, &mut drivers, &mut com, 0);
    // An absent value leaves the global as it was.
    assert_eq!(data.dispatch[DISABLE_MIPMAP], 3);
    assert_eq!(com.log[2], query(0x1234, "DisableMipmap", 3, 8));
    assert_eq!(com.log[5], query(0x1234, "DisableD3DCalls", 0, 8));
}

#[test]
fn registry_2b70_force_cpu() {
    for cpu in 0..=8_u32 {
        let mut data = data();
        let mut drivers = Drivers::default();
        let mut com = Mock::default().with("RegOpenKeyExA", 0, Some(0x1234));
        com.values.insert(b"DisableDSound".to_vec(), (0, 0x44));
        com.values.insert(b"ForceCpu".to_vec(), (0, cpu));
        read_registry_2b70(&mut data, &mut drivers, &mut com, 1);
        let expected = [
            u32::from(matches!(cpu, 2 | 4 | 5 | 6)),
            u32::from(matches!(cpu, 3..=6)),
            u32::from(cpu == 7),
            u32::from(matches!(cpu, 5 | 6)),
            u32::from(cpu == 6),
            1,
        ];
        assert_eq!(
            data.dispatch[FORCE_CPU..FORCE_CPU + 6],
            expected,
            "ForceCpu {cpu}"
        );
        assert_eq!(data.dispatch[DISABLE_DSOUND], 0x44);
        // The ForceCpu query starts from the DisableDSound value.
        assert_eq!(com.log[7], query(0x1234, "ForceCpu", 0x44, 4));
        assert_eq!(com.log[8], "RegCloseKey 0x1234");
    }
    let mut data = data();
    data.dispatch[FORCE_CPU..FORCE_CPU + 6].fill(9);
    let mut com = Mock::default().with("RegOpenKeyExA", 0, Some(0x1234));
    read_registry_2b70(&mut data, &mut Drivers::default(), &mut com, 1);
    assert_eq!(data.dispatch[FORCE_CPU..FORCE_CPU + 6], [9; 6]);
    assert_eq!(com.log.len(), 9);
}

#[test]
fn technique_66c0_on_the_captured_driver() {
    // Descriptor 0 (list RVA 0x347d0, Appendix A), 7 (mask 0x1c) and 12
    // (list RVA 0x35ef8): the constructor left their supported words 1, 0, 1.
    let globals = globals();
    let heap = heap_with_record(&[]);
    let disable = |stage: u32| [[stage, 4, 1], [stage, 1, 1]];
    let mut list_0 = vec![
        [0, 18, 1],
        [0, 17, 1],
        [0, 16, 1],
        [u32::MAX, 15, 1],
        [u32::MAX, 25, 7],
    ];
    list_0.extend((0..8).flat_map(disable));
    let mut list_12 = vec![
        [0, 18, 1],
        [0, 17, 1],
        [0, 16, 1],
        [u32::MAX, 15, 1],
        [u32::MAX, 25, 7],
        [0, 5, 0],
        [0, 6, 2],
        [0, 4, 2],
        [0, 2, 2],
        [0, 3, 0],
        [0, 1, 4],
    ];
    list_12.extend((1..8).flat_map(disable));
    let descriptor_0 = [0, 0, 0x1003_47d0, 0x15, 0x3f, 0, 3, 3, 3, 3, 1];
    let descriptor_7 = [4, 2, 0x1003_5310, 0x4a, 0x1c, 0, 0, 1, 3, 3, 1];
    let descriptor_12 = [7, 1, 0x1003_5ef8, 0x19, 0x23, 0, 0, 3, 3, 3, 1];
    assert_eq!(list_0.len(), 0x15);
    assert_eq!(list_12.len(), 0x19);
    assert_eq!(
        technique_supported_66c0(&CTOR_DONE, &globals, &heap, &descriptor_0, &list_0),
        1
    );
    assert_eq!(
        technique_supported_66c0(&CTOR_DONE, &globals, &heap, &descriptor_7, &[]),
        0
    );
    assert_eq!(
        technique_supported_66c0(&CTOR_DONE, &globals, &heap, &descriptor_12, &list_12),
        1
    );
}
