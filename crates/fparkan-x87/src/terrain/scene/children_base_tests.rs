use super::*;
use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};

const SCENE: u32 = 0x3900_0000;
const SEPARATE: u32 = 0x3901_0000;

fn run(list: u32, count: u32, mode: u32, seed: u32) -> [u32; 16] {
    let mut heap = Heap::default();
    let words = |initial: u32, n: u32| {
        (0..n)
            .map(|i| initial.wrapping_add(i.wrapping_mul(0x9e37_79b9)))
            .collect::<Vec<_>>()
    };
    heap.blocks.insert(SCENE, words(seed, 8));
    heap.blocks.insert(SEPARATE, words(!seed, 3));
    heap.set_word(SCENE + 0x10, list, 0);
    heap.set_word(SCENE + 0x14, count, 0);
    let out = match mode {
        0 => SEPARATE + 4,
        1 => SCENE + 0x10,
        2 => SCENE + 0x14,
        3 => SCENE + 0x11,
        4 => SCENE + 0x13,
        5 => SEPARATE + 1,
        _ => panic!("invalid output mode {mode}"),
    };
    let eax = children_17760(&mut heap, SCENE, out, |_| panic!("unexpected report"));
    let mut result = [0; 16];
    result[..5].copy_from_slice(&[list, count, mode, seed, eax]);
    for i in 0..8 {
        result[5 + i] = heap.word(SCENE + i as u32 * 4, 0);
    }
    for i in 0..3 {
        result[13 + i] = heap.word(SEPARATE + i as u32 * 4, 0);
    }
    result
}

// AniMesh.dll SHA-256 65659bf67f20e5be77d67a5b2f59968f61b94293143807fa59ca451c560c4f7e.
// Rows from animesh_scene_base.exe, covering every output alias.
const NATIVE: &str = r#"B 00000000 00000000 00000000 7182a3b4 00000000 7182a3b4 0fba1d6d adf19726 4c2910df 00000000 00000000 26cf7e0a c506f7c3 8e7d5c4b 00000000 caec4fbd
B 00000000 00000000 00000001 7182a3b5 00000000 7182a3b5 0fba1d6e adf19727 4c2910e0 00000000 00000000 26cf7e0b c506f7c4 8e7d5c4a 2cb4d603 caec4fbc
B 00000000 00000000 00000002 7182a3b6 00000000 7182a3b6 0fba1d6f adf19728 4c2910e1 00000000 00000000 26cf7e0c c506f7c5 8e7d5c49 2cb4d602 caec4fbb
B 00000000 00000000 00000003 7182a3b7 00000000 7182a3b7 0fba1d70 adf19729 4c2910e2 00000000 00000000 26cf7e0d c506f7c6 8e7d5c48 2cb4d601 caec4fba
B 00000000 00000000 00000004 7182a3b0 00000000 7182a3b0 0fba1d69 adf19722 4c2910db 00000000 00000000 26cf7e06 c506f7bf 8e7d5c4f 2cb4d608 caec4fc1
B 00000000 00000000 00000005 7182a3b1 00000000 7182a3b1 0fba1d6a adf19723 4c2910dc 00000000 00000000 26cf7e07 c506f7c0 0000004e 2cb4d600 caec4fc0
B 89abcdef 80000000 00000002 78296e59 89abcdef 78296e59 1660e812 b49861cb 52cfdb84 89abcdef 89abcdef 2d7648af cbadc268 87d691a6 260e0b5f c4458518
B 89abcdef 80000000 00000004 78296e5f 8089abcd 78296e5f 1660e818 b49861d1 52cfdb8a efabcdef 8089abcd 2d7648b5 cbadc26e 87d691a0 260e0b59 c4458512
"#;

fn check_rows(rows: &str) -> usize {
    let mut count = 0;
    for line in rows.lines().filter(|line| line.starts_with("B ")) {
        let expected: Vec<_> = line[2..]
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(expected.len(), 16, "{line}");
        let actual = run(expected[0], expected[1], expected[2], expected[3]);
        assert_eq!(actual.as_slice(), expected, "{line}");
        count += 1;
    }
    count
}

#[test]
fn children_17760_native_aliases_and_null_report() {
    assert_eq!(check_rows(NATIVE), 8);
    let reported = Cell::new(None);
    let mut heap = Heap::default();
    // Even an invalid scene is read after the null-output report.
    let fault = catch_unwind(AssertUnwindSafe(|| {
        children_17760(&mut heap, SCENE, 0, |message| {
            reported.set(Some(message));
            0
        })
    }));
    assert!(fault.is_err());
    assert_eq!(reported.get(), Some(0x22774));

    heap.blocks.insert(SCENE, vec![0x89ab_cdef; 8]);
    let before = heap.clone();
    reported.set(None);
    let fault = catch_unwind(AssertUnwindSafe(|| {
        children_17760(&mut heap, SCENE, 0, |message| {
            reported.set(Some(message));
            0
        })
    }));
    assert!(fault.is_err());
    assert_eq!(reported.get(), Some(0x22774));
    assert_eq!(heap, before);
}

#[test]
#[ignore = "requires the GOG AniMesh image and built animesh_scene_base.exe"]
fn children_17760_matches_native() {
    let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/animesh_scene_base.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = std::process::Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.status);
    assert_eq!(
        check_rows(std::str::from_utf8(&output.stdout).unwrap()),
        120
    );
}
