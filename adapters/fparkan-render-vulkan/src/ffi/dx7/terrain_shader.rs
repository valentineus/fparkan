use super::{Dx7, LOG_DELETE, LOG_FREE};
use fparkan_terrain::shader::lifetime::*;
use fparkan_x87::ngi32::driver::Heap;
use std::panic::{catch_unwind, AssertUnwindSafe};

// GOG Terrain.dll af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// RVAs 0x2d130, 0x2d1b0, 0x2d390, 0x2d330, 0x2d310, 0xe820, 0x2d2f0, 0x2d2e0.
// s7m2-create-vectors.rs and s7m2-ctor.hex.
fn rows<const N: usize>(text: &str) -> impl Iterator<Item = [u32; N]> + '_ {
    text.lines().filter(|line| !line.is_empty()).map(|line| {
        line.split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap_or_else(|words: Vec<u32>| panic!("{} words, expected {N}", words.len()))
    })
}

fn globals(g: &ShaderGlobals) -> (u32, u32, u8) {
    (g.module_719f0, g.object_72068, g.created_7206c)
}

fn panics_at(rva: u32, f: impl FnOnce()) {
    let err = catch_unwind(AssertUnwindSafe(f)).expect_err("expected a panic");
    let message = err
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| err.downcast_ref::<&str>().copied())
        .unwrap();
    assert!(
        message.contains(&format!("Terrain.dll RVA {rva:#x}")),
        "{message}"
    );
}

#[test]
fn shader_query_matches_original() {
    let mut count = 0;
    for [this, id, eax, expected] in rows::<4>(QUERY_VECTORS) {
        let mut out = 0x11223344;
        assert_eq!(query_2d390(this, id, Some(&mut out)), eax);
        assert_eq!(out, expected, "this={this:x}, id={id:x}");
        if eax == 0 {
            assert_eq!(query_2d390(this, id, None), 0);
        }
        count += 1;
    }
    assert_eq!(count, 21);
    for (this, id, rva) in [
        (0, 0, 0x2d3de),
        (0, 4, 0x2d3b9),
        (0xfffffffc, 0, 0x2d3ce),
        (0xfffffffc, 4, 0x2d3a9),
        (0x31110000, 0, 0x2d3ce),
        (0x31110000, 4, 0x2d3a9),
    ] {
        panics_at(rva, || {
            query_2d390(this, id, None);
        });
    }
}

