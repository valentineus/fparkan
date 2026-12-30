#![allow(unsafe_code)]
//! The DirectDraw 7, Direct3D 7 and Win32 calls of the Ngi32.dll renderer
//! frame methods (`fparkan_x87::ngi32::render::Com`), answered by the Vulkan
//! renderer.
//!
//! The ported methods see the handles the startup model [`Dx7`] handed out.
//! The primary surface is the swapchain, the back buffer is
//! [`super::swapchain_resources::VulkanBackBuffer`], a D3D scene is one
//! recording of the frame slot's scene command buffer, and the window calls
//! go to the real Win32 functions on the game window through [`Dx7`].
//! Methods that the frame path does not reach panic with the Ngi32 RVA of the
//! calling slot.

use std::cell::Cell;

use ash::vk;
use fparkan_platform::NativeWindowHandles;
use fparkan_x87::ngi32::construct::{CtorCom, CtorData};
use fparkan_x87::ngi32::create::{release_7d80, renderer_ref, RENDERER_VTABLE};
use fparkan_x87::ngi32::driver::{Drivers, Heap};
use fparkan_x87::ngi32::font_object::{create_font_7dd0, set_colors_10cc0, FONT_VTABLE};
use fparkan_x87::ngi32::palette::create_palette_7f50;
use fparkan_x87::ngi32::render::{technique_available_8940, Com, Globals};
use fparkan_x87::ngi32::resfile::{LibraryDocuments, ResFiles};
use fparkan_x87::ngi32::resource::ResourceLists;
use fparkan_x87::ngi32::sound::Sound;
use fparkan_x87::ngi32::texture_object::create_texture_7e10;
use fparkan_x87::X87Stack;
use raw_window_handle::RawWindowHandle;

use super::dx7::Dx7;
use super::ngi_startup::Started;
use super::terrain_buffers::TerrainBuffers;
use super::terrain_view::TerrainView;
use super::{VulkanSmokeRenderer, VulkanSmokeRendererError};

mod landscape;
mod research;
mod sound;

#[cfg(test)]
pub(in crate::ffi) use research::world_queue_mode_33e8;

const DDERR_SURFACELOST: u32 = 0x8876_01c2;
const E_FAIL: u32 = 0x8000_4005;
const D3DCLEAR_TARGET: u32 = 1;
const D3DCLEAR_ZBUFFER: u32 = 2;
const D3DCLEAR_STENCIL: u32 = 4;

/// The Ngi32.dll state the startup left ([`super::ngi_startup::startup`]):
/// the CRT heap blocks, among them the renderer object at
/// `drivers.renderer`, the .data words, and the x87 control word and MXCSR
/// the frame methods run under.
pub(super) struct Ngi {
    pub(super) heap: Heap,
    pub(super) globals: Globals,
    pub(super) drivers: Drivers,
    /// .data 0x3a058..0x3a36c and the DirectDraw / DirectSound entry points.
    /// Used by the camera operations and shutdown.
    pub(super) data: CtorData,
    /// Ngi32.dll sound singleton and its .data settings.
    pub(super) sound: Sound,
    pub(super) control_word: u16,
    /// MXCSR as the runtime, camera matrix comparison 0x1dff0 and FastProc left it.
    pub(super) mxcsr: u32,
    /// Ngi32.dll .data 0x3722c, the shared scratch word of FastProc +0x2c and +0x98.
    pub(super) length_3722c: u32,
    /// World3D 0x10795170, the renderer stored by stdNewScreenSize 0x142a0
    /// and stdInitGame @0x1406b, cleared by 0x13680 @0x1373b.
    pub(super) world_renderer: u32,
    /// World3D.dll .bss 0x10795184, the sound reference held by stdInitGame.
    pub(super) world_sound_795184: u32,
    /// services.dll IDisplay +0x504..0x518, the selected video mode.
    pub(super) display_mode: [u32; 6],
    /// .data 0x3a48c..0x3a494, the resource list heads; 0 after the
    /// startup, as in the capture's constructor snapshot.
    pub(super) lists: ResourceLists,
    /// CShade's globals, both CPrimBuffers with their layer tables, and
    /// Terrain's four lazy pool slots.
    pub(super) terrain_buffers: TerrainBuffers,
    pub(super) components: fparkan_world::components::Components,
    pub(super) world_queue_79516c: u32,
    pub(super) queue_count_7951d0: u32,
    pub(super) queue_flag_7951b4: u32,
    pub(super) queue_7951f0: u32,
    pub(super) queue_init_sample_526a: Option<u32>,
    pub(super) net_attached: bool,
    pub(super) queue_player: fparkan_world::registry::QueuePlayer,
    pub(super) classes_3a758: Vec<u32>,
    pub(super) groups_1554a8: Vec<u32>,
    /// World3D.dll .data 0x13d520. GetIGObject and the registration, removal
    /// and component diagnostics share this storage.
    pub(super) world_diagnostic_13d520: [u8; 128],
    pub(super) game_ms_32a38: u32,
    pub(super) world_shader_795174: u32,
    /// World3D's owning Terrain World reference, stored @0x1419d.
    pub(super) world_7951a4: u32,
    pub(super) word_795238: u32,
    pub(super) window_795168: u32,
    pub(super) component_refs: [u32; 3],
    /// Terrain's main and instrument cameras and the Ngi32 camera's x87 stack.
    pub(super) terrain_view: TerrainView,
    /// .data 0x3a668 (the resource path object) and 0x3a66c (the open
    /// resource libraries).
    pub(super) res_files: ResFiles,
    /// The NRes documents the library slots read
    /// ([`fparkan_x87::ngi32::resfile::LibraryDocuments`]); not Ngi32 state.
    pub(super) documents: LibraryDocuments,
}

