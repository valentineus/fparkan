use super::*;

const SHADE: u32 = 0x3140_0000;
const BASE: u32 = SHADE + 0xd3c;

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// RVA 0x30be0, s7m5-pages.cpp.
fn check_vector(row: [u32; 13]) {
    let [mode, key, lo, hi, limit, seed, eax, ecx, edx, index_out, again_word, phase_out, rng_after] =
        row;
    let label = format!(
        "mode={mode:08x} owner={key:08x} lo={lo:08x} hi={hi:08x} limit={limit:08x} seed={seed:08x}"
    );
    let mut words: Vec<u32> = (0..0x1950 / 4)
        .map(|i: u32| 0x6869_6a70 ^ i.wrapping_mul(4).wrapping_mul(0x10b7d))
        .collect();
    for i in 0..4u32 {
        let p = ((BASE - SHADE + i * 0x4c) / 4) as usize;
        let a = (mode >> (4 * i)) & 15;
        words[p] = match a {
            0 => 0,
            1 | 2 => 0x7654_ffff,
            _ => 0x1000_0100 + i,
        };
        words[p + 1] = [0, 1, 5, 6, 7, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff][(a & 7) as usize];
        words[p + 0x48 / 4] = 0xf137_0000 + i;
    }
    let mut expected = words.clone();
    if eax & 255 == 1 {
        let p = ((BASE - SHADE + index_out * 0x4c) / 4) as usize;
        expected[p] = key;
        expected[p + 1] = 0;
        expected[p + 0x48 / 4] = phase_out;
    }

    let mut heap = Heap::default();
    heap.blocks.insert(SHADE, words);
    let mut rng = NativeRng::new(u64::from(seed));
    let mut index = 0x1357_2468;
    let mut again = 0xab;
    let mut phase = 0xfedc_ba98;
    let registers = search_30be0(
        &mut heap,
        &mut rng,
        BASE,
        key,
        lo,
        hi,
        limit,
        &mut index,
        &mut again,
        &mut phase,
        0x3140_4183,
        0x3140_42dc,
        0x7654_3210,
    );
    assert_eq!(registers, (eax, ecx, edx), "{label}: EAX/ECX/EDX");
    assert_eq!(index, index_out, "{label}: index");
    assert_eq!(
        (u32::from(again) << 24) | 0x00cd_1234,
        again_word,
        "{label}: again"
    );
    assert_eq!(phase, phase_out, "{label}: phase");
    assert_eq!(rng.state(), rng_after, "{label}: RNG");
    assert_eq!(heap.blocks.len(), 1, "{label}: block count");
    let actual = &heap.blocks[&SHADE];
    assert_eq!(actual.len(), expected.len(), "{label}: block length");
    for (i, (&word, &want)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(
            word,
            want,
            "{label}: shade+{:#x}: {word:08x} != {want:08x}",
            i * 4
        );
    }
}

fn rows(text: &str) -> impl Iterator<Item = [u32; 13]> + '_ {
    text.lines().map(|line| {
        line.split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .expect("13 page vector words")
    })
}

#[test]
fn shadow_page_search_matches_original_vectors() {
    let mut count = 0;
    for row in rows(PAGE_VECTORS) {
        check_vector(row);
        count += 1;
    }
    assert_eq!(count, 20);
}

