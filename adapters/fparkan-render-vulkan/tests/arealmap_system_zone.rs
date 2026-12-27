//! Controlled ArealMap → World3D → Terrain → AniMesh → Behavior query.
use fparkan_msh::animesh_scene::query::query_secondary_12d0;
use fparkan_terrain::building_query::{query_33ab0, BUILDING_TABLE, SCENE_TABLE};
use fparkan_world::registry::{get_ig_object, LIMIT_WORD};
use fparkan_x87::arealmap::system_labels::LabelError;
use fparkan_x87::arealmap::system_objects::{system_zone_21020, SystemZoneHost};
use fparkan_x87::ngi32::driver::Heap;

const IMAGE: u32 = 0x1000_0000;
const SYSTEM: u32 = 0x1000;
const BUCKET: u32 = 0x2000;
const ENTRY: u32 = 0x3000;
const QUEUE: u32 = 0x4000;
const QUEUE_TABLE: u32 = 0x4100;
const BUILDING: u32 = 0x5000;
const AGENT: u32 = 0x7000;
const BEHAVIOR: u32 = 0x9000;
const BEHAVIOR_TABLE: u32 = 0xa000;
const AGENT_TABLE: u32 = 0x1002_01cc;
const GET_OBJECT: u32 = 0x2000_7860;
const AGENT_QUERY: u32 = 0x1000_12d0;
const ZONE_ID: u32 = 0x1234;

struct Host<'a> {
    groups: &'a [u32],
    diagnostic: &'a mut [u8; 128],
    calls: Vec<u32>,
}

impl SystemZoneHost for Host<'_> {
    fn get_object(
        &mut self,
        _: &mut Heap,
        queue: u32,
        method: u32,
        id: u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        assert_eq!((queue, method, site), (QUEUE, GET_OBJECT, 0x21040));
        self.calls.push(site);
        Ok(get_ig_object(self.groups, id, self.diagnostic))
    }

    fn query(
        &mut self,
        heap: &mut Heap,
        object: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        assert_eq!(
            (object, method, iid, *out, site),
            (BUILDING, 0x1003_3ab0, 0x10, SYSTEM, 0x21055)
        );
        self.calls.push(site);
        Ok(query_33ab0(
            heap,
            object,
            iid,
            out,
            |heap, receiver, method, iid, out| {
                assert_eq!((receiver, method), (AGENT + 0x130, AGENT_QUERY));
                query_secondary_12d0(iid, out, |offset| {
                    Ok::<_, ()>(heap.word(receiver + offset, 0x12e5))
                })
                .unwrap()
            },
        ))
    }
}

fn fixture() -> Heap {
    let mut heap = Heap::default();
    for (address, words) in [
        (SYSTEM, 0x210 / 4),
        (IMAGE + 0x39810, 0x5c / 4),
        (BUCKET, 5),
        (ENTRY, 4),
        (QUEUE, 1),
        (QUEUE_TABLE, 12),
        (BUILDING, 0x40 / 4),
        (BUILDING_TABLE, 1),
        (SCENE_TABLE, 1),
        (AGENT, 0x200 / 4),
        (AGENT_TABLE, 2),
        (BEHAVIOR, 0xb00 / 4),
        (BEHAVIOR_TABLE, 0x34 / 4),
    ] {
        heap.blocks.insert(address, vec![0; words]);
    }
    for (address, value) in [
        (SYSTEM, IMAGE + 0x39810),
        (IMAGE + 0x39810 + 0x58, IMAGE + 0x21070),
        (SYSTEM + 0x14, QUEUE),
        (SYSTEM + 0x1cc + 0x24, BUCKET),
        (BUCKET + 4, 1),
        (BUCKET + 0xc, ENTRY),
        (ENTRY, ZONE_ID),
        (ENTRY + 4, 0x1300_0003),
        (QUEUE, QUEUE_TABLE),
        (QUEUE_TABLE + 0x2c, GET_OBJECT),
        (BUILDING, BUILDING_TABLE),
        (BUILDING_TABLE, 0x1003_3ab0),
        (BUILDING + 8, SCENE_TABLE),
        (SCENE_TABLE, 0x1003_39f0),
        (BUILDING + 0x34, AGENT + 0x130),
        (AGENT + 0x130, AGENT_TABLE),
        (AGENT_TABLE, AGENT_QUERY),
        (AGENT + 0x1d8, BEHAVIOR),
        (BEHAVIOR, BEHAVIOR_TABLE),
        (BEHAVIOR_TABLE + 0x2c, 0x1000_8580),
    ] {
        heap.set_word(address, value, 0);
    }
    heap
}

#[test]
fn system_zone_reaches_loaded_agent_and_preserves_caller_diagnostic() {
    let mut groups = vec![0; LIMIT_WORD + 1];
    groups[3] = BUILDING;
    groups[LIMIT_WORD] = 4;
    let mut diagnostic = [0xa5; 128];
    let mut heap = fixture();
    let mut host = Host {
        groups: &groups,
        diagnostic: &mut diagnostic,
        calls: Vec::new(),
    };
    let before = heap.clone();
    assert_eq!(
        system_zone_21020(&mut heap, SYSTEM, ZONE_ID, IMAGE, &mut host),
        Ok(BEHAVIOR)
    );
    assert_eq!(host.calls, [0x21040, 0x21055]);
    assert_eq!(heap.word(heap.word(BEHAVIOR, 0) + 0x2c, 0), 0x1000_8580);
    assert_eq!(heap, before);
    assert_eq!(*host.diagnostic, [0xa5; 128]);

    heap.set_word(ENTRY + 4, 0x1309_0003, 0);
    host.calls.clear();
    assert_eq!(
        system_zone_21020(&mut heap, SYSTEM, ZONE_ID, IMAGE, &mut host),
        Ok(0)
    );
    assert_eq!(host.calls, [0x21040]);
    let message = b"GetIGObject: Illegal player number : ObjID = 0x13090003, PlayerN = 0x00000009, Index = 0x00000003\n\0";
    assert_eq!(&host.diagnostic[..message.len()], message);
    assert!(host.diagnostic[message.len()..]
        .iter()
        .all(|&byte| byte == 0xa5));
    let saved = *host.diagnostic;

    heap.set_word(ENTRY + 4, 0x1300_0004, 0);
    host.calls.clear();
    assert_eq!(
        system_zone_21020(&mut heap, SYSTEM, ZONE_ID, IMAGE, &mut host),
        Ok(0)
    );
    assert_eq!(host.calls, [0x21040]);
    assert_eq!(*host.diagnostic, saved);

    heap.set_word(ENTRY + 4, 0x1300_0003, 0);
    heap.set_word(AGENT + 0x1d8, 0, 0);
    host.calls.clear();
    assert_eq!(
        system_zone_21020(&mut heap, SYSTEM, ZONE_ID, IMAGE, &mut host),
        Ok(0)
    );
    assert_eq!(host.calls, [0x21040, 0x21055]);
    assert_eq!(*host.diagnostic, saved);
}
