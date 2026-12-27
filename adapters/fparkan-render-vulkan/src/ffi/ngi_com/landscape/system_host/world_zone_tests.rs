//! The System lookup uses the live World queue and the System's own vtable.

use super::*;
use crate::ffi::dx7_tests::started_textures;
use fparkan_world::registry::LIMIT_WORD;
use fparkan_x87::arealmap::system_labels::{system_area_label_1ebe0, system_area_provider_1e8c0};

mod registered_hallway;

const SYSTEM: u32 = 0x5b00_0000;
const BUCKET: u32 = 0x5b00_1000;
const ENTRY: u32 = 0x5b00_2000;
const OBJECT: u32 = 0x5b00_3000;
const OBJECT_TABLE: u32 = 0x5b00_4000;
const ID: u32 = 0x1300_0003;

#[test]
fn system_lookup_uses_the_published_system_and_world_slots() {
    let (mut dx7, mut ngi) = started_textures();
    assert_eq!(ngi.heap.word(0x1002_0a44, 0), 0x1000_7860);
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    assert_eq!(ngi.heap.word(queue, 0), 0x1002_0a18);
    assert_eq!(ngi.heap.word(0x1002_0a44, 0), 0x1000_7860);
    ngi.groups_1554a8[3] = OBJECT;
    ngi.groups_1554a8[LIMIT_WORD] = 4;

    system_globals::initialize(&mut ngi.heap);
    for (address, words) in [
        (SYSTEM, 0x210 / 4),
        (BUCKET, 5),
        (ENTRY, 4),
        (OBJECT, 1),
        (OBJECT_TABLE, 1),
    ] {
        ngi.heap.blocks.insert(address, vec![0; words]);
    }
    for (address, value) in [
        (SYSTEM, IMAGE + 0x39810),
        (SYSTEM + 0x14, queue),
        (SYSTEM + 0x1cc + 0x24, BUCKET),
        (BUCKET + 4, 1),
        (BUCKET + 0xc, ENTRY),
        (ENTRY, 0x1234),
        (ENTRY + 4, ID),
        (OBJECT, OBJECT_TABLE),
        (OBJECT_TABLE, 0xdead_beef),
    ] {
        ngi.heap.set_word(address, value, 0);
    }
    ngi.with_system_host(&mut dx7, |heap, _, host| {
        assert_eq!(
            host.zone_owner_21020(heap, SYSTEM, 0x1234, 0),
            Err(LabelError::Unported(0x21055))
        );
        heap.set_word(ENTRY + 4, u32::MAX, 0);
        assert_eq!(host.zone_owner_21020(heap, SYSTEM, 0x1234, 0), Ok(0));
        heap.set_word(ENTRY + 4, 0x1300_0004, 0);
        assert_eq!(host.zone_owner_21020(heap, SYSTEM, 0x1234, 0), Ok(0));
    });
}

#[test]
fn registered_building_resolves_its_own_agent_behavior() {
    use fparkan_terrain::building_query::BUILDING_TABLE;
    use fparkan_x87::arealmap::system_objects::object_entry_2b250;

    const KEY: u32 = 0x1234;
    const BEHAVIOR: u32 = 0x5b00_a000;
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let (building, agent, id, queue) = ngi.register_test_building();
    assert_eq!(queue, ngi.world_queue_79516c);
    assert_eq!(ngi.groups_1554a8[(id & 0xffff) as usize], building);

    system_globals::initialize(&mut ngi.heap);
    for (address, words) in [
        (SYSTEM, 0x210 / 4),
        (BUCKET, 5),
        (ENTRY, 4),
        (BEHAVIOR, 0x5c / 4),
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
        (BEHAVIOR, 0x1005_9250),
        (BEHAVIOR + 0xc, 0x1005_9204),
        (BEHAVIOR + 0x58, building),
    ] {
        ngi.heap.set_word(address, value, 0);
    }
    assert_eq!(object_entry_2b250(&ngi.heap, SYSTEM + 0x1cc, KEY), ENTRY);
    ngi.with_system_host(&mut dx7, |heap, _, host| {
        assert_eq!(host.zone_owner_21020(heap, SYSTEM, KEY, 0), Ok(BEHAVIOR));

        // A valid bucket entry can still refer to a missing World slot.
        heap.set_word(ENTRY + 4, id + 1, 0);
        assert_eq!(host.zone_owner_21020(heap, SYSTEM, KEY, 0), Ok(0));
        heap.set_word(ENTRY + 4, 0, 0);
        assert_eq!(host.zone_owner_21020(heap, SYSTEM, KEY, 0), Ok(0));
        heap.set_word(ENTRY + 4, id, 0);

        // The World hit remains live when the Agent's IID 0x10 is null.
        heap.set_word(agent + 0x1d8, 0, 0);
        assert_eq!(host.zone_owner_21020(heap, SYSTEM, KEY, 0), Ok(0));
        heap.set_word(agent + 0x1d8, BEHAVIOR, 0);

        heap.set_word(BUILDING_TABLE, 0xdead_beef, 0);
        assert_eq!(
            host.zone_owner_21020(heap, SYSTEM, KEY, 0),
            Err(LabelError::Unported(0x21055))
        );
        heap.set_word(BUILDING_TABLE, IMAGE + 0x33ab0, 0);
        assert_eq!(host.zone_owner_21020(heap, SYSTEM, KEY, 0), Ok(BEHAVIOR));
    });
}

