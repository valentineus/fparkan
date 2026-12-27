use super::*;
use crate::arealmap::area_record::record_07640;
use crate::arealmap::arrays::system_areas::construct_system_area_29900;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

mod position;

const SYSTEM: u32 = 0x1000;
const SCRATCH: u32 = 0x5000;
const QUEUE: u32 = 0x6000;
const ROWS: u32 = 0x2000_0000;
const PAYLOAD: u32 = 0x100000;
const NEXT: u32 = 0x7000;
const OBJECTS: u32 = 0x9000;
const OBJECT_BASE: u32 = 0xa000;
const ITEM_BASE: u32 = 0xb000;
const GUARD: u32 = 0xa5a5_5a5a;
const CALL: PlayerRowCall = PlayerRowCall {
    image: 0x1000_0000,
    exception: 0x8000,
    seh: 0,
};

fn empty_stack() -> X87Stack {
    X87Stack::EMPTY
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Allocate(u32, u32),
    Delete(u32, u32),
    Queue(u32),
    Classes(u32, u32, u32),
    Query(u32, u32),
    Id(u32),
    Count(u32),
    Item(u32, u32),
    Position(u32, u32),
    Log(u32, u32, u32),
}

#[derive(Clone, Copy)]
struct LinkObject {
    flags: u32,
    id: u32,
    count: u32,
    position: [u32; 4],
}

struct Host {
    events: Vec<Event>,
    next: u32,
    class_count: u32,
    fail: bool,
    redirect_raw: Option<u32>,
    objects: Vec<LinkObject>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            events: vec![],
            next: 0x3000_0000,
            class_count: 0,
            fail: false,
            redirect_raw: None,
            objects: vec![],
        }
    }
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.events.push(Event::Allocate(site, bytes));
        if let Some(raw) = self.redirect_raw.take() {
            heap.set_word(ROWS + 4, raw, 0);
        }
        if self.fail {
            return 0;
        }
        let at = self.next;
        self.next = self.next.wrapping_add((bytes + 0xff) & !0xff);
        assert!(heap
            .blocks
            .insert(at, vec![GUARD; bytes.div_ceil(4) as usize])
            .is_none());
        at
    }

    fn delete(&mut self, heap: &mut Heap, at: u32, site: u32) -> u32 {
        self.events.push(Event::Delete(site, at));
        assert!(heap.blocks.remove(&at).is_some());
        0x1122_3344
    }
}

impl SystemAreaLinkHost for Host {
    fn get_queue_5230(&mut self, _: &mut Heap, site: u32) -> u32 {
        self.events.push(Event::Queue(site));
        QUEUE
    }

    fn class_objects_7a00(
        &mut self,
        _: &mut Heap,
        queue: u32,
        class: u32,
        count: &mut u32,
        site: u32,
    ) -> u32 {
        self.events.push(Event::Classes(site, queue, class));
        *count = self.class_count;
        if self.class_count == 0 {
            0x1234
        } else {
            OBJECTS
        }
    }

    fn link_query(&mut self, _: &mut Heap, object: u32, iid: u32, out: &mut u32, _: u32) -> u32 {
        self.events.push(Event::Query(object, iid));
        let index = ((object - OBJECT_BASE) / 0x100) as usize;
        let mask = if iid == 0x303 { 1 } else { 2 };
        if self.objects[index].flags & mask == 0 {
            return 0;
        }
        *out = object;
        1
    }

    fn link_id(&mut self, _: &mut Heap, object: u32, _: u32) -> u32 {
        self.events.push(Event::Id(object));
        self.objects[((object - OBJECT_BASE) / 0x100) as usize].id
    }

    fn link_count(&mut self, _: &mut Heap, object: u32, _: u32) -> u32 {
        self.events.push(Event::Count(object));
        self.objects[((object - OBJECT_BASE) / 0x100) as usize].count
    }

