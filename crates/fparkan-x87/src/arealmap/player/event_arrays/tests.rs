use super::*;
use crate::arealmap::player::{
    create_player_owner_145c0, delete_player_owner_2000, PlayerOwnerMemory,
};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x4000,
    seh: 0x8888_0000,
};
const SLOT: u32 = 0x1000;
const GROUP: u32 = 0x2000;
const RAW: u32 = 0x3000;

#[derive(Default)]
struct Memory {
    next: u32,
    fail: Option<u32>,
    blocks: BTreeSet<u32>,
    deletes: Vec<(u32, u32)>,
}

impl PlayerRowMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, _: u32) -> u32 {
        self.next += 1;
        if self.fail == Some(self.next) {
            return 0;
        }
        let address = 0x0200_0000 + self.next * 0x10000;
        assert!(self.blocks.insert(address));
        heap.blocks.insert(
            address,
            vec![0xcccc_cccc; bytes.div_ceil(4).max(1) as usize],
        );
        address
    }
    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32) -> u32 {
        assert!(
            self.blocks.remove(&address),
            "delete {address:#x} at {rva:#x}"
        );
        assert!(heap.blocks.remove(&address).is_some());
        self.deletes.push((address, rva));
        1
    }
}

impl PlayerOwnerMemory for Memory {}

fn setup() -> (Heap, Memory) {
    let mut heap = Heap::default();
    for (address, words) in [
        (SLOT, 1),
        (GROUP, 5),
        (RAW, 10),
        (CALL.exception, 66),
        (IMAGE + 0x3d264, 1),
        (IMAGE + 0x3d27c, 1),
    ] {
        heap.blocks.insert(address, vec![0; words]);
    }
    heap.blocks.insert(IMAGE + 0x42d7c, vec![10, 2, 2]);
    (heap, Memory::default())
}

fn words<const N: usize>(heap: &Heap, address: u32) -> [u32; N] {
    std::array::from_fn(|i| heap.word(address + i as u32 * 4, 0))
}

