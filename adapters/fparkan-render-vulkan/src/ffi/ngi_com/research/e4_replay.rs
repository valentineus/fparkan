use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use fparkan_terrain::landscape::query_scene_10680;
use fparkan_world::registry::{class_objects_7a00, first_landscape_79d0};
use fparkan_x87::arealmap::arrays::player_rows::{PlayerRowCall, PlayerRowMemory};
use fparkan_x87::arealmap::player::event::{player_message_4_1370, PlayerEventHost};

use crate::ffi::{dx7_tests::started_textures, NgiFiles};

use super::*;

const MAP: &[u8] = br"DATA\MAPS\AutoMAP\Land.map";

struct AutoMapFile(PathBuf);

impl NgiFiles for AutoMapFile {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        name.eq_ignore_ascii_case(MAP)
            .then(|| Arc::from(std::fs::read(self.0.join("DATA/MAPS/AutoMAP/Land.map")).unwrap()))
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        name.eq_ignore_ascii_case(MAP).then_some(0x20)
    }
}

fn resource_count(root: &Path) -> u32 {
    let (mut dx7, mut ngi) = started_textures();
    dx7.set_files(Arc::new(AutoMapFile(root.to_path_buf())));
    let mut name = MAP.to_vec();
    name.push(0);
    const PATH: u32 = 0x1010_3a00;
    ngi.heap.map_module(PATH, Arc::from(name));
    let library = resfile::open_res_file_11a70(&mut ngi.res_files, &mut ngi.heap, &mut dx7, PATH);
    assert_ne!(library, 0);
    assert_eq!(ngi.heap.word(library, 0x1e152), LIBRARY_VTABLE);
    let index = resfile::find_type_11f20(&mut ngi.documents, &mut ngi.heap, library, 12);
    assert_eq!(index, 0);
    let directory = resfile::directory_df80(&ngi.heap, library);
    let count = ngi.heap.word(directory + index * 64 + 4, 0x1e25e);
    resfile::release_12060(&mut ngi.res_files, &mut ngi.heap, &mut dx7, library);
    assert_eq!(ngi.res_files.head, 0);
    count
}

fn field(line: &str, name: &str) -> u32 {
    let value = line
        .split_whitespace()
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
        .unwrap_or_else(|| panic!("missing {name} in {line}"));
    if name == "count" {
        value.parse().unwrap()
    } else {
        u32::from_str_radix(value, 16).unwrap()
    }
}

fn capture_header(lines: &[&str], mut address: u32) -> [u32; 10] {
    let mut words = Vec::new();
    for line in lines {
        let mut fields = line.split_whitespace();
        let Some(at) = fields.next() else { continue };
        if u32::from_str_radix(at, 16).ok() != Some(address) {
            continue;
        }
        for word in fields {
            words.push(u32::from_str_radix(word, 16).unwrap());
            address += 4;
        }
        if words.len() >= 10 {
            break;
        }
    }
    words.try_into().unwrap()
}

#[derive(Debug, PartialEq, Eq)]
enum Call {
    GetQueue,
    FirstLandscape(u32),
    Query(u32, u32),
    Allocate(u32, u32),
}

struct Recipient {
    queue: u32,
    classes: Vec<u32>,
    calls: Vec<Call>,
    allocations: VecDeque<(u32, u32, u32)>,
}

impl PlayerRowMemory for Recipient {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        self.calls.push(Call::Allocate(bytes, rva));
        let (expected_size, expected_site, address) = self.allocations.pop_front().unwrap();
        assert_eq!((bytes, rva), (expected_size, expected_site));
        assert!(heap
            .blocks
            .insert(address, vec![0xcccc_cccc; bytes.div_ceil(4) as usize])
            .is_none());
        address
    }

    fn delete(&mut self, _: &mut Heap, address: u32, rva: u32) -> u32 {
        panic!("unexpected original release {address:#x} at {rva:#x}")
    }
}

impl PlayerEventHost for Recipient {
    fn get_queue(&mut self, _: &mut Heap) -> u32 {
        self.calls.push(Call::GetQueue);
        get_queue_5230(1, self.queue)
    }

