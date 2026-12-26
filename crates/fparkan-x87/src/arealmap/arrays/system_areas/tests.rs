use super::*;
use std::{path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const BASE: u32 = 0x1000;
const GUARD: u32 = 0xcac5_a171;

#[derive(Default)]
struct Memory {
    events: Vec<(u32, u32, u32)>,
    observe: Option<u32>,
    snapshots: Vec<Vec<u32>>,
    change_on_release: Option<(u32, u32)>,
}

fn words(heap: &Heap, row: u32, count: usize) -> Vec<u32> {
    (0..count)
        .map(|n| heap.word(row + n as u32 * 4, 0))
        .collect()
}

impl Memory {
    fn observe(&mut self, heap: &Heap) {
        if let Some(row) = self.observe {
            self.snapshots.push(words(heap, row, 30));
        }
    }
}

impl PlayerRowMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        let address = 0x200000 + self.events.len() as u32 * 0x10000;
        self.events.push((address, bytes, rva));
        assert!(heap
            .blocks
            .insert(address, vec![GUARD; bytes.div_ceil(4).max(1) as usize])
            .is_none());
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32) -> u32 {
        self.observe(heap);
        self.events.push((address, 0, rva));
        assert!(
            heap.blocks.remove(&address).is_some(),
            "delete {address:#x}"
        );
        0xabcdef01
    }
}

impl SystemAreaMemory for Memory {
    fn release_aux(
        &mut self,
        heap: &mut Heap,
        address: u32,
        table: u32,
        flags: u32,
        rva: u32,
    ) -> u32 {
        self.observe(heap);
        self.events.push((address, table, rva));
        assert_eq!(flags, 1);
        assert!(heap.blocks.remove(&address).is_some());
        if let Some((slot, value)) = self.change_on_release.take() {
            heap.set_word(slot, value, 0);
        }
        0x12345678
    }
}

fn primary() -> Vec<u32> {
    vec![
        IMAGE + 0x39358,
        0,
        0,
        0,
        0,
        GUARD,
        GUARD,
        GUARD,
        GUARD,
        u32::MAX,
        GUARD,
        GUARD,
        GUARD,
        GUARD,
        0xfffffff0,
        u32::MAX,
        0,
        0,
        0,
        0,
        IMAGE + 0x392a8,
        0,
        0,
        0,
        16,
        IMAGE + 0x39340,
        0,
        0,
        0,
        16,
    ]
}

fn secondary() -> Vec<u32> {
    vec![
        IMAGE + 0x39378,
        IMAGE + 0x39360,
        0,
        0,
        0,
        16,
        IMAGE + 0x39360,
        0,
        0,
        0,
        16,
    ]
}

fn populate(heap: &mut Heap, row: u32, group: u32, data: u32, size: u32) {
    heap.blocks.insert(data, vec![GUARD; 2]);
    for (offset, value) in [(4, size), (8, size + 16), (12, data)] {
        heap.set_word(row + group + offset, value, 0);
    }
}

fn lifetimes() -> String {
    let mut output = String::new();
    for (size, first, second) in [(0x78, 0x50, 0x64), (0x2c, 4, 0x18)] {
        let expected = if size == 0x78 { primary() } else { secondary() };
        let construct = |heap: &mut Heap, row| {
            if size == 0x78 {
                construct_system_area_29900(heap, row, IMAGE)
            } else {
                construct_system_area_29eb0(heap, row, IMAGE)
            }
        };
        let destroy = |heap: &mut Heap, row, flags, memory: &mut Memory| {
            if size == 0x78 {
                delete_system_areas_6200(heap, row, flags, IMAGE, memory)
            } else {
                delete_system_areas_6570(heap, row, flags, IMAGE, memory)
            }
        };
        for flags in [0, 1, 2, 3, 0x100, 0x101, 0x102, 0x103] {
            let mut heap = Heap::default();
            let mut memory = Memory::default();
            let vector = flags & 2 != 0;
            let count = if vector { 3 } else { 1 };
            let first_row = BASE + if vector { 4 } else { 0 };
            let words_per_row = size as usize / 4;
            let prefix = usize::from(vector);
            let mut storage = vec![GUARD; prefix + count * words_per_row + 1];
            if vector {
                storage[0] = count as u32;
            }
            heap.blocks.insert(BASE, storage);
            for index in 0..count {
                let row = first_row + index as u32 * size;
                assert_eq!(construct(&mut heap, row), row);
                assert_eq!(words(&heap, row, words_per_row), expected);
                let data = 0x10000 + index as u32 * 0x100;
                populate(&mut heap, row, first, data, index as u32 + 2);
                populate(&mut heap, row, second, data + 0x40, index as u32 + 5);
            }
            assert_eq!(destroy(&mut heap, first_row, flags, &mut memory), BASE);
            let mut events = Vec::new();
            for index in (0..count).rev() {
                let data = 0x10000 + index as u32 * 0x100;
                let (second_rva, first_rva) = if size == 0x78 {
                    (0x62a6, 0x62ce)
                } else {
                    (0x6609, 0x6631)
                };
                events.extend([(data + 0x40, 0, second_rva), (data, 0, first_rva)]);
            }
            if flags & 1 != 0 {
                let rva = match (size, vector) {
                    (0x78, true) => 0x6228,
                    (0x78, false) => 0x6245,
                    (_, true) => 0x6598,
                    (_, false) => 0x65b5,
                };
                events.push((BASE, 0, rva));
                assert!(!heap.blocks.contains_key(&BASE));
            } else {
                for index in 0..count {
                    let row = first_row + index as u32 * size;
                    assert_eq!(words(&heap, row, words_per_row), expected);
                }
                assert_eq!(
                    heap.word(BASE + (prefix + count * words_per_row) as u32 * 4, 0),
                    GUARD
                );
            }
            assert_eq!(memory.events, events);
        }
        output.push_str(&format!(
            "row {size} constructed destroyed vector-flags=1,2,3\n"
        ));
    }
    output
}

