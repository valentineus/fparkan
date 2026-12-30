//! World3D.dll system resources of stdInitGame: the libraries the material
//! manager opens, the system palette and the system font.
//!
//! GOG World3D.dll, the stdInitGame 0x13e90 helper 0x134d0 (called at
//! 0x140da with the renderer and iron3d's arguments "sys.lib", "pal.pal",
//! "ARIALTEX.TFT", ..., "Textures.lib", "Material.lib", "LightMap.lib").
//! The libraries are Ngi32 heap objects (vtable 0x100318bc) that
//! niOpenResFile 0x11a70 makes; their slots +0x0c (find by name 0x11e60),
//! +0x10 (entry size 0x11f50) and +0x18 (data pointer 0x11f80) run on the
//! library's read-only view of the file.

use fparkan_world::game_time::GameTime;
use fparkan_world::registry::deletion::drain::SweepDelta;
use std::sync::Arc;

use fparkan_assets::game_settings::GameSettings;
use fparkan_render_vulkan::{NgiFiles, VulkanSmokeRenderer};
use fparkan_vfs::{DirectoryVfs, Vfs, VfsError, VfsKind};

#[cfg(test)]
#[path = "world3d_resource_path_tests.rs"]
mod resource_path_tests;
#[path = "world3d_lightmaps.rs"]
mod world3d_lightmaps;
#[path = "world3d_settings.rs"]
mod world3d_settings;
#[path = "world3d_textures.rs"]
mod world3d_textures;
#[cfg(test)]
#[path = "world3d_textures_tests.rs"]
pub(super) mod world3d_textures_tests;
pub(super) use world3d_textures::{
    EffectSlotBinding, StageTextures, WearManager, WearRequest, WearRow, WearSource,
};
use world3d_textures::{
    MaterialEntry, WearCounters, FLAGS, IDX, MATERIAL_ENTRIES, OBJ, REFS, STAMP, TEXTURE_ENTRIES,
};

/// iron3d .data 0x10103918..0x10103968, the names iron3d 0x5cbb0 pushes
/// for stdInitGame @0x5cf5c..0x5cf87, as in the GOG iron3d.dll.
const IRON3D_STRINGS: u32 = 0x1010_3918;
const IRON3D_STRING_BYTES: &[u8] = b"sys.lib\0pal.pal\0ARIALTEX.TFT\0\0\0\0Textures.lib\0\0\0\0\
Material.lib\0\0\0\0LightMap.lib\0\0\0\0";
/// iron3d .data 0x10103918, "sys.lib".
const SYSTEM_LIBRARY: u32 = IRON3D_STRINGS;
/// iron3d .data 0x10103920, "pal.pal".
const PALETTE: u32 = IRON3D_STRINGS + 8;
/// iron3d .data 0x10103928, "ARIALTEX.TFT" (World3D 0x134d0's fifth
/// argument, read @0x135c9).
const FONT: u32 = IRON3D_STRINGS + 0x10;
/// iron3d .data 0x10103938, 0x10103948, 0x10103958: "Textures.lib",
/// "Material.lib", "LightMap.lib". 0x134d0 copies them to World3D .data
/// 0x10029b80 (@0x134ea), 0x100a5838 (@0x13521) and 0x1013df78 (@0x13503),
/// and 0x3f80 opens those copies. FParkan passes iron3d's strings: World3D's
/// preferred VAs lie inside iron3d's image, and niOpenResFileEx 0x11a80
/// _strdup's the name, so the pointer is not observable.
const TEXTURES: u32 = IRON3D_STRINGS + 0x20;
const MATERIALS: u32 = IRON3D_STRINGS + 0x30;
const LIGHTMAPS: u32 = IRON3D_STRINGS + 0x40;
/// World3D .data 0x1013b358, "palettes.lib": 0x134d0 copies it there from
/// .rdata 0x10026a68 (@0x134d5), and LoadMatManager 0x2aa0 passes it to
/// 0x2b40 (@0x2af1).
const PALETTES_LIBRARY: u32 = 0x1013_b358;
const PALETTES_LIBRARY_BYTES: &[u8] = b"palettes.lib\0";
/// Terrain .data 0x1006bfb0 "system.rlb" and 0x1006bfbc "shade.wea", the
/// names the CShade constructor 0x278e0 passes to LoadMatManager @0x27de0 /
/// @0x27de5, as in the GOG Terrain.dll, at Terrain's preferred VAs (inside
/// iron3d's image range; module load bases are not modelled). The values
/// are not observable: Ngi32 _strdup's the library name and only compares
/// the wear name.
const TERRAIN_STRINGS: u32 = 0x1006_bfb0;
const TERRAIN_STRING_BYTES: &[u8] = b"system.rlb\0\0shade.wea\0";
const SYSTEM_RLB: u32 = TERRAIN_STRINGS;
const SHADE_WEA: u32 = TERRAIN_STRINGS + 0xc;
/// The stack local ESP+0x14 of World3D 0x2b40 where it builds each
/// palette name. World3D's stack is not modelled: the name is mapped as
/// module memory here for the one find; find 0x11e60 does not keep the
/// pointer, so its value (not the original's) is not observable.
const PALETTE_NAME_LOCAL: u32 = 0x0019_f000;
/// The suffixes of 0x2b40's palette names (.bss 0x1079528c "", then
/// .rdata 0x100235f0 "0" .. 0x100235cc "9"), after the letter 'A'..'Z'
/// and before ".PAL" (.rdata 0x100235c4).
const PALETTE_SUFFIXES: [&[u8]; 11] = [
    b"", b"0", b"1", b"2", b"3", b"4", b"5", b"6", b"7", b"8", b"9",
];
/// The flags of the palette call @0x135b2: `src` is the data itself.
const PALETTE_FLAGS: u32 = 0x40_0000;
/// The flag 0x134d0 ORs into the font's flags @0x1360d.
const FONT_FLAGS: u32 = 0x40_0000;
/// The six colours World3D 0x134d0 stores @0x1363b..0x13654.
const FONT_COLOURS: [u32; 6] = [0x000f_ff0f; 6];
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
        // Win32 accepts repeated interior backslashes, e.g. the name
        // services.dll 0x964e obtains from game_resources.cfg. Keep the
        // strict checks for rooted, trailing, and unsafe path forms.
        let mut collapsed = name.to_vec();
        collapsed.dedup_by(|a, b| *a == b'\\' && *b == b'\\');
        fparkan_path::normalize_relative(&collapsed, fparkan_path::PathPolicy::StrictLegacy)
            .unwrap_or_else(|error| {
                panic!(
                    "Ngi32.dll file name {:?}: {error}",
                    String::from_utf8_lossy(name)
                )
            })
    }
}

impl GameFiles {
    fn read_from(vfs: &dyn Vfs, name: &[u8]) -> Option<Arc<[u8]>> {
        match vfs.read(&Self::path(name)) {
            Ok(bytes) => Some(bytes),
            Err(VfsError::NotFound(_)) => None,
            Err(error) => panic!(
                "Ngi32.dll file {:?}: {error}",
                String::from_utf8_lossy(name)
            ),
        }
    }

