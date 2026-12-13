//! World3D.dll lightmaps of the building wears: the 100-entry cache of
//! 0x4cb0 (.data 0x10029c98, entries of five dwords) whose misses make an
//! Ngi32 texture through renderer slot +0x38 (0x7e10) on the LightMap.lib
//! entry, and the lightmap loop of the material manager's Release 0x2d10.
//!
//! In the original a building's wear (fortif.rlb) ends with
//! `LIGHTMAPS\r\n1\r\n0 fr_x_yyy_00.0\r\n`; AniMesh 0x2ff0 @0x329a loads it
//! through LoadMatManager 0x2aa0 and 0x3b10 into 0x3f80, which calls 0x4cb0
//! @0x42c6 per row with EDX = 0x200000. FParkan builds its object batches
//! before the renderer exists, so the rows are collected with the scene
//! ([`WearLightmapRequest`]) and loaded once World3D 0x134d0 has run.

use std::sync::Arc;

use fparkan_render_vulkan::VulkanSmokeRenderer;

use super::World3dSystem;

/// The stack local [ESP+0x14] of World3D 0x3f80 that holds the lightmap
/// name 0x4cb0 gets in ECX. World3D's stack is not modelled: the name is
/// mapped as module memory for the one find; find 0x11e60 does not keep
/// the pointer, so its value is not observable.
const WEAR_NAME_LOCAL: u32 = 0x0019_e000;
/// EDX of 0x3f80's call of 0x4cb0 @0x42c6: the texture stage bit 21.
const LIGHTMAP_FLAGS: u32 = 0x20_0000;
/// The flag 0x4cb0 ORs into the texture flags (0x4dcd..0x4de9): `src` is
/// the data itself.
const RAW_DATA_FLAG: u32 = 0x40_0000;
/// The entries of the palette table 0x1013da58 that 0x2b40 fills ('A'..'Z'
/// times "", "0".."9").
const PALETTE_ENTRIES: i32 = 286;
/// The entries of the cache table 0x10029c98..0x1002a468.
const CACHE_ENTRIES: u32 = 100;
/// The words of a cache entry.
pub(super) const IDX: usize = 0;
const OBJ: usize = 1;
pub(super) const REFS: usize = 2;
pub(super) const WORD_0C: usize = 3;
pub(super) const FLAGS: usize = 4;

/// The LIGHTMAPS rows of one object component's wear, as FParkan's scene
/// build collects them: the names 0x3f80 passes to 0x4cb0, the lightmap
/// materials that sample row j in slot 1 (the stage-1 texture that
/// MatManager slot +0x20 = 0x31a0 returns), and the cache index 0x4cb0
/// returned per row (0x3f80's this+0x240[w]).
pub(crate) struct WearLightmapRequest {
    names: Vec<Vec<u8>>,
    /// (scene material index, wear lightmap row).
    bindings: Vec<(usize, usize)>,
    cache: Vec<i32>,
}

impl WearLightmapRequest {
    pub(crate) fn new(names: Vec<Vec<u8>>, bindings: Vec<(usize, usize)>) -> Self {
        Self {
            names,
            bindings,
            cache: Vec::new(),
        }
    }
}

