use super::*;

/// Replay the two AutoDemo lightmap misses and hits recorded at World3D
/// 0x4cb0 through the wear loader used by load_wears. The renderer is a
/// recorder; the wear text and library entries come from the GOG files.
#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn autodemo_lightmap_cache_matches_capture() {
    const LIGHTMAPS: u32 = 0x5100_0000;
    let root =
        std::path::PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let read =
        |name: &str| std::fs::read(root.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let lightmaps = read("LightMap.lib");
    let length = lightmaps.len() as u32;
    let mut ngi = FakeNgi::default();
    ngi.open(TEXTURES, read("Textures.lib"));
    ngi.open(MATERIALS, read("Material.lib"));
    ngi.open(LIGHTMAPS, lightmaps);
    let mut system = opened(Arc::new(DirectoryVfs::new(&root)));
    system.lightmaps = LIGHTMAPS;

    let requests = [
        (b"fr_l_plant.wea".as_slice(), WearManager::Object(0)),
        (b"fr_l_plant.wea".as_slice(), WearManager::Object(1)),
        (b"fr_l_gener.wea".as_slice(), WearManager::Object(2)),
        (b"fr_l_gener.wea".as_slice(), WearManager::Object(3)),
    ]
    .into_iter()
    .map(|(wear, manager)| system.vfs_wear_request(b"fortif.rlb", wear, manager))
    .collect::<Result<Vec<_>, _>>()
    .expect("wears");
    system
        .load_wear_requests(&mut ngi, requests)
        .expect("load wears");

    let indices = system
        .wear_sets
        .iter()
        .flatten()
        .map(|request| request.lightmap_indices().to_vec())
        .collect::<Vec<_>>();
    assert_eq!(indices, [vec![0], vec![0], vec![1], vec![1]]);
    assert_eq!(system.lightmap_count, 2);
    let cache = &system.lightmap_cache;
    // capture-20261213-220617: library indices 23 and 14, refs 2,
    // pending 0, EDX 0x200000. The texture handles are port-local.
    for (entry, library_index) in cache[..2].iter().zip([23, 14]) {
        assert_eq!(
            (entry[0], entry[2], entry[3], entry[4]),
            (library_index, 2, 0, 0x20_0000)
        );
    }
    assert_ne!(cache[0][1], cache[1][1]);

    let calls = ngi
        .calls
        .iter()
        .filter(|&&(_, library, _)| library == LIGHTMAPS)
        .copied()
        .collect::<Vec<_>>();
    // Size is queried on hits too; data and creation occur only on misses.
    assert_eq!(
        calls,
        [
            (0x10, LIGHTMAPS, 23),
            (0x18, LIGHTMAPS, 23),
            (0x10, LIGHTMAPS, 23),
            (0x10, LIGHTMAPS, 14),
            (0x18, LIGHTMAPS, 14),
            (0x10, LIGHTMAPS, 14),
        ]
    );
    let creations = ngi
        .created
        .iter()
        .filter(|&&(_, src, _, _)| src >= LIGHTMAPS && src - LIGHTMAPS < length)
        .map(|&(texture, src, flags, palette)| (texture, src - LIGHTMAPS, flags, palette))
        .collect::<Vec<_>>();
    assert_eq!(
        creations,
        [
            (cache[0][1], 0x2682f0, 0x0062_0020, 0),
            (cache[1][1], 0x1781d0, 0x0062_0020, 0),
        ]
    );
}
