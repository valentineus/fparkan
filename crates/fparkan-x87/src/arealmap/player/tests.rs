use super::*;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x4000,
    seh: 0x8888_0000,
};
const OWNER_PLAYER: u32 = 0x9753_2468;
const GLOBALS: u32 = IMAGE + 0x42d7c;

#[derive(Default)]
struct Memory {
    attempts: u32,
    fail_at: Option<u32>,
    blocks: BTreeSet<u32>,
    deletes: Vec<(u32, u32)>,
    typed_observe: Option<(u32, u32)>,
}

impl PlayerRowMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, _: u32) -> u32 {
        self.attempts += 1;
        if self.fail_at == Some(self.attempts) {
            return 0;
        }
        let address = 0x0200_0000 + self.attempts * 0x10000;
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
            "invalid delete {address:#x} at {rva:#x}"
        );
        assert!(heap.blocks.remove(&address).is_some());
        self.deletes.push((address, rva));
        0xfedc_ba98
    }
}

impl PlayerOwnerMemory for Memory {
    fn delete_typed_rows(
        &mut self,
        heap: &mut Heap,
        rows: u32,
        vtable: u32,
        flags: u32,
        _call: PlayerRowCall,
        rva: u32,
    ) -> u32 {
        assert_eq!(vtable, IMAGE + 0x391ec);
        assert_eq!(flags, 3);
        assert!(matches!(rva, 0x2094 | 0x123f));
        if let Some((owner, expected)) = self.typed_observe {
            assert_eq!(rva, 0x123f);
            assert_eq!(heap.word(owner + 0xc, 0), 0);
            assert_eq!(heap.word(owner + 0x14, 0), 0);
            assert_eq!(heap.word(owner + 0x1c, 0), expected);
            assert_eq!(heap.word(owner + 0x30, 0), 0);
        }
        self.delete(heap, rows, rva)
    }
}