#[test]
#[ignore = "requires the complete GOG Terrain shadow page vectors"]
fn shadow_page_search_all_modes_match_original() {
    let path =
        std::env::var_os("FPARKAN_TERRAIN_PAGE_VECTORS").expect("FPARKAN_TERRAIN_PAGE_VECTORS");
    let text = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for row in rows(&text) {
        check_vector(row);
        count += 1;
    }
    assert_eq!(count, 65536);
    println!("{count} GOG Terrain page search vectors, full CShade blocks");
}

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// RVA 0x30be0, живой последовательный поток AutoDemo.
#[test]
#[ignore = "requires the original GOG Terrain page search capture"]
fn search_pages_live_matches_original() {
    let path =
        std::env::var_os("FPARKAN_TERRAIN_PAGE_SEARCH").expect("FPARKAN_TERRAIN_PAGE_SEARCH");
    let text = std::fs::read_to_string(path).unwrap();
    let mut rng = None;
    let mut count = 0;
    let mut new_pages = 0;
    let mut repeated = 0;
    for line in text.lines() {
        count += 1;
        let row: Vec<u32> = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(row.len(), 1084, "line {count}: vector length");
        let base = row[0];
        let mut heap = Heap::default();
        heap.blocks.insert(base, row[20..552].to_vec());
        let rng = rng.get_or_insert_with(|| NativeRng::new(u64::from(row[9])));
        assert_eq!(rng.state(), row[9], "line {count}: RNG before");
        let mut index = row[10];
        let mut again = u8::try_from(row[11]).unwrap();
        let mut phase = row[12];
        let (eax, ecx, edx) = search_30be0(
            &mut heap, rng, base, row[1], row[2], row[3], row[4], &mut index, &mut again,
            &mut phase, row[6], row[7], row[8],
        );
        assert_eq!([eax, ecx, edx], row[13..16], "line {count}: EAX/ECX/EDX");
        assert_eq!(
            [index, u32::from(again), phase],
            row[16..19],
            "line {count}: outputs"
        );
        assert_eq!(rng.state(), row[19], "line {count}: RNG after");
        assert_eq!(heap.blocks.len(), 1, "line {count}: block count");
        let actual = &heap.blocks[&base];
        assert_eq!(actual.len(), 532, "line {count}: page table length");
        for (i, (&word, &want)) in actual.iter().zip(&row[552..1084]).enumerate() {
            assert_eq!(
                word,
                want,
                "line {count}: base+{:#x}: {word:08x} != {want:08x}",
                i * 4
            );
        }
        assert_eq!(eax & 255, 1, "line {count}: found page");
        match again {
            0 => new_pages += 1,
            1 => repeated += 1,
            _ => panic!("line {count}: invalid again byte {again:#x}"),
        }
    }
    assert_eq!((count, new_pages, repeated), (394, 12, 382));
    println!("matched 394 live Terrain page searches");
}

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// RVA 0x30640 @0x3076b..0x308a7, s7m6-select.cpp.
fn check_select_vector(row: [u32; 22]) {
    const OWNER: u32 = 0x34c2_1508;
    const AUX: u32 = 0x3978_0044;
    let [k, mode, lod, kind, mask1, mask2, tick, phase0, count, seed, success, ret, ix, again_word, phase_out, rng_after, slot, active_word, count_after, skip_word, saved_aux, saved_kind] =
        row;
    let label = format!("k={k:x} mode={mode:x} lod={lod:x} kind={kind:x} seed={seed:08x}");
    let mut words = vec![0xa00f_01ff; 0x1950 / 4];
    words[0xd2c / 4] = kind;
    words[0xbd4 / 4] = tick;
    words[0xd38 / 4] = count;
    for i in 0..28u32 {
        let p = ((BASE - SHADE + i * 0x4c) / 4) as usize;
        words[p] = 0x6001_1988 + 16 * i;
        words[p + 1] = 0;
        words[p + 0x48 / 4] = 0x7001_1222 + i;
        match mode {
            0 => words[p] = 0,
            1 if matches!(i, 11 | 27) => {
                words[p] = OWNER;
                words[p + 1] = 63;
                words[p + 0x48 / 4] = phase0;
            }
            2 if i == 16 => words[p + 1] = 1,
            3 if i == 3 => words[p + 1] = 6,
            4 if matches!(i, 9 | 15) => words[p + 1] = 7,
            5 if i == 17 => {
                words[p] = OWNER;
                words[p + 0x48 / 4] = phase0;
            }
            6 if i == 1 => {
                words[p] = OWNER;
                words[p + 0x48 / 4] = phase0;
            }
            7 if i == 27 => words[p + 1] = 0x8000_0abc,
            8 if matches!(i, 0 | 12) => words[p] = 0,
            8 if matches!(i, 11 | 27) => {
                words[p] = OWNER;
                words[p + 0x48 / 4] = phase0;
            }
            9 if matches!(i, 3 | 14) => words[p + 1] = 5,
            10 if matches!(i, 7 | 19) => words[p] = 0,
            11 if matches!(i, 7 | 19) => words[p + 1] = 6,
            _ => {}
        }
    }
    let mut expected = words.clone();
    expected[0xd2c / 4] = saved_kind;
    expected[0xd30 / 4] = slot;
    expected[0xd34 / 4] = active_word;
    expected[0xd38 / 4] = count_after;
    expected[0x158c / 4] = skip_word;
    expected[0xce0 / 4] = saved_aux;
    let expected_pointer = if success == 1 {
        let p = ((BASE - SHADE + ix * 0x4c) / 4) as usize;
        expected[p] = OWNER;
        expected[p + 1] = 0;
        expected[p + 0x48 / 4] = phase_out;
        Some(BASE + ix * 0x4c)
    } else {
        None
    };

    let mut heap = Heap::default();
    heap.blocks.insert(SHADE, words);
    let mut globals = [0; 36];
    globals[12] = mask1;
    globals[18] = mask2;
    let mut rng = NativeRng::new(u64::from(seed));
    let mut index = 0xcadb_4532;
    let mut again = 0xab;
    let mut phase = 0xf5e4_b416;
    let result = select_3076b(
        &mut heap,
        &mut rng,
        SHADE + 4,
        OWNER,
        AUX,
        lod,
        &globals,
        0x0155_5a00,
        &mut index,
        &mut again,
        &mut phase,
    );
    assert_eq!(result, (ret, expected_pointer), "{label}: return");
    assert_eq!(index, ix, "{label}: index");
    assert_eq!(
        (u32::from(again) << 24) | 0x00cd_7890,
        again_word,
        "{label}: again"
    );
    assert_eq!(phase, phase_out, "{label}: phase");
    assert_eq!(rng.state(), rng_after, "{label}: RNG");
    assert_eq!(heap.blocks.len(), 1, "{label}: block count");
    let actual = &heap.blocks[&SHADE];
    assert_eq!(actual.len(), expected.len(), "{label}: block size");
    for (i, (&word, &want)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(
            word,
            want,
            "{label}: shade+{:#x}: {word:08x} != {want:08x}",
            i * 4
        );
    }
}

