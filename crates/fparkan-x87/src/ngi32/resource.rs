//! Ngi32.dll renderer resources: the .data list heads of the resource objects
//! and the outside calls their methods make.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! Each resource object pushes itself onto a singly linked list whose head is
//! a .data word; the objects live in [`super::driver::Heap`] at the address
//! operator new returned.

use super::driver::{Heap, SurfaceDesc};

/// Ngi32.dll .data list heads of the resource objects (0 = empty list).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceLists {
    /// 0x3a48c, texture objects.
    pub textures: u32,
    /// 0x3a490, palette objects (vtable 0x10031880), next at +0x40c.
    pub palettes: u32,
    /// 0x3a494, vertex buffer objects.
    pub vertex_buffers: u32,
}

/// Win32 and DirectDraw 7 calls of the resource methods that
/// [`super::construct::CtorCom`] does not declare. Pointers are passed as the
/// VAs the original passes; results are returned as raw dwords.
pub trait ResourceCom {
    /// IsBadWritePtr (IAT 0x31090): non-zero when `bytes` bytes at `p` are
    /// not writable.
    fn is_bad_write_ptr(&mut self, p: u32, bytes: u32) -> u32;
    /// IDirectDraw7::CreatePalette (+0x14): flags, the 256 PALETTEENTRY
    /// dwords, the new IDirectDrawPalette and the outer unknown.
    fn draw_create_palette(
        &mut self,
        draw: u32,
        flags: u32,
        entries: &[u32; 0x100],
        out: &mut u32,
        outer: u32,
    ) -> u32;
    /// IDirectDrawSurface7::Lock (+0x64): `rect` is the RECT pointer (NULL
    /// in every caller); the adapter writes lPitch and lpSurface into
    /// `desc`. lpSurface is the VA of memory the adapter keeps mapped in
    /// `heap` until Unlock, where the original writes the texels.
    fn surface_lock(
        &mut self,
        heap: &mut Heap,
        surface: u32,
        rect: u32,
        desc: &mut SurfaceDesc,
        flags: u32,
        event: u32,
    ) -> u32;
    /// IDirectDrawSurface7::Unlock (+0x80): `rect` is the RECT pointer
    /// (NULL in every caller). The texels written since Lock are in `heap`.
    fn surface_unlock(&mut self, heap: &mut Heap, surface: u32, rect: u32) -> u32;
    /// IDirectDrawSurface7::SetPalette (+0x7c).
    fn surface_set_palette(&mut self, surface: u32, palette: u32) -> u32;
    /// IDirectDrawPalette::Release (+0x08).
    fn palette_release(&mut self, palette: u32) -> u32;
}
