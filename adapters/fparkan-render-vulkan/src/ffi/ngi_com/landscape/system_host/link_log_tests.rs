use super::*;
use crate::ffi::dx7_tests::started_textures;
use fparkan_x87::arealmap::area_record::links::link_system_area_23240;

#[test]
fn nested_inactive_area_logs_through_the_system_host() {
    const SYSTEM: u32 = 0x5e00_0000;
    const ROW: u32 = 0x5e00_1000;
    const RAW: u32 = 0x5e00_2000;
    const OWNER: u32 = 0x5e00_3000;
    const LOGGER: u32 = IMAGE + 0x43420;
    let (mut dx7, mut ngi) = started_textures();
    system_globals::initialize(&mut ngi.heap);
    for (address, words) in [
        (SYSTEM, 0x40 / 4),
        (ROW, 0x78 / 4),
        (RAW, 9),
        (OWNER, 0x80 / 4),
    ] {
        assert!(!ngi.heap.mapped(address));
        ngi.heap.blocks.insert(address, vec![0; words]);
    }
    ngi.heap.set_word(SYSTEM + 0x30, ROW, 0);
    ngi.heap.set_word(ROW + 4, RAW, 0);
    ngi.heap.set_word(ROW + 0x4c, OWNER, 0);
    ngi.heap.set_word(ROW + 0x50, IMAGE + 0x392a8, 0);
    let stream = ngi.heap.word(LOGGER + 4, 0);
    assert_ne!(stream, 0);
    ngi.heap.set_word(LOGGER + 0x1c, 0x0062_6163, 0);
    ngi.heap.set_word(LOGGER + 0x124, 17, 0);
    ngi.heap.set_word(LOGGER + 0x12c, 3, 0);
    ngi.heap.set_word(LOGGER + 8, 9, 0);
    let result = ngi.with_system_host(&mut dx7, |heap, stack, host| {
        link_system_area_23240(heap, stack, SYSTEM, 0, 0, ROW_CALL, host)
    });
    assert_eq!(result, Ok(stream));
    for address in [LOGGER, stream] {
        assert_eq!(ngi.heap.word(address + 0x1c, 0), 0x0062_6163);
        assert_eq!(ngi.heap.word(address + 0x124, 0), 17);
        assert_eq!(ngi.heap.word(address + 0x128, 0), 0);
        assert_eq!(ngi.heap.word(address + 0x12c, 0), 3);
        assert_eq!(ngi.heap.word(address + 8, 0), 9);
    }
    ngi.with_system_host(&mut dx7, |heap, stack, host| {
        let before_stack = *stack;
        assert_eq!(host.link_log(heap, 0x2d360, LOGGER, 7, 0x2376a), stream);
        assert_eq!(heap.word(LOGGER + 0x128, 0), 7);
        assert_eq!(heap.word(stream + 0x128, 0), 7);
        let before = heap.clone();
        for rva in [0x2ced0, 0x2cfe0, 0x2d0f0, 0x2d250] {
            assert_eq!(
                host.link_log(heap, rva, stream, 0x3f80_0000, 0x23771),
                stream
            );
            assert_eq!(*heap, before);
            assert_eq!(*stack, before_stack);
        }
    });
}
