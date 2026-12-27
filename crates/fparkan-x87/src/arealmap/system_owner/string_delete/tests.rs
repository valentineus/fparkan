use super::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const BASE: u32 = 0x4000;
const FLAGS: [u32; 12] = [
    0,
    1,
    2,
    3,
    0x100,
    0x101,
    0x102,
    0x103,
    0xffff_fffc,
    0xffff_fffd,
    0xffff_fffe,
    0xffff_ffff,
];
const SHAPES: [u32; 6] = [0, 1, 2, 3, 0x8000_0001, 0xffff_ffff];

#[derive(Default)]
struct Host {
    events: Vec<(u32, u32, Vec<u32>)>,
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, _: &mut Heap, _: u32, _: u32) -> u32 {
        unreachable!()
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        // Keep the allocation available so the oracle can observe the state at each call.
        self.events.push((site, address, snapshot(heap)));
        0
    }
}

fn snapshot(heap: &Heap) -> Vec<u32> {
    (0..10)
        .map(|index| heap.word(BASE + index * 4, 0))
        .collect()
}

fn run(flags: u32, shape: u32) -> (u32, Vec<u32>, Host) {
    let mut heap = Heap::default();
    let mut words = vec![shape];
    for index in 0..3 {
        words.extend([
            0x1234_5678,
            10 + index,
            if index == 0 { 0 } else { 0x8000 + index * 16 },
        ]);
    }
    heap.blocks.insert(BASE, words);
    let this = if flags & 2 != 0 {
        BASE + 4
    } else {
        BASE + 4 + (shape % 3) * 12
    };
    let mut host = Host::default();
    let result = delete_strings_03510(&mut heap, this, flags, IMAGE, &mut host);
    (result, snapshot(&heap), host)
}

fn append_word(output: &mut Vec<u8>, word: u32) {
    output.extend_from_slice(&word.to_le_bytes());
}

fn result_bytes() -> Vec<u8> {
    let mut output = Vec::new();
    for flags in FLAGS {
        for shape in SHAPES {
            let (result, words, host) = run(flags, shape);
            for word in [flags, shape, result].into_iter().chain(words) {
                append_word(&mut output, word);
            }
            append_word(&mut output, host.events.len() as u32);
            for (site, address, words) in host.events {
                append_word(&mut output, site);
                append_word(&mut output, address);
                for word in words {
                    append_word(&mut output, word);
                }
            }
        }
    }
    output
}

#[test]
fn scalar_and_array_flags_preserve_return_and_delete_order() {
    let (result, words, host) = run(0, 1);
    assert_eq!(result, BASE + 16);
    assert_eq!(&words[4..7], &[IMAGE + 0x39be8, 0, 0]);
    assert_eq!(
        host.events.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
        [(0x3558, 0x8010)]
    );
    let (result, _, host) = run(3, 3);
    assert_eq!(result, BASE);
    assert_eq!(
        host.events.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
        [(0x61e4, 0x8020), (0x61e4, 0x8010), (0x3538, BASE)]
    );
    let (result, _, host) = run(2, 0);
    assert_eq!(result, BASE);
    assert!(host.events.is_empty());
    let (result, _, host) = run(3, 0x8000_0001);
    assert_eq!(result, BASE);
    assert_eq!(
        host.events.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
        [(0x3538, BASE)]
    );
    let (result, _, host) = run(1, 0);
    assert_eq!(result, BASE + 4);
    assert_eq!(
        host.events.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
        [(0x356c, BASE + 4)]
    );
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 string-delete oracle"]
fn all_flags_and_shapes_match_native() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_STRING_DELETE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-string-delete.exe")
        });
    let native = Command::new(oracle)
        .arg(root.join("ArealMap.dll"))
        .current_dir(&root)
        .output()
        .expect("launch native string-delete oracle");
    assert!(
        native.status.success(),
        "native oracle: {} {}",
        native.status,
        String::from_utf8_lossy(&native.stderr)
    );
    let actual = result_bytes();
    assert_eq!(actual.len(), native.stdout.len());
    if let Some(offset) = actual.iter().zip(&native.stdout).position(|(a, b)| a != b) {
        panic!(
            "native string-delete byte {offset:#x}: expected {:02x}, got {:02x}",
            native.stdout[offset], actual[offset]
        );
    }
}