impl Ngi {
    // World3D.dll RVA 0x7860. The diagnostic remains live across calls.
    pub(super) fn world_object_7860(&mut self, id: u32) -> u32 {
        fparkan_world::registry::get_ig_object(
            &self.groups_1554a8,
            id,
            &mut self.world_diagnostic_13d520,
        )
    }

    // World3D.dll RVA 0x13e90, stdInitGame @0x14059..0x140ad on an existing display.
    pub(super) fn init_game_technique_13e90(&mut self) -> Result<u32, String> {
        let r = super::ngi_startup::get_3d_render(&mut self.heap, &mut self.drivers);
        self.world_renderer = r;
        if r == 0 {
            return Err("World3D.dll RVA 0x1408c: no renderer on the existing display".into());
        }
        let refs = self.heap.word(r.wrapping_add(4), 0x14059);
        eprintln!("ngi32_coverage world3d_init_renderer renderer={r:08x} refs={refs}");
        assert_eq!(
            self.heap.word(r, 0x1409b),
            RENDERER_VTABLE,
            "World3D.dll RVA 0x1409b: invalid renderer vtable"
        );
        Ok(technique_available_8940(renderer_ref(&self.heap, r), 6))
    }

    // World3D.dll RVA 0x13680, renderer release sequence @0x13722..0x1373b.
    pub(super) fn close_game_renderer_13680(&mut self, dx7: &mut Dx7) -> u32 {
        let r = super::ngi_startup::get_3d_render(&mut self.heap, &mut self.drivers);
        if r == 0 {
            return 0;
        }
        let after_get = self.heap.word(r.wrapping_add(4), 0x13722);
        assert_eq!(
            self.heap.word(r, 0x1372d),
            RENDERER_VTABLE,
            "World3D.dll RVA 0x1372d: invalid renderer vtable"
        );
        let first = release_7d80(
            &mut self.globals,
            &mut self.drivers,
            &mut self.data,
            &mut self.heap,
            &mut self.lists,
            dx7,
            r,
        );
        assert_eq!(
            self.heap.word(r, 0x13734),
            RENDERER_VTABLE,
            "World3D.dll RVA 0x13734: invalid renderer vtable"
        );
        let second = release_7d80(
            &mut self.globals,
            &mut self.drivers,
            &mut self.data,
            &mut self.heap,
            &mut self.lists,
            dx7,
            r,
        );
        self.world_renderer = 0;
        eprintln!("ngi32_coverage world3d_close_renderer renderer={r:08x} after_get={after_get} first={first} second={second} world={:08x}", self.world_renderer);
        second
    }

    // services.dll RVA 0x9926 and 0x9939, caller stand-in: obtain a weak
    // renderer by immediately releasing the reference from niGet3DRender.
    pub(super) fn services_renderer(&mut self, dx7: &mut Dx7) -> u32 {
        let renderer = super::ngi_startup::get_3d_render(&mut self.heap, &mut self.drivers);
        if renderer != 0 {
            fparkan_x87::ngi32::create::release_7d80(
                &mut self.globals,
                &mut self.drivers,
                &mut self.data,
                &mut self.heap,
                &mut self.lists,
                dx7,
                renderer,
            );
        }
        renderer
    }

    /// Renderer vtable slot +0x3c, CreatePalette 0x7f50, on the renderer
    /// World3D keeps (0x10795170), with `dx7` for its outside calls.
    pub(super) fn create_palette_3c(&mut self, dx7: &mut Dx7, src: u32, flags: u32) -> u32 {
        let Ngi {
            heap,
            lists,
            world_renderer,
            ..
        } = self;
        create_palette_7f50(lists, heap, dx7, *world_renderer, src, flags)
    }