fn scenarios() -> String {
    let (mut heap, mut memory) = setup();
    assert_eq!(
        build_event_rows_2950(&mut heap, SLOT, 2, 0, CALL, &mut memory),
        Ok(2)
    );
    let first = heap.word(SLOT, 0);
    let second = first + 0x54;
    for (row, seed, sizes, steps) in [
        (first, 0x1111_0000, [1, 2], [2, 3]),
        (second, 0x2222_0000, [2, 1], [4, 5]),
    ] {
        for i in 0..10 {
            heap.set_word(row + 4 + i * 4, seed + i, 0);
        }
        for (i, offset) in [0x2c, 0x40].into_iter().enumerate() {
            let group = row + offset;
            heap.set_word(group + 0x10, steps[i], 0);
            assert_eq!(
                set_event_size(
                    &mut heap,
                    group,
                    sizes[i],
                    if i == 0 { 0x3920c } else { 0x391f4 },
                    CALL,
                    &mut memory
                ),
                Ok(sizes[i] + steps[i])
            );
            let data = heap.word(group + 0xc, 0);
            for j in 0..sizes[i] * 10 {
                heap.set_word(data + j * 4, seed + 0x100 + j, 0);
            }
        }
    }
    let dest_slot = memory.allocate(&mut heap, 4, 0);
    heap.set_word(dest_slot, 0, 0);
    let eax = build_event_rows_2950(&mut heap, dest_slot, 3, first, CALL, &mut memory).unwrap();
    let dest = heap.word(dest_slot, 0);
    assert_eq!(heap.word(dest - 4, 0), 3);
    for i in 0..3 {
        let row = dest + i * 0x54;
        assert_eq!(words::<10>(&heap, row + 4), words::<10>(&heap, first + 4));
        for (offset, size, cap, step) in [(0x2c, 1, 3, 2), (0x40, 2, 5, 3)] {
            let group = words::<5>(&heap, row + offset);
            assert_eq!((group[1], group[2], group[4]), (size, cap, step));
            let from = heap.word(first + offset + 0xc, 0);
            for j in 0..size * 10 {
                assert_eq!(heap.word(group[3] + j * 4, 0), heap.word(from + j * 4, 0));
            }
        }
    }
    let mut log = format!("event copy eax={eax} count=3 payload=first groups=1,3,2;2,5,3\n");
    assert_eq!(
        delete_event_rows_6c20(&mut heap, dest, 2, CALL, &mut memory),
        dest - 4
    );
    assert_eq!(
        delete_event_rows_6c20(&mut heap, dest, 3, CALL, &mut memory),
        dest - 4
    );
    memory.delete(&mut heap, dest_slot, 0);
    delete_event_rows_6c20(&mut heap, first, 3, CALL, &mut memory);
    heap.set_word(SLOT, 0, 0);

    let slot = memory.allocate(&mut heap, 4, 0);
    heap.set_word(slot, 0, 0);
    for i in 0..10 {
        heap.set_word(RAW + i * 4, 0xabcd_0000 + i, 0);
    }
    let end = allocate_event_records_3040(&mut heap, slot, 2, RAW, 0, CALL, &mut memory).unwrap();
    let base = heap.word(slot, 0);
    assert_eq!(end, base + 80);
    for i in 0..2 {
        assert_eq!(words::<10>(&heap, base + i * 40), words::<10>(&heap, RAW));
    }
    memory.delete(&mut heap, base, 0);
    memory.delete(&mut heap, slot, 0);
    assert_eq!(
        allocate_event_records_3040(&mut heap, SLOT, 0, 0, 0x1234, CALL, &mut memory),
        Ok(0x1234)
    );
    log += "raw copy count=2 eax=end data=10\n";

    for (i, value) in [IMAGE + 0x39180, 0, 0, 0, 8].into_iter().enumerate() {
        heap.set_word(GROUP + i as u32 * 4, value, 0);
    }
    let ptr = grow_event_bytes_25e0(&mut heap, GROUP, 3, CALL, &mut memory).unwrap();
    assert_eq!(ptr, heap.word(GROUP + 12, 0));
    assert_eq!(words::<5>(&heap, GROUP), [IMAGE + 0x39180, 3, 11, ptr, 8]);
    assert_eq!(
        grow_event_bytes_25e0(&mut heap, GROUP, (-8i32) as u32, CALL, &mut memory),
        Ok(0)
    );
    assert_eq!(
        words::<5>(&heap, GROUP),
        [IMAGE + 0x39180, (-8i32) as u32, 0, 0, 8]
    );
    log += "bytes grow capacity=11 eax=pointer clear=0\n";

    let owner = create_player_owner_145c0(&mut heap, 0x1234, CALL, &mut memory).unwrap();
    assert_eq!(
        replace_event_rows_2200(&mut heap, owner + 0x10, 1, CALL, &mut memory),
        Ok(17)
    );
    let typed = heap.word(owner + 0x1c, 0);
    let first_group = typed + 0x2c;
    let second_group = typed + 0x40;
    set_event_size(&mut heap, first_group, 1, 0x3920c, CALL, &mut memory).unwrap();
    set_event_size(&mut heap, second_group, 1, 0x391f4, CALL, &mut memory).unwrap();
    let bytes = grow_event_bytes_25e0(&mut heap, owner + 0x24, 8, CALL, &mut memory).unwrap();
    assert_eq!(heap.word(owner + 0x30, 0), bytes);
    assert_eq!(
        delete_player_owner_2000(&mut heap, owner, 1, CALL, &mut memory),
        owner
    );
    assert!(memory.blocks.is_empty());
    log += "owner typed=17 bytes=24 release=1\n";
    log
}

#[test]
fn event_rows_and_owner_release() {
    assert!(scenarios().contains("owner typed=17 bytes=24 release=1"));
}

#[test]
fn failures_leave_published_state_and_cleanup() {
    let (mut heap, mut memory) = setup();
    heap.set_word(SLOT, 7, 0);
    assert!(build_event_rows_2950(&mut heap, SLOT, 0, 0, CALL, &mut memory).is_err());
    assert_eq!(heap.word(SLOT, 0), 7);
    heap.set_word(SLOT, 0, 0);
    memory.fail = Some(1);
    assert!(build_event_rows_2950(&mut heap, SLOT, 1, 0, CALL, &mut memory).is_err());
    assert_eq!(heap.word(SLOT, 0), 0);
    assert_eq!(heap.word(CALL.exception + 4, 0), 8);
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and the x86 oracle"]
fn event_scenarios_match_original() {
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
        .arg(root.join("ArealMap.dll"))
        .arg("--event-scenarios")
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
