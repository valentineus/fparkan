use super::*;
use crate::ffi::dx7_tests::started_textures;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn live_delete_returns_heap_free_result_once() {
    let (mut dx7, mut ngi) = started_textures();
    let start = dx7.release_log.len();
    let (address, eax) = ngi.with_system_host(&mut dx7, |heap, _, host| {
        let address = PlayerRowMemory::allocate(host, heap, 0x80, 0x1dff1);
        assert_ne!(address, 0);
        assert!(heap.blocks.contains_key(&address));
        let eax = PlayerRowMemory::delete(host, heap, address, 0x1dff1);
        assert!(!heap.blocks.contains_key(&address));
        (address, eax)
    });
    assert_eq!(eax, 1, "ArealMap.dll +0x1dff1: mode 1 HeapFree result");
    assert_eq!(&dx7.release_log[start..], &[[2, address, 0, 0]]);
}

#[test]
fn removed_block_reports_failed_delete_without_affecting_other_blocks() {
    let (mut dx7, mut ngi) = started_textures();
    let start = dx7.release_log.len();
    let (address, other) = ngi.with_system_host(&mut dx7, |heap, _, host| {
        let address = PlayerRowMemory::allocate(host, heap, 0x80, 0x1dff1);
        let other = PlayerRowMemory::allocate(host, heap, 0x80, 0x1dff1);
        assert_ne!(address, 0);
        assert_ne!(other, 0);
        assert_ne!(address, other);
        heap.set_word(other, 0x1234_5678, 0);
        assert_eq!(PlayerRowMemory::delete(host, heap, address, 0x1dff1), 1);
        assert_eq!(PlayerRowMemory::delete(host, heap, address, 0x1dff1), 0);
        assert_eq!(heap.word(other, 0), 0x1234_5678);
        assert_eq!(PlayerRowMemory::delete(host, heap, other, 0x1dff1), 1);
        (address, other)
    });
    assert_eq!(
        &dx7.release_log[start..],
        &[[2, address, 0, 0], [2, address, 0, 0], [2, other, 0, 0]]
    );
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 CRT delete oracle"]
fn native_delete_forwards_heap_free_result() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_CRT_DELETE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-crt-delete.exe")
        });
    let output = Command::new(oracle)
        .arg(root.join("ArealMap.dll"))
        .current_dir(&root)
        .output()
        .expect("launch native CRT delete oracle");
    assert!(
        output.status.success(),
        "native CRT delete oracle: {} {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        [
            "mode=1 entry=2e7ef case=0 eax=00000001 calls=1",
            "mode=1 entry=2e7ef case=1 eax=00000000 calls=1",
            "mode=1 entry=2e7ef case=2 eax=12345678 calls=1",
            "mode=1 entry=2e1ce case=0 eax=00000001 calls=1",
            "mode=1 entry=2e1ce case=1 eax=00000000 calls=1",
            "mode=1 entry=2e1ce case=2 eax=12345678 calls=1",
        ]
    );
}