    fn attributes_from(vfs: &dyn Vfs, name: &[u8]) -> Option<u32> {
        match vfs.kind(&Self::path(name)) {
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

impl NgiFiles for GameFiles {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        Self::read_from(self.0.as_ref(), name)
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        Self::attributes_from(self.0.as_ref(), name)
    }

    fn read_from_root(&self, root: &std::path::Path, name: &[u8]) -> Option<Arc<[u8]>> {
        // The read-only CreateFileA form does not open directories. Host VFS
        // errors also mean this open failed; Resolve has already selected it.
        DirectoryVfs::new(root).read(&Self::path(name)).ok()
    }

    fn attributes_from_root(&self, root: &std::path::Path, name: &[u8]) -> Option<u32> {
        // A directory has valid attributes. A failed host lookup permits
        // Resolve to try the next registered directory.
        match DirectoryVfs::new(root).kind(&Self::path(name)).ok()? {
            VfsKind::File => Some(FILE_ATTRIBUTE_ARCHIVE),
            VfsKind::Directory => Some(FILE_ATTRIBUTE_DIRECTORY),
        }
    }
}

/// The Ngi32 calls the World3D stand-ins of the material, texture and
/// lightmap caches and of stdCloseGame make: on the game's renderer, and in
/// the tests of the cache logic on a library the test builds. Each is the
/// renderer's method of the same name.
pub(super) trait NgiCalls {
    fn ngi_open_res_file(&mut self, name: u32) -> Result<u32, String>;
    fn ngi_open_res_file_ex_11a80(&mut self, name: u32, flags: u32) -> Result<u32, String>;
    fn ngi_services_renderer(&mut self) -> Result<u32, String>;
    fn ngi_map_module(&mut self, address: u32, bytes: Arc<[u8]>) -> Result<(), String>;
    fn ngi_unmap_module(&mut self, address: u32) -> Result<(), String>;
    fn ngi_library_find_0c(&mut self, library: u32, name: u32, site: &str) -> Result<u32, String>;
    fn ngi_library_size_10(&mut self, library: u32, index: u32, site: &str) -> Result<u32, String>;
    fn ngi_library_data_18(
        &mut self,
        library: u32,
        index: u32,
        touch: u32,
        site: &str,
    ) -> Result<u32, String>;
    fn ngi_library_directory_14(&mut self, library: u32, site: &str) -> Result<u32, String>;
    fn ngi_library_release_04(&mut self, library: u32, site: &str) -> Result<u32, String>;
    fn ngi_create_texture_38(&mut self, src: u32, flags: u32, palette: u32) -> Result<u32, String>;
    fn ngi_queue_clock_6c44(&mut self, game_ms: u32) -> Result<(), String>;
    fn ngi_texture_release_04(&mut self, texture: u32, site: &str) -> Result<u32, String>;
    fn ngi_font_release_04(&mut self, font: u32) -> Result<u32, String>;
    fn ngi_palette_release_04(&mut self, palette: u32) -> Result<u32, String>;
    fn ngi_terrain_close(
        &mut self,
        shade: u32,
        release_material: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<u32, String>;
    fn world3d_close_start_14396(&mut self) -> Result<(), String>;
    fn ngi_close_queue_136b1(&mut self) -> Result<(), String>;
    fn ngi_world3d_stop_net_144a5(&mut self) -> Result<(), String>;
    fn ngi_world3d_reset_mode_144b6(&mut self) -> Result<(), String>;
    fn ngi_world3d_close_renderer(&mut self) -> Result<u32, String>;
    fn ngi_world3d_close_components(&mut self, material_refs: &mut u32) -> Result<u32, String>;
    fn ngi_word(&self, address: u32) -> Option<u32>;
    fn ngi_texture_list(&self) -> Option<u32>;
}

impl NgiCalls for VulkanSmokeRenderer {
    fn world3d_close_start_14396(&mut self) -> Result<(), String> {
        self.ngi_world3d_close_start_14396()
    }

    fn ngi_open_res_file(&mut self, name: u32) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_open_res_file(self, name).map_err(|error| error.to_string())
    }

    fn ngi_open_res_file_ex_11a80(&mut self, name: u32, flags: u32) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_open_res_file_ex_11a80(self, name, flags)
            .map_err(|error| error.to_string())
    }

    fn ngi_services_renderer(&mut self) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_services_renderer(self).map_err(|error| error.to_string())
    }

    fn ngi_map_module(&mut self, address: u32, bytes: Arc<[u8]>) -> Result<(), String> {
        VulkanSmokeRenderer::ngi_map_module(self, address, bytes).map_err(|error| error.to_string())
    }

    fn ngi_unmap_module(&mut self, address: u32) -> Result<(), String> {
        VulkanSmokeRenderer::ngi_unmap_module(self, address).map_err(|error| error.to_string())
    }

    fn ngi_library_find_0c(&mut self, library: u32, name: u32, site: &str) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_library_find_0c(self, library, name, site)
            .map_err(|error| error.to_string())
    }

    fn ngi_library_size_10(&mut self, library: u32, index: u32, site: &str) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_library_size_10(self, library, index, site)
            .map_err(|error| error.to_string())
    }

    fn ngi_library_data_18(
        &mut self,
        library: u32,
        index: u32,
        touch: u32,
        site: &str,
    ) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_library_data_18(self, library, index, touch, site)
            .map_err(|error| error.to_string())
    }

    fn ngi_library_directory_14(&mut self, library: u32, site: &str) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_library_directory_14(self, library, site)
            .map_err(|error| error.to_string())
    }

    fn ngi_library_release_04(&mut self, library: u32, site: &str) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_library_release_04(self, library, site)
            .map_err(|error| error.to_string())
    }

    fn ngi_create_texture_38(&mut self, src: u32, flags: u32, palette: u32) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_create_texture_38(self, src, flags, palette)
            .map_err(|error| error.to_string())
    }

    fn ngi_queue_clock_6c44(&mut self, game_ms: u32) -> Result<(), String> {
        VulkanSmokeRenderer::ngi_queue_clock_6c44(self, game_ms)
    }

    fn ngi_texture_release_04(&mut self, texture: u32, site: &str) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_texture_release_04(self, texture, site)
            .map_err(|error| error.to_string())
    }

    fn ngi_font_release_04(&mut self, font: u32) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_font_release_04(self, font).map_err(|error| error.to_string())
    }

    fn ngi_palette_release_04(&mut self, palette: u32) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_palette_release_04(self, palette)
            .map_err(|error| error.to_string())
    }

    fn ngi_terrain_close(
        &mut self,
        shade: u32,
        release_material: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_terrain_close(self, shade, release_material)
    }

    fn ngi_world3d_close_renderer(&mut self) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_world3d_close_renderer(self)
    }

    fn ngi_world3d_stop_net_144a5(&mut self) -> Result<(), String> {
        VulkanSmokeRenderer::ngi_world3d_stop_net_144a5(self)
    }

    fn ngi_world3d_reset_mode_144b6(&mut self) -> Result<(), String> {
        VulkanSmokeRenderer::ngi_world3d_reset_mode_144b6(self)
    }

    // World3D.dll RVA 0x13680 @0x136b1..0x136c0.
    fn ngi_close_queue_136b1(&mut self) -> Result<(), String> {
        VulkanSmokeRenderer::ngi_close_queue_136b1(self)
    }

    fn ngi_world3d_close_components(&mut self, material_refs: &mut u32) -> Result<u32, String> {
        VulkanSmokeRenderer::ngi_world3d_close_components(self, material_refs)
    }

    fn ngi_word(&self, address: u32) -> Option<u32> {
        VulkanSmokeRenderer::ngi_word(self, address)
    }

    fn ngi_texture_list(&self) -> Option<u32> {
        VulkanSmokeRenderer::ngi_texture_list(self)
    }
}