#[test]
fn system_area_lifetimes_and_flags() {
    assert_eq!(lifetimes(), "row 120 constructed destroyed vector-flags=1,2,3\nrow 44 constructed destroyed vector-flags=1,2,3\n");
}

#[test]
fn primary_auxiliary_release_and_clear_order() {
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, vec![GUARD; 32]);
    construct_system_area_29900(&mut heap, BASE, IMAGE);
    populate(&mut heap, BASE, 0x50, 0x10000, 3);
    populate(&mut heap, BASE, 0x64, 0x10100, 5);
    heap.blocks.insert(0x10200, vec![0x12340000]);
    heap.set_word(BASE + 0x4c, 0x10200, 0);
    heap.set_word(BASE + 0x48, 0xdeadbeef, 0);
    let mut memory = Memory {
        observe: Some(BASE),
        ..Memory::default()
    };
    assert_eq!(
        clear_system_area_7590(&mut heap, BASE, IMAGE, &mut memory),
        IMAGE + 0x392a8
    );
    assert_eq!(memory.events, [(0x10200, 0x12340000, 0x759e)]);
    assert_eq!(memory.snapshots[0][0x4c / 4], 0x10200);
    assert_eq!(memory.snapshots[0][0x54 / 4], 3);
    assert_eq!(memory.snapshots[0][0x68 / 4], 5);
    assert_eq!(heap.word(BASE + 0x4c, 0), 0);
    assert_eq!(heap.word(BASE + 0x48, 0), 0);
    for (group, data, cap) in [(0x50, 0x10000, 19), (0x64, 0x10100, 21)] {
        assert_eq!(heap.word(BASE + group + 4, 0), 0);
        assert_eq!(heap.word(BASE + group + 8, 0), cap);
        assert_eq!(heap.word(BASE + group + 12, 0), data);
    }
    assert_eq!(
        destroy_system_area_6260(&mut heap, BASE, IMAGE, &mut memory),
        0xabcdef01
    );
    assert_eq!(
        memory.events,
        [
            (0x10200, 0x12340000, 0x759e),
            (0x10100, 0, 0x62a6),
            (0x10000, 0, 0x62ce),
        ]
    );
    assert_eq!(memory.snapshots[1][0x70 / 4], 0x10100);
    assert_eq!(memory.snapshots[1][0x5c / 4], 0x10000);
    assert_eq!(memory.snapshots[2][0x70 / 4], 0);
    assert_eq!(memory.snapshots[2][0x5c / 4], 0x10000);
    assert_eq!(words(&heap, BASE, 30), primary());
}

#[test]
fn auxiliary_can_change_later_owned_pointer() {
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, vec![GUARD; 30]);
    construct_system_area_29900(&mut heap, BASE, IMAGE);
    heap.blocks.insert(0x10000, vec![7]);
    heap.blocks.insert(0x10100, vec![0x1234]);
    heap.set_word(BASE + 0x4c, 0x10100, 0);
    let mut memory = Memory {
        change_on_release: Some((BASE + 0x70, 0x10000)),
        ..Memory::default()
    };
    assert_eq!(
        destroy_system_area_6260(&mut heap, BASE, IMAGE, &mut memory),
        0
    );
    assert_eq!(
        memory.events,
        [(0x10100, 0x1234, 0x759e), (0x10000, 0, 0x62a6)]
    );
    assert_eq!(words(&heap, BASE, 30), primary());
}

#[test]
#[ignore = "requires the x86 system-area oracle and GOG ArealMap.dll"]
fn system_area_lifetimes_match_original() {
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_AREAS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-areas.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let output = Command::new(exe)
        .arg(root.join("ArealMap.dll"))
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
        lifetimes()
    );
}