fn select_vectors(text: &str) -> usize {
    let mut count = 0;
    for line in text.lines() {
        let row = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .expect("22 page selection vector words");
        check_select_vector(row);
        count += 1;
    }
    count
}

#[test]
fn select_3076b_matches_original_vectors() {
    assert_eq!(select_vectors(SELECT_VECTORS), 26);
}

#[test]
#[ignore = "requires the complete GOG Terrain page selection vectors"]
fn select_3076b_all_modes_match_original() {
    let path =
        std::env::var_os("FPARKAN_TERRAIN_SELECT_VECTORS").expect("FPARKAN_TERRAIN_SELECT_VECTORS");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(select_vectors(&text), 5488);
    println!("5488 GOG Terrain page selection vectors");
}

#[test]
#[ignore = "requires the original GOG Terrain page selection capture"]
fn select_3076b_live_matches_original() {
    let path =
        std::env::var_os("FPARKAN_TERRAIN_SELECT_LIVE").expect("FPARKAN_TERRAIN_SELECT_LIVE");
    let text = std::fs::read_to_string(path).unwrap();
    let mut rng = None;
    let mut count = 0;
    let mut new_pages = 0;
    let mut repeats = 0;
    let mut skips = 0;
    let pages = 0xd3c / 4..0xd3c / 4 + 532;
    for line in text.lines() {
        count += 1;
        let row: Vec<u32> = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(row.len(), 1120, "line {count}: vector size");
        let this = row[0];
        let shade = this.wrapping_sub(4);
        let globals: [u32; 36] = row[20..56].try_into().unwrap();
        let mut words = vec![0xa00f_01ff; 0x1950 / 4];
        words[0xd2c / 4] = row[4];
        words[0xbd4 / 4] = row[5];
        words[0xd38 / 4] = row[6];
        words[pages.clone()].copy_from_slice(&row[56..588]);
        let mut expected = words.clone();
        expected[pages.clone()].copy_from_slice(&row[588..1120]);
        expected[0xd30 / 4] = row[13];
        expected[0xd34 / 4] = 0xa00f_0100 | u32::from(u8::try_from(row[14]).unwrap());
        expected[0xd38 / 4] = row[15];
        expected[0x158c / 4] = 0xa00f_0100 | u32::from(u8::try_from(row[16]).unwrap());
        expected[0xce0 / 4] = row[2];

        let mut heap = Heap::default();
        heap.blocks.insert(shade, words);
        let rng = rng.get_or_insert_with(|| NativeRng::new(u64::from(row[7])));
        assert_eq!(rng.state(), row[7], "line {count}: RNG before");
        let mut index = row[9];
        let mut again = u8::try_from(row[10]).unwrap();
        let mut phase = row[11];
        let result = select_3076b(
            &mut heap, rng, this, row[1], row[2], row[3], &globals, row[8], &mut index, &mut again,
            &mut phase,
        );
        assert_eq!(result, (row[2], Some(row[12])), "line {count}: return");
        assert_eq!(index, row[13], "line {count}: index");
        assert_eq!(u32::from(again), row[18], "line {count}: again");
        assert_eq!(phase, row[19], "line {count}: phase");
        assert_eq!(rng.state(), row[17], "line {count}: RNG after");
        assert_eq!(heap.blocks.len(), 1, "line {count}: block count");
        let actual = &heap.blocks[&shade];
        assert_eq!(actual.len(), expected.len(), "line {count}: block size");
        for (i, (&word, &want)) in actual.iter().zip(&expected).enumerate() {
            assert_eq!(
                word,
                want,
                "line {count}: shade+{:#x}: {word:08x} != {want:08x}",
                i * 4
            );
        }
        match again {
            0 => new_pages += 1,
            1 => repeats += 1,
            _ => panic!("line {count}: invalid again byte"),
        }
        if actual[0x158c / 4] & 255 == 1 {
            skips += 1;
        }
    }
    assert_eq!((count, new_pages, repeats, skips), (394, 12, 382, 191));
    println!("matched 394 live Terrain page selections");
}

