use super::*;

#[test]
fn identity_preserves_all_bits_without_reading_vtable() {
    let mut heap = Heap::default();
    let owner = 0x1000;
    heap.blocks.insert(owner, vec![0; 0xb00 / 4]);
    heap.set_word(owner, 0xdeadbeef, 0);
    for value in [0, 0x12345678, u32::MAX, 0x80000000] {
        heap.set_word(owner + 0xaf8, value, 0);
        assert_eq!(identity_8720(&heap, owner), value);
    }
}

#[test]
#[ignore = "requires x86 oracle and GOG DLLs"]
fn native_identity() {
    let oracle = std::env::var_os("FPARKAN_AREALMAP_LINK_OBJECTS_ORACLE").unwrap();
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let result = std::process::Command::new(oracle)
        .arg(root)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let output = String::from_utf8(result.stdout).unwrap();
    let native: Vec<_> = output
        .lines()
        .filter(|line| line.starts_with("S "))
        .map(|line| u32::from_str_radix(line.split_whitespace().nth(2).unwrap(), 16).unwrap())
        .collect();
    let mut heap = Heap::default();
    let owner = 0x1000;
    heap.blocks.insert(owner, vec![0; 0xb00 / 4]);
    heap.set_word(owner, 0xdeadbeef, 0);
    let actual: Vec<_> = [0, 0x12345678, u32::MAX, 0x80000000]
        .into_iter()
        .map(|value| {
            heap.set_word(owner + 0xaf8, value, 0);
            identity_8720(&heap, owner)
        })
        .collect();
    assert_eq!(actual, native);
}
