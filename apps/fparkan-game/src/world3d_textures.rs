//! World3D.dll textures of the object wears: the 700-entry Material cache
//! of 0x4310 (.data 0x100669f0, entries of 0x170 bytes) and the 777-entry
//! Textures cache of 0x4b10 (.data 0x1014e910, entries of five dwords),
//! whose misses make an Ngi32 texture through renderer slot +0x38 (0x7e10)
//! on the Textures.lib entry, and the material releases of 0x2ed0.
//!
//! In the original AniMesh loads a material manager per object
//! (LoadMatManager 0x2aa0 -> 0x3b10 -> 0x3f80) while it builds the object;
//! 0x3f80 calls 0x4310 per material row and 0x4cb0 per LIGHTMAPS row.
//! Terrain loads the text-file wears land1.wea / land2.wea (one manager, two
//! sets) and the mission's sky.wea through 0x3b10's file branch, whose row
//! loop calls 0x4310 itself. FParkan builds its scene before the renderer
//! exists, so the rows are collected with the scene ([`WearRequest`]) and
//! loaded once World3D 0x134d0 has run.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use fparkan_assets::StandaloneWearMaterialLoader;
use fparkan_material::Mat0Document;
use fparkan_render_vulkan::VulkanSmokeRenderer;
use fparkan_resource::{archive_path, resource_name, CachedResourceRepository, ResourceRepository};

use super::super::MaterialAnimationBinding;
use super::world3d_lightmaps::{LIGHTMAP_FLAGS, OBJ as LIGHTMAP_OBJ, REFS as LIGHTMAP_REFS};
use super::{NgiCalls, World3dSystem};

/// The stack local [ESP+0x14] of World3D 0x3f80 that holds the material
/// name 0x4310 gets in ECX. World3D's stack is not modelled: the name is
/// mapped as module memory for the one find; find 0x11e60 does not keep
/// the pointer, so its value is not observable.
const WEAR_NAME_LOCAL: u32 = 0x0019_e000;
/// The stack local [ESP+0x34] of World3D 0x4310 that holds the 16 bytes of
/// a phase's texture name, which 0x4b10 gets in ECX (see WEAR_NAME_LOCAL).
const TEXTURE_NAME_LOCAL: u32 = 0x0019_d000;
/// The flag 0x4b10 ORs into the texture flags @0x4c40: `src` is the data
/// itself.
const RAW_DATA_FLAG: u32 = 0x40_0000;
/// The entries of the Textures cache 0x1014e910..0x101525c4.
pub(super) const TEXTURE_ENTRIES: u32 = 777;
/// The entries of the Material cache 0x100669f0..0x100a5830.
pub(super) const MATERIAL_ENTRIES: u32 = 700;
/// The words of a Textures cache entry: the Textures.lib index (-1 free),
/// the NGI texture, the references, the release time stamp (0 = live) and
/// the EDX of the creating call.
pub(super) const IDX: usize = 0;
pub(super) const OBJ: usize = 1;
pub(super) const REFS: usize = 2;
pub(super) const STAMP: usize = 3;
pub(super) const FLAGS: usize = 4;

/// The fields of a Material cache entry (0x170 bytes) that the stand-ins
/// keep: +0 the Material.lib index (-1 free), +4 the references, and of
/// each phase (+0xc, 0x4c bytes each, +8 of them) the word +0x44, its
/// Textures cache index or -1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MaterialEntry {
    pub idx: u32,
    pub refs: u32,
    pub phases: Vec<u32>,
}

impl MaterialEntry {
    pub(super) const FREE: Self = Self {
        idx: u32::MAX,
        refs: 0,
        phases: Vec::new(),
    };
}

/// One material row of a wear.
#[derive(Clone, Debug)]
pub(crate) struct WearRow {
    /// The row's material name as in the wear text.
    pub name: Vec<u8>,
    /// The material's Material.lib directory word +4 as fparkan-material
    /// read it; its low byte is checked against the directory 0x4310 reads.
    pub attr: u32,
    /// The 16 texture name bytes of each MAT0 phase.
    pub phases: Vec<[u8; 16]>,
}

/// Not a World3D word: which material manager a wear set belongs to.
/// Equal values share one manager across load passes, whose sets 0x2d10
/// releases together. Projectile managers are local to each pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WearManager {
    /// CShade's manager (system.rlb shade.wea).
    Shade,
    /// The landscape's manager (land1.wea, land2.wea).
    Land,
    /// CSky's manager (the mission's sky.wea).
    Sky,
    /// The manager of the scene object of this index.
    Object(usize),
    /// Projectile manager, numbered by the number of preceding Projectile requests (including effects) in the pass.
    Projectile(usize),
}

/// Not a World3D word: where 0x3b10 reads a wear set from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WearSource {
    /// An entry of a resource library (branch A, then 0x3f80); the object
    /// wears are loaded through 0x3f80's rows only.
    Library,
    /// A text file of the game directory (branch B, res == NULL), named as
    /// the original passes it.
    File { name: Vec<u8> },
    /// One row made by Effect.dll 0x6400 @0x64ba through MatMgr slot +0x1c
    /// (World3D 0x3f80) in an already-open manager.
    Effect,
}

/// One wear set of a material manager: what World3D 0x3b10 / 0x3f80 gets.
#[derive(Debug)]
pub(crate) struct WearRequest {
    /// The manager the set belongs to.
    pub manager: WearManager,
    /// Where the set is read from.
    pub source: WearSource,
    /// The wear's material rows in row order, every row, used by the mesh
    /// or not.
    pub rows: Vec<WearRow>,
    /// The names of the LIGHTMAPS rows, as 0x3f80 passes them to 0x4cb0.
    pub lightmaps: Vec<Vec<u8>>,
    /// (scene material index, wear lightmap row): the lightmap materials
    /// that sample row j in slot 1 (the stage-1 texture that MatManager
    /// slot +0x20 = 0x31a0 returns).
    pub lightmap_bindings: Vec<(usize, usize)>,
    /// Filled by the load: per row the Material cache index (the first
    /// word of 0x3f80's pair, this+0xc[w]).
    pub(super) material_cache: Vec<u32>,
    /// Filled by the load: per LIGHTMAPS row the lightmap cache index
    /// (0x3f80's this+0x240[w]).
    pub(super) lightmap_cache: Vec<i32>,
}

impl WearRequest {
    pub(crate) fn effect(manager: WearManager, row: WearRow) -> Self {
        Self {
            source: WearSource::Effect,
            ..Self::new(manager, vec![row], Vec::new(), Vec::new())
        }
    }

