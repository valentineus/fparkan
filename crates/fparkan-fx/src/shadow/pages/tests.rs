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
