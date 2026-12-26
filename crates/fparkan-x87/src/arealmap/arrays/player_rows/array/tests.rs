use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x4000,
    seh: 0x8888_0000,
};
const SLOT: u32 = 0x1000;
const FIRST: u32 = 0x2000;
const SECOND: u32 = FIRST + 0x14;
const CONTAINER: u32 = 0x3000;

#[derive(Default)]
struct Memory {
    allocations: u32,
    fail_at: Option<u32>,
    events: Vec<(bool, u32, u32)>,
    observe: Option<(u32, [u32; 5])>,
    change_step_on_delete: Option<(u32, u32)>,
}

impl PlayerRowMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        self.allocations += 1;
        self.events.push((true, bytes, rva));
        if self.fail_at == Some(self.allocations) {
            return 0;
        }
        let address = 0x10_0000 + self.allocations * 0x1_0000;
        heap.blocks.insert(
            address,
            vec![0xcccc_cccc; bytes.div_ceil(4).max(1) as usize],
        );
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32) -> u32 {
        if let Some((container, before)) = self.observe {
            assert_eq!(words::<5>(heap, container), before);
        }
        self.events.push((false, address, rva));
        assert!(
            heap.blocks.remove(&address).is_some(),
            "delete {address:#x}"
        );
        if let Some((row, step)) = self.change_step_on_delete.take() {
            heap.set_word(row + 0x10, step, 0);
        }
        0xabcdef01
    }
}

fn words<const N: usize>(heap: &Heap, address: u32) -> [u32; N] {
    std::array::from_fn(|i| heap.word(address + i as u32 * 4, 0))
}