    pub(crate) fn new(
        manager: WearManager,
        rows: Vec<WearRow>,
        lightmaps: Vec<Vec<u8>>,
        lightmap_bindings: Vec<(usize, usize)>,
    ) -> Self {
        Self {
            manager,
            source: WearSource::Library,
            rows,
            lightmaps,
            lightmap_bindings,
            material_cache: Vec::new(),
            lightmap_cache: Vec::new(),
        }
    }

    // FParkan glue, not an original function: the text-file wear at
    // `wear_path` (a map's Land1.wea / Land2.wea, a mission's sky.wea), every
    // row in row order with its Material.lib attr and phase texture names as
    // fparkan-material reads them, and its LIGHTMAPS rows; `name` is the
    // name the original passes to 0x3b10 (map path + "1.wea", ...).
    pub(crate) fn file(
        loader: &mut StandaloneWearMaterialLoader,
        wear_path: &Path,
        name: Vec<u8>,
        manager: WearManager,
    ) -> Result<Self, String> {
        let rows = loader
            .rows(wear_path)
            .map_err(|error| format!("{}: {error}", wear_path.display()))?
            .into_iter()
            .map(|row| WearRow {
                name: row.material,
                attr: row.attr1,
                phases: row
                    .document
                    .phases
                    .iter()
                    .map(|phase| phase.texture_raw)
                    .collect(),
            })
            .collect();
        let lightmaps = loader
            .lightmaps(wear_path)
            .map_err(|error| format!("{}: {error}", wear_path.display()))?;
        Ok(Self {
            source: WearSource::File { name },
            ..Self::new(manager, rows, lightmaps, Vec::new())
        })
    }

    /// The Material cache index of each loaded row.
    pub(super) fn material_indices(&self) -> &[u32] {
        &self.material_cache
    }

    /// The lightmap cache index of each loaded LIGHTMAPS row.
    pub(super) fn lightmap_indices(&self) -> &[i32] {
        &self.lightmap_cache
    }
}

/// Not World3D words: what one load pass did, for its coverage line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct WearCounters {
    pub wears: u32,
    pub file_wears: u32,
    pub effect_sets: u32,
    pub rows: u32,
    pub material_misses: u32,
    pub material_hits: u32,
    pub created: u32,
    pub texture_hits: u32,
    pub lightmap_calls: u32,
    pub lightmaps_created: u32,
}

/// Not a World3D word: phase materials sampling their World3D row's textures.
#[derive(Clone, Debug)]
pub(crate) struct EffectSlotBinding {
    pub name: Vec<u8>,
    pub document: Mat0Document,
    pub phase_material_indices: Vec<usize>,
    pub phase_uv_transforms: Vec<[f32; 4]>,
}

impl World3dSystem {
    // World3D.dll option object slot +0x20 RVA 0xb130 and the option 0x6d
    // handler RVA 0xaa04 of SetOption (ledger `none`), caller stand-in for
    // the two calls iron3d 0x61800 makes on World3D's option object, not a
    // port; only the two words the texture flags read are made.
    // iron3d 0x61be0..0x61c0b: RENDER_QUALITY 0, 1, 2 call slot +0x20 with
    // n = 3 (@0x61c0b), 2 (@0x61c00), 1 (@0x61bf5); any other value calls
    // nothing. 0xb130: n == 1 -> [0x10795110] = 0 (@0xb13d), n == 2 ->
    // 0x20000000 (@0xb158), else 0x40000000 (@0xb169); then [0x100234e8] =
    // 1 @0xb1da. iron3d @0x61c5f: SetOption(0xa, 0x6d, EMBOSS_BUMP != 0),
    // whose handler stores `arg != 0` into [0x100234e8] @0xaa04.
    // Not made: 0xb130's word [0x100a5830] and [0x101334ac], its loop
    // 0xb188..0xb1d6 that re-creates every cached texture through texture
    // slot +0x30 (it does not run at this call: Textures.lib [0x1013b5b4]
    // is NULL until the first material manager), every other option and
    // every other call of 0x61800.
    pub(crate) fn options_b130_aa04(&mut self, render_quality: i32, emboss_bump: i32) {
        // iron3d 0x61be0..0x61c0b
        let n = match render_quality {
            0 => Some(3),
            1 => Some(2),
            2 => Some(1),
            _ => None,
        };
        if let Some(n) = n {
            // 0xb130..0xb173
            self.quality_10795110 = match n {
                1 => 0,
                2 => 0x2000_0000,
                _ => 0x4000_0000,
            };
            // 0xb1da
            self.option_100234e8 = 1;
        }
        // 0xaa04
        self.option_100234e8 = u32::from(emboss_bump != 0);
    }

