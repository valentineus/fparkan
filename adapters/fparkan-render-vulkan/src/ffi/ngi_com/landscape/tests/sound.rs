use std::panic::{catch_unwind, AssertUnwindSafe};

use super::started_textures;

// GOG Terrain.dll @0xed07..0xed4c, @0x100b6..0x100c1 and
// @0x101d8..0x101e3. The rows are from s7m21-land.log.
const LANDSCAPE_SOUND_VECTORS: &str = r#"
L 0 1 1 0 1 0 0 0 3d600400 2 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 32912a8 0 0 1 1 0 0 1 3d600400 3d600200 13579ace 3d600200
L 0 1 1 3d600500 1 0 0 0 3d600400 2 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 32912a8 3d600500 0 1 1 3d600500 0 1 3d600400 3d600200 13579ace 3d600200
L 0 1 2 0 1 0 0 0 3d600400 2 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 32912a8 0 1 1 1 3d600400 1 0 3d600400 3d600200 13579ace 3d600200
L 0 2 1 0 1 0 0 0 3d600400 3 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 32912a8 0 0 2 2 0 0 1 3d600400 3d600200 13579ace 3d600200
L 0 2 2 3d600500 1 0 0 0 3d600400 3 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 32912a8 3d600500 1 2 2 3d600400 1 0 3d600400 3d600200 13579ace 3d600200
L 0 7fffffff 1 3d600500 1 0 0 0 3d600400 80000000 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 32912a8 3d600500 0 7fffffff 7fffffff 3d600500 0 1 3d600400 3d600200 13579ace 3d600200
L 1 1 1 0 1 0 0 0 3d600400 2 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 0 0 0 1 1 0 0 1 3d600400 3d600200 13579ace 3d600200
L 1 2 2 3d600500 1 0 0 0 3d600400 3 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 0 3d600500 1 2 2 3d600400 1 0 3d600400 3d600200 13579ace 3d600200
L 2 1 1 3d600500 1 0 0 0 3d600400 2 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 32912a8 3d600500 0 1 1 3d600500 0 1 3d600400 3d600200 13579ace 3d600200
L 2 7fffffff 2 3d600500 1 0 0 0 3d600400 80000000 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 32912a8 3d600500 1 7fffffff 7fffffff 3d600400 1 0 3d600400 3d600200 13579ace 3d600200
L 4 1 1 0 1 0 0 0 3d600400 2 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 32912a8 0 0 1 1 0 0 1 3d600400 3d600200 13579ace 3d600200
L 5 7fffffff 1 3d600500 1 0 0 0 3d600400 80000000 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 0 3d600500 0 7fffffff 7fffffff 3d600500 0 1 3d600400 3d600200 13579ace 3d600200
L 7 2 2 3d600500 1 0 0 0 3d600400 3 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 0 3d600500 1 2 2 3d600400 1 0 3d600400 3d600200 13579ace 3d600200
L 7 7fffffff 2 3d600500 1 0 0 0 3d600400 80000000 3d600400 cd007bf0 3d600400 3d600200 cd007bfc 100316f0 1 3d601004 0 0 0 0 3d600500 1 7fffffff 7fffffff 3d600400 1 0 3d600400 3d600200 13579ace 3d600200
L 8 1 1 0 1 c82c 0 c eeeeeeee 2 0 cd007bf0 cd007bf4 3d600200 cd007bfc 33330000 33330001 33330002 33330003 33330004 33330005 33330006 33330007 eeeeeeee eeeeeeee 2 0 33330001 0 cd007bf4 3d600200 13579ace 3d600200
L 8 7fffffff 1 3d600500 1 c82c 0 c eeeeeeee 80000000 3d600500 cd007bf0 cd007bf4 3d600200 cd007bfc 33330000 33330001 33330002 33330003 33330004 33330005 33330006 33330007 eeeeeeee eeeeeeee 80000000 3d600500 33330001 0 cd007bf4 3d600200 13579ace 3d600200
L a 1 1 0 1 c893 1 1c eeeeeeee 2 0 cd007bf0 cd007bf4 3d600200 cd007bfc 33330000 33330001 33330002 33330003 33330004 33330005 33330006 33330007 eeeeeeee eeeeeeee 2 0 33330001 0 cd007bf4 3d600200 13579ace 3d600200
L b 7fffffff 1 3d600500 1 c893 1 1c eeeeeeee 80000000 3d600500 cd007bf0 cd007bf4 3d600200 cd007bfc 33330000 33330001 33330002 33330003 33330004 33330005 33330006 33330007 eeeeeeee eeeeeeee 80000000 3d600500 33330001 0 cd007bf4 3d600200 13579ace 3d600200
L f 7fffffff 1 3d600500 1 c893 1 1c eeeeeeee 80000000 3d600500 cd007bf0 cd007bf4 3d600200 cd007bfc 33330000 33330001 33330002 33330003 33330004 33330005 33330006 33330007 eeeeeeee eeeeeeee 80000000 3d600500 33330001 0 cd007bf4 3d600200 13579ace 3d600200
L 10 1 1 0 0 0 0 0 0 1 0 cd007bf0 cd007bf4 0 cd007bfc 33330000 33330001 33330002 33330003 33330004 33330005 33330006 33330007 eeeeeeee eeeeeeee 1 0 33330001 0 cd007bf4 0 13579ace 0
L 10 7fffffff 1 3d600500 0 0 0 0 0 7fffffff 3d600500 cd007bf0 cd007bf4 0 cd007bfc 33330000 33330001 33330002 33330003 33330004 33330005 33330006 33330007 eeeeeeee eeeeeeee 7fffffff 3d600500 33330001 0 cd007bf4 0 13579ace 0
"#;

