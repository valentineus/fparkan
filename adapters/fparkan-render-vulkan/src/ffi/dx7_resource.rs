//! The Win32 and DirectDraw 7 / Direct3D 7 calls of the Ngi32.dll resource
//! methods ([`ResourceCom`]) on the [`Dx7`] object model.
//!
//! The model has no palette, texture-surface, lockable or vertex-buffer
//! objects yet, so every call stops with the method and the Ngi32 RVA of the
//! instruction that makes it (each method has one caller in the port). The
//! renderer's CreatePalette 0x7f50 with flag 0x400000, the only resource
//! method the game runs so far (World3D 0x134d0 @0x135c2), calls none of
//! them: its outside call is operator new ([`fparkan_x87::ngi32::driver::DriverCom`]).

use fparkan_x87::ngi32::driver::{Heap, SurfaceDesc};
use fparkan_x87::ngi32::resource::ResourceCom;

use super::dx7::Dx7;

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

    fn surface_lock(
        &mut self,
        _: &mut Heap,
        _: u32,
        _: u32,
        _: &mut SurfaceDesc,
        _: u32,
        _: u32,
    ) -> u32 {
        not_modelled("IDirectDrawSurface7::Lock", 0xfa4c)
    }

    fn surface_unlock(&mut self, _: &mut Heap, _: u32, _: u32) -> u32 {
        not_modelled("IDirectDrawSurface7::Unlock", 0xfab9)
    }

    fn surface_set_palette(&mut self, _: u32, _: u32) -> u32 {
        not_modelled("IDirectDrawSurface7::SetPalette", 0xff3b)
    }

    fn palette_release(&mut self, _: u32) -> u32 {
        not_modelled("IDirectDrawPalette::Release", 0xff4e)
    }

    fn device_get_direct3d(&mut self, _: u32, _: &mut u32) -> u32 {
        not_modelled("IDirect3DDevice7::GetDirect3D", 0x116a4)
    }

    fn d3d_create_vertex_buffer(&mut self, _: u32, _: &[u32; 4], _: &mut u32, _: u32) -> u32 {
        not_modelled("IDirect3D7::CreateVertexBuffer", 0x116db)
    }

    fn vertex_buffer_lock(&mut self, _: u32, _: u32, _: &mut u32, _: u32) -> u32 {
        not_modelled("IDirect3DVertexBuffer7::Lock", 0x1161b)
    }

    fn vertex_buffer_unlock(&mut self, _: u32) -> u32 {
        not_modelled("IDirect3DVertexBuffer7::Unlock", 0x11636)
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