    /// Renderer vtable slot +0x58, CreateFont 0x7dd0, on the renderer
    /// World3D keeps (0x10795170), with `dx7` for its outside calls: `src`
    /// is the font data (flag 0x400000), `palette` the NGI palette object or
    /// 0. Returns the font object's VA (0 when operator new fails).
    ///
    /// The FPU state World3D hands over is not modelled (an empty stack, as
    /// after FNINIT): on the system font's path (a P8 source to a 4444
    /// surface) Ngi32 runs only the EMMS of 0xfaa9 and no FP arithmetic.
    pub(super) fn create_font_58(
        &mut self,
        dx7: &mut Dx7,
        src: u32,
        flags: u32,
        palette: u32,
    ) -> u32 {
        let Ngi {
            heap,
            globals,
            data,
            lists,
            world_renderer,
            ..
        } = self;
        let mut x87 = X87Stack::EMPTY;
        create_font_7dd0(
            lists,
            globals,
            data,
            heap,
            dx7,
            &mut x87,
            *world_renderer,
            src,
            flags,
            palette,
        )
    }

    /// Renderer vtable slot +0x38, CreateTexture 0x7e10, on the renderer
    /// World3D keeps (0x10795170), with `dx7` for its outside calls: `src`
    /// is the Texm data (flag 0x400000), `palette` the NGI palette object or
    /// 0. Returns the texture object's VA (0 when operator new fails).
    ///
    /// The FPU state World3D hands over is not modelled (an empty stack, as
    /// after FNINIT). A texture without a Page chunk runs only the EMMS of
    /// 0xfaa9 and no FP arithmetic; one with Page records computes them in
    /// 0xff60 on that empty stack.
    pub(super) fn create_texture_38(
        &mut self,
        dx7: &mut Dx7,
        src: u32,
        flags: u32,
        palette: u32,
    ) -> u32 {
        let Ngi {
            heap,
            globals,
            data,
            lists,
            world_renderer,
            ..
        } = self;
        let mut x87 = X87Stack::EMPTY;
        create_texture_7e10(
            lists,
            globals,
            data,
            heap,
            dx7,
            &mut x87,
            *world_renderer,
            src,
            flags,
            palette,
        )
    }

    /// World3D 0x134d0's call of font slot +0x08 (0x10cc0) @0x13660..
    /// 0x1366e: the vtable read @0x1366a, then the colours `first` and the
    /// six words `second` (World3D's stack arrays, passed whole). Returns
    /// the font (EAX of 0x10cc0, discarded by World3D).
    pub(super) fn font_slot_08(&mut self, font: u32, first: &[u32; 6], second: &[u32; 6]) -> u32 {
        // 0x1366a: MOV ECX,dword ptr [EAX]; a NULL or unmapped font faults.
        assert!(
            self.heap.mapped(font),
            "World3D.dll RVA 0x1366a: the font {font:#x} is not an object"
        );
        let vtable = self.heap.word(font, 0x1366a);
        assert!(
            vtable == FONT_VTABLE,
            "World3D.dll RVA 0x1366e: call through slot 0x8 of vtable {vtable:#x}, not the font's"
        );
        set_colors_10cc0(&mut self.heap, font, Some(first), Some(second))
    }
}

