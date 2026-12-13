//! World3D.dll system resources of stdInitGame: the system palette.
//!
//! GOG World3D.dll, the stdInitGame 0x13e90 helper 0x134d0 (called at
//! 0x140da with the renderer and iron3d's arguments "sys.lib", "pal.pal",
//! "ARIALTEX.TFT", ..., "Textures.lib"). The libraries are Ngi32 objects:
//! the vtable 0x100318bc slots +0x0c (find by name 0x11e60), +0x10 (entry
//! size 0x11f50) and +0x18 (data pointer 0x11f80) are
//! [`NresDocument::find_bytes`], [`NresDocument::entry_size`] and
//! [`NresDocument::payload_offset`] on the same bytes that the renderer maps
//! as the library's view.

use std::sync::Arc;

use fparkan_nres::{decode, NresDocument, ReadProfile};
use fparkan_render_vulkan::VulkanSmokeRenderer;
use fparkan_vfs::Vfs;

/// The system library name, iron3d .rdata 0x10103918 (World3D 0x134d0's
/// third argument).
const SYSTEM_LIBRARY: &str = "sys.lib";
/// The palette entry name, iron3d .rdata 0x10103920 (0x134d0's fourth
/// argument).
const PALETTE: &[u8] = b"pal.pal";
/// The flags of the palette call @0x135b2: `src` is the data itself.
const PALETTE_FLAGS: u32 = 0x40_0000;

/// The sys.lib that niOpenResFile opened: the document of its bytes and the
/// base of its read-only view in the Ngi32 address space.
pub(super) struct SystemLibrary {
    pub document: NresDocument,
    /// The view base. Read only by the palette call so far; the system
    /// font (@0x1361f) reads it from the library again.
    #[allow(dead_code)]
    pub view: u32,
}

/// The World3D .data words of the system resources.
pub(super) struct World3dSystem {
    /// The game's file system, where niOpenResFile finds sys.lib.
    vfs: Arc<dyn Vfs>,
    /// .data 0x10795158, the system library (niOpenResFile @0x1356e).
    pub library: Option<SystemLibrary>,
    /// .data 0x10795180, the system palette (renderer slot +0x3c @0x135c2).
    /// Not read yet: the system font (@0x13624) is its first user.
    pub palette: u32,
}

impl World3dSystem {
    pub(super) fn new(vfs: Arc<dyn Vfs>) -> Self {
        Self {
            vfs,
            library: None,
            palette: 0,
        }
    }

    // World3D.dll RVA 0x134d0 (ledger `none`), caller stand-in, not a port.
    // It reproduces only these call sites, in this order: niOpenResFile
    // @0x1356e (stored @0x13577), find by name @0x13580, the palette data
    // pointer @0x135bd, renderer slot +0x3c @0x135c2 (stored @0x135cd).
    // Not made: the name copies 0x134d0..0x13530, the renderer slot +0x0c
    // call @0x13556, GetShade @0x13559 and the font part from 0x135d5 on.
    // The entry-size call @0x135a8 on Textures.lib ([0x1013b5b4]) is
    // omitted: 0x11f50 only reads that library's directory row and its
    // result is discarded (EAX is overwritten @0x135ab), so it has no
    // observable effect. The store of the palette to the caller's out word
    // @0x135d3 goes to an iron3d local and is not kept.
    // niOpenResFile itself (Ngi32 0x11a80, ledger `none`) is reduced to its
    // read-only file mapping: the path resolution through [0x1003a668]
    // +0x10 @0x11aab, the open-library cache walk at 0x1003a66c, the NRes
    // header read and the library object (operator new(0x68) @0x11c9a,
    // vtable 0x100318bc, 0x11d80) are not made. So the heap misses that
    // 0x68-byte block before the palette's, and 0x10795158 holds a Rust
    // document instead of a heap object.
    pub(super) fn system_palette_134d0(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
    ) -> Result<u32, String> {
        // 0x1356e: niOpenResFile maps the whole file read-only.
        let path = fparkan_path::normalize_relative(
            SYSTEM_LIBRARY.as_bytes(),
            fparkan_path::PathPolicy::StrictLegacy,
        )
        .map_err(|error| error.to_string())?;
        let bytes = self.vfs.read(&path).map_err(|error| {
            format!("World3D.dll RVA 0x1356e: niOpenResFile({SYSTEM_LIBRARY}): {error}")
        })?;
        let document = decode(Arc::clone(&bytes), ReadProfile::Compatible).map_err(|error| {
            format!("World3D.dll RVA 0x1356e: niOpenResFile({SYSTEM_LIBRARY}): {error}")
        })?;
        let view = renderer
            .ngi_map_view(bytes)
            .map_err(|error| error.to_string())?;
        let library = self.library.insert(SystemLibrary { document, view });
        // 0x13580: lib->vtbl[+0x0c](lib, name), 0x11e60. Its binary search
        // is NresDocument's only with a valid lookup table.
        assert!(
            library.document.lookup_order_valid(),
            "Ngi32.dll RVA 0x11e60: find by name in {SYSTEM_LIBRARY} with an invalid \
             lookup table is not modelled"
        );
        let Some(index) = library.document.find_bytes(PALETTE) else {
            // 0x13589: the error box FUN_100028e0, then return.
            panic!("World3D.dll RVA 0x13589: palette not found");
        };
        // 0x135bd: lib->vtbl[+0x18](lib, index, 1), 0x11f80, touches the
        // pages and gives the view plus the entry's data offset.
        let offset = library
            .document
            .payload_offset(index, 1)
            .expect("the index 0x11e60 found");
        let src = view.wrapping_add(offset);
        // 0x135c2: renderer->vtbl[+0x3c](renderer, src, 0x400000).
        let palette = renderer
            .ngi_create_palette_3c(src, PALETTE_FLAGS)
            .map_err(|error| error.to_string())?;
        // 0x135cd
        self.palette = palette;
        eprintln!(
            "ngi32_coverage world3d_system_palette=0x{palette:08x} palette_list_3a490=0x{:08x} \
             src=0x{src:08x} view=0x{view:08x} entry={}",
            renderer.ngi_palette_list().unwrap_or(0),
            index.0
        );
        Ok(palette)
    }
}