    fn first_landscape(&mut self, _: &mut Heap, queue: u32) -> u32 {
        self.calls.push(Call::FirstLandscape(queue));
        assert_eq!(queue, self.queue);
        first_landscape_79d0(
            queue,
            |_, kind, count| class_objects_7a00(&self.classes, kind, count),
            |pointer| self.classes[((pointer - 0x1003a758) / 4) as usize],
        )
    }

    fn query_system(&mut self, heap: &mut Heap, scene: u32, id: u32, out: &mut u32) -> u32 {
        self.calls.push(Call::Query(scene, id));
        query_scene_10680(heap, scene, id, out, |_, _, _| {
            panic!("unexpected Terrain outer")
        })
    }

    fn log_call(&mut self, _: &mut Heap, rva: u32, _: u32, _: Option<u32>) -> u32 {
        panic!("unexpected original log call {rva:#x}")
    }

    fn process_error(&mut self, _: &mut Heap, message: u32, rva: u32) {
        panic!("unexpected original error {message:#x} at {rva:#x}")
    }

    fn timestamp(&mut self, _: &mut Heap, rva: u32) -> u64 {
        panic!("unexpected profiling clock at {rva:#x}")
    }

    fn caught_exception(
        &mut self,
        _: &mut Heap,
        _: PlayerRowCall,
        argument: u32,
        record: [u32; 6],
    ) {
        panic!("unexpected exception in event 4({argument}): {record:?}")
    }
}