impl World3dSystem {
    // World3D.dll RVA 0x4cb0 (ledger `none`), caller stand-in, not a port.
    // __fastcall (ECX the lightmap name, EDX `flags`), plain RET; returns
    // the cache index or -1. Every branch, in instruction order: the find
    // on LightMap.lib [0x10133468] @0x4cc6 (vtable read @0x4cbd); a missing
    // name's error box FUN_100028e0 @0x4ce7 (non-fatal in the original,
    // which returns -1: an explicit error here); the entry size @0x4d03
    // (vtable read @0x4d01), made on hits too; the lookup 0x4d06..0x4d23 of
    // the entry index among the first [0x107951c4] entries, whose hit
    // (0x4d3c) clears +0xc, counts refs up and returns the index; the scan
    // for '.' 0x4d25..0x4d3a with the "Bad texture name." box @0x4d63 for
    // k > 0x10; the palette index 0x4d76..0x4d9a; the free-slot search
    // 0x4d9d..0x4dc7 (refs 0 and +0xc 0, else the count grows); the stores
    // 0x4dcd..0x4de9 (flags = size | EDX | 0x400000, idx, +0x10 = EDX); the
    // palette 0x4def..0x4e0b (0 for a negative index, else 0x1013da58[pi]);
    // the data @0x4e19 (vtable read @0x4e16); renderer slot +0x38 @0x4e24;
    // the stores 0x4e27..0x4e3a. Explicit errors where the original reads or
    // writes past its data: a scan past the name's NUL, name[k+1] = NUL
    // (name[k+2] is read), toupper of a byte >= 0x80, pi >= 286 (past the
    // palette table) and a free slot j >= 100 (original bug: writes past the
    // table into .data 0x1002a468.., among them Material.lib's word).
    // Called once per building instance, in object order, as AniMesh's
    // LoadMatManager (AniMesh +0x329f) -> 0x3b10 -> 0x3f80 @0x42c6 does
    // (capture-20261213-220617: plant new, plant hit, gener new, gener hit).
    // In the port: one call per FParkan object component whose wear has
    // lightmaps, in FParkan's object build order, all after 0x134d0. The heap order differs from the original's, which interleaves
    // the lightmaps with the diffuse textures' slot +0x38 calls (0x4b10)
    // while AniMesh loads each building.
    pub(super) fn lightmap_4cb0(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        name: &[u8],
        flags: u32,
    ) -> Result<i32, String> {
        let shown = String::from_utf8_lossy(name);
        // 0x4cb0..0x4cc6: lib->vtbl[+0x0c](lib, name), the name in 0x3f80's
        // stack local.
        let mut local = name.to_vec();
        local.push(0);
        renderer
            .ngi_map_module(WEAR_NAME_LOCAL, Arc::from(local.as_slice()))
            .map_err(|error| error.to_string())?;
        let found =
            renderer.ngi_library_find_0c(self.lightmaps, WEAR_NAME_LOCAL, "World3D.dll RVA 0x4cbd");
        renderer
            .ngi_unmap_module(WEAR_NAME_LOCAL)
            .map_err(|error| error.to_string())?;
        let index = found.map_err(|error| error.to_string())? as i32;
        // 0x4ccd: JGE past the sprintf @0x4cdc and the error box @0x4ce7.
        if index < 0 {
            panic!("World3D.dll RVA 0x4ce7: LightMap {shown} not found.");
        }
        // 0x4cfa..0x4d03: lib->vtbl[+0x10](lib, index), kept in EBP.
        let size = renderer
            .ngi_library_size_10(self.lightmaps, index as u32, "World3D.dll RVA 0x4d01")
            .map_err(|error| error.to_string())?;
        // 0x4d06..0x4d23
        for i in 0..self.lightmap_count {
            let entry = &mut self.lightmap_cache[i as usize];
            if entry[IDX] as i32 == index {
                // 0x4d3c..0x4d52
                entry[WORD_0C] = 0;
                entry[REFS] = entry[REFS].wrapping_add(1);
                let texture = entry[OBJ];
                eprintln!(
                    "ngi32_coverage world3d_lightmap name={shown} entry={index} cache={i} hit=1 \
                     refs={} texture=0x{texture:08x} surface=0x{:08x} \
                     texture_list_3a48c=0x{:08x}",
                    entry[REFS],
                    renderer.ngi_word(texture.wrapping_add(0x34)).unwrap_or(0),
                    renderer.ngi_texture_list().unwrap_or(0)
                );
                return Ok(i as i32);
            }
        }
        // 0x4d25..0x4d3a: k = 0; while name[k] != '.': k += 1. The scan does
        // not stop at the NUL.
        let Some(k) = name.iter().position(|&b| b == b'.') else {
            if name.len() > 0x10 {
                panic!(
                    "World3D.dll RVA 0x4d63: Bad texture name. ({shown} has no '.' in 17 bytes)"
                );
            }
            panic!(
                "World3D.dll RVA 0x4d63: Bad texture name. ({shown} has no '.'; the scan \
                 0x4d25..0x4d3a reads past its NUL)"
            );
        };
        // 0x4d3a: JLE past the error box "Bad texture name." @0x4d63.
        if k > 0x10 {
            panic!("World3D.dll RVA 0x4d63: Bad texture name. ({shown})");
        }
        // 0x4d76..0x4d9a: pi = (name[k+2] != 0 ? (int8)name[k+2] - 0x2f :
        // 0) + 11 * (toupper((int8)name[k+1]) - 0x41).
        let Some(&first) = name.get(k + 1) else {
            panic!(
                "World3D.dll RVA 0x4d76: the lightmap name {shown} ends at its '.'; name[k+2] \
                 is read past the NUL"
            );
        };
        assert!(
            first < 0x80,
            "World3D.dll RVA 0x4d76: toupper (CRT 0x17693) of the negative char {first:#x} of \
             {shown} is not modelled"
        );
        let second = name
            .get(k + 2)
            .map_or(0, |&b| i32::from(b as i8).wrapping_sub(0x2f));
        let palette_index =
            second.wrapping_add(11 * (i32::from(first.to_ascii_uppercase()) - 0x41));
        // 0x4d9d..0x4dc7
        let mut j = 0;
        while j < self.lightmap_count {
            let entry = &self.lightmap_cache[j as usize];
            if entry[REFS] == 0 && entry[WORD_0C] == 0 {
                break;
            }
            j += 1;
        }
        assert!(
            j < CACHE_ENTRIES,
            "World3D.dll RVA 0x4de1: the free lightmap slot {j} is past the table's 100 entries \
             (original bug: the stores overwrite .data 0x1002a468..)"
        );
        if j == self.lightmap_count {
            self.lightmap_count += 1;
        }
        // 0x4dcd..0x4de9
        let texture_flags = size | flags | RAW_DATA_FLAG;
        let entry = &mut self.lightmap_cache[j as usize];
        entry[IDX] = index as u32;
        entry[FLAGS] = flags;
        // 0x4def..0x4e0b
        let palette = if palette_index < 0 {
            0
        } else {
            assert!(
                palette_index < PALETTE_ENTRIES,
                "World3D.dll RVA 0x4e03: the palette index {palette_index} of {shown} reads past \
                 the 286 entries of 0x1013da58"
            );
            // Every entry 0x2b40 makes is 0 on GOG (Palettes.lib is empty).
            assert!(
                self.palette_count == PALETTE_ENTRIES as u32,
                "World3D.dll RVA 0x4e03: the palette table holds {} entries, not 0x2b40's 286",
                self.palette_count
            );
            0
        };
        // 0x4e0e..0x4e19: lib->vtbl[+0x18](lib, index, 1).
        let data = renderer
            .ngi_library_data_18(self.lightmaps, index as u32, 1, "World3D.dll RVA 0x4e16")
            .map_err(|error| error.to_string())?;
        // 0x4e1c..0x4e24: renderer->vtbl[+0x38](renderer, data, flags, palette).
        let texture = renderer
            .ngi_create_texture_38(data, texture_flags, palette)
            .map_err(|error| error.to_string())?;
        // 0x4e27..0x4e3a
        let entry = &mut self.lightmap_cache[j as usize];
        entry[OBJ] = texture;
        entry[REFS] = entry[REFS].wrapping_add(1);
        eprintln!(
            "ngi32_coverage world3d_lightmap name={shown} entry={index} cache={j} hit=0 refs={} \
             flags=0x{texture_flags:08x} palette=0x{palette:08x} data=0x{data:08x} \
             texture=0x{texture:08x} surface=0x{:08x} texture_list_3a48c=0x{:08x}",
            entry[REFS],
            renderer.ngi_word(texture.wrapping_add(0x34)).unwrap_or(0),
            renderer.ngi_texture_list().unwrap_or(0)
        );
        Ok(j as i32)
    }