#[test]
fn shader_create_and_destroy_match_original() {
    let mut count = 0;
    for row in rows::<57>(CREATE_VECTORS) {
        let case = count;
        count += 1;
        let mut dx7 = Dx7::captured();
        let mut heap = Heap::default();
        let mut g = ShaderGlobals::default();
        let addresses = [
            0,
            0x31110000,
            0x31120000,
            0x31130000,
            0x31140000,
            0x31150000 + row[0],
        ];
        let this = addresses[1];
        let raw = addresses[5];
        let factory = row[2] == 0xbaadf00d;
        let first_new = if factory { 1 } else { 2 };
        dx7.news = (first_new..=4)
            .map(|i| {
                Some(if row[1] & (1 << i) != 0 {
                    0
                } else {
                    addresses[i]
                })
            })
            .collect();
        dx7.mallocs = [raw].into();
        dx7.release_log.clear();
        let mut stack_minus_30 = Some(0x12345678);
        let result = if factory {
            create_shader_2d130(
                &mut heap,
                &mut dx7,
                &mut g,
                [1, 2, 3, 4],
                &mut stack_minus_30,
            )
        } else {
            heap.blocks.insert(this, vec![row[2]; 0xb8 / 4]);
            let stack_minus_10 = if row[4] == 0 { 0x10057f1f } else { row[4] };
            construct_2d1b0(
                &mut heap,
                &mut dx7,
                this,
                stack_minus_10,
                &mut stack_minus_30,
            )
        };
        assert_eq!(result, this, "case {case} EAX");
        assert_eq!(
            stack_minus_30,
            Some(0x640),
            "case {case} stack after constructor"
        );
        assert!(
            dx7.news.is_empty() && dx7.mallocs.is_empty(),
            "case {case} allocations"
        );
        assert!(
            dx7.release_log.is_empty(),
            "case {case} releases in constructor"
        );

        let mut expected = Heap::default();
        expected.blocks.insert(this, row[6..52].to_vec());
        for (i, size) in [(2, 0x640), (3, 0x960), (4, 0x320)] {
            if row[1] & (1 << i) == 0 {
                expected
                    .blocks
                    .insert(addresses[i], vec![0xbaadf00d; size / 4]);
            }
        }
        let aligned = row[6 + 0x2c / 4];
        let mut raw_words = vec![0xbaadf00d; 0x1910 / 4];
        raw_words[(aligned.wrapping_sub(4).wrapping_sub(raw) / 4) as usize] = row[5];
        expected.blocks.insert(raw, raw_words);
        assert_eq!(heap, expected, "case {case} full allocated memory");
        if factory {
            assert_eq!(globals(&g), (0, this, 1), "case {case} factory globals");
            stack_minus_30 = Some(0x87654321);
            assert_eq!(
                create_shader_2d130(
                    &mut heap,
                    &mut dx7,
                    &mut g,
                    [u32::MAX; 4],
                    &mut stack_minus_30
                ),
                this,
                "case {case} cached EAX"
            );
            assert_eq!(stack_minus_30, Some(0x87654321), "case {case} cached stack");
            assert_eq!(globals(&g), (0, this, 1), "case {case} cached globals");
            assert_eq!(heap, expected, "case {case} cached memory");
            assert!(dx7.release_log.is_empty());
        } else {
            assert_eq!(globals(&g), (0, 0, 0), "case {case} direct globals");
            if row[3] == 0 {
                g.object_72068 = this;
                g.created_7206c = 1;
            }
        }
        for [native, id, eax, out] in rows::<4>(QUERY_VECTORS).filter(|row| row[0] == this) {
            assert_eq!(native, this);
            let mut a = 0x11223344;
            let mut b = a;
            assert_eq!(
                query_2d390(this, id, Some(&mut a)),
                eax,
                "case {case} direct query {id:x}"
            );
            assert_eq!(
                query_2d2f0(&heap, this + 4, id, Some(&mut b)),
                eax,
                "case {case} interface query {id:x}"
            );
            assert_eq!([a, b], [out; 2], "case {case} query output {id:x}");
        }
        assert_eq!(heap, expected, "case {case} queried memory");

        let before_drop = globals(&g);
        match row[3] {
            0 => {
                assert_eq!(dll_main_e820(&mut heap, &mut dx7, &mut g, 0, 0, 0), 1);
                assert_eq!(globals(&g), (0, this, 0), "case {case} detach globals");
                let detached = heap.clone();
                let log = dx7.release_log.clone();
                assert_eq!(dll_main_e820(&mut heap, &mut dx7, &mut g, 0, 0, 0), 1);
                assert_eq!(
                    globals(&g),
                    (0, this, 0),
                    "case {case} repeated detach globals"
                );
                assert_eq!(heap, detached, "case {case} repeated detach memory");
                assert_eq!(dx7.release_log, log, "case {case} repeated detach calls");
            }
            1 => assert_eq!(release_2d310(&mut heap, &mut dx7, this), 0),
            2 => assert_eq!(release_2d2e0(&mut heap, &mut dx7, this + 4), 0),
            3 => {
                for offset in [0, 4, 0x38, 0x68] {
                    heap.set_word(this + offset, 0x12345678, 0);
                }
                if row[4] == u32::MAX {
                    heap.set_word(this + 0x2c, 0, 0);
                    expected.set_word(this + 0x2c, 0, 0);
                }
                destroy_2d330(&mut heap, &mut dx7, this);
            }
            method => panic!("case {case}: unknown drop method {method}"),
        }
        if row[3] != 0 {
            assert_eq!(
                globals(&g),
                before_drop,
                "case {case} manual release globals"
            );
        }
        let mut expected_log = Vec::new();
        for &i in row[52..57].iter().filter(|&&i| i != 0) {
            let p = addresses[i as usize];
            expected_log.push([if i == 5 { LOG_FREE } else { LOG_DELETE }, p, 0, 0]);
            assert!(expected.blocks.remove(&p).is_some());
        }
        assert_eq!(dx7.release_log, expected_log, "case {case} order of frees");
        assert_eq!(heap, expected, "case {case} memory after release");
    }
    assert_eq!(count, 36);
}

