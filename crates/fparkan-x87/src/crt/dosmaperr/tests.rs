use super::dosmaperr;

#[test]
fn mapped_and_range_returns_preserve_the_original_eax() {
    // The duplicate Win32 error 6 uses the first table entry.
    for (error, eax, errno) in [
        (0, 0x100713a8, 22),
        (1, 22, 22),
        (2, 2, 2),
        (4, 24, 24),
        (6, 9, 9),
        (0x12, 2, 2),
        (0x13, 0x100713a8, 13),
        (0x20, 0x100713a8, 13),
        (0x21, 13, 13),
        (0x24, 0x100713a8, 13),
        (0x25, 0x100713a8, 22),
        (0xbb, 0x100713a8, 22),
        (0xbc, 0x100713a8, 8),
        (0xca, 0x100713a8, 8),
        (0xcb, 0x100713a8, 22),
        (0xce, 2, 2),
        (0x718, 12, 12),
        (0x80000000, 0x100713a8, 22),
        (u32::MAX, 0x100713a8, 22),
    ] {
        let (mut actual_errno, mut actual_doserrno) = (0x12345678, 0x87654321);
        let actual_eax = dosmaperr(error, 0x100713a8, &mut actual_errno, &mut actual_doserrno);
        assert_eq!(
            (actual_eax, actual_errno, actual_doserrno),
            (eax, errno, error),
            "{error:#x}"
        );
    }
}

// Every table key and both fallback ranges lie in 0..=0x800.
// The remaining samples exercise unsigned comparison and high bits.
#[test]
#[ignore = "requires the GOG DLLs and tools/oracle/build-dosmaperr.ps1"]
fn both_dlls_match_all_keys_and_fallback_boundaries() {
    use std::path::PathBuf;
    use std::process::Command;

    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let exe = std::env::var_os("FPARKAN_DOSMAPERR_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/dosmaperr.exe")
        });
    let errors: Vec<_> = (0..=0x800)
        .chain([0x801, 0x10000, 0x7fffffff, 0x80000000, u32::MAX])
        .collect();
    let inputs: Vec<Vec<u8>> = errors
        .iter()
        .map(|&error| {
            [error, 0xaabbccdd ^ error, 0x11223344 ^ error]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect()
        })
        .collect();
    for (module, mode, table_end) in [
        ("Terrain.dll", "terrain", 0x100713a8),
        ("Ngi32.dll", "ngi32", 0x10039428),
    ] {
        let mut command = Command::new(&exe);
        command.arg(root.join(module)).arg(mode);
        let results = crate::oracle::standalone_results(command, 12, 12, &inputs);
        for ((_, packet), &error) in results.into_iter().zip(&errors) {
            let output: Vec<_> = packet
                .chunks_exact(4)
                .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()))
                .collect();
            let (mut errno, mut doserrno) = (0xaabbccdd ^ error, 0x11223344 ^ error);
            let eax = dosmaperr(error, table_end, &mut errno, &mut doserrno);
            assert_eq!(
                [eax, errno, doserrno],
                output.as_slice(),
                "{module}, error {error:#x}"
            );
        }
    }
}
