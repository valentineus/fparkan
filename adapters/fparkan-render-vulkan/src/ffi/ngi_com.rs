#![allow(unsafe_code)]
//! The DirectDraw 7, Direct3D 7 and Win32 calls of the Ngi32.dll renderer
//! frame methods (`fparkan_x87::ngi32::render::Com`), answered by the Vulkan
//! renderer.
//!
//! The ported methods see opaque handles. The primary surface is the
//! swapchain, the back buffer is [`super::swapchain_resources::VulkanBackBuffer`],
//! a D3D scene is one recording of the frame slot's scene command buffer, and
//! the window calls go to the real Win32 functions on the game window.
//! Methods that the frame path does not reach panic with the Ngi32 RVA of the
//! calling slot.

use std::cell::Cell;

use ash::vk;
use fparkan_platform::NativeWindowHandles;
use fparkan_x87::ngi32::create::{renderer_mut, RENDERER_BYTES};
use fparkan_x87::ngi32::driver::{Drivers, Heap, RECORD_BYTES};
use fparkan_x87::ngi32::render::{Com, Globals};
use raw_window_handle::RawWindowHandle;

use super::{VulkanSmokeRenderer, VulkanSmokeRendererError};

/// Handle of the primary surface (renderer +0x0c).
const PRIMARY: u32 = 0x5052_494d;
/// Handle of the back buffer surface (renderer +0x10).
const BACK: u32 = 0x4241_434b;
/// Handle of the IDirectDraw7 object (.data 0x3a480).
const DRAW: u32 = 0x4452_4157;
/// Handle of the IDirect3DDevice7 object (.data 0x3a488).
const DEVICE: u32 = 0x4445_5643;
/// Address of the selected driver record (.data 0x3a478).
const DRIVER: u32 = 0x4452_5652;
/// Address of the renderer object: the block operator new returned at
/// Ngi32 0x58b2 in a live capture of the GOG build on this machine.
const THIS: u32 = 0x0317_3f50;

const DDERR_SURFACELOST: u32 = 0x8876_01c2;
const E_FAIL: u32 = 0x8000_4005;
const D3DCLEAR_TARGET: u32 = 1;
const D3DCLEAR_ZBUFFER: u32 = 2;
const D3DCLEAR_STENCIL: u32 = 4;

/// The CRT heap blocks of Ngi32.dll, among them the renderer object at
/// `drivers.renderer`, the .data words its frame methods use and the x87
/// control word they run under.
pub(super) struct Ngi {
    pub(super) heap: Heap,
    pub(super) globals: Globals,
    pub(super) drivers: Drivers,
    pub(super) control_word: u16,
}

