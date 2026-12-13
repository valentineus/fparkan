//! Ngi32.dll renderer resources: the .data list heads of the resource objects
//! and the outside calls their methods make.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! Each resource object pushes itself onto a singly linked list whose head is
//! a .data word; the objects live in [`super::driver::Heap`] at the address
//! operator new returned.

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

/// Win32 calls of the resource methods. Pointers are passed as the VAs the
/// original passes; results are returned as raw dwords.
pub trait ResourceCom {
    /// IsBadWritePtr (IAT 0x31090): non-zero when `bytes` bytes at `p` are
    /// not writable.
    fn is_bad_write_ptr(&mut self, p: u32, bytes: u32) -> u32;
}
