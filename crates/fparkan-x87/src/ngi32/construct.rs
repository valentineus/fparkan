//! Ngi32.dll helpers of the renderer constructor 0x5e10: aligned block,
//! registry read, viewport and cooperative level, primary and back surfaces,
//! Direct3D device with its texture formats and projection, Z buffer,
//! technique capability check and blend-mode table.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! Win32, the CRT heap, DirectDraw 7 and Direct3D 7 are reached through
//! [`CtorCom`] with the original arguments in the original order. The
//! enumeration callbacks 0x8fa0 and 0x9130 are passed as closures that the
//! adapter calls once per format, in the runtime's order, stopping when one
//! returns 0. The renderer object is a [`Renderer`] whose address is `this`;
//! the driver record is read from [`Heap`] at `Globals::driver_ptr`; the
//! .data words of the chain are [`CtorData`]. None of these functions checks
//! an HRESULT. Where the original dereferences a null interface or an
//! unmapped address the port panics with the RVA of the faulting instruction.

use super::driver::{DriverCom, Drivers, Heap, SurfaceDesc, IID_DIRECT3D7};
use super::fast::matrix_differs_1dff0;
use super::render::{Globals, Renderer};
use super::technique::{DESCRIPTORS, FILTER_ROWS, RECORD_LISTS, RECORD_LIST_WORDS};
use super::{projection_matrix, view_matrix};
use crate::X87Stack;

/// DDPIXELFORMAT (0x20 bytes) as dwords.
pub type PixelFormat = [u32; 8];
/// Ngi32.dll texture-format table, .data 0x34478, 9 entries of 0x44 bytes:
/// [0] DDPF flags, [1] bit count, [2..5] R/G/B/A masks, [6] found flag,
/// [7], [8] converter VAs, [9..16] DDPIXELFORMAT copied by 0x8fa0.
pub type FormatTable = [[u32; 0x44 / 4]; 9];

/// VA of the `LPD3DENUMPIXELFORMATSCALLBACK` 0x8fa0.
pub const ENUM_TEXTURE_FORMAT: u32 = 0x1000_8fa0;
/// VA of the `LPD3DENUMPIXELFORMATSCALLBACK` 0x9130.
pub const ENUM_Z_FORMAT: u32 = 0x1000_9130;
/// VA of the SSE FastProc 0x1dff0 ("matrix differs") as stored in .data 0x3a110.
pub const MATRIX_DIFFERS_SSE: u32 = 0x1001_dff0;

// Ngi32.dll .data 0x343b8
const REGISTRY_KEY: &[u8] = b"Software\\Nikita\\NgiTool";
// Ngi32.dll .data 0x343a0
const DISABLE_MULTITEXTURING_NAME: &[u8] = b"Disable MultiTexturing";
// Ngi32.dll .data 0x34390
const DISABLE_MIPMAP_NAME: &[u8] = b"DisableMipmap";
// Ngi32.dll .data 0x34378
const FORCE_16_BIT_TEXTURES: &[u8] = b"Force 16-bit textures";
// Ngi32.dll .data 0x34368
const USE_FIRST_CARD: &[u8] = b"UseFirstCard";
// Ngi32.dll .data 0x34358
const DISABLE_D3D_CALLS_NAME: &[u8] = b"DisableD3DCalls";
// Ngi32.dll .data 0x34348
const DISABLE_DSOUND_NAME: &[u8] = b"DisableDSound";
// Ngi32.dll .data 0x3433c
const FORCE_CPU_NAME: &[u8] = b"ForceCpu";
// Ngi32.dll .data 0x3432c
const ERROR_FORMAT: &[u8] = b"Error No.%ld\n";
// Ngi32.dll .data 0x342fc
const MAILSLOT: &[u8] = b"\\\\.\\mailslot\\ndebug";
// Ngi32.dll .data 0x34310
const ERROR_CAPTION: &[u8] = b"Nikita Game Interface Error";

/// `LPD3DENUMPIXELFORMATSCALLBACK` of EnumTextureFormats: format, context.
pub type EnumTextureFormat<'a> = dyn FnMut(&PixelFormat, u32) -> u32 + 'a;
/// `LPD3DENUMPIXELFORMATSCALLBACK` of EnumZBufferFormats: format and the
/// DDPIXELFORMAT the context points to.
pub type EnumZFormat<'a> = dyn FnMut(&PixelFormat, &mut PixelFormat) -> u32 + 'a;

