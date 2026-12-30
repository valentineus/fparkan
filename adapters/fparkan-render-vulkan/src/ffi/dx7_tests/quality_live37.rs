use super::*;

#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn gog_plant_quality_reaches_texture_surfaces() {
    use fparkan_x87::ngi32::resfile::{
        data_11f80, entry_size_11f50, find_11e60, open_res_file_11a70,
    };
    use fparkan_x87::ngi32::texture_object::release_heap;
    use std::sync::Arc;

    let root = std::env::var("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT");
    let file: Arc<[u8]> = Arc::from(
        std::fs::read(std::path::Path::new(&root).join("Textures.lib")).expect("Textures.lib"),
    );
    let (mut dx7, mut ngi) = started_textures();
    dx7.set_files(Arc::new(TestFiles(
        [(&b"Textures.lib"[..], Arc::clone(&file))]
            .into_iter()
            .collect(),
    )));
    let names = 0x1010_3958;
    ngi.heap
        .map_module(names, Arc::from(&b"Textures.lib\0PLT_02.0\0"[..]));
    let library = open_res_file_11a70(&mut ngi.res_files, &mut ngi.heap, &mut dx7, names);
    assert_ne!(library, 0);
    let index = find_11e60(&mut ngi.documents, &ngi.heap, library, names + 13);
    assert_eq!(index, 150);
    let size = entry_size_11f50(&mut ngi.documents, &ngi.heap, library, index);
    assert_eq!(size, 0x15560);
    let src = data_11f80(&mut ngi.documents, &mut ngi.heap, library, index, 1);
    let view = ngi.heap.word(library + 8, 0);
    let at = (src - view) as usize;
    let header: Vec<u32> = file[at..at + 0x20]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| u32::from_le_bytes(b))
        .collect();
    assert_eq!(
        [header[0], header[1], header[2], header[3], header[7]],
        [0x6d78_6554, 128, 128, 6, 0x22b8]
    );

    // World3D 0x4c88 quality words, Ngi32 0xf580 skips 1 or 0 levels.
    // The expected texels are computed from the selected file mip directly.
    for (quality, skip, side, levels) in [
        (0x4000_0000, 1_u32, 64_u32, 4_usize),
        (0x2000_0000, 0, 128, 5),
    ] {
        let pixels = at + 0x20 + if skip == 1 { 128 * 128 * 4 } else { 0 };
        let mut cursor = pixels;
        let expected: Vec<Vec<u16>> = (0..levels)
            .map(|level| {
                let extent = (side >> level) as usize;
                let end = cursor + extent * extent * 4;
                let texels = file[cursor..end]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| {
                        let [blue, green, red, _] = *b;
                        ((u16::from(red) >> 3) << 11)
                            | ((u16::from(green) >> 2) << 5)
                            | (u16::from(blue) >> 3)
                    })
                    .collect();
                cursor = end;
                texels
            })
            .collect();
        let [texture, _, _] = check_wear_texture(
            &mut dx7,
            &mut ngi,
            src,
            quality | size | 0x80000 | 0x400000,
            side,
            2,
            &[base_record(side)],
            &expected,
        );
        assert_eq!(ngi.heap.word(texture + 0x48, 0), view + pixels as u32);
        assert_eq!(ngi.heap.word(texture + 0x44, 0), 6 - skip);
        assert_eq!(
            release_heap(&mut ngi.lists, &mut ngi.heap, &mut dx7, texture),
            0
        );
    }
}
