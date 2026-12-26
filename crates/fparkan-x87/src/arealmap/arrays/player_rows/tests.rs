use super::*;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const BASE: u32 = 0x10000;
const ROW: u32 = BASE + 8;
const IMAGE: u32 = 0x1000_0000;

fn oracle() -> PathBuf {
    std::env::var_os("FPARKAN_AREALMAP_PLAYER_ROWS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-player-rows.exe")
        })
}

fn original_dll() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
        .join("ArealMap.dll")
}

fn guarded(seed: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(
        BASE,
        (0..9u32)
            .map(|i| seed.wrapping_add(i.wrapping_mul(0x9e37_79b9)))
            .collect(),
    );
    heap
}

#[test]
fn construction_and_null_destruction_preserve_guards_and_step() {
    for seed in [0, 1, 0xa55a_c33c, u32::MAX] {
        let mut heap = guarded(seed);
        let mut expected = heap.clone();
        for offset in [4, 8, 0xc] {
            expected.set_word(ROW + offset, 0, 0);
        }
        expected.set_word(ROW + 0x10, 0x10, 0);
        expected.set_word(ROW, IMAGE + 0x392f4, 0);
        assert_eq!(construct_player_row_2c8b0(&mut heap, ROW, IMAGE), ROW);
        assert_eq!(heap, expected);
        assert_eq!(
            destroy_player_row_58d0(&mut heap, ROW, IMAGE, |_, _, _| panic!("null delete")),
            0
        );
        assert_eq!(heap, expected);
    }
}

#[test]
fn destruction_calls_delete_before_clearing_and_preserves_callback_eax() {
    let mut heap = guarded(0x1234_5678);
    heap.set_word(ROW + 0xc, 0x7654_3210, 0);
    let step = heap.word(ROW + 0x10, 0);
    let mut expected = heap.clone();
    expected.set_word(ROW, IMAGE + 0x392f4, 0);
    expected.set_word(ROW + 0x18, 0xdead_beef, 0);
    for offset in [0xc, 8, 4] {
        expected.set_word(ROW + offset, 0, 0);
    }
    let mut called = false;
    let eax = destroy_player_row_58d0(&mut heap, ROW, IMAGE, |heap, allocation, rva| {
        assert_eq!((allocation, rva), (0x7654_3210, 0x58e1));
        assert_eq!(heap.word(ROW, 0), IMAGE + 0x392f4);
        assert_eq!(heap.word(ROW + 0xc, 0), allocation);
        assert_eq!(heap.word(ROW + 0x10, 0), step);
        heap.set_word(ROW + 0x18, 0xdead_beef, 0);
        heap.set_word(ROW + 4, 0x1234, 0);
        called = true;
        0x89ab_cdef
    });
    assert!(called);
    assert_eq!(eax, 0x89ab_cdef);
    assert_eq!(heap, expected);
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and the x86 oracle"]
fn leaves_match_original() {
    let mut child = Command::new(oracle())
        .arg(original_dll())
        .arg("--stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let seeds = [0, 1, 0xa55a_c33c, u32::MAX];
    {
        let stdin = child.stdin.as_mut().unwrap();
        for seed in seeds {
            let mut heap = guarded(seed);
            heap.set_word(ROW + 0xc, 0, 0);
            for word in &heap.blocks[&BASE] {
                stdin.write_all(&word.to_le_bytes()).unwrap();
            }
        }
    }
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout.len(), seeds.len() * 80);
    for (seed, packet) in seeds.into_iter().zip(output.stdout.chunks_exact(80)) {
        let words: Vec<u32> = packet
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        let mut heap = guarded(seed);
        heap.set_word(ROW + 0xc, 0, 0);
        assert_eq!(construct_player_row_2c8b0(&mut heap, ROW, IMAGE), ROW);
        assert_eq!(words[0], 0x0510_0008);
        assert_eq!(&heap.blocks[&BASE], &words[2..11]);
        let mut heap = guarded(seed);
        heap.set_word(ROW + 0xc, 0, 0);
        assert_eq!(
            destroy_player_row_58d0(&mut heap, ROW, IMAGE, |_, _, _| unreachable!()),
            words[1]
        );
        assert_eq!(&heap.blocks[&BASE], &words[11..20]);
    }
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and the x86 oracle"]
fn factory_rows_match_original() {
    let output = Command::new(oracle())
        .arg(original_dll())
        .arg("--factory")
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.status);
    assert_eq!(
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        [
            "group=0 capacity=33 active=32",
            "group=0 delete_eax=00000001",
            "group=1 capacity=129 active=128",
            "group=1 delete_eax=00000001",
        ]
    );
}