impl From<Started> for Ngi {
    fn from(started: Started) -> Self {
        let Started {
            mut heap,
            globals,
            drivers,
            data,
            control_word,
            mxcsr,
            world_renderer,
            lists,
            display,
            ..
        } = started;
        // World3D.dll queue vtable +0x2c, GetIGObject.
        if !heap.mapped(0x1002_0a44) {
            heap.map_module(0x1002_0a44, 0x1000_7860_u32.to_le_bytes().to_vec().into());
        }
        landscape::initialize_world_zone_tables(&mut heap);
        Self {
            heap,
            globals,
            drivers,
            data,
            sound: Sound::default(),
            control_word,
            mxcsr,
            world_renderer,
            world_sound_795184: 0,
            display_mode: display.mode,
            lists,
            length_3722c: 0,
            terrain_buffers: TerrainBuffers::default(),
            components: fparkan_world::components::Components::default(),
            world_queue_79516c: 0,
            queue_count_7951d0: 0,
            queue_flag_7951b4: 0,
            queue_7951f0: 0,
            queue_init_sample_526a: None,
            net_attached: false,
            queue_player: Default::default(),
            classes_3a758: Vec::new(),
            groups_1554a8: Vec::new(),
            world_diagnostic_13d520: [0; 128],
            game_ms_32a38: 0,
            world_shader_795174: 0,
            world_7951a4: 0,
            word_795238: 0,
            window_795168: 0,
            component_refs: [0; 3],
            terrain_view: TerrainView::new(),
            res_files: ResFiles::default(),
            documents: LibraryDocuments::default(),
        }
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
    /// The DirectDraw 7 / Direct3D 7 objects the startup created, and the
    /// game window.
    pub(super) dx7: Dx7,
    /// IsLost of the primary surface: set by a resize request and by a
    /// present that found the swapchain out of date or suboptimal.
    pub(super) lost: bool,
    /// Clears recorded before the main render pass began.
    pub(super) pending_clears: Vec<PendingClear>,
    pub(super) scene: Option<SceneRecording>,
    /// Screen position of the client origin from the last ClientToScreen of (0, 0).
    pub(super) client_origin: [i32; 2],
    /// The first fatal Vulkan error met inside a COM call.
    pub(super) com_error: Option<VulkanSmokeRendererError>,
    /// Whether this frame's present submission carried the slot fence.
    pub(super) fenced: bool,
}

impl NgiComState {
    pub(super) fn new(dx7: Dx7) -> Self {
        Self {
            dx7,
            lost: false,
            pending_clears: Vec::new(),
            scene: None,
            client_origin: [0, 0],
            com_error: None,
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
        debug_assert!(
            self.ngi_com.dx7.is_draw(draw),
            "RestoreAllSurfaces on the IDirectDraw7 object"
        );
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
            (Some(surface), Some(src), flags, fx),
            (
                self.ngi_com.dx7.primary(),
                self.ngi_com.dx7.back(),
                0x0100_0000,
                0
            ),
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
            (Some(surface), target, flags),
            (self.ngi_com.dx7.primary(), 0, 1),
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
        debug_assert_eq!(
            Some(surface),
            self.ngi_com.dx7.primary(),
            "IsLost of the primary surface"
        );
        if self.ngi_com.lost {
            DDERR_SURFACELOST
        } else {
            0
        }
    }

    fn device_begin_scene(&mut self, device: u32) -> u32 {
        debug_assert!(
            self.ngi_com.dx7.is_device(device),
            "BeginScene on the Direct3D device"
        );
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
        debug_assert!(
            self.ngi_com.dx7.is_device(device),
            "EndScene on the Direct3D device"
        );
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
        debug_assert!(
            self.ngi_com.dx7.is_device(device),
            "Clear on the Direct3D device"
        );
        assert!(
            flags & D3DCLEAR_STENCIL == 0,
            "Ngi32.dll RVA 0x7ca0: stencil Clear is not on the frame path"
        );
        // D3D7 Clear with no rectangles clears the last viewport set by
        // the constructor (0x6620) or the camera (0x7170).
        let rect = match (count, rect) {
            (0, _) => {
                let [x, y, width, height, ..] = self
                    .ngi_com
                    .dx7
                    .viewport()
                    .expect("Ngi32.dll RVA 0x7ca0: Clear before the constructor's SetViewport");
                let corner = |origin: u32, size: u32| to_i32(origin.wrapping_add(size));
                [to_i32(x), to_i32(y), corner(x, width), corner(y, height)]
            }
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

    fn device_set_transform(&mut self, device: u32, kind: u32, m: &[u32; 16]) -> u32 {
        let hr = CtorCom::device_set_transform(&mut self.ngi_com.dx7, device, kind, m);
        if kind == 1 {
            static TRACE_WORLD: std::sync::Once = std::sync::Once::new();
            TRACE_WORLD.call_once(|| {
                if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
                    == Some(std::ffi::OsStr::new("1"))
                {
                    eprintln!(
                        "ngi32_coverage terrain_shadow_device device={device:08x} kind={kind:08x} scene={} matrix={m:08x?} hr={hr:08x}",
                        u32::from(self.ngi_com.scene.is_some())
                    );
                }
            });
        }
        hr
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
        CtorCom::get_client_rect(&mut self.ngi_com.dx7, window, rect)
    }

    fn client_to_screen(&mut self, window: u32, point: &mut [i32; 2]) -> u32 {
        let client_origin = *point == [0, 0];
        let result = self.ngi_com.dx7.client_to_screen(window, point);
        if client_origin {
            self.ngi_com.client_origin = *point;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::d3d_color;

    #[test]
    fn d3d_colors_convert_argb_to_rgba() {
        assert_eq!(d3d_color(0xff00_0000), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(d3d_color(0x00ff_8000), [1.0, 128.0 / 255.0, 0.0, 0.0]);
    }
}