#[test]
fn class_three_building_queries_reach_the_hallway_fields() {
    const AGENT: u32 = 0x5b00_5000;
    const BEHAVIOR: u32 = 0x5b00_6000;
    const HALL: u32 = 0x5b00_7000;
    const ROWS: u32 = 0x5b00_8000;
    const ITEMS: u32 = 0x5b00_9000;
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    ngi.groups_1554a8[3] = OBJECT;
    ngi.groups_1554a8[LIMIT_WORD] = 4;
    system_globals::initialize(&mut ngi.heap);
    for (address, words) in [
        (SYSTEM, 0x2ac / 4),
        (BUCKET, 5),
        (ENTRY, 4),
        (OBJECT, 0x38 / 4),
        (AGENT, 0x400 / 4),
        (BEHAVIOR, 0x5c / 4),
        (HALL, 0x58 / 4),
        (ROWS, 0x38 / 4),
        (ITEMS, 0x5c * 2 / 4),
    ] {
        assert!(ngi.heap.blocks.insert(address, vec![0; words]).is_none());
    }
    for (address, value) in [
        (SYSTEM, IMAGE + 0x39810),
        (SYSTEM + 0x14, queue),
        (SYSTEM + 0x1cc + 0x24, BUCKET),
        (BUCKET + 4, 1),
        (BUCKET + 0xc, ENTRY),
        (ENTRY, 0x1234),
        (ENTRY + 4, ID),
        (OBJECT, 0x1006_551c),
        (OBJECT + 8, 0x1006_54f4),
        (OBJECT + 0x34, AGENT + 0x130),
        (AGENT + 0x130, 0x1002_01cc),
        (AGENT + 0x1d8, BEHAVIOR),
        (AGENT + 0x3e4, HALL),
        (BEHAVIOR, 0x1005_9250),
        (BEHAVIOR + 0xc, 0x1005_9204),
        (BEHAVIOR + 0x58, OBJECT),
        (HALL, 0x1003_9420),
        (HALL + 4, 0x1003_9418),
        (HALL + 0x28, ITEMS),
        (HALL + 0x50, ROWS),
        (ROWS, 1),
        (ROWS + 0x14, 3),
        (ROWS + 0x18, ID),
        (ITEMS + 0x5c + 0x3c, 0x0001_0006),
        (ITEMS + 0x5c + 0x40, ID),
    ] {
        ngi.heap.set_word(address, value, 0);
    }
    ngi.with_system_host(&mut dx7, |heap, _, host| {
        let reference = [3, 0x1234];
        assert_eq!(
            system_area_label_1ebe0(heap, SYSTEM, reference, IMAGE, host),
            Ok(ITEMS + 0x5c + 0x50)
        );
        assert_eq!(
            system_area_provider_1e8c0(heap, SYSTEM, reference, IMAGE, host),
            Ok(ROWS + 4)
        );
        let reference = [0x0001_0006, 0x1234];
        assert_eq!(
            system_area_label_1ebe0(heap, SYSTEM, reference, IMAGE, host),
            Ok(ITEMS + 0x5c + 0x50)
        );
        assert_eq!(
            system_area_provider_1e8c0(heap, SYSTEM, reference, IMAGE, host),
            Ok(ITEMS + 0x5c + 0x2c)
        );
    });
}

