//! World3D.dll system resources of stdInitGame: the system palette.
//!
//! GOG World3D.dll, the stdInitGame 0x13e90 helper 0x134d0 (called at
//! 0x140da with the renderer and iron3d's arguments "sys.lib", "pal.pal",
//! "ARIALTEX.TFT", ..., "Textures.lib"). The libraries are Ngi32 heap
//! objects (vtable 0x100318bc) that niOpenResFile 0x11a70 makes; their slots
//! +0x0c (find by name 0x11e60) and +0x18 (data pointer 0x11f80) run on the
//! library's read-only view of the file.

use std::sync::Arc;
use std::time::Instant;

use fparkan_render_vulkan::{NgiFiles, VulkanSmokeRenderer};
use fparkan_vfs::{Vfs, VfsError, VfsKind};

/// iron3d .data 0x10103918: "sys.lib" (World3D 0x134d0's third argument)
/// and, at 0x10103920, "pal.pal" (its fourth), as in the GOG iron3d.dll.
const IRON3D_STRINGS: u32 = 0x1010_3918;
const IRON3D_STRING_BYTES: &[u8] = b"sys.lib\0pal.pal\0";
/// iron3d .data 0x10103918, "sys.lib".
const SYSTEM_LIBRARY: u32 = IRON3D_STRINGS;
/// iron3d .data 0x10103920, "pal.pal".
const PALETTE: u32 = IRON3D_STRINGS + 8;
/// The flags of the palette call @0x135b2: `src` is the data itself.
const PALETTE_FLAGS: u32 = 0x40_0000;
/// FILE_ATTRIBUTE_ARCHIVE: on this machine sys.lib and every *.lib of the
/// GOG install have attributes 32 (Archive), and sys.lib is 88272
/// (0x158d0) bytes (PowerShell `Get-Item`).
const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x20;
/// FILE_ATTRIBUTE_DIRECTORY: the directories of the GOG install (DATA,
/// MISSIONS, ...) have attributes 16 (PowerShell `Get-ChildItem`).
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// The game files Ngi32's CreateFileA and GetFileAttributesA see: the
/// game's file system, relative to the game directory (the original's
/// current directory).
struct GameFiles(Arc<dyn Vfs>);

impl GameFiles {
    fn path(name: &[u8]) -> fparkan_path::NormalizedPath {
        fparkan_path::normalize_relative(name, fparkan_path::PathPolicy::StrictLegacy)
            .unwrap_or_else(|error| {
                panic!(
                    "Ngi32.dll file name {:?}: {error}",
                    String::from_utf8_lossy(name)
                )
            })
    }
}

impl NgiFiles for GameFiles {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        match self.0.read(&Self::path(name)) {
            Ok(bytes) => Some(bytes),
            Err(VfsError::NotFound(_)) => None,
            Err(error) => panic!(
                "Ngi32.dll file {:?}: {error}",
                String::from_utf8_lossy(name)
            ),
        }
    }

    // GetFileAttributesA: the attributes of the GOG install's files and
    // directories on this machine (see the constants), from the file
    // system's kind of the path; the file is not read.
    fn attributes(&self, name: &[u8]) -> Option<u32> {
        match self.0.kind(&Self::path(name)) {
            Ok(VfsKind::File) => Some(FILE_ATTRIBUTE_ARCHIVE),
            Ok(VfsKind::Directory) => Some(FILE_ATTRIBUTE_DIRECTORY),
            Err(VfsError::NotFound(_)) => None,
            Err(error) => panic!(
                "Ngi32.dll file {:?}: {error}",
                String::from_utf8_lossy(name)
            ),
        }
    }
}

/// The World3D .data words of the system resources.
pub(super) struct World3dSystem {
    /// The game's file system, where niOpenResFile finds sys.lib.
    vfs: Arc<dyn Vfs>,
    /// .data 0x10795158, the system library (niOpenResFile @0x1356e).
    pub library: u32,
    /// .data 0x10795180, the system palette (renderer slot +0x3c @0x135c2).
    /// Not read yet: the system font (@0x13624) is its first user.
    pub palette: u32,
    /// Not a World3D word: iron3d's game object +0x98, the resource path
    /// object of niGetResPath (stored @0x5faea, released @0x5f6cf). The port
    /// has no iron3d game object, so the word is kept here.
    pub res_path: u32,
}

