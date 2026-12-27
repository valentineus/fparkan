use super::*;

const BUILDING: u32 = 0x1000;
const MESH: u32 = 0x2000;
const OWNER: u32 = 0x3000;
const HALL: u32 = 0x4000;
const OUTER: u32 = 0x5000;
const TABLE: u32 = 0x6000;
const MESH_TABLE: u32 = 0x1002_057c;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    for (address, words) in [(BUILDING, 0x40 / 4), (MESH, 0x900 / 4)] {
        heap.blocks.insert(address, vec![0; words]);
    }
    heap.blocks.insert(SCENE_TABLE, vec![0x1003_39f0]);
    heap.blocks.insert(MESH_TABLE, vec![0x1000_6f70]);
    heap.blocks.insert(OUTER, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0x10001111]);
    for (address, value) in [
        (BUILDING, 0xdeadbeef),
        (BUILDING + 8, SCENE_TABLE),
        (BUILDING + 0x34, MESH),
        (MESH, MESH_TABLE),
        (MESH + 0x14 + 0x1d8, OWNER),
        (MESH + 0x14 + 0x3e4, HALL),
    ] {
        heap.set_word(address, value, 0);
    }
    heap
}

#[test]
fn local_interfaces_and_mutable_dispatch() {
    let mut heap = fixture();
    for (iid, offset) in [(0, 0), (6, 0), (0x11, 4), (0x17, 0xc), (0x18, 0x10)] {
        let mut out = 0x7777;
        let eax = query_33ab0(&mut heap, BUILDING, iid, &mut out, |_, _, _, _, _| {
            panic!("unexpected query")
        });
        assert_eq!((eax, out), (1, BUILDING + offset));
    }
    let mut out = 0;
    let eax = query_339f0(
        &mut heap,
        BUILDING + 8,
        0x303,
        &mut out,
        |heap, receiver, method, iid, out| {
            assert_eq!((receiver, method, iid), (MESH, 0x1000_6f70, 0x303));
            heap.set_word(BUILDING + 0x14, OUTER, 0);
            *out = 0xfeed;
            0x80000001
        },
    );
    assert_eq!((eax, out), (0x80000001, 0xfeed));
    let eax = query_33ab0(
        &mut heap,
        BUILDING,
        0x10,
        &mut out,
        |_, receiver, method, iid, out| {
            assert_eq!(
                (receiver, method, iid, *out),
                (OUTER, 0x10001111, 0x10, 0xfeed)
            );
            *out = 0;
            0
        },
    );
    assert_eq!((eax, out), (0, 0));
}

#[test]
#[ignore = "requires x86 oracle and GOG DLLs"]
fn native_building_queries() {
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
    for case in 0..5 {
        let mut heap = fixture();
        if case == 2 {
            heap.set_word(MESH + 0x14 + 0x3e4, 0, 0);
        }
        if case == 3 {
            heap.set_word(BUILDING + 0x14, OUTER, 0);
        }
        if case == 4 {
            heap.set_word(MESH + 0x18, OUTER, 0);
        }
        let iid = if case == 0 || case == 3 { 0x10 } else { 0x303 };
        let mut out = 0x7777;
        let mut calls = 0;
        let eax = query_33ab0(
            &mut heap,
            BUILDING,
            iid,
            &mut out,
            |heap, receiver, method, id, out| {
                assert_eq!(id, iid);
                if receiver == OUTER {
                    assert_eq!(method, 0x10001111);
                    calls += 1;
                    *out = 0xfeed;
                    return 0x80000001;
                }
                assert_eq!((receiver, method), (MESH, 0x1000_6f70));
                if heap.word(MESH + 0x18, 0) != 0 {
                    calls += 1;
                    *out = 0xfeed;
                    return 0x80000001;
                }
                let offset = 0x198 + ((iid >> 8) * 48 + (iid & 0xff)) * 4;
                *out = heap.word(MESH + 0x14 + offset, 0);
                u32::from(*out != 0)
            },
        );
        let normalized = match out {
            OWNER => 1,
            HALL => 2,
            other => other,
        };
        expected.push(format!("B {case} {eax:08x} {normalized:08x} {calls:08x}"));
    }
    for (case, (iid, offset)) in [(0, 0), (6, 0), (0x11, 4), (0x17, 0xc), (0x18, 0x10)]
        .into_iter()
        .enumerate()
    {
        let mut heap = fixture();
        let mut out = 0;
        let eax = query_33ab0(&mut heap, BUILDING, iid, &mut out, |_, _, _, _, _| {
            panic!("unexpected query")
        });
        assert_eq!(out, BUILDING + offset);
        expected.push(format!("L {case} {eax:08x} {offset:08x}"));
    }
    let actual: Vec<_> = output
        .lines()
        .filter(|line| line.starts_with("B ") || line.starts_with("L "))
        .map(str::to_owned)
        .collect();
    assert_eq!(expected, actual);
}