const PAGE_VECTORS: &str = "\
00000000 7654ffff 00000000 00000003 00000006 7654fc01 31404101 0000241a 314042dc 00000000 00cd1234 0000241a 241aeec0\n\
00001030 7654ffff 00000000 00000003 00000006 7654fd02 31404101 f1370003 314042dc 00000003 01cd1234 f1370003 7654fd02\n\
00002110 7654ffff 00000000 00000003 00000006 7654fe03 31404101 f1370001 314042dc 00000001 01cd1234 f1370001 7654fe03\n\
00003100 00000000 00000000 00000003 00000006 7654ff04 31404101 f1370000 314042dc 00000000 01cd1234 f1370000 7654ff04\n\
00003044 7654ffff 00000000 00000003 00000006 76550005 31404101 00003137 314042dc 00000002 00cd1234 00003137 3137f2b4\n\
00004433 7654ffff 00000000 00000003 00000006 76550106 31404201 31404183 0000347f 00000003 00cd1234 0000347f 347f33b1\n\
00003367 7654ffff 00000000 00000003 00000006 76550207 31404201 31404183 000037c6 00000003 00cd1234 000037c6 37c674ae\n\
00005555 7654ffff 00000000 00000003 00000006 76550308 31404201 31404183 00003b0d 00000003 00cd1234 00003b0d 3b0db5ab\n\
00007777 7654ffff 00000000 00000003 ffffffff 76550409 31404201 31404183 00003e54 00000003 00cd1234 00003e54 3e54f6a8\n\
00006666 7654ffff 00000000 00000003 80000000 7655050a 31404201 31404183 0000419c 00000003 00cd1234 0000419c 419c37a5\n\
0000898a 7654ffff 00000000 00000003 00000006 7655060b 00000000 00000006 31400e70 13572468 abcd1234 fedcba98 7655060b\n\
0000abcd 7654ffff 00000000 00000001 00000006 7655070c 31404201 31404183 0000482a 00000000 00cd1234 0000482a 482ab99f\n\
00009873 7654ffff 00000001 00000003 00000006 7655080d 00000000 00000006 31400e70 13572468 abcd1234 fedcba98 7655080d\n\
00008888 7654ffff 00000000 00000003 00000001 7655090e 00000000 00000001 31400e70 13572468 abcd1234 fedcba98 7655090e\n\
00006563 7654ffff 00000000 00000003 00000006 76550a0f 31404201 31404183 00005200 00000002 00cd1234 00005200 52007c96\n\
0000f0ef 7654ffff 00000000 00000003 00000006 76550b10 31404101 00005547 314042dc 00000002 00cd1234 00005547 5547bd93\n\
00000000 00000001 00001314 00000002 00000001 ffffffff 00001300 31400d3c 76543210 13572468 abcd1234 fedcba98 ffffffff\n\
00000000 00000001 00000000 ffffffff 00000001 00000001 00000000 31400d3c 76543210 13572468 abcd1234 fedcba98 00000001\n\
00007777 00000002 00000003 00000003 00000006 00000000 ffffff00 00000006 31400e70 13572468 abcd1234 fedcba98 00000000\n\
00008888 00000002 00000002 00000002 00000000 00000000 31404201 31404183 00000026 00000002 00cd1234 00000026 00269ec3";

