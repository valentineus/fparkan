use super::*;

const PROVIDER: u32 = 0x3400_0000;
const MESH: u32 = 0x3401_0000;
const TABLE: u32 = 0x3402_0000;
const OUTPUT: u32 = 0x3403_0000;
const METHOD: u32 = 0x1234_5678;
const MODES: [u32; 6] = [0, 1, 2, 3, 0x8000_0000, u32::MAX];

fn run(mode: u32, alias: u32) -> [u32; 12] {
    let mut heap = Heap::default();
    for (address, words) in [(PROVIDER, 8), (MESH, 1), (TABLE, 10), (OUTPUT, 4)] {
        heap.blocks.insert(address, vec![0; words]);
    }
    heap.set_word(PROVIDER + 0x1c, MESH, 0);
    heap.set_word(MESH, TABLE, 0);
    heap.set_word(TABLE + 0x24, METHOD, 0);
    for i in 0..4 {
        heap.set_word(OUTPUT + 4 * i, 0x7654_3210 + i, 0);
    }
    let output = match alias {
        0 => 0,
        1 => OUTPUT + 4,
        2 => PROVIDER + 0x1c,
        3 => MESH,
        4 => TABLE + 0x24,
        _ => panic!("invalid output alias"),
    };
    let seed = 0x7182_a3b4 ^ mode ^ alias;
    let mut calls = 0;
    let eax = sphere_330a0(
        &mut heap,
        PROVIDER,
        mode,
        output,
        |heap, mesh, slot| {
            assert_eq!((mesh, slot), (MESH, TABLE + 0x24));
            Ok(heap.word(slot, 0x330b4))
        },
        |heap, mesh, method, m, out| {
            calls += 1;
            assert_eq!((mesh, method, m, out), (MESH, METHOD, mode, output));
            if out != 0 {
                heap.set_word(out, mode ^ seed, 0);
            }
            Ok::<_, ()>(0xf000_0000 ^ mode ^ seed)
        },
    )
    .unwrap();
    let mut result = [0; 12];
    result[..5].copy_from_slice(&[mode, alias, seed, eax, calls]);
    result[5..8].copy_from_slice(&[
        if heap.word(PROVIDER + 0x1c, 0) == MESH {
            1
        } else {
            heap.word(PROVIDER + 0x1c, 0)
        },
        if heap.word(MESH, 0) == TABLE {
            2
        } else {
            heap.word(MESH, 0)
        },
        heap.word(TABLE + 0x24, 0),
    ]);
    for i in 0..4 {
        result[8 + i] = heap.word(OUTPUT + i as u32 * 4, 0);
    }
    result
}

#[test]
fn forwards_modes_aliases_and_return() {
    for mode in MODES {
        for alias in 0..5 {
            let result = run(mode, alias);
            assert_eq!(result[4], 1);
            assert_eq!(result[3], 0xf000_0000 ^ mode ^ result[2]);
        }
    }
}

#[test]
#[ignore = "requires the GOG Terrain image and built terrain_building_sphere.exe"]
fn matches_native_forwarding() {
    let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/terrain_building_sphere.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = std::process::Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.status);
    let mut rows = 0;
    for line in std::str::from_utf8(&output.stdout).unwrap().lines() {
        let words: Vec<_> = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(words.len(), 12);
        assert!(MODES.contains(&words[0]) && words[1] < 5);
        assert_eq!(run(words[0], words[1]).as_slice(), words, "{line}");
        rows += 1;
    }
    assert_eq!(rows, 30);
}
