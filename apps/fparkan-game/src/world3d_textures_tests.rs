//! The cache logic of the World3D stand-ins 0x4310, 0x4b10, 0x2ed0 and of
//! stdCloseGame's texture loop, on libraries the test serves without a
//! renderer: NRes files answered through fparkan-nres (the functions the
//! library slots +0x0c, +0x10, +0x14 and +0x18 of Ngi32 are ported on), and
//! a renderer slot +0x38 that hands out numbered textures.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use fparkan_nres::{decode, EntryId, NresDocument, ReadProfile};
use fparkan_vfs::{DirectoryVfs, MemoryVfs, Vfs};

use super::world3d_textures::{
    MaterialEntry, WearManager, WearRequest, WearRow, WearSource, FLAGS, IDX, OBJ, REFS, STAMP,
};
use super::{NgiCalls, World3dSystem};

#[path = "world3d_textures_tests/lightmap38.rs"]
mod lightmap38;

#[test]
fn world_close_start_dispatches_to_real_vulkan_renderer() {
    let mut renderer = fparkan_render_vulkan::VulkanSmokeRenderer::for_dispatch_test();
    assert_eq!(
        NgiCalls::world3d_close_start_14396(&mut renderer),
        Err("World3D.dll RVA 0x14396: no Ngi32 state".into())
    );
}

const TEXTURES: u32 = 0x4000_0000;
const MATERIALS: u32 = 0x5000_0000;
const FIRST_TEXTURE: u32 = 0x6000_0000;

struct Library {
    /// The address of the library's view; the library handle is the same
    /// number.
    base: u32,
    bytes: Arc<[u8]>,
    document: NresDocument,
}

#[derive(Default)]
pub(crate) struct FakeNgi {
    modules: BTreeMap<u32, Arc<[u8]>>,
    libraries: Vec<Library>,
    /// (texture, src, flags, palette) of each renderer slot +0x38 call.
    created: Vec<(u32, u32, u32, u32)>,
    /// (texture, site) of each texture Release.
    pub(crate) released: Vec<(u32, String)>,
    frame_events: Vec<(&'static str, u32)>,
    queue_clock_error: Option<&'static str>,
    mode_reset_calls: usize,
    close_events: Vec<&'static str>,
    stop_error: Option<&'static str>,
    close_probe: bool,
    /// Every library call but the finds: (slot, library, index).
    calls: Vec<(u32, u32, u32)>,
    services_libraries: BTreeMap<Vec<u8>, u32>,
    services_opens: Vec<(Vec<u8>, u32)>,
    services_finds: Vec<(u32, Vec<u8>)>,
    services_renderer_answers: VecDeque<u32>,
    services_texture_answers: VecDeque<Result<u32, String>>,
    services_renderer_calls: usize,
    services_library_releases: Vec<u32>,
    services_words: BTreeMap<u32, u32>,
}

impl FakeNgi {
    fn open(&mut self, base: u32, bytes: Vec<u8>) {
        let bytes: Arc<[u8]> = Arc::from(bytes);
        let document = decode(Arc::clone(&bytes), ReadProfile::Compatible).expect("NRes");
        self.libraries.push(Library {
            base,
            bytes,
            document,
        });
    }

    fn open_services(&mut self, name: &[u8], base: u32, bytes: Vec<u8>) {
        self.open(base, bytes);
        self.services_libraries.insert(name.to_vec(), base);
        self.services_words.insert(base + 8, base);
    }

    fn library(&self, handle: u32) -> &Library {
        self.libraries
            .iter()
            .find(|library| library.base == handle)
            .unwrap_or_else(|| panic!("no library {handle:#x}"))
    }

    /// The name of the Textures.lib entry whose data is at `src`.
    fn texture_name(&self, src: u32) -> String {
        let library = self.library(TEXTURES);
        library
            .document
            .entries()
            .iter()
            .find(|entry| library.base + entry.meta().data_offset == src)
            .map(|entry| String::from_utf8_lossy(entry.name_bytes()).into_owned())
            .unwrap_or_else(|| panic!("no texture entry at {src:#x}"))
    }

    /// (name, flags) of each created texture, in order.
    fn creations(&self) -> Vec<(String, u32)> {
        self.created
            .iter()
            .map(|&(_, src, flags, palette)| {
                assert_eq!(palette, 0);
                (self.texture_name(src), flags)
            })
            .collect()
    }
}

impl NgiCalls for FakeNgi {
    fn world3d_close_start_14396(&mut self) -> Result<(), String> {
        self.close_events.push("close_start");
        Ok(())
    }