impl Ngi {
    /// The renderer image as the Ngi32 constructor 0x5e10 and its helpers
    /// 0x6620 and 0x8c50 leave it for the frame methods. Those functions are
    /// not ported; every word they write that the frame methods do not read
    /// stays 0. `extent` is the back-buffer size, which is the game window's
    /// client size when the renderer is created. The image is written into
    /// the heap block at [`THIS`], which `drivers.renderer` names.
    pub(super) fn new(windowed: bool, bpp: u32, extent: (u32, u32), window: u32) -> Box<Self> {
        let (width, height) = extent;
        let mut heap = Heap::default();
        heap.blocks
            .insert(THIS, vec![0; (RENDERER_BYTES / 4) as usize]);
        let renderer = renderer_mut(&mut heap, THIS);
        // +0x0c primary surface: 0x8c50 CreateSurface (windowed PRIMARY,
        // fullscreen PRIMARY|FLIP|COMPLEX flip chain). Proven from the disassembly.
        renderer[0x0c / 4] = PRIMARY;
        // +0x10 back buffer: 0x8c50 windowed CreateSurface OFFSCREENPLAIN|3DDEVICE,
        // fullscreen GetAttachedSurface. Proven from the disassembly.
        renderer[0x10 / 4] = BACK;
        // +0x18..+0x24 viewport RECT: 0x6620, windowed GetClientRect of the
        // game window, fullscreen {0, 0, w, h}. Proven from the disassembly.
        renderer[0x20 / 4] = width;
        renderer[0x24 / 4] = height;
        // +0x28/+0x2c size: ctor 0x5e10 arguments, then 0x6620 windowed client
        // width and height. Proven from the disassembly.
        renderer[0x28 / 4] = width;
        renderer[0x2c / 4] = height;
        // +0x60 colour depth: ctor argument; niCreate3DRender 0x5660 replaces it
        // by the desktop GetDeviceCaps(BITSPIXEL) when windowed. Proven from the
        // disassembly; read only by 0x7fb0.
        renderer[0x60 / 4] = bpp;
        // +0x64 flags: ctor argument from stdNewScreenSize, 0x10 windowed and 0
        // fullscreen. Proven from the disassembly; read only by 0x7fb0.
        renderer[0x64 / 4] = if windowed { 0x10 } else { 0 };
        // +0x110 hardware device: ctor @0x605b, (~flags >> 1) & 1. Proven from
        // the disassembly.
        renderer[0x110 / 4] = 1;
        // +0x114 windowed: ctor @0x6061, (flags >> 4) & 1. Proven from the
        // disassembly.
        renderer[0x114 / 4] = u32::from(windowed);
        // Bytes +0x118..+0x11b. +0x118: ctor @0x5e97 stores BL = 1 (EBX = 1
        // since @0x5e45); 0x7170 later stores 1 (@0x72a4) or 0 (@0x733f). A
        // live capture read 1 at every present of the menu and AutoDemo.
        // +0x119 in scene: ctor @0x5e9d = 0. +0x11a ended and not presented:
        // ctor @0x5ea3 = 0. +0x11b display mode changed: ctor @0x5ea9 = 0,
        // then 0x8c50 sets 1 after SetDisplayMode, which only the hardware
        // fullscreen path calls. Proven from the disassembly.
        renderer[0x118 / 4] = if windowed { 1 } else { 1 | 1 << 24 };
        // The selected driver record, a 0x51c-byte heap block at DRIVER.
        // Record +0x45c = D3DDEVICEDESC7 dpcTriCaps.dwRasterCaps, copied by the
        // D3D enumeration callback 0x5040. 0x7ca0 reads only bit 0x8000
        // (D3DPRASTERCAPS_ZBUFFERLESSHSR). A live capture of the GOG build at
        // Ngi32 +0x7cde on this machine read 0x0c7361b3, so the bit is clear;
        // the other words are not read by any method the game calls.
        heap.blocks
            .insert(DRIVER, vec![0; (RECORD_BYTES / 4) as usize]);
        let globals = Globals {
            // .data 0x3a464: in .bss (the .data raw size 0x6000 ends before
            // 0x6464), so 0 until a method stores an HRESULT. Proven from the
            // DLL headers.
            hresult: 0,
            // .data 0x3a478: set by niSelectD3DDriver before any renderer
            // exists. Proven from the disassembly.
            driver_ptr: DRIVER,
            // .data 0x3a480: DirectDrawCreateEx in the ctor chain. Proven from
            // the disassembly.
            draw: DRAW,
            // .data 0x3a488: CreateDevice in the ctor chain (0x9010). Proven
            // from the disassembly.
            device: DEVICE,
            // .data 0x3a49c: ctor @0x602a, the HWND argument. Proven from the
            // disassembly.
            window,
        };
        // .data 0x3a460: niCreate3DRender 0x5660 stores the new renderer.
        // The other words keep their image values; the frame methods do not
        // read them.
        let drivers = Drivers {
            renderer: THIS,
            ..Drivers::default()
        };
        Box::new(Self {
            heap,
            globals,
            drivers,
            // The game runs with control word 0x007f; 0x6620 asks DirectDraw
            // for DDSCL_FPUSETUP. 0x6d00 does not change this value.
            control_word: 0x007f,
        })
    }
}