const SOUND: u32 = 0x3d600200;
const GROUP: u32 = 0x3d600400;
const PREVIOUS: u32 = 0x3d600500;
const LISTENER: u32 = 0x3d600580;
const LAND: u32 = 0x3d601000;
const LAND_WORDS: std::ops::RangeInclusive<usize> = 0x7bf0 / 4..=0x7bfc / 4;

fn check_landscape_sound_vectors(vectors: &str) -> usize {
    let mut count = 0;
    for row in vectors.lines().filter(|line| !line.is_empty()) {
        let row = row.trim_end();
        let mut words = row.strip_prefix("L ").unwrap().split_ascii_whitespace();
        let values: [u32; 33] = std::array::from_fn(|_| {
            u32::from_str_radix(words.next().expect("vector word"), 16).unwrap()
        });
        assert!(words.next().is_none(), "{row}");
        let [mode, refs, group_refs, head, allocation, ip, access, address, open_eax, refs_open, head_open]:
            [u32; 11] = values[..11].try_into().unwrap();
        let landscape_open = &values[11..15];
        let group_open = &values[15..23];
        let [group_eax, device_eax, refs_after, head_after, group_refs_after, frees, group_slot, sound_slot, hresult, singleton]:
            [u32; 10] = values[23..].try_into().unwrap();

        let (mut dx7, mut ngi) = started_textures();
        let mut sound = vec![0; 34];
        sound[0] = 0x100316b8;
        sound[1] = if mode & 1 != 0 { 0 } else { 0x032912a8 };
        sound[0xc / 4] = 0x11112222;
        sound[0x50 / 4] = refs;
        sound[0x58 / 4] = if mode & 2 != 0 { LISTENER } else { 0 };
        sound[0x70 / 4] = head;
        sound[0x7c / 4] = mode & 4;
        let mut landscape = vec![0; 0x7d40 / 4];
        for offset in (0x7bf0..=0x7bfc).step_by(4) {
            landscape[offset / 4] = 0xcd000000 + offset as u32;
        }
        ngi.heap.blocks.insert(SOUND, sound);
        ngi.heap.blocks.insert(LAND, landscape);
        ngi.heap.blocks.insert(PREVIOUS, vec![0; 8]);
        ngi.globals.hresult = 0x13579ace;
        ngi.sound.singleton_3a580 = if mode & 0x10 != 0 { 0 } else { SOUND };
        dx7.queue_news([if mode & 8 != 0 { 0 } else { GROUP }]);

        let mut expected_heap = ngi.heap.clone();
        let sound_before = ngi.sound;
        let globals_before = ngi.globals.clone();
        let stack_before = ngi.terrain_view.stack;
        let objects_before = dx7.live_objects();
        let calls = dx7.release_log.len();
        let answers = dx7.answers_left();
        let open = catch_unwind(AssertUnwindSafe(|| {
            ngi.bind_landscape_sound_ed07(&mut dx7, LAND)
        }));
        if mode & 0x18 != 0 {
            let panic = open.expect_err(row);
            let error = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .expect("string panic");
            if mode & 0x10 != 0 {
                assert!(error.contains("Terrain.dll RVA 0xed25"), "{row}: {error}");
                assert_eq!((ip, access, address, open_eax), (0, 0, 0, 0), "{row}");
            } else {
                let expected =
                    format!("Ngi32.dll RVA {ip:#x}: access to unmapped address {address:#x}");
                assert_eq!(error, expected, "{row}");
                assert_eq!(
                    (ip, access),
                    if mode & 2 == 0 {
                        (0xc82c, 0)
                    } else {
                        (0xc893, 1)
                    },
                    "{row}"
                );
                assert_eq!(open_eax, 0xeeeeeeee, "{row}");
            }
            assert!(!ngi.heap.mapped(GROUP), "{row}");
        } else {
            open.unwrap_or_else(|error| std::panic::resume_unwind(error));
            assert_eq!((ip, access, address), (0, 0, 0), "{row}");
            assert_eq!(ngi.heap.word(LAND + 0x7bf4, 0xed46), open_eax, "{row}");
            expected_heap.blocks.insert(GROUP, group_open.to_vec());
        }
        expected_heap.blocks.get_mut(&LAND).unwrap()[LAND_WORDS].copy_from_slice(landscape_open);
        expected_heap.set_word(SOUND + 0x50, refs_open, 0xc918);
        expected_heap.set_word(SOUND + 0x70, head_open, 0xc896);
        assert_eq!(ngi.heap, expected_heap, "{row}");
        assert_eq!(dx7.answers_left(), answers - allocation as usize, "{row}");
        assert_eq!(dx7.release_log.len(), calls, "{row}");

        if mode & 0x18 == 0 {
            ngi.heap.set_word(GROUP + 4, group_refs, 0xda93);
            let (group, result) = ngi.release_landscape_group_100b6(&mut dx7, LAND + 4);
            ngi.release_landscape_sound_101d8(&mut dx7, LAND + 4, group, result);
            // The retained words expose the Release counts while their block
            // remains mapped. A deleted group is checked through the delete log.
            assert_eq!(ngi.heap.word(SOUND + 0x50, 0xc923), device_eax, "{row}");
            if frees == 0 {
                assert_eq!(ngi.heap.word(GROUP + 4, 0xda93), group_eax, "{row}");
                expected_heap.set_word(GROUP + 4, group_refs_after, 0xda9c);
                assert_eq!(dx7.release_log.len(), calls, "{row}");
            } else {
                assert_eq!((frees, group_eax), (1, 0), "{row}");
                assert!(!ngi.heap.mapped(GROUP), "{row}");
                expected_heap.blocks.remove(&GROUP).unwrap();
                assert_eq!(
                    &dx7.release_log[calls..],
                    [[2, 0, 0, 0], [2, GROUP, 0, 0]],
                    "{row}"
                );
            }
        } else {
            assert_eq!(
                (group_eax, device_eax, frees),
                (0xeeeeeeee, 0xeeeeeeee, 0),
                "{row}"
            );
        }
        expected_heap.set_word(SOUND + 0x50, refs_after, 0xc92c);
        expected_heap.set_word(SOUND + 0x70, head_after, 0xd9d7);
        expected_heap.set_word(LAND + 0x7bf4, group_slot, 0x100b6);
        expected_heap.set_word(LAND + 0x7bf8, sound_slot, 0x101d8);
        assert_eq!(ngi.heap, expected_heap, "{row}");
        assert_eq!(ngi.sound.singleton_3a580, singleton, "{row}");
        assert_eq!(ngi.sound, sound_before, "{row}");
        assert_eq!(ngi.globals.hresult, hresult, "{row}");
        assert_eq!(ngi.globals, globals_before, "{row}");
        assert_eq!(ngi.terrain_view.stack, stack_before, "{row}");
        assert_eq!(dx7.live_objects(), objects_before, "{row}");
        count += 1;
    }
    count
}

#[test]
fn landscape_sound_matches_original_vectors() {
    assert_eq!(check_landscape_sound_vectors(LANDSCAPE_SOUND_VECTORS), 21);
}

#[test]
#[ignore = "requires the original GOG landscape sound trace (FPARKAN_S7M21_LAND)"]
fn landscape_sound_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M21_LAND").expect("landscape sound trace path");
    let trace = std::fs::read_to_string(path).expect("landscape sound trace");
    let (vectors, end) = trace
        .trim_end()
        .rsplit_once('\n')
        .expect("trace terminator");
    assert_eq!(end, "OK 200");
    assert_eq!(check_landscape_sound_vectors(vectors), 200);
}