    fn link_item(&mut self, _: &mut Heap, object: u32, index: u32, _: u32) -> u32 {
        self.events.push(Event::Item(object, index));
        ITEM_BASE + ((object - OBJECT_BASE) / 0x100) * 4
    }

    fn link_position(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        item: u32,
        out: &mut [u32; 4],
        _: u32,
    ) {
        self.events.push(Event::Position(object, item));
        *out = self.objects[((object - OBJECT_BASE) / 0x100) as usize].position;
    }

    fn link_log(&mut self, _: &mut Heap, rva: u32, receiver: u32, arg: u32, _: u32) -> u32 {
        self.events.push(Event::Log(rva, receiver, arg));
        receiver
    }
}

fn common(heap: &mut Heap) {
    heap.blocks.insert(SYSTEM, vec![0; 16]);
    heap.set_word(SYSTEM + 0x30, ROWS, 0);
    heap.blocks.insert(SCRATCH, vec![GUARD; 4]);
    heap.blocks.insert(QUEUE, vec![0xabcdef00]);
    heap.blocks.insert(NEXT, vec![0]);
    heap.blocks.insert(CALL.exception, vec![GUARD; 66]);
    heap.blocks.insert(CALL.image + 0x3d23c, vec![0]);
    heap.blocks.insert(CALL.image + 0x3d2a8, vec![0]);
    heap.blocks.insert(CALL.image + 0x3d264, vec![0]);
}

