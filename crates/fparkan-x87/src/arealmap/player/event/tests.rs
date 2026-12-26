use super::*;
use crate::arealmap::player::{
    create_player_owner_145c0, delete_player_owner_2000, PlayerOwnerMemory,
};
use crate::arealmap::scene::query_system_20c60;
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const SYSTEM: u32 = 0x3000;
const OTHER_SYSTEM: u32 = 0x4000;
const PLAYER: u32 = 0x5000;
const QUEUE: u32 = 0x6000;
const OUT: u32 = 0x7000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x8000,
    seh: 0x8888_0000,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Trace {
    Queue,
    Landscape(u32),
    Query(u32, u32),
    Log(u32, u32, Option<u32>),
    Error(u32, u32),
    Clock(u32),
    Allocate(u32, u32),
    Delete(u32, u32),
    Catch(u32, [u32; 6]),
}

struct Host {
    trace: Vec<Trace>,
    blocks: BTreeSet<u32>,
    next: u32,
    queue: u32,
    landscape: u32,
    clocks: VecDeque<u64>,
    nested: bool,
    fail_at: Option<u32>,
    change_system: Option<(u32, u32)>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            trace: Vec::new(),
            blocks: BTreeSet::new(),
            next: 0x0200_0000,
            queue: QUEUE,
            landscape: SYSTEM + 8,
            clocks: VecDeque::new(),
            nested: false,
            fail_at: None,
            change_system: None,
        }
    }
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        self.trace.push(Trace::Allocate(rva, bytes));
        if rva == 0x29b3 {
            if let Some((player, system)) = self.change_system.take() {
                heap.set_word(player + 0xc, system, 0);
            }
        }
        if self.fail_at == Some(rva) {
            return 0;
        }
        let at = self.next;
        self.next += (bytes.max(1) + 0xffff) & !0xffff;
        assert!(self.blocks.insert(at));
        assert!(heap
            .blocks
            .insert(at, vec![0xcccc_cccc; bytes.div_ceil(4).max(1) as usize])
            .is_none());
        at
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32) -> u32 {
        self.trace.push(Trace::Delete(rva, address));
        assert!(
            self.blocks.remove(&address),
            "delete {address:#x} at {rva:#x}"
        );
        assert!(heap.blocks.remove(&address).is_some());
        0x1234
    }
}

impl PlayerOwnerMemory for Host {}

impl PlayerEventHost for Host {
    fn get_queue(&mut self, heap: &mut Heap) -> u32 {
        self.trace.push(Trace::Queue);
        if std::mem::take(&mut self.nested) {
            player_message_4_1370(heap, PLAYER, 0, CALL, self);
        }
        self.queue
    }

    fn first_landscape(&mut self, _: &mut Heap, queue: u32) -> u32 {
        self.trace.push(Trace::Landscape(queue));
        self.landscape
    }

    fn query_system(&mut self, heap: &mut Heap, object: u32, id: u32, out: &mut u32) -> u32 {
        self.trace.push(Trace::Query(object, id));
        let result = query_system_20c60(heap, object, id, OUT);
        *out = heap.word(OUT, 0);
        result
    }

    fn log_call(&mut self, _: &mut Heap, rva: u32, receiver: u32, arg: Option<u32>) -> u32 {
        self.trace.push(Trace::Log(rva, receiver, arg));
        IMAGE + 0x43430
    }

    fn process_error(&mut self, _: &mut Heap, message: u32, rva: u32) {
        self.trace.push(Trace::Error(rva, message));
    }

    fn timestamp(&mut self, _: &mut Heap, rva: u32) -> u64 {
        self.trace.push(Trace::Clock(rva));
        self.clocks.pop_front().expect("timestamp")
    }

    fn caught_exception(
        &mut self,
        heap: &mut Heap,
        _: PlayerRowCall,
        argument: u32,
        record: [u32; 6],
    ) {
        assert_eq!(heap.word(CALL.exception + 4, 0), 8);
        self.trace.push(Trace::Catch(argument, record));
    }
}