    // World3D.dll RVA 0x2d10 (MatManager Release), caller stand-in, not a
    // port: only its lightmap loop 0x2e2e..0x2e78 for one wear's cache
    // indices `indices` (this+0x240[w], this+0x358[w] entries), in order:
    // a negative index is skipped (0x2e35, JL), an entry of refs <= 0 too
    // (0x2e45, JLE); refs is counted down (0x2e4a) and at 0 (0x2e50) idx
    // becomes -1 (0x2e52), the texture's Release (slot +4 = Ngi32 0x10120,
    // vtable read @0x2e64, no NULL test, the word is not cleared) is made
    // @0x2e66, and the count [0x107951c4] shrinks by one when the entry is
    // the last (0x2e69..0x2e73). Not made: the count decrement @0x2d23 and
    // the library releases (the building material managers are not counted
    // in the port), the material arrays, free @0x2e86 and operator delete
    // @0x2eaf. In the original the loop runs from each building's AniMesh
    // destructor (AniMesh +0x122c) after the game loop and before
    // stdCloseGame, in reverse object order (capture-20261213-220617: gener's
    // Release before plant's); the port runs it for every wear at shutdown in
    // reverse creation order.
    pub(super) fn release_wear_lightmaps_2d10(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        indices: &[i32],
    ) -> Result<(), String> {
        for &i in indices {
            // 0x2e35
            if i < 0 {
                continue;
            }
            let entry = &mut self.lightmap_cache[i as usize];
            // 0x2e45
            if entry[REFS] as i32 <= 0 {
                continue;
            }
            // 0x2e4a
            entry[REFS] = entry[REFS].wrapping_sub(1);
            let (texture, refs) = (entry[OBJ], entry[REFS]);
            // 0x2e50
            if refs == 0 {
                // 0x2e52
                entry[IDX] = u32::MAX;
                // 0x2e5c..0x2e66: obj->vtbl[+4](obj)
                renderer
                    .ngi_texture_release_04(texture, "World3D.dll RVA 0x2e64")
                    .map_err(|error| error.to_string())?;
                // 0x2e69..0x2e73
                if i as u32 == self.lightmap_count.wrapping_sub(1) {
                    self.lightmap_count -= 1;
                }
            }
            eprintln!(
                "ngi32_coverage world3d_lightmap_release cache={i} texture=0x{texture:08x} \
                 refs={refs} count={}",
                self.lightmap_count
            );
        }
        Ok(())
    }