impl World3dSystem {
    pub(super) fn new(vfs: Arc<dyn Vfs>) -> Self {
        Self {
            vfs,
            library: 0,
            palette: 0,
            res_path: 0,
        }
    }

    /// Gives Ngi32 its outside world for the resource files: the game files
    /// and the timeGetTime clock, and iron3d's strings that World3D passes
    /// by pointer.
    ///
    /// The clock: the game has no timeGetTime source yet (fparkan-world
    /// `GameTime` takes one, but nothing calls it; the simulation runs on its
    /// own pausable clock). It is the milliseconds since this call, which
    /// keeps the differences timeGetTime gives; its absolute value (time
    /// since boot in the original) differs. Nothing on the sys.lib path
    /// reads it.
    pub(super) fn install_ngi(&self, renderer: &mut VulkanSmokeRenderer) -> Result<(), String> {
        renderer.ngi_set_files(Arc::new(GameFiles(Arc::clone(&self.vfs))));
        let start = Instant::now();
        renderer.ngi_set_clock(Arc::new(move || start.elapsed().as_millis() as u32));
        renderer
            .ngi_map_module(IRON3D_STRINGS, Arc::from(IRON3D_STRING_BYTES))
            .map_err(|error| error.to_string())
    }

    // World3D.dll RVA 0x134d0 (ledger `none`), caller stand-in, not a port.
    // It reproduces only these call sites, in this order: niOpenResFile
    // @0x1356e (stored @0x13577), library slot +0x0c (find by name) @0x13580,
    // library slot +0x18 (the palette data pointer) @0x135bd, renderer slot
    // +0x3c @0x135c2 (stored @0x135cd).
    // Not made: the name copies 0x134d0..0x13530, the renderer slot +0x0c
    // call @0x13556, GetShade @0x13559 and the font part from 0x135d5 on.
    // The entry-size call @0x135a8 on Textures.lib ([0x1013b5b4]) is
    // omitted: 0x11f50 only reads that library's directory row and its
    // result is discarded (EAX is overwritten @0x135ab), so it has no
    // observable effect. The store of the palette to the caller's out word
    // @0x135d3 goes to an iron3d local and is not kept.
    pub(super) fn system_palette_134d0(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
    ) -> Result<u32, String> {
        // 0x1356e, 0x13577
        self.library = renderer
            .ngi_open_res_file(SYSTEM_LIBRARY)
            .map_err(|error| error.to_string())?;
        // 0x13580: lib->vtbl[+0x0c](lib, name). A NULL library faults on
        // its vtable in the original.
        assert!(
            self.library != 0,
            "World3D.dll RVA 0x1357c: niOpenResFile(sys.lib) gave NULL; the call through its \
             vtable faults"
        );
        let index = renderer
            .ngi_library_find_0c(self.library, PALETTE)
            .map_err(|error| error.to_string())?;
        // 0x13587: JGE past the error box FUN_100028e0 @0x13589, which returns.
        if (index as i32) < 0 {
            panic!("World3D.dll RVA 0x13589: palette not found");
        }
        // 0x135bd: lib->vtbl[+0x18](lib, index, 1).
        let src = renderer
            .ngi_library_data_18(self.library, index, 1)
            .map_err(|error| error.to_string())?;
        // 0x135c2: renderer->vtbl[+0x3c](renderer, src, 0x400000).
        let palette = renderer
            .ngi_create_palette_3c(src, PALETTE_FLAGS)
            .map_err(|error| error.to_string())?;
        // 0x135cd
        self.palette = palette;
        eprintln!(
            "ngi32_coverage world3d_system_palette=0x{palette:08x} palette_list_3a490=0x{:08x} \
             src=0x{src:08x} library=0x{:08x} entry={index}",
            renderer.ngi_palette_list().unwrap_or(0),
            self.library
        );
        Ok(palette)
    }

