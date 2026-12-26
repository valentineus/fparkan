use super::super::player_rows::PlayerRowMemory;
use super::*;
use std::{collections::BTreeMap, path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x4000,
    seh: 0x8888_0000,
};
const SLOT: u32 = 0x1000;
const GROUP: u32 = 0x3004;
const SOURCE: u32 = 0x6004;
const GUARD: u32 = 0xcac5_a171;

#[derive(Default)]
struct Memory {
    next: u32,
    owned: BTreeMap<u32, u32>,
    events: Vec<(bool, u32, u32)>,
    fail_next: bool,
    fail_rva: Option<u32>,
    change_on_allocate: Option<(u32, u32)>,
    change_on_delete: Option<(u32, u32)>,
    observe: Option<u32>,
    snapshots: Vec<[u32; 5]>,
}

fn words<const N: usize>(heap: &Heap, address: u32) -> [u32; N] {
    std::array::from_fn(|n| heap.word(address + n as u32 * 4, 0))
}

impl Memory {
    fn observe(&mut self, heap: &Heap) {
        if let Some(address) = self.observe {
            self.snapshots.push(words(heap, address));
        }
    }

    fn change(heap: &mut Heap, change: Option<(u32, u32)>) {
        if let Some((address, value)) = change {
            heap.set_word(address, value, 0);
        }
    }
}

impl PlayerRowMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        self.observe(heap);
        self.events.push((true, bytes, rva));
        Self::change(heap, self.change_on_allocate.take());
        if std::mem::take(&mut self.fail_next) || self.fail_rva == Some(rva) {
            self.fail_rva = None;
            return 0;
        }
        let address = 0x10000 + self.next;
        let block = address - 4;
        self.next += ((bytes + 3) & !3) + 0x100;
        assert!(heap
            .blocks
            .insert(block, vec![GUARD; 2 + bytes.div_ceil(4) as usize])
            .is_none());
        assert!(self.owned.insert(address, block).is_none());
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32) -> u32 {
        self.observe(heap);
        self.events.push((false, address, rva));
        let block = self.owned.remove(&address).expect("owned allocation");
        assert!(heap.blocks.remove(&block).is_some());
        Self::change(heap, self.change_on_delete.take());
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
        assert_eq!(flags, 1);
        assert_eq!(heap.word(address, 0), table);
        self.delete(heap, address, rva)
    }
}

