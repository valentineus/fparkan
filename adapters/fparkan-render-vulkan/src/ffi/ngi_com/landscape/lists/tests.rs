use crate::ffi::dx7_tests::started_textures;

const OWNER: u32 = 0x3a870000;
const POOL: u32 = 0x39000000;
const FILL: u32 = 0xbaadf00d;
const LISTS: [usize; 6] = [0x278, 0x7b74, 0x7c00, 0x7c0c, 0x7c2c, 0x7c84];

fn replay_lists(input: &str) -> (usize, Option<usize>) {
    let (mut tested, mut reported) = (0, None);
    for row in input.lines().filter(|row| !row.is_empty()) {
        let mut fields = row.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        assert_eq!(kind, "L");
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let mask = words.next().unwrap();
        let mut expected = vec![FILL; 0x7d40 / 4];
        for word in &mut expected[0x134 / 4..=0x144 / 4] {
            *word = 0x10000000 + words.next().unwrap();
        }
        for word in &mut expected[0x1e8 / 4..=0x1ec / 4] {
            *word = words.next().unwrap();
        }
        for word in &mut expected[0x214 / 4..=0x24c / 4] {
            *word = words.next().unwrap();
        }
        for offset in LISTS {
            for word in &mut expected[offset / 4..offset / 4 + 3] {
                *word = words.next().unwrap();
            }
        }
        for word in &mut expected[0x7c98 / 4..=0x7cd8 / 4] {
            *word = words.next().unwrap();
        }
        let alloc_count = words.next().unwrap() as usize;
        assert_eq!(alloc_count, 6, "mask {mask:#x}");
        let bytes: [u32; 6] = std::array::from_fn(|_| words.next().unwrap());
        let frees = words.next().unwrap() as usize;
        let release: Vec<_> = words.map(|address| [2, address, 0, 0]).collect();
        assert_eq!(release.len(), frees, "mask {mask:#x}");

        let (mut dx7, mut ngi) = started_textures();
        let initial = ngi.heap.clone();
        assert!(ngi
            .heap
            .blocks
            .insert(OWNER, vec![FILL; 0x7d40 / 4])
            .is_none());
        let answers = dx7.answers_left();
        let release_start = dx7.release_log.len();
        dx7.queue_news((0..6).map(|i| {
            if mask & (1 << i) == 0 {
                POOL + i * 0x2000
            } else {
                0
            }
        }));
        ngi.init_landscape_lists_e8e7(&mut dx7, OWNER);
        assert_eq!(
            dx7.answers_left(),
            answers,
            "mask {mask:#x} allocation count"
        );
        assert_eq!(
            dx7.release_log.len(),
            release_start,
            "mask {mask:#x} frees during init"
        );

        let mut expected_heap = initial;
        expected_heap.blocks.insert(OWNER, expected);
        for (slot, bytes) in LISTS.into_iter().zip(bytes) {
            let pointer = expected_heap.blocks[&OWNER][slot / 4];
            if pointer != 0 {
                assert!(expected_heap
                    .blocks
                    .insert(pointer, vec![FILL; bytes as usize / 4])
                    .is_none());
            }
        }
        assert_eq!(ngi.heap, expected_heap, "mask {mask:#x} heap after init");

        ngi.destroy_landscape_lists_101e3(&mut dx7, OWNER + 4);
        assert_eq!(
            &dx7.release_log[release_start..],
            release,
            "mask {mask:#x} release order"
        );
        for [_, address, _, _] in release {
            assert!(expected_heap.blocks.remove(&address).is_some());
        }
        assert_eq!(
            ngi.heap, expected_heap,
            "mask {mask:#x} heap after destruction"
        );
        tested += 1;
    }
    (tested, reported)
}

#[test]
fn landscape_lists_match_original() {
    assert_eq!(replay_lists(LIST_VECTORS), (10, None));
}

#[test]
#[ignore = "requires the native s7m26-before.log table"]
fn landscape_lists_match_original_full() {
    let path = std::env::var_os("FPARKAN_S7M26_BEFORE").expect("set FPARKAN_S7M26_BEFORE");
    assert_eq!(
        replay_lists(&std::fs::read_to_string(path).unwrap()),
        (64, Some(64))
    );
}

// Rows from s7m26-before.log, captured from GOG Terrain.dll at 0xe8e7 and 0x101e3.
const LIST_VECTORS: &str = r#"L 0 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 39000000 0 3e8 39002000 0 64 39004000 0 3e8 39006000 0 64 39008000 0 64 3900a000 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 6 3900a000 39008000 39006000 39004000 39002000 39000000
L 1 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 0 3e8 39002000 0 64 39004000 0 3e8 39006000 0 64 39008000 0 64 3900a000 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 5 3900a000 39008000 39006000 39004000 39002000
L 2 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 39000000 0 3e8 0 0 64 39004000 0 3e8 39006000 0 64 39008000 0 64 3900a000 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 5 3900a000 39008000 39006000 39004000 39000000
L 4 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 39000000 0 3e8 39002000 0 64 0 0 3e8 39006000 0 64 39008000 0 64 3900a000 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 5 3900a000 39008000 39006000 39002000 39000000
L 8 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 39000000 0 3e8 39002000 0 64 39004000 0 3e8 0 0 64 39008000 0 64 3900a000 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 5 3900a000 39008000 39004000 39002000 39000000
L 10 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 39000000 0 3e8 39002000 0 64 39004000 0 3e8 39006000 0 64 0 0 64 3900a000 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 5 3900a000 39006000 39004000 39002000 39000000
L 15 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 0 3e8 39002000 0 64 0 0 3e8 39006000 0 64 0 0 64 3900a000 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 3 3900a000 39006000 39002000
L 20 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 39000000 0 3e8 39002000 0 64 39004000 0 3e8 39006000 0 64 39008000 0 64 0 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 5 39008000 39006000 39004000 39002000 39000000
L 2a 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 39000000 0 3e8 0 0 64 39004000 0 3e8 0 0 64 39008000 0 64 0 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 3 39008000 39004000 39000000
L 3f 645b0 64570 6453c 644e8 644d8 0 fffffffe 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 fffffffe ffffffff ffffffff ffffffff 0 0 3e8 0 0 64 0 0 3e8 0 0 64 0 0 64 0 0 28 1 0 0 baadf00d 0 0 0 0 0 0 0 0 bf800000 0 0 0 0 6 1f40 190 fa0 190 190 a0 0
"#;