/// The window handle of the game window: the full HWND for the Win32 calls,
/// 0 when the window is not a Win32 window.
pub(super) fn native_window(handles: &NativeWindowHandles) -> isize {
    match handles.window {
        RawWindowHandle::Win32(handle) => handle.hwnd.get(),
        _ => 0,
    }
}

/// One D3D Clear that waits for the main render pass.
#[derive(Clone, Copy)]
pub(super) struct PendingClear {
    pub(super) attachment: vk::ClearAttachment,
    pub(super) rect: vk::ClearRect,
}

/// The scene between D3D BeginScene and EndScene.
pub(super) struct SceneRecording {
    pub(super) command_buffer: vk::CommandBuffer,
    /// Whether the main render pass on the back buffer is open, so that a
    /// Clear can be recorded at once.
    pub(super) in_main_pass: Cell<bool>,
}

/// State of the DirectDraw surfaces and the Direct3D device behind [`Com`].
pub(super) struct NgiComState {
    /// IsLost of the primary surface: set by a resize request and by a
    /// present that found the swapchain out of date or suboptimal.
    pub(super) lost: bool,
    /// Clears recorded before the main render pass began.
    pub(super) pending_clears: Vec<PendingClear>,
    pub(super) scene: Option<SceneRecording>,
    /// The D3D device viewport {left, top, right, bottom}.
    pub(super) viewport: [i32; 4],
    /// Screen position of the client origin from the last ClientToScreen of (0, 0).
    pub(super) client_origin: [i32; 2],
    /// The first fatal Vulkan error met inside a COM call.
    pub(super) com_error: Option<VulkanSmokeRendererError>,
    /// The game window.
    pub(super) window: isize,
    /// Whether this frame's present submission carried the slot fence.
    pub(super) fenced: bool,
}

impl NgiComState {
    pub(super) fn new(window: isize, extent: (u32, u32)) -> Self {
        Self {
            lost: false,
            pending_clears: Vec::new(),
            scene: None,
            viewport: [0, 0, to_i32(extent.0), to_i32(extent.1)],
            client_origin: [0, 0],
            com_error: None,
            window,
            fenced: false,
        }
    }
}

/// Result of copying the back buffer to the window.
pub(super) enum BltResult {
    Shown { suboptimal: bool },
    OutOfDate,
}