/// The World3D .data words of the system resources.
pub(super) struct World3dSystem {
    /// The game's file system, where niOpenResFile finds sys.lib and where
    /// 0x2b40's fopen looks for palettes.lib.
    pub(super) vfs: Arc<dyn Vfs>,
    /// .data 0x10795158, the system library (niOpenResFile @0x1356e).
    pub library: u32,
    /// .data 0x10795180, the system palette (renderer slot +0x3c @0x135c2).
    pub palette: u32,
    /// .data 0x1079517c, the system font (renderer slot +0x58 @0x13624).
    pub font: u32,
    /// .data 0x1013b5b4, Textures.lib (niOpenResFile @0x3fe3).
    pub textures: u32,
    /// .data 0x1002a474, Material.lib (niOpenResFile @0x3ff2).
    pub materials: u32,
    /// .data 0x10133468, LightMap.lib (niOpenResFile @0x400a).
    pub lightmaps: u32,
    /// .data 0x1079515c, palettes.lib (niOpenResFile @0x2b79).
    pub palettes_library: u32,
    /// .data 0x107951bc, the count of the palette table 0x1013da58 that
    /// 0x2b40 fills. Every entry the stand-in makes is 0 (no palette of
    /// palettes.lib is found), so the table itself is not kept.
    palette_count: u32,
    /// .data 0x107951cc, the count of live material managers.
    material_refs: u32,
    /// .data 0x10795178, the CShade pointer returned by GetShade @0x13559.
    shade: u32,
    /// Not a World3D word: iron3d's game object +0x98, the resource path
    /// object of niGetResPath (stored @0x5faea, released @0x5f6cf). The port
    /// has no iron3d game object, so the word is kept here.
    pub res_path: u32,
    /// .data 0x10029c98..0x1002a468, the lightmap cache of 0x4cb0: per
    /// entry the LightMap.lib index (-1 free), the NGI texture, the
    /// reference count, a word only ever written 0 and the EDX flags.
    lightmap_cache: [[u32; 5]; 100],
    /// .data 0x107951c4, the used entries of the lightmap cache.
    lightmap_count: u32,
    /// .data 0x1014e910..0x101525c4, the Textures cache of 0x4b10: per
    /// entry the Textures.lib index (-1 free), the NGI texture, the
    /// reference count, the release time stamp (0 = live) and the EDX of
    /// the creating call.
    texture_cache: Vec<[u32; 5]>,
    /// .data 0x107951c0, the used entries of the Textures cache.
    texture_count: u32,
    /// .data 0x100669f0..0x100a5830, the Material cache of 0x4310.
    material_cache: Vec<MaterialEntry>,
    /// .data 0x107951c8, the used entries of the Material cache.
    material_count: u32,
    /// .data 0x10795110, the texture quality bits ORed into every texture
    /// flags word (0 as .bss and @0x14c0e; option object slot +0x20,
    /// 0xb130).
    quality_10795110: u32,
    /// .bss 0x10795114..0x10795120, the four sound words read at 0x13f39..0x13f4a.
    sound_10795114: [u32; 4],
    /// .data 0x100a5830, skipped levels selected by slot +0x20, RVA 0xb130.
    quality_100a5830: u32,
    /// .data 0x100234e0, set from niGet3DSoundCaps at 0x14c21..0x14c30.
    option_100234e0: u32,
    /// .data 0x100234e4, the request mode combined at 0x13f5c, set at 0x14c30.
    option_100234e4: u32,
    /// .data 0x100234e8, the option word 0x4310 tests for the flag
    /// 0x80000: 1 in the DLL image, 1 @0xb1da, option 0x6d @0xaa04.
    option_100234e8: u32,
    /// .data 0x101334ac, the full value of option 0x6d, RVA 0xaa04.
    option_101334ac: u32,
    /// Terrain.dll RVA 0x38700, the settings used by the mission.
    pub(super) terrain_settings: fparkan_terrain::settings::Settings,
    /// Terrain's settings and CRT cells at DLL attach, before iron3d's options.
    pub(super) terrain_bootstrap: (
        fparkan_terrain::settings::Settings,
        fparkan_terrain::shade_config::ErrorCells,
    ),
    /// iron3d.dll game object +0xea, initialized at 0x5ca0e.
    pub(super) iron3d_debug_keys_ea: u8,
    /// The iron3d.dll [CS] profile read at 0x5bd27..0x5c056.
    pub(super) game_settings: GameSettings,
    /// .data 0x107951ac, the renderer's slot +0x7c answer for technique 6
    /// (stdInitGame @0x140ad).
    technique6_107951ac: u32,
    /// Not World3D words: the loaded wear sets of each object material
    /// manager, in creation order, with their cache indices (the
    /// MatManager's this+0xc[w] and this+0x240[w]), for the releases.
    wear_sets: Vec<Vec<WearRequest>>,
    wear_managers: Vec<WearManager>,
    /// Not World3D words: the wear set of CShade's material manager
    /// (system.rlb shade.wea).
    shade_sets: Vec<WearRequest>,
    /// Not World3D words: the counts of the current load pass.
    wear_counters: WearCounters,
}

impl World3dSystem {
    /// Terrain.dll RVA 0x383d0 at DLL attach. The original opens shade.cfg
    /// relative to the process directory. The game root is a separate path.
    pub(super) fn initialize_terrain_settings(&mut self) {
        use fparkan_terrain::shade_config::{initialize_383d0, Diagnostic};
        use std::fs::OpenOptions;

        let mut errors = self.terrain_bootstrap.1;
        initialize_383d0(
            &mut self.terrain_settings,
            &mut errors,
            |name, mode| {
                assert_eq!((name, mode), (b"shade.cfg".as_slice(), b"rt".as_slice()));
                let mut options = OpenOptions::new();
                options.read(true);
                #[cfg(windows)]
                {
                    use std::os::windows::fs::OpenOptionsExt;
                    // CRT _SH_DENYNO permits sharing for reading and writing.
                    options.share_mode(3);
                }
                let result = options.open("shade.cfg").map_err(|error| {
                    error
                        .raw_os_error()
                        .expect("Terrain.dll shade.cfg: OS error") as u32
                });
                if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
                    == Some(std::ffi::OsStr::new("1"))
                {
                    eprintln!(
                        "terrain_bootstrap shade_cfg_open={:?}",
                        result.as_ref().map(|_| ())
                    );
                }
                result
            },
            |file| {
                drop(file);
                None
            },
            |event| {
                match event {
                Diagnostic::UnknownParameter => eprintln!(
                    "TERRAIN.DLL CSettings::CSettings() Unrecognized parameter in configuration file"
                ),
                Diagnostic::InvalidValue(_) => eprintln!(
                    "TERRAIN.DLL CShade::CShade() Unable to read parameter from configuration file"
                ),
            }
            },
        );
        self.terrain_bootstrap = (self.terrain_settings, errors);
    }

    pub(super) fn new(vfs: Arc<dyn Vfs>) -> Self {
        let mut terrain_settings = fparkan_terrain::settings::Settings {
            vtable: 0x100656f0,
            values: [0; 36],
            enabled: [0; 36],
        };
        fparkan_terrain::settings::defaults(&mut terrain_settings);
        Self {
            vfs,
            library: 0,
            palette: 0,
            font: 0,
            textures: 0,
            materials: 0,
            lightmaps: 0,
            palettes_library: 0,
            palette_count: 0,
            material_refs: 0,
            shade: 0,
            res_path: 0,
            lightmap_cache: [[0; 5]; 100],
            lightmap_count: 0,
            texture_cache: vec![[0; 5]; TEXTURE_ENTRIES as usize],
            texture_count: 0,
            material_cache: vec![
                MaterialEntry {
                    idx: 0,
                    refs: 0,
                    phases: Vec::new(),
                };
                MATERIAL_ENTRIES as usize
            ],
            material_count: 0,
            quality_10795110: 0,
            sound_10795114: [0; 4],
            quality_100a5830: 0,
            option_100234e0: 1,
            option_100234e4: 0x10000,
            option_100234e8: 1,
            option_101334ac: 1,
            terrain_settings,
            terrain_bootstrap: (terrain_settings, Default::default()),
            iron3d_debug_keys_ea: 0,
            game_settings: GameSettings::default(),
            technique6_107951ac: 0,
            wear_sets: Vec::new(),
            wear_managers: Vec::new(),
            shade_sets: Vec::new(),
            wear_counters: WearCounters::default(),
        }
    }