/// Win32, CRT, DirectDraw 7 and Direct3D 7 calls of the construction and
/// release chain, on top of the enumeration calls of [`DriverCom`]
/// (GetActiveWindow, DirectDrawCreateEx, the DirectDraw enumerations,
/// QueryInterface, GetDisplayMode, the IDirectDraw7 and IDirect3D7 Release,
/// operator new and delete). Handles are opaque; HRESULTs and BOOLs are
/// returned as raw dwords. Constant C strings are passed without their NUL;
/// stack buffers are passed whole.
pub trait CtorCom: DriverCom {
    /// RegOpenKeyExA (IAT 0x31000).
    fn reg_open_key_ex(
        &mut self,
        key: u32,
        sub_key: &[u8],
        options: u32,
        sam: u32,
        out: &mut u32,
    ) -> u32;
    /// RegQueryValueExA (IAT 0x31004). `data` is a 4-byte stack local; an
    /// adapter that would write more than 4 bytes (possible after an earlier
    /// ERROR_MORE_DATA raised `size`) must panic naming RVA 0x2b70.
    fn reg_query_value_ex(
        &mut self,
        key: u32,
        name: &[u8],
        reserved: u32,
        kind: Option<&mut u32>,
        data: &mut u32,
        size: &mut u32,
    ) -> u32;
    /// RegCloseKey (IAT 0x31008).
    fn reg_close_key(&mut self, key: u32) -> u32;
    /// CRT _malloc (RVA 0x2a795): block address or 0.
    fn malloc(&mut self, size: u32) -> u32;
    /// CRT free (RVA 0x2a847).
    fn free(&mut self, block: u32);
    /// wsprintfA (IAT 0x31154) with one argument.
    fn wsprintf_a(&mut self, buffer: &mut [u8], format: &[u8], argument: u32) -> u32;
    /// FreeLibrary (IAT 0x31048).
    fn free_library(&mut self, module: u32) -> u32;
    /// CreateFileA (IAT 0x31040).
    #[allow(clippy::too_many_arguments)]
    fn create_file_a(
        &mut self,
        name: &[u8],
        access: u32,
        share: u32,
        security: u32,
        disposition: u32,
        attributes: u32,
        template: u32,
    ) -> u32;
    /// WriteFile (IAT 0x3103c). `buffer` is the whole stack buffer; `count`
    /// bytes of it are written.
    fn write_file(
        &mut self,
        file: u32,
        buffer: &[u8],
        count: u32,
        written: &mut u32,
        overlapped: u32,
    ) -> u32;
    /// CloseHandle (IAT 0x31038).
    fn close_handle(&mut self, handle: u32) -> u32;
    /// MessageBoxA (IAT 0x31140). `text` is the whole NUL-terminated buffer.
    fn message_box_a(&mut self, window: u32, text: &[u8], caption: &[u8], style: u32) -> u32;
    /// ExitProcess (IAT 0x31044).
    fn exit_process(&mut self, code: u32) -> !;
    /// GetClientRect (IAT 0x31144).
    fn get_client_rect(&mut self, window: u32, rect: &mut [i32; 4]) -> u32;
    /// IDirectDraw7::CreateClipper (+0x10).
    fn draw_create_clipper(&mut self, draw: u32, flags: u32, out: &mut u32, outer: u32) -> u32;
    /// IDirectDraw7::CreateSurface (+0x18).
    fn draw_create_surface(
        &mut self,
        draw: u32,
        desc: &SurfaceDesc,
        out: &mut u32,
        outer: u32,
    ) -> u32;
    /// IDirectDraw7::RestoreDisplayMode (+0x4c).
    fn draw_restore_display_mode(&mut self, draw: u32) -> u32;
    /// IDirectDraw7::SetCooperativeLevel (+0x50).
    fn draw_set_cooperative_level(&mut self, draw: u32, window: u32, flags: u32) -> u32;
    /// IDirectDraw7::SetDisplayMode (+0x54).
    fn draw_set_display_mode(
        &mut self,
        draw: u32,
        width: u32,
        height: u32,
        bpp: u32,
        refresh: u32,
        flags: u32,
    ) -> u32;
    /// IDirectDrawClipper::Release (+0x08).
    fn clipper_release(&mut self, clipper: u32) -> u32;
    /// IDirectDrawClipper::SetHWnd (+0x20).
    fn clipper_set_hwnd(&mut self, clipper: u32, flags: u32, window: u32) -> u32;
    /// IDirectDrawSurface7::AddAttachedSurface (+0x0c).
    fn surface_add_attached(&mut self, surface: u32, attached: u32) -> u32;
    /// IDirectDrawSurface7::GetAttachedSurface (+0x30).
    fn surface_get_attached(&mut self, surface: u32, caps: &[u32; 4], out: &mut u32) -> u32;
    /// IDirectDrawSurface7::GetSurfaceDesc (+0x58).
    fn surface_get_desc(&mut self, surface: u32, desc: &mut SurfaceDesc) -> u32;
    /// IDirectDrawSurface7::SetClipper (+0x70).
    fn surface_set_clipper(&mut self, surface: u32, clipper: u32) -> u32;
    /// IDirect3D7::CreateDevice (+0x10). `guid` is the 16 bytes the REFCLSID
    /// points to.
    fn d3d_create_device(&mut self, d3d: u32, guid: &[u32; 4], surface: u32, out: &mut u32) -> u32;
    /// IDirect3D7::EnumZBufferFormats (+0x18). `context` is the DDPIXELFORMAT
    /// lpContext points to; the adapter passes it to `each`.
    fn d3d_enum_zbuffer_formats(
        &mut self,
        d3d: u32,
        guid: &[u32; 4],
        callback: u32,
        context: &mut PixelFormat,
        each: &mut EnumZFormat<'_>,
    ) -> u32;
    /// IDirect3DDevice7::EnumTextureFormats (+0x10).
    fn device_enum_texture_formats(
        &mut self,
        device: u32,
        callback: u32,
        context: u32,
        each: &mut EnumTextureFormat<'_>,
    ) -> u32;
    /// IDirect3DDevice7::SetRenderTarget (+0x20).
    fn device_set_render_target(&mut self, device: u32, surface: u32, flags: u32) -> u32;
    /// IDirect3DDevice7::SetTransform (+0x2c).
    fn device_set_transform(&mut self, device: u32, kind: u32, m: &[u32; 16]) -> u32;
    /// IDirect3DDevice7::SetViewport (+0x34). D3DVIEWPORT7 as dwords.
    fn device_set_viewport(&mut self, device: u32, viewport: &[u32; 6]) -> u32;
    /// GetSystemMetrics (IAT 0x31158).
    fn get_system_metrics(&mut self, index: u32) -> u32;
    /// GetDC (IAT 0x3115c).
    fn get_dc(&mut self, window: u32) -> u32;
    /// GetDeviceCaps (GDI32, IAT 0x31014).
    fn get_device_caps(&mut self, dc: u32, index: u32) -> u32;
    /// ReleaseDC (IAT 0x31160).
    fn release_dc(&mut self, window: u32, dc: u32) -> u32;
    /// IDirectDrawSurface7::Release (+0x08).
    fn surface_release(&mut self, surface: u32) -> u32;
    /// IDirectDrawSurface7::DeleteAttachedSurface (+0x20).
    fn surface_delete_attached(&mut self, surface: u32, flags: u32, attached: u32) -> u32;
    /// IDirect3DDevice7::Release (+0x08).
    fn device_release(&mut self, device: u32) -> u32;
    /// IDirect3DDevice7::SetRenderState (+0x50).
    fn device_set_render_state(&mut self, device: u32, state: u32, value: u32) -> u32;
    /// IDirect3DDevice7::GetRenderState (+0x54). `value` is the caller's
    /// local; the adapter leaves it unchanged when it does not answer.
    fn device_get_render_state(&mut self, device: u32, state: u32, value: &mut u32) -> u32;
    /// IDirect3DDevice7::BeginStateBlock (+0x58).
    fn device_begin_state_block(&mut self, device: u32) -> u32;
    /// IDirect3DDevice7::EndStateBlock (+0x5c).
    fn device_end_state_block(&mut self, device: u32, handle: &mut u32) -> u32;
    /// IDirect3DDevice7::GetTextureStageState (+0x90).
    fn device_get_texture_stage_state(
        &mut self,
        device: u32,
        stage: u32,
        kind: u32,
        value: &mut u32,
    ) -> u32;
    /// IDirect3DDevice7::SetTextureStageState (+0x94).
    fn device_set_texture_stage_state(
        &mut self,
        device: u32,
        stage: u32,
        kind: u32,
        value: u32,
    ) -> u32;
    /// IDirect3DDevice7::ValidateDevice (+0x98).
    fn device_validate(&mut self, device: u32, passes: &mut u32) -> u32;
    /// IDirect3DDevice7::DeleteStateBlock (+0xa4).
    fn device_delete_state_block(&mut self, device: u32, handle: u32) -> u32;
    /// IDirect3DVertexBuffer7::Release (+0x08).
    fn vertex_buffer_release(&mut self, heap: &mut Heap, buffer: u32) -> u32;
    /// Temporary stand-in for slot +0x04 of the vtable of the Ngi32 texture
    /// object at `texture` (`__thiscall`), which is the engine Release
    /// 0x10120 (`texture::release`) for both texture classes. It is not a
    /// platform call: it exists only because the texture objects are not in
    /// [`Heap`] yet (the stage code keeps them in a table by handle). Must be
    /// replaced by `texture_object::release_heap` (0x10120 with the deleting
    /// destructors 0xf460 / 0x103b0) before 0x9160 becomes verified.
    fn texture_release_stand_in(&mut self, texture: u32) -> u32;
}

