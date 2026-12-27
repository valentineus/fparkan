//! Check the owner constructor and virtual slots against the licensed image.

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn file_offset(bytes: &[u8], rva: u32) -> usize {
    let pe = u32_at(bytes, 0x3c) as usize;
    assert_eq!(&bytes[pe..pe + 4], b"PE\0\0");
    let sections = pe + 24 + usize::from(u16_at(bytes, pe + 20));
    for i in 0..usize::from(u16_at(bytes, pe + 6)) {
        let section = sections + i * 40;
        let start = u32_at(bytes, section + 12);
        let raw_size = u32_at(bytes, section + 16);
        if let Some(offset) = rva.checked_sub(start).filter(|offset| *offset < raw_size) {
            return (u32_at(bytes, section + 20) + offset) as usize;
        }
    }
    panic!("Control.dll RVA {rva:#x} has no file backing");
}

#[test]
#[ignore = "requires the licensed GOG Control.dll"]
fn owner_constructor_selects_the_physical_virtual_slot() {
    use fparkan_binary::{sha256, sha256_hex};

    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("licensed GOG root");
    let image = std::fs::read(std::path::Path::new(&root).join("Control.dll")).unwrap();
    assert_eq!(
        sha256_hex(&sha256(&image)),
        "bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e"
    );
    let byte = |rva| image[file_offset(&image, rva)];
    let word = |rva| u32_at(&image, file_offset(&image, rva));
    let call_target = |rva| {
        assert_eq!(byte(rva), 0xe8);
        rva.wrapping_add(5).wrapping_add(word(rva + 1))
    };

    // The class comparison chooses the two constructors, which install the
    // corresponding primary vtable after the common constructor returns.
    let cmp = file_offset(&image, 0x32290);
    assert_eq!(&image[cmp..cmp + 3], &[0x83, 0xfe, 0x09]);
    assert_eq!(call_target(0x322b4), 0x7330);
    assert_eq!(call_target(0x322e0), 0x31490);
    assert_eq!(word(0x734d), 0x1003_b8cc);
    assert_eq!(word(0x314ba), 0x1003_d298);
    assert_eq!(word(0x3b8cc + 0x58), 0x1000_cbb0);
    assert_eq!(word(0x3d298 + 0x58), 0x1000_bcf0);
    assert_eq!(word(0x3b8cc + 0x64), 0x1000_bcd0);
    assert_eq!(word(0x3d298 + 0x64), 0x1001_02a0);

    // The class-9 tick calls +0x12ce0 on the same owner. Its virtual call
    // dispatches through that primary vtable; +0xbcd0 is RET 8.
    assert_eq!(call_target(0xcf70), 0x12ce0);
    let call = file_offset(&image, 0x12fe2);
    assert_eq!(&image[call..call + 3], &[0xff, 0x52, 0x64]);
    let ret = file_offset(&image, 0xbcd0);
    assert_eq!(&image[ret..ret + 3], &[0xc2, 0x08, 0x00]);
}