fn setup() -> (Heap, Memory) {
    let mut heap = Heap::default();
    heap.blocks.insert(SLOT, vec![0]);
    heap.blocks.insert(FIRST, vec![0; 10]);
    heap.blocks.insert(CONTAINER, vec![0; 5]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks.insert(IMAGE + 0x3d264, vec![0]);
    heap.blocks.insert(IMAGE + 0x3d27c, vec![0]);
    construct_player_row_2c8b0(&mut heap, FIRST, IMAGE);
    construct_player_row_2c8b0(&mut heap, SECOND, IMAGE);
    (heap, Memory::default())
}

fn populate(heap: &mut Heap, memory: &mut Memory, row: u32, size: u32, step: u32, seed: u32) {
    let data = memory.allocate(heap, 8 * 12, 0);
    heap.set_word(row + 4, size, 0);
    heap.set_word(row + 8, 8, 0);
    heap.set_word(row + 0xc, data, 0);
    heap.set_word(row + 0x10, step, 0);
    for i in 0..size * 3 {
        heap.set_word(data + i * 4, seed ^ i, 0);
    }
}

fn scenarios() -> String {
    let (mut heap, mut memory) = setup();
    populate(&mut heap, &mut memory, FIRST, 1, 4, 0x1111_0000);
    populate(&mut heap, &mut memory, SECOND, 2, 9, 0x2222_0000);
    assert_eq!(
        set_player_row_size_4990(&mut heap, FIRST, 1, CALL, &mut memory),
        Ok(1)
    );
    assert_eq!(
        set_player_row_size_4990(&mut heap, SECOND, 2, CALL, &mut memory),
        Ok(2)
    );
    let eax = build_player_rows_2c4a0(&mut heap, SLOT, 2, FIRST, CALL, &mut memory).unwrap();
    let rows = heap.word(SLOT, 0);
    assert_eq!(heap.word(rows - 4, 0), 2);
    let a = words::<5>(&heap, rows);
    let b = words::<5>(&heap, rows + 0x14);
    assert_eq!((a[0], a[1], a[2], a[4]), (IMAGE + 0x392f4, 1, 5, 4));
    assert_eq!((b[0], b[1], b[2], b[4]), (a[0], a[1], a[2], a[4]));
    assert_ne!(a[3], b[3]);
    let data = words::<3>(&heap, a[3]);
    assert_eq!(data, [0x1111_0000, 0x1111_0001, 0x1111_0002]);
    assert_eq!(words::<3>(&heap, b[3]), data);
    let mut log = format!(
        "copy eax={eax} cookie=2 size={} cap={} step={} data={:08x},{:08x},{:08x}\n",
        a[1], a[2], a[4], data[0], data[1], data[2]
    );
    memory.events.clear();
    assert_eq!(
        delete_player_rows_5860(&mut heap, rows, 2, CALL, &mut memory),
        rows - 4
    );
    assert_eq!(
        memory.events,
        [(false, b[3], 0x58e1), (false, a[3], 0x58e1)]
    );
    assert_eq!(
        delete_player_rows_5860(&mut heap, rows, 3, CALL, &mut memory),
        rows - 4
    );
    for count in [33, 129] {
        heap.set_word(SLOT, 0, 0);
        let eax = build_player_rows_2c4a0(&mut heap, SLOT, count, 0, CALL, &mut memory).unwrap();
        let rows = heap.word(SLOT, 0);
        assert_eq!(heap.word(rows - 4, 0), count);
        for i in 0..count {
            assert_eq!(
                words::<5>(&heap, rows + i * 0x14),
                [IMAGE + 0x392f4, 0, 0, 0, 16]
            );
        }
        assert_eq!(
            delete_player_rows_5860(&mut heap, rows, 3, CALL, &mut memory),
            rows - 4
        );
        log += &format!("empty count={count} eax={eax}\n");
    }
    for count in [0, u32::MAX] {
        heap.set_word(SLOT, 0, 0);
        assert_eq!(
            build_player_rows_2c4a0(&mut heap, SLOT, count, 0, CALL, &mut memory),
            Ok(CALL.seh)
        );
        assert_eq!(heap.word(SLOT, 0), 0);
        log += &format!("nonpositive count={count:08x} eax=seh\n");
    }
    let grown = grow_player_row_5900(&mut heap, SECOND, 3, CALL, &mut memory).unwrap();
    assert_eq!(
        (grown, words::<5>(&heap, SECOND)[1..3].to_vec()),
        (12, vec![3, 12])
    );
    let cleared =
        grow_player_row_5900(&mut heap, SECOND, (-9i32) as u32, CALL, &mut memory).unwrap();
    let state = words::<5>(&heap, SECOND);
    assert_eq!(&state[1..], &[(-9i32) as u32, 0, 0, 9]);
    log += &format!(
        "grow eax={grown} clear={cleared} size={:08x} cap={} step={}\n",
        state[1], state[2], state[4]
    );

    let single = memory.allocate(&mut heap, 0x14, 0);
    construct_player_row_2c8b0(&mut heap, single, IMAGE);
    assert_eq!(
        set_player_row_size_4990(&mut heap, single, 1, CALL, &mut memory),
        Ok(17)
    );
    assert_eq!(
        delete_player_rows_5860(&mut heap, single, 0, CALL, &mut memory),
        single
    );
    assert_eq!(words::<5>(&heap, single), [IMAGE + 0x392f4, 0, 0, 0, 16]);
    assert_eq!(
        delete_player_rows_5860(&mut heap, single, 1, CALL, &mut memory),
        single
    );
    log += "single flags=0,1 return=this\n";

    for (offset, old_size) in [(0x3c, 32), (0x50, 128)] {
        let container = CONTAINER;
        heap.set_word(SLOT, 0, 0);
        build_player_rows_2c4a0(&mut heap, SLOT, old_size + 1, 0, CALL, &mut memory).unwrap();
        let rows = heap.word(SLOT, 0);
        for i in 0..old_size {
            populate(&mut heap, &mut memory, rows + i * 0x14, 0, 4, 0);
        }
        for (i, value) in [0, old_size, old_size + 1, rows, 1].into_iter().enumerate() {
            heap.set_word(container + i as u32 * 4, value, 0);
        }
        let before = words::<5>(&heap, container);
        memory.observe = Some((container, before));
        let eax = replace_player_rows_2bec0(&mut heap, container, 3, CALL, &mut memory).unwrap();
        memory.observe = None;
        let state = words::<5>(&heap, container);
        assert_eq!((state[1], state[2], state[4]), (3, 4, 1));
        assert_eq!(heap.word(state[3] - 4, 0), 4);
        for i in 0..4 {
            assert_eq!(
                words::<5>(&heap, state[3] + i * 0x14),
                [IMAGE + 0x392f4, 0, 0, 0, 16]
            );
        }
        log += &format!(
            "replace offset={offset:02x} old={},{} step={} new={},{} eax={eax}\n",
            before[1], before[2], before[4], state[1], state[2]
        );
        delete_player_rows_5860(&mut heap, state[3], 3, CALL, &mut memory);
    }
    log
}

#[test]
fn array_scenarios_and_effect_order() {
    let log = scenarios();
    assert!(log.contains("copy eax=0 cookie=2 size=1 cap=5 step=4"));
    assert!(log.contains("replace offset=50 old=128,129 step=1 new=3,4 eax=4"));
}

#[test]
fn allocation_and_existing_slot_failures() {
    let (mut heap, mut memory) = setup();
    heap.set_word(SLOT, 0x1234, 0);
    let error = build_player_rows_2c4a0(&mut heap, SLOT, 0, 0, CALL, &mut memory).unwrap_err();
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
    assert_eq!(heap.word(SLOT, 0), 0x1234);
    assert!(memory.events.is_empty());
    heap.set_word(SLOT, 0, 0);
    memory.fail_at = Some(1);
    assert!(build_player_rows_2c4a0(&mut heap, SLOT, 2, 0, CALL, &mut memory).is_err());
    assert_eq!(heap.word(CALL.exception + 4, 0), 8);
    assert_eq!(heap.word(SLOT, 0), 0);
}

#[test]
fn grow_rereads_step_after_delete_and_clears_before_failed_allocation() {
    let (mut heap, mut memory) = setup();
    populate(&mut heap, &mut memory, FIRST, 2, 4, 0);
    memory.change_step_on_delete = Some((FIRST, 7));
    assert_eq!(
        grow_player_row_5900(&mut heap, FIRST, 3, CALL, &mut memory),
        Ok(10)
    );
    assert_eq!(&words::<5>(&heap, FIRST)[1..3], &[3, 10]);
    memory.fail_at = Some(memory.allocations + 1);
    assert!(grow_player_row_5900(&mut heap, FIRST, 4, CALL, &mut memory).is_err());
    assert_eq!(&words::<5>(&heap, FIRST)[1..], &[0, 0, 0, 7]);
    assert_eq!(heap.word(CALL.exception + 4, 0), 8);
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and the x86 oracle"]
fn array_scenarios_match_original() {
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
        .arg("--array-scenarios")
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

fn copy_result(packet: &mut [u8]) -> u32 {
    let request: [u32; 8] =
        std::array::from_fn(|i| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap()));
    let [count, source, size_a, step_a, size_b, step_b, seed_a, seed_b] = request;
    let (mut heap, mut memory) = setup();
    populate(&mut heap, &mut memory, FIRST, size_a, step_a, seed_a);
    populate(&mut heap, &mut memory, SECOND, size_b, step_b, seed_b);
    let source = if source == 0 { 0 } else { FIRST };
    let eax = build_player_rows_2c4a0(&mut heap, SLOT, count, source, CALL, &mut memory).unwrap();
    let rows = heap.word(SLOT, 0);
    let mut result = [0u32; 3 + 8 * 29];
    if count == 0 {
        assert_eq!(eax, CALL.seh);
        assert_eq!(rows, 0);
        result[0] = 0xf5f5_f5f5;
    } else {
        result[0] = eax;
        result[1] = heap.word(rows - 4, 0);
        result[2] = u32::from(rows != 0);
        for i in 0..count {
            let row = words::<5>(&heap, rows + i * 0x14);
            assert_eq!(row[0], IMAGE + 0x392f4);
            let out = &mut result[3 + i as usize * 29..3 + (i as usize + 1) * 29];
            out[..5].copy_from_slice(&[row[0], row[1], row[2], u32::from(row[3] != 0), row[4]]);
            for j in 0..row[1] * 3 {
                out[5 + j as usize] = heap.word(row[3] + j * 4, 0);
            }
        }
        delete_player_rows_5860(&mut heap, rows, 3, CALL, &mut memory);
    }
    for (word, bytes) in result.iter().zip(packet[32..].chunks_exact_mut(4)) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    0
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and the x86 oracle"]
fn copy_matches_original_property() {
    let exe = std::env::var_os("FPARKAN_AREALMAP_PLAYER_ROWS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-player-rows.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let strategy = (
        prop_oneof![Just(0u32), Just(1u32), Just(2u32), Just(8u32), 0u32..=8],
        0u32..=1,
        prop_oneof![Just(0u32), Just(1u32), Just(8u32), 0u32..=8],
        0u32..=8,
        1u32..=8,
        1u32..=8,
        any::<u32>(),
    );
    property::compare(
        "ArealMap.dll RVA 0x2c4a0",
        property::seed(0x2c4a0),
        1024,
        strategy,
        |(count, source, size, step, size_delta, step_delta, seed)| {
            let request = [
                count,
                source,
                size,
                step,
                (size + size_delta) % 9,
                (step + step_delta) % 9,
                seed,
                seed ^ 0xa5a5_5a5a,
            ];
            let mut packet = vec![0; 32 + (3 + 8 * 29) * 4];
            for (word, bytes) in request.iter().zip(packet[..32].chunks_exact_mut(4)) {
                bytes.copy_from_slice(&word.to_le_bytes());
            }
            packet
        },
        |inputs| {
            let mut command = Command::new(&exe);
            command
                .arg(root.join("ArealMap.dll"))
                .arg("--array-copy-stdio");
            oracle::standalone_results(command, 32, (3 + 8 * 29) * 4, inputs)
        },
        copy_result,
    );
}