/// Dwords of [`CtorData::dispatch`], .data 0x3a058..0x3a36c.
pub const DISPATCH_WORDS: usize = (0x3a36c - 0x3a058) / 4;
const fn dispatch_index(rva: usize) -> usize {
    (rva - 0x3a058) / 4
}
/// 0x3a110, VA of the FastProc "matrix differs" (fastcall ECX, EDX);
/// written by the dispatch setup 0x2f90 (0x1001dff0 with SSE).
pub const MATRIX_DIFFERS: usize = dispatch_index(0x3a110);
/// 0x3a158, processor feature word: DllMain 0x2e2e stores the result of 0x15a90.
pub const FEATURES: usize = dispatch_index(0x3a158);
/// 0x3a15c, 0x3a160, 0x3a164, 0x3a168, 0x3a16c, 0x3a170 (6 words): the
/// dispatch flags. DllMain derives the first four from 0x3a158 unless
/// 0x3a170 is set; 0x2b70 sets all six from the ForceCpu value (0x3a170 = 1
/// when the value exists).
pub const FORCE_CPU: usize = dispatch_index(0x3a15c);
/// 0x3a174, registry DisableMipmap.
pub const DISABLE_MIPMAP: usize = dispatch_index(0x3a174);
/// 0x3a178, registry DisableD3DCalls.
pub const DISABLE_D3D_CALLS: usize = dispatch_index(0x3a178);
/// 0x3a17c, registry DisableDSound.
pub const DISABLE_DSOUND: usize = dispatch_index(0x3a17c);
/// 0x3a180, registry "Force 16-bit textures".
pub const FORCE_16_BIT: usize = dispatch_index(0x3a180);
/// 0x3a184, registry "Disable MultiTexturing".
pub const DISABLE_MULTITEXTURING: usize = dispatch_index(0x3a184);
/// 0x3a188, non-zero suppresses the MessageBoxA of 0x2a10.
pub const QUIET: usize = dispatch_index(0x3a188);
/// 0x3a18c, 0x3a190 (2 words): the DDRAW and DSOUND modules of DllMain,
/// freed by 0x2a10 and the detach path.
pub const MODULES: usize = dispatch_index(0x3a18c);
/// 0x3a194, the DLL's HINSTANCE (DllMain 0x2d8c).
pub const IMAGE_BASE: usize = dispatch_index(0x3a194);
/// 0x3a198, 16-aligned block of the constructor (0x2a10 result).
pub const ALIGNED_BLOCK: usize = dispatch_index(0x3a198);