#[test]
fn shader_globals_and_null_allocations() {
    let mut dx7 = Dx7::captured();
    let mut heap = Heap::default();
    let mut g = ShaderGlobals::default();
    dx7.news = [Some(0)].into();
    dx7.mallocs.clear();
    dx7.release_log.clear();
    assert_eq!(
        dll_main_e820(&mut heap, &mut dx7, &mut g, 0x10000000, 1, 0),
        1
    );
    assert_eq!(globals(&g), (0x10000000, 0, 0));
    for reason in [2, 3, 0xffffffff] {
        assert_eq!(
            dll_main_e820(&mut heap, &mut dx7, &mut g, 0x20000000, reason, 1),
            1
        );
        assert_eq!(globals(&g), (0x10000000, 0, 0));
    }
    assert_eq!(release_2d310(&mut heap, &mut dx7, 0), 0);
    g.object_72068 = 0x12345678;
    g.created_7206c = 0x80;
    let mut stack_minus_30 = Some(0xfeed1234);
    assert_eq!(
        create_shader_2d130(&mut heap, &mut dx7, &mut g, [0; 4], &mut stack_minus_30),
        0x12345678
    );
    assert_eq!(stack_minus_30, Some(0xfeed1234));
    assert_eq!(globals(&g), (0x10000000, 0x12345678, 0x80));
    assert_eq!(dx7.news.len(), 1);
    for reason in [2, 3, 0xffffffff] {
        assert_eq!(
            dll_main_e820(&mut heap, &mut dx7, &mut g, 0x20000000, reason, 1),
            1
        );
        assert_eq!(globals(&g), (0x10000000, 0x12345678, 0x80));
    }
    g.created_7206c = 0;
    assert_eq!(
        create_shader_2d130(&mut heap, &mut dx7, &mut g, [0; 4], &mut stack_minus_30),
        0
    );
    assert_eq!(stack_minus_30, Some(0xfeed1234));
    assert_eq!(globals(&g), (0x10000000, 0, 1));
    assert!(dx7.news.is_empty());
    dx7.news.push_back(Some(0x31110000));
    assert_eq!(
        create_shader_2d130(&mut heap, &mut dx7, &mut g, [0; 4], &mut stack_minus_30),
        0
    );
    assert_eq!(stack_minus_30, Some(0xfeed1234));
    assert_eq!(dx7.news.len(), 1);
    panics_at(0xe84c, || {
        dll_main_e820(&mut heap, &mut dx7, &mut g, 0, 0, 0);
    });
    assert_eq!(globals(&g), (0x10000000, 0, 1));
    assert!(heap.blocks.is_empty() && dx7.release_log.is_empty());

    g.created_7206c = 0;
    dx7.news = [
        Some(0x31110000),
        Some(0x31120000),
        Some(0x31130000),
        Some(0x31140000),
    ]
    .into();
    dx7.mallocs = [0].into();
    panics_at(0x2d253, || {
        create_shader_2d130(&mut heap, &mut dx7, &mut g, [0; 4], &mut stack_minus_30);
    });
    assert_eq!(stack_minus_30, Some(0x640));
    assert_eq!(globals(&g), (0x10000000, 0, 1));
    assert!(dx7.news.is_empty() && dx7.mallocs.is_empty());
    assert!(dx7.release_log.is_empty());
    assert_eq!(heap.blocks.len(), 4);
    let mut object = vec![0xbaadf00d; 0xb8 / 4];
    object[..11].copy_from_slice(&[
        0x100645e0, 0x100652ac, 0x31120000, 0, 0xc8, 0x31130000, 0, 0xc8, 0x31140000, 0, 0xc8,
    ]);
    assert_eq!(heap.blocks[&0x31110000], object);
    for (p, size) in [
        (0x31120000, 0x640),
        (0x31130000, 0x960),
        (0x31140000, 0x320),
    ] {
        assert_eq!(heap.blocks[&p], vec![0xbaadf00d; size / 4]);
    }
}

#[test]
fn shader_interface_rejects_unknown_vtable() {
    let mut dx7 = Dx7::captured();
    dx7.release_log.clear();
    let mut heap = Heap::default();
    let this = 0x31110000;
    heap.blocks.insert(this, vec![0x12345678; 0xb8 / 4]);
    let mut g = ShaderGlobals {
        module_719f0: 0x10000000,
        object_72068: this,
        created_7206c: 1,
    };
    let before = heap.clone();
    let mut out = 0x11223344;
    panics_at(0x2d2fc, || {
        query_2d2f0(&heap, this + 4, 0, Some(&mut out));
    });
    assert_eq!(out, 0x11223344);
    panics_at(0x2d2fc, || {
        query_2d2f0(&heap, this + 4, 3, None);
    });
    panics_at(0x2d2e6, || {
        release_2d2e0(&mut heap, &mut dx7, this + 4);
    });
    panics_at(0xe84e, || {
        dll_main_e820(&mut heap, &mut dx7, &mut g, 0, 0, 0);
    });
    assert_eq!(globals(&g), (0x10000000, this, 1));
    assert_eq!(heap, before);
    assert!(dx7.release_log.is_empty());
}

