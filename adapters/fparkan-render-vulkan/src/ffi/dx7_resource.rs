//! The Win32 and DirectDraw 7 / Direct3D 7 calls of the Ngi32.dll resource
//! methods ([`ResourceCom`]) on the [`Dx7`] object model.
//!
//! The model answers Lock and Unlock of a texture-surface level (the mip
//! upload 0xf9b0 and the lockable's 0x107b0 / 0x10b30): lpSurface is memory
//! that [`Dx7`] maps into the heap from Lock to Unlock
//! ([`Dx7::lock_texture`], [`Dx7::unlock_texture`]). Vertex-buffer creation,
//! Lock and Unlock also operate on the Direct3D model. Palette and draw calls
//! stop with the method and the Ngi32 RVA of the instruction that makes it
//! (each method has one caller in the port). The renderer's CreatePalette
//! 0x7f50 with flag 0x400000 (World3D 0x134d0 @0x135c2) calls none of them:
//! its outside call is operator new ([`fparkan_x87::ngi32::driver::DriverCom`]).
//! The system font of World3D 0x134d0 @0x13624 (CreateFont 0x7dd0 on a P8
//! source to a 4444 surface) calls Lock and Unlock once.

use fparkan_x87::ngi32::driver::{Heap, SurfaceDesc};
use fparkan_x87::ngi32::resource::ResourceCom;

use super::dx7::{Dx7, TEXTURE_LOCK_FLAGS};

// A resource call the model does not answer yet.
fn not_modelled(method: &str, rva: u32) -> ! {
    panic!("Ngi32.dll RVA {rva:#x}: {method} is not modelled yet")
}

impl ResourceCom for Dx7 {
    fn is_bad_write_ptr(&mut self, _: u32, _: u32) -> u32 {
        // ngiFree 0x19e80, reached from 0x7f50 without flag 0x400000 and
        // from 0xfb30.
        not_modelled("IsBadWritePtr", 0x19e88)
    }

    fn draw_create_palette(
        &mut self,
        _: u32,
        _: u32,
        _: &[u32; 0x100],
        _: &mut u32,
        _: u32,
    ) -> u32 {
        not_modelled("IDirectDraw7::CreatePalette", 0xff29)
    }

    /// The callers 0xfa4c (0xf9b0) and 0x107f4 (0x107b0) pass no
    /// rectangle, the flags 0x821 and no event.
    fn surface_lock(
        &mut self,
        heap: &mut Heap,
        surface: u32,
        rect: u32,
        desc: &mut SurfaceDesc,
        flags: u32,
        event: u32,
    ) -> u32 {
        assert_eq!(
            (rect, flags, event),
            (0, TEXTURE_LOCK_FLAGS, 0),
            "Ngi32.dll RVA 0xfa4c / 0x107f4: IDirectDrawSurface7::Lock rectangle, flags and event \
             not captured"
        );
        self.lock_texture(heap, surface, desc)
    }

    /// The callers 0xfab9 (0xf9b0) and 0x10b5c (0x10b30) pass no
    /// rectangle.
    fn surface_unlock(&mut self, heap: &mut Heap, surface: u32, rect: u32) -> u32 {
        assert_eq!(
            rect, 0,
            "Ngi32.dll RVA 0xfab9 / 0x10b5c: IDirectDrawSurface7::Unlock rectangle not captured"
        );
        self.unlock_texture(heap, surface)
    }

    fn surface_set_palette(&mut self, _: u32, _: u32) -> u32 {
        not_modelled("IDirectDrawSurface7::SetPalette", 0xff3b)
    }

    fn palette_release(&mut self, _: u32) -> u32 {
        not_modelled("IDirectDrawPalette::Release", 0xff4e)
    }

    fn device_get_direct3d(&mut self, device: u32, out: &mut u32) -> u32 {
        self.get_direct3d(device, out)
    }

    fn d3d_create_vertex_buffer(
        &mut self,
        d3d: u32,
        desc: &[u32; 4],
        out: &mut u32,
        flags: u32,
    ) -> u32 {
        self.create_vertex_buffer(d3d, desc, out, flags)
    }

    fn vertex_buffer_lock(
        &mut self,
        heap: &mut Heap,
        buffer: u32,
        flags: u32,
        data: &mut u32,
        size: u32,
    ) -> u32 {
        self.lock_vertex_buffer(heap, buffer, flags, data, size)
    }

    fn vertex_buffer_unlock(&mut self, heap: &mut Heap, buffer: u32) -> u32 {
        self.unlock_vertex_buffer(heap, buffer)
    }

    fn device_draw_primitive_vb(&mut self, _: u32, _: u32, _: u32, _: u32, _: u32, _: u32) -> u32 {
        not_modelled("IDirect3DDevice7::DrawPrimitiveVB", 0x75d4)
    }

    fn device_draw_indexed_primitive_vb(
        &mut self,
        _: &Heap,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> u32 {
        not_modelled("IDirect3DDevice7::DrawIndexedPrimitiveVB", 0x75b1)
    }
}