/// Ngi32.dll .data words of the construction helpers that [`Globals`] and
/// [`Drivers`] do not hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CtorData {
    /// .data 0x3a058..0x3a36c as dwords: the range
    /// fparkan_platform::ngi32::init_dispatch (RVA 0x2f90) writes, plus the
    /// words DllMain 0x2d70 and the registry read 0x2b70 keep there. Index
    /// with [`MATRIX_DIFFERS`], [`FEATURES`], [`FORCE_CPU`] and the other
    /// constants beside this struct.
    pub dispatch: [u32; DISPATCH_WORDS],
    /// 0x3a36c, DirectDrawCreate (DllMain 0x2dbc, 0 = DDRAW absent). The
    /// other three DDRAW entry points 0x3a370..0x3a378 are in [`Drivers`].
    pub direct_draw_create: u32,
    /// 0x3a37c, 0x3a380: DirectSoundCreate and DirectSoundEnumerateA
    /// (DllMain 0x2e12, 0x2e24, 0 = DSOUND absent).
    pub direct_sound: [u32; 2],
    /// 0x3a384, block 0x2a10 deletes before its MessageBoxA test.
    pub deleted_block: u32,
    /// 0x34478, texture-format table.
    pub formats: FormatTable,
    /// 0x347d0..0x36a30, the technique record lists (12-byte {stage, type,
    /// value}, stage -1 = render state) as dwords; 0x6940 writes the filter
    /// values into them.
    pub record_lists: [u32; RECORD_LIST_WORDS],
    /// 0x36a30, 20 technique descriptors of 0x2c bytes: [0] technique,
    /// [1] texture count, [2] record list VA, [3] record count, [4] driver
    /// class mask, [5] filter row, [6..9] texture sources, [10] supported
    /// (written by 0x6940).
    pub descriptors: [[u32; 11]; 20],
    /// 0x36da0, 9 filter rows {MAGFILTER, MINFILTER, MIPFILTER, ok}; the
    /// constructor rewrites `ok` from the driver's filter caps.
    pub filter_rows: [[u32; 4]; 9],
}

impl Default for CtorData {
    /// The GOG DLL image values (every word but the tables is .bss 0).
    fn default() -> Self {
        Self {
            dispatch: [0; DISPATCH_WORDS],
            direct_draw_create: 0,
            direct_sound: [0; 2],
            deleted_block: 0,
            formats: FORMATS,
            record_lists: RECORD_LISTS,
            descriptors: DESCRIPTORS,
            filter_rows: FILTER_ROWS,
        }
    }
}

// Ngi32.dll .data 0x34478..0x346fb, file contents.
const FORMATS: FormatTable = {
    let head: [[u32; 9]; 9] = [
        [0x60, 8, 0, 0, 0, 0, 0, 0, 0],
        [
            0x40,
            0x10,
            0x7c00,
            0x3e0,
            0x1f,
            0,
            0,
            0x1000_5b70,
            0x1000_5ba0,
        ],
        [
            0x40,
            0x10,
            0xf800,
            0x7e0,
            0x1f,
            0,
            0,
            0x1000_5c90,
            0x1000_5cc0,
        ],
        [
            0x41,
            0x10,
            0x7c00,
            0x3e0,
            0x1f,
            0x8000,
            0,
            0x1000_5a40,
            0x1000_5a70,
        ],
        [
            0x41,
            0x10,
            0xf00,
            0xf0,
            0xf,
            0xf000,
            0,
            0x1000_5900,
            0x1000_5930,
        ],
        [0x41, 0x20, 0xff_0000, 0xff00, 0xff, 0, 0, 0x1000_5db0, 0],
        [
            0x41,
            0x20,
            0xff_0000,
            0xff00,
            0xff,
            0xff00_0000,
            0,
            0x1000_5de0,
            0,
        ],
        [0x8_0000, 0x10, 0xff, 0xff00, 0, 0, 0, 0, 0],
        [0xc_0000, 0x10, 0x1f, 0x3e0, 0xfc00, 0, 0, 0, 0],
    ];
    let mut table = [[0; 17]; 9];
    let mut i = 0;
    while i < 9 {
        let mut j = 0;
        while j < 9 {
            table[i][j] = head[i][j];
            j += 1;
        }
        i += 1;
    }
    table
};

// The four dwords at `address`, read by the callee of the call at `rva`
// (a COM method that takes the GUID by pointer).
pub(super) fn guid_at(heap: &Heap, address: u32, rva: u32) -> [u32; 4] {
    std::array::from_fn(|k| heap.word(address.wrapping_add(k as u32 * 4), rva))
}

// REPE CMPSD with ECX = 4 at `rva`: the dwords at `guid` against `iid`, in
// order, stopping at the first that differs. Only the reads at `guid` can
// fault (the other operand is .rdata), so a GUID that runs into unmapped
// memory faults only when the dwords before the unmapped one are equal.
pub(super) fn same_guid(heap: &Heap, guid: u32, iid: &[u32; 4], rva: u32) -> bool {
    for (k, &expected) in iid.iter().enumerate() {
        let at = guid.wrapping_add(4 * k as u32);
        let word = u32::from_le_bytes(std::array::from_fn(|i| {
            heap.byte(at.wrapping_add(i as u32), rva)
        }));
        if word != expected {
            return false;
        }
    }
    true
}

// MOV reg, [interface]: the vtable load of a COM call faults on a null pointer.
pub(super) fn interface(pointer: u32, rva: u32, name: &str) -> u32 {
    if pointer == 0 {
        panic!("Ngi32.dll RVA {rva:#x}: {name} is null");
    }
    pointer
}

// MOV byte ptr [this + offset], imm8
pub(super) fn set_byte(renderer: &mut Renderer, offset: usize, value: u8) {
    let shift = offset % 4 * 8;
    let word = &mut renderer[offset / 4];
    *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
}

// MOV r8, byte ptr [this + offset]
pub(super) fn byte(renderer: &Renderer, offset: usize) -> u8 {
    (renderer[offset / 4] >> (offset % 4 * 8)) as u8
}