#[test]
#[ignore = "requires the original GOG shader constructor trace"]
fn shader_constructor_live_matches_original() {
    let path =
        std::env::var_os("FPARKAN_TERRAIN_SHADER_CTOR").expect("FPARKAN_TERRAIN_SHADER_CTOR");
    let text = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for row in rows::<97>(&text) {
        count += 1;
        let this = row[0];
        let raw = row[1];
        let mut heap = Heap::default();
        heap.blocks.insert(this, row[5..51].to_vec());
        let mut dx7 = Dx7::captured();
        dx7.news = row[2..5].iter().copied().map(Some).collect();
        dx7.mallocs = [raw].into();
        dx7.release_log.clear();
        let mut stack_minus_30 = Some(0x12345678);
        assert_eq!(
            construct_2d1b0(&mut heap, &mut dx7, this, 0x10057f1f, &mut stack_minus_30),
            this
        );
        assert_eq!(stack_minus_30, Some(0x640));
        assert_eq!(heap.blocks[&this], row[51..97]);
        let aligned = raw.wrapping_add(0x10) & !15;
        assert_eq!(heap.word(this + 0x2c, 0), aligned);
        assert_eq!(heap.word(aligned.wrapping_sub(4), 0), raw);
        assert!(dx7.news.is_empty() && dx7.mallocs.is_empty());
        assert!(dx7.release_log.is_empty());
    }
    assert_eq!(count, 1);
    eprintln!(
        "matched the live shader constructor, all 46 object words and aligned allocation header"
    );
}
const CREATE_VECTORS: &str = "\
00000000 00000000 baadf00d 00000000 00000000 31150000 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000003 00000002 00000001\n\
00000004 00000000 baadf00d 00000001 00000000 31150004 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000003 00000002 00000001\n\
00000008 00000000 baadf00d 00000002 00000000 31150008 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000003 00000002 00000001\n\
0000000c 00000000 baadf00d 00000003 00000000 3115000c 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000003 00000002 00000000\n\
00000000 00000004 baadf00d 00000001 00000000 31150000 100652a4 1006527c 00000000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000003 00000001 00000000\n\
00000004 00000004 baadf00d 00000002 00000000 31150004 100652a4 1006527c 00000000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000003 00000001 00000000\n\
00000008 00000004 baadf00d 00000003 00000000 31150008 100652a4 1006527c 00000000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000003 00000000 00000000\n\
0000000c 00000004 baadf00d 00000000 00000000 3115000c 100652a4 1006527c 00000000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000003 00000001 00000000\n\
00000000 00000008 baadf00d 00000002 00000000 31150000 100652a4 1006527c 31120000 00000000 000000c8 00000000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000002 00000001 00000000\n\
00000004 00000008 baadf00d 00000003 00000000 31150004 100652a4 1006527c 31120000 00000000 000000c8 00000000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000002 00000000 00000000\n\
00000008 00000008 baadf00d 00000000 00000000 31150008 100652a4 1006527c 31120000 00000000 000000c8 00000000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000002 00000001 00000000\n\
0000000c 00000008 baadf00d 00000001 00000000 3115000c 100652a4 1006527c 31120000 00000000 000000c8 00000000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000002 00000001 00000000\n\
00000000 0000000c baadf00d 00000003 00000000 31150000 100652a4 1006527c 00000000 00000000 000000c8 00000000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000000 00000000 00000000\n\
00000004 0000000c baadf00d 00000000 00000000 31150004 100652a4 1006527c 00000000 00000000 000000c8 00000000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000001 00000000 00000000\n\
00000008 0000000c baadf00d 00000001 00000000 31150008 100652a4 1006527c 00000000 00000000 000000c8 00000000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000001 00000000 00000000\n\
0000000c 0000000c baadf00d 00000002 00000000 3115000c 100652a4 1006527c 00000000 00000000 000000c8 00000000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000004 00000001 00000000 00000000\n\
00000000 00000010 baadf00d 00000000 00000000 31150000 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000003 00000002 00000001 00000000\n\
00000004 00000010 baadf00d 00000001 00000000 31150004 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000003 00000002 00000001 00000000\n\
00000008 00000010 baadf00d 00000002 00000000 31150008 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000003 00000002 00000001 00000000\n\
0000000c 00000010 baadf00d 00000003 00000000 3115000c 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000003 00000002 00000000 00000000\n\
00000000 00000014 baadf00d 00000001 00000000 31150000 100652a4 1006527c 00000000 00000000 000000c8 31130000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000003 00000001 00000000 00000000\n\
00000004 00000014 baadf00d 00000002 00000000 31150004 100652a4 1006527c 00000000 00000000 000000c8 31130000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000003 00000001 00000000 00000000\n\
00000008 00000014 baadf00d 00000003 00000000 31150008 100652a4 1006527c 00000000 00000000 000000c8 31130000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000003 00000000 00000000 00000000\n\
0000000c 00000014 baadf00d 00000000 00000000 3115000c 100652a4 1006527c 00000000 00000000 000000c8 31130000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000003 00000001 00000000 00000000\n\
00000000 00000018 baadf00d 00000002 00000000 31150000 100652a4 1006527c 31120000 00000000 000000c8 00000000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000002 00000001 00000000 00000000\n\
00000004 00000018 baadf00d 00000003 00000000 31150004 100652a4 1006527c 31120000 00000000 000000c8 00000000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000002 00000000 00000000 00000000\n\
00000008 00000018 baadf00d 00000000 00000000 31150008 100652a4 1006527c 31120000 00000000 000000c8 00000000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000002 00000001 00000000 00000000\n\
0000000c 00000018 baadf00d 00000001 00000000 3115000c 100652a4 1006527c 31120000 00000000 000000c8 00000000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000002 00000001 00000000 00000000\n\
00000000 0000001c baadf00d 00000003 00000000 31150000 100652a4 1006527c 00000000 00000000 000000c8 00000000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000000 00000000 00000000 00000000\n\
00000004 0000001c baadf00d 00000000 00000000 31150004 100652a4 1006527c 00000000 00000000 000000c8 00000000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000001 00000000 00000000 00000000\n\
00000008 0000001c baadf00d 00000001 00000000 31150008 100652a4 1006527c 00000000 00000000 000000c8 00000000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000001 00000000 00000000 00000000\n\
0000000c 0000001c baadf00d 00000002 00000000 3115000c 100652a4 1006527c 00000000 00000000 000000c8 00000000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 baadf00c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d 100647e4 00000000 baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d baadf00d 00000005 00000001 00000000 00000000 00000000\n\
00000000 00000000 56565656 00000003 ffffffff 31150000 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 5656565c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd ffffffff 00000000 56565656 56565656 100647e4 00000000 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 56565656 00000004 00000003 00000002 00000000 00000000\n\
00000008 00000000 5f302e32 00000002 00000555 31150008 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 5f302e3c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 00000555 00000000 5f302e32 5f302e32 100647e4 00000000 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 5f302e32 00000005 00000004 00000003 00000002 00000001\n\
00000004 0000001c 8765432a 00000001 7f800001 31150004 100652a4 1006527c 00000000 00000000 000000c8 00000000 00000000 000000c8 00000000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 8765432c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 7f800001 00000000 8765432a 8765432a 100647e4 00000000 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 8765432a 00000005 00000001 00000000 00000000 00000000\n\
00000008 00000000 00000000 00000000 00000000 31150008 100652a4 1006527c 31120000 00000000 000000c8 31130000 00000000 000000c8 31140000 00000000 000000c8 31150010 00000000 000000c8 100647e4 00000000 0000000c 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 00000000 00000000 100647e4 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000005 00000004 00000003 00000002 00000001";

const QUERY_VECTORS: &str = "\
00000000 00000000 00000001 00000000\n\
00000000 00000004 00000001 00000000\n\
00000000 00000001 00000000 11223344\n\
00000000 00000003 00000000 11223344\n\
00000000 00000005 00000000 11223344\n\
00000000 80000004 00000000 11223344\n\
00000000 ffffffff 00000000 11223344\n\
fffffffc 00000000 00000001 00000000\n\
fffffffc 00000004 00000001 00000000\n\
fffffffc 00000001 00000000 11223344\n\
fffffffc 00000003 00000000 11223344\n\
fffffffc 00000005 00000000 11223344\n\
fffffffc 80000004 00000000 11223344\n\
fffffffc ffffffff 00000000 11223344\n\
31110000 00000000 00000001 31110004\n\
31110000 00000004 00000001 31110004\n\
31110000 00000001 00000000 11223344\n\
31110000 00000003 00000000 11223344\n\
31110000 00000005 00000000 11223344\n\
31110000 80000004 00000000 11223344\n\
31110000 ffffffff 00000000 11223344";