    /// Applies the sound settings after iron3d.dll's sound open and queries
    /// the caps used by World3D.dll 0x14a60. Then installs the game files,
    /// timeGetTime clock, and strings that World3D passes by pointer.
    ///
    /// The clock is winmm timeGetTime, as in the original.
    pub(super) fn install_ngi(&mut self, renderer: &mut VulkanSmokeRenderer) -> Result<(), String> {
        let flags = renderer
            .apply_sound_profile(
                |key| self.game_settings.cs_volume_present(key),
                |key| self.game_settings.cs_atol(key),
            )
            .map_err(|error| error.to_string())?;
        self.option_sound_14c21(flags);
        eprintln!(
            "ngi32_coverage world3d_sound_caps flags={flags:08x} option={}",
            self.option_100234e0,
        );
        renderer.ngi_set_files(Arc::new(GameFiles(Arc::clone(&self.vfs))));
        renderer.ngi_set_clock(Arc::new(fparkan_platform_winit::time_get_time));
        renderer
            .set_iron3d_debug_keys_ea(self.iron3d_debug_keys_ea)
            .map_err(|error| error.to_string())?;
        for (address, bytes) in [
            (IRON3D_STRINGS, IRON3D_STRING_BYTES),
            (PALETTES_LIBRARY, PALETTES_LIBRARY_BYTES),
            (TERRAIN_STRINGS, TERRAIN_STRING_BYTES),
        ] {
            renderer
                .ngi_map_module(address, Arc::from(bytes))
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    /// World3D.dll RVA 0x14a60 @0x14c21..0x14c30, update the sound options.
    fn option_sound_14c21(&mut self, flags: u32) {
        self.option_100234e0 = u32::from(flags & 0x10000 == 0);
        self.option_100234e4 = 0x10000;
    }

    // World3D.dll stdCalculateGame 0x139a0, caller stand-in for the pause test
    // (0x13a3e), queue clock update (@0x13a69) and sweep 0x13b11..0x13bc8.
    // The input poll, queue traversal, manual event and deferred-object lists
    // and their flags/counts are not made here.
    pub(super) fn calculate_game_139a0(
        &mut self,
        renderer: &mut impl NgiCalls,
        time: &mut GameTime,
        time_get_time: impl FnOnce() -> u32,
    ) -> Result<(), String> {
        if time.pause_start != 0 {
            return Ok(());
        }
        time.queue_clock_6bf0(time_get_time());
        // The queue publishes +0x32a38 before object messages and the sweep.
        renderer.ngi_queue_clock_6c44(time.game_ms)?;
        let elapsed = SweepDelta::since_last_sweep(
            time.last_sweep_ms as i32,
            time.clock_ms as u32,
            (time.clock_ms >> 32) as u32,
        );
        if !elapsed.due_13b30() {
            return Ok(());
        }
        let mut count = self.texture_count;
        time.last_sweep_ms = time.game_ms;
        let mut released = 0;
        let mut i = 0;
        while (i as i32) < (count as i32) {
            let entry = &mut self.texture_cache[i as usize];
            if entry[STAMP] != 0 {
                let (e, overflow) = (time.clock_ms as i64).overflowing_sub(i64::from(entry[STAMP]));
                if e >= 0 && ((e >> 32 != 0 && !overflow) || e as u32 > 0xea60) {
                    let obj = entry[OBJ];
                    entry[REFS] = 0;
                    entry[IDX] = u32::MAX;
                    entry[STAMP] = 0;
                    if obj != 0 {
                        renderer.ngi_texture_release_04(obj, "World3D.dll RVA 0x13b9e")?;
                        count = self.texture_count;
                        released += 1;
                    }
                    entry[OBJ] = 0;
                    entry[FLAGS] = 0;
                    if i == count.wrapping_sub(1) {
                        count -= 1;
                        self.texture_count = count;
                    }
                }
            }
            i += 1;
        }
        eprintln!(
            "ngi32_coverage world3d_sweep game_ms={} released={released} entries={count}",
            time.game_ms
        );
        Ok(())
    }

    // fopen(name, "r") of World3D 0x2b40 @0x2b5f (CRT 0x17199, outside
    // Ngi32) and its fclose @0x2b70, and fopen(name, "rt") of 0x3b10
    // @0x3b8e: whether the game files have a file of that name, relative to
    // the game directory (the original's current directory). A directory
    // does not open for reading.
    fn fopen_read(&self, name: &[u8]) -> bool {
        match self.vfs.kind(&GameFiles::path(name)) {
            Ok(VfsKind::File) => true,
            Ok(VfsKind::Directory) | Err(VfsError::NotFound(_)) => false,
            Err(error) => panic!(
                "World3D.dll RVA 0x2b5f: fopen({:?}): {error}",
                String::from_utf8_lossy(name)
            ),
        }
    }

    // World3D.dll RVA 0x134d0 (ledger `none`), caller stand-in, not a port.
    // It reproduces only these call sites, in this order: GetShade @0x13559
    // and the store @0x13569; niOpenResFile
    // @0x1356e (stored @0x13577), library slot +0x0c (find by name) @0x13580,
    // Textures.lib slot +0x10 (entry size of the palette's index, result
    // discarded: EAX is overwritten @0x135ab) @0x135a8, library slot +0x18
    // (the palette data pointer) @0x135bd, renderer slot +0x3c @0x135c2
    // (stored @0x135cd); then the font: library slot +0x0c @0x135dd,
    // Textures.lib slot +0x10 @0x13606, the flags @0x1360d, library slot
    // +0x18 @0x1361f, renderer slot +0x58 @0x13624 (stored @0x1362b) and
    // font slot +0x08 @0x1366e with the six colours 0x000fff0f and six
    // zeros.
    // Original bug: @0x13606 asks Textures.lib, not sys.lib, for the size of
    // the font's entry, so the font's flags carry the size of Textures.lib's
    // entry of the same index (0x20020, SKY1.0, for ARIALTEX.TFT's index 1:
    // flags 0x00420020, as in the capture's renderer +0x58 call).
    // Not made: the name copies 0x134d0..0x13530 (iron3d's strings are
    // passed instead, see TEXTURES), the stores 0x13544 / 0x13549, the
    // renderer slot +0x0c call @0x13556, the stores of the GetShade object,
    // the palette and the font to the caller's out words @0x13567, @0x135d3
    // and @0x13639 (iron3d locals), and the error boxes FUN_100028e0 of
    // "System palette not found" @0x13589 and "Font not found" @0x135e6,
    // which are explicit errors here.
    pub(super) fn system_resources_134d0(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        world_renderer: u32,
        srand: impl FnOnce(u32),
    ) -> Result<u32, String> {
        // 0x13559, 0x13569
        self.shade = renderer.ngi_terrain_get_shade(
            self,
            srand,
            |system, renderer, _this| system.load_shade_material(renderer),
            |system, renderer| {
                // Failed startup precedes the mission's game clock.
                let sets = std::mem::take(&mut system.shade_sets);
                system.mat_manager_release_2d10(renderer, &sets, 0)
            },
        )?;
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
            .ngi_library_find_0c(self.library, PALETTE, "World3D.dll RVA 0x1357c")
            .map_err(|error| error.to_string())?;
        // 0x13587: JGE past the error box FUN_100028e0 @0x13589, which returns.
        if (index as i32) < 0 {
            panic!("World3D.dll RVA 0x13589: palette not found");
        }
        // 0x135a8: [0x1013b5b4]->vtbl[+0x10](textures, index); the result
        // is overwritten @0x135ab.
        renderer
            .ngi_library_size_10(self.textures, index, "World3D.dll RVA 0x135a6")
            .map_err(|error| error.to_string())?;
        // 0x135bd: lib->vtbl[+0x18](lib, index, 1).
        let src = renderer
            .ngi_library_data_18(self.library, index, 1, "World3D.dll RVA 0x135b9")
            .map_err(|error| error.to_string())?;
        // 0x135c2: renderer->vtbl[+0x3c](renderer, src, 0x400000).
        let palette = renderer
            .ngi_create_palette_3c(world_renderer, src, PALETTE_FLAGS)
            .map_err(|error| error.to_string())?;
        // 0x135cd
        self.palette = palette;
        eprintln!(
            "ngi32_coverage world3d_system_palette=0x{palette:08x} palette_list_3a490=0x{:08x} \
             src=0x{src:08x} library=0x{:08x} entry={index}",
            renderer.ngi_palette_list().unwrap_or(0),
            self.library
        );
        // 0x135dd: lib->vtbl[+0x0c](lib, font name).
        let font_index = renderer
            .ngi_library_find_0c(self.library, FONT, "World3D.dll RVA 0x135db")
            .map_err(|error| error.to_string())?;
        // 0x135e4: JGE past the error box FUN_100028e0 @0x135e6, which returns.
        if (font_index as i32) < 0 {
            panic!("World3D.dll RVA 0x135e6: font not found");
        }
        // 0x13606: [0x1013b5b4]->vtbl[+0x10](textures, font_index), the
        // original bug above.
        let size = renderer
            .ngi_library_size_10(self.textures, font_index, "World3D.dll RVA 0x13604")
            .map_err(|error| error.to_string())?;
        // 0x1360d
        let flags = size | FONT_FLAGS;
        // 0x1361f: lib->vtbl[+0x18](lib, font_index, 1).
        let data = renderer
            .ngi_library_data_18(self.library, font_index, 1, "World3D.dll RVA 0x1361c")
            .map_err(|error| error.to_string())?;
        // 0x13624: renderer->vtbl[+0x58](renderer, data, flags, palette);
        // the palette is the word stored to the caller @0x135d3 and read
        // back @0x13609.
        let font = renderer
            .ngi_create_font_58(world_renderer, data, flags, self.palette)
            .map_err(|error| error.to_string())?;
        // 0x1362b
        self.font = font;
        // 0x1363b..0x1366e: font->vtbl[+0x08](font, colours, zeros); the
        // result is discarded.
        renderer
            .ngi_font_slot_08(font, &FONT_COLOURS, &[0; 6])
            .map_err(|error| error.to_string())?;
        let texture = renderer.ngi_word(font.wrapping_add(4)).unwrap_or(0);
        eprintln!(
            "ngi32_coverage world3d_system_font=0x{font:08x} texture=0x{texture:08x} \
             surface=0x{:08x} flags=0x{flags:08x} texture_list_3a48c=0x{:08x} \
             font_index={font_index} data=0x{data:08x}",
            renderer.ngi_word(texture.wrapping_add(0x34)).unwrap_or(0),
            renderer.ngi_texture_list().unwrap_or(0)
        );
        Ok(font)
    }

    // Terrain.dll CShade constructor 0x278e0, LoadMatManager("system.rlb",
    // "shade.wea", this) @0x27df6 ([`Self::load_mat_manager_2aa0`]).
    // The rows 0x3f80 reads from the wear's text are passed beside the
    // names ([`Self::vfs_wear_request`]: FParkan reads the same entry
    // through fparkan-material); the set is kept for the manager's Release.
    fn load_shade_material(&mut self, renderer: &mut VulkanSmokeRenderer) -> Result<(), String> {
        let terrain = |at: u32| {
            TERRAIN_STRING_BYTES[(at - TERRAIN_STRINGS) as usize..]
                .split(|&b| b == 0)
                .next()
                .unwrap_or_default()
        };
        let mut request =
            self.vfs_wear_request(terrain(SYSTEM_RLB), terrain(SHADE_WEA), WearManager::Shade)?;
        self.load_mat_manager_2aa0(renderer, SYSTEM_RLB, SHADE_WEA, &mut request)?;
        self.shade_sets.push(request);
        Ok(())
    }

    // World3D.dll LoadMatManager RVA 0x2aa0 (export), caller stand-in, not a
    // port. It makes only these calls, in this order: 0x2b40 on the palettes
    // library name (@0x2af6) when [0x107951cc] is 0 (0x2ae8), the wear load
    // slot +0x18 = 0x3b10 @0x2b0b, and the count increment @0x2b28. Not
    // made: the MatManager object (operator new(0x470) @0x2aa6 in World3D's
    // CRT, vtable 0x100209e4), the owner's slot 0 call @0x2ae1, and the
    // branch of a failed wear (operator delete @0x2b14): the wear stand-in
    // stops with an explicit error there. `request` holds the wear's rows.
    // Its callers made here: CShade's shade.wea (Terrain 0x27df6, branch A
    // of 0x3b10) and, through [`Self::load_wears`], the landscape's land1.wea
    // (Terrain 0xed6c) and CSky's sky.wea (Terrain 0x416c4), both with res
    // NULL (branch B). The object material managers are made by
    // [`Self::load_wears`], which makes only the count increment and the
    // rows.
    pub(super) fn load_mat_manager_2aa0(
        &mut self,
        renderer: &mut impl NgiCalls,
        res_name: u32,
        wear_name: u32,
        request: &mut WearRequest,
    ) -> Result<(), String> {
        // 0x2ae8..0x2af6
        if self.material_refs == 0 {
            self.palettes_2b40(renderer, PALETTES_LIBRARY, PALETTES_LIBRARY_BYTES)?;
        }
        // 0x2b0b
        self.load_wear_3b10(renderer, res_name, wear_name, request, 0)?;
        // 0x2b22..0x2b28
        self.material_refs = self.material_refs.wrapping_add(1);
        Ok(())
    }

    // World3D.dll RVA 0x2b40 (ledger `none`), caller stand-in, not a port:
    // the palettes library. [0x107951bc] = 0 @0x2b4d; fopen @0x2b5f and
    // fclose @0x2b70 (CRT, the game files' answer, [`Self::fopen_read`]);
    // niOpenResFile @0x2b79 (stored @0x2b82); then for the letters 'A'..'Z'
    // and the suffixes "", "0".."9" the name "<letter><suffix>.PAL" and the
    // library's slot +0x0c @0x2c60 on it, with [0x107951bc] counted up
    // @0x2cb6. The GOG Palettes.lib is an empty NRes (16 bytes), so all 286
    // finds fail and each table entry is 0 (@0x2ca4). A found palette's
    // data call @0x2c82 and renderer slot +0x3c @0x2c8c are not made: they
    // are an explicit error. `name_bytes` are the bytes at `name`.
    fn palettes_2b40(
        &mut self,
        renderer: &mut impl NgiCalls,
        name: u32,
        name_bytes: &[u8],
    ) -> Result<(), String> {
        // 0x2b4d
        self.palette_count = 0;
        // 0x2b53 (name != NULL), 0x2b5f..0x2b70
        let file = name_bytes.split(|&b| b == 0).next().unwrap_or_default();
        if name == 0 || !self.fopen_read(file) {
            return Ok(());
        }
        // 0x2b79, 0x2b82
        self.palettes_library = renderer.ngi_open_res_file(name)?;
        // 0x2b88
        if self.palettes_library == 0 {
            return Ok(());
        }
        for letter in b'A'..=b'Z' {
            for suffix in PALETTE_SUFFIXES {
                // 0x2c01..0x2c55: the name in the stack local.
                let mut palette_name = vec![letter];
                palette_name.extend_from_slice(suffix);
                palette_name.extend_from_slice(b".PAL\0");
                renderer.ngi_map_module(PALETTE_NAME_LOCAL, Arc::from(palette_name.as_slice()))?;
                // 0x2c60: lib->vtbl[+0x0c](lib, name), vtable read @0x2c58.
                let index = renderer.ngi_library_find_0c(
                    self.palettes_library,
                    PALETTE_NAME_LOCAL,
                    "World3D.dll RVA 0x2c58",
                )?;
                renderer.ngi_unmap_module(PALETTE_NAME_LOCAL)?;
                // 0x2c67: JL to the store of 0 @0x2ca4.
                assert!(
                    (index as i32) < 0,
                    "World3D.dll RVA 0x2c82: palettes.lib has {}; its data call and the renderer \
                     slot +0x3c @0x2c8c are not made",
                    String::from_utf8_lossy(&palette_name[..palette_name.len() - 1])
                );
                // 0x2cab..0x2cb6
                self.palette_count = self.palette_count.wrapping_add(1);
            }
        }
        Ok(())
    }

    // World3D.dll RVA 0x3b10 (MatManager vtable 0x100209e4 slot +0x18,
    // `(this, res, wear)`, RET 0xc), caller stand-in, not a port. Returns
    // the new wear set's index. It makes only:
    // Branch A (res_name != NULL, 0x3b1f), the one the game takes for
    // shade.wea: niOpenResFile @0x3b22, slot +0x0c (find the wear) @0x3b31,
    // slot +0x18 (its data) @0x3b5d, the parse slot +0x1c = 0x3f80 @0x3b68
    // and the library's Release @0x3b71. A missing wear (its Release
    // @0x3b3c, then sprintf and the error box @0x3bb9 with -1) is an
    // explicit error after the Release.
    // Branch B (res_name == NULL), the text-file wears: Terrain's land1.wea
    // (0xed6c through LoadMatManager), land2.wea (slot +0x18 called
    // directly @0xed80 on the same manager) and sky.wea (0x416c4 through
    // LoadMatManager). The wear name is the request's file name, a heap
    // string only the CRT's fopen reads (no Ngi32 call takes it), so it is
    // not mapped and `wear_name` is not read; a request without a file name
    // is wear == NULL. In order: wear == NULL (0x3b84 -> 0x3be3, an empty
    // manager; not taken in the game) is an explicit error; fopen(wear,
    // "rt") @0x3b8e ([`Self::fopen_read`]): a missing file is the sprintf
    // "Wear <%s> doesn't exist." @0x3ba7 and the error box @0x3bb9 with -1,
    // an explicit error; the row count (fscanf "%d" @0x3bd9) <= 0 is
    // fclose @0x3bf2 and the error box "Illegal wear length." @0x3c04 with
    // -1, an explicit error; the library opens and cache clears
    // 0x3c19..0x3cdb for the first material manager ([0x107951cc] == 0) are
    // an explicit error (never taken: CShade's manager exists first); per
    // row (0x3d37..0x3dd9) the name read into the 0x40-byte stack buffer
    // [ESP+0x14] (0x40 bytes below the return address: SUB ESP,0x44 then
    // four pushes) up to '\n' or EOF, NUL written @0x3d9f, then 0x4310
    // @0x3da4 (return 0x3da9) with the result the first word of the row's
    // pair; a LIGHTMAPS section (0x3e08..0x3f49, 0x4cb0 @0x3f24 with EDX =
    // 0x200000) is an explicit error (no GOG text-file wear has one); the
    // set count + 1 @0x3f4f (the set index is the count of the sets the
    // glue keeps for the manager).
    // The rows come from fparkan-material's read of the wear (the file's
    // rows, row numbers equal to row indices on GOG), which has already
    // dropped the blanks around a name: 0x3b10 keeps every byte after the
    // leading white space up to '\n' (the text-mode stream has removed
    // '\r'), so a name with a trailing blank would differ from the
    // original's and the port cannot see it (no GOG .wea has one: none of
    // the 95 has trailing white space, a CR or a Ctrl-Z). A name with an
    // inner byte <= 0x20 is an explicit error, and so is a name of 0x40
    // bytes or more (original bug: no bound test, the name overruns the
    // buffer into the return address). Not made: the CRT stream and the
    // fscanf / fgetc / isspace / ungetc parse, malloc of the pair array
    // @0x3d04 and its second words ([0x10032a38] @0x3dca, the clock),
    // this+0x240[w] / this+0x358[w] (0x3ddf..0x3df2), fclose @0x3f5d, and
    // the wear count of the MatManager object. `request` holds the wear's
    // rows. Only AutoDemo's names are captured
    // ("DATA\MAPS\AutoMAP\land1.wea", ...land2.wea,
    // "missions\autodemo.00\sky.wea": the mission's map string + "1.wea" /
    // "2.wea", the mission directory + "\sky.wea"). The port's names are
    // spelled differently (the normalized land mesh path, the sky file's
    // path under the game root); only the existence test, which does not
    // tell case or separators apart, and the coverage text read them.
    pub(super) fn load_wear_3b10(
        &mut self,
        renderer: &mut impl NgiCalls,
        res_name: u32,
        wear_name: u32,
        request: &mut WearRequest,
        set: usize,
    ) -> Result<u32, String> {
        // 0x3b1c..0x3b1f: JZ to branch B when the resource name is NULL.
        if res_name == 0 {
            // 0x3b84
            let WearSource::File { name } = &request.source else {
                panic!(
                    "World3D.dll RVA 0x3be3: a text-file wear without a name (wear == NULL, an \
                     empty manager) is not made"
                );
            };
            let name = name.clone();
            let shown = String::from_utf8_lossy(&name).into_owned();
            // 0x3b88..0x3b8e, 0x3b98: JNZ past the sprintf @0x3ba7 and the
            // error box @0x3bb9.
            if !self.fopen_read(&name) {
                panic!("World3D.dll RVA 0x3bb9: Wear <{shown}> doesn't exist.");
            }
            // 0x3bd3..0x3bd9, 0x3be7: the count <= 0 jumps to fclose @0x3bf2
            // and the error box @0x3c04.
            if request.rows.is_empty() {
                panic!("World3D.dll RVA 0x3c04: Illegal wear length. ({shown})");
            }
            // 0x3c19: the opens and cache clears for the first manager.
            assert!(
                self.material_refs != 0,
                "World3D.dll RVA 0x3c25: a text-file wear as the first material manager is not \
                 made ({shown})"
            );
            self.wear_counters.wears += 1;
            // 0x3d37..0x3dd9
            for row in &request.rows {
                assert!(
                    !row.name.is_empty() && row.name.iter().all(|&b| b > 0x20),
                    "World3D.dll RVA 0x3d9f: the material row {:?} of {shown} has a byte <= 0x20 \
                     that 0x3b10 keeps",
                    String::from_utf8_lossy(&row.name)
                );
                assert!(
                    row.name.len() < 0x40,
                    "World3D.dll RVA 0x3d9f: the material row {:?} of {shown} overruns the 0x40-byte \
                     buffer [ESP+0x14] (original bug: no bound test)",
                    String::from_utf8_lossy(&row.name)
                );
                self.wear_counters.rows += 1;
                // 0x3da4
                let index = self.material_4310(renderer, row)?;
                request.material_cache.push(index);
            }
            // 0x3e08..0x3e34: the search for "LIGHTMAPS".
            assert!(
                request.lightmaps.is_empty(),
                "World3D.dll RVA 0x3e3e: LIGHTMAPS in a text-file wear is not made ({shown})"
            );
            // 0x3f4f..0x3f73
            return Ok(set as u32);
        }
        // 0x3b22
        let library = renderer.ngi_open_res_file(res_name)?;
        // 0x3b31: ESI->vtbl[+0x0c](ESI, wear), vtable read @0x3b2d (a NULL
        // library faults there).
        let index = renderer.ngi_library_find_0c(library, wear_name, "World3D.dll RVA 0x3b2d")?;
        // 0x3b34: EDX = the vtable, for both following calls.
        if (index as i32) < 0 {
            // 0x3b3c
            renderer.ngi_library_release_04(library, "World3D.dll RVA 0x3b34")?;
            panic!("World3D.dll RVA 0x3bb9: Wear <shade.wea> doesn't exist.");
        }
        // 0x3b5d
        let data = renderer.ngi_library_data_18(library, index, 1, "World3D.dll RVA 0x3b34")?;
        // 0x3b68
        let wear = self.parse_wear_3f80(renderer, data, request)?;
        // 0x3b71: ESI->vtbl[+4], vtable read @0x3b6d.
        renderer.ngi_library_release_04(library, "World3D.dll RVA 0x3b6d")?;
        Ok(wear)
    }

    // World3D.dll RVA 0x3f80 (MatManager vtable 0x100209e4 slot +0x1c),
    // caller stand-in, not a port. For the first material manager
    // ([0x107951cc] == 0 @0x3fd2) it makes the three niOpenResFile calls:
    // Textures.lib @0x3fe3 (stored @0x3fed), Material.lib @0x3ff2 (@0x3ff7)
    // and, when the name 0x1013df78 is not empty (0x134d0 copied
    // "LightMap.lib" there @0x13503), LightMap.lib @0x400a (@0x400f), then
    // the three cache clears in this order: the Textures cache
    // 0x4014..0x4032 (all 777 entries of 0x1014e910: refs = 0, idx = -1,
    // +0xc = 0, +0x10 = 0, +4 untouched; [0x107951c0] = 0), the lightmap
    // cache 0x4038..0x4056 (all 100 entries of 0x10029c98: idx = -1, refs =
    // 0, +0xc = 0, +0x10 = 0, +4 untouched; [0x107951c4] = 0) and the
    // Material cache 0x405c..0x4094 (all 700 entries of 0x100669f0: idx =
    // -1, refs = 0, the phase and animation counts 0; [0x107951c8] = 0).
    // Then the rows of the wear, 0x409a..0x42e3: [`Self::wear_rows_3f80`]
    // with the rows of `request` (for the GOG system.rlb SHADE.WEA,
    // "1\r\n0 LIGHT1\r\n": the material LIGHT1, whose texture LIGHT1.0
    // takes Textures cache entry 0).
    // Returns the new wear index, 0 for the first wear. Not made: the read
    // of the wear text at `data` (the rows come from `request`), the words
    // of the animation slots in the Material cache clear and the wear count
    // of the MatManager object.
    fn parse_wear_3f80(
        &mut self,
        renderer: &mut impl NgiCalls,
        data: u32,
        request: &mut WearRequest,
    ) -> Result<u32, String> {
        let _ = data;
        if self.material_refs == 0 {
            // 0x3fe3, 0x3fed
            self.textures = renderer.ngi_open_res_file(TEXTURES)?;
            // 0x3ff2, 0x3ff7
            self.materials = renderer.ngi_open_res_file(MATERIALS)?;
            // 0x3ffc..0x4003: LightMap.lib is opened only when the name at
            // 0x1013df78 is not empty; the iron3d argument "LightMap.lib"
            // copied there @0x13503 never is.
            assert!(
                renderer
                    .ngi_word(LIGHTMAPS)
                    .map(|word| word & 0xff)
                    .unwrap_or(0)
                    != 0,
                "World3D.dll RVA 0x4003: an empty LightMap.lib name is not modelled"
            );
            // 0x400a, 0x400f
            self.lightmaps = renderer.ngi_open_res_file(LIGHTMAPS)?;
            // 0x4014..0x4032
            for entry in &mut self.texture_cache {
                entry[world3d_textures::REFS] = 0;
                entry[world3d_textures::IDX] = u32::MAX;
                entry[world3d_textures::STAMP] = 0;
                entry[world3d_textures::FLAGS] = 0;
            }
            self.texture_count = 0;
            // 0x4038..0x4056
            for entry in &mut self.lightmap_cache {
                entry[world3d_lightmaps::IDX] = u32::MAX;
                entry[world3d_lightmaps::REFS] = 0;
                entry[world3d_lightmaps::WORD_0C] = 0;
                entry[world3d_lightmaps::FLAGS] = 0;
            }
            self.lightmap_count = 0;
            // 0x405c..0x4094
            for entry in &mut self.material_cache {
                *entry = MaterialEntry::FREE;
            }
            self.material_count = 0;
        }
        // 0x409a..0x42e3
        self.wear_rows_3f80(renderer, request)?;
        Ok(0)
    }

    // World3D.dll RVA 0x2d10 (MatManager vtable 0x100209e4 slot +4,
    // Release), caller stand-in, not a port. The AniMesh destructors reach
    // it per object manager ([`Self::release_wears_2d10`]), and 0x13680
    // @0x136ae through the GetShade object's Release (Terrain 0x28860, the
    // CShade destructor 0x28370 @0x28457 on its MatManager, no NULL test).
    // It makes the count decrement @0x2d23 and, when it reaches 0, the
    // library Releases in this order: Textures.lib @0x2d3f (NULL-tested,
    // cleared @0x2d42), LightMap.lib @0x2d54 (NULL-tested, cleared
    // @0x2d57), Material.lib @0x2d65 (no NULL test, cleared @0x2d71), the
    // palette table loop 0x2d79..0x2d98 over [0x107951bc] entries (all 0
    // here, no call) with the count cleared @0x2da0, and palettes.lib
    // @0x2dac (NULL-tested, cleared @0x2daf). Then, always, for each wear
    // set of the manager (`sets`) the material releases 0x2ed0 @0x2dd6 of
    // its rows (0x2db5..0x2e04), and then for each wear set the lightmap
    // loop 0x2e06..0x2eac ([`Self::release_wear_lightmaps_2d10`]). `now`
    // is the time stamp 0x2ed0 stores. Not made: the frees of the pair
    // arrays @0x2dec and operator delete of the MatManager @0x2eaf.
    // CShade's manager is released after stdCloseGame's texture loop has
    // cleared the Textures cache: its 0x2ed0 then time-stamps a cleared
    // entry (the original does the same).
    fn mat_manager_release_2d10(
        &mut self,
        renderer: &mut impl NgiCalls,
        sets: &[WearRequest],
        now: u32,
    ) -> Result<(), String> {
        eprintln!(
            "ngi32_coverage world3d_matmgr_release manager={} sets={} refs={}",
            sets.first()
                .map_or_else(|| "?".to_string(), |set| format!("{:?}", set.manager)),
            sets.len(),
            self.material_refs
        );
        // 0x2d1e, 0x2d23
        self.material_refs = self.material_refs.wrapping_sub(1);
        // 0x2d2d
        if self.material_refs == 0 {
            // 0x2d33..0x2d42
            if self.textures != 0 {
                renderer.ngi_library_release_04(self.textures, "World3D.dll RVA 0x2d3d")?;
                self.textures = 0;
            }
            // 0x2d48..0x2d57
            if self.lightmaps != 0 {
                renderer.ngi_library_release_04(self.lightmaps, "World3D.dll RVA 0x2d52")?;
                self.lightmaps = 0;
            }
            // 0x2d5d..0x2d65, 0x2d71
            renderer.ngi_library_release_04(self.materials, "World3D.dll RVA 0x2d63")?;
            self.materials = 0;
            // 0x2da0
            self.palette_count = 0;
            // 0x2d9a..0x2daf
            if self.palettes_library != 0 {
                renderer.ngi_library_release_04(self.palettes_library, "World3D.dll RVA 0x2daa")?;
                self.palettes_library = 0;
            }
        }
        // 0x2db5..0x2e04
        for set in sets {
            for &index in set.material_indices() {
                // 0x2dd6
                self.material_release_2ed0(index, now);
            }
        }
        // 0x2e06..0x2eac
        for set in sets {
            self.release_wear_lightmaps_2d10(renderer, set.lightmap_indices())?;
        }
        Ok(())
    }

    // World3D.dll stdCloseGame RVA 0x14390 (partially ported) and its callee
    // 0x13680 (ledger `none`, called @0x144bc).
    // First stdCloseGame's own texture loop 0x143ee..0x1442d: for each of
    // the [0x107951c0] used entries of the Textures cache, in index order
    // and whatever its references, refs = 0 (@0x14404), idx = -1 (@0x14409),
    // the time stamp = 0 (@0x1440c) and, when the texture is not NULL, its
    // Release (slot +4 = Ngi32 0x10120, vtable read @0x14411) @0x14413 with
    // the texture word and +0x10 cleared (@0x14416, @0x14418); then the
    // count = 0 @0x1442d. Then
    // the calls of 0x13680 on the objects FParkan made, in
    // its order: the font's Release (slot +4 = Ngi32 0x10d80) @0x13690,
    // without clearing the word; the palette's Release (slot +4 = Ngi32
    // 0x11430) @0x1369f; the CShade Release @0x136ae including
    // its material manager's Release ([`Self::mat_manager_release_2d10`]);
    // the system library's Release (slot +4 = Ngi32 0x12060) @0x136d2 and
    // the store of 0 @0x136d5; the palette table loop @0x136db..0x13705
    // (its count is 0 after 0x2d10, and every entry is 0) with the count
    // cleared @0x1370d; palettes.lib's Release @0x13719 when 0x2d10 left
    // it (cleared @0x1371c). Then stdCloseGame's stores of 0 to the
    // GetShade word @0x144e4, the font word @0x144ea and the palette word
    // @0x144f0 (0x13680 leaves them set), followed by the inline loop
    // releasing the component modules @0x14503..0x14556.
    // The object material managers must have been released before it
    // (the AniMesh destructors run 0x2d10 per object before stdCloseGame):
    // a count [0x107951cc] other than CShade's one manager is an explicit
    // error. `now` is the time stamp 0x2ed0 stores for CShade's row.
    // Not made: the DirectInput, joystick and allocation calls @0x14433..0x1448c.
    // The renderer's niGet3DRender @0x13722 and two Releases @0x13731 /
    // @0x13738, then the store of 0 to [0x10795170] @0x1373b, precede the
    // later services 0x15a0 / stdNewScreenSize shutdown of the display.
    // In the original iron3d's game teardown 0x5f510 calls stdCloseGame
    // @0x5f6a0 (when the byte [this+0xec] is set; FUN_1005cbb0 sets it @0x5cfe9
    // once stdInitGame @0x5cfcb succeeds) before the path object's
    // Release @0x5f6cf and before deleteSubsystems 0x5c1c0.
    pub(super) fn close_game_14390(
        &mut self,
        renderer: &mut impl NgiCalls,
        now: u32,
    ) -> Result<(), String> {
        assert!(
            self.material_refs == u32::from(self.shade != 0),
            "World3D.dll RVA 0x14390: {} material managers are live at stdCloseGame; the object \
             managers' Releases (0x2d10 @0x2d23) must leave only CShade's",
            self.material_refs
        );
        // 0x14396 releases the cursor clip; 0x1439c..0x143eb scans the
        // shared first player table and writes the shared diagnostic buffer.
        renderer.world3d_close_start_14396()?;
        // 0x143ee..0x1442d
        let mut released = 0;
        for i in 0..self.texture_count {
            let entry = &mut self.texture_cache[i as usize];
            let texture = entry[world3d_textures::OBJ];
            // 0x14404..0x1440c
            entry[world3d_textures::REFS] = 0;
            entry[world3d_textures::IDX] = u32::MAX;
            entry[world3d_textures::STAMP] = 0;
            // 0x1440f: JZ past the Release for a NULL texture.
            if texture != 0 {
                // 0x14411..0x14418
                let refs = renderer.ngi_texture_release_04(texture, "World3D.dll RVA 0x14411")?;
                let entry = &mut self.texture_cache[i as usize];
                entry[world3d_textures::OBJ] = 0;
                entry[world3d_textures::FLAGS] = 0;
                released += 1;
                eprintln!(
                    "ngi32_coverage world3d_texture_release cache={i} texture=0x{texture:08x} \
                     refs={refs}"
                );
            }
        }
        eprintln!(
            "ngi32_coverage world3d_texture_releases count={released} entries={}",
            self.texture_count
        );
        // 0x1442d
        self.texture_count = 0;
        // World3D.dll @0x14497..0x144a5, before the mode reset and 0x13680.
        renderer.ngi_world3d_stop_net_144a5()?;
        // World3D.dll @0x144a8..0x144b6, before the 0x13680 call.
        renderer.ngi_world3d_reset_mode_144b6()?;
        // 0x13680..0x13690: [0x1079517c]->vtbl[+4]() when it is not NULL.
        if self.font != 0 {
            renderer
                .ngi_font_release_04(self.font)
                .map_err(|error| error.to_string())?;
        }
        // 0x13693..0x1369f: [0x10795180]->vtbl[+4]() when it is not NULL.
        if self.palette != 0 {
            renderer
                .ngi_palette_release_04(self.palette)
                .map_err(|error| error.to_string())?;
        }
        // 0x136a2..0x136ae: [0x10795178]->vtbl[+4]() when it is not NULL.
        if self.shade != 0 {
            renderer.ngi_terrain_close(self.shade, |renderer| {
                let sets = std::mem::take(&mut self.shade_sets);
                self.mat_manager_release_2d10(renderer, &sets, now)
            })?;
        }
        // 0x136b1..0x136c0: close the world queue.
        renderer.ngi_close_queue_136b1()?;
        // 0x136c6..0x136d5: [0x10795158]->vtbl[+4]() when it is not NULL,
        // then the word is cleared.
        if self.library != 0 {
            renderer
                .ngi_library_release_04(self.library, "World3D.dll RVA 0x136d0")
                .map_err(|error| error.to_string())?;
            self.library = 0;
        }
        // 0x1370d
        self.palette_count = 0;
        // 0x13707..0x1371c: [0x1079515c]->vtbl[+4]() when it is not NULL,
        // then the word is cleared.
        if self.palettes_library != 0 {
            renderer
                .ngi_library_release_04(self.palettes_library, "World3D.dll RVA 0x13717")
                .map_err(|error| error.to_string())?;
            self.palettes_library = 0;
        }
        // 0x13722..0x1373b
        renderer.ngi_world3d_close_renderer()?;
        // 0x144e4, 0x144ea, 0x144f0
        self.shade = 0;
        self.font = 0;
        self.palette = 0;
        // 0x14503..0x14556
        renderer.ngi_world3d_close_components(&mut self.material_refs)?;
        Ok(())
    }
}

// The temporary caller array and strings for iron3d 0x5faf3. Ngi32 0x11800
// copies them before returning. This is disjoint from the other mapped locals.
const RESOURCE_PATHS_LOCAL: u32 = 0x0019_b000;

fn resource_paths_local(paths: &[Vec<u8>]) -> Vec<u8> {
    assert!(paths.len() <= 2);
    let mut bytes = vec![0; paths.len() * 4];
    for (index, path) in paths.iter().enumerate() {
        assert!(!path.is_empty() && !path.contains(&0) && path.len() < 0xff);
        let pointer = RESOURCE_PATHS_LOCAL + bytes.len() as u32;
        bytes[index * 4..index * 4 + 4].copy_from_slice(&pointer.to_le_bytes());
        bytes.extend_from_slice(path);
        bytes.push(0);
    }
    bytes
}

// iron3d.dll RVA 0x5f7e0. This caller still lacks the IGame owner, its
// separate +0xbc/+0xc8 strings and the original pre-renderer timing. The
// SetPaths inputs at @0x5faf3 are obtained in original order by the adapter.
pub(super) fn iron3d_res_path_5f7e0(renderer: &mut VulkanSmokeRenderer) -> Result<u32, String> {
    let paths = fparkan_render_vulkan::iron3d_resource_paths_5f7e0()?;
    // 0x5fadb
    let object = renderer
        .ngi_get_res_path()
        .map_err(|error| error.to_string())?;
    // 0x5faf3: object->vtbl[+0x0c](object, count, array).
    let result = if paths.is_empty() {
        renderer.ngi_set_paths(object, 0, 0)
    } else {
        let bytes = resource_paths_local(&paths);
        match renderer.ngi_map_module(RESOURCE_PATHS_LOCAL, Arc::from(bytes)) {
            Ok(()) => {
                let set = renderer.ngi_set_paths(object, paths.len() as u32, RESOURCE_PATHS_LOCAL);
                let unmap = renderer.ngi_unmap_module(RESOURCE_PATHS_LOCAL);
                set.and(unmap)
            }
            Err(error) => Err(error),
        }
    };
    if let Err(error) = result {
        if let Err(cleanup) = renderer.ngi_path_release_04(object) {
            eprintln!("iron3d resource path cleanup: {cleanup}");
        }
        return Err(error.to_string());
    }
    Ok(object)
}

#[cfg(test)]
mod resource_paths_tests {
    use super::{resource_paths_local, RESOURCE_PATHS_LOCAL};

    #[test]
    fn caller_array_points_to_its_nul_terminated_ansi_strings() {
        let paths = vec![b"C:\\game".to_vec(), vec![0xc0, b':', b'\\']];
        let bytes = resource_paths_local(&paths);
        let pointer = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        assert_eq!(pointer(0), RESOURCE_PATHS_LOCAL + 8);
        assert_eq!(pointer(4), RESOURCE_PATHS_LOCAL + 8 + 8);
        assert_eq!(&bytes[8..16], b"C:\\game\0");
        assert_eq!(&bytes[16..], &[0xc0, b':', b'\\', 0]);
    }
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

#[cfg(test)]
#[test]
fn sound_option_matches_world3d_caps_vectors() {
    // s7m18-caps.log, World3D.dll 0x14c21..0x14c30 after niGet3DSoundCaps.
    let mut system = World3dSystem::new(Arc::new(fparkan_vfs::MemoryVfs::default()));
    assert_eq!(system.option_100234e0, 1);
    assert_eq!(system.option_100234e4, 0x10000);
    assert_eq!(system.sound_10795114, [0; 4]);
    let sound = [0xaabbccdd, 0x11223344, 0x01020304, 0x05060708];
    system.sound_10795114 = sound;
    for (flags, expected) in [
        (0, 1),
        (1, 1),
        (0x32, 1),
        (0xffff, 1),
        (0x10000, 0),
        (0x10032, 0),
        (0x20000, 1),
        (0x80000000, 1),
        (0x7fffffff, 0),
        (0xffffffff, 0),
    ] {
        for (previous, previous_mode) in [(1, 0), (0xf3f3f3f3, 0xb4b4b4b4)] {
            system.option_100234e0 = previous;
            system.option_100234e4 = previous_mode;
            system.option_sound_14c21(flags);
            assert_eq!(
                system.option_100234e0, expected,
                "flags={flags:08x}, previous={previous:08x}"
            );
            assert_eq!(system.option_100234e4, 0x10000);
            assert_eq!(system.sound_10795114, sound);
        }
    }
}