fn synthetic() -> Heap {
    let mut heap = Heap::default();
    common(&mut heap);
    heap.blocks.insert(ROWS, vec![GUARD; 4 * 0x78 / 4]);
    for (i, (x, y, z, flag)) in [
        (3.0f32, 4.0f32, 0.0f32, 1),
        (0.0, 0.0, 7.0, 1),
        (8.0, 4.0, 0.0, 0),
        (3.0, 4.0, 0.0, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let row = ROWS + i as u32 * 0x78;
        let raw = 0x10000 + i as u32 * 0x100;
        let links = raw + 0x80;
        construct_system_area_29900(&mut heap, row, CALL.image);
        heap.set_word(row + 4, raw, 0);
        heap.set_word(row + 8, 0, 0);
        heap.set_word(row + 0x10, links, 0);
        let mut words = vec![0; 16];
        words[0] = x.to_bits();
        words[1] = y.to_bits();
        words[2] = z.to_bits();
        words[8] = flag;
        heap.blocks.insert(raw, words);
    }
    heap.blocks
        .insert(0x10080, vec![1, 0xdeadbeef, 1, 0, 2, 0, u32::MAX, 0, 3, 0]);
    heap.set_word(ROWS + 8, 5, 0);
    heap
}

#[test]
fn links_keep_order_skip_duplicates_and_preserve_live_x87() {
    let mut heap = synthetic();
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(1.5f32.to_bits());
    let mut host = Host::default();
    let result =
        link_system_area_23240(&mut heap, &mut stack, SYSTEM, 0, SCRATCH, CALL, &mut host).unwrap();
    assert_eq!(
        host.events,
        [
            Event::Allocate(0x4e57, 17 * 16),
            Event::Queue(0x2354e),
            Event::Classes(0x2355d, QUEUE, 3),
        ]
    );
    assert_eq!(heap.word(ROWS + 0x38, 0), 0xffff_fff1);
    assert_eq!(heap.word(ROWS + 0x3c, 0), 0);
    assert_eq!(heap.word(ROWS + 0x40, 0), 2);
    assert_eq!(result, heap.word(ROWS + 0x5c, 0));
    assert_eq!(heap.word(ROWS + 0x44, 0), result);
    assert_eq!(
        (0..8)
            .map(|i| heap.word(result + 4 * i, 0))
            .collect::<Vec<_>>(),
        [
            0xffff_fff1,
            1,
            0xffff,
            6.0f32.to_bits(),
            0xffff_fff1,
            3,
            0xffff,
            1.0f32.to_bits(),
        ]
    );
    assert_eq!(stack.fstp_m32(), 1.5f32.to_bits());
}

#[test]
fn rereads_current_raw_after_allocation() {
    let mut heap = synthetic();
    let mut host = Host {
        redirect_raw: Some(0x10200),
        ..Host::default()
    };
    let records = link_system_area_23240(
        &mut heap,
        &mut empty_stack(),
        SYSTEM,
        0,
        SCRATCH,
        CALL,
        &mut host,
    )
    .unwrap();
    assert_eq!(heap.word(records + 12, 0), 6.0f32.to_bits());
    assert_eq!(heap.word(records + 28, 0), 6.0f32.to_bits());
}

#[test]
fn no_flag_returns_raw_without_queue_and_resets_only_logical_length() {
    let mut heap = synthetic();
    heap.set_word(0x10000 + 0x20, 0, 0);
    heap.set_word(ROWS + 0x54, 12, 0);
    heap.set_word(ROWS + 0x58, 17, 0);
    heap.set_word(ROWS + 0x5c, 0x12345678, 0);
    let mut host = Host::default();
    assert_eq!(
        link_system_area_23240(
            &mut heap,
            &mut empty_stack(),
            SYSTEM,
            0,
            SCRATCH,
            CALL,
            &mut host
        ),
        Ok(0x10000)
    );
    assert!(host.events.is_empty());
    assert_eq!(heap.word(ROWS + 0x54, 0), 0);
    assert_eq!(heap.word(ROWS + 0x58, 0), 17);
    assert_eq!(heap.word(ROWS + 0x5c, 0), 0x12345678);
    assert_eq!(heap.word(ROWS + 0x40, 0), 0);
    assert_eq!(heap.word(ROWS + 0x44, 0), 0);
}

#[test]
fn empty_nested_owner_and_inactive_raw_clear_the_primary_links() {
    let mut heap = synthetic();
    heap.blocks.insert(0x1234, vec![0; 0x80 / 4]);
    heap.set_word(ROWS + 0x4c, 0x1234, 0);
    let mut host = Host::default();
    assert_eq!(
        link_system_area_23240(
            &mut heap,
            &mut empty_stack(),
            SYSTEM,
            0,
            SCRATCH,
            CALL,
            &mut host
        ),
        Ok(0)
    );
    assert_eq!(heap.word(ROWS + 0x38, 0), 0xffff_fff0);
    assert_eq!(heap.word(ROWS + 0x3c, 0), u32::MAX);
    assert!(host.events.is_empty());

    heap.set_word(0x10000 + 0x20, 0, 0);
    assert_eq!(
        link_system_area_23240(
            &mut heap,
            &mut empty_stack(),
            SYSTEM,
            0,
            SCRATCH,
            CALL,
            &mut host
        ),
        Ok(CALL.image + 0x43420)
    );
    assert_eq!(
        host.events,
        [
            Event::Log(0x2d360, CALL.image + 0x43420, 0),
            Event::Log(0x2ced0, CALL.image + 0x43420, CALL.image + 0x3f800),
        ]
    );
}

#[test]
fn allocation_failure_propagates_native_exception_before_queue() {
    let mut heap = synthetic();
    let mut host = Host {
        fail: true,
        ..Host::default()
    };
    let result = link_system_area_23240(
        &mut heap,
        &mut empty_stack(),
        SYSTEM,
        0,
        SCRATCH,
        CALL,
        &mut host,
    );
    assert!(matches!(result, Err(LinkError::Exception(_))));
    assert_eq!(heap.word(CALL.exception + 4, 0), 8);
    assert_eq!(host.events, [Event::Allocate(0x4e57, 17 * 16)]);
    assert_eq!(heap.word(ROWS + 0x54, 0), 0);
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks(4)
        .map(|chunk| {
            let mut value = [0; 4];
            value[..chunk.len()].copy_from_slice(chunk);
            u32::from_le_bytes(value)
        })
        .collect()
}

fn maps(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root.join("DATA").join("MAPS")).unwrap() {
        let path = entry.unwrap().path().join("Land.map");
        if path.is_file() {
            found.push(path.strip_prefix(root).unwrap().to_owned());
        }
    }
    found.sort();
    found
}