#[test]
fn foreign_embedded_slots_stop_before_reading_the_mesh() {
    let mut heap = Heap::default();
    let table = 0x5c00_0000;
    heap.blocks.insert(OBJECT, vec![0; 0x18 / 4]);
    heap.blocks.insert(table, vec![0xdead_beef]);
    heap.set_word(OBJECT + 8, table, 0);
    let before = heap.clone();
    let mut out = SYSTEM;
    assert_eq!(
        world_zone::query(&mut heap, OBJECT, 0x1003_3ab0, 0x10, &mut out, 0x21055),
        Err(LabelError::Unported(0x33ad2))
    );
    assert_eq!(out, SYSTEM);
    assert_eq!(heap, before);
}

#[test]
fn landscape_query_uses_the_current_primary_slot() {
    let mut heap = Heap::default();
    let base = 0x5c00_1000;
    let table = 0x5c00_2000;
    heap.blocks.insert(base, vec![0; 0x278 / 4]);
    heap.blocks.insert(table, vec![0x1001_06d0]);
    heap.set_word(base, table, 0);
    let mut out = SYSTEM;
    assert_eq!(
        world_zone::query(&mut heap, base + 4, 0x1001_0680, 6, &mut out, 0),
        Ok(1)
    );
    assert_eq!(out, base + 4);
    heap.set_word(table, 0xdead_beef, 0);
    assert_eq!(
        world_zone::query(&mut heap, base + 4, 0x1001_0680, 6, &mut out, 0),
        Err(LabelError::Unported(0x106a5))
    );
    assert_eq!(out, base + 4);
}

#[test]
fn building_outer_and_scene_slots_dispatch_to_their_current_receivers() {
    const BUILDING: u32 = 0x5d00_0000;
    const SCENE: u32 = 0x5d00_1000;
    const LANDSCAPE: u32 = 0x5d01_0000;
    const SCENE_TABLE: u32 = 0x5d02_0000;
    const LANDSCAPE_TABLE: u32 = 0x5d02_1000;
    let mut heap = Heap::default();
    for (address, words) in [
        (BUILDING, 0x38 / 4),
        (SCENE, 0x30 / 4),
        (LANDSCAPE, 0x7bec / 4),
        (SCENE_TABLE, 1),
        (LANDSCAPE_TABLE, 1),
    ] {
        heap.blocks.insert(address, vec![0; words]);
    }
    for (address, value) in [
        (BUILDING + 0x14, SCENE),
        (SCENE, SCENE_TABLE),
        (SCENE_TABLE, 0x1003_39f0),
        (SCENE + 0x2c, LANDSCAPE),
        (LANDSCAPE, LANDSCAPE_TABLE),
        (LANDSCAPE_TABLE, 0x1001_06d0),
        (LANDSCAPE + 0x7be8, SYSTEM),
    ] {
        heap.set_word(address, value, 0);
    }
    let mut out = OBJECT;
    assert_eq!(
        world_zone::query(&mut heap, BUILDING, 0x1003_3ab0, 0x13, &mut out, 0x21055),
        Ok(1)
    );
    assert_eq!(out, SYSTEM);
    out = OBJECT;
    assert_eq!(
        world_zone::query(&mut heap, SCENE, 0x1003_39f0, 0x17, &mut out, 0x21055),
        Ok(1)
    );
    assert_eq!(out, SCENE + 4);
    heap.set_word(LANDSCAPE_TABLE, 0xdead_beef, 0);
    assert_eq!(
        world_zone::query(&mut heap, SCENE, 0x1003_39f0, 0x13, &mut out, 0x21055),
        Err(LabelError::Unported(0x33a78))
    );
    assert_eq!(out, SCENE + 4);

    // The building's own scene calls its mesh through the embedded query.
    heap.set_word(BUILDING + 0x14, 0, 0);
    heap.set_word(BUILDING + 8, SCENE_TABLE, 0);
    heap.set_word(BUILDING + 0x34, LANDSCAPE, 0);
    assert_eq!(
        world_zone::query(&mut heap, BUILDING, 0x1003_3ab0, 0x13, &mut out, 0x21055),
        Err(LabelError::Unported(0x33a78))
    );
    heap.set_word(SCENE_TABLE, 0xdead_beef, 0);
    assert_eq!(
        world_zone::query(&mut heap, BUILDING, 0x1003_3ab0, 0x13, &mut out, 0x21055),
        Err(LabelError::Unported(0x33ad2))
    );
    heap.set_word(BUILDING + 0x14, SCENE, 0);
    assert_eq!(
        world_zone::query(&mut heap, BUILDING, 0x1003_3ab0, 0x13, &mut out, 0x21055),
        Err(LabelError::Unported(0x33ac1))
    );
    assert_eq!(out, SCENE + 4);
}