fn to_i32(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// D3DCOLOR (ARGB) as Vulkan clear colour.
fn d3d_color(color: u32) -> [f32; 4] {
    let channel = |shift: u32| f32::from((color >> shift) as u8) / 255.0;
    [channel(16), channel(8), channel(0), channel(24)]
}

impl VulkanSmokeRenderer {
    /// Stores the first fatal error of a COM call and returns E_FAIL to Ngi32.
    fn com_fail(&mut self, error: VulkanSmokeRendererError) -> u32 {
        self.ngi_com.com_error.get_or_insert(error);
        E_FAIL
    }

    fn back_buffer_rect(&self) -> [i32; 4] {
        let (width, height) = self
            .back_buffer
            .as_ref()
            .map_or((0, 0), super::swapchain_resources::VulkanBackBuffer::extent);
        [0, 0, to_i32(width), to_i32(height)]
    }

    fn copy_to_window(&mut self, src: [i32; 4], dst: [i32; 4]) -> u32 {
        match self.present_back_buffer(src, dst) {
            Ok(BltResult::Shown { suboptimal }) => {
                self.ngi_com.lost |= suboptimal;
                0
            }
            Ok(BltResult::OutOfDate) => {
                self.ngi_com.lost = true;
                DDERR_SURFACELOST
            }
            Err(error) => self.com_fail(error),
        }
    }

    fn begin_scene_recording(&self) -> Result<vk::CommandBuffer, VulkanSmokeRendererError> {
        let device = self.device_ref()?;
        let command_buffer = self
            .back_buffer_ref()?
            .scene_command_buffers
            .get(self.current_frame)
            .copied()
            .ok_or(VulkanSmokeRendererError::InvariantViolation {
                context: "scene command buffer for frame slot",
            })?;
        // SAFETY: The command buffer belongs to the resettable pool owned by
        // this renderer; the slot fence wait retired its last submission.
        unsafe {
            device
                .device()
                .reset_command_buffer(command_buffer, vk::CommandBufferResetFlags::empty())
        }
        .map_err(|result| VulkanSmokeRendererError::VulkanOperation {
            context: "vkResetCommandBuffer(scene)",
            result,
        })?;
        // SAFETY: The command buffer is in the initial state after reset and recorded on one thread.
        unsafe {
            device
                .device()
                .begin_command_buffer(command_buffer, &vk::CommandBufferBeginInfo::default())
        }
        .map_err(|result| VulkanSmokeRendererError::VulkanOperation {
            context: "vkBeginCommandBuffer(scene)",
            result,
        })?;
        Ok(command_buffer)
    }

    fn end_scene_recording(
        &mut self,
        command_buffer: vk::CommandBuffer,
    ) -> Result<(), VulkanSmokeRendererError> {
        let pending = std::mem::take(&mut self.ngi_com.pending_clears);
        let device = self.device_ref()?;
        let back_buffer = self.back_buffer_ref()?;
        if !pending.is_empty() {
            // A scene that never opened the main pass: a pass that loads and
            // stores both attachments carries the clears.
            let (width, height) = back_buffer.extent();
            let begin = vk::RenderPassBeginInfo::default()
                .render_pass(back_buffer.render_pass)
                .framebuffer(back_buffer.framebuffer)
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: vk::Extent2D { width, height },
                });
            // SAFETY: The scene command buffer is recording outside a render
            // pass, and the back buffer framebuffer matches its render pass.
            unsafe {
                device.device().cmd_begin_render_pass(
                    command_buffer,
                    &begin,
                    vk::SubpassContents::INLINE,
                );
                for clear in &pending {
                    device.device().cmd_clear_attachments(
                        command_buffer,
                        &[clear.attachment],
                        &[clear.rect],
                    );
                }
                device.device().cmd_end_render_pass(command_buffer);
            }
        }
        // SAFETY: Every render pass in the scene command buffer has ended.
        unsafe { device.device().end_command_buffer(command_buffer) }.map_err(|result| {
            VulkanSmokeRendererError::VulkanOperation {
                context: "vkEndCommandBuffer(scene)",
                result,
            }
        })?;
        let command_buffers = [command_buffer];
        let submit = [vk::SubmitInfo::default().command_buffers(&command_buffers)];
        // SAFETY: The scene command buffer is recorded and every resource it
        // references is live; the present submission or the empty fenced batch
        // that follows on the same queue carries the slot fence.
        unsafe {
            device
                .device()
                .queue_submit(device.graphics_queue(), &submit, vk::Fence::null())
        }
        .map_err(|result| VulkanSmokeRendererError::VulkanOperation {
            context: "vkQueueSubmit(scene)",
            result,
        })
    }

    fn clear_now(&self, command_buffer: vk::CommandBuffer, clears: &[PendingClear]) {
        let Ok(device) = self.device_ref() else {
            return;
        };
        for clear in clears {
            // SAFETY: The main render pass is open in this recording command
            // buffer and the rectangle lies inside its render area.
            unsafe {
                device.device().cmd_clear_attachments(
                    command_buffer,
                    &[clear.attachment],
                    &[clear.rect],
                );
            }
        }
    }
}

impl Com for VulkanSmokeRenderer {
    fn draw_flip_to_gdi(&mut self, _draw: u32) -> u32 {
        panic!("Ngi32.dll RVA 0x7d60: FlipToGDISurface is not on the frame path")
    }

