use std::panic::{catch_unwind, AssertUnwindSafe};

use super::started_textures;

// Terrain.dll @0xece4..0xed07 and @0x1007f..0x1008a, R rows of s7m22-scene.log.
const LANDSCAPE_RENDERER_VECTORS: &str = r#"
R 1 0 0 3a849000 7c18 3a849000 7c20 2 1 3a849000 1 3a849000
R 1 0 1 0 7c18 0 7c20 1 0 0 1 0
R 2 0 0 3a849000 7c18 3a849000 7c20 3 2 3a849000 2 3a849000
R 29 0 0 3a849000 7c18 3a849000 7c20 2a 29 3a849000 29 3a849000
R 2b 0 0 3a849000 7c18 3a849000 7c20 2c 2b 3a849000 2b 3a849000
R 2b 76543210 1 0 7654ae28 0 7654ae30 2b 0 0 2b 0
R 2c 0 0 3a849000 7c18 3a849000 7c20 2d 2c 3a849000 2c 3a849000
R 2d 0 0 3a849000 7c18 3a849000 7c20 2e 2d 3a849000 2d 3a849000
R 35 f0000000 0 3a849000 f0007c18 3a849000 f0007c20 36 35 3a849000 35 3a849000
R 7ffffffe 0 0 3a849000 7c18 3a849000 7c20 7fffffff 7ffffffe 3a849000 7ffffffe 3a849000
R 7ffffffe f0000000 1 0 f0007c18 0 f0007c20 7ffffffe 0 0 7ffffffe 0
R 7fffffff 0 0 3a849000 7c18 3a849000 7c20 80000000 7fffffff 3a849000 7fffffff 3a849000
R 7fffffff 76543210 1 0 7654ae28 0 7654ae30 7fffffff 0 0 7fffffff 0
R 7fffffff f0000000 0 3a849000 f0007c18 3a849000 f0007c20 80000000 7fffffff 3a849000 7fffffff 3a849000
R 7fffffff f0000000 1 0 f0007c18 0 f0007c20 7fffffff 0 0 7fffffff 0
"#;

const BASE: u32 = 0x3a840000;
const RENDERER: u32 = 0x3a849000;

fn check_landscape_renderer_vectors<'a>(vectors: impl Iterator<Item = &'a str>) -> usize {
    let mut count = 0;
    for row in vectors {
        let row = row.trim();
        let mut words = row
            .strip_prefix("R ")
            .expect("renderer row")
            .split_ascii_whitespace();
        let [refs, pad, mode, eax, previous_slot, stored, next_slot, refs_open, eax_close, slot_end, refs_end, renderer_end]: [u32; 12] =
            std::array::from_fn(|_| u32::from_str_radix(words.next().expect("vector word"), 16).unwrap());
        assert!(words.next().is_none(), "{row}");
        let (mut dx7, mut ngi) = started_textures();
        let mut renderer = ngi.heap.blocks[&ngi.drivers.renderer].clone();
        renderer[1] = refs;
        ngi.heap.blocks.insert(RENDERER, renderer);
        ngi.drivers.renderer = if mode == 1 { 0 } else { RENDERER };
        let mut landscape = vec![0; 0x7d40 / 4];
        for offset in [0x7c18, 0x7c1c, 0x7c20] {
            landscape[offset / 4] = pad.wrapping_add(offset as u32);
        }
        ngi.heap.blocks.insert(BASE, landscape);
        let mut expected = ngi.heap.clone();
        let globals = ngi.globals.clone();
        let stack = ngi.terrain_view.stack;
        let objects = dx7.live_objects();
        let calls = dx7.release_log.len();

        let result = catch_unwind(AssertUnwindSafe(|| ngi.bind_landscape_renderer_ece4(BASE)));
        let slot = ngi.heap.word(BASE + 0x7c1c, 0xece9);
        if mode == 1 {
            let panic = result.expect_err(row);
            let error = panic.downcast_ref::<String>().expect("renderer panic");
            assert!(error.contains("Terrain.dll RVA 0xed02"), "{row}: {error}");
            // The original trace stops before 0x4fe60 and does not call Release.
            assert_eq!((slot, slot), (eax, eax_close), "{row}");
        } else {
            assert_eq!(result.unwrap(), eax, "{row}");
        }
        assert_eq!(
            [
                ngi.heap.word(BASE + 0x7c18, 0),
                slot,
                ngi.heap.word(BASE + 0x7c20, 0),
                ngi.heap.word(RENDERER + 4, 0x10180),
            ],
            [previous_slot, stored, next_slot, refs_open],
            "{row}",
        );
        expected.set_word(BASE + 0x7c1c, stored, 0xece9);
        expected.set_word(RENDERER + 4, refs_open, 0x10180);
        assert_eq!(ngi.heap, expected, "{row}");

        if mode == 0 {
            assert_eq!(
                ngi.release_landscape_renderer_1007f(&mut dx7, BASE + 4),
                eax_close,
                "{row}"
            );
        }
        assert_eq!(ngi.heap.word(BASE + 0x7c1c, 0x1007f), slot_end, "{row}");
        assert_eq!(ngi.heap.word(RENDERER + 4, 0x7d83), refs_end, "{row}");
        assert_eq!(ngi.drivers.renderer, renderer_end, "{row}");
        expected.set_word(BASE + 0x7c1c, slot_end, 0xece9);
        expected.set_word(RENDERER + 4, refs_end, 0x7d8c);
        assert_eq!(ngi.heap, expected, "{row}");
        assert_eq!(ngi.globals, globals, "{row}");
        assert_eq!(ngi.terrain_view.stack, stack, "{row}");
        assert_eq!(dx7.live_objects(), objects, "{row}");
        assert_eq!(dx7.release_log.len(), calls, "{row}");
        count += 1;
    }
    count
}

#[test]
fn landscape_renderer_matches_original_vectors() {
    let rows = LANDSCAPE_RENDERER_VECTORS
        .lines()
        .filter(|line| !line.is_empty());
    assert_eq!(check_landscape_renderer_vectors(rows), 15);
}

#[test]
#[ignore = "requires the original GOG landscape renderer trace (FPARKAN_S7M22_SCENE)"]
fn landscape_renderer_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M22_SCENE").expect("landscape renderer trace path");
    let trace = std::fs::read_to_string(path).expect("landscape renderer trace");
    let (vectors, end) = trace
        .trim_end()
        .rsplit_once('\n')
        .expect("trace terminator");
    assert_eq!(end, "OK 616");
    let mut rows = vectors.lines();
    for _ in 0..556 {
        assert!(rows.next().is_some_and(|row| row.starts_with("C ")));
    }
    assert_eq!(check_landscape_renderer_vectors(rows), 60);
}