    // World3D.dll stdCloseGame RVA 0x14390 (ledger `none`) and its callee
    // 0x13680 (ledger `none`, called @0x144bc), caller stand-in, not a port.
    // It makes only the calls of 0x13680 on the objects FParkan made, in
    // its order: the palette's Release (slot +4 = Ngi32 0x11430) @0x1369f,
    // the system library's Release (slot +4 = Ngi32 0x12060) @0x136d2 and
    // the store of 0 @0x136d5; then stdCloseGame's store of 0 to the
    // palette word @0x144f0 (0x13680 leaves it set).
    // Not made, as FParkan does not make their objects: the system font's
    // Release @0x13690 ([0x1079517c]), GetShade's object @0x136ae
    // ([0x10795178]), [0x1079516c] @0x136bd, the libraries of the table
    // 0x1013da58 @0x136f3, [0x1079515c] @0x13719, and the rest of
    // stdCloseGame (0x14390..0x144b6, from 0x144c1 on). Not made either:
    // niGet3DRender @0x13722 with the renderer's two Releases @0x13731 /
    // @0x13738 and the store of 0 to [0x10795170] @0x1373b; the renderer's
    // release is made by the services 0x15a0 / stdNewScreenSize stand-in of
    // the renderer's shutdown, as in the capture of the shutdown.
    // In the original iron3d's game teardown 0x5f510 calls stdCloseGame
    // @0x5f6a0 (when the byte [this+0xec] is set; FUN_1005cbb0 sets it @0x5cfe9
    // once stdInitGame @0x5cfcb succeeds) before the path object's
    // Release @0x5f6cf and before deleteSubsystems 0x5c1c0.
    pub(super) fn close_game_14390(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
    ) -> Result<(), String> {
        // 0x13693..0x1369f: [0x10795180]->vtbl[+4]() when it is not NULL.
        if self.palette != 0 {
            renderer
                .ngi_palette_release_04(self.palette)
                .map_err(|error| error.to_string())?;
        }
        // 0x136c6..0x136d5: [0x10795158]->vtbl[+4]() when it is not NULL,
        // then the word is cleared.
        if self.library != 0 {
            renderer
                .ngi_library_release_04(self.library)
                .map_err(|error| error.to_string())?;
            self.library = 0;
        }
        // 0x144f0
        self.palette = 0;
        Ok(())
    }
}

// iron3d.dll RVA 0x5f7e0 (ledger `none`), caller stand-in, not a port. It
// makes only its last two calls: niGetResPath @0x5fadb (the object is
// stored to [this+0x98], an iron3d object the port does not have) and the
// path object's slot +0x0c, SetPaths @0x5faf3, with count 0. The registry
// read before them (HKLM ...\App Paths\Iron_3d.exe, values Path and
// SrcPath, each kept when GetFileAttributesA says it is a directory) is not
// modelled: on this machine the original finds one directory there (from
// another install), so its SetPaths gets count 1 and the directory array
// and its string (operator new(8) and new(n + 2) in 0x11800) are missing
// from FParkan's heap. The Iron_3D.ini reads of 0x5f7e0 are not made
// either. The original runs 0x5f7e0 at game start, before stdInitGame and
// before the renderer exists; FParkan's Ngi32 heap exists only after the
// renderer is created, so this runs right before World3D 0x134d0.
pub(super) fn iron3d_res_path_5f7e0(renderer: &mut VulkanSmokeRenderer) -> Result<u32, String> {
    // 0x5fadb
    let object = renderer
        .ngi_get_res_path()
        .map_err(|error| error.to_string())?;
    // 0x5faf3: object->vtbl[+0x0c](object, count, array); with count 0
    // SetPaths does not read the array.
    renderer
        .ngi_set_paths(object, 0, 0)
        .map_err(|error| error.to_string())?;
    Ok(object)
}

// iron3d.dll RVA 0x5f510 (ledger `none`), the game teardown that 0x5cb70
// calls after the game loop, caller stand-in, not a port. It makes only
// the path object's Release, slot +4 = Ngi32 0x11770, @0x5f6cf on
// [this+0x98] (vtable read @0x5f6cd; no NULL test, the word is not
// cleared). It runs after stdCloseGame (@0x5f6a0 in the original, the
// World3D stand-in [`World3dSystem::close_game_14390`]) and before the
// renderer's shutdown (deleteSubsystems 0x5c1c0 and the DLL unloads come
// later in the original).
pub(super) fn iron3d_release_res_path_5f510(
    renderer: &mut VulkanSmokeRenderer,
    res_path: u32,
) -> Result<(), String> {
    // 0x5f6c7..0x5f6cf: [this+0x98]->vtbl[+4]()
    renderer
        .ngi_path_release_04(res_path)
        .map_err(|error| error.to_string())?;
    Ok(())
}