    // World3D.dll stdInitGame RVA 0x13e90 (ledger `none`), caller stand-in,
    // not a port: only 0x1409b..0x140ad, the renderer's slot +0x7c (Ngi32
    // 0x8940) with EDX = 6 @0x140a2, stored to [0x107951ac] @0x140ad:
    // whether draw technique 6 is available. It runs right after the
    // renderer is stored (@0x14095) and before 0x134d0 @0x140da.
    pub(crate) fn init_game_technique_13e90(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
    ) -> Result<(), String> {
        self.technique6_107951ac = renderer
            .ngi_technique_available_7c(6)
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    // World3D.dll RVA 0x4b10 (ledger `none`), caller stand-in, not a port.
    // __fastcall (ECX the 16 name bytes, EDX `edx`), plain RET; returns the
    // Textures cache index. Every branch, in instruction order: the find on
    // Textures.lib [0x1013b5b4] @0x4b24 (vtable read @0x4b1d); a missing
    // name's sprintf @0x4b3a and error box FUN_100028e0 @0x4b45 (the
    // original returns -1: an explicit error here); the entry size @0x4b61
    // (vtable read @0x4b5f), made on hits too; the lookup 0x4b64..0x4b83 of
    // the entry index among the first [0x107951c0] entries, whose hit
    // (0x4b9c) clears the time stamp, counts the references up and returns
    // the index (a time-stamped entry of 0 references is revived this way);
    // the scan for '.' 0x4b85..0x4b98 with the "Bad texture name." box
    // @0x4bc3 for k > 0x10; the palette index 0x4bd6..0x4bfa; the free
    // entry 0x4bfd..0x4c27 (references 0 and time stamp 0, else the count
    // grows); the flags and stores 0x4c2d..0x4c4d ([0x10795110] | size |
    // EDX | 0x400000; idx; +0x10 = EDX); the palette argument
    // 0x4c53..0x4c6f (0 for a negative index); the data @0x4c7d (vtable
    // read @0x4c7a); renderer slot +0x38 @0x4c88; the stores
    // 0x4c8b..0x4c98 (a NULL texture is stored like any other).
    // Explicit errors where the original reads or writes past its data or
    // where the port has no data: a name without NUL in its 16 bytes (the
    // find reads on into 0x4310's frame), a '.' scan or name[k+1], name[k+2]
    // past the 16 bytes, toupper of a byte >= 0x80, a palette index >= 0
    // (0x4c67: every entry of 0x1013da58 is 0 on GOG, and an index >= 286
    // reads past the table), a free entry j >= 777 (original bug: no bound
    // test, the stores overwrite .data 0x101525c4..), and a non-zero
    // [0x10795110] (the mip-skip flags, whose UV records are not checked).
    pub(super) fn texture_4b10(
        &mut self,
        renderer: &mut impl NgiCalls,
        name: &[u8; 16],
        edx: u32,
    ) -> Result<u32, String> {
        let end = name.iter().position(|&b| b == 0).unwrap_or_else(|| {
            panic!(
                "World3D.dll RVA 0x4b24: the texture name {:?} has no NUL in its 16 bytes; the \
                 find reads on into the frame of 0x4310",
                String::from_utf8_lossy(name)
            )
        });
        let shown = String::from_utf8_lossy(&name[..end]).into_owned();
        // 0x4b10..0x4b24: lib->vtbl[+0x0c](lib, name), the name in 0x4310's
        // stack local.
        renderer.ngi_map_module(TEXTURE_NAME_LOCAL, Arc::from(&name[..]))?;
        let found = renderer.ngi_library_find_0c(
            self.textures,
            TEXTURE_NAME_LOCAL,
            "World3D.dll RVA 0x4b1d",
        );
        renderer.ngi_unmap_module(TEXTURE_NAME_LOCAL)?;
        let index = found? as i32;
        // 0x4b2d: JGE past the sprintf @0x4b3a and the error box @0x4b45.
        if index < 0 {
            panic!("World3D.dll RVA 0x4b45: Texture {shown} not found.");
        }
        // 0x4b58..0x4b61: lib->vtbl[+0x10](lib, index), kept at [ESP+0x10].
        let size =
            renderer.ngi_library_size_10(self.textures, index as u32, "World3D.dll RVA 0x4b5f")?;
        // 0x4b64..0x4b83
        for i in 0..self.texture_count {
            let entry = &mut self.texture_cache[i as usize];
            if entry[IDX] as i32 == index {
                // 0x4b9c..0x4bb2
                entry[STAMP] = 0;
                entry[REFS] = entry[REFS].wrapping_add(1);
                self.wear_counters.texture_hits += 1;
                return Ok(i);
            }
        }
        // 0x4b85..0x4b98: k = 0; while name[k] != '.': k += 1; k > 0x10 is
        // "Bad texture name.". The scan does not stop at the NUL; name[0x10]
        // is the byte after the 16-byte local.
        let Some(k) = name.iter().position(|&b| b == b'.') else {
            panic!(
                "World3D.dll RVA 0x4b94: the texture name {:?} has no '.' in its 16 bytes; the \
                 scan reads the byte after 0x4310's local (then \"Bad texture name.\" @0x4bc3)",
                String::from_utf8_lossy(name)
            );
        };
        // 0x4bd6..0x4bfa: pi = (name[k+2] != 0 ? (int8)name[k+2] - 0x2f :
        // 0) + 11 * (toupper((int8)name[k+1]) - 0x41).
        let (Some(&first), Some(&second)) = (name.get(k + 1), name.get(k + 2)) else {
            panic!(
                "World3D.dll RVA 0x4bd6: the '.' of the texture name {:?} is at {k}; name[k+1] \
                 and name[k+2] are read past its 16 bytes",
                String::from_utf8_lossy(name)
            );
        };
        assert!(
            first < 0x80,
            "World3D.dll RVA 0x4bea: toupper (CRT 0x17693) of the negative char {first:#x} of \
             {shown} is not modelled"
        );
        let digit = if second != 0 {
            i32::from(second as i8).wrapping_sub(0x2f)
        } else {
            0
        };
        let palette_index = digit.wrapping_add(11 * (i32::from(first.to_ascii_uppercase()) - 0x41));
        // Not an original branch: a miss with the mip-skip flags stops
        // before any state changes.
        if self.quality_10795110 != 0 {
            return Err(
                "World3D.dll RVA 0x4b10: RENDER_QUALITY below 2 sets the mip-skip flags \
                 0x20000000 / 0x40000000, whose UV records are not checked yet"
                    .to_string(),
            );
        }
        // 0x4bfd..0x4c27
        let mut j = 0;
        while j < self.texture_count {
            let entry = &self.texture_cache[j as usize];
            if entry[REFS] == 0 && entry[STAMP] == 0 {
                break;
            }
            j += 1;
        }
        assert!(
            j < TEXTURE_ENTRIES,
            "World3D.dll RVA 0x4c47: the free texture entry {j} is past the table's 777 entries \
             (original bug: no bound test, the stores overwrite .data 0x101525c4..)"
        );
        if j == self.texture_count {
            self.texture_count += 1;
        }
        // 0x4c2d..0x4c4d
        let flags = self.quality_10795110 | size | edx | RAW_DATA_FLAG;
        let entry = &mut self.texture_cache[j as usize];
        entry[IDX] = index as u32;
        entry[FLAGS] = edx;
        // 0x4c45, 0x4c53..0x4c6f: the palette argument, 0 for a negative
        // index, else 0x1013da58[pi].
        assert!(
            palette_index < 0,
            "World3D.dll RVA 0x4c67: the palette index {palette_index} of {shown} reads the \
             palette table 0x1013da58, which is not modelled for textures"
        );
        let palette = 0;
        // 0x4c72..0x4c7d: lib->vtbl[+0x18](lib, index, 1).
        let data = renderer.ngi_library_data_18(
            self.textures,
            index as u32,
            1,
            "World3D.dll RVA 0x4c7a",
        )?;
        // 0x4c80..0x4c88: renderer->vtbl[+0x38](renderer, data, flags,
        // palette).
        let texture = renderer.ngi_create_texture_38(data, flags, palette)?;
        // 0x4c8b..0x4c98
        let entry = &mut self.texture_cache[j as usize];
        entry[OBJ] = texture;
        entry[REFS] = entry[REFS].wrapping_add(1);
        self.wear_counters.created += 1;
        eprintln!(
            "ngi32_coverage world3d_texture name={shown} entry={index} cache={j} \
             flags={flags:08x} texture=0x{texture:08x} row={} levels={}",
            renderer.ngi_word(texture.wrapping_add(0x58)).unwrap_or(0),
            renderer.ngi_word(texture.wrapping_add(0xc)).unwrap_or(0)
        );
        Ok(j)
    }

    // World3D.dll RVA 0x4310 (ledger `ported` on fparkan-material, which
    // reads the MAT0 document), caller stand-in, not a port. __fastcall (ECX
    // the material name); returns the Material cache index. It makes only:
    // the find on Material.lib [0x1002a474] @0x4325 (vtable read @0x4320);
    // a missing name's sprintf @0x4339 and error box @0x4345 (the original
    // then finds "DEFAULT" @0x435a: an explicit error here, as no GOG
    // object wear has such a row); the lookup 0x4365..0x4387 of the entry
    // index among the first [0x107951c8] entries, whose hit (0x44e4) counts
    // the references up and returns the index without any other call; the
    // free entry 0x4389..0x43a8 (references 0, else the count grows); the
    // data @0x43c1 (vtable read @0x43ba) and the directory @0x43d1 (vtable
    // read @0x43cf, Ngi32 0xdf80) with the row's byte +4 (attr); EDX for
    // 0x4b10: attr bit 0 -> 0x200000 (0x43e9..0x43f1); attr bit 1 (0x4424)
    // -> 0x80000 when [0x100234e8] == 0 or [0x107951ac] == 0
    // (0x4429..0x4441); the reference and index stores 0x4455..0x446f; the
    // phase count (u16 at the data, 0x4477..0x4494) and the animation
    // count (u16, >= 0x14 is the error box "Too many animations for
    // material." @0x44ce: an explicit error); per phase the 16 name bytes:
    // an empty name is -1, else 0x4b10 @0x499b with the result in the
    // phase's +0x44 @0x49a0.
    // The phase names come from `row` (fparkan-material's read of the same
    // MAT0 entry); the directory attr and the phase count at the data are
    // checked against it. Not made: the entry's floats and the words
    // +0x164 (attr bit 1), +0x168 ((attr >> 2) & 0xf), +0x16c (attr bit
    // 0x40), the version-dependent header fields, malloc of the phases,
    // the phases' parameter floats and +0x48 (page index), the animation
    // blocks, and the words [0x1013b5a4] / [0x1013b5a8]. An entry index
    // >= 700 is an explicit error (original bug: no bound test).
    pub(super) fn material_4310(
        &mut self,
        renderer: &mut impl NgiCalls,
        row: &WearRow,
    ) -> Result<u32, String> {
        let shown = String::from_utf8_lossy(&row.name).into_owned();
        // 0x4310..0x4325: lib->vtbl[+0x0c](lib, name), the name in 0x3f80's
        // stack local.
        let mut local = row.name.clone();
        local.push(0);
        renderer.ngi_map_module(WEAR_NAME_LOCAL, Arc::from(local.as_slice()))?;
        let found =
            renderer.ngi_library_find_0c(self.materials, WEAR_NAME_LOCAL, "World3D.dll RVA 0x4320");
        renderer.ngi_unmap_module(WEAR_NAME_LOCAL)?;
        let index = found? as i32;
        // 0x432c: JGE past the sprintf @0x4339, the error box @0x4345 and
        // the find of "DEFAULT" @0x435a.
        if index < 0 {
            panic!("World3D.dll RVA 0x4345: Material {shown} not found.");
        }
        // 0x4365..0x4387
        for i in 0..self.material_count {
            let entry = &mut self.material_cache[i as usize];
            if entry.idx as i32 == index {
                // 0x44e4..0x4508
                entry.refs = entry.refs.wrapping_add(1);
                self.wear_counters.material_hits += 1;
                return Ok(i);
            }
        }
        // 0x4389..0x43a8
        let mut j = 0;
        while j < self.material_count {
            if self.material_cache[j as usize].refs == 0 {
                break;
            }
            j += 1;
        }
        assert!(
            j < MATERIAL_ENTRIES,
            "World3D.dll RVA 0x446f: the free material entry {j} is past the table's 700 entries \
             (original bug: no bound test, the stores overwrite .data 0x100a5830..)"
        );
        if j == self.material_count {
            self.material_count += 1;
        }
        // 0x43ae..0x43c1: lib->vtbl[+0x18](lib, index, 1).
        let data = renderer.ngi_library_data_18(
            self.materials,
            index as u32,
            1,
            "World3D.dll RVA 0x43ba",
        )?;
        // 0x43c9..0x43d1: lib->vtbl[+0x14](lib); 0x43d4..0x43e6: the row.
        let directory =
            renderer.ngi_library_directory_14(self.materials, "World3D.dll RVA 0x43cf")?;
        let directory_row = directory.wrapping_add((index as u32) << 6);
        let attr = renderer
            .ngi_word(directory_row.wrapping_add(4))
            .unwrap_or_else(|| {
                panic!(
                    "World3D.dll RVA 0x43e3: the directory row {directory_row:#x} of {shown} is \
                     not mapped"
                )
            })
            & 0xff;
        assert!(
            attr == row.attr & 0xff,
            "World3D.dll RVA 0x43e3: the directory attr {attr:#x} of {shown} is not the prepared \
             material's {:#x}",
            row.attr
        );
        // 0x43db..0x43f1, 0x4421..0x4441
        let mut edx = 0;
        if attr & 1 != 0 {
            edx = 0x20_0000;
        }
        if attr & 2 != 0 && (self.option_100234e8 == 0 || self.technique6_107951ac == 0) {
            edx |= 0x8_0000;
        }
        // 0x4455..0x446f
        let entry = &mut self.material_cache[j as usize];
        entry.refs = entry.refs.wrapping_add(1);
        entry.idx = index as u32;
        // 0x4477..0x44c5: the phase count and the animation count.
        let counts = renderer.ngi_word(data).unwrap_or_else(|| {
            panic!("World3D.dll RVA 0x4477: the data {data:#x} of {shown} is not mapped")
        });
        let (phases, animations) = (counts & 0xffff, counts >> 16);
        if animations >= 0x14 {
            panic!("World3D.dll RVA 0x44ce: Too many animations for material. ({shown})");
        }
        assert!(
            phases as usize == row.phases.len(),
            "World3D.dll RVA 0x4494: {shown} has {phases} phases at its data, the prepared \
             material {}",
            row.phases.len()
        );
        self.wear_counters.material_misses += 1;
        let mut textures = Vec::with_capacity(row.phases.len());
        for name in &row.phases {
            // 0x4985..0x49a0: an empty name stores -1 to +0x44 (and +0x48).
            textures.push(if name[0] == 0 {
                u32::MAX
            } else {
                // 0x499b
                self.texture_4b10(renderer, name, edx)?
            });
        }
        self.material_cache[j as usize].phases = textures;
        Ok(j)
    }

    // World3D.dll RVA 0x3f80 (MatManager vtable 0x100209e4 slot +0x1c),
    // caller stand-in, not a port: the rows of one wear set, 0x409a..0x42e3
    // (the first part of 0x3f80 is [`Self::parse_wear_3f80`]). Per material
    // row 0x4310 @0x4148 with the row's name (0x40e4..0x4144: the text after
    // the row's number and blanks up to the byte before '\n', the '\r' cut
    // @0x4144), its result the first word of the row's pair; then per
    // LIGHTMAPS row 0x4cb0 @0x42c6 with EDX = 0x200000. So inside one wear
    // every material row, each miss creating its phases' textures in phase
    // order, comes before every lightmap row.
    // The row names come from fparkan-material's wear parse, which drops
    // '\r' and blanks; 0x3f80 keeps every byte but the one before '\n', so
    // a name with a byte <= 0x20 is an explicit error.
    // Not made: sscanf of the counts and row numbers (a count <= 0 is the
    // error box @0x3fbd: an explicit error), malloc of the pair array
    // @0x40aa and its second words ([0x10032a38], the clock), the wear
    // count of the MatManager object, and for the object wears the
    // 0x3b10 calls on the wear's own library (open, find, data, Release).
    pub(super) fn wear_rows_3f80(
        &mut self,
        renderer: &mut impl NgiCalls,
        request: &mut WearRequest,
    ) -> Result<(), String> {
        // 0x3f96..0x3fbd
        assert!(
            !request.rows.is_empty(),
            "World3D.dll RVA 0x3fbd: a wear without material rows (the error box and -1) is not \
             modelled"
        );
        self.wear_counters.wears += 1;
        // 0x40e4..0x4172
        for row in &request.rows {
            assert!(
                !row.name.is_empty() && row.name.iter().all(|&b| b > 0x20),
                "World3D.dll RVA 0x4144: the material row {:?} has a byte <= 0x20 that 0x3f80 \
                 keeps",
                String::from_utf8_lossy(&row.name)
            );
            self.wear_counters.rows += 1;
            // 0x4148
            let index = self.material_4310(renderer, row)?;
            request.material_cache.push(index);
        }
        // 0x417e..0x42e3
        for name in &request.lightmaps {
            assert!(
                !name.is_empty() && name.iter().all(|&b| b > 0x20),
                "World3D.dll RVA 0x42bd: the lightmap row {:?} has a byte <= 0x20 that 0x3f80 \
                 keeps",
                String::from_utf8_lossy(name)
            );
            // 0x42c6
            let index = self.lightmap_4cb0(renderer, name, LIGHTMAP_FLAGS)?;
            self.wear_counters.lightmap_calls += 1;
            // A miss takes an entry of 0 references and leaves it at 1; a
            // hit finds 1 or more and leaves 2 or more.
            if self.lightmap_cache[index as usize][LIGHTMAP_REFS] == 1 {
                self.wear_counters.lightmaps_created += 1;
            }
            request.lightmap_cache.push(index);
        }
        Ok(())
    }

    // World3D.dll RVA 0x2ed0 (ledger `none`), caller stand-in, not a port.
    // cdecl (the Material cache index). References <= 0 (0x2eeb) is the
    // error box "Material already unloaded." @0x2ef3: an explicit error.
    // The references are counted down @0x2efe; at 0 (0x2f07): for each
    // phase with a Textures cache index t >= 0 (0x2f5b..0x2f86) the
    // texture's references are counted down when > 0 (0x2f6d..0x2f72) and,
    // when they are 0 then, its time stamp becomes the clock [0x10032a38]
    // (@0x2f80): no Release is made here, the texture stays cached until
    // the sweep of stdCalculateGame or stdCloseGame's loop; then the index
    // becomes -1 (@0x2fa5), the phase and animation counts 0, and the
    // count [0x107951c8] shrinks by one when the entry is the last
    // (0x2faf..0x2fc4). Not made: the frees of the animation blocks
    // (0x2f21..0x2f3e) and of the phases @0x2f93.
    // `now` is [0x10032a38] (GameTime::game_ms). The port releases no
    // material manager during play (the original releases e.g. projectile
    // instance wears), so these stamps are made only at shutdown.
    pub(super) fn material_release_2ed0(&mut self, index: u32, now: u32) {
        let entry = &mut self.material_cache[index as usize];
        // 0x2ee9..0x2ef3
        if entry.refs as i32 <= 0 {
            panic!("World3D.dll RVA 0x2ef3: Material already unloaded. (entry {index})");
        }
        // 0x2efe..0x2f07
        entry.refs -= 1;
        if entry.refs != 0 {
            return;
        }
        // 0x2f40..0x2f86
        for t in std::mem::take(&mut entry.phases) {
            // 0x2f5d
            if (t as i32) < 0 {
                continue;
            }
            let texture = &mut self.texture_cache[t as usize];
            // 0x2f6d..0x2f72
            if texture[REFS] as i32 > 0 {
                texture[REFS] -= 1;
            }
            // 0x2f78..0x2f80
            if texture[REFS] == 0 {
                texture[STAMP] = now;
            }
        }
        // 0x2fa5..0x2fc4
        self.material_cache[index as usize].idx = u32::MAX;
        if index == self.material_count.wrapping_sub(1) {
            self.material_count -= 1;
        }
    }

    // World3D.dll MatManager slot +0x0c RVA 0x31f0 and slot +0x14 RVA 0x3680
    // (ledger `ported` on fparkan-material's sample_material_phase /
    // sample_material_normalized_phase), caller stand-in, not a port. It
    // makes only the texture word +0x48 of the phase block they fill (the
    // static blocks 0x1013b300 / 0x1013eab0) for phase `phase` of the
    // Material cache entry `material`: [0x1014e914 + phase.+0x44 * 0x14],
    // the Textures cache entry's texture (@0x3525 / @0x3626 / @0x393d /
    // @0x3a3c), or 0 when phase.+0x44 < 0 (@0x3533 / @0x3635 / @0x394c /
    // @0x3a4b). The word is the current key's phase, never blended. Not
    // made: the time ([0x10032a38] - the pair stamp, or 0x3680's argument),
    // the key search and the interpolation of the other words
    // (fparkan-material's sample_material_phase), mode 3's `rand %
    // duration` written into the pair stamp on every call, the base
    // animation index the caller passes (Terrain [obj+0xcbc]), and the page
    // word +0x4c.
    pub(super) fn phase_texture_31f0(&self, material: u32, phase: usize) -> u32 {
        let entry = &self.material_cache[material as usize];
        let t = *entry.phases.get(phase).unwrap_or_else(|| {
            panic!(
                "World3D.dll RVA 0x31f0: phase {phase} of Material cache entry {material} is past \
                 its {} phases",
                entry.phases.len()
            )
        });
        if (t as i32) < 0 {
            0
        } else {
            self.texture_cache[t as usize][OBJ]
        }
    }

    // FParkan glue, not an original function: the live Material cache entry
    // of a loaded row name (0x4310 answers a repeated name with a hit on the
    // same entry, so the name finds the entry).
    fn cached_material(
        &self,
        materials: &HashMap<Vec<u8>, u32>,
        name: &[u8],
    ) -> Result<u32, String> {
        materials
            .get(&name.to_ascii_uppercase())
            .copied()
            .filter(|&index| {
                let entry = &self.material_cache[index as usize];
                entry.refs != 0 && entry.idx != u32::MAX
            })
            .ok_or_else(|| {
                format!(
                    "World3D.dll RVA 0x31f0: the material {} of a scene binding is not in the \
                     Material cache (no loaded wear has it)",
                    String::from_utf8_lossy(name)
                )
            })
    }

    // FParkan glue, not an original function: the material managers of the
    // requests, in order. Managers continue across load passes, except
    // projectile types. Effect sets are rows of their object's manager.
    // A text-file set (land1.wea, land2.wea, sky.wea): the first set of a
    // manager is Terrain's LoadMatManager call (0xed6c for land1, 0x416c4 for
    // sky; [`Self::load_mat_manager_2aa0`] with res NULL, which counts the
    // manager @0x2b28), a further set the landscape's slot +0x18 call
    // @0xed80 for land2 ([`Self::load_wear_3b10`], no count).
    // A library set (objects, projectile types): LoadMatManager 0x2aa0's
    // count increment @0x2b28 for the first set of a manager (its other
    // calls are not made for object wears: the palettes run once with the
    // first manager, CShade's; the wear's library calls of 0x3b10 are not
    // made), then the rows through 0x3f80 ([`Self::wear_rows_3f80`]).
    // The object requests are the port's scene, not the original's order:
    // the scene builds its objects in mission-file order (the original makes
    // the buildings first), and it also builds the reserve units and the
    // projectile types that the original loads only when they appear during
    // play, so the cache indices after the land and sky sets differ from
    // the original's and textures of objects that never appear are created.
    pub(super) fn load_wear_requests(
        &mut self,
        renderer: &mut impl NgiCalls,
        requests: Vec<WearRequest>,
    ) -> Result<(), String> {
        let first = self.wear_managers.len();
        for mut request in requests {
            let from = if matches!(request.manager, WearManager::Projectile(_)) {
                first
            } else {
                0
            };
            let slot = (from..self.wear_managers.len())
                .rev()
                .find(|&k| self.wear_managers[k] == request.manager);
            let opens = slot.is_none();
            if opens && request.source == WearSource::Effect {
                return Err(format!("Effect.dll RVA 0x6400: an effect set for {:?} before the manager's first wear set (World3D 0x2aa0 was not called)", request.manager));
            }
            let slot = slot.unwrap_or_else(|| {
                self.wear_managers.push(request.manager);
                self.wear_sets.push(Vec::new());
                self.wear_sets.len() - 1
            });
            let set = self.wear_sets[slot].len();
            match request.source.clone() {
                WearSource::Library => {
                    if opens {
                        // 0x2b22..0x2b28
                        self.material_refs = self.material_refs.wrapping_add(1);
                    }
                    self.wear_rows_3f80(renderer, &mut request)?;
                }
                WearSource::File { name } => {
                    if opens {
                        // Terrain 0xed6c / 0x416c4
                        self.load_mat_manager_2aa0(renderer, 0, 0, &mut request)?;
                    } else {
                        // Terrain 0xed80
                        self.load_wear_3b10(renderer, 0, 0, &mut request, set)?;
                    }
                    self.wear_counters.file_wears += 1;
                    eprintln!(
                        "ngi32_coverage world3d_wear_file name={} manager={:?} set={set} rows={} \
                         refs={}",
                        String::from_utf8_lossy(&name),
                        request.manager,
                        request.rows.len(),
                        self.material_refs
                    );
                }
                WearSource::Effect => {
                    self.wear_rows_3f80(renderer, &mut request)?;
                    self.wear_counters.effect_sets += 1;
                    eprintln!(
                        "ngi32_coverage world3d_effect_set manager={:?} set={set} name={}",
                        request.manager,
                        String::from_utf8_lossy(&request.rows[0].name)
                    );
                }
            }
            self.wear_sets[slot].push(request);
        }
        Ok(())
    }

    // FParkan glue, not an original function: the requests' wear sets
    // ([`Self::load_wear_requests`]), then the textures of the scene
    // materials, in one adapter call:
    // - slot 0 of each phase material (every variant) of each binding with a
    //   `world3d_material`: the phase's texture word of 0x31f0's block
    //   ([`Self::phase_texture_31f0`]); an untextured phase is left as it
    //   is;
    // - slots 1..3 of the phase materials of each binding with stage
    //   textures (the terrain's detail, overlay and overlay detail, the
    //   nebula's stars): the stage row's texture words of every phase are
    //   kept in the binding for the per-frame rebind, and each material's
    //   slots get the words of the stage phases its binding last applied
    //   (phase 0 when none was applied yet); a word 0 is an explicit error
    //   (World3D 0x3533: the original hands NULL to renderer +0x78, which is
    //   not made);
    // - slot 0 of each phase material of the effect slot bindings;
    // - slot 1 of each lightmap material: its lightmap row's texture
    //   (MatManager slot +0x20 = 0x31a0).
    // `bindings` are the binding vectors to bind (the scene's and the
    // environment's; for a later pass only its new bindings).
    // For each bound phase the UV record the draw would read through
    // texture slot +0x14 (Ngi32 0x101c0) after selecting the phase's page
    // (0x101d0) is compared with the transform fparkan-assets'
    // `page_uv_transform` gave the scene material: the record's dwords U,
    // dU, V, dV at [texture + 0x24] + page * 0x20 + 0x30 against [U, V, dU,
    // dV]. The record is read without 0x101d0, so the texture's selected
    // record stays as 0xfb30 left it.
    pub(crate) fn load_wears(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        requests: Vec<WearRequest>,
        bindings: &mut [&mut [MaterialAnimationBinding]],
        effect_slots: Vec<EffectSlotBinding>,
    ) -> Result<(), String> {
        self.wear_counters = WearCounters::default();
        let first: Vec<_> = self.wear_sets.iter().map(Vec::len).collect();
        self.load_wear_requests(renderer, requests)?;
        // The live Material cache entry of each loaded row name.
        let mut materials = HashMap::new();
        for request in self.wear_sets.iter().flatten() {
            for (row, &index) in request.rows.iter().zip(&request.material_cache) {
                materials.insert(row.name.to_ascii_uppercase(), index);
            }
        }
        let mut slots = Vec::new();
        let (mut bound, mut page_checks, mut stage_slots) = (0, 0, 0);
        for binding in bindings.iter_mut().flat_map(|set| set.iter_mut()) {
            if let Some(name) = binding.world3d_material.as_ref() {
                let shown = String::from_utf8_lossy(name).into_owned();
                let index = self.cached_material(&materials, name)?;
                let phases = self.material_cache[index as usize].phases.len();
                let document = &binding.base.document;
                assert!(
                    phases == document.phases.len()
                        && binding.base.phase_uv_transforms.len() == document.phases.len(),
                    "World3D.dll RVA 0x31f0: the material {shown} has {phases} cached phases, its \
                     binding {}",
                    document.phases.len()
                );
                for p in 0..phases {
                    let texture = self.phase_texture_31f0(index, p);
                    if texture == 0 {
                        continue;
                    }
                    if uv_record_101c0(
                        renderer,
                        texture,
                        &binding.base.document,
                        &binding.base.phase_uv_transforms,
                        p,
                        &shown,
                    ) {
                        page_checks += 1;
                    }
                    for variant in &binding.variants {
                        assert!(
                            variant.phase_material_indices.len() == phases,
                            "World3D.dll RVA 0x31f0: a variant of {shown} has {} phase materials \
                             for {phases} phases",
                            variant.phase_material_indices.len()
                        );
                        slots.push((variant.phase_material_indices[p], 0, texture));
                        bound += 1;
                    }
                }
            }
            let MaterialAnimationBinding {
                variants,
                detail,
                overlay,
                overlay_detail,
                stage_textures: Some(stage_textures),
                ..
            } = binding
            else {
                continue;
            };
            let documents = [detail.as_ref(), overlay.as_ref(), overlay_detail.as_ref()];
            let stages = [
                &mut stage_textures.detail,
                &mut stage_textures.overlay,
                &mut stage_textures.overlay_detail,
            ];
            for (stage, phase_binding) in stages.into_iter().zip(documents) {
                let Some(stage) = stage else {
                    continue;
                };
                let shown = String::from_utf8_lossy(&stage.material).into_owned();
                let phase_binding = phase_binding.ok_or_else(|| {
                    format!("the stage textures of {shown} have no MAT0 phase binding")
                })?;
                let index = self.cached_material(&materials, &stage.material)?;
                let phases = self.material_cache[index as usize].phases.len();
                assert!(
                    phases == phase_binding.document.phases.len()
                        && phase_binding.phase_uv_transforms.len() == phases,
                    "World3D.dll RVA 0x31f0: the stage material {shown} has {phases} cached \
                     phases, its binding {}",
                    phase_binding.document.phases.len()
                );
                stage.textures = (0..phases)
                    .map(|p| self.phase_texture_31f0(index, p))
                    .collect();
                for (p, &texture) in stage.textures.iter().enumerate() {
                    if texture != 0
                        && uv_record_101c0(
                            renderer,
                            texture,
                            &phase_binding.document,
                            &phase_binding.phase_uv_transforms,
                            p,
                            &shown,
                        )
                    {
                        page_checks += 1;
                    }
                }
            }
            for variant in variants.iter() {
                for &material in &variant.phase_material_indices {
                    let phases = stage_textures
                        .applied_material_phases
                        .get(&material)
                        .copied()
                        .unwrap_or([0; 3]);
                    let stages = [
                        &stage_textures.detail,
                        &stage_textures.overlay,
                        &stage_textures.overlay_detail,
                    ];
                    for (s, stage) in stages.into_iter().enumerate() {
                        if let Some(stage) = stage {
                            slots.push((material, s + 1, stage.word_31f0(phases[s])?));
                            stage_slots += 1;
                        }
                    }
                }
            }
        }
        let mut bound_effect_slots = 0;
        for slot in effect_slots {
            let shown = String::from_utf8_lossy(&slot.name);
            let index = self.cached_material(&materials, &slot.name)?;
            let phases = self.material_cache[index as usize].phases.len();
            assert!(
                phases == slot.document.phases.len()
                    && phases == slot.phase_material_indices.len()
                    && phases == slot.phase_uv_transforms.len(),
                "World3D.dll RVA 0x31f0: {shown} has {phases} cached phases, incompatible effect binding"
            );
            for p in 0..phases {
                let texture = self.phase_texture_31f0(index, p);
                if texture == 0 {
                    continue;
                }
                if uv_record_101c0(
                    renderer,
                    texture,
                    &slot.document,
                    &slot.phase_uv_transforms,
                    p,
                    &shown,
                ) {
                    page_checks += 1;
                }
                slots.push((slot.phase_material_indices[p], 0, texture));
                bound_effect_slots += 1;
            }
        }
        // The lightmap rows of the requests of this pass (S3): 0x31a0's
        // stage-1 texture, table[this+0x240[w][j]].obj.
        let mut lightmap_slots = 0;
        for request in self
            .wear_sets
            .iter()
            .enumerate()
            .flat_map(|(slot, sets)| &sets[first.get(slot).copied().unwrap_or(0)..])
        {
            for &(material, row) in &request.lightmap_bindings {
                let i = request.lightmap_cache[row];
                assert!(
                    i >= 0,
                    "World3D.dll RVA 0x31a0: wear lightmap row {row} has no cache entry"
                );
                slots.push((material, 1, self.lightmap_cache[i as usize][LIGHTMAP_OBJ]));
                lightmap_slots += 1;
            }
        }
        renderer
            .bind_ngi_textures(&slots)
            .map_err(|error| error.to_string())?;
        let counters = self.wear_counters;
        eprintln!(
            "ngi32_coverage world3d_textures wears={} file_wears={} rows={} material_misses={} \
             material_hits={} created={} texture_hits={} bound_slots={bound} \
             stage_slots={stage_slots} page_checks={page_checks} vk_images={} technique6={} \
             option={} effect_sets={} effect_slots={bound_effect_slots}",
            counters.wears,
            counters.file_wears,
            counters.rows,
            counters.material_misses,
            counters.material_hits,
            counters.created,
            counters.texture_hits,
            renderer.ngi_image_count(),
            self.technique6_107951ac,
            self.option_100234e8,
            counters.effect_sets
        );
        eprintln!(
            "ngi32_coverage world3d_lightmaps calls={} created={} bound_slots={lightmap_slots} \
             vk_images={}",
            counters.lightmap_calls,
            counters.lightmaps_created,
            renderer.ngi_image_count()
        );
        Ok(())
    }

    // FParkan glue, not an original function: the material managers'
    // Releases (World3D 0x2d10, [`Self::mat_manager_release_2d10`]) in
    // reverse creation order, as the AniMesh destructors make them after
    // the game loop and before stdCloseGame (objects are destroyed in the
    // reverse of their creation), then CSky's (Terrain 0x41aa0 @0x41c60)
    // and the landscape's (Terrain 0xfff0 @0x1009d), which were created
    // before the objects. `now` is 0x2ed0's [0x10032a38] (GameTime::game_ms).
    pub(crate) fn release_wears_2d10(
        &mut self,
        renderer: &mut impl NgiCalls,
        now: u32,
    ) -> Result<(), String> {
        self.wear_managers.clear();
        for sets in std::mem::take(&mut self.wear_sets).into_iter().rev() {
            self.mat_manager_release_2d10(renderer, &sets, now)?;
        }
        Ok(())
    }

    // FParkan glue, not an original function: the rows of the wear `wear`
    // of the resource library `archive` as World3D 0x3f80 and 0x4310 read
    // them, through fparkan-material (the wear text, then each row's MAT0
    // of Material.lib). Used for system.rlb shade.wea, whose manager the
    // scene does not build.
    pub(super) fn vfs_wear_request(
        &self,
        archive: &[u8],
        wear: &[u8],
        manager: WearManager,
    ) -> Result<WearRequest, String> {
        let shown = format!(
            "{} {}",
            String::from_utf8_lossy(archive),
            String::from_utf8_lossy(wear)
        );
        let repository = CachedResourceRepository::new(Arc::clone(&self.vfs));
        let library = repository
            .open_archive(&archive_path(archive).map_err(|error| error.to_string())?)
            .map_err(|error| format!("{shown}: {error}"))?;
        let entry = repository
            .find(library, &resource_name(wear))
            .map_err(|error| format!("{shown}: {error}"))?
            .ok_or_else(|| format!("{shown}: the wear is missing"))?;
        let bytes = repository
            .read(entry)
            .map_err(|error| format!("{shown}: {error}"))?;
        let table = fparkan_material::decode_wear(bytes.as_slice())
            .map_err(|error| format!("{shown}: {error}"))?;
        let rows = (0..table.entries.len())
            .map(|index| {
                let material =
                    fparkan_material::resolve_material(&repository, &table, index as u16)
                        .map_err(|error| format!("{shown} row {index}: {error}"))?;
                Ok(WearRow {
                    name: table.entries[index].material.0.clone(),
                    attr: material.attr1,
                    phases: material
                        .document
                        .phases
                        .iter()
                        .map(|phase| phase.texture_raw)
                        .collect(),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let lightmaps = table
            .lightmaps
            .iter()
            .map(|lightmap| lightmap.lightmap.0.clone())
            .collect();
        Ok(WearRequest::new(manager, rows, lightmaps, Vec::new()))
    }
}

/// The texture words of one stage row of a binding (the terrain's detail,
/// overlay or overlay detail row, the nebula's stars row): what World3D
/// 0x31f0 puts into the phase block's word +0x48 for each phase of the
/// row ([`World3dSystem::phase_texture_31f0`]), filled by
/// [`World3dSystem::load_wears`].
#[derive(Clone, Debug)]
pub(crate) struct StageTextures {
    /// The stage row's material name.
    pub material: Vec<u8>,
    /// Per phase the texture word; empty until the wears are loaded.
    pub textures: Vec<u32>,
}

impl StageTextures {
    pub(crate) fn new(material: Vec<u8>) -> Self {
        Self {
            material,
            textures: Vec::new(),
        }
    }

    /// The texture word of phase `phase`. A word 0 (a phase without a
    /// texture, 0x31f0 @0x3533) is an explicit error: the original hands
    /// NULL to renderer +0x78 through the primitive, which is not made.
    pub(crate) fn word_31f0(&self, phase: usize) -> Result<u32, String> {
        let shown = String::from_utf8_lossy(&self.material);
        match self.textures.get(phase) {
            Some(0) => Err(format!(
                "World3D.dll RVA 0x3533: phase {phase} of the stage material {shown} has no texture; \
                 renderer +0x78 with NULL is not made"
            )),
            Some(&texture) => Ok(texture),
            None => Err(format!(
                "World3D.dll RVA 0x31f0: phase {phase} of the stage material {shown} is past its \
                 {} loaded texture words",
                self.textures.len()
            )),
        }
    }
}

// Ngi32.dll RVA 0x101c0 on the record 0x101d0 would select, FParkan
// check, not a port: the UV record U, dU, V, dV of texture `texture` for
// phase `p`'s page (the phase's parameter 17) at [texture + 0x24] + page *
// 0x20 + 0x30 must be the scene transform [U, V, dU, dV] of `binding`.
// Returns whether the texture has Page records.
fn uv_record_101c0(
    renderer: &VulkanSmokeRenderer,
    texture: u32,
    document: &Mat0Document,
    phase_uv_transforms: &[[f32; 4]],
    p: usize,
    shown: &str,
) -> bool {
    let page = i32::from(document.phases[p].parameters[17] as i8);
    let word = |address: u32| {
        renderer.ngi_word(address).unwrap_or_else(|| {
            panic!(
                "Ngi32.dll RVA 0x101c0: the word {address:#x} of texture {texture:#x} ({shown} \
                 phase {p}) is not mapped"
            )
        })
    };
    let pages = word(texture.wrapping_add(0x28)) as i32;
    assert!(
        (-1..pages).contains(&page),
        "Ngi32.dll RVA 0x101d0: page {page} of {shown} phase {p} is outside the {pages} Page \
         records of texture {texture:#x}"
    );
    let record = word(texture.wrapping_add(0x24))
        .wrapping_add((page as u32) << 5)
        .wrapping_add(0x30);
    let heap = [0, 8, 4, 12].map(|offset| word(record.wrapping_add(offset)));
    let scene = phase_uv_transforms[p].map(f32::to_bits);
    assert!(
        heap == scene,
        "Ngi32.dll RVA 0x101c0: the UV record {heap:08x?} of texture {texture:#x} page {page} \
         ({shown} phase {p}) is not the scene material's {scene:08x?}"
    );
    pages > 0
}
