//! The camera and ArealMap paths share World3D's GetIGObject diagnostic.
use super::*;
use crate::ffi::dx7_tests::started_textures;
use fparkan_world::registry::LIMIT_WORD;
use fparkan_x87::arealmap::system_objects::system_zone_21020;

const SYSTEM: u32 = 0x5a00_0000;
const SYSTEM_TABLE: u32 = 0x5a00_1000;
const BUCKET: u32 = 0x5a00_2000;
const ENTRY: u32 = 0x5a00_3000;
const QUEUE: u32 = 0x5a00_4000;
const QUEUE_TABLE: u32 = 0x5a00_5000;
const OBJECT: u32 = 0x5a00_6000;
const OBJECT_TABLE: u32 = 0x5a00_7000;
const ZONE: u32 = 0x1234;

fn diagnostic_bytes(buffer: &[u8; 128], message: &[u8]) {
    assert_eq!(&buffer[..message.len()], message);
    assert!(buffer[message.len()..].iter().all(|&byte| byte == 0xa5));
}

#[test]
fn camera_and_system_share_the_live_world_diagnostic() {
    let (mut dx7, mut ngi) = started_textures();
    assert_eq!(ngi.world_diagnostic_13d520, [0; 128]);
    ngi.groups_1554a8.resize(LIMIT_WORD + 1, 0);
    ngi.groups_1554a8[3] = OBJECT;
    ngi.groups_1554a8[LIMIT_WORD] = 4;
    ngi.world_diagnostic_13d520.fill(0xa5);

    assert_eq!(ngi.world_object_7860(0x80ff_0003), 0);
    diagnostic_bytes(&ngi.world_diagnostic_13d520,
        b"GetIGObject: Illegal player number : ObjID = 0x80ff0003, PlayerN = 0x000000ff, Index = 0x00000003\n\0");
    let first = ngi.world_diagnostic_13d520;

    for (address, words) in [
        (SYSTEM, 0x210 / 4),
        (SYSTEM_TABLE, 0x5c / 4),
        (BUCKET, 5),
        (ENTRY, 4),
        (QUEUE, 1),
        (QUEUE_TABLE, 12),
        (OBJECT, 1),
        (OBJECT_TABLE, 1),
    ] {
        assert!(ngi.heap.blocks.insert(address, vec![0; words]).is_none());
    }
    for (address, value) in [
        (SYSTEM, SYSTEM_TABLE),
        (SYSTEM_TABLE + 0x58, IMAGE + 0x21070),
        (SYSTEM + 0x14, QUEUE),
        (SYSTEM + 0x1cc + 0x24, BUCKET),
        (BUCKET + 4, 1),
        (BUCKET + 0xc, ENTRY),
        (ENTRY, ZONE),
        (ENTRY + 4, 0x1300_0003),
        (QUEUE, QUEUE_TABLE),
        (QUEUE_TABLE + 0x2c, 0x1000_7860),
        (OBJECT, OBJECT_TABLE),
        (OBJECT_TABLE, 0x1003_3ab0),
    ] {
        ngi.heap.set_word(address, value, 0);
    }
    ngi.with_system_host(&mut dx7, |heap, _, host| {
        // The live object is found, and the unresolved QI ends at its callsite.
        assert_eq!(system_zone_21020(heap, SYSTEM, ZONE, IMAGE, host), Err(LabelError::Unported(0x21055)));
        assert_eq!(*host.world_diagnostic, first);
        heap.set_word(ENTRY + 4, 0x80fe_0009, 0);
        assert_eq!(system_zone_21020(heap, SYSTEM, ZONE, IMAGE, host), Ok(0));
        diagnostic_bytes(host.world_diagnostic,
            b"GetIGObject: Illegal player number : ObjID = 0x80fe0009, PlayerN = 0x000000fe, Index = 0x00000009\n\0");
        heap.set_word(ENTRY + 4, 0x1300_0004, 0);
        assert_eq!(system_zone_21020(heap, SYSTEM, ZONE, IMAGE, host), Ok(0));
    });
    let second = ngi.world_diagnostic_13d520;
    assert_eq!(ngi.world_object_7860(0x1300_0003), OBJECT);
    assert_eq!(ngi.world_object_7860(0x1300_0004), 0);
    assert_eq!(ngi.world_object_7860(0), 0);
    assert_eq!(ngi.world_diagnostic_13d520, second);
}
