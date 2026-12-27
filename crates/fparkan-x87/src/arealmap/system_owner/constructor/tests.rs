use super::*;
use crate::arealmap::arrays::player_rows::PlayerRowMemory;
use crate::arealmap::system_owner::destructor::delete_system_24cd0;
use crate::arealmap::system_resource::SystemResourceHost;
use crate::X87Stack;

mod faults;

const IMAGE: u32 = 0x1000_0000;
const OWNER: u32 = 0x4000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0,
    seh: 0,
};

struct Memory {
    next: u32,
    allocations: Vec<(u32, u32)>,
    deletions: Vec<(u32, u32)>,
}

impl PlayerRowMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        let address = self.next;
        self.next += (bytes + 15) & !15;
        self.next += 16;
        assert!(heap
            .blocks
            .insert(address, vec![0xcccc_cccc; bytes.div_ceil(4) as usize])
            .is_none());
        self.allocations.push((rva, bytes));
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32) -> u32 {
        assert!(
            heap.blocks.remove(&address).is_some(),
            "delete {address:#x} at {rva:#x}"
        );
        self.deletions.push((rva, address));
        0
    }
}

impl SystemAreaMemory for Memory {
    fn release_aux(&mut self, _: &mut Heap, _: u32, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
}

impl SystemResourceHost for Memory {
    fn open_map(&mut self, _: &mut Heap, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn find_type(&mut self, _: &mut Heap, _: u32, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn data(&mut self, _: &mut Heap, _: u32, _: u32, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn directory(&mut self, _: &mut Heap, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn malloc_payload(&mut self, _: &mut Heap, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn free_payload(&mut self, _: &mut Heap, _: u32, _: u32) {
        unreachable!()
    }
    fn copy_entry(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> u32 {
        unreachable!()
    }
    fn close_map(&mut self, _: &mut Heap, _: u32, _: u32, _: u32) {
        unreachable!()
    }
    fn release_configuration(&mut self, _: &mut Heap, _: u32, _: u32, _: u32) {
        unreachable!()
    }
    fn log_stream(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn log_string(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32, _: u32, _: u32) {
        unreachable!()
    }
    fn process_error(&mut self, _: &mut Heap, _: u32, _: u32) {
        unreachable!()
    }
}

fn setup() -> (Heap, Memory) {
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER, vec![0xcccc_cccc; 0x2ac / 4]);
    heap.set_word(OWNER + 0x1c, 0, 0);
    heap.set_word(OWNER + 0x20, 0, 0);
    heap.blocks.insert(IMAGE + 0x42d88, vec![0; 3]);
    (
        heap,
        Memory {
            next: 0x10_0000,
            allocations: Vec::new(),
            deletions: Vec::new(),
        },
    )
}

#[test]
fn owner_arrays_construct_and_destroy_in_native_order() {
    let (mut heap, mut memory) = setup();
    let result = construct_system_1cfb0(
        &mut heap,
        OWNER,
        0x1234,
        CALL,
        &mut memory,
        || 0x81,
        |heap, memory| {
            assert_eq!(heap.word(OWNER, 0), IMAGE + 0x39810);
            assert_eq!(heap.word(IMAGE + 0x42d8c, 0), 1);
            assert_eq!(
                (memory.allocations.len(), memory.deletions.len()),
                (182, 14)
            );
            Ok(())
        },
    );
    assert_eq!(result, Ok(OWNER));
    assert_eq!(heap.word(OWNER + 0xc, 0), 0x1234);
    assert_eq!(heap.word(OWNER + 0x15c, 0), 0xcfff_fffc);
    assert_eq!(heap.word(OWNER + 0x160, 0), 0xcfff_fffc);
    assert_eq!(heap.word(OWNER + 0x1c8, 0), 0xcccc_cccc);
    assert_eq!(heap.word(OWNER + 0x208, 0), 0x0100_0000);
    for (offset, capacity) in [
        (0x16c, 65),
        (0x180, 65),
        (0x258, 17),
        (0x26c, 17),
        (0x284, 17),
        (0x298, 17),
    ] {
        let group = OWNER + offset;
        assert_eq!(heap.word(group + 4, 0), 1);
        assert_eq!(heap.word(group + 8, 0), capacity);
        assert_eq!(heap.word(group + 16, 0), capacity - 1);
    }
    for offset in [0x168, 0x254, 0x280] {
        let rows = heap.word(OWNER + offset + 0x10, 0);
        for (index, expected) in [1, u32::MAX, u32::MAX, u32::MAX].into_iter().enumerate() {
            assert_eq!(heap.word(rows + index as u32 * 4, 0), expected);
        }
    }
    let prior_deletions = memory.deletions.len();
    assert_eq!(
        delete_system_24cd0(&mut heap, OWNER, 0, CALL, &mut memory),
        OWNER
    );
    assert_eq!(heap.word(IMAGE + 0x42d8c, 0), 0);
    assert!(heap.mapped(OWNER));
    assert_eq!(
        heap.blocks.len(),
        2,
        "only owner and global counters remain"
    );
    assert_eq!(memory.deletions[prior_deletions].0, 0x2943f);
}

const GROUPS: [u32; 8] = [0x16c, 0x180, 0x1d0, 0x1e4, 0x258, 0x26c, 0x284, 0x298];

fn owner_words(heap: &Heap, live: bool) -> Vec<u32> {
    (0..0x2ac)
        .step_by(4)
        .map(|offset| {
            let value = heap.word(OWNER + offset, 0);
            if live && value != 0 {
                if let Some(group) = GROUPS.into_iter().find(|group| offset == group + 12) {
                    return 0x8000_0000 | group;
                }
            }
            value
        })
        .collect()
}

fn parse_words(line: &str) -> Vec<u32> {
    line.split_whitespace()
        .skip(1)
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect()
}

#[test]
#[ignore = "requires the GOG installation and the x86 arealmap-system-owner oracle"]
fn owner_snapshots_match_native_constructor_and_destructor() {
    use std::{path::PathBuf, process::Command};
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_OWNER_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/tmp/arealmap-system-owner.exe")
        });
    let output = Command::new(oracle)
        .current_dir(&root)
        .arg(root.join("ArealMap.dll"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("FP-"))
        .collect();
    assert_eq!(lines.len(), 11);

    let (mut heap, mut memory) = setup();
    let counters = |heap: &Heap| -> Vec<u32> {
        (0..3)
            .map(|i| heap.word(IMAGE + 0x42d88 + i * 4, 0))
            .collect()
    };
    let mut actual_counters = counters(&heap);
    construct_system_1cfb0(
        &mut heap,
        OWNER,
        0x1234,
        CALL,
        &mut memory,
        || 0,
        |_, _| Ok(()),
    )
    .unwrap();
    actual_counters.extend(counters(&heap));
    let expected = parse_words(lines[0]);
    let actual = owner_words(&heap, true);
    for (index, (&actual, &expected)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(actual, expected, "constructed owner +{:#x}", index * 4);
    }
    assert_eq!(expected.len(), actual.len());
    for (index, group) in GROUPS.into_iter().enumerate() {
        let expected = parse_words(lines[index + 1]);
        assert_eq!(expected[0], group);
        let actual: Vec<_> = (0..5)
            .map(|word| {
                let value = heap.word(OWNER + group + word * 4, 0);
                if word == 3 && value != 0 {
                    0x8000_0000 | group
                } else {
                    value
                }
            })
            .collect();
        assert_eq!(actual, expected[1..], "constructed group {group:#x}");
    }
    delete_system_24cd0(&mut heap, OWNER, 0, CALL, &mut memory);
    actual_counters.extend(counters(&heap));
    let expected = parse_words(lines[9]);
    let actual = owner_words(&heap, false);
    for (index, (&actual, &expected)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(actual, expected, "destroyed owner +{:#x}", index * 4);
    }
    assert_eq!(expected.len(), actual.len());
    assert_eq!(actual_counters, parse_words(lines[10]), "owner counters");
}