// CRT _malloc (RVA 0x2a795, class crt) called at `rva`. A new block holds
// 0xbaadf00d like the debug heap until the caller writes it.
pub(super) fn malloc_block(heap: &mut Heap, com: &mut impl CtorCom, size: u32, rva: u32) -> u32 {
    let block = com.malloc(size);
    if block != 0 {
        let words = vec![0xbaad_f00d; (size as usize).div_ceil(4)];
        let end = u64::from(block) + words.len() as u64 * 4;
        let before = heap
            .blocks
            .range(..=block)
            .next_back()
            .is_some_and(|(&start, w)| u64::from(start) + w.len() as u64 * 4 > u64::from(block));
        let after = heap
            .blocks
            .range(block..)
            .next()
            .is_some_and(|(&start, _)| u64::from(start) < end);
        assert!(
            !before && !after,
            "Ngi32.dll RVA {rva:#x}: _malloc returned {block:#x} inside a live block"
        );
        assert!(
            !heap.overlaps_view(block, end),
            "Ngi32.dll RVA {rva:#x}: _malloc returned {block:#x} inside a file view"
        );
        assert!(
            !heap.overlaps_module(block, end),
            "Ngi32.dll RVA {rva:#x}: _malloc returned {block:#x} inside module memory"
        );
        heap.blocks.insert(block, words);
    }
    block
}

// CRT free (RVA 0x2a847, class crt) called at `rva`; NULL is a no-op.
pub(super) fn free_block(heap: &mut Heap, com: &mut impl CtorCom, block: u32, rva: u32) {
    com.free(block);
    if block != 0 {
        assert!(
            heap.blocks.remove(&block).is_some(),
            "Ngi32.dll RVA {rva:#x}: free of {block:#x}, not a live block"
        );
    }
}

// CALL of an engine function that has no port yet.
fn not_ported(callee: u32, site: u32) {
    panic!("Ngi32.dll RVA {site:#x}: call to RVA {callee:#x}, which is not ported");
}

// Ngi32.dll RVA 0x2a10, __fastcall (ECX size, EDX alignment). Original bug:
// the error exit tests the requested size, not the _malloc result, so a
// failed _malloc stores to [((align + 4) & ~(align - 1)) - 4] and faults.
pub fn aligned_malloc_2a10(
    data: &mut CtorData,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    size: u32,
    align: u32,
) -> u32 {
    let raw = malloc_block(heap, com, size.wrapping_add(align).wrapping_add(4), 0x2a22);
    if size == 0 {
        // The 0x200-byte stack buffer at ESP+0x14 is not initialised.
        let mut text = [0_u8; 0x200];
        com.wsprintf_a(&mut text, ERROR_FORMAT, 0x10);
        not_ported(0x4990, 0x2a4d);
        not_ported(0xc1e0, 0x2a52);
        // 0x49d0 is free_drivers_49d0 in driver.rs; it needs DriverCom and
        // is wired together with the three callees above and below.
        not_ported(0x49d0, 0x2a57);
        not_ported(0x119f0, 0x2a5c);
        not_ported(0x11750, 0x2a61);
        if data.dispatch[MODULES] != 0 {
            com.free_library(data.dispatch[MODULES]);
            data.dispatch[MODULES] = 0;
        }
        if data.dispatch[MODULES + 1] != 0 {
            com.free_library(data.dispatch[MODULES + 1]);
            data.dispatch[MODULES + 1] = 0;
        }
        com.operator_delete(data.deleted_block);
        data.deleted_block = 0;
        let file = com.create_file_a(MAILSLOT, 0x4000_0000, 1, 0, 3, 0x80, 0);
        if file != 0xffff_ffff {
            // REPNE SCASB from the buffer start; without a NUL it runs off the frame.
            let length = text
                .iter()
                .position(|&b| b == 0)
                .unwrap_or_else(|| panic!("Ngi32.dll RVA 0x2ae5: no NUL in the error text"));
            let mut written = 0;
            com.write_file(file, &text, length as u32, &mut written, 0);
            com.close_handle(file);
        }
        if data.dispatch[QUIET] == 0 && data.deleted_block == 0 {
            com.message_box_a(0, &text, ERROR_CAPTION, 0x2010);
        }
        com.exit_process(4);
    }
    let block = raw.wrapping_add(align).wrapping_add(4) & !align.wrapping_sub(1);
    heap.set_word(block.wrapping_sub(4), raw, 0x2b3c);
    block
}

// Ngi32.dll RVA 0x2b50, __fastcall (ECX block)
pub fn aligned_free_2b50(heap: &mut Heap, com: &mut impl CtorCom, block: u32) {
    if block != 0 {
        let raw = heap.word(block.wrapping_sub(4), 0x2b54);
        free_block(heap, com, raw, 0x2b58);
    }
}

// Ngi32.dll RVA 0x2b70, __fastcall (ECX full). Original bug: the size word
// is set to 4 once and every query updates it, so after a longer value the
// following queries accept more than the 4-byte local.
pub fn read_registry_2b70(
    data: &mut CtorData,
    drivers: &mut Drivers,
    com: &mut impl CtorCom,
    full: u32,
) {
    let mut key = 0;
    if com.reg_open_key_ex(0x8000_0001, REGISTRY_KEY, 0, 0x2_0019, &mut key) != 0 {
        return;
    }
    let mut value = data.dispatch[DISABLE_MULTITEXTURING];
    let mut size = 4;
    com.reg_query_value_ex(
        key,
        DISABLE_MULTITEXTURING_NAME,
        0,
        None,
        &mut value,
        &mut size,
    );
    data.dispatch[DISABLE_MULTITEXTURING] = value;
    value = data.dispatch[DISABLE_MIPMAP];
    com.reg_query_value_ex(key, DISABLE_MIPMAP_NAME, 0, None, &mut value, &mut size);
    data.dispatch[DISABLE_MIPMAP] = value;
    value = data.dispatch[FORCE_16_BIT];
    com.reg_query_value_ex(key, FORCE_16_BIT_TEXTURES, 0, None, &mut value, &mut size);
    data.dispatch[FORCE_16_BIT] = value;
    value = drivers.use_first_card;
    com.reg_query_value_ex(key, USE_FIRST_CARD, 0, None, &mut value, &mut size);
    drivers.use_first_card = value;
    value = data.dispatch[DISABLE_D3D_CALLS];
    com.reg_query_value_ex(key, DISABLE_D3D_CALLS_NAME, 0, None, &mut value, &mut size);
    data.dispatch[DISABLE_D3D_CALLS] = value;
    if full != 0 {
        value = data.dispatch[DISABLE_DSOUND];
        com.reg_query_value_ex(key, DISABLE_DSOUND_NAME, 0, None, &mut value, &mut size);
        data.dispatch[DISABLE_DSOUND] = value;
        // The local still holds the DisableDSound value.
        if com.reg_query_value_ex(key, FORCE_CPU_NAME, 0, None, &mut value, &mut size) == 0 {
            let cpu = value;
            data.dispatch[FORCE_CPU + 5] = 1;
            data.dispatch[FORCE_CPU] = u32::from(matches!(cpu, 2 | 4 | 6 | 5));
            // CMP 3, 4, 6, 5
            data.dispatch[FORCE_CPU + 1] = u32::from(matches!(cpu, 3..=6));
            data.dispatch[FORCE_CPU + 2] = u32::from(cpu == 7);
            data.dispatch[FORCE_CPU + 3] = u32::from(matches!(cpu, 6 | 5));
            data.dispatch[FORCE_CPU + 4] = u32::from(cpu == 6);
        }
    }
    com.reg_close_key(key);
}

