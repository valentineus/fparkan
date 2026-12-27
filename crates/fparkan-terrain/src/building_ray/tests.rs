use super::*;

const PROVIDER: u32 = 0x3400_0000;
const MESH: u32 = 0x3401_0000;
const TABLE: u32 = 0x3402_0000;
const DATA: u32 = 0x3403_0000;
const METHOD: u32 = 0x1234_5678;
const MODES: [u32; 6] = [0, 1, 2, 0x8000_0000, u32::MAX, 0x1234_5678];

fn run(mode: u32, alias: u32) -> [u32; 12] {
    let mut heap = Heap::default();
    for (base, size) in [(PROVIDER, 8), (MESH, 1), (TABLE, 8), (DATA, 4)] {
        heap.blocks.insert(base, vec![0; size]);
    }
    heap.set_word(PROVIDER + 0x1c, MESH, 0);
    heap.set_word(MESH, TABLE, 0);
    heap.set_word(TABLE + 0x1c, METHOD, 0);
    for i in 0..4 {
        heap.set_word(DATA + i * 4, 0x7654_3210 + i, 0);
    }
    let (origin, filter, hit) = match alias {
        0 => (DATA, DATA + 4, DATA + 8),
        1 => (DATA, DATA, DATA),
        2 => (0, DATA, 0),
        3 => (DATA, DATA, PROVIDER + 0x1c),
        4 => (DATA, DATA, MESH),
        5 => (DATA, DATA, TABLE + 0x1c),
        6 => (PROVIDER + 0x1c, TABLE, DATA + 12),
        _ => panic!("invalid alias"),
    };
    let seed = 0x7182_a3b4 ^ alias;
    let mut calls = 0;
    let eax = ray_33170(
        &mut heap,
        PROVIDER,
        mode,
        origin,
        filter,
        hit,
        |heap, mesh, slot| {
            assert_eq!((mesh, slot), (MESH, TABLE + 0x1c));
            Ok(heap.word(slot, 0x33185))
        },
        |heap, mesh, method, m, o, f, h| {
            calls += 1;
            assert_eq!(
                (mesh, method, m, o, f, h),
                (MESH, METHOD, mode, origin, filter, hit)
            );
            if h != 0 {
                heap.set_word(h, 0x51a0_0000 ^ m ^ seed, 0);
            }
            Ok::<_, ()>(0xf000_0000 ^ m ^ seed)
        },
    )
    .unwrap();
    let p = heap.word(PROVIDER + 0x1c, 0);
    let m = heap.word(MESH, 0);
    let t = heap.word(TABLE + 0x1c, 0);
    let mut result = [0; 12];
    result[..8].copy_from_slice(&[
        mode,
        alias,
        seed,
        eax,
        calls,
        if p == MESH { 1 } else { p },
        if m == TABLE { 2 } else { m },
        t,
    ]);
    for i in 0..4 {
        result[8 + i] = heap.word(DATA + i as u32 * 4, 0);
    }
    result
}

#[test]
fn forwards_register_mode_and_aliased_stack_pointers() {
    for mode in MODES {
        for alias in 0..7 {
            let row = run(mode, alias);
            assert_eq!(row[3], 0xf000_0000 ^ mode ^ row[2]);
            assert_eq!(row[4], 1);
        }
    }
}

#[test]
fn resolver_failure_does_not_call_the_mesh() {
    let mut heap = Heap::default();
    heap.blocks.insert(PROVIDER, vec![0; 8]);
    heap.blocks.insert(MESH, vec![TABLE]);
    heap.set_word(PROVIDER + 0x1c, MESH, 0);
    let before = heap.clone();
    assert_eq!(
        ray_33170(
            &mut heap,
            PROVIDER,
            u32::MAX,
            0,
            0,
            0,
            |_, mesh, slot| {
                assert_eq!((mesh, slot), (MESH, TABLE + 0x1c));
                Err(42)
            },
            |_, _, _, _, _, _, _| panic!("unresolved method"),
        ),
        Err(42)
    );
    assert_eq!(heap, before);
}

#[test]
#[ignore = "requires the GOG Terrain image and built terrain_building_ray.exe"]
fn matches_native_forwarding() {
    let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/terrain_building_ray.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let output = std::process::Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.status);
    let mut seen = [[false; 7]; 6];
    for line in std::str::from_utf8(&output.stdout).unwrap().lines() {
        let words: Vec<_> = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(words.len(), 12);
        let i = MODES.iter().position(|&mode| mode == words[0]).unwrap();
        let j = words[1] as usize;
        assert!(j < 7 && !seen[i][j]);
        seen[i][j] = true;
        assert_eq!(run(words[0], words[1]).as_slice(), words, "{line}");
    }
    assert!(seen.into_iter().flatten().all(|value| value));
}