fn setup() -> (Heap, Host) {
    let mut heap = Heap::default();
    heap.blocks.insert(PLAYER, vec![0xaaaa_aaaa; 0xa4 / 4]);
    for system in [SYSTEM, OTHER_SYSTEM] {
        heap.blocks.insert(system, vec![0; 0x2ac / 4]);
        heap.set_word(system, IMAGE + 0x39810, 0);
    }
    heap.blocks.insert(OUT, vec![0]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks.insert(IMAGE + 0x3d264, vec![0]);
    heap.blocks.insert(IMAGE + 0x3d27c, vec![0]);
    heap.blocks.insert(IMAGE + 0x42fcc, vec![0]);
    heap.blocks.insert(IMAGE + 0x42d7c, vec![0; 3]);
    (heap, Host::default())
}

fn initialize_groups(heap: &mut Heap) {
    for (offset, vtable) in [(0x10, 0x39198), (0x24, 0x39180)] {
        let group = PLAYER + offset;
        for (i, value) in [IMAGE + vtable, 0, 0, 0, 16].into_iter().enumerate() {
            heap.set_word(group + i as u32 * 4, value, 0);
        }
    }
    heap.set_word(PLAYER + 0xc, SYSTEM, 0);
}

fn missing_trace(system: bool) -> Vec<Trace> {
    let logger = IMAGE + 0x43420;
    let log = IMAGE + 0x43430;
    vec![
        Trace::Log(0x2ce40, logger, None),
        Trace::Log(0x2d360, logger, Some(0)),
        Trace::Log(
            0x2ced0,
            log,
            Some(IMAGE + if system { 0x3d1a0 } else { 0x3d130 }),
        ),
        Trace::Log(0x2d360, logger, Some(0)),
        Trace::Log(
            0x2ced0,
            log,
            Some(IMAGE + if system { 0x3d1d4 } else { 0x3d15c }),
        ),
        Trace::Error(0x1441, IMAGE + if system { 0x3d1f0 } else { 0x3d178 }),
    ]
}

#[test]
fn bind_and_report_both_missing_dependencies() {
    let (mut heap, mut host) = setup();
    assert_eq!(
        player_message_4_1370(&mut heap, PLAYER, 0, CALL, &mut host),
        0
    );
    assert_eq!(heap.word(PLAYER + 8, 0), QUEUE);
    assert_eq!(heap.word(PLAYER + 0xc, 0), SYSTEM);
    assert_eq!(
        host.trace,
        [
            Trace::Queue,
            Trace::Queue,
            Trace::Landscape(QUEUE),
            Trace::Query(SYSTEM + 8, 0x302)
        ]
    );

    for missing_system in [false, true] {
        let (mut heap, mut host) = setup();
        if missing_system {
            host.landscape = 0;
        } else {
            host.queue = 0;
        }
        let old_system = heap.word(PLAYER + 0xc, 0);
        assert_eq!(
            player_message_4_1370(&mut heap, PLAYER, 0, CALL, &mut host),
            0
        );
        let mut expected = vec![Trace::Queue];
        if missing_system {
            expected.extend([Trace::Queue, Trace::Landscape(QUEUE)]);
            assert_eq!(heap.word(PLAYER + 0xc, 0), 0);
        } else {
            assert_eq!(heap.word(PLAYER + 0xc, 0), old_system);
        }
        assert_eq!(heap.word(PLAYER + 8, 0), host.queue);
        expected.extend(missing_trace(missing_system));
        assert_eq!(host.trace, expected);
    }
}

#[test]
fn rebuild_rereads_system_after_first_allocation() {
    let (mut heap, mut host) = setup();
    initialize_groups(&mut heap);
    heap.set_word(SYSTEM + 0x28, 2, 0);
    heap.set_word(OTHER_SYSTEM + 0x28, 7, 0);
    host.change_system = Some((PLAYER, OTHER_SYSTEM));
    assert_eq!(
        player_message_4_1370(&mut heap, PLAYER, 0x8000_0000, CALL, &mut host),
        0
    );
    assert_eq!(heap.word(PLAYER + 0xc, 0), OTHER_SYSTEM);
    assert_eq!(heap.word(PLAYER + 0x14, 0), 2);
    assert_eq!(heap.word(PLAYER + 0x18, 0), 18);
    assert_eq!(heap.word(PLAYER + 0x28, 0), 7);
    assert_eq!(heap.word(PLAYER + 0x2c, 0), 23);
    assert_eq!(
        host.trace,
        [
            Trace::Allocate(0x29b3, 18 * 0x54 + 4),
            Trace::Allocate(0x2646, 23)
        ]
    );
}

#[test]
fn allocation_failure_is_caught_and_skips_remaining_resize() {
    for failing_rva in [0x29b3, 0x2646] {
        let (mut heap, mut host) = setup();
        initialize_groups(&mut heap);
        heap.set_word(SYSTEM + 0x28, 2, 0);
        host.fail_at = Some(failing_rva);
        assert_eq!(
            player_message_4_1370(&mut heap, PLAYER, 2, CALL, &mut host),
            0
        );
        assert!(matches!(host.trace.last(), Some(Trace::Catch(2, _))));
        let allocations = host
            .trace
            .iter()
            .filter(|event| matches!(event, Trace::Allocate(..)))
            .count();
        assert_eq!(allocations, if failing_rva == 0x29b3 { 1 } else { 2 });
        assert_eq!(heap.word(PLAYER + 0x30, 0), 0);
        assert_eq!(heap.word(PLAYER + 0x20, 0), 16);
    }
}

#[test]
fn nested_profile_uses_exclusive_time_and_carries() {
    const PROFILE: u32 = 0x9000;
    const STACK: u32 = 0xa000;
    let (mut heap, mut host) = setup();
    heap.blocks
        .insert(PROFILE, vec![0xffff_fff0, u32::MAX, 7, STACK]);
    heap.blocks.insert(STACK, vec![0; 16]);
    heap.set_word(IMAGE + 0x42fcc, PROFILE, 0);
    host.nested = true;
    host.clocks.extend([
        0x0000_0001_ffff_fff0,
        0x0000_0002_0000_0008,
        0x0000_0002_0000_0038,
        0x0000_0002_0000_00f0,
    ]);
    assert_eq!(
        player_message_4_1370(&mut heap, PLAYER, 0, CALL, &mut host),
        PROFILE
    );
    assert_eq!(heap.word(PROFILE, 0), 0xf0);
    assert_eq!(heap.word(PROFILE + 4, 0), 0);
    assert_eq!(heap.word(PROFILE + 8, 0), 9);
    assert_eq!(heap.word(STACK, 0), 0);
    assert_eq!(heap.word(STACK + 8, 0), 0x100);
    assert_eq!(heap.word(STACK + 0xc, 0), 0);
    assert_eq!(heap.word(STACK + 0x10, 0), 0x30);
    assert_eq!(heap.word(STACK + 0x14, 0), 0);
    let clocks: Vec<_> = host
        .trace
        .iter()
        .filter_map(|event| match event {
            Trace::Clock(rva) => Some(*rva),
            _ => None,
        })
        .collect();
    assert_eq!(clocks, [0x13ac, 0x13ac, 0x1454, 0x1454]);
    assert!(host.clocks.is_empty());
}

fn native_scenarios() -> String {
    let (mut heap, mut host) = setup();
    let owner = create_player_owner_145c0(&mut heap, 0, CALL, &mut host).unwrap();
    assert_ne!(owner, 0);
    heap.set_word(owner + 0xc, SYSTEM, 0);
    let counts = [343u32, 378, 900, 1154, 4990, 1024, 652, 0];
    let args = [1u32, 2, 0x8000_0000, u32::MAX];
    let mut expected_row = [0u32; 21];
    expected_row[0] = IMAGE + 0x391ec;
    expected_row[11] = IMAGE + 0x3920c;
    expected_row[15] = 16;
    expected_row[16] = IMAGE + 0x391f4;
    expected_row[20] = 16;
    let mut output = String::new();
    for (i, count) in counts.into_iter().enumerate() {
        let arg = args[i % args.len()];
        heap.set_word(SYSTEM + 0x28, count, 0);
        let before = heap.bytes(owner, 0)[..0xa4].to_vec();
        let system_before = heap.bytes(SYSTEM, 0).to_vec();
        let eax = player_message_4_1370(&mut heap, owner, arg, CALL, &mut host);
        assert_eq!(eax, 0);
        assert_eq!(heap.bytes(SYSTEM, 0), system_before);
        let after = &heap.bytes(owner, 0)[..0xa4];
        for (start, end) in [(0, 0x14), (0x20, 0x28), (0x34, 0xa4)] {
            assert_eq!(&before[start..end], &after[start..end]);
        }
        for group in [owner + 0x10, owner + 0x24] {
            assert_eq!(heap.word(group + 4, 0), count);
            assert_eq!(heap.word(group + 8, 0), count + 16);
            assert_ne!(heap.word(group + 12, 0), 0);
            assert_eq!(heap.word(group + 16, 0), 16);
        }
        let rows = heap.word(owner + 0x1c, 0);
        let cookie = heap.word(rows - 4, 0);
        assert_eq!(cookie, count + 16);
        for row in 0..cookie {
            for (word, expected) in expected_row.iter().enumerate() {
                assert_eq!(heap.word(rows + row * 0x54 + word as u32 * 4, 0), *expected);
            }
        }
        output += &format!(
            "message4 {count} {arg} {eax} {count} {} {count} {} {cookie}\n",
            count + 16,
            count + 16
        );
    }
    assert_eq!(
        delete_player_owner_2000(&mut heap, owner, 1, CALL, &mut host),
        owner
    );
    assert!(host.blocks.is_empty());
    assert_eq!(heap.word(SYSTEM + 0x28, 0), 0);
    output
}

#[test]
fn player_event_stock_count_replay() {
    assert_eq!(native_scenarios().lines().count(), 8);
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and the x86 oracle"]
fn player_event_scenarios_match_original() {
    let exe = std::env::var_os("FPARKAN_AREALMAP_PLAYER_ROWS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-player-rows.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let output = Command::new(exe)
        .current_dir(&root)
        .arg(root.join("ArealMap.dll"))
        .arg("--player-event-scenarios")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n"),
        native_scenarios()
    );
}