    fn draw_restore_all(&mut self, draw: u32) -> u32 {
        debug_assert_eq!(draw, DRAW, "RestoreAllSurfaces on the IDirectDraw7 object");
        match self.restore_primary() {
            Ok(()) => 0,
            Err(error) => self.com_fail(error),
        }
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
        debug_assert_eq!(
            (surface, src, flags, fx),
            (PRIMARY, BACK, 0x0100_0000, 0),
            "Blt of the back buffer to the primary surface with DDBLT_WAIT"
        );
        let (Some(dst), Some(src_rect)) = (dst, src_rect) else {
            panic!("Ngi32.dll RVA 0x6d00: Blt without rectangles is not on the frame path");
        };
        // The swapchain image is the client area: screen coordinates minus
        // the client origin.
        let [x, y] = self.ngi_com.client_origin;
        let dst = [
            dst[0].wrapping_sub(x),
            dst[1].wrapping_sub(y),
            dst[2].wrapping_sub(x),
            dst[3].wrapping_sub(y),
        ];
        self.copy_to_window(src_rect, dst)
    }

    fn surface_blt_fast(
        &mut self,
        _surface: u32,
        _x: u32,
        _y: u32,
        _src: u32,
        _src_rect: Option<[i32; 4]>,
        _flags: u32,
    ) -> u32 {
        panic!("Ngi32.dll RVA 0x6e80: BltFast is not on the frame path")
    }

    fn surface_flip(&mut self, surface: u32, target: u32, flags: u32) -> u32 {
        debug_assert_eq!(
            (surface, target, flags),
            (PRIMARY, 0, 1),
            "Flip of the primary flip chain with DDFLIP_WAIT"
        );
        // The fullscreen viewport is the display mode, the swapchain extent.
        let rect = self.back_buffer_rect();
        self.copy_to_window(rect, rect)
    }

    fn surface_flip_status(&mut self, _surface: u32, _flags: u32) -> u32 {
        panic!("Ngi32.dll RVA 0x6e50: GetFlipStatus is not on the frame path")
    }

    fn surface_is_lost(&mut self, surface: u32) -> u32 {
        debug_assert_eq!(surface, PRIMARY, "IsLost of the primary surface");
        if self.ngi_com.lost {
            DDERR_SURFACELOST
        } else {
            0
        }
    }

    fn device_begin_scene(&mut self, device: u32) -> u32 {
        debug_assert_eq!(device, DEVICE, "BeginScene on the Direct3D device");
        assert!(
            self.ngi_com.scene.is_none(),
            "Ngi32.dll RVA 0x6f70: BeginScene inside a scene is not on the frame path"
        );
        match self.begin_scene_recording() {
            Ok(command_buffer) => {
                self.ngi_com.scene = Some(SceneRecording {
                    command_buffer,
                    in_main_pass: Cell::new(false),
                });
                0
            }
            Err(error) => self.com_fail(error),
        }
    }