#[test]
#[ignore = "requires the original E4 capture and AutoMAP Land.map"]
fn captured_player_events_reach_the_stock_system() {
    let install = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let trace = std::env::var_os("FPARKAN_AREALMAP_E4_TRACE")
        .map(PathBuf::from)
        .expect("set FPARKAN_AREALMAP_E4_TRACE to the live AutoDemo event 4 capture");
    let trace = std::fs::read_to_string(trace).unwrap();
    assert!(!trace.to_ascii_lowercase().contains("syntax error"));
    let lines: Vec<_> = trace.lines().collect();
    let events: Vec<_> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("==E4_") && !line.starts_with("==E4_NGI_LOAD"))
        .collect();
    let labels: Vec<_> = events
        .iter()
        .map(|(_, line)| line.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(
        labels,
        [
            "==E4_ARM",
            "==E4_ENTRY",
            "==E4_QUEUE",
            "==E4_SECOND_QUEUE",
            "==E4_SCENE",
            "==E4_QI302",
            "==E4_BOUND",
            "==E4_RETURN",
            "==E4_ENTRY",
            "==E4_ROWS_COUNT",
            "==E4_BYTES_COUNT",
            "==E4_RETURN",
            "==E4_DONE",
        ]
    );
    let event = |index: usize| *events[index].1;
    let image = field(event(0), "ArealMap");
    let player = field(event(1), "player");
    let queue = field(event(2), "queue");
    let scene = field(event(4), "scene");
    let system = field(event(5), "system");
    let count = resource_count(&install);
    assert_eq!(count, 343);
    assert!([image, player, queue, scene, system]
        .into_iter()
        .all(|address| address != 0));
    assert_eq!(field(event(1), "queue"), 0);
    assert_eq!(field(event(1), "system"), 0);
    assert_eq!(field(event(2), "previous"), 0);
    assert_eq!(field(event(3), "queue"), queue);
    assert_eq!(field(event(5), "result"), 1);
    for index in [6, 7, 8, 11] {
        assert_eq!(field(event(index), "queue"), queue);
        assert_eq!(field(event(index), "system"), system);
    }
    for index in [1, 7, 8, 11, 12] {
        assert_eq!(field(event(index), "player"), player);
    }
    for index in [1, 8] {
        assert_eq!(field(event(index), "table"), image + 0x39130);
        assert_eq!(field(event(index), "sw"), 0x0120);
    }
    for index in [9, 10] {
        assert_eq!(field(event(index), "system"), system);
        assert_eq!(field(event(index), "count"), count);
    }
    for (index, argument) in [(1, 0), (7, 0), (8, 1), (11, 1)] {
        assert_eq!(field(event(index), "arg"), argument);
    }
    for index in [7, 11] {
        assert_eq!(field(event(index), "eax"), 0);
        assert_eq!(field(event(index), "cw"), 0x007f);
        assert_eq!(field(event(index), "sw"), 0x0120);
        assert_eq!(field(event(index), "tw"), 0xffff);
    }
    assert_eq!(field(event(12), "scene"), scene);
    assert_eq!(field(event(12), "queue"), queue);
    let terrain = lines[..events[4].0]
        .iter()
        .rev()
        .find(|line| {
            line.starts_with("ModLoad:") && line.to_ascii_lowercase().ends_with("\\terrain.dll")
        })
        .unwrap();
    let terrain_base = u32::from_str_radix(terrain.split_whitespace().nth(1).unwrap(), 16).unwrap();
    assert_eq!(field(event(5), "table"), terrain_base + 0x64474);

    let before = capture_header(&lines[events[7].0 + 1..events[8].0], player + 0x10);
    let after = capture_header(&lines[events[11].0 + 1..events[12].0], player + 0x10);
    let capacity = count + 16;
    assert_eq!(
        before,
        [image + 0x39198, 0, 0, 0, 16, image + 0x39180, 0, 0, 0, 16]
    );
    assert_eq!(
        after,
        [
            image + 0x39198,
            count,
            capacity,
            after[3],
            16,
            image + 0x39180,
            count,
            capacity,
            after[8],
            16
        ]
    );
    assert!(after[3] != 0 && after[8] != 0 && after[3] != after[8]);

    // Replay the captured owner slice. Only the Terrain table is translated to
    // the preferred address used by the current Rust Terrain implementation.
    let mut heap = Heap::default();
    let base = scene - 4;
    heap.blocks.insert(base, vec![0; 0x7d40 / 4]);
    heap.set_word(base, 0x100644d0, 0x1069e);
    heap.set_word(base + 4, 0x10064474, 0x10680);
    heap.set_word(base + 0x7bec, system, 0x106d0);
    heap.blocks.insert(system, vec![0; 0x2ac / 4]);
    heap.set_word(system, image + 0x39810, 0x14fc);
    heap.set_word(system + 0x28, count, 0x20304);
    let mut owner = vec![0x5555_5555; 0xa4 / 4];
    owner[0] = image + 0x39130;
    owner[2..4].fill(0);
    owner[4..14].copy_from_slice(&before);
    heap.blocks.insert(player, owner.clone());
    heap.blocks.insert(image + 0x42fcc, vec![0]);
    let mut classes = vec![0; 2 * 3001];
    classes[3001..3003].copy_from_slice(&[1, scene]);
    let mut recipient = Recipient {
        queue,
        classes,
        calls: Vec::new(),
        allocations: [
            (4 + capacity * 0x54, 0x29b3, after[3] - 4),
            (capacity, 0x2646, after[8]),
        ]
        .into(),
    };
    let call = PlayerRowCall {
        image,
        exception: 0,
        seh: 0,
    };
    let mut expected = owner;
    expected[2..4].copy_from_slice(&[queue, system]);
    assert_eq!(
        player_message_4_1370(&mut heap, player, 0, call, &mut recipient),
        field(event(7), "eax")
    );
    assert_eq!(
        recipient.calls,
        [
            Call::GetQueue,
            Call::GetQueue,
            Call::FirstLandscape(queue),
            Call::Query(scene, 0x302)
        ]
    );
    assert_eq!(heap.blocks[&player], expected);
    recipient.calls.clear();
    expected[4..14].copy_from_slice(&after);
    assert_eq!(
        player_message_4_1370(&mut heap, player, 1, call, &mut recipient),
        field(event(11), "eax")
    );
    assert_eq!(
        recipient.calls,
        [
            Call::Allocate(4 + capacity * 0x54, 0x29b3),
            Call::Allocate(capacity, 0x2646)
        ]
    );
    assert!(recipient.allocations.is_empty());
    assert_eq!(heap.blocks[&player], expected);
    assert_eq!(heap.word(after[3] - 4, 0x2a06), capacity);
    assert_eq!(heap.word(base + 0x7bec, 0x106d0), system);
    assert_eq!(heap.word(system + 0x28, 0x20304), count);
}