fn setup() -> (Heap, Memory) {
    let mut heap = Heap::default();
    heap.blocks.insert(SLOT, vec![0]);
    heap.blocks
        .insert(GROUP - 4, vec![GUARD, IMAGE + 0x39994, 0, 0, 0, 16, GUARD]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks.insert(IMAGE + 0x3d264, vec![0]);
    heap.blocks.insert(IMAGE + 0x3d27c, vec![0]);
    (heap, Memory::default())
}

fn allocate(
    primary: bool,
    heap: &mut Heap,
    slot: u32,
    count: u32,
    source: u32,
    memory: &mut Memory,
) -> Result<u32, [u32; 6]> {
    if primary {
        allocate_primary_system_areas_29790(heap, slot, count, source, CALL, memory)
    } else {
        allocate_secondary_system_areas_29d60(heap, slot, count, source, CALL, memory)
    }
}

fn delete_rows_with_flags(
    primary: bool,
    heap: &mut Heap,
    rows: u32,
    flags: u32,
    memory: &mut Memory,
) -> u32 {
    if primary {
        delete_system_areas_6200(heap, rows, flags, IMAGE, memory)
    } else {
        delete_system_areas_6570(heap, rows, flags, IMAGE, memory)
    }
}

fn resize(
    primary: bool,
    heap: &mut Heap,
    group: u32,
    size: u32,
    memory: &mut Memory,
) -> Result<u32, [u32; 6]> {
    if primary {
        resize_primary_system_areas_27210(heap, group, size, CALL, memory)
    } else {
        resize_secondary_system_areas_275d0(heap, group, size, CALL, memory)
    }
}

fn delete_group_with_flags(
    primary: bool,
    heap: &mut Heap,
    group: u32,
    flags: u32,
    memory: &mut Memory,
) -> u32 {
    if primary {
        delete_primary_system_area_group_25630(heap, group, flags, CALL, memory)
    } else {
        delete_secondary_system_area_group_25680(heap, group, flags, CALL, memory)
    }
}

fn construct(primary: bool, heap: &mut Heap, row: u32) -> u32 {
    if primary {
        construct_system_area_29900(heap, row, IMAGE)
    } else {
        construct_system_area_29eb0(heap, row, IMAGE)
    }
}

fn stride(primary: bool) -> u32 {
    if primary {
        0x78
    } else {
        0x2c
    }
}

fn offsets(primary: bool) -> [u32; 2] {
    if primary {
        [0x50, 0x64]
    } else {
        [4, 0x18]
    }
}

fn check_guard(heap: &Heap, base: u32, bytes: u32) {
    assert_eq!(heap.word(base - 4, 0), GUARD);
    assert_eq!(heap.word(base + bytes, 0), GUARD);
}

fn array_scenario(primary: bool) {
    let (mut heap, mut memory) = setup();
    let stride = stride(primary);
    for count in [0, u32::MAX] {
        assert_eq!(
            allocate(primary, &mut heap, SLOT, count, 0, &mut memory),
            Ok(CALL.seh)
        );
        assert_eq!(heap.word(SLOT, 0), 0);
    }
    assert!(memory.events.is_empty());
    assert_eq!(allocate(primary, &mut heap, SLOT, 2, 0, &mut memory), Ok(2));
    let rows = heap.word(SLOT, 0);
    assert_eq!(heap.word(rows - 4, 0), 2);
    check_guard(&heap, rows - 4, 4 + 2 * stride);
    for n in 0..2 {
        assert_eq!(
            heap.word(rows + n * stride, 0),
            IMAGE + if primary { 0x39358 } else { 0x39378 }
        );
    }
    assert_eq!(
        delete_rows_with_flags(primary, &mut heap, rows, 3, &mut memory),
        rows - 4
    );
    heap.set_word(SLOT, 0, 0);

    heap.blocks
        .insert(SOURCE - 4, vec![GUARD; (2 * stride / 4 + 2) as usize]);
    for index in 0..2 {
        let row = SOURCE + index * stride;
        assert_eq!(construct(primary, &mut heap, row), row);
        if primary {
            heap.set_word(row + 0x14, 0x41a00000 + index, 0);
        }
        for (group_index, offset) in offsets(primary).into_iter().enumerate() {
            let group = row + offset;
            heap.set_word(group + 16, 7 + group_index as u32 + index, 0);
            let count = index + 1 + group_index as u32;
            let table = heap.word(group, 0);
            assert_eq!(
                set_size(&mut heap, group, count, table, CALL, &mut memory),
                Ok(count + 7 + group_index as u32 + index)
            );
            let data = heap.word(group + 12, 0);
            let words = count * if primary && group_index == 0 { 4 } else { 1 };
            for n in 0..words {
                heap.set_word(
                    data + n * 4,
                    (index + 1) * 10000 + group_index as u32 * 100 + n,
                    0,
                );
            }
        }
    }
    assert_eq!(
        allocate(primary, &mut heap, SLOT, 3, SOURCE, &mut memory),
        Ok(0)
    );
    let copies = heap.word(SLOT, 0);
    assert_eq!(heap.word(copies - 4, 0), 3);
    check_guard(&heap, copies - 4, 4 + 3 * stride);
    for index in 0..3 {
        let row = copies + index * stride;
        if primary {
            for offset in (4..=0x4c).step_by(4) {
                assert_eq!(heap.word(row + offset, 0), heap.word(SOURCE + offset, 0));
            }
        }
        for (group_index, offset) in offsets(primary).into_iter().enumerate() {
            let group = row + offset;
            let original = SOURCE + offset;
            let actual = words::<5>(&heap, group);
            let expected = words::<5>(&heap, original);
            assert_eq!(
                (actual[0], actual[1], actual[2], actual[4]),
                (expected[0], expected[1], expected[2], expected[4])
            );
            assert_ne!(actual[3], expected[3]);
            let count = expected[1] * if primary && group_index == 0 { 4 } else { 1 };
            for n in 0..count {
                assert_eq!(
                    heap.word(actual[3] + n * 4, 0),
                    heap.word(expected[3] + n * 4, 0)
                );
            }
            check_guard(
                &heap,
                actual[3],
                actual[2] * if primary && group_index == 0 { 16 } else { 4 },
            );
        }
    }
    assert_eq!(
        delete_rows_with_flags(primary, &mut heap, copies, 3, &mut memory),
        copies - 4
    );
    for index in 0..2 {
        let row = SOURCE + index * stride;
        assert_eq!(
            delete_rows_with_flags(primary, &mut heap, row, 0, &mut memory),
            row
        );
    }
    assert_eq!(heap.word(SOURCE - 4, 0), GUARD);
    assert_eq!(heap.word(SOURCE + 2 * stride, 0), GUARD);
    assert!(memory.owned.is_empty());
}

fn group_scenario() -> String {
    let mut output = String::new();
    for primary in [true, false] {
        array_scenario(primary);
        let (mut heap, mut memory) = setup();
        if !primary {
            heap.set_word(GROUP, IMAGE + 0x3997c, 0);
        }
        for size in [0, 343, 378, 900, 1154, 4990, 1024, 652, 0] {
            let capacity = size + 16;
            assert_eq!(
                resize(primary, &mut heap, GROUP, size, &mut memory),
                Ok(capacity)
            );
            let group = words::<5>(&heap, GROUP);
            assert_eq!((group[1], group[2], group[4]), (size, capacity, 16));
            assert_eq!(heap.word(group[3] - 4, 0), capacity);
            check_guard(&heap, group[3] - 4, 4 + capacity * stride(primary));
            for n in 0..capacity {
                let row = group[3] + n * stride(primary);
                assert_eq!(
                    heap.word(row, 0),
                    IMAGE + if primary { 0x39358 } else { 0x39378 }
                );
                assert_eq!(heap.word(row + if primary { 0x4c } else { 0x10 }, 0), 0);
            }
        }
        assert_eq!(
            delete_group_with_flags(primary, &mut heap, GROUP, 0, &mut memory),
            GROUP
        );
        assert_eq!(
            words::<5>(&heap, GROUP),
            [IMAGE + if primary { 0x39994 } else { 0x3997c }, 0, 0, 0, 16]
        );
        assert_eq!(heap.word(GROUP - 4, 0), GUARD);
        assert_eq!(heap.word(GROUP + 20, 0), GUARD);
        assert!(memory.owned.is_empty());
    }
    output.push_str("29790 stride=78 empty=seh constructed=2 copied=0 repeat_first=3\n");
    output.push_str("29d60 stride=2c empty=seh constructed=2 copied=0 repeat_first=3\n");
    for size in [0, 343, 378, 900, 1154, 4990, 1024, 652, 0] {
        output.push_str(&format!(
            "system size={size} capacities={0},{0}\n",
            size + 16
        ));
    }
    output.push_str("system rows and owner released\n");
    output
}

#[test]
fn system_area_groups_match_portable_scenarios() {
    let output = group_scenario();
    assert!(output.starts_with("29790 stride=78 empty=seh constructed=2 copied=0 repeat_first=3\n"));
    assert!(output.ends_with("system rows and owner released\n"));
}

#[test]
fn signed_counts_and_allocation_failures() {
    for primary in [true, false] {
        let (mut heap, mut memory) = setup();
        for count in [0, u32::MAX, 0x80000000] {
            assert_eq!(
                allocate(primary, &mut heap, SLOT, count, 0xdeadbeef, &mut memory),
                Ok(CALL.seh)
            );
        }
        heap.set_word(SLOT, 1, 0);
        assert!(allocate(primary, &mut heap, SLOT, 0, 0, &mut memory).is_err());
        assert_eq!(heap.word(CALL.exception + 4, 0), 9);
        assert_eq!(heap.word(SLOT, 0), 1);
        assert!(memory.events.is_empty());
        heap.set_word(SLOT, 0, 0);
        memory.fail_next = true;
        assert!(allocate(primary, &mut heap, SLOT, 0x10000000, 0, &mut memory).is_err());
        assert_eq!(heap.word(CALL.exception + 4, 0), 8);
        assert_eq!(heap.word(SLOT, 0), 0);
        let stride = stride(primary);
        assert_eq!(
            memory.events,
            [(
                true,
                0x10000000u32.wrapping_mul(stride).wrapping_add(4),
                if primary { 0x297ed } else { 0x29dbd }
            )]
        );

        if !primary {
            heap.set_word(GROUP, IMAGE + 0x3997c, 0);
        }
        assert_eq!(resize(primary, &mut heap, GROUP, 1, &mut memory), Ok(17));
        memory.events.clear();
        memory.fail_next = true;
        assert!(resize(primary, &mut heap, GROUP, 2, &mut memory).is_err());
        assert_eq!(heap.word(CALL.exception + 4, 0), 8);
        assert_eq!(
            words::<5>(&heap, GROUP),
            [IMAGE + if primary { 0x39994 } else { 0x3997c }, 0, 0, 0, 16]
        );
        assert_eq!(memory.events.len(), 2);
        assert_eq!(
            memory.events[1],
            (
                true,
                18 * stride + 4,
                if primary { 0x297ed } else { 0x29dbd }
            )
        );
        assert!(memory.owned.is_empty());
    }
}

#[test]
fn resize_reloads_step_and_deletes_the_old_vector_first() {
    for primary in [true, false] {
        let (mut heap, mut memory) = setup();
        if !primary {
            heap.set_word(GROUP, IMAGE + 0x3997c, 0);
        }
        assert_eq!(resize(primary, &mut heap, GROUP, 1, &mut memory), Ok(17));
        let old = heap.word(GROUP + 12, 0);
        memory.events.clear();
        memory.observe = Some(GROUP);
        memory.change_on_delete = Some((GROUP + 16, 7));
        memory.change_on_allocate = Some((GROUP + 16, 9));
        assert_eq!(resize(primary, &mut heap, GROUP, 2, &mut memory), Ok(9));
        let table = IMAGE + if primary { 0x39994 } else { 0x3997c };
        assert_eq!(memory.snapshots[0], [table, 1, 17, old, 16]);
        assert_eq!(memory.snapshots[1], [table, 0, 0, 0, 7]);
        assert_eq!(
            memory.events[1],
            (
                true,
                9 * stride(primary) + 4,
                if primary { 0x297ed } else { 0x29dbd }
            )
        );
        let group = words::<5>(&heap, GROUP);
        assert_eq!((group[1], group[2], group[4]), (2, 11, 9));
        assert_eq!(heap.word(group[3] - 4, 0), 9);
        assert_eq!(
            delete_group_with_flags(primary, &mut heap, GROUP, 0, &mut memory),
            GROUP
        );
        assert!(memory.owned.is_empty());
    }
}

#[test]
fn both_group_destructors_release_owned_descriptor_after_clearing() {
    for primary in [true, false] {
        for flags in [0, 1, 2, 3, 0x100, 0x101] {
            let (mut heap, mut memory) = setup();
            let group = memory.allocate(&mut heap, 20, 0);
            let table = IMAGE + if primary { 0x39994 } else { 0x3997c };
            for (n, value) in [table, 0, 0, 0, 16].into_iter().enumerate() {
                heap.set_word(group + n as u32 * 4, value, 0);
            }
            assert_eq!(resize(primary, &mut heap, group, 1, &mut memory), Ok(17));
            let old = heap.word(group + 12, 0);
            memory.events.clear();
            memory.observe = Some(group);
            assert_eq!(
                delete_group_with_flags(primary, &mut heap, group, flags, &mut memory),
                group
            );
            let entry = if primary { 0x25630 } else { 0x25680 };
            assert_eq!(memory.snapshots[0], [table, 1, 17, old, 16]);
            assert_eq!(
                memory.events[0],
                (false, old - 4, if primary { 0x6228 } else { 0x6598 })
            );
            if flags & 1 != 0 {
                assert_eq!(memory.snapshots[1], [table, 0, 0, 0, 16]);
                assert_eq!(memory.events[1], (false, group, entry + 0x34));
                assert!(!heap.mapped(group));
            } else {
                assert_eq!(memory.events.len(), 1);
                assert_eq!(words::<5>(&heap, group), [table, 0, 0, 0, 16]);
                check_guard(&heap, group, 20);
                memory.observe = None;
                memory.delete(&mut heap, group, 0);
            }
            assert!(memory.owned.is_empty());
        }
    }
}

#[test]
fn copied_empty_and_negative_group_sizes_do_not_read_data() {
    for primary in [true, false] {
        let (mut heap, mut memory) = setup();
        heap.blocks
            .insert(SOURCE - 4, vec![GUARD; (stride(primary) / 4 + 2) as usize]);
        construct(primary, &mut heap, SOURCE);
        for (index, offset) in offsets(primary).into_iter().enumerate() {
            heap.set_word(
                SOURCE + offset + 4,
                if index == 0 { u32::MAX } else { 0 },
                0,
            );
            heap.set_word(SOURCE + offset + 16, 7 + index as u32, 0);
        }
        assert_eq!(
            allocate(primary, &mut heap, SLOT, 2, SOURCE, &mut memory),
            Ok(0)
        );
        let rows = heap.word(SLOT, 0);
        for n in 0..2 {
            let row = rows + n * stride(primary);
            for (index, offset) in offsets(primary).into_iter().enumerate() {
                let group = words::<5>(&heap, row + offset);
                assert_eq!(
                    (group[1], group[2], group[3], group[4]),
                    (
                        if index == 0 { u32::MAX } else { 0 },
                        0,
                        0,
                        7 + index as u32
                    )
                );
            }
        }
        assert_eq!(memory.events.len(), 1);
        delete_rows_with_flags(primary, &mut heap, rows, 3, &mut memory);
        delete_rows_with_flags(primary, &mut heap, SOURCE, 0, &mut memory);
        assert!(memory.owned.is_empty());
    }
}

#[test]
fn copy_failure_leaves_the_published_vector_for_the_caller() {
    for primary in [true, false] {
        let (mut heap, mut memory) = setup();
        heap.blocks
            .insert(SOURCE - 4, vec![GUARD; (stride(primary) / 4 + 2) as usize]);
        construct(primary, &mut heap, SOURCE);
        let offset = offsets(primary)[0];
        heap.set_word(SOURCE + offset + 4, 1, 0);
        memory.fail_rva = Some(if primary { 0x4d55 } else { 0x433d });
        assert!(allocate(primary, &mut heap, SLOT, 2, SOURCE, &mut memory).is_err());
        assert_eq!(heap.word(CALL.exception + 4, 0), 8);
        let rows = heap.word(SLOT, 0);
        assert_ne!(rows, 0);
        assert_eq!(heap.word(rows - 4, 0), 2);
        assert_eq!(
            heap.word(rows + stride(primary), 0),
            IMAGE + if primary { 0x39358 } else { 0x39378 }
        );
        assert_eq!(words::<5>(&heap, rows + offset)[1..], [0, 0, 0, 16]);
        assert_eq!(memory.events.len(), 2);
        assert!(memory.events.iter().all(|event| event.0));
        delete_rows_with_flags(primary, &mut heap, rows, 3, &mut memory);
        delete_rows_with_flags(primary, &mut heap, SOURCE, 0, &mut memory);
        assert!(memory.owned.is_empty());
    }
}

#[test]
#[ignore = "requires the x86 system-area-group oracle and GOG ArealMap.dll"]
fn system_area_groups_match_original() {
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_AREA_GROUPS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-area-groups.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let output = Command::new(exe)
        .current_dir(&root)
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
        group_scenario()
    );
}