    fn device_end_scene(&mut self, device: u32) -> u32 {
        debug_assert_eq!(device, DEVICE, "EndScene on the Direct3D device");
        let Some(scene) = self.ngi_com.scene.take() else {
            // BeginScene failed with a fatal error that draw_frame returns.
            assert!(
                self.ngi_com.com_error.is_some(),
                "Ngi32.dll RVA 0x6fc0: EndScene outside a scene is not on the frame path"
            );
            return E_FAIL;
        };
        match self.end_scene_recording(scene.command_buffer) {
            Ok(()) => 0,
            Err(error) => self.com_fail(error),
        }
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
        debug_assert_eq!(device, DEVICE, "Clear on the Direct3D device");
        assert!(
            flags & D3DCLEAR_STENCIL == 0,
            "Ngi32.dll RVA 0x7ca0: stencil Clear is not on the frame path"
        );
        // D3D7 Clear with no rectangles clears the whole viewport.
        let rect = match (count, rect) {
            (0, _) => self.ngi_com.viewport,
            (1, Some(rect)) => rect,
            _ => panic!("Ngi32.dll RVA 0x7ca0: Clear of {count} rectangles"),
        };
        let bounds = self.back_buffer_rect();
        let left = rect[0].max(bounds[0]);
        let top = rect[1].max(bounds[1]);
        let right = rect[2].min(bounds[2]);
        let bottom = rect[3].min(bounds[3]);
        if left >= right || top >= bottom {
            return 0;
        }
        let rect = vk::ClearRect::default()
            .rect(vk::Rect2D {
                offset: vk::Offset2D { x: left, y: top },
                extent: vk::Extent2D {
                    width: right.abs_diff(left),
                    height: bottom.abs_diff(top),
                },
            })
            .layer_count(1);
        let mut clears = Vec::with_capacity(2);
        if flags & D3DCLEAR_TARGET != 0 {
            clears.push(PendingClear {
                attachment: vk::ClearAttachment::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .color_attachment(0)
                    .clear_value(vk::ClearValue {
                        color: vk::ClearColorValue {
                            float32: d3d_color(color),
                        },
                    }),
                rect,
            });
        }
        if flags & D3DCLEAR_ZBUFFER != 0 {
            clears.push(PendingClear {
                attachment: vk::ClearAttachment::default()
                    .aspect_mask(vk::ImageAspectFlags::DEPTH)
                    .clear_value(vk::ClearValue {
                        depth_stencil: vk::ClearDepthStencilValue {
                            depth: f32::from_bits(z),
                            stencil,
                        },
                    }),
                rect,
            });
        }
        match &self.ngi_com.scene {
            Some(scene) if scene.in_main_pass.get() => {
                self.clear_now(scene.command_buffer, &clears);
            }
            // The Clear at World3D 0x13ca1 comes before BeginScene; it is
            // recorded when the main pass on the back buffer begins.
            _ => self.ngi_com.pending_clears.extend(clears),
        }
        0
    }

    fn device_set_transform(&mut self, _device: u32, _kind: u32, _m: &[u32; 16]) -> u32 {
        panic!("Ngi32.dll RVA 0x8090: SetTransform is not on the frame path")
    }

    fn device_set_material(&mut self, _device: u32, _material: Option<&[u32; 17]>) -> u32 {
        panic!("Ngi32.dll RVA 0x8bb0: SetMaterial is not on the frame path")
    }

    fn device_get_material(&mut self, _device: u32, _material: Option<&mut [u32; 17]>) -> u32 {
        panic!("Ngi32.dll RVA 0x8bd0: GetMaterial is not on the frame path")
    }

    fn device_set_light(&mut self, _device: u32, _index: u32, _light: Option<&[u32; 26]>) -> u32 {
        panic!("Ngi32.dll RVA 0x8b50: SetLight is not on the frame path")
    }

    fn device_get_light(
        &mut self,
        _device: u32,
        _index: u32,
        _light: Option<&mut [u32; 26]>,
    ) -> u32 {
        panic!("Ngi32.dll RVA 0x8b80: GetLight is not on the frame path")
    }

    fn device_light_enable(&mut self, _device: u32, _index: u32, _enable: u32) -> u32 {
        panic!("Ngi32.dll RVA 0x8b20: LightEnable is not on the frame path")
    }

    fn device_get_light_enable(&mut self, _device: u32, _index: u32, _enable: &mut u32) -> u32 {
        panic!("Ngi32.dll RVA 0x8ae0: GetLightEnable is not on the frame path")
    }

    fn device_set_clip_plane(
        &mut self,
        _device: u32,
        _index: u32,
        _plane: Option<&[u32; 4]>,
    ) -> u32 {
        panic!("Ngi32.dll RVA 0x8aa0: SetClipPlane is not on the frame path")
    }