const SELECT_VECTORS: &str = "\
00000000 00000000 00000000 00000004 00000002 00000001 00000001 00000003 00000008 7fffbad0 00000001 39780044 00000000 00cd7890 00001e36 9e36ae53 00000000 a00f0101 00000009 a00f0100 39780044 00000004\n\
00000001 00000000 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 80310067 00000001 39780044 0000000c 00cd7890 000004e3 84e3f98e 0000000c a00f0101 00000000 a00f0100 39780044 00000003\n\
00000002 00000001 00000001 00000004 00000002 00000001 00000001 00000003 00000008 806245fe 00000001 39780044 0000000b 01cd7890 00000003 806245fe 0000000b a00f0101 00000009 a00f0101 39780044 00000004\n\
00000003 00000001 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 80938b95 00000001 39780044 0000001b 01cd7890 00000003 80938b95 0000001b a00f0101 00000000 a00f0101 39780044 00000003\n\
00000004 00000002 00000000 00000004 00000002 00000001 00000001 00000003 00000008 80c4d12c 00000001 39780044 00000010 00cd7890 000038eb 38ebdb3f 00000010 a00f0101 00000009 a00f0100 39780044 00000004\n\
00000005 00000002 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 80f616c3 00000000 00000000 cadb4532 abcd7890 f5e4b416 80f616c3 a00f01ff a00f0100 ffffffff a00f01ff a00f01ff 00000003\n\
00000006 00000003 00000001 00000004 00000002 00000001 00000001 00000003 00000008 81275c5a 00000001 39780044 00000003 00cd7890 00000646 064671b5 00000003 a00f0101 00000009 a00f0100 39780044 00000004\n\
00000007 00000003 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 8158a1f1 00000001 39780044 00000003 00cd7890 00006cf3 ecf3bcf0 00000003 a00f0101 00000000 a00f0100 39780044 00000003\n\
00000008 00000004 00000000 00000004 00000002 00000001 00000001 00000003 00000008 8189e788 00000001 39780044 00000009 00cd7890 000053a1 d3a1082b 00000009 a00f0101 00000009 a00f0100 39780044 00000004\n\
00000009 00000004 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 81bb2d1f 00000001 39780044 0000000f 00cd7890 00003a4e ba4e5366 0000000f a00f0101 00000000 a00f0100 39780044 00000003\n\
0000000a 00000005 00000001 00000004 00000002 00000001 00000001 00000003 00000008 81ec72b6 00000001 39780044 00000011 01cd7890 00000003 81ec72b6 00000011 a00f0101 00000009 a00f0101 39780044 00000004\n\
0000000b 00000005 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 821db84d 00000001 39780044 00000011 01cd7890 00000003 821db84d 00000011 a00f0101 00000000 a00f0101 39780044 00000003\n\
0000000c 00000006 00000000 00000004 00000002 00000001 00000001 00000003 00000008 824efde4 00000001 39780044 00000001 01cd7890 00000003 824efde4 00000001 a00f0101 00000009 a00f0101 39780044 00000004\n\
0000000d 00000006 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 8280437b 00000001 39780044 00000001 01cd7890 00000003 8280437b 00000001 a00f0101 00000000 a00f0101 39780044 00000003\n\
0000000e 00000007 00000001 00000004 00000002 00000001 00000001 00000003 00000008 82b18912 00000000 80000a00 cadb4532 abcd7890 f5e4b416 82b18912 a00f01ff a00f0100 00000008 a00f01ff a00f01ff 00000004\n\
0000000f 00000007 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 82e2cea9 00000000 80000a00 cadb4532 abcd7890 f5e4b416 82e2cea9 a00f01ff a00f0100 ffffffff a00f01ff a00f01ff 00000003\n\
00000010 00000008 00000000 00000004 00000002 00000001 00000001 00000003 00000008 83141440 00000001 39780044 0000000b 01cd7890 00000003 83141440 0000000b a00f0101 00000009 a00f0101 39780044 00000004\n\
00000011 00000008 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 834559d7 00000001 39780044 0000001b 01cd7890 00000003 834559d7 0000001b a00f0101 00000000 a00f0101 39780044 00000003\n\
00000012 00000009 00000001 00000004 00000002 00000001 00000001 00000003 00000008 83769f6e 00000001 39780044 0000000e 00cd7890 00005665 d665f879 0000000e a00f0101 00000009 a00f0100 39780044 00000004\n\
00000013 00000009 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 83a7e505 00000000 00000000 cadb4532 abcd7890 f5e4b416 83a7e505 a00f01ff a00f0100 ffffffff a00f01ff a00f01ff 00000003\n\
00000014 0000000a 00000000 00000004 00000002 00000001 00000001 00000003 00000008 83d92a9c 00000001 39780044 00000007 00cd7890 000023c0 a3c08eef 00000007 a00f0101 00000009 a00f0100 39780044 00000004\n\
00000015 0000000a 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 840a7033 00000001 39780044 00000013 00cd7890 00000a6d 8a6dda2a 00000013 a00f0101 00000000 a00f0100 39780044 00000003\n\
00000016 0000000b 00000001 00000004 00000002 00000001 00000001 00000003 00000008 843bb5ca 00000001 39780044 00000007 00cd7890 0000711b 711b2565 00000007 a00f0101 00000009 a00f0100 39780044 00000004\n\
00000017 0000000b 00000002 00000003 00000001 00000002 fffffffd 00000003 ffffffff 846cfb61 00000001 39780044 00000013 00cd7890 000057c8 57c870a0 00000013 a00f0101 00000000 a00f0100 39780044 00000003\n\
00000018 00000000 00000008 00000004 00000000 00000000 00000008 00000000 00000013 849e40f8 00000000 00000008 cadb4532 abcd7890 f5e4b416 849e40f8 a00f01ff a00f0100 00000013 a00f01ff a00f01ff 00000004\n\
00000019 00000000 ffffffff 00000004 00000000 00000000 00000009 00000000 00000013 84cf868f 00000001 39780044 0000000c 00cd7890 00002523 25230716 0000000c a00f0101 00000014 a00f0100 39780044 00000004";