    fn ngi_terrain_close(
        &mut self,
        _shade: u32,
        _release_material: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<u32, String> {
        panic!("unexpected CShade primitive-pool close")
    }

    fn ngi_world3d_close_renderer(&mut self) -> Result<u32, String> {
        self.close_events.push("renderer");
        Ok(0)
    }

    fn ngi_world3d_stop_net_144a5(&mut self) -> Result<(), String> {
        self.close_events.push("net_stop");
        self.stop_error.map_or(Ok(()), |error| Err(error.into()))
    }

    fn ngi_world3d_reset_mode_144b6(&mut self) -> Result<(), String> {
        self.mode_reset_calls += 1;
        self.close_events.push("mode_reset");
        Ok(())
    }

    fn ngi_close_queue_136b1(&mut self) -> Result<(), String> {
        self.close_events.push("queue_release");
        Ok(())
    }

    fn ngi_world3d_close_components(&mut self, material_refs: &mut u32) -> Result<u32, String> {
        Ok(
            fparkan_world::components::Components::default().std_close_game_14503(
                &mut 0,
                &mut 0,
                material_refs,
                |_, _| unreachable!(),
            ),
        )
    }

    fn ngi_open_res_file(&mut self, name: u32) -> Result<u32, String> {
        panic!("niOpenResFile of {name:#x}")
    }

    fn ngi_open_res_file_ex_11a80(&mut self, name: u32, flags: u32) -> Result<u32, String> {
        let bytes = &self.modules[&name];
        let name = bytes.strip_suffix(&[0]).expect("NUL").to_vec();
        self.services_opens.push((name.clone(), flags));
        Ok(self.services_libraries.get(&name).copied().unwrap_or(0))
    }

    fn ngi_services_renderer(&mut self) -> Result<u32, String> {
        self.services_renderer_calls += 1;
        Ok(self
            .services_renderer_answers
            .pop_front()
            .unwrap_or(0x7000_0000))
    }

    fn ngi_map_module(&mut self, address: u32, bytes: Arc<[u8]>) -> Result<(), String> {
        assert!(self.modules.insert(address, bytes).is_none());
        Ok(())
    }

    fn ngi_unmap_module(&mut self, address: u32) -> Result<(), String> {
        assert!(self.modules.remove(&address).is_some());
        Ok(())
    }

    fn ngi_library_find_0c(&mut self, library: u32, name: u32, _site: &str) -> Result<u32, String> {
        let bytes = &self.modules[&name];
        let name = &bytes[..bytes.iter().position(|&b| b == 0).expect("NUL")];
        if self
            .services_libraries
            .values()
            .any(|&handle| handle == library)
        {
            self.services_finds.push((library, name.to_vec()));
        }
        Ok(self
            .library(library)
            .document
            .find_by_lookup(Some(name))
            .map_or(u32::MAX, |id| id.0))
    }

    fn ngi_library_size_10(
        &mut self,
        library: u32,
        index: u32,
        _site: &str,
    ) -> Result<u32, String> {
        self.calls.push((0x10, library, index));
        Ok(self.library(library).document.entry_size(EntryId(index)))
    }

    fn ngi_library_data_18(
        &mut self,
        library: u32,
        index: u32,
        touch: u32,
        _site: &str,
    ) -> Result<u32, String> {
        assert_eq!(touch, 1);
        self.calls.push((0x18, library, index));
        let library = self.library(library);
        Ok(library.base
            + library
                .document
                .payload_offset(EntryId(index), touch)
                .expect("entry"))
    }

    fn ngi_library_directory_14(&mut self, library: u32, _site: &str) -> Result<u32, String> {
        self.calls.push((0x14, library, 0));
        let library = self.library(library);
        Ok(library.base + library.document.directory_offset())
    }

    fn ngi_library_release_04(&mut self, library: u32, _site: &str) -> Result<u32, String> {
        if self
            .services_libraries
            .values()
            .any(|&handle| handle == library)
        {
            self.services_library_releases.push(library);
            return Ok(0);
        }
        panic!("library Release of {library:#x}")
    }

    fn ngi_create_texture_38(&mut self, src: u32, flags: u32, palette: u32) -> Result<u32, String> {
        let texture = match self.services_texture_answers.pop_front() {
            Some(answer) => answer?,
            None => FIRST_TEXTURE + 0x100 * self.created.len() as u32,
        };
        self.created.push((texture, src, flags, palette));
        if texture != 0 && !self.services_libraries.is_empty() {
            let row = self
                .libraries
                .iter()
                .find_map(|library| {
                    let at = src.checked_sub(library.base)? as usize;
                    let bytes = library.bytes.get(at..at + 0x20)?;
                    (bytes.starts_with(b"Texm")).then(|| {
                        match u32::from_le_bytes(bytes[0x1c..0x20].try_into().unwrap()) {
                            0x235 => 2,
                            0x115c => 4,
                            format => panic!("unwitnessed services texture format {format:#x}"),
                        }
                    })
                })
                .unwrap_or(4);
            self.services_words.insert(texture + 0x58, row);
        }
        Ok(texture)
    }

    fn ngi_queue_clock_6c44(&mut self, game_ms: u32) -> Result<(), String> {
        self.frame_events.push(("clock", game_ms));
        match self.queue_clock_error {
            Some(error) => Err(error.to_owned()),
            None => Ok(()),
        }
    }

    fn ngi_texture_release_04(&mut self, texture: u32, site: &str) -> Result<u32, String> {
        self.frame_events.push(("release", texture));
        self.released.push((texture, site.to_string()));
        Ok(0)
    }

    fn ngi_font_release_04(&mut self, font: u32) -> Result<u32, String> {
        if self.close_probe {
            self.close_events.push("font_release");
            return Ok(0);
        }
        panic!("font Release of {font:#x}")
    }

    fn ngi_palette_release_04(&mut self, palette: u32) -> Result<u32, String> {
        if self.close_probe {
            self.close_events.push("palette_release");
            return Ok(0);
        }
        panic!("palette Release of {palette:#x}")
    }

    fn ngi_word(&self, address: u32) -> Option<u32> {
        if let Some(&word) = self.services_words.get(&address) {
            return Some(word);
        }
        self.libraries.iter().find_map(|library| {
            let at = address.checked_sub(library.base)? as usize;
            let bytes = library.bytes.get(at..at + 4)?;
            Some(u32::from_le_bytes(bytes.try_into().expect("4 bytes")))
        })
    }

    fn ngi_texture_list(&self) -> Option<u32> {
        None
    }
}

/// An NRes file of (name, attr1, payload) entries in this directory order.
fn nres(entries: &[(&str, u32, Vec<u8>)]) -> Vec<u8> {
    let mut bytes = b"NRes".to_vec();
    bytes.extend_from_slice(&0x100_u32.to_le_bytes());
    bytes.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    let mut offsets = Vec::new();
    for (_, _, payload) in entries {
        offsets.push(bytes.len() as u32);
        bytes.extend_from_slice(payload);
        bytes.resize(bytes.len().next_multiple_of(8), 0);
    }
    // The sort index at row i is the entry that is i-th by name.
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&index| entries[index].0.to_ascii_uppercase());
    for (row, (name, attr, payload)) in entries.iter().enumerate() {
        for value in [0, *attr, 6, payload.len() as u32, 0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        let mut field = [0; 36];
        field[..name.len()].copy_from_slice(name.as_bytes());
        bytes.extend_from_slice(&field);
        bytes.extend_from_slice(&offsets[row].to_le_bytes());
        bytes.extend_from_slice(&(order[row] as u32).to_le_bytes());
    }
    let total = bytes.len() as u32;
    bytes[12..16].copy_from_slice(&total.to_le_bytes());
    bytes
}

fn name16(name: &str) -> [u8; 16] {
    let mut bytes = [0; 16];
    bytes[..name.len()].copy_from_slice(name.as_bytes());
    bytes
}

/// A row of the material `name` with the directory attr `attr` and the
/// phase texture names `phases`, and its Material.lib entry: the phase
/// count and the animation count 0.
fn material(
    name: &'static str,
    attr: u32,
    phases: &[&str],
) -> (WearRow, (&'static str, u32, Vec<u8>)) {
    let mut payload = (phases.len() as u16).to_le_bytes().to_vec();
    payload.extend_from_slice(&[0; 6]);
    (
        WearRow {
            name: name.as_bytes().to_vec(),
            attr,
            phases: phases.iter().map(|phase| name16(phase)).collect(),
        },
        (name, attr, payload),
    )
}

/// The system after 0x3f80's opens and cache clears for the first manager.
fn opened(vfs: Arc<dyn Vfs>) -> World3dSystem {
    let mut system = World3dSystem::new(vfs);
    system.textures = TEXTURES;
    system.materials = MATERIALS;
    // 0x4014..0x4032, 0x405c..0x4094
    for entry in &mut system.texture_cache {
        *entry = [u32::MAX, 0, 0, 0, 0];
    }
    for entry in &mut system.material_cache {
        *entry = MaterialEntry::FREE;
    }
    system
}

fn options_from_profile(profile: &str) -> World3dSystem {
    let mut vfs = MemoryVfs::default();
    let path =
        fparkan_path::normalize_relative(b"Iron_3D.ini", fparkan_path::PathPolicy::StrictLegacy)
            .unwrap();
    vfs.insert(path, Arc::from(profile.as_bytes()));
    let settings = fparkan_assets::game_settings::GameSettings::load(&vfs).unwrap();
    let mut system = World3dSystem::new(Arc::new(vfs));
    system.options_61800(
        settings.render_quality(),
        settings.emboss_bump(),
        settings.embm(),
        settings.water_reflections(),
    );
    system
}

fn assert_profile_words(
    line: usize,
    profile: &str,
    quality: [u32; 2],
    options: [u32; 3],
    terrain: [u32; 6],
) {
    let system = options_from_profile(profile);
    assert_eq!(
        [system.quality_10795110, system.quality_100a5830],
        quality,
        "profile {line}"
    );
    assert_eq!(
        [system.option_100234e8, system.option_101334ac],
        [options[1]; 2],
        "profile {line}"
    );
    assert_eq!(
        [26, 25, 30].map(|index| system.terrain_settings.values[index]),
        options,
        "profile {line}"
    );
    assert_eq!(
        [21, 7, 12, 3, 4, 20].map(|index| system.terrain_settings.values[index]),
        terrain,
        "profile {line}"
    );
}

#[test]
fn native_world3d_terrain_profile_options() {
    // s7j4-profile.txt and s7j4-profile-params.txt: 70 profile files,
    // World3D quality mask/skip, independent options, and Terrain preset words.
    let qualities = [
        (0, [0x40000000, 4], [0, 0x3f000000, 1, 0, 0, 0]),
        (1, [0x20000000, 2], [0, 0x3f800000, 2, 1, 1, 1]),
        (2, [0, 0], [1, 0x3fc00000, 1, 1, 1, 1]),
        (3, [0, 0], [1, 0x3f800000, 1, 1, 1, 1]),
        (-1, [0, 0], [1, 0x3f800000, 1, 1, 1, 1]),
    ];
    for (group, (render_quality, quality, terrain)) in qualities.into_iter().enumerate() {
        for bits in 0..8u32 {
            let [reflections, emboss, embm] = [bits & 1, (bits >> 1) & 1, bits >> 2];
            let profile = format!("[CS]\r\nRENDER_QUALITY={render_quality}\r\nEMBOSS_BUMP={emboss}\r\nEMBM={embm}\r\nREFLECTIONS={reflections}\r\n");
            assert_profile_words(
                group * 8 + bits as usize,
                &profile,
                quality,
                [reflections, emboss, embm],
                terrain,
            );
        }
    }

    // Cases 40..67 use the 28 original REFLECTIONS profiles with no quality key.
    let mut profiles = vec![
        "[CS]\r\n".to_string(),
        "[CS]\r\nEMBOSS_BUMP=1\r\n".to_string(),
    ];
    for value in [
        "",
        "0",
        "1",
        "2",
        "256",
        "-1",
        "-2147483648",
        "4294967296",
        "4294967297",
        "error",
        "true",
        "1abc",
        "0.5",
        "  +007  ;x",
        "  \" -3x\"  ",
        "' +2 '",
        "-+1",
    ] {
        profiles.push(format!("[CS]\r\nREFLECTIONS={value}\r\n"));
    }
    for value in [
        "1".repeat(126),
        format!("{}2", "0".repeat(126)),
        format!("{}2", "0".repeat(127)),
        format!("\"{}1\"", "0".repeat(126)),
        format!("\"{}1\"", "0".repeat(127)),
        "\"1\" ;x".to_string(),
    ] {
        profiles.push(format!("[CS]\r\nREFLECTIONS={value}\r\n"));
    }
    profiles.extend([
        "[cS]\r\n   rEFlEctIONs \t =03\r\n".to_string(),
        "[CS]\r\nREFLECTIONS=1\r\nREFLECTIONS=0\r\n".to_string(),
        "[CS]\r\nREFLECTIONS=0\r\n[CS]\r\nREFLECTIONS=1\r\n".to_string(),
    ]);
    let reflection_words = [
        0, 0, 0, 0, 1, 1, 1, 1, 1, 0, 1, 0, 0, 1, 0, 1, 1, 1, 0, 1, 1, 0, 1, 0, 0, 1, 1, 0,
    ];
    assert_eq!(profiles.len(), reflection_words.len());
    for (i, (profile, reflections)) in profiles.into_iter().zip(reflection_words).enumerate() {
        assert_profile_words(
            40 + i,
            &profile,
            qualities[0].1,
            [reflections, u32::from(i == 1), 0],
            qualities[0].2,
        );
    }
    assert_profile_words(
        68,
        "[CS]\r\nRENDER_QUALITY=2abc\r\nREFLECTIONS=256\r\nEMBOSS_BUMP= -7\r\nEMBM=2147483648\r\n",
        qualities[2].1,
        [1, 1, 1],
        qualities[2].2,
    );
    assert_profile_words(
        69,
        "[CS]\r\nRENDER_QUALITY=-1\r\nREFLECTIONS=4294967296\r\nEMBOSS_BUMP=256\r\nEMBM=error\r\n",
        qualities[4].1,
        [0, 1, 0],
        qualities[4].2,
    );
}

#[test]
fn terrain_option_write_ignores_enabled_byte() {
    // s7j4-settings.txt T: setting 30 is writable with enabled[30] = 0.
    for quality in [2, 1, 0, 3] {
        for bits in 0..8u32 {
            let mut system = World3dSystem::new(Arc::new(MemoryVfs::default()));
            system.terrain_settings.enabled[30] = 0;
            system.options_61800(
                quality,
                ((bits >> 1) & 1) as i32,
                (bits >> 2) as i32,
                bits & 1 != 0,
            );
            assert_eq!(
                [26, 25, 30].map(|index| system.terrain_settings.values[index]),
                [bits & 1, (bits >> 1) & 1, bits >> 2]
            );
            assert_eq!(system.terrain_settings.enabled[30], 0);
        }
    }
}

#[test]
fn world3d_preset_and_emboss_return_full_eax() {
    let mut system = World3dSystem::new(Arc::new(MemoryVfs::default()));
    assert_eq!((system.quality_100a5830, system.option_101334ac), (0, 1));
    assert_eq!(system.terrain_settings.vtable, 0x100656f0);
    // s7j4-cache.txt P: the whole EAX is retained for the signed JLE branch.
    for (n, mask, skip) in [
        (1, 0, 0),
        (2, 0x20000000, 2),
        (3, 0x40000000, 4),
        (0xffffffff, 0x40000000, 4),
    ] {
        for textures in [0, TEXTURES] {
            for count in [0, 0xffffffff, 0x80000000] {
                system.textures = textures;
                system.texture_count = count;
                system.option_100234e8 = 0x40404040;
                system.option_101334ac = 0x40404040;
                let eax = system.option_preset_b130(n);
                assert_eq!(eax, if textures == 0 { n } else { count });
                assert_eq!(
                    (system.quality_10795110, system.quality_100a5830),
                    (mask, skip)
                );
                assert_eq!((system.option_100234e8, system.option_101334ac), (1, 1));
            }
        }
    }
    system.texture_count = 0;
    for value in [0x80000000, 256, 0] {
        assert_eq!(system.set_option_a820(0xaacc006d, value), value);
        assert_eq!(
            (system.option_100234e8, system.option_101334ac),
            (u32::from(value != 0), value)
        );
    }
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0xb188")]
fn preset_with_live_cached_textures_reports_unsupported_recreation() {
    let mut system = opened(Arc::new(MemoryVfs::default()));
    system.texture_count = 1;
    system.option_preset_b130(1);
}

#[test]
fn material_and_texture_caches() {
    let rows = [
        material("MA", 2, &["T1.0", "T2.0"]),
        material("MB", 0, &["", "T1.0"]),
        material("MC", 3, &["T3.0"]),
        material("MD", 2, &["T4.0"]),
        material("ME", 6, &["T5.0"]),
        material("MF", 0, &["T6.0"]),
        material("MG", 0, &["T2.0"]),
        material("MH", 0, &["T7.0"]),
    ];
    let mut ngi = FakeNgi::default();
    // Texture entries of distinct sizes below 0x80000, not in name order.
    let textures: Vec<(&str, u32, Vec<u8>)> =
        ["T3.0", "T1.0", "T7.0", "T2.0", "T5.0", "T4.0", "T6.0"]
            .iter()
            .enumerate()
            .map(|(index, &name)| (name, 0, vec![0; 0x20 + 8 * index]))
            .collect();
    let size = |name: &str| {
        textures
            .iter()
            .find(|entry| entry.0 == name)
            .map(|entry| entry.2.len() as u32)
            .expect("texture")
    };
    let texture_index = |name: &str| {
        textures
            .iter()
            .position(|entry| entry.0 == name)
            .expect("texture") as u32
    };
    ngi.open(TEXTURES, nres(&textures));
    ngi.open(
        MATERIALS,
        nres(
            &rows
                .iter()
                .map(|(_, entry)| entry.clone())
                .collect::<Vec<_>>(),
        ),
    );
    let row = |name: &str| {
        &rows
            .iter()
            .find(|(row, _)| row.name == name.as_bytes())
            .expect("row")
            .0
    };
    let material_index = |name: &str| {
        rows.iter()
            .position(|(row, _)| row.name == name.as_bytes())
            .expect("row") as u32
    };
    let mut system = opened(Arc::new(MemoryVfs::default()));
    // The captured machine: EMBOSS_BUMP=0, technique 6 unavailable.
    system.options_61800(2, 0, 1, true);
    assert_eq!((system.quality_10795110, system.option_100234e8), (0, 0));
    assert_eq!(system.technique6_107951ac, 0);

    // A miss: the entry and, in phase order, its textures.
    assert_eq!(system.material_4310(&mut ngi, row("MA")), Ok(0));
    assert_eq!((system.material_count, system.texture_count), (1, 2));
    assert_eq!(
        system.material_cache[0],
        MaterialEntry {
            idx: material_index("MA"),
            refs: 1,
            phases: vec![0, 1],
        }
    );
    assert_eq!(
        ngi.creations(),
        [
            ("T1.0".to_string(), 0x48_0000 | size("T1.0")),
            ("T2.0".to_string(), 0x48_0000 | size("T2.0")),
        ]
    );
    assert_eq!(
        system.texture_cache[..2],
        [
            [texture_index("T1.0"), FIRST_TEXTURE, 1, 0, 0x8_0000],
            [texture_index("T2.0"), FIRST_TEXTURE + 0x100, 1, 0, 0x8_0000],
        ]
    );
    // 0x4310: data, directory; per texture 0x4b10: size, data.
    assert_eq!(
        ngi.calls,
        [
            (0x18, MATERIALS, material_index("MA")),
            (0x14, MATERIALS, 0),
            (0x10, TEXTURES, texture_index("T1.0")),
            (0x18, TEXTURES, texture_index("T1.0")),
            (0x10, TEXTURES, texture_index("T2.0")),
            (0x18, TEXTURES, texture_index("T2.0")),
        ]
    );

    // A material hit: the references only, no library call but the find.
    ngi.calls.clear();
    assert_eq!(system.material_4310(&mut ngi, row("MA")), Ok(0));
    assert_eq!(system.material_cache[0].refs, 2);
    assert!(ngi.calls.is_empty());
    assert_eq!(ngi.created.len(), 2);
    assert_eq!(system.texture_cache[0][REFS], 1);

    // A texture hit from another material: an empty name is -1; the entry
    // keeps the first creator's EDX (MB's is 0); the size call is made.
    assert_eq!(system.material_4310(&mut ngi, row("MB")), Ok(1));
    assert_eq!(system.material_cache[1].phases, [u32::MAX, 0]);
    assert_eq!(
        system.texture_cache[0],
        [texture_index("T1.0"), FIRST_TEXTURE, 2, 0, 0x8_0000]
    );
    assert_eq!((system.material_count, system.texture_count), (2, 2));
    assert_eq!(ngi.created.len(), 2);
    assert_eq!(
        ngi.calls,
        [
            (0x18, MATERIALS, material_index("MB")),
            (0x14, MATERIALS, 0),
            (0x10, TEXTURES, texture_index("T1.0")),
        ]
    );

    // EDX: attr bit 0 is 0x200000; attr bit 1 is 0x80000 unless the option
    // and technique 6 are both set.
    system.option_100234e8 = 1;
    system.technique6_107951ac = 1;
    assert_eq!(system.material_4310(&mut ngi, row("MC")), Ok(2));
    assert_eq!(system.material_4310(&mut ngi, row("MD")), Ok(3));
    system.option_100234e8 = 0;
    assert_eq!(system.material_4310(&mut ngi, row("ME")), Ok(4));
    assert_eq!(
        ngi.creations()[2..],
        [
            ("T3.0".to_string(), 0x60_0000 | size("T3.0")),
            ("T4.0".to_string(), 0x40_0000 | size("T4.0")),
            ("T5.0".to_string(), 0x48_0000 | size("T5.0")),
        ]
    );
    assert_eq!(
        [2, 3, 4].map(|j: usize| system.texture_cache[j][FLAGS]),
        [0x20_0000, 0, 0x8_0000]
    );
    assert_eq!((system.material_count, system.texture_count), (5, 5));

    // 0x2ed0: MA has two references; the second release takes its
    // textures' references and time-stamps the one that reaches 0. No
    // Release is made.
    system.material_release_2ed0(0, 5000);
    assert_eq!(system.material_cache[0].refs, 1);
    assert_eq!(system.texture_cache[1][REFS], 1);
    system.material_release_2ed0(0, 5000);
    assert_eq!(system.material_cache[0], MaterialEntry::FREE);
    assert_eq!(
        system.texture_cache[0],
        [texture_index("T1.0"), FIRST_TEXTURE, 1, 0, 0x8_0000]
    );
    assert_eq!(
        system.texture_cache[1],
        [
            texture_index("T2.0"),
            FIRST_TEXTURE + 0x100,
            0,
            5000,
            0x8_0000
        ]
    );
    // Entry 0 is not the last used one: the count stays.
    assert_eq!(system.material_count, 5);
    assert!(ngi.released.is_empty());

    // A new material takes the first entry of 0 references (entry 0); its
    // texture does not take the time-stamped entry 1: the count grows.
    assert_eq!(system.material_4310(&mut ngi, row("MF")), Ok(0));
    assert_eq!(system.material_cache[0].phases, [5]);
    assert_eq!((system.material_count, system.texture_count), (5, 6));
    assert_eq!(system.texture_cache[5][IDX], texture_index("T6.0"));

    // A time-stamped entry is revived by its own texture: the stamp is
    // cleared, the texture object stays, nothing is created.
    let created = ngi.created.len();
    assert_eq!(system.material_4310(&mut ngi, row("MG")), Ok(5));
    assert_eq!((system.material_count, system.texture_count), (6, 6));
    assert_eq!(system.material_cache[5].phases, [1]);
    assert_eq!(
        system.texture_cache[1],
        [texture_index("T2.0"), FIRST_TEXTURE + 0x100, 1, 0, 0x8_0000]
    );
    assert_eq!(ngi.created.len(), created);

    // The last used material entry: the count shrinks. With a time stamp
    // of 0 the texture entry is free at once.
    system.material_release_2ed0(5, 0);
    assert_eq!(system.material_count, 5);
    assert_eq!(
        system.texture_cache[1],
        [texture_index("T2.0"), FIRST_TEXTURE + 0x100, 0, 0, 0x8_0000]
    );
    // The free entry (references 0, stamp 0) is taken by another texture:
    // its index and texture are overwritten without a Release.
    assert_eq!(system.material_4310(&mut ngi, row("MH")), Ok(5));
    assert_eq!(system.material_cache[5].phases, [1]);
    assert_eq!(
        system.texture_cache[1],
        [
            texture_index("T7.0"),
            FIRST_TEXTURE + 0x100 * created as u32,
            1,
            0,
            0
        ]
    );
    assert_eq!((system.material_count, system.texture_count), (6, 6));
    assert!(ngi.released.is_empty());

    // stdCloseGame's loop: every used entry in index order, whatever its
    // references; a NULL texture is not released.
    system.texture_cache[4][OBJ] = 0;
    let objects: Vec<u32> = (0..6)
        .map(|j: usize| system.texture_cache[j][OBJ])
        .filter(|&texture| texture != 0)
        .collect();
    assert_eq!(objects.len(), 5);
    // The managers' Releases: MB, MC, MD, ME, MF, MH.
    for index in [1, 2, 3, 4, 0, 5] {
        system.material_release_2ed0(index, 7000);
    }
    assert_eq!(system.material_count, 5);
    assert_eq!(system.texture_cache[0][STAMP], 7000);
    assert_eq!(system.close_game_14390(&mut ngi, 7000), Ok(()));
    assert_eq!(ngi.mode_reset_calls, 1);
    assert_eq!(
        ngi.released,
        objects
            .iter()
            .map(|&texture| (texture, "World3D.dll RVA 0x14411".to_string()))
            .collect::<Vec<_>>()
    );
    assert_eq!(system.texture_count, 0);
    for (j, entry) in system.texture_cache[..6].iter().enumerate() {
        // The NULL texture's +0x10 is not cleared (0x1440f jumps past it).
        let flags = if j == 4 { 0x8_0000 } else { 0 };
        assert_eq!(*entry, [u32::MAX, 0, 0, 0, flags], "entry {j}");
    }
}

#[test]
fn world_close_stops_net_before_reset_and_component_releases() {
    let mut system = opened(Arc::new(MemoryVfs::default()));
    system.font = 11;
    system.palette = 22;
    let mut ngi = FakeNgi {
        close_probe: true,
        ..FakeNgi::default()
    };
    assert_eq!(system.close_game_14390(&mut ngi, 7000), Ok(()));
    assert_eq!(
        ngi.close_events,
        [
            "close_start",
            "net_stop",
            "mode_reset",
            "font_release",
            "palette_release",
            "queue_release",
            "renderer"
        ]
    );
}

#[test]
fn world_close_does_not_reset_or_release_after_net_stop_error() {
    let mut system = opened(Arc::new(MemoryVfs::default()));
    system.font = 11;
    let mut ngi = FakeNgi {
        close_probe: true,
        stop_error: Some("stop failed"),
        ..FakeNgi::default()
    };
    assert_eq!(
        system.close_game_14390(&mut ngi, 7000),
        Err("stop failed".into())
    );
    assert_eq!(ngi.close_events, ["close_start", "net_stop"]);
    assert_eq!(system.font, 11);
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x2ef3: Material already unloaded.")]
fn releasing_a_free_material_entry() {
    let mut system = opened(Arc::new(MemoryVfs::default()));
    system.material_release_2ed0(0, 1);
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x4345: Material NONE not found.")]
fn a_missing_material() {
    let mut ngi = FakeNgi::default();
    ngi.open(TEXTURES, nres(&[("T1.0", 0, vec![0; 8])]));
    let (row, entry) = material("MA", 0, &["T1.0"]);
    ngi.open(MATERIALS, nres(&[entry]));
    let mut system = opened(Arc::new(MemoryVfs::default()));
    let _ = system.material_4310(
        &mut ngi,
        &WearRow {
            name: b"NONE".to_vec(),
            ..row
        },
    );
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x4b45: Texture T9.0 not found.")]
fn a_missing_texture() {
    let mut ngi = FakeNgi::default();
    ngi.open(TEXTURES, nres(&[("T1.0", 0, vec![0; 8])]));
    let (row, entry) = material("MA", 0, &["T9.0"]);
    ngi.open(MATERIALS, nres(&[entry]));
    let mut system = opened(Arc::new(MemoryVfs::default()));
    let _ = system.material_4310(&mut ngi, &row);
}

#[test]
fn render_quality_flags_reach_texture_creation_and_cache() {
    // World3D 0xb130 selects the high bits; 0x4310 supplies EDX and
    // 0x4b10 passes quality | size | EDX | 0x400000 to Ngi32 0x7e10.
    for (quality, bits) in [(0, 0x4000_0000), (1, 0x2000_0000), (2, 0)] {
        let mut ngi = FakeNgi::default();
        ngi.open(TEXTURES, nres(&[("T1.0", 0, vec![0; 8])]));
        let (row, entry) = material("MA", 3, &["T1.0"]);
        ngi.open(MATERIALS, nres(&[entry]));
        let src = TEXTURES
            + ngi
                .library(TEXTURES)
                .document
                .payload_offset(EntryId(0), 1)
                .unwrap();
        let mut system = opened(Arc::new(MemoryVfs::default()));
        system.options_61800(quality, 0, 1, true);
        assert_eq!((system.quality_10795110, system.option_100234e8), (bits, 0));
        assert_eq!(system.material_4310(&mut ngi, &row), Ok(0));
        assert_eq!(ngi.created, [(FIRST_TEXTURE, src, bits | 0x0068_0008, 0)]);
        assert_eq!(
            system.texture_cache[0],
            [0, FIRST_TEXTURE, 1, 0, 0x0028_0000]
        );
        assert_eq!(
            ngi.calls,
            [
                (0x18, MATERIALS, 0),
                (0x14, MATERIALS, 0),
                (0x10, TEXTURES, 0),
                (0x18, TEXTURES, 0),
            ]
        );

        // A material hit does not call 0x4b10. Releasing both references
        // stamps the texture; a subsequent texture hit revives it without
        // another CreateTexture, retaining the creating call's EDX.
        ngi.calls.clear();
        assert_eq!(system.material_4310(&mut ngi, &row), Ok(0));
        assert!(ngi.calls.is_empty());
        system.material_release_2ed0(0, 7000);
        system.material_release_2ed0(0, 7000);
        assert_eq!(system.texture_cache[0][REFS], 0);
        assert_eq!(system.texture_cache[0][STAMP], 7000);
        assert_eq!(system.texture_4b10(&mut ngi, &name16("T1.0"), 0), Ok(0));
        assert_eq!(
            system.texture_cache[0],
            [0, FIRST_TEXTURE, 1, 0, 0x0028_0000]
        );
        assert_eq!(ngi.calls, [(0x10, TEXTURES, 0)]);
        assert_eq!(ngi.created.len(), 1);
    }
}

#[test]
fn texture_creation_null_is_cached_without_retry() {
    let mut ngi = FakeNgi::default();
    ngi.open(TEXTURES, nres(&[("T1.0", 0, vec![0; 8])]));
    ngi.services_texture_answers.push_back(Ok(0));
    let mut system = opened(Arc::new(MemoryVfs::default()));
    system.options_61800(0, 0, 1, true);
    assert_eq!(system.texture_4b10(&mut ngi, &name16("T1.0"), 0), Ok(0));
    assert_eq!(system.texture_cache[0], [0, 0, 1, 0, 0]);
    assert_eq!(
        system.texture_4b10(&mut ngi, &name16("T1.0"), 0x80000),
        Ok(0)
    );
    assert_eq!(system.texture_cache[0], [0, 0, 2, 0, 0]);
    assert_eq!(ngi.created.len(), 1);
}

#[test]
fn texture_quality_mip_skip_preserves_page_uv_on_gog_extents() {
    use fparkan_x87::ngi32::texture::{build_records, mip_skip};
    use fparkan_x87::X87Stack;

    let page = fparkan_assets::PageRect {
        x: 3,
        w: 5,
        y: 2,
        h: 7,
    };
    let rows = [[Some(page.x), Some(page.w), Some(page.y), Some(page.h)]];
    for width in [16_u32, 32, 64, 128, 256] {
        for (quality, expected_skip) in [
            (0, 0),
            (0x2000_0000, u32::from(width >= 256)),
            (
                0x4000_0000,
                if width > 128 {
                    2
                } else {
                    u32::from(width == 128)
                },
            ),
        ] {
            let mut texture = [0; 24];
            texture[0x14 / 4] = quality | 0x0040_0000;
            texture[0x3c / 4] = width;
            texture[0x40 / 4] = width;
            texture[0x44 / 4] = width.ilog2() - 1;
            let skip = mip_skip(&texture);
            assert_eq!(skip, expected_skip, "width={width} quality={quality:#x}");
            // 0xfb30 stores the reduced extent before 0xff60 receives
            // the skip. The normalized UV words still use the base extent.
            texture[0x3c / 4] >>= skip;
            texture[0x40 / 4] >>= skip;
            texture[0x44 / 4] -= skip;
            let mut records = [[0; 8]; 2];
            build_records(
                &mut texture,
                Some((1, &rows)),
                skip,
                &mut X87Stack::EMPTY,
                |_| {},
                |_| (0, &mut records),
            );
            let uv = [4, 6, 5, 7].map(|i| records[1][i]);
            let expected = fparkan_assets::page_uv_transform(width, width, &[page], 0)
                .unwrap()
                .map(f32::to_bits);
            assert_eq!(uv, expected, "width={width} quality={quality:#x}");
            assert_eq!(&records[0][2..4], &[width >> skip, width >> skip]);
        }
    }
}

#[test]
fn unknown_render_quality_leaves_the_previous_preset() {
    let mut system = opened(Arc::new(MemoryVfs::default()));
    system.options_61800(1, 0, 1, true);
    system.options_61800(3, 0, 1, true);
    assert_eq!(
        (system.quality_10795110, system.quality_100a5830),
        (0x2000_0000, 2)
    );
}

/// The first object wears of AutoDemo on the GOG libraries with an empty
/// cache: the textures 0x4b10 creates and their flags, as in
/// capture-20261220-181108 (S38 from +0x4c8b, n = 76..109, with DEFAULT.0
/// as the fifth: the original had it from land2.wea already).
#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn object_wear_textures_from_gog_libraries() {
    let root =
        std::path::PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let read =
        |name: &str| std::fs::read(root.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut ngi = FakeNgi::default();
    ngi.open(TEXTURES, read("Textures.lib"));
    ngi.open(MATERIALS, read("Material.lib"));
    let mut system = opened(Arc::new(DirectoryVfs::new(&root)));
    // The captured machine: RENDER_QUALITY=2, EMBOSS_BUMP=0, technique 6
    // unavailable ([0x10795110] = 0, [0x100234e8] = 0, [0x107951ac] = 0).
    system.options_61800(2, 0, 1, true);
    system.technique6_107951ac = 0;
    let load = |system: &mut World3dSystem, ngi: &mut FakeNgi, archive: &str, wear: &str| {
        let before = ngi.created.len();
        let request = system
            .vfs_wear_request(archive.as_bytes(), wear.as_bytes(), WearManager::Object(0))
            .expect("wear");
        for row in &request.rows {
            system.material_4310(ngi, row).expect("material");
        }
        ngi.creations()[before..]
            .iter()
            .map(|(name, flags)| format!("{name} {flags:08x}"))
            .collect::<Vec<_>>()
    };
    let plant = "PLT_02.0 00495560, PG_25.0 00495578, PLT_03.0 00495560, GEN_05.0 00495560, \
                 DEFAULT.0 00400520, PG_24.0 00495578, S4.0 00495560, S0A1.0 00495560, \
                 GEN_09.0 00495560, PG27.0 004d55c8, PLT_01.0 00485560, MN_01.0 00495560, \
                 PG04.0 004d5560, S0A2.0 00495560, RL_20.0 00485560, NP13.0 004d5560, \
                 S6.0 00485560, COMP_2.0 00495560, PG11.0 004d5578, S12N2.0 00485560, \
                 GEN_08.0 00481560, PG12.0 00495560, PG07.0 00495560, PG30.0 004d5570, \
                 S10.0 00485560, PG23.0 004555b8, SUN4.0 00420058, GEN_06.0 00495560, \
                 RBW_3.0 00485560, S7.0 00495560, RB_04.0 00485560, S3.0 00495560, \
                 GEN_10.0 00485560, DD2.0 00495560, RL_21.0 00485560";
    assert_eq!(
        load(&mut system, &mut ngi, "fortif.rlb", "fr_l_plant.wea"),
        plant.split(", ").map(str::trim).collect::<Vec<_>>()
    );
    assert_eq!(system.texture_count, 35);
    assert_eq!(
        load(&mut system, &mut ngi, "parts.rlb", "u_all_def_a_01.wea"),
        Vec::<String>::new()
    );
    assert_eq!(
        load(&mut system, &mut ngi, "fortif.rlb", "fr_l_plant.wea"),
        Vec::<String>::new()
    );
    assert_eq!(
        load(&mut system, &mut ngi, "fortif.rlb", "fr_l_gener.wea"),
        [
            "MTP_07.0 00495560",
            "MTP_06.0 00485560",
            "MTP_04.0 00495560",
            "MTP_01.0 00495560"
        ]
    );
    assert_eq!(system.texture_count, 39);
    // Every flags word has 0x80000 exactly when the material's attr has
    // bit 1 (the entry keeps the creating call's EDX).
    for entry in &system.texture_cache[..39] {
        assert!(entry[FLAGS] == 0 || entry[FLAGS] == 0x8_0000, "{entry:x?}");
    }
}

/// A text-file request (land1.wea, land2.wea, sky.wea) of `manager` named
/// `name` with `rows`.
fn file_request(name: &str, manager: WearManager, rows: Vec<WearRow>) -> WearRequest {
    WearRequest {
        source: WearSource::File {
            name: name.as_bytes().to_vec(),
        },
        ..WearRequest::new(manager, rows, Vec::new(), Vec::new())
    }
}

/// Game files holding the text-file wears `names` (their bytes are not
/// read: the rows come from the request).
fn wear_files(names: &[&str]) -> Arc<dyn Vfs> {
    let mut vfs = MemoryVfs::default();
    for name in names {
        let path = fparkan_path::normalize_relative(
            name.as_bytes(),
            fparkan_path::PathPolicy::StrictLegacy,
        )
        .expect("path");
        vfs.insert(path, Arc::from(&b"1\n0 X\n"[..]));
    }
    Arc::new(vfs)
}

/// The libraries of the text-file wear tests: the materials L1 (T1.0,
/// T2.0), L2 (T3.0), L3 (untextured, T3.0) and NL (T4.0 in all of its 8
/// phases, ENV_NLAVA's shape).
fn file_wear_libraries() -> (FakeNgi, [WearRow; 4]) {
    let rows = [
        material("L1", 0, &["T1.0", "T2.0"]),
        material("L2", 0, &["T3.0"]),
        material("L3", 0, &["", "T3.0"]),
        material("NL", 0, &["T4.0"; 8]),
    ];
    let mut ngi = FakeNgi::default();
    ngi.open(
        TEXTURES,
        nres(&[
            ("T1.0", 0, vec![0; 0x20]),
            ("T2.0", 0, vec![0; 0x28]),
            ("T3.0", 0, vec![0; 0x30]),
            ("T4.0", 0, vec![0; 0x38]),
        ]),
    );
    ngi.open(
        MATERIALS,
        nres(
            &rows
                .iter()
                .map(|(_, entry)| entry.clone())
                .collect::<Vec<_>>(),
        ),
    );
    (ngi, rows.map(|(row, _)| row))
}

/// 0x3b10's text-file branch through the glue: a manager of two sets
/// (land1.wea through LoadMatManager, land2.wea through slot +0x18), on a
/// cache that already has a manager (CShade's): rows in row order, a
/// repeated row as a material hit, a phase repeated inside one material
/// counted per phase, the count incremented once, 0x31f0's texture word,
/// and the manager's Release: set 0's rows, then set 1's.
#[test]
fn text_file_wears_of_one_manager() {
    let (mut ngi, [l1, l2, l3, nl]) = file_wear_libraries();
    let mut system = opened(wear_files(&[
        "DATA/MAPS/M/land1.wea",
        "DATA/MAPS/M/land2.wea",
    ]));
    system.options_61800(2, 0, 1, true);
    system.material_refs = 1;
    let land1 = file_request(
        "DATA\\MAPS\\M\\land1.wea",
        WearManager::Land,
        vec![l1.clone(), l2, l1, l3],
    );
    let land2 = file_request("DATA\\MAPS\\M\\land2.wea", WearManager::Land, vec![nl]);
    system
        .load_wear_requests(&mut ngi, vec![land1, land2])
        .expect("wears");

    // One manager, counted once (0x2b28 of LoadMatManager, not for land2).
    assert_eq!(system.material_refs, 2);
    assert_eq!(system.wear_sets.len(), 1);
    let sets = &system.wear_sets[0];
    assert_eq!(sets.len(), 2);
    assert_eq!(sets[0].material_indices(), [0, 1, 0, 2]);
    assert_eq!(sets[1].material_indices(), [3]);
    assert_eq!(
        (
            system.wear_counters.wears,
            system.wear_counters.rows,
            system.wear_counters.file_wears
        ),
        (2, 5, 2)
    );
    // Creations in row order; L3's T3.0 is a texture hit.
    assert_eq!(
        ngi.creations(),
        [
            ("T1.0".to_string(), 0x40_0020),
            ("T2.0".to_string(), 0x40_0028),
            ("T3.0".to_string(), 0x40_0030),
            ("T4.0".to_string(), 0x40_0038),
        ]
    );
    // The repeated L1 is a material hit: material refs 2, texture refs 1.
    assert_eq!(system.material_cache[0].refs, 2);
    assert_eq!(system.texture_cache[0][REFS], 1);
    assert_eq!(system.texture_cache[1][REFS], 1);
    // T3.0: L2 and L3.
    assert_eq!(system.texture_cache[2][REFS], 2);
    // NL's eight phases of T4.0: one reference per phase.
    assert_eq!(system.material_cache[3].phases, [3; 8]);
    assert_eq!(system.texture_cache[3][REFS], 8);
    assert_eq!((system.material_count, system.texture_count), (4, 4));

    // 0x31f0's word +0x48: the phase's texture, 0 for an untextured phase.
    assert_eq!(system.phase_texture_31f0(0, 1), FIRST_TEXTURE + 0x100);
    assert_eq!(system.phase_texture_31f0(2, 0), 0);
    assert_eq!(system.phase_texture_31f0(2, 1), FIRST_TEXTURE + 0x200);
    assert_eq!(system.phase_texture_31f0(3, 7), FIRST_TEXTURE + 0x300);

    // 0x2d10: set 0's rows L1, L2, L1, L3, then set 1's NL. NL (entry 3)
    // is the last used entry when it is released last, so the count
    // shrinks once (set 1 first would leave 2).
    system.release_wears_2d10(&mut ngi, 9000).expect("release");
    assert_eq!(system.material_refs, 1);
    assert_eq!(system.material_count, 3);
    for entry in &system.material_cache[..4] {
        assert_eq!(*entry, MaterialEntry::FREE);
    }
    for entry in &system.texture_cache[..4] {
        assert_eq!((entry[REFS], entry[STAMP]), (0, 9000));
    }
    assert!(ngi.released.is_empty());
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x3be3")]
fn a_text_file_wear_without_a_name() {
    let (mut ngi, [l1, ..]) = file_wear_libraries();
    let mut system = opened(wear_files(&[]));
    system.material_refs = 1;
    let mut request = WearRequest::new(WearManager::Land, vec![l1], Vec::new(), Vec::new());
    let _ = system.load_wear_3b10(&mut ngi, 0, 0, &mut request, 0);
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x3bb9: Wear <DATA\\MAPS\\M\\land1.wea> doesn't exist.")]
fn a_missing_text_file_wear() {
    let (mut ngi, [l1, ..]) = file_wear_libraries();
    let mut system = opened(wear_files(&[]));
    system.material_refs = 1;
    let mut request = file_request("DATA\\MAPS\\M\\land1.wea", WearManager::Land, vec![l1]);
    let _ = system.load_wear_3b10(&mut ngi, 0, 0, &mut request, 0);
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x3c04: Illegal wear length.")]
fn an_empty_text_file_wear() {
    let (mut ngi, _) = file_wear_libraries();
    let mut system = opened(wear_files(&["DATA/MAPS/M/land1.wea"]));
    system.material_refs = 1;
    let mut request = file_request("DATA\\MAPS\\M\\land1.wea", WearManager::Land, Vec::new());
    let _ = system.load_wear_3b10(&mut ngi, 0, 0, &mut request, 0);
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x3c25")]
fn a_text_file_wear_as_the_first_manager() {
    let (mut ngi, [l1, ..]) = file_wear_libraries();
    let mut system = opened(wear_files(&["DATA/MAPS/M/land1.wea"]));
    let request = file_request("DATA\\MAPS\\M\\land1.wea", WearManager::Land, vec![l1]);
    let _ = system.load_wear_requests(&mut ngi, vec![request]);
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x3e3e")]
fn lightmaps_in_a_text_file_wear() {
    let (mut ngi, [l1, ..]) = file_wear_libraries();
    let mut system = opened(wear_files(&["DATA/MAPS/M/land1.wea"]));
    system.material_refs = 1;
    let mut request = file_request("DATA\\MAPS\\M\\land1.wea", WearManager::Land, vec![l1]);
    request.lightmaps.push(b"LM_00".to_vec());
    let _ = system.load_wear_3b10(&mut ngi, 0, 0, &mut request, 0);
}

/// The GOG libraries and game files with shade.wea's manager loaded (its
/// LIGHT1.0 at Textures cache entry 0), as on the captured machine.
fn gog_after_shade() -> (std::path::PathBuf, FakeNgi, World3dSystem) {
    let root =
        std::path::PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let read =
        |name: &str| std::fs::read(root.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut ngi = FakeNgi::default();
    ngi.open(TEXTURES, read("Textures.lib"));
    ngi.open(MATERIALS, read("Material.lib"));
    let mut system = opened(Arc::new(DirectoryVfs::new(&root)));
    system.options_61800(2, 0, 1, true);
    system.technique6_107951ac = 0;
    let shade = system
        .vfs_wear_request(b"system.rlb", b"shade.wea", WearManager::Shade)
        .expect("shade.wea");
    system
        .load_wear_requests(&mut ngi, vec![shade])
        .expect("shade");
    assert_eq!(system.material_refs, 1);
    assert_eq!(ngi.creations(), [("LIGHT1.0".to_string(), 0x40_8020)]);
    (root, ngi, system)
}

/// The land and sky requests of a mission: the map's Land1.wea and
/// Land2.wea, then the mission's sky.wea, with the names the original
/// builds.
fn gog_land_and_sky(root: &std::path::Path, map: &str, mission: &str) -> Vec<WearRequest> {
    let mut loader = fparkan_assets::StandaloneWearMaterialLoader::new(root);
    let mut request = |path: &str, name: String, manager| {
        WearRequest::file(&mut loader, &root.join(path), name.into_bytes(), manager)
            .unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    vec![
        request(
            &format!("DATA/MAPS/{map}/Land1.wea"),
            format!("DATA\\MAPS\\{map}\\land1.wea"),
            WearManager::Land,
        ),
        request(
            &format!("DATA/MAPS/{map}/Land2.wea"),
            format!("DATA\\MAPS\\{map}\\land2.wea"),
            WearManager::Land,
        ),
        request(
            &format!("MISSIONS/{mission}/sky.wea"),
            format!("missions\\{}\\sky.wea", mission.replace('/', "\\")),
            WearManager::Sky,
        ),
    ]
}

/// The texture entry of a created texture name.
fn cached_texture(system: &World3dSystem, ngi: &FakeNgi, name: &str) -> [u32; 5] {
    let at = ngi
        .creations()
        .iter()
        .position(|(created, _)| created == name)
        .unwrap_or_else(|| panic!("{name} was not created"));
    let texture = ngi.created[at].0;
    *system
        .texture_cache
        .iter()
        .find(|entry| entry[OBJ] == texture)
        .expect("cached")
}

/// AutoDemo's land and sky wears after shade.wea: the creations of
/// capture-20261220-181108 (S38 from World3D +0x4c8b, n = 56..75) at
/// Textures cache entries 1..20 with their flags words, the managers'
/// counts (2 after land1 and land2, 3 after sky), SUN.0 and EFFECT6.0 as
/// texture hits; then fr_l_plant.wea's rows create the 34 of n = 76..109
/// (DEFAULT.0 is a material hit on land2's row now).
#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn autodemo_land_and_sky_wears_from_gog_files() {
    let (root, mut ngi, mut system) = gog_after_shade();
    let requests = gog_land_and_sky(&root, "AutoMAP", "Autodemo.00");
    system
        .load_wear_requests(&mut ngi, requests)
        .expect("land and sky");
    let expected = "B_FOUND.0 00495560, L04.0 0042aac0, L04M.0 00455560, L02.0 0042aac0, \
                    L02M.0 00455560, L00.0 0042aac0, L00M.0 00455560, DEFAULT.0 00400520, \
                    L05.0 0042aac0, L05M.0 00455560, L03.0 0042aac0, L03M.0 00455560, \
                    L01.0 0042aac0, L01M.0 00455560, NEBULA_0.0 00420020, STAR0.0 00655560, \
                    S_03.0 00420020, SUN1.0 0042aae8, SUN.0 00455588, EFFECT6.0 004200f8";
    let created = |ngi: &FakeNgi, from: usize| {
        ngi.creations()[from..]
            .iter()
            .map(|(name, flags)| format!("{name} {flags:08x}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        created(&ngi, 1),
        expected.split(", ").map(str::trim).collect::<Vec<_>>()
    );
    assert_eq!(system.texture_count, 21);
    for (j, entry) in system.texture_cache[1..21].iter().enumerate() {
        assert_eq!(entry[OBJ], FIRST_TEXTURE + 0x100 * (j as u32 + 1));
    }
    assert_eq!(system.material_refs, 3);
    assert_eq!(system.wear_sets.len(), 3);
    assert_eq!(system.wear_sets[1].len(), 2);
    assert_eq!(cached_texture(&system, &ngi, "SUN.0")[REFS], 3);
    assert_eq!(cached_texture(&system, &ngi, "EFFECT6.0")[REFS], 2);

    let plant = system
        .vfs_wear_request(b"fortif.rlb", b"fr_l_plant.wea", WearManager::Object(0))
        .expect("fr_l_plant.wea");
    // The rows only (0x3f80 @0x409a..: 0x4310 per row); its LIGHTMAPS
    // rows need LightMap.lib, which this fake does not serve.
    for row in &plant.rows {
        system.material_4310(&mut ngi, row).expect("material");
    }
    let plant = "PLT_02.0 00495560, PG_25.0 00495578, PLT_03.0 00495560, GEN_05.0 00495560, \
                 PG_24.0 00495578, S4.0 00495560, S0A1.0 00495560, \
                 GEN_09.0 00495560, PG27.0 004d55c8, PLT_01.0 00485560, MN_01.0 00495560, \
                 PG04.0 004d5560, S0A2.0 00495560, RL_20.0 00485560, NP13.0 004d5560, \
                 S6.0 00485560, COMP_2.0 00495560, PG11.0 004d5578, S12N2.0 00485560, \
                 GEN_08.0 00481560, PG12.0 00495560, PG07.0 00495560, PG30.0 004d5570, \
                 S10.0 00485560, PG23.0 004555b8, SUN4.0 00420058, GEN_06.0 00495560, \
                 RBW_3.0 00485560, S7.0 00495560, RB_04.0 00485560, S3.0 00495560, \
                 GEN_10.0 00485560, DD2.0 00495560, RL_21.0 00485560";
    assert_eq!(
        created(&ngi, 21),
        plant.split(", ").map(str::trim).collect::<Vec<_>>()
    );
}

/// FINAL (CAMPAIGN.05 Mission.02, map FINAL) after shade.wea: land1's ten
/// creations (MTP_01.0 of B_MTP_01 an 8888 source with attr bit 1, the
/// lava's LAV00.0), land2's DEFAULT.0, L13.0, L13M.0 with its rows 2..4
/// material hits, ENV_NLAVA_M's LAV07.0 .. LAV01.0 with LAV00.0 a texture
/// hit, then the sky's six (spec S4b section 7, simulated: no capture).
#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn final_land_and_sky_wears_from_gog_files() {
    let (root, mut ngi, mut system) = gog_after_shade();
    let requests = gog_land_and_sky(&root, "FINAL", "CAMPAIGN/CAMPAIGN.05/Mission.02");
    system
        .load_wear_requests(&mut ngi, requests)
        .expect("land and sky");
    let names = ngi
        .creations()
        .into_iter()
        .skip(1)
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "MTP_01.0",
            "L35.0",
            "L35M.0",
            "L34.0",
            "L34M.0",
            "L14.0",
            "L14M.0",
            "L37.0",
            "L37M.0",
            "LAV00.0",
            "DEFAULT.0",
            "L13.0",
            "L13M.0",
            "LAV07.0",
            "LAV06.0",
            "LAV05.0",
            "LAV04.0",
            "LAV03.0",
            "LAV02.0",
            "LAV01.0",
            "NEBULA_3.0",
            "STAR0.0",
            "S_03.0",
            "SUN1.0",
            "SUN.0",
            "EFFECT6.0",
        ]
    );
    let flags = |name: &str| {
        ngi.creations()
            .into_iter()
            .find(|(created, _)| created == name)
            .map(|(_, flags)| flags)
    };
    assert_eq!(flags("MTP_01.0"), Some(0x0049_5560));
    assert_eq!(flags("LAV00.0"), Some(0x0040_5560));
    assert_eq!(system.texture_count, 27);
    // land2's rows 2..4 (L13, ENV_LAVA_BOT, L13) are material hits.
    let land2 = &system.wear_sets[1][1];
    let land1 = &system.wear_sets[1][0];
    assert_eq!(land2.material_indices()[2], land2.material_indices()[1]);
    assert_eq!(land2.material_indices()[4], land2.material_indices()[1]);
    assert_eq!(land2.material_indices()[3], land1.material_indices()[3]);
    assert_eq!(cached_texture(&system, &ngi, "LAV00.0")[REFS], 9);
    assert_eq!(system.material_refs, 3);
}

#[test]
fn frame_clock_is_published_before_sweep_and_only_when_running() {
    use fparkan_world::game_time::GameTime;
    let mut system = opened(Arc::new(MemoryVfs::default()));
    let mut ngi = FakeNgi::default();
    system.texture_cache[0] = [7, 10, 3, 1, 0x1234];
    system.texture_count = 1;
    let mut time = GameTime {
        mode: u32::MAX,
        pause_start: 5,
        clock_ms: 123,
        game_ms: 123,
        ..Default::default()
    };
    system
        .calculate_game_139a0(&mut ngi, &mut time, || panic!("paused frame sampled time"))
        .unwrap();
    assert!(ngi.frame_events.is_empty());
    time.pause_start = 0;
    system
        .calculate_game_139a0(&mut ngi, &mut time, || 100000)
        .unwrap();
    assert_eq!(ngi.frame_events, [("clock", 100000), ("release", 10)]);
    assert_eq!(system.texture_count, 0);

    // A running frame still publishes the clock when the sweep is not due.
    system.texture_cache[0] = [7, 11, 3, 1, 0x1234];
    system.texture_count = 1;
    system
        .calculate_game_139a0(&mut ngi, &mut time, || 100001)
        .unwrap();
    assert_eq!(
        ngi.frame_events,
        [("clock", 100000), ("release", 10), ("clock", 100001)]
    );
    assert_eq!(system.texture_count, 1);
    assert_eq!(system.texture_cache[0], [7, 11, 3, 1, 0x1234]);
    assert_eq!(time.last_sweep_ms, 100000);

    let mut system = opened(Arc::new(MemoryVfs::default()));
    let mut ngi = FakeNgi {
        queue_clock_error: Some("no Ngi32 state"),
        ..Default::default()
    };
    system.texture_cache[0] = [7, 10, 3, 1, 0x1234];
    system.texture_count = 1;
    let mut time = GameTime {
        mode: u32::MAX,
        ..Default::default()
    };
    assert_eq!(
        system.calculate_game_139a0(&mut ngi, &mut time, || 100000),
        Err("no Ngi32 state".to_owned())
    );
    assert_eq!(ngi.frame_events, [("clock", 100000)]);
    assert_eq!(system.texture_count, 1);
    assert_eq!(time.last_sweep_ms, 0);
}

#[test]
fn texture_sweep_vectors() {
    use fparkan_world::game_time::GameTime;
    const FREE: [u32; 5] = [u32::MAX, 0, 0, 0, 0];
    let entry = |stamp, obj| [7, obj, 3, stamp, 0x1234];
    let live = [7, 10, 0, 0, 0x1234];
    // S1: the paused branch must not update clock or cache.
    let mut system = opened(Arc::new(MemoryVfs::default()));
    let mut ngi = FakeNgi::default();
    system.texture_cache[0] = entry(1, 10);
    system.texture_count = 1;
    let mut time = GameTime {
        mode: u32::MAX,
        pause_start: 5,
        clock_ms: 123,
        game_ms: 123,
        ..Default::default()
    };
    let original_time = time;
    system
        .calculate_game_139a0(&mut ngi, &mut time, || 100000)
        .unwrap();
    assert_eq!(time, original_time);
    assert_eq!(system.texture_cache[0], entry(1, 10));
    assert_eq!(system.texture_count, 1);
    assert!(ngi.released.is_empty());

    // S2-S18. The SBB SF test precedes the JG test. S11 enters the sweep
    // using a sign-extended negative last word and takes the e<0 branch.
    // S12's high word is positive, and S17/S18 have SF=0, OF=1 so the
    // low word alone is compared against 60000.
    // (case, offset, last, t, entries, expected last, count, entries, releases)
    #[rustfmt::skip]
    let cases = [
        ("S2", 0, 0, 20000, vec![entry(1, 10)], 0, 1, vec![entry(1, 10)], vec![]),
        ("S3", 0, 0, 20001, vec![entry(1, 10)], 20001, 1, vec![entry(1, 10)], vec![]),
        ("S4", 0, 50000, 40000, vec![entry(1, 10)], 50000, 1, vec![entry(1, 10)], vec![]),
        ("S5", 0, 0x8000_0000, 0x8000_0000, vec![entry(1, 10)], 0x8000_0000, 0, vec![FREE], vec![10]),
        ("S6", 0x1_0000_0000, 0, 0, vec![entry(1, 10)], 0, 0, vec![FREE], vec![10]),
        ("S7", 0, 0, 100000, vec![live], 100000, 1, vec![live], vec![]),
        ("S8", 0, 0, 100000, vec![entry(40000, 10)], 100000, 1, vec![entry(40000, 10)], vec![]),
        ("S9", 0, 0, 100000, vec![entry(39999, 10)], 100000, 0, vec![FREE], vec![10]),
        ("S10", 0, 0, 100000, vec![entry(39999, 0)], 100000, 0, vec![FREE], vec![]),
        ("S11", 0, 0xffff_0000, 1000, vec![entry(5000, 10)], 1000, 1, vec![entry(5000, 10)], vec![]),
        ("S12", 0x2_0000_0000, 0, 0x10, vec![entry(0x20, 10)], 0x10, 0, vec![FREE], vec![10]),
        ("S13", 0, 0, 100000, vec![live, live, entry(1, 12)], 100000, 2, vec![live, live, FREE], vec![12]),
        ("S14", 0, 0, 100000, vec![live, entry(1, 11), live], 100000, 3, vec![live, FREE, live], vec![11]),
        ("S15", 0, 0, 100000, vec![live, entry(1, 11), entry(1, 12)], 100000, 2, vec![live, FREE, FREE], vec![11, 12]),
        ("S16", 0, 0, 20001, vec![], 20001, 0, vec![], vec![]),
        ("S17", 0x8000_0000_0000_0000, 1, 0, vec![entry(u32::MAX, 10)], 0, 1, vec![entry(u32::MAX, 10)], vec![]),
        ("S18", 0x8000_0000_0000_0000, 1, 0, vec![entry(0xffff_159f, 10)], 0, 0, vec![FREE], vec![10]),
    ];
    for (label, offset_ms, last_sweep_ms, t, entries, last, count, expected, releases) in cases {
        let mut system = opened(Arc::new(MemoryVfs::default()));
        let mut ngi = FakeNgi::default();
        system.texture_cache[..entries.len()].copy_from_slice(&entries);
        system.texture_count = entries.len() as u32;
        let mut time = GameTime {
            mode: u32::MAX,
            offset_ms,
            last_sweep_ms,
            ..Default::default()
        };
        system
            .calculate_game_139a0(&mut ngi, &mut time, || t)
            .unwrap();
        assert_eq!(
            time.clock_ms,
            offset_ms.wrapping_add(u64::from(t)),
            "{label}"
        );
        assert_eq!(time.game_ms, time.clock_ms as u32, "{label}");
        assert_eq!(time.last_sweep_ms, last, "{label}");
        assert_eq!(system.texture_count, count, "{label}");
        assert_eq!(&system.texture_cache[..entries.len()], expected, "{label}");
        assert_eq!(
            ngi.released.iter().map(|&(obj, _)| obj).collect::<Vec<_>>(),
            releases,
            "{label}"
        );
        assert!(
            ngi.released
                .iter()
                .all(|(_, site)| site.contains("0x13b9e")),
            "{label}"
        );
    }
}

#[test]
fn effect_wear_manager_continuation() {
    let (mut ngi, [l1, l2, l3, _]) = file_wear_libraries();
    let mut system = opened(Arc::new(MemoryVfs::default()));
    system.options_61800(2, 0, 1, true);
    system.material_refs = 1;
    let manager = WearManager::Object(3);
    let wear = |manager, row| WearRequest::new(manager, vec![row], vec![], vec![]);
    system
        .load_wear_requests(
            &mut ngi,
            vec![
                wear(manager, l1.clone()),
                WearRequest::effect(manager, l2.clone()),
            ],
        )
        .unwrap();
    system
        .load_wear_requests(&mut ngi, vec![WearRequest::effect(manager, l3.clone())])
        .unwrap();
    assert_eq!(system.wear_managers, vec![manager]);
    assert_eq!(system.wear_sets[0].len(), 3);
    assert_eq!(system.material_refs, 2);
    let projectile = WearManager::Projectile(0);
    system
        .load_wear_requests(&mut ngi, vec![wear(projectile, l1.clone())])
        .unwrap();
    system
        .load_wear_requests(&mut ngi, vec![wear(projectile, l1)])
        .unwrap();
    assert_eq!(system.wear_managers, vec![manager, projectile, projectile]);
    assert_eq!(system.material_refs, 4);
    let error = system
        .load_wear_requests(
            &mut ngi,
            vec![WearRequest::effect(WearManager::Object(4), l2)],
        )
        .unwrap_err();
    assert!(error.contains("0x6400"));
    assert!(error.contains("Object(4)"));
    assert_eq!(system.wear_managers.len(), 3);
}

#[test]
fn game_files_accepts_win32_interior_backslashes() {
    assert_eq!(
        super::GameFiles::path(br"ui\\ui.lib").as_bytes(),
        b"ui/ui.lib"
    );
    for name in [
        br"\ui\ui.lib".as_slice(),
        br"ui\..\ui.lib",
        br"ui\.\ui.lib",
        br"ui//ui.lib",
        br"ui\ui.lib\\",
        br"C:\ui.lib",
        br"ui:lib",
    ] {
        assert!(std::panic::catch_unwind(|| super::GameFiles::path(name)).is_err());
    }
}

#[test]
fn services_entry_a7f0_vectors() {
    use super::super::services_textures::entry_a7f0;
    let mut ngi = FakeNgi::default();
    ngi.open_services(
        b"map.lib",
        TEXTURES,
        nres(&[("automap.tex", 0, vec![0; 0x20])]),
    );
    for library in [0, TEXTURES] {
        for tag in [0, 2, 3, 5, u32::MAX] {
            assert_eq!(
                entry_a7f0(&mut ngi, tag, 0, b"", library).unwrap(),
                u32::MAX
            );
        }
        for number in [0x8000_0004, u32::MAX] {
            assert_eq!(
                entry_a7f0(&mut ngi, 1, number, b"", library).unwrap(),
                number
            );
        }
    }
    assert_eq!(
        entry_a7f0(&mut ngi, 4, 0, b"automap.tex", 0).unwrap(),
        u32::MAX
    );
    assert!(ngi.services_finds.is_empty());
    assert_eq!(
        entry_a7f0(&mut ngi, 4, 0, b"automap.tex", TEXTURES).unwrap(),
        0
    );
    assert_eq!(
        entry_a7f0(&mut ngi, 4, 0, b"unknown", TEXTURES).unwrap(),
        u32::MAX
    );
    assert_eq!(
        ngi.services_finds,
        [
            (TEXTURES, b"automap.tex".to_vec()),
            (TEXTURES, b"unknown".to_vec())
        ]
    );
    assert!(ngi.modules.is_empty());
}

fn services_test_cfg(bytes: &[u8]) -> MemoryVfs {
    let mut vfs = MemoryVfs::default();
    vfs.insert(super::GameFiles::path(b"test.cfg"), Arc::from(bytes));
    vfs
}

#[test]
fn services_groups_call_order_and_cleanup() {
    use super::super::services_textures::ServicesTextures;
    let mut ngi = FakeNgi::default();
    ngi.open_services(
        br"z\\ui.lib",
        TEXTURES,
        nres(&[
            ("automap.tex", 0, vec![0; 0x20]),
            ("second", 0, vec![0; 0x28]),
        ]),
    );
    ngi.open_services(
        b"alpha.lib",
        MATERIALS,
        nres(&[("other", 0, vec![0; 0x30])]),
    );
    ngi.services_renderer_answers.extend([1, 0, 1, 1, 1, 1, 1]);
    ngi.services_texture_answers.extend([
        Ok(FIRST_TEXTURE),
        Ok(0),
        Ok(FIRST_TEXTURE + 0x200),
        Ok(FIRST_TEXTURE + 0x300),
        Ok(FIRST_TEXTURE + 0x400),
        Ok(FIRST_TEXTURE + 0x500),
        Ok(FIRST_TEXTURE + 0x600),
    ]);
    let vfs = services_test_cfg(
        br#"
object sounds
  DESC = "resource"
  type = 4
  unsupported not parsed
end
object textures
  A = 0
  libType = "SiNgLe" # comment
  unknown = "missing"
  SkipIndex = -1
  NoRenderer = 1
  NoTexture = 1
  desc = "Resource"
  library = "z\\ui.lib"
  TYPE = 1
  Desc = "ignored duplicate"
  type = 4
  LIBRARY = "ignored.lib"
  LibType = "multi"
  a = "automap.tex"
  A = 1
end
object second
  desc = "resource"
  type = 1
  library = "z\\ui.lib"
  libtype = "multi"
  A = 0
end
object third
  desc = "resource"
  type = 1
  library = "alpha.lib"
  Last = "other"
end
object empty
  desc = "resource"
  type = 1
  library = "missing.lib"
  ignored = 0
end
"#,
    );
    let mut services = ServicesTextures::default();
    services.load_cfg(&mut ngi, &vfs, "test.cfg").unwrap();
    assert_eq!(
        ngi.services_opens,
        [
            (br"z\\ui.lib".to_vec(), 8),
            (b"alpha.lib".to_vec(), 0),
            (b"missing.lib".to_vec(), 0),
        ]
    );
    assert_eq!(ngi.services_renderer_calls, 7);
    assert_eq!(
        ngi.services_finds,
        [
            (TEXTURES, b"missing".to_vec()),
            (TEXTURES, b"automap.tex".to_vec()),
            (MATERIALS, b"other".to_vec()),
        ]
    );
    assert_eq!(
        ngi.calls,
        [
            (0x18, TEXTURES, 0),
            (0x10, TEXTURES, 0),
            (0x18, TEXTURES, 1),
            (0x10, TEXTURES, 1),
            (0x18, TEXTURES, 0),
            (0x10, TEXTURES, 0),
            (0x18, TEXTURES, 1),
            (0x10, TEXTURES, 1),
            (0x18, TEXTURES, 0),
            (0x10, TEXTURES, 0),
            (0x18, MATERIALS, 0),
            (0x10, MATERIALS, 0),
        ]
    );
    assert_eq!(
        ngi.created,
        [
            (FIRST_TEXTURE, TEXTURES + 0x10, 0x00400020, 0),
            (0, TEXTURES + 0x30, 0x00400028, 0),
            (FIRST_TEXTURE + 0x200, TEXTURES + 0x10, 0x00400020, 0),
            (FIRST_TEXTURE + 0x300, TEXTURES + 0x30, 0x00400028, 0),
            (FIRST_TEXTURE + 0x400, TEXTURES + 0x10, 0x00400020, 0),
            (FIRST_TEXTURE + 0x500, MATERIALS + 0x10, 0x00400030, 0),
        ]
    );
    assert_eq!(services.texture_a350(b"A"), FIRST_TEXTURE + 0x300);
    assert_eq!(services.texture_a350(b"a"), FIRST_TEXTURE + 0x200);
    assert_eq!(services.texture_a350(b"unknown"), 0);
    assert_eq!(services.texture_a350(b"Last"), FIRST_TEXTURE + 0x500);
    assert!(ngi.modules.is_empty());
    services.release(&mut ngi).unwrap();
    assert_eq!(
        ngi.released.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
        [
            FIRST_TEXTURE + 0x300,
            FIRST_TEXTURE + 0x200,
            FIRST_TEXTURE + 0x400,
            FIRST_TEXTURE + 0x500,
        ]
    );
    assert_eq!(ngi.services_library_releases, [MATERIALS, TEXTURES]);
    assert_eq!(services.texture_a350(b"A"), 0);
}

#[test]
fn services_partial_group_cleanup_after_bridge_error() {
    use super::super::services_textures::ServicesTextures;
    let mut ngi = FakeNgi::default();
    ngi.open_services(
        b"ui.lib",
        TEXTURES,
        nres(&[("automap.tex", 0, vec![0; 0x20])]),
    );
    ngi.services_texture_answers
        .extend([Ok(FIRST_TEXTURE), Err("create failed".to_string())]);
    let vfs = services_test_cfg(
        br#"
object textures
 desc = "resource"
 type = 1
 library = "ui.lib"
 one = "automap.tex"
 two = 0
end
"#,
    );
    let mut services = ServicesTextures::default();
    let error = services.load_cfg(&mut ngi, &vfs, "test.cfg").unwrap_err();
    assert_eq!(error, "create failed");
    assert!(ngi.modules.is_empty());
    services.release(&mut ngi).unwrap();
    assert_eq!(
        ngi.released.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
        [FIRST_TEXTURE]
    );
    assert_eq!(ngi.services_library_releases, [TEXTURES]);

    let vfs = services_test_cfg(
        br#"
object textures
 desc = "resource"
 type = 1
 library = "ui.lib"
 broken = true
end
"#,
    );
    let error = services.load_cfg(&mut ngi, &vfs, "test.cfg").unwrap_err();
    assert!(error.contains("services.dll RVA 0x92a0"));
    services.release(&mut ngi).unwrap();
    assert!(ngi.modules.is_empty());
}

#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn services_groups_from_gog_cfgs() {
    use super::super::services_textures::ServicesTextures;
    let root =
        std::path::PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let vfs = DirectoryVfs::new(&root);
    let mut ngi = FakeNgi::default();
    const BACK: u32 = 0x3000_0000;
    ngi.open_services(
        br"ui\\ui.lib",
        TEXTURES,
        std::fs::read(root.join("ui/ui.lib")).unwrap(),
    );
    ngi.open_services(
        br"ui\minimap.lib",
        MATERIALS,
        std::fs::read(root.join("ui/minimap.lib")).unwrap(),
    );
    ngi.open_services(
        br"ui\\ui_back.lib",
        BACK,
        std::fs::read(root.join("ui/ui_back.lib")).unwrap(),
    );
    let mut services = ServicesTextures::default();
    let keys = [
        (b"icons".as_slice(), 0),
        (b"page1", 1),
        (b"page3", 2),
        (b"page4", 3),
        (b"page5", 4),
        (b"page6", 5),
        (b"page7", 6),
        (b"page9", 7),
        (b"new_ui1", 9),
        (b"ui_menu", 10),
        (b"ui_menu3", 11),
    ];
    let check = |ngi: &FakeNgi, at: usize, base: u32, index: u32, row: u32| {
        let (texture, src, flags, palette) = ngi.created[at];
        assert_eq!(src, base + 0x10 + 0x20020 * index);
        assert_eq!((flags, palette), (0x00420020, 0));
        assert_eq!(ngi.ngi_word(texture + 0x58), Some(row));
    };
    services
        .load_cfg(&mut ngi, &vfs, "ui/game_resources.cfg")
        .unwrap();
    assert_eq!(ngi.created.len(), keys.len());
    assert_eq!(ngi.services_opens, [(br"ui\\ui.lib".to_vec(), 0)]);
    for (at, (key, index)) in keys.into_iter().enumerate() {
        check(&ngi, at, TEXTURES, index, 4);
        assert_eq!(services.texture_a350(key), ngi.created[at].0);
    }
    services.release(&mut ngi).unwrap();

    let mut cfgs = vfs
        .list(&super::GameFiles::path(b"MISSIONS"))
        .unwrap()
        .into_iter()
        .map(|entry| entry.path)
        .filter(|path| path.as_str().to_ascii_lowercase().ends_with("/mission.cfg"))
        .collect::<Vec<_>>();
    cfgs.sort_by_key(|cfg| cfg.as_str().to_ascii_lowercase());
    let indices = [
        0, 37, 38, 39, 40, 38, 50, 10, 41, 48, 44, 49, 15, 45, 47, 31, 43, 51, 46, 9, 43, 52, 33,
        34, 35, 36, 33, 26, 24,
    ];
    assert_eq!(cfgs.len(), indices.len());
    for (cfg, index) in cfgs.iter().zip(indices) {
        let at = ngi.created.len();
        services.load_cfg(&mut ngi, &vfs, cfg.as_str()).unwrap();
        assert_eq!(ngi.created.len(), at + 1, "{}", cfg.as_str());
        check(&ngi, at, MATERIALS, index, 2);
        assert_eq!(services.texture_a350(b"minimap"), ngi.created[at].0);
        services.release(&mut ngi).unwrap();
    }

    let at = ngi.created.len();
    services
        .load_cfg(&mut ngi, &vfs, "ui/menu_resources.cfg")
        .unwrap();
    assert_eq!(ngi.created.len(), at + 42);
    for (offset, (key, index)) in [
        (b"page10".as_slice(), 8),
        (b"new_ui1", 9),
        (b"ui_shell1", 12),
        (b"ui_shell2", 13),
        (b"ui_shell3", 14),
    ]
    .into_iter()
    .enumerate()
    {
        check(&ngi, at + offset, TEXTURES, index, 4);
        assert_eq!(services.texture_a350(key), ngi.created[at + offset].0);
    }
    for (offset, index) in (0..32).chain(25..30).enumerate() {
        check(
            &ngi,
            at + 5 + offset,
            BACK,
            index,
            if index >= 30 { 4 } else { 2 },
        );
    }
    for (offset, key) in [
        b"Buy_lu".as_slice(),
        b"Buy_ru",
        b"Buy_ld",
        b"Buy_rd",
        b"Buy_side",
    ]
    .into_iter()
    .enumerate()
    {
        let texture = services.texture_a350(key);
        assert_eq!(texture, ngi.created[at + 37 + offset].0);
        assert_ne!(texture, ngi.created[at + 30 + offset].0);
    }
    services.release(&mut ngi).unwrap();
    assert!(ngi.modules.is_empty());
}