    fn device_get_clip_plane(
        &mut self,
        _device: u32,
        _index: u32,
        _plane: Option<&mut [u32; 4]>,
    ) -> u32 {
        panic!("Ngi32.dll RVA 0x8a70: GetClipPlane is not on the frame path")
    }

    fn sleep(&mut self, ms: u32) {
        #[cfg(windows)]
        // SAFETY: Sleep has no memory arguments.
        unsafe {
            windows_sys::Win32::System::Threading::Sleep(ms);
        }
        #[cfg(not(windows))]
        if ms == 0 {
            std::thread::yield_now();
        } else {
            std::thread::sleep(std::time::Duration::from_millis(u64::from(ms)));
        }
    }

    fn get_client_rect(&mut self, window: u32, rect: &mut [i32; 4]) -> u32 {
        debug_assert_eq!(window, self.ngi_com.window as u32, "the game window");
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::{HWND, RECT};
            let mut client = RECT {
                left: rect[0],
                top: rect[1],
                right: rect[2],
                bottom: rect[3],
            };
            // SAFETY: The handle is the live game window that owns the Vulkan
            // surface, and `client` is a local RECT.
            let result = unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(
                    self.ngi_com.window as HWND,
                    &mut client,
                )
            };
            *rect = [client.left, client.top, client.right, client.bottom];
            result as u32
        }
        #[cfg(not(windows))]
        {
            *rect = self.back_buffer_rect();
            1
        }
    }

    fn client_to_screen(&mut self, window: u32, point: &mut [i32; 2]) -> u32 {
        debug_assert_eq!(window, self.ngi_com.window as u32, "the game window");
        let client_origin = *point == [0, 0];
        #[cfg(windows)]
        let result = {
            use windows_sys::Win32::Foundation::{HWND, POINT};
            let mut screen = POINT {
                x: point[0],
                y: point[1],
            };
            // SAFETY: The handle is the live game window that owns the Vulkan
            // surface, and `screen` is a local POINT.
            let result = unsafe {
                windows_sys::Win32::Graphics::Gdi::ClientToScreen(
                    self.ngi_com.window as HWND,
                    &mut screen,
                )
            };
            *point = [screen.x, screen.y];
            result as u32
        };
        #[cfg(not(windows))]
        let result = 1;
        if client_origin {
            self.ngi_com.client_origin = *point;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::{d3d_color, Ngi};
    use fparkan_x87::ngi32::create::renderer_ref;

    #[test]
    fn renderer_image_matches_the_windowed_and_fullscreen_constructor_paths() {
        let windowed = Ngi::new(true, 32, (800, 600), 0x0001_0203);
        assert_eq!(windowed.drivers.renderer, super::THIS);
        let r = renderer_ref(&windowed.heap, windowed.drivers.renderer);
        assert_eq!(
            [r[3], r[4], r[6], r[7], r[8], r[9], r[10], r[11]],
            [super::PRIMARY, super::BACK, 0, 0, 800, 600, 800, 600]
        );
        assert_eq!(
            [r[0x18], r[0x19], r[0x44], r[0x45], r[0x46]],
            [32, 0x10, 1, 1, 1]
        );
        assert_eq!(windowed.globals.window, 0x0001_0203);
        assert_eq!(windowed.heap.word(super::DRIVER + 0x45c, 0x7cde), 0);
        assert_eq!(windowed.control_word, 0x007f);
        let fullscreen = Ngi::new(false, 16, (640, 480), 1);
        let r = renderer_ref(&fullscreen.heap, fullscreen.drivers.renderer);
        assert_eq!([r[0x19], r[0x45], r[0x46]], [0, 0, 1 | 1 << 24]);
    }

    #[test]
    fn d3d_colors_convert_argb_to_rgba() {
        assert_eq!(d3d_color(0xff00_0000), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(d3d_color(0x00ff_8000), [1.0, 128.0 / 255.0, 0.0, 0.0]);
    }
}
