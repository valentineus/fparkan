//! The cache logic of the World3D stand-ins 0x4310, 0x4b10, 0x2ed0 and of
//! stdCloseGame's texture loop, on libraries the test serves without a
//! renderer: NRes files answered through fparkan-nres (the functions the
//! library slots +0x0c, +0x10, +0x14 and +0x18 of Ngi32 are ported on), and
//! a renderer slot +0x38 that hands out numbered textures.

use std::collections::BTreeMap;
use std::sync::Arc;

use fparkan_nres::{decode, EntryId, NresDocument, ReadProfile};
use fparkan_vfs::{DirectoryVfs, MemoryVfs, Vfs};

use super::world3d_textures::{MaterialEntry, WearRow, FLAGS, IDX, OBJ, REFS, STAMP};
use super::{NgiCalls, World3dSystem};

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
struct FakeNgi {
    modules: BTreeMap<u32, Arc<[u8]>>,
    libraries: Vec<Library>,
    /// (texture, src, flags, palette) of each renderer slot +0x38 call.
    created: Vec<(u32, u32, u32, u32)>,
    /// (texture, site) of each texture Release.
    released: Vec<(u32, String)>,
    /// Every library call but the finds: (slot, library, index).
    calls: Vec<(u32, u32, u32)>,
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
        panic!("library Release of {library:#x}")
    }

    fn ngi_create_texture_38(&mut self, src: u32, flags: u32, palette: u32) -> Result<u32, String> {
        let texture = FIRST_TEXTURE + 0x100 * self.created.len() as u32;
        self.created.push((texture, src, flags, palette));
        Ok(texture)
    }

    fn ngi_texture_release_04(&mut self, texture: u32, site: &str) -> Result<u32, String> {
        self.released.push((texture, site.to_string()));
        Ok(0)
    }

    fn ngi_font_release_04(&mut self, font: u32) -> Result<u32, String> {
        panic!("font Release of {font:#x}")
    }

    fn ngi_palette_release_04(&mut self, palette: u32) -> Result<u32, String> {
        panic!("palette Release of {palette:#x}")
    }

    fn ngi_word(&self, address: u32) -> Option<u32> {
        self.libraries.iter().find_map(|library| {
            let at = address.checked_sub(library.base)? as usize;
            let bytes = library.bytes.get(at..at + 4)?;
            Some(u32::from_le_bytes(bytes.try_into().expect("4 bytes")))
        })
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
    system.options_b130_aa04(2, 0);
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
fn render_quality_below_two_is_an_error() {
    let mut ngi = FakeNgi::default();
    ngi.open(TEXTURES, nres(&[("T1.0", 0, vec![0; 8])]));
    let (row, entry) = material("MA", 0, &["T1.0"]);
    ngi.open(MATERIALS, nres(&[entry]));
    for (quality, bits) in [(0, 0x4000_0000), (1, 0x2000_0000)] {
        let mut system = opened(Arc::new(MemoryVfs::default()));
        system.options_b130_aa04(quality, 1);
        assert_eq!((system.quality_10795110, system.option_100234e8), (bits, 1));
        let error = system
            .material_4310(&mut ngi, &row)
            .expect_err("mip-skip flags");
        assert!(
            error.starts_with("World3D.dll RVA 0x4b10: RENDER_QUALITY below 2"),
            "{error}"
        );
    }
    // Any other value calls nothing: the words keep the image's values,
    // then option 0x6d.
    let mut system = opened(Arc::new(MemoryVfs::default()));
    system.options_b130_aa04(3, 0);
    assert_eq!((system.quality_10795110, system.option_100234e8), (0, 0));
    assert!(ngi.created.is_empty());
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
    system.options_b130_aa04(2, 0);
    system.technique6_107951ac = 0;
    let load = |system: &mut World3dSystem, ngi: &mut FakeNgi, archive: &str, wear: &str| {
        let before = ngi.created.len();
        let request = system
            .vfs_wear_request(archive.as_bytes(), wear.as_bytes(), 0)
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
