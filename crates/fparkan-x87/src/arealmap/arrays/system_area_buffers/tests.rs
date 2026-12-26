use super::*;
use std::{collections::BTreeMap, path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x4000,
    seh: 0x8888_0000,
};
const SLOT: u32 = 0x1000;
const DESC: u32 = 0x3004;
const GUARD: u32 = 0xcac5_a171;
const DEFAULT: [u32; 4] = [0xfffffff0, u32::MAX, 0xffff, 0x6753c21c];

#[derive(Default)]
struct Memory {
    owned: BTreeMap<u32, u32>,
    events: Vec<(bool, u32, u32)>,
    allocations: u32,
    fail_next: bool,
    observe: Option<u32>,
    snapshots: Vec<[u32; 5]>,
    change_on_allocate: Option<(u32, u32)>,
    change_on_delete: Option<(u32, u32)>,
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
        if std::mem::take(&mut self.fail_next) {
            return 0;
        }
        self.allocations += 1;
        let address = 0x10000 + self.allocations * 0x1000;
        let block = address - 4;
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

fn setup() -> (Heap, Memory) {
    let mut heap = Heap::default();
    heap.blocks.insert(SLOT, vec![0]);
    heap.blocks
        .insert(DESC - 4, vec![GUARD, IMAGE + 0x392a8, 0, 0, 0, 16, GUARD]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks.insert(IMAGE + 0x3d264, vec![0]);
    heap.blocks.insert(IMAGE + 0x3d27c, vec![0]);
    let mut memory = Memory::default();
    memory.owned.insert(DESC, DESC - 4);
    (heap, memory)
}

fn check_guard(heap: &Heap, address: u32, bytes: u32) {
    assert_eq!(heap.word(address - 4, 0), GUARD);
    assert_eq!(heap.word(address + bytes, 0), GUARD);
}

fn scenarios() -> String {
    let (mut heap, mut memory) = setup();
    for count in [0, u32::MAX] {
        assert_eq!(
            allocate_system_area_buffer_4d10(&mut heap, SLOT, count, 0, CALL, &mut memory),
            Ok(0)
        );
        assert_eq!(heap.word(SLOT, 0), 0);
    }
    assert!(memory.events.is_empty());
    let base = allocate_system_area_buffer_4d10(&mut heap, SLOT, 2, 0, CALL, &mut memory).unwrap();
    assert_eq!(heap.word(SLOT, 0), base);
    for n in 0..2 {
        assert_eq!(words::<4>(&heap, base + n * 16), DEFAULT);
    }
    check_guard(&heap, base, 32);
    memory.delete(&mut heap, base, 0);
    heap.set_word(SLOT, 0, 0);

    let source = 0x2001;
    heap.blocks.insert(source - 1, vec![0; 10]);
    let pattern = [0xfff1u32, 0xffff, 8, 16, 0xfff2, 0xffff, 9, 17];
    for (i, value) in pattern.iter().enumerate() {
        heap.bytes_mut(source + i as u32 * 4, 0)[..4].copy_from_slice(&value.to_le_bytes());
    }
    let end =
        allocate_system_area_buffer_4d10(&mut heap, SLOT, 3, source, CALL, &mut memory).unwrap();
    let base = heap.word(SLOT, 0);
    assert_eq!(end, base + 48);
    for n in 0..3 {
        assert_eq!(words::<4>(&heap, base + n * 16), pattern[..4]);
    }
    check_guard(&heap, base, 48);
    memory.delete(&mut heap, base, 0);
    heap.set_word(SLOT, 0, 0);

    for size in [16u32, 1, 0, 0xfffffff0, 1] {
        let capacity = size.wrapping_add(16);
        assert_eq!(
            replace_system_area_buffer_4940(&mut heap, DESC, size, CALL, &mut memory),
            Ok(capacity)
        );
        let group = words::<5>(&heap, DESC);
        assert_eq!((group[1], group[2], group[4]), (size, capacity, 16));
        assert_eq!(group[3] == 0, capacity == 0);
        for n in 0..capacity {
            assert_eq!(words::<4>(&heap, group[3] + n * 16), DEFAULT);
        }
        if capacity != 0 {
            check_guard(&heap, group[3], capacity * 16);
        }
    }
    assert_eq!(
        delete_system_area_buffer_4280(&mut heap, DESC, 0, IMAGE, &mut memory),
        DESC
    );
    assert_eq!(words::<5>(&heap, DESC), [IMAGE + 0x392a8, 0, 0, 0, 16]);
    let second = 0x5004;
    heap.blocks
        .insert(second - 4, vec![GUARD, IMAGE + 0x39340, 0, 0, 0, 16, GUARD]);
    assert_eq!(
        replace_system_area_buffer_4940(&mut heap, second, 3, CALL, &mut memory),
        Ok(19)
    );
    assert_eq!(
        delete_system_area_buffer_6350(&mut heap, second, 0, IMAGE, &mut memory),
        second
    );
    assert_eq!(words::<5>(&heap, second), [IMAGE + 0x39340, 0, 0, 0, 16]);
    assert_eq!(heap.word(DESC - 4, 0), GUARD);
    assert_eq!(heap.word(DESC + 20, 0), GUARD);
    assert_eq!(heap.word(second - 4, 0), GUARD);
    assert_eq!(heap.word(second + 20, 0), GUARD);
    assert_eq!(memory.owned.len(), 1);
    "4d10 default/copy/empty, 4940 grow and replace, 4280/6350 release\n".into()
}

#[test]
fn raw_and_descriptor_scenarios() {
    assert_eq!(
        scenarios(),
        "4d10 default/copy/empty, 4940 grow and replace, 4280/6350 release\n"
    );
}

#[test]
fn replacement_observes_step_after_callbacks() {
    let (mut heap, mut memory) = setup();
    heap.set_word(DESC + 4, 2, 0);
    heap.set_word(DESC + 8, 4, 0);
    let old = memory.allocate(&mut heap, 64, 0);
    heap.set_word(DESC + 12, old, 0);
    memory.events.clear();
    memory.observe = Some(DESC);
    memory.change_on_delete = Some((DESC + 16, 7));
    memory.change_on_allocate = Some((DESC + 16, 9));
    assert_eq!(
        replace_system_area_buffer_4940(&mut heap, DESC, 2, CALL, &mut memory),
        Ok(11)
    );
    assert_eq!(memory.events, [(false, old, 0x4952), (true, 144, 0x4d55)]);
    assert_eq!(memory.snapshots[0], [IMAGE + 0x392a8, 2, 4, old, 16]);
    assert_eq!(memory.snapshots[1], [IMAGE + 0x392a8, 0, 0, 0, 7]);
    let descriptor = words::<5>(&heap, DESC);
    assert_eq!((descriptor[1], descriptor[2], descriptor[4]), (2, 11, 9));
    for n in 0..9 {
        assert_eq!(words::<4>(&heap, descriptor[3] + n * 16), DEFAULT);
    }
    check_guard(&heap, descriptor[3], 9 * 16);
}

#[test]
fn both_deleting_descriptors_clear_before_optional_self_delete() {
    for (table, entry) in [(0x392a8, 0x4280), (0x39340, 0x6350)] {
        for flags in [0, 1, 2, 3, 0x100, 0x101] {
            let (mut heap, mut memory) = setup();
            let data = memory.allocate(&mut heap, 32, 0);
            heap.set_word(DESC, IMAGE + 0x392a8, 0);
            heap.set_word(DESC + 4, 2, 0);
            heap.set_word(DESC + 8, 8, 0);
            heap.set_word(DESC + 12, data, 0);
            memory.events.clear();
            memory.observe = Some(DESC);
            let result = if entry == 0x4280 {
                delete_system_area_buffer_4280(&mut heap, DESC, flags, IMAGE, &mut memory)
            } else {
                delete_system_area_buffer_6350(&mut heap, DESC, flags, IMAGE, &mut memory)
            };
            assert_eq!(result, DESC);
            assert_eq!(memory.snapshots[0], [IMAGE + table, 2, 8, data, 16]);
            assert_eq!(memory.events[0], (false, data, entry + 0x11));
            if flags & 1 != 0 {
                assert_eq!(memory.snapshots[1], [IMAGE + table, 0, 0, 0, 16]);
                assert_eq!(memory.events[1], (false, DESC, entry + 0x37));
                assert!(!heap.blocks.contains_key(&(DESC - 4)));
            } else {
                assert_eq!(memory.events.len(), 1);
                assert_eq!(words::<5>(&heap, DESC), [IMAGE + table, 0, 0, 0, 16]);
                assert_eq!(heap.word(DESC - 4, 0), GUARD);
                assert_eq!(heap.word(DESC + 20, 0), GUARD);
            }
        }
    }
}

#[test]
fn signed_counts_and_checked_allocation_failures() {
    let (mut heap, mut memory) = setup();
    for count in [0, u32::MAX, 0x80000000] {
        assert_eq!(
            allocate_system_area_buffer_4d10(&mut heap, SLOT, count, 0xdeadbeef, CALL, &mut memory),
            Ok(0)
        );
    }
    heap.set_word(SLOT, 1, 0);
    let error =
        allocate_system_area_buffer_4d10(&mut heap, SLOT, 0, 0, CALL, &mut memory).unwrap_err();
    assert_eq!(
        error,
        [
            0xe06d7363,
            1,
            3,
            0x19930520,
            CALL.exception,
            IMAGE + 0x3a53c
        ]
    );
    assert_eq!(heap.word(CALL.exception + 4, 0), 9);
    assert_eq!(heap.word(SLOT, 0), 1);
    assert!(memory.events.is_empty());

    heap.set_word(SLOT, 0, 0);
    memory.fail_next = true;
    assert!(
        allocate_system_area_buffer_4d10(&mut heap, SLOT, 0x10000000, 0, CALL, &mut memory)
            .is_err()
    );
    assert_eq!(memory.events, [(true, 0, 0x4d55)]);
    assert_eq!(heap.word(SLOT, 0), 0);
    assert_eq!(heap.word(CALL.exception + 4, 0), 8);

    memory.events.clear();
    let old = memory.allocate(&mut heap, 16, 0);
    heap.set_word(DESC + 4, 1, 0);
    heap.set_word(DESC + 8, 1, 0);
    heap.set_word(DESC + 12, old, 0);
    memory.events.clear();
    memory.fail_next = true;
    assert!(replace_system_area_buffer_4940(&mut heap, DESC, 4, CALL, &mut memory).is_err());
    assert_eq!(memory.events, [(false, old, 0x4952), (true, 320, 0x4d55)]);
    assert_eq!(words::<5>(&heap, DESC), [IMAGE + 0x392a8, 0, 0, 0, 16]);
    assert_eq!(heap.word(CALL.exception + 4, 0), 8);
}

#[test]
fn source_alias_copies_one_dword_at_a_time() {
    let (mut heap, mut memory) = setup();
    let base = 0x11000;
    let mut expected: Vec<u8> = DEFAULT
        .into_iter()
        .cycle()
        .take(8)
        .flat_map(u32::to_le_bytes)
        .collect();
    for destination in (0..32).step_by(4) {
        let source = 1 + destination % 16;
        let value: [u8; 4] = expected[source..source + 4].try_into().unwrap();
        expected[destination..destination + 4].copy_from_slice(&value);
    }
    assert_eq!(
        allocate_system_area_buffer_4d10(&mut heap, SLOT, 2, base + 1, CALL, &mut memory),
        Ok(base + 32)
    );
    assert_eq!(&heap.bytes(base, 0)[..32], expected);
    check_guard(&heap, base, 32);
}

#[test]
#[ignore = "requires the x86 system-area-buffer oracle and GOG ArealMap.dll"]
fn system_area_buffers_match_original() {
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_AREA_BUFFERS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-area-buffers.exe")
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
        scenarios()
    );
}