#[test]
#[ignore = "requires GOG resources and the x86 system-grid oracle"]
fn stock_links_match_original_after_binding_final_payload() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_GRID_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-grid.exe")
        });
    let maps = maps(&root);
    assert_eq!(maps.len(), 33);
    // Keep each map in its own process so the native loader's RNG starts fresh.
    let mut total_areas = 0;
    let mut total_links = 0;
    for map in maps {
        let output = Command::new(&exe)
            .current_dir(&root)
            .arg("--links")
            .arg(&map)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{map:?}: {:?}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let bytes = output.stdout;
        assert!(bytes.len() >= 48, "{map:?}");
        let area_count = word(&bytes, 8);
        let payload_size = word(&bytes, 12) as usize;
        let descriptors = word(&bytes, 28) as usize;
        let payload_at = 48 + descriptors * 4;
        let payload = &bytes[payload_at..payload_at + payload_size];
        let mut cursor = payload_at + payload_size;
        let mut heap = Heap::default();
        common(&mut heap);
        heap.blocks.insert(PAYLOAD, words(payload));
        heap.blocks
            .insert(ROWS, vec![GUARD; area_count as usize * 0x78 / 4]);
        let mut stack = X87Stack::EMPTY;
        let mut raw = PAYLOAD;
        for index in 0..area_count {
            let row = ROWS + index * 0x78;
            construct_system_area_29900(&mut heap, row, CALL.image);
            record_07640(&mut heap, &mut stack, row, raw, NEXT);
            let next = heap.word(NEXT, 0);
            assert!(
                next > raw && next <= PAYLOAD + payload_size as u32,
                "{map:?} area {index}"
            );
            raw = next;
        }
        let mut host = Host::default();
        for index in 0..area_count {
            let row = ROWS + index * 0x78;
            let result = link_system_area_23240(
                &mut heap, &mut stack, SYSTEM, index, SCRATCH, CALL, &mut host,
            )
            .unwrap_or_else(|e| panic!("{map:?} area {index}: {e:?}"));
            let raw = heap.word(row + 4, 0);
            assert_eq!(
                result,
                if heap.word(raw + 0x20, 0) == 0 {
                    raw
                } else {
                    heap.word(row + 0x44, 0)
                },
                "{map:?} area {index} return"
            );
            let expected: [u32; 14] = std::array::from_fn(|i| word(&bytes, cursor + i * 4));
            cursor += 14 * 4;
            // +0x24 is assigned by the later 0x1e790 component pass.
            let actual = [
                expected[0],
                heap.word(row + 0x28, 0),
                heap.word(row + 0x2c, 0),
                heap.word(row + 0x30, 0),
                heap.word(row + 0x34, 0),
                heap.word(row + 0x38, 0),
                heap.word(row + 0x3c, 0),
                heap.word(row + 0x40, 0),
                u32::from(heap.word(row + 0x44, 0) != 0),
                heap.word(row + 0x48, 0),
                u32::from(heap.word(row + 0x4c, 0) != 0),
                heap.word(row + 0x50, 0) - CALL.image,
                heap.word(row + 0x54, 0),
                heap.word(row + 0x58, 0),
            ];
            assert_eq!(actual, expected, "{map:?} area {index}");
            let capacity = expected[13];
            let data = heap.word(row + 0x5c, 0);
            if capacity != 0 {
                for n in 0..capacity * 4 {
                    assert_eq!(
                        heap.word(data + n * 4, 0),
                        word(&bytes, cursor),
                        "{map:?} area {index} word {n}"
                    );
                    cursor += 4;
                }
            }
            total_links += expected[12];
        }
        assert_eq!(cursor, bytes.len(), "{map:?}");
        total_areas += area_count;
    }
    assert_eq!(total_links, 18_772);
    assert!(total_areas >= 5_860);
}
