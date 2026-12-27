use super::*;

const HALL: u32 = 0x1000;
const POINTS: u32 = 0x2000;
const OUTER: u32 = 0x3000;
const TABLE: u32 = 0x4000;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(HALL, vec![0; 0x80 / 4]);
    heap.blocks.insert(POINTS, vec![0; 0x120 / 4]);
    heap.blocks.insert(OUTER, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0x10001111]);
    heap.blocks.insert(PRIMARY_TABLE, vec![0x1000aab0]);
    for (address, value) in [
        (HALL, 0xdeadbeef),
        (HALL + 4, PRIMARY_TABLE),
        (HALL + 0x50, POINTS),
    ] {
        heap.set_word(address, value, 0);
    }
    heap
}

#[test]
fn queries_and_slots() {
    let mut heap = fixture();
    let mut out = 0x7777;
    for (iid, expected, eax) in [(0, HALL, 1), (0x303, HALL, 1), (0x10, 0, 0)] {
        let result = query_ab10(&mut heap, HALL, iid, &mut out, |_, _, _, _, _| {
            panic!("unexpected query")
        });
        assert_eq!((result, out), (eax, expected));
        assert_eq!(query_aab0(HALL + 4, iid, &mut out), eax);
        assert_eq!(out, expected);
    }
    heap.set_word(HALL + 8, OUTER, 0);
    let result = query_ab10(
        &mut heap,
        HALL,
        0x303,
        &mut out,
        |heap, receiver, method, iid, out| {
            assert_eq!((receiver, method, iid, *out), (OUTER, 0x10001111, 0x303, 0));
            heap.set_word(HALL + 0x48, u32::MAX, 0);
            *out = 0xfeed;
            0x80000001
        },
    );
    assert_eq!((result, out), (0x80000001, 0xfeed));
    assert_eq!(count_b320(&heap, HALL), u32::MAX);
    for index in [0_u32, 1, u32::MAX] {
        assert_eq!(
            item_b330(&heap, HALL, index),
            POINTS.wrapping_add(index.wrapping_mul(0x38))
        );
    }
}

#[test]
fn zone_records_follow_the_selected_table_and_indirection() {
    let mut heap = fixture();
    let rows = 0x5000;
    heap.blocks.insert(rows, vec![0; 0x38 / 4 * 3]);
    heap.set_word(HALL + 0x28, POINTS, 0);
    heap.set_word(HALL + 0x50, rows, 0);
    heap.set_word(rows + 0x38, 2, 0);
    for kind in 0..16 {
        let reference = [(1 << 16) | kind, 0xdead_beef];
        let expected = match kind {
            3 => (rows + 0x38 + 4, POINTS + 2 * 0x5c + 0x50),
            6 => (POINTS + 0x5c + 0x2c, POINTS + 0x5c + 0x50),
            _ => (0, 0),
        };
        assert_eq!(zone_provider_bad0(&heap, HALL, reference), expected.0);
        assert_eq!(zone_label_bc60(&heap, HALL, reference), expected.1);
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 HallWay field oracle"]
fn zone_records_match_native() {
    use std::{fmt::Write, path::PathBuf, process::Command};

    const ROWS: u32 = 0x5000;
    const ITEMS: u32 = 0x6000;
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/arealmap-hallway-fields.exe");
    let result = Command::new(exe)
        .arg(root.join("ArealMap.dll"))
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let actual = String::from_utf8(result.stdout).unwrap();
    let mut heap = fixture();
    heap.blocks.insert(ROWS, vec![0; 0x38 * 3 / 4]);
    heap.blocks.insert(ITEMS, vec![0; 0x5c * 3 / 4]);
    heap.set_word(HALL + 0x28, ITEMS, 0);
    heap.set_word(HALL + 0x50, ROWS, 0);
    for (i, row) in [2, 0, 1].into_iter().enumerate() {
        heap.set_word(ROWS + i as u32 * 0x38, row, 0);
    }
    let before = heap.clone();
    let normalize = |address| match address {
        0 => (0, 0),
        x if (ROWS..ROWS + 0x38 * 3).contains(&x) => (1, x - ROWS),
        x if (ITEMS..ITEMS + 0x5c * 3).contains(&x) => (2, x - ITEMS),
        _ => panic!("unexpected address {address:#x}"),
    };
    let mut expected = String::new();
    for kind in 0..16 {
        for index in 0..3 {
            let reference = [(index << 16) | kind, 0xdead_beef];
            let (p_class, p_offset) = normalize(zone_provider_bad0(&heap, HALL, reference));
            let (l_class, l_offset) = normalize(zone_label_bc60(&heap, HALL, reference));
            writeln!(
                expected,
                "{kind:x} {index:x} {p_class} {p_offset:x} {l_class} {l_offset:x} "
            )
            .unwrap();
        }
    }
    assert_eq!(heap, before);
    assert_eq!(actual.replace("\r\n", "\n"), expected);
}

#[test]
#[ignore = "requires x86 oracle and GOG DLLs"]
fn native_queries_and_slots() {
    let oracle = std::env::var_os("FPARKAN_AREALMAP_LINK_OBJECTS_ORACLE").unwrap();
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let result = std::process::Command::new(oracle)
        .arg(root)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let output = String::from_utf8(result.stdout).unwrap();
    let mut expected = Vec::new();
    for case in 0..4 {
        let mut heap = fixture();
        if case == 3 {
            heap.set_word(HALL + 8, OUTER, 0);
        }
        let iid = match case {
            0 => 0,
            1 => 0x303,
            _ => 0x10,
        };
        let mut out = 0x7777;
        let mut calls = 0;
        let eax = query_ab10(
            &mut heap,
            HALL,
            iid,
            &mut out,
            |_, receiver, method, requested, out| {
                assert_eq!((receiver, method, requested), (OUTER, 0x10001111, iid));
                calls += 1;
                *out = 0xfeed;
                0x80000001
            },
        );
        let normalized = if out == HALL { 2 } else { out };
        expected.push(format!("H {case} {eax:08x} {normalized:08x} {calls:08x}"));
    }
    for (case, count) in [0, 3, u32::MAX, 0x80000000].into_iter().enumerate() {
        let mut heap = fixture();
        heap.set_word(HALL + 0x48, count, 0);
        let id = [0, 0x12345678, u32::MAX, 0x80000000][case];
        let mut line = format!("S {case} {id:08x} {:08x}", count_b320(&heap, HALL));
        for index in [0_u32, 1, u32::MAX] {
            let offset = item_b330(&heap, HALL, index).wrapping_sub(POINTS);
            line.push_str(&format!(" {offset:08x}"));
        }
        expected.push(line);
    }
    let actual: Vec<_> = output
        .lines()
        .filter(|line| line.starts_with("H ") || line.starts_with("S "))
        .map(str::to_owned)
        .collect();
    assert_eq!(expected, actual);
}
