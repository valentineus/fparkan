use super::*;
use crate::X87Stack;
use std::sync::Arc;

const LIB: u32 = 0x20000;
const VIEW: u32 = 0x100000;

fn check(resource: &[u8], mode: u32) {
    let row = resource.len() - 64;
    let size = u32::from_le_bytes(resource[row + 12..row + 16].try_into().unwrap());
    let offset = u32::from_le_bytes(resource[row + 56..row + 60].try_into().unwrap());
    assert!(size >= 8 && offset as usize + size as usize <= row);
    let mut heap = Heap::default();
    heap.map_view(VIEW, Arc::from(resource));
    let lib = vec![LIBRARY_VTABLE, 1, VIEW, VIEW + row as u32];
    heap.blocks.insert(LIB, lib.clone());
    let mut data = CtorData::default();
    data.dispatch[(0x3a1b8 - 0x3a058) / 4] = if mode & 1 == 0 {
        0x1002_6070
    } else {
        0x1001_e5d0
    };
    data.dispatch[super::super::texture_object::FINISH_ROWS] = if mode & 2 == 0 {
        super::super::texture_object::NO_EMMS
    } else {
        super::super::texture_object::EMMS_HELPER
    };
    let mut stack = X87Stack::EMPTY;
    let before = stack;
    let fault = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        copy_entry_12010(&mut heap, &data, &mut stack, LIB, 0, 0)
    }))
    .expect_err("a null destination must fault before returning");
    let message = fault
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| fault.downcast_ref::<&str>().copied())
        .unwrap();
    let copy_rva = if mode & 1 == 0 { 0x26070 } else { 0x1e5d0 };
    assert_eq!(
        message,
        format!("Ngi32.dll RVA {copy_rva:#x}: access to unmapped address 0x0")
    );
    let mut expected = before;
    if mode & 1 != 0 {
        let first = u64::from_le_bytes(
            resource[offset as usize..offset as usize + 8]
                .try_into()
                .unwrap(),
        );
        expected.movq_to(0, first);
    }
    assert_eq!(stack, expected);
    assert_eq!(heap.blocks[&LIB], lib);
    assert_eq!(&heap.views[&VIEW][..], resource);
}

#[test]
fn null_destination_faults_before_finish() {
    let mut resource = vec![0; 96];
    resource[..4].copy_from_slice(b"NRes");
    resource[8..12].copy_from_slice(&1_u32.to_le_bytes());
    resource[12..16].copy_from_slice(&96_u32.to_le_bytes());
    resource[32 + 12..32 + 16].copy_from_slice(&16_u32.to_le_bytes());
    resource[32 + 56..32 + 60].copy_from_slice(&16_u32.to_le_bytes());
    for mode in 0..4 {
        check(&resource, mode);
    }
}

#[test]
#[ignore = "requires GOG AutoMAP and the standalone x86 copy_fault11 fixture"]
fn automap_null_matches_native_fault() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let resource = std::path::Path::new(&root).join("DATA/MAPS/AutoMAP/land.map");
    let bytes = std::fs::read(&resource).unwrap();
    let exe = std::env::var_os("FPARKAN_COPY_FAULT11_ORACLE").expect("set oracle executable");
    let result = std::process::Command::new(exe)
        .arg(std::path::Path::new(&root).join("Ngi32.dll"))
        .arg(resource)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{:?}: {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8(result.stdout).unwrap();
    let expected: String = (0..4)
        .map(|mode| {
            let rva = if mode & 1 == 0 { 0x260a4 } else { 0x1e60f };
            format!(
                "mode={mode} returned=0 code=c0000005 rva={rva:08x} access=1 address=00000000\n"
            )
        })
        .collect();
    assert_eq!(output.replace("\r\n", "\n"), expected);
    for mode in 0..4 {
        check(&bytes, mode);
    }
}