fn setup() -> (Heap, Memory) {
    let mut heap = Heap::default();
    heap.blocks.insert(GLOBALS, vec![17, 4, 6]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks.insert(IMAGE + 0x3d264, vec![0]);
    heap.blocks.insert(IMAGE + 0x3d27c, vec![0]);
    (heap, Memory::default())
}

fn words<const N: usize>(heap: &Heap, address: u32) -> [u32; N] {
    std::array::from_fn(|i| heap.word(address + i as u32 * 4, 0))
}

fn check_rows(heap: &Heap, manager: u32) {
    assert_eq!(heap.word(manager, 0), IMAGE + 0x39bc0);
    for (offset, active) in [(4, 32), (0x18, 128)] {
        let group = words::<5>(heap, manager + offset);
        assert_eq!(
            (group[0], group[1], group[2], group[4]),
            (IMAGE + 0x39bc4, active, active + 1, 1)
        );
        assert_eq!(heap.word(group[3] - 4, 0), active + 1);
        for i in 0..active {
            let row = words::<5>(heap, group[3] + i * 0x14);
            assert_eq!((row[0], row[1], row[2], row[4]), (IMAGE + 0x392f4, 0, 8, 4));
            assert_ne!(row[3], 0);
        }
        assert_eq!(
            words::<5>(heap, group[3] + active * 0x14),
            [IMAGE + 0x392f4, 0, 0, 0, 16]
        );
    }
    assert_eq!(words::<4>(heap, manager + 0x2c), [31, 127, 0, 0]);
}

#[test]
fn owner_initialization_and_release_order() {
    let (mut heap, mut memory) = setup();
    let owner = create_player_owner_145c0(&mut heap, OWNER_PLAYER, CALL, &mut memory).unwrap();
    assert_eq!(
        words::<4>(&heap, owner),
        [IMAGE + 0x39130, OWNER_PLAYER, 0, 0]
    );
    assert_eq!(
        words::<5>(&heap, owner + 0x10),
        [IMAGE + 0x39198, 0, 0, 0, 16]
    );
    assert_eq!(
        words::<5>(&heap, owner + 0x24),
        [IMAGE + 0x39180, 0, 0, 0, 16]
    );
    check_rows(&heap, owner + 0x38);
    for offset in [0x74, 0x88] {
        let group = words::<5>(&heap, owner + offset);
        assert_eq!(
            (group[0], group[1], group[2], group[4]),
            (IMAGE + 0x39168, 0, 24, 8)
        );
        assert_ne!(group[3], 0);
    }
    assert_eq!(words::<2>(&heap, owner + 0x9c), [0, 0x002e_002e]);
    assert_eq!(words::<3>(&heap, GLOBALS), [18, 5, 6]);
    assert_eq!(memory.attempts, 165);
    let first = heap.word(owner + 0x48, 0);
    let second = heap.word(owner + 0x5c, 0);
    let mut expected = vec![
        (heap.word(owner + 0x94, 0), 0x11b0),
        (heap.word(owner + 0x80, 0), 0x11e1),
    ];
    for (rows, count) in [(second, 129), (first, 33)] {
        for i in (0..count).rev() {
            let data = heap.word(rows + i * 0x14 + 12, 0);
            if data != 0 {
                expected.push((data, 0x58e1));
            }
        }
        expected.push((rows - 4, 0x5888));
    }
    // The typed and byte groups can be populated by later calls.
    let typed = memory.allocate(&mut heap, 4, 0);
    let bytes = memory.allocate(&mut heap, 8, 0);
    heap.set_word(typed, IMAGE + 0x391ec, 0);
    heap.set_word(owner + 0x1c, typed, 0);
    heap.set_word(owner + 0x14, 1, 0);
    heap.set_word(owner + 0x30, bytes, 0);
    heap.set_word(owner + 0x28, 2, 0);
    heap.set_word(owner + 0xc, 0x8765_4321, 0);
    memory.typed_observe = Some((owner, typed));
    expected.push((bytes, 0x1214));
    expected.push((typed, 0x123f));
    expected.push((owner, 0x2010));
    assert_eq!(
        delete_player_owner_2000(&mut heap, owner, 1, CALL, &mut memory),
        owner
    );
    assert_eq!(memory.deletes, expected);
    assert!(memory.blocks.is_empty());
    assert_eq!(words::<3>(&heap, GLOBALS), [18, 4, 6]);
}

#[test]
fn every_allocation_failure_unwinds_owned_blocks() {
    for fail in 1..=165 {
        let (mut heap, mut memory) = setup();
        memory.fail_at = Some(fail);
        let result = create_player_owner_145c0(&mut heap, OWNER_PLAYER, CALL, &mut memory);
        if fail == 1 {
            assert_eq!(result, Ok(0));
        } else {
            assert!(result.is_err(), "allocation {fail}");
            assert_eq!(heap.word(CALL.exception + 4, 0), 8);
        }
        assert!(
            memory.blocks.is_empty(),
            "allocation {fail}: {:?}",
            memory.blocks
        );
        assert_eq!(
            words::<3>(&heap, GLOBALS),
            if fail >= 164 { [18, 5, 6] } else { [17, 4, 6] }
        );
    }
}

#[test]
fn empty_row_owner_destructor_returns_entry_seh() {
    let (mut heap, mut memory) = setup();
    let manager = memory.allocate(&mut heap, 0x3c, 0);
    assert_eq!(
        construct_player_rows_owner_2b720(&mut heap, manager, CALL, &mut memory),
        Ok(manager)
    );
    let first = heap.word(manager + 0x10, 0);
    assert_eq!(
        destroy_player_rows_owner_2b820(&mut heap, manager, CALL, &mut memory),
        first - 4
    );
    assert_eq!(
        destroy_player_rows_owner_2b820(&mut heap, manager, CALL, &mut memory),
        CALL.seh
    );
    memory.delete(&mut heap, manager, 0);
    assert!(memory.blocks.is_empty());
}

fn owner_scenarios() -> String {
    let (mut heap, mut memory) = setup();
    const GUARD: u32 = 0xa55a_563c;
    const VECTOR: u32 = 0x5000;
    const STORAGE: u32 = 0x6000;
    heap.blocks.insert(VECTOR, vec![GUARD; 19]);
    let manager = VECTOR + 8;
    assert_eq!(
        construct_player_rows_owner_2b720(&mut heap, manager, CALL, &mut memory),
        Ok(manager)
    );
    check_rows(&heap, manager);
    let cookie = heap.word(manager + 0x10, 0) - 4;
    assert_eq!(
        destroy_player_rows_owner_2b820(&mut heap, manager, CALL, &mut memory),
        cookie
    );
    assert_eq!(
        words::<4>(&heap, VECTOR),
        [GUARD, GUARD, IMAGE + 0x39bc0, IMAGE + 0x39bc4]
    );
    assert_eq!(&heap.blocks[&VECTOR][17..], &[GUARD, GUARD]);
    assert!(memory.blocks.is_empty());
    let mut log = String::from(
        "vector rows=32,128 capacities=33,129 step=1 active_step=4,8 last_step=16 maxima=31,127\n",
    );
    for retained in 0..4 {
        construct_player_rows_owner_2b720(&mut heap, manager, CALL, &mut memory).unwrap();
        let first = heap.word(manager + 0x10, 0) - 4;
        let second = heap.word(manager + 0x24, 0) - 4;
        let sites = [0x2bb43, 0x2bb49, 0x2bb50, 0x2bb56, 0x2bb5d, 0x2bb64];
        if retained & 1 == 0 {
            delete_row_group(&mut heap, manager + 4, CALL, &mut memory, sites);
        }
        if retained & 2 == 0 {
            delete_row_group(&mut heap, manager + 0x18, CALL, &mut memory, sites);
        }
        let expected = if retained & 1 != 0 {
            first
        } else if retained & 2 != 0 {
            second
        } else {
            CALL.seh
        };
        assert_eq!(
            destroy_player_rows_owner_2b820(&mut heap, manager, CALL, &mut memory),
            expected
        );
        assert!(memory.blocks.is_empty());
    }
    log += "vector release first=1,0 second=1,0 eax=first,second,seh\n";
    heap.blocks.insert(STORAGE, vec![GUARD; 45]);
    for mode in 0..3 {
        let before = words::<3>(&heap, GLOBALS);
        let owner = if mode < 2 {
            let owner = STORAGE + 8;
            assert_eq!(
                construct_player_owner_1010(&mut heap, owner, OWNER_PLAYER, CALL, &mut memory),
                Ok(owner)
            );
            owner
        } else {
            create_player_owner_145c0(&mut heap, OWNER_PLAYER, CALL, &mut memory).unwrap()
        };
        assert_eq!(words::<2>(&heap, owner), [IMAGE + 0x39130, OWNER_PLAYER]);
        check_rows(&heap, owner + 0x38);
        for offset in [0x74, 0x88] {
            let group = words::<5>(&heap, owner + offset);
            assert_eq!(
                (group[0], group[1], group[2], group[4]),
                (IMAGE + 0x39168, 0, 24, 8)
            );
            assert_ne!(group[3], 0);
        }
        let after = words::<3>(&heap, GLOBALS);
        assert_eq!(
            after,
            [
                before[0].wrapping_add(1),
                before[1].wrapping_add(1),
                before[2].max(before[1].wrapping_add(1))
            ]
        );
        if mode == 0 {
            let group = owner + 0x74;
            assert_eq!(
                grow_player_words_42d0(&mut heap, group, (-8i32) as u32, CALL, &mut memory),
                Ok(0)
            );
            assert_eq!(
                grow_player_words_42d0(&mut heap, group, 2, CALL, &mut memory),
                Ok(10)
            );
        }
        heap.set_word(owner + 0xc, 0x8765_4321, 0);
        match mode {
            0 => destroy_player_owner_1140(&mut heap, owner, CALL, &mut memory),
            1 => assert_eq!(
                delete_player_owner_2000(&mut heap, owner, 0, CALL, &mut memory),
                owner
            ),
            _ => assert_eq!(
                delete_player_owner_2000(&mut heap, owner, 1, CALL, &mut memory),
                owner
            ),
        }
        assert_eq!(
            words::<3>(&heap, GLOBALS),
            [before[0].wrapping_add(1), before[1], after[2]]
        );
        if mode < 2 {
            assert_eq!(heap.word(owner + 0xc, 0), 0);
            assert_eq!(&heap.blocks[&STORAGE][..2], &[GUARD, GUARD]);
            assert_eq!(&heap.blocks[&STORAGE][43..], &[GUARD, GUARD]);
        }
        assert!(memory.blocks.is_empty());
        log += &format!("owner mode={mode} counters=total+1,live+1,-1 max=unsigned groups=24,24 system=borrowed\n");
    }
    log
}

#[test]
fn owner_modes_preserve_counters_and_guards() {
    assert!(owner_scenarios().contains("owner mode=2"));
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and the x86 oracle"]
fn owner_scenarios_match_original() {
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
        .arg("--owner-scenarios")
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
        owner_scenarios()
    );
}