    // FParkan glue, not an original function: the rows of each object
    // component's wear, as World3D 0x3f80 passes them to 0x4cb0 @0x42c6
    // with EDX = 0x200000 (the row names come from fparkan-material's wear
    // parse; 0x3f80 cuts the byte before '\n' @0x42bd and keeps every other
    // byte, the FParkan parse drops '\r' and blanks, so a name with a byte
    // <= 0x20 is an explicit error), then the texture of each bound row
    // (0x31a0: table[this+0x240[w][j]].obj) goes to slot 1 of its lightmap
    // materials. The requests are kept for the releases.
    pub(crate) fn load_lightmaps(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
        requests: Vec<WearLightmapRequest>,
    ) -> Result<(), String> {
        let (mut calls, mut created, mut bound) = (0, 0, 0);
        for mut request in requests {
            for name in &request.names {
                assert!(
                    !name.is_empty() && name.iter().all(|&b| b > 0x20),
                    "World3D.dll RVA 0x42bd: the lightmap row {:?} has a byte <= 0x20 that \
                     0x3f80 keeps",
                    String::from_utf8_lossy(name)
                );
                let i = self.lightmap_4cb0(renderer, name, LIGHTMAP_FLAGS)?;
                calls += 1;
                // A miss takes a slot of refs 0 and leaves it at 1; a hit
                // finds refs >= 1 and leaves it at 2 or more.
                if self.lightmap_cache[i as usize][REFS] == 1 {
                    created += 1;
                }
                request.cache.push(i);
            }
            for &(material, row) in &request.bindings {
                let i = request.cache[row];
                assert!(
                    i >= 0,
                    "World3D.dll RVA 0x31a0: wear lightmap row {row} has no cache entry"
                );
                renderer
                    .bind_ngi_texture(material, 1, self.lightmap_cache[i as usize][OBJ])
                    .map_err(|error| error.to_string())?;
                bound += 1;
            }
            self.wear_lightmaps.push(request);
        }
        eprintln!(
            "ngi32_coverage world3d_lightmaps calls={calls} created={created} bound_slots={bound} \
             vk_images={}",
            renderer.ngi_image_count()
        );
        Ok(())
    }

    // FParkan glue, not an original function: World3D 0x2d10's lightmap
    // loop for every loaded wear, in reverse creation order (buildings are
    // destroyed in the reverse of their creation).
    pub(crate) fn release_lightmaps(
        &mut self,
        renderer: &mut VulkanSmokeRenderer,
    ) -> Result<(), String> {
        for request in std::mem::take(&mut self.wear_lightmaps).into_iter().rev() {
            self.release_wear_lightmaps_2d10(renderer, &request.cache)?;
        }
        Ok(())
    }
}
