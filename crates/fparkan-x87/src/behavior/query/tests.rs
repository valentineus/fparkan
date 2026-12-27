use super::*;

const OWNER: u32 = 0x1000;
const TABLE: u32 = 0x2000;
const OUTER: u32 = 0x3000;
const OUTER_TABLE: u32 = 0x4000;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    for (at, len) in [(OWNER, 0x5c / 4), (TABLE, 1), (OUTER, 1), (OUTER_TABLE, 1)] {
        heap.blocks.insert(at, vec![0; len]);
    }
    heap.set_word(OWNER + 0xc, TABLE, 0);
    heap.set_word(TABLE, 0x1000_5700, 0);
    heap.set_word(OUTER, OUTER_TABLE, 0);
    heap.set_word(OUTER_TABLE, 0xfeed, 0);
    heap
}

#[test]
fn local_selectors_write_the_original_interfaces() {
    for iid in (0..=0x27).chain([0x303, u32::MAX]) {
        for owner in [0, OWNER] {
            let mut out = 0xa5a5_a5a5;
            let eax = query_local_5700(owner + 0xc, iid, &mut out);
            let expected = match iid {
                0 | 0x10 => (1, owner),
                7 => (1, if owner == 0 { 0 } else { owner + 4 }),
                0x26 => (1, if owner == 0 { 0 } else { owner + 8 }),
                _ => (0, 0),
            };
            assert_eq!((eax, out), expected, "iid={iid:#x}");
        }
    }
}

#[test]
fn outer_and_foreign_embedded_queries_preserve_their_result() {
    let mut heap = fixture();
    let mut out = 0xa5a5_a5a5;
    assert_eq!(
        query_owner_56d0(&mut heap, OWNER, 0x10, &mut out, |_, _, _, _, _| Err(())),
        Ok(1)
    );
    assert_eq!(out, OWNER);
    heap.set_word(OWNER + 0x58, OUTER, 0);
    let eax = query_owner_56d0(
        &mut heap,
        OWNER,
        0x303,
        &mut out,
        |heap, receiver, method, iid, out| {
            assert_eq!((receiver, method, iid, *out), (OUTER, 0xfeed, 0x303, OWNER));
            heap.set_word(OUTER_TABLE, 0xbeef, 0);
            *out = 0;
            Ok::<_, ()>(0x8000_0001)
        },
    );
    assert_eq!((eax, out), (Ok(0x8000_0001), 0));
    heap.set_word(OWNER + 0x58, 0, 0);
    heap.set_word(TABLE, 0x1234, 0);
    let eax = query_owner_56d0(
        &mut heap,
        OWNER,
        7,
        &mut out,
        |_, receiver, method, iid, _| {
            assert_eq!((receiver, method, iid), (OWNER + 0xc, 0x1234, 7));
            Err::<u32, _>(())
        },
    );
    assert_eq!((eax, out), (Err(()), 0));
}

#[test]
#[ignore = "requires GOG Behavior.dll and the x86 query oracle"]
fn matches_native_queries() {
    use std::{path::PathBuf, process::Command};

    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/behavior-query.exe");
    let result = Command::new(exe)
        .arg(root.join("Behavior.dll"))
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let actual = String::from_utf8(result.stdout).unwrap();
    let mut expected = String::new();
    for iid in (0..=0x27).chain([0x303, u32::MAX]) {
        for has_outer in 0..2 {
            let mut heap = fixture();
            heap.set_word(OWNER + 0x58, if has_outer == 0 { 0 } else { OUTER }, 0);
            let before = heap.clone();
            for mode in 0..3 {
                for status in [0, 1, 0x8000_0001] {
                    let mut out = 0xa5a5_a5a5;
                    let mut calls = 0;
                    let eax = query_owner_56d0(
                        &mut heap,
                        OWNER,
                        iid,
                        &mut out,
                        |_, receiver, method, selector, out| {
                            assert_eq!(
                                (receiver, method, selector, *out),
                                (OUTER, 0xfeed, iid, 0xa5a5_a5a5)
                            );
                            calls += 1;
                            if mode == 1 {
                                *out = 0;
                            }
                            if mode == 2 {
                                *out = 0x5000;
                            }
                            Ok::<_, ()>(status)
                        },
                    )
                    .unwrap();
                    let identity = match out {
                        0 => 0,
                        OWNER => 1,
                        x if x == OWNER + 4 => 2,
                        x if x == OWNER + 8 => 3,
                        0x5000 => 4,
                        0xa5a5_a5a5 => 5,
                        _ => panic!("unexpected output {out:#x}"),
                    };
                    assert_eq!(heap, before);
                    use std::fmt::Write;
                    writeln!(
                        expected,
                        "{iid:08x} {has_outer} {mode} {status:08x} {eax:08x} {identity} {calls}"
                    )
                    .unwrap();
                }
            }
        }
    }
    assert_eq!(actual.replace("\r\n", "\n"), expected);
}
