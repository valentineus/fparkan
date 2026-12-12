use fparkan_assets::research_kind;
use fparkan_msh::agent_kind;
use fparkan_terrain::{atmosphere_kind, building_kind, camera_kind, landscape_kind};

#[path = "../../../../tools/oracle/compare.rs"]
mod oracle;

// All six GOG implementations were called with these DWORDs at self + 0x6d8.
const KIND_FIELDS: [u32; 10] = [0, 1, 2, 3, 4, 9, 10, 0x8000_0004, 0xabcd_efa9, 0xffff_ffff];
const KIND_OFFSET: usize = 0x6d8;

fn inputs(vtable_rva: u32) -> [Vec<u8>; KIND_FIELDS.len()] {
    KIND_FIELDS.map(|kind| {
        let mut bytes = vec![0xa5; 0x7bc];
        bytes[..4].copy_from_slice(&vtable_rva.to_le_bytes());
        bytes[KIND_OFFSET..KIND_OFFSET + 4].copy_from_slice(&kind.to_le_bytes());
        bytes
    })
}

fn check_recorded(
    vtable_rva: u32,
    expected: [u32; KIND_FIELDS.len()],
    rust: impl Fn(&mut [u8]) -> u32,
) {
    for ((input, field), expected) in inputs(vtable_rva)
        .into_iter()
        .zip(KIND_FIELDS)
        .zip(expected)
    {
        let mut bytes = input.clone();
        let actual = rust(&mut bytes);
        assert_eq!(
            actual, expected,
            "vtable {vtable_rva:#x}, kind {field:#010x}"
        );
        assert_eq!(
            bytes, input,
            "vtable {vtable_rva:#x}, kind {field:#010x}: memory changed"
        );
    }
}

#[test]
fn object_kinds_match_recorded_gog_vectors() {
    check_recorded(0x64474, [1; KIND_FIELDS.len()], |_| landscape_kind());
    check_recorded(0x65a08, [7; KIND_FIELDS.len()], |_| atmosphere_kind());
    check_recorded(0x6551c, [3; KIND_FIELDS.len()], |_| building_kind());
    check_recorded(0x66558, [5; KIND_FIELDS.len()], |_| camera_kind());
    check_recorded(0xe130, [11; KIND_FIELDS.len()], |_| research_kind());
    check_recorded(0x201d4, KIND_FIELDS, |bytes| {
        agent_kind(bytes).expect("agent kind")
    });
}

#[test]
#[ignore = "requires the original 32-bit GOG DLLs"]
fn object_kinds_match_gog_dlls() {
    // Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
    oracle::compare_abi(
        "Terrain.dll",
        0x13520,
        0x64474,
        "objectkind",
        &inputs(0x64474),
        |_| landscape_kind(),
    );
    oracle::compare_abi(
        "Terrain.dll",
        0x41e00,
        0x65a08,
        "objectkind",
        &inputs(0x65a08),
        |_| atmosphere_kind(),
    );
    oracle::compare_abi(
        "Terrain.dll",
        0x33ae0,
        0x6551c,
        "objectkind",
        &inputs(0x6551c),
        |_| building_kind(),
    );
    oracle::compare_abi(
        "Terrain.dll",
        0x4fb10,
        0x66558,
        "objectkind",
        &inputs(0x66558),
        |_| camera_kind(),
    );

    // MisLoad.dll SHA-256 c607762bb67db14ca530927c8e1347339b62b0a163ac90c708ee83142292e2bf.
    oracle::compare_abi(
        "MisLoad.dll",
        0x2810,
        0xe130,
        "objectkind",
        &inputs(0xe130),
        |_| research_kind(),
    );

    // AniMesh.dll SHA-256 65659bf67f20e5be77d67a5b2f59968f61b94293143807fa59ca451c560c4f7e.
    oracle::compare_abi(
        "AniMesh.dll",
        0x2fd0,
        0x201d4,
        "objectkind",
        &inputs(0x201d4),
        |bytes| agent_kind(bytes).expect("agent kind"),
    );
}
