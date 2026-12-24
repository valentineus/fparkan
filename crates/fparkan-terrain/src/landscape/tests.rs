use super::*;

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// RVAs 0x106d0 and 0x10680. s7m10-land.cpp/.log.
const SMALL: &str = "L 0 0 0000000c 00000000 2468ace0 0
L 0 0 0000000d 00000001 00000000 0
L 0 0 0000000e 00000001 00000000 0
L 0 1 00000000 00000001 32000004 0
L 0 1 00000001 00000001 3200013c 0
L 0 1 00000005 00000001 32000134 0
L 0 1 00000006 00000001 32000004 0
L 0 1 0000000a 00000001 32000140 0
L 0 1 0000000d 00000001 ab007be0 0
L 0 1 0000000e 00000001 ab007bfc 0
L 0 1 0000000f 00000000 2468ace0 0
L 0 1 00000013 00000001 ab007be8 0
L 0 1 00000018 00000001 32000138 0
L 0 1 00000022 00000001 32000144 0
L 0 1 00000109 00000001 ab007bf4 0
L 0 1 00000203 00000001 ab007bf0 0
L 0 1 00000302 00000001 ab007bec 0
L 0 1 00000303 00000000 2468ace0 0
L 0 1 ffffffff 00000000 2468ace0 0
L 1 0 00000002 00000000 2468ace0 0
L 1 0 00000005 00000001 32000134 0
L 1 0 00000006 00000001 32000004 0
L 2 0 00000002 f00d0002 2468ace0 1
L 2 0 00000005 f00d0005 11111114 1
L 2 0 00000006 f00d0006 2468ace0 1
L 3 0 00000000 00000001 00000000 0
L 3 0 00000001 00000001 00000000 0
L 3 0 00000005 00000001 00000000 0
L 3 0 0000000a 00000001 00000000 0
L 3 0 00000018 00000001 00000000 0
L 3 0 00000022 00000001 00000000 0";

const BASE: u32 = 0x32000000;
const OUTER: u32 = 0x42000000;

fn check_vectors(text: &str) -> (usize, bool, Option<usize>) {
    let mut count = 0;
    let mut manager = false;
    let mut reported = None;
    for line in text.lines().filter(|line| !line.is_empty()) {
        let mut fields = line.split_whitespace();
        let kind = fields.next().unwrap();
        if kind == "M" {
            assert!(count == 0 && !manager && reported.is_none());
            manager = true;
            continue;
        }
        if kind == "OK" {
            assert!(reported.is_none());
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        assert_eq!(kind, "L");
        assert!(reported.is_none());
        let fields: Vec<u32> = fields
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        let [mode, data, id, eax, expected_out, expected_calls]: [u32; 6] =
            fields.try_into().unwrap();
        let mut heap = Heap::default();
        let mut block = vec![0; 0x7d40 / 4];
        block[0] = 0x100644d0;
        block[1] = 0x10064474;
        block[0x134 / 4] = 0x10064444;
        for offset in [0x7be0, 0x7be8, 0x7bec, 0x7bf0, 0x7bf4, 0x7bfc] {
            block[offset / 4] = if data == 0 {
                0
            } else {
                0xab000000 + offset as u32
            };
        }
        block[0x274 / 4] = if mode == 2 { OUTER } else { 0 };
        heap.blocks.insert(BASE, block);
        let before = heap.clone();
        let mut out = 0x2468ace0;
        let mut calls = 0;
        let actual_eax = match mode {
            0 => query_landscape_106d0(&heap, BASE, id, &mut out),
            3 => query_landscape_106d0(&heap, 0, id, &mut out),
            1 | 2 => query_scene_10680(&heap, BASE + 4, id, &mut out, |p, selector, out| {
                calls += 1;
                assert_eq!(p, OUTER, "{line}");
                assert_eq!(selector, id, "{line}");
                assert_eq!(*out, 0x2468ace0, "{line}");
                if id & 1 != 0 {
                    *out = 0x11111111 ^ id;
                }
                0xf00d0000_u32.wrapping_add(id)
            }),
            _ => panic!("unexpected mode: {line}"),
        };
        assert_eq!(actual_eax, eax, "{line}");
        assert_eq!(out, expected_out, "{line}");
        assert_eq!(calls, expected_calls, "{line}");
        assert_eq!(heap, before, "{line}");
        count += 1;
    }
    (count, manager, reported)
}

#[test]
fn landscape_queries_match_original_vectors() {
    assert_eq!(check_vectors(SMALL), (31, false, None));
}

#[test]
#[ignore = "requires the original GOG Terrain landscape query vector table"]
fn landscape_queries_match_original_full() {
    let path =
        std::env::var_os("FPARKAN_TERRAIN_LAND_QUERIES").expect("FPARKAN_TERRAIN_LAND_QUERIES");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(check_vectors(&text), (476, true, Some(476)));
}

#[test]
#[should_panic(expected = "Terrain.dll RVA 0x106a5")]
fn landscape_scene_unknown_vtable() {
    let mut heap = Heap::default();
    let mut block = vec![0; 0x7d40 / 4];
    block[0] = 0x12345678;
    block[1] = 0x10064474;
    heap.blocks.insert(BASE, block);
    query_scene_10680(&heap, BASE + 4, 0, &mut 0, |_, _, _| unreachable!());
}
