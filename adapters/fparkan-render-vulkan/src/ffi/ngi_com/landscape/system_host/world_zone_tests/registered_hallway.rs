//! Resolve a materialized HallWay row through the registered Building's Agent.

use super::*;
use fparkan_x87::arealmap::hallway::{PRIMARY_TABLE, SECONDARY_TABLE};
use fparkan_x87::arealmap::system_labels::SystemLabelHost;
use fparkan_x87::arealmap::system_objects::object_entry_2b250;

#[test]
fn registered_building_resolves_its_materialized_hallway_row() {
    const KEY: u32 = 0x1234;
    const BEHAVIOR: u32 = 0x5b00_a000;
    const HALL: u32 = 0x5b00_b000;
    const ROWS: u32 = 0x5b00_c000;
    const ITEMS: u32 = 0x5b00_d000;

    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let (building, agent, id, queue) = ngi.register_test_building();
    assert_eq!(queue, ngi.world_queue_79516c);
    assert_eq!(ngi.groups_1554a8[(id & 0xffff) as usize], building);

    system_globals::initialize(&mut ngi.heap);
    // These are materialized test records. The +96a0 factory and +a400
    // resource loader are outside this test's boundary.
    for (address, words) in [
        (SYSTEM, 0x210 / 4),
        (BUCKET, 5),
        (ENTRY, 4),
        (BEHAVIOR, 0x5c / 4),
        (HALL, 0x58 / 4),
        (ROWS, 0x38 / 4),
        (ITEMS, 0x5c / 4),
    ] {
        assert!(ngi.heap.blocks.insert(address, vec![0; words]).is_none());
    }
    for (address, value) in [
        (SYSTEM, IMAGE + 0x39810),
        (SYSTEM + 0x14, queue),
        (SYSTEM + 0x1cc + 0x24, BUCKET),
        (BUCKET + 4, 1),
        (BUCKET + 0xc, ENTRY),
        (ENTRY, KEY),
        (ENTRY + 4, id),
        (agent + 0x130, 0x1002_01cc),
        (agent + 0x1d8, BEHAVIOR),
        (agent + 0x3e4, HALL),
        (BEHAVIOR, 0x1005_9250),
        (BEHAVIOR + 0xc, 0x1005_9204),
        (BEHAVIOR + 0x58, building),
        (HALL, SECONDARY_TABLE),
        (HALL + 4, PRIMARY_TABLE),
        (HALL + 8, building),
        (HALL + 0x1c, IMAGE + 0x394d0),
        (HALL + 0x20, 1),
        (HALL + 0x24, 1),
        (HALL + 0x28, ITEMS),
        (HALL + 0x2c, 0x10),
        (HALL + 0x44, IMAGE + 0x3949c),
        (HALL + 0x48, 1),
        (HALL + 0x4c, 1),
        (HALL + 0x50, ROWS),
        (HALL + 0x54, 0x10),
        (ROWS, 0),
        (ROWS + 0x14, 3),
        (ROWS + 0x18, KEY),
        (ITEMS + 0x3c, 3),
        (ITEMS + 0x40, KEY),
        (ITEMS + 0x50, u32::MAX),
    ] {
        ngi.heap.set_word(address, value, 0);
    }
    assert_eq!(object_entry_2b250(&ngi.heap, SYSTEM + 0x1cc, KEY), ENTRY);
    assert_eq!(ngi.heap.word(building + 0x34, 0), agent + 0x130);
    assert_eq!(ngi.heap.word(BEHAVIOR + 0x58, 0), building);
    assert_eq!(ngi.heap.word(agent + 0x3e4, 0), HALL);
    assert_eq!(ngi.heap.word(HALL + 8, 0), building);

    ngi.with_system_host(&mut dx7, |heap, _, host| {
        assert_eq!(host.zone_owner_21020(heap, SYSTEM, KEY, 0), Ok(BEHAVIOR));
        let mut zone = SYSTEM;
        let table = heap.word(BEHAVIOR, 0);
        assert_eq!(
            host.query_zone_303(heap, BEHAVIOR, table, &mut zone, 0),
            Ok(1)
        );
        assert_eq!(zone, HALL);

        let before = heap.clone();
        let reference = [3, KEY];
        assert_eq!(
            system_area_label_1ebe0(heap, SYSTEM, reference, IMAGE, host),
            Ok(ITEMS + 0x50)
        );
        assert_eq!(
            system_area_provider_1e8c0(heap, SYSTEM, reference, IMAGE, host),
            Ok(ROWS + 4)
        );
        assert_eq!(*heap, before);

        // Removing the same Agent's HallWay slot leaves the World hit intact.
        heap.set_word(agent + 0x3e4, 0, 0);
        let before = heap.clone();
        assert_eq!(host.zone_owner_21020(heap, SYSTEM, KEY, 0), Ok(BEHAVIOR));
        let mut zone = SYSTEM;
        let table = heap.word(BEHAVIOR, 0);
        assert_eq!(
            host.query_zone_303(heap, BEHAVIOR, table, &mut zone, 0),
            Ok(0)
        );
        assert_eq!(zone, 0);
        assert_eq!(
            system_area_label_1ebe0(heap, SYSTEM, reference, IMAGE, host),
            Ok(0)
        );
        assert_eq!(
            system_area_provider_1e8c0(heap, SYSTEM, reference, IMAGE, host),
            Ok(0)
        );
        assert_eq!(*heap, before);
        heap.set_word(agent + 0x3e4, HALL, 0);
    });
}