// Ngi32.dll RVA 0x6620, __fastcall (ECX this)
pub fn set_viewport_6620(
    renderer: &mut Renderer,
    globals: &mut Globals,
    com: &mut impl CtorCom,
) -> u32 {
    if renderer[0x114 / 4] != 0 {
        let mut rect = [
            renderer[0x18 / 4] as i32,
            renderer[0x1c / 4] as i32,
            renderer[0x20 / 4] as i32,
            renderer[0x24 / 4] as i32,
        ];
        com.get_client_rect(globals.window, &mut rect);
        for (slot, value) in renderer[0x18 / 4..0x28 / 4].iter_mut().zip(rect) {
            *slot = value as u32;
        }
        renderer[0x28 / 4] = renderer[0x20 / 4].wrapping_sub(renderer[0x18 / 4]);
        renderer[0x2c / 4] = renderer[0x24 / 4].wrapping_sub(renderer[0x1c / 4]);
    } else {
        renderer[0x18 / 4] = 0;
        renderer[0x20 / 4] = renderer[0x28 / 4];
        renderer[0x1c / 4] = 0;
        renderer[0x24 / 4] = renderer[0x2c / 4];
    }
    let flags = renderer[0x64 / 4];
    let mut level = if flags & 4 != 0 { 0xc00 } else { 0x800 };
    if flags & 1 != 0 {
        level |= 4;
    }
    if renderer[0x114 / 4] != 0 {
        level |= 0x8;
    } else {
        level |= 0x13;
    }
    let draw = interface(globals.draw, 0x66a3, "IDirectDraw7");
    let hr = com.draw_set_cooperative_level(draw, globals.window, level);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8c50, __fastcall (ECX this)
pub fn create_surfaces_8c50(
    renderer: &mut Renderer,
    globals: &mut Globals,
    com: &mut impl CtorCom,
) -> u32 {
    let windowed = renderer[0x114 / 4];
    let fullscreen = u32::from(windowed == 0);
    let mut same_mode = false;
    if renderer[0x110 / 4] == 0 {
        let mut mode: SurfaceDesc = [0; 31];
        mode[0] = 0x7c;
        mode[18] = 0x20;
        let draw = interface(globals.draw, 0x8caa, "IDirectDraw7");
        let hr = com.draw_get_display_mode(draw, &mut mode);
        globals.hresult = hr;
        same_mode = mode[1] & 0x1006 == 0x1006
            && renderer[0x2c / 4] == mode[2]
            && renderer[0x28 / 4] == mode[3]
            && renderer[0x60 / 4] == mode[21];
    }
    if !same_mode && fullscreen != 0 {
        let draw = interface(globals.draw, 0x8cfa, "IDirectDraw7");
        let hr = com.draw_set_display_mode(
            draw,
            renderer[0x28 / 4],
            renderer[0x2c / 4],
            renderer[0x60 / 4],
            0,
            0,
        );
        globals.hresult = hr;
        set_byte(renderer, 0x11b, 1);
    }

    let mut desc: SurfaceDesc = [0; 31];
    desc[0] = 0x7c;
    desc[18] = 0x20;
    if windowed == 0 {
        desc[5] = 1;
        desc[1] = 0x21;
        desc[26] = 0x2218;
        let draw = interface(globals.draw, 0x8d62, "IDirectDraw7");
        let hr = com.draw_create_surface(draw, &desc, &mut renderer[0x0c / 4], 0);
        let primary = renderer[0x0c / 4];
        globals.hresult = hr;
        let caps = [4, 0, 0, 0];
        let primary = interface(primary, 0x8d8c, "primary surface");
        let hr = com.surface_get_attached(primary, &caps, &mut renderer[0x10 / 4]);
        globals.hresult = hr;
        return hr;
    }
    desc[1] = 1;
    desc[26] = 0x200;
    let draw = interface(globals.draw, 0x8dba, "IDirectDraw7");
    let hr = com.draw_create_surface(draw, &desc, &mut renderer[0x0c / 4], 0);
    globals.hresult = hr;
    let mut clipper = 0;
    let draw = interface(globals.draw, 0x8dd5, "IDirectDraw7");
    let hr = com.draw_create_clipper(draw, 0, &mut clipper, 0);
    let window = globals.window;
    globals.hresult = hr;
    let hr = com.clipper_set_hwnd(interface(clipper, 0x8deb, "clipper"), 0, window);
    let primary = interface(renderer[0x0c / 4], 0x8df4, "primary surface");
    globals.hresult = hr;
    let hr = com.surface_set_clipper(primary, clipper);
    globals.hresult = hr;
    if clipper != 0 {
        com.clipper_release(clipper);
    }
    desc[3] = renderer[0x28 / 4];
    desc[2] = renderer[0x2c / 4];
    desc[1] = 7;
    desc[26] = 0x2040;
    let draw = interface(globals.draw, 0x8e4b, "IDirectDraw7");
    let hr = com.draw_create_surface(draw, &desc, &mut renderer[0x10 / 4], 0);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8e70, __fastcall (ECX this). `this` is the renderer VA,
// `mxcsr` the SSE control word seen by the FastProc, `x87` the FPU state.
// The projection 0x7030 runs under the engine control word 0x007f
// (captured at @0x8f31).
#[allow(clippy::too_many_arguments)]
pub fn create_device_8e70(
    renderer: &mut Renderer,
    globals: &mut Globals,
    data: &mut CtorData,
    heap: &Heap,
    com: &mut impl CtorCom,
    this: u32,
    mxcsr: &mut u32,
    x87: &mut X87Stack,
) -> u32 {
    let draw = interface(globals.draw, 0x8e7f, "IDirectDraw7");
    let hr = com.draw_query_interface(draw, &IID_DIRECT3D7, &mut renderer[0x14 / 4]);
    let driver = globals.driver_ptr;
    let d3d = interface(renderer[0x14 / 4], 0x8e95, "IDirect3D7");
    globals.hresult = hr;
    let guid = guid_at(heap, driver.wrapping_add(0x4dc), 0x8ead);
    let hr = com.d3d_create_device(d3d, &guid, renderer[0x10 / 4], &mut globals.device);
    globals.hresult = hr;
    let viewport = [
        renderer[0x18 / 4],
        renderer[0x1c / 4],
        renderer[0x20 / 4].wrapping_sub(renderer[0x18 / 4]),
        renderer[0x24 / 4].wrapping_sub(renderer[0x1c / 4]),
        renderer[0x30 / 4],
        renderer[0x34 / 4],
    ];
    let mut device = globals.device;
    if device != 0 {
        let hr = com.device_set_viewport(device, &viewport);
        device = globals.device;
        globals.hresult = hr;
    }
    for entry in data.formats.iter_mut() {
        entry[6] = 0;
    }
    let device = interface(device, 0x8f18, "IDirect3DDevice7");
    let formats = &mut data.formats;
    let hr = com.device_enum_texture_formats(device, ENUM_TEXTURE_FORMAT, 0, &mut |pf, context| {
        texture_format_8fa0(formats, pf, context)
    });
    globals.hresult = hr;

    // CALL 0x7030 (thiscall this, &S+0x20)
    let viewport = [
        renderer[0x18 / 4] as i32,
        renderer[0x1c / 4] as i32,
        renderer[0x20 / 4] as i32,
        renderer[0x24 / 4] as i32,
    ];
    let params: [f32; 8] = std::array::from_fn(|k| f32::from_bits(renderer[0x38 / 4 + k]));
    let mut inverse_far = f32::from_bits(renderer[0x58 / 4]);
    let mut projection = [0.0_f32; 16];
    projection_matrix(
        x87,
        viewport,
        &params,
        byte(renderer, 0x118),
        &mut inverse_far,
        &mut projection,
    );
    renderer[0x58 / 4] = inverse_far.to_bits();

    let device = interface(globals.device, 0x8f3b, "IDirect3DDevice7");
    let hr = com.device_set_transform(device, 3, &projection.map(f32::to_bits));
    let basis = renderer[0x840 / 4];
    globals.hresult = hr;
    if basis == 0 {
        return hr;
    }
    if data.dispatch[MATRIX_DIFFERS] != MATRIX_DIFFERS_SSE {
        panic!(
            "Ngi32.dll RVA 0x8f5b: FastProc {:#x} at .data 0x3a110 is not ported",
            data.dispatch[MATRIX_DIFFERS]
        );
    }
    let mut memory: Vec<u8> = renderer.iter().flat_map(|w| w.to_le_bytes()).collect();
    let offset = basis.wrapping_sub(this);
    let eax = matrix_differs_1dff0(&mut memory, offset, offset, mxcsr);
    if eax == 0 {
        return eax;
    }
    // REP MOVSD of the basis onto itself (ESI = EDI): no effect.
    let start = (offset / 4) as usize;
    let camera: [f32; 16] = std::array::from_fn(|k| f32::from_bits(renderer[start + k]));
    let mut view = [0.0_f32; 16];
    // CALL 0x9450 (thiscall this, &S+0x60); it reloads [this + 0x840].
    view_matrix(x87, &camera, &mut view);
    let device = globals.device;
    if device == 0 {
        return device;
    }
    let hr = com.device_set_transform(device, 2, &view.map(f32::to_bits));
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8fa0, __stdcall (LPDDPIXELFORMAT, context)
pub fn texture_format_8fa0(formats: &mut FormatTable, pf: &PixelFormat, _context: u32) -> u32 {
    for entry in formats.iter_mut() {
        if entry[6] == 0
            && pf[1] == entry[0]
            && pf[3] == entry[1]
            && pf[4] == entry[2]
            && pf[5] == entry[3]
            && pf[6] == entry[4]
            && pf[7] == entry[5]
        {
            entry[9..17].copy_from_slice(pf);
            entry[6] = 1;
        }
    }
    1
}

// Ngi32.dll RVA 0x9010, __fastcall (ECX this)
pub fn create_z_buffer_9010(
    renderer: &mut Renderer,
    globals: &mut Globals,
    heap: &Heap,
    com: &mut impl CtorCom,
) -> u32 {
    let driver = globals.driver_ptr;
    // TEST CH, CH; JS: D3DPRASTERCAPS_ZBUFFERLESSHSR.
    if heap.word(driver.wrapping_add(0x45c), 0x901b) & 0x8000 != 0 {
        return driver;
    }
    let mut desc: SurfaceDesc = [0; 31];
    desc[0] = 0x7c;
    let back = interface(renderer[0x10 / 4], 0x9047, "back buffer");
    let hr = com.surface_get_desc(back, &mut desc);
    let d3d = renderer[0x14 / 4];
    globals.hresult = hr;
    let memory = if renderer[0x110 / 4] != 0 {
        0x4000
    } else {
        0x800
    };
    desc[26] = memory | 0x2_0000;
    desc[1] = 0x1007;
    desc[18] = 0;
    // The null IDirect3D7 faults at 0x9097, before the callee reads the GUID.
    let d3d = interface(d3d, 0x9097, "IDirect3D7");
    let guid = guid_at(heap, globals.driver_ptr.wrapping_add(0x4dc), 0x909a);
    let context: &mut PixelFormat = (&mut desc[18..26]).try_into().expect("8 words");
    let hr = com.d3d_enum_zbuffer_formats(d3d, &guid, ENUM_Z_FORMAT, context, &mut z_format_9130);
    globals.hresult = hr;
    if desc[18] == 0 {
        let guid = guid_at(heap, globals.driver_ptr.wrapping_add(0x4dc), 0x90ca);
        desc[21] = 16;
        let context: &mut PixelFormat = (&mut desc[18..26]).try_into().expect("8 words");
        let hr =
            com.d3d_enum_zbuffer_formats(d3d, &guid, ENUM_Z_FORMAT, context, &mut z_format_9130);
        globals.hresult = hr;
        if desc[18] == 0 {
            // DDERR_NOZBUFFERHW
            globals.hresult = 0x8876_0154;
        }
    }
    let draw = interface(globals.draw, 0x90e9, "IDirectDraw7");
    let hr = com.draw_create_surface(draw, &desc, &mut renderer[0x08 / 4], 0);
    let z = renderer[0x08 / 4];
    let back = renderer[0x10 / 4];
    globals.hresult = hr;
    let back = interface(back, 0x9105, "back buffer");
    let hr = com.surface_add_attached(back, z);
    globals.hresult = hr;
    let device = interface(globals.device, 0x9117, "IDirect3DDevice7");
    let hr = com.device_set_render_target(device, back, 0);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x9130, __stdcall (LPDDPIXELFORMAT, context)
pub fn z_format_9130(pf: &PixelFormat, context: &mut PixelFormat) -> u32 {
    if context[3] == pf[3] {
        *context = *pf;
        return 0;
    }
    1
}

// Ngi32.dll RVA 0x66c0, __thiscall (this, descriptor), RET 4. `records` is
// the list descriptor word [2] points to (12-byte {stage, type, value}).
pub fn technique_supported_66c0(
    renderer: &Renderer,
    globals: &Globals,
    heap: &Heap,
    descriptor: &[u32; 11],
    records: &[[u32; 3]],
) -> u32 {
    let driver = globals.driver_ptr;
    if descriptor[4] & heap.word(driver.wrapping_add(0x50c), 0x66d0) == 0 {
        return 0;
    }
    let count = descriptor[3];
    // Kept in the argument slot [ESP+0x14].
    let mut last = 7_i32;
    for index in 0..count {
        let record = records
            .get(index as usize)
            .unwrap_or_else(|| panic!("Ngi32.dll RVA 0x6700: record {index} past the list"));
        let stage = record[0] as i32;
        if stage == -1 {
            continue;
        }
        let kind = record[1];
        if kind == 1 && record[2] == 1 && last >= stage {
            last = stage.wrapping_sub(1);
        }
        if kind != 1 && kind != 4 {
            continue;
        }
        let ops = heap.word(driver.wrapping_add(0x4cc), 0x6734);
        // Jump table 0x10006818: value v in 2..=0x18 tests bit v - 1.
        let value = record[2];
        if value.wrapping_sub(2) <= 0x16 && ops & (1 << (value - 1)) == 0 {
            return 0;
        }
    }
    u32::from(last < renderer[0x7c / 4] as i32)
}

// Ngi32.dll RVA 0x6880, __fastcall (ECX this). Returns EAX at RET.
pub fn blend_table_6880(renderer: &mut Renderer, globals: &Globals, heap: &Heap) -> u32 {
    for slot in &mut renderer[0xf8 / 4..0x110 / 4] {
        *slot = 0;
    }
    let driver = globals.driver_ptr;
    let src = heap.word(driver.wrapping_add(0x464), 0x689c);
    let mut eax = src & 0x10;
    renderer[0xf8 / 4] = 1;
    if eax != 0 && heap.word(driver.wrapping_add(0x468), 0x68b0) & 1 != 0 {
        renderer[0xfc / 4] = 1;
    }
    if eax != 0 && heap.word(driver.wrapping_add(0x468), 0x68c6) & 2 != 0 {
        renderer[0x100 / 4] = 1;
    }
    if src & 1 != 0 && heap.word(driver.wrapping_add(0x468), 0x68e1) & 4 != 0 {
        renderer[0x104 / 4] = 1;
    }
    if eax != 0 {
        eax = heap.word(driver.wrapping_add(0x468), 0x68f8) & 0x20;
        if eax != 0 {
            renderer[0x108 / 4] = 1;
        }
    }
    if src & 0x100 != 0 && heap.word(driver.wrapping_add(0x468), 0x6913) & 4 != 0 {
        renderer[0x10c / 4] = 1;
    }
    if heap.word(driver.wrapping_add(0x50c), 0x6926) == 2 {
        renderer[0x100 / 4] = 0;
    }
    eax
}
