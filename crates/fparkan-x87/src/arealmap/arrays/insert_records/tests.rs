use super::*;
use std::{collections::BTreeMap, path::PathBuf, process::Command};

const DESC: u32 = 0x1004;
const SRC: u32 = 0x3000;
const ERR: u32 = 0x4000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: 0x10000000,
    exception: ERR,
    seh: 0,
};
const GUARD: u32 = 0xcac5_a171;
const DEFAULT: [u32; 4] = [0xfffffff0, u32::MAX, 0xffff, 0x6753c21c];
const AUTO: [u32; 4] = [0xfffffff1, 32, 0xffff, 0x428e533a];
const NEXT: [u32; 4] = [0xfffffff1, 59, 0xffff, 0x43300000];
const OTHER: [u32; 4] = [0xfffffff1, 149, 0xffff, 0x3f800000];

#[derive(Default)]
struct Memory {
    next: u32,
    blocks: BTreeMap<u32, u32>,
    events: Vec<(bool, u32, u32)>,
    fail: bool,
    changes_on_delete: Vec<(u32, u32)>,
}

fn allocate(memory: &mut Memory, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
    memory.events.push((true, bytes, site));
    if std::mem::take(&mut memory.fail) {
        return 0;
    }
    memory.next += 1;
    let base = 0x10000 + memory.next * 0x10000;
    let block = base - 4;
    assert!(heap
        .blocks
        .insert(block, vec![GUARD; 2 + bytes.div_ceil(4) as usize])
        .is_none());
    assert!(memory.blocks.insert(base, block).is_none());
    base
}

fn delete(memory: &mut Memory, heap: &mut Heap, base: u32, site: u32) -> u32 {
    memory.events.push((false, base, site));
    let block = memory.blocks.remove(&base).expect("owned buffer");
    assert!(heap.blocks.remove(&block).is_some());
    for (address, value) in memory.changes_on_delete.drain(..) {
        heap.set_word(address, value, 0);
    }
    0x774488dd
}

fn setup() -> (Heap, Memory) {
    let mut heap = Heap::default();
    heap.blocks
        .insert(DESC - 4, vec![GUARD, 0, 0, 0, 0, 16, GUARD]);
    heap.blocks.insert(SRC, vec![0; 80]);
    heap.blocks.insert(ERR, vec![0; 66]);
    heap.blocks.insert(0x1003d23c, vec![0]);
    heap.blocks.insert(0x1003d2a8, vec![0]);
    (heap, Memory::default())
}

fn words<const N: usize>(heap: &Heap, at: u32) -> [u32; N] {
    std::array::from_fn(|i| heap.word(at + i as u32 * 4, 0))
}

fn put(heap: &mut Heap, at: u32, value: [u32; 4]) {
    for (i, word) in value.into_iter().enumerate() {
        heap.set_word(at + i as u32 * 4, word, 0);
    }
}

fn guard(heap: &Heap, base: u32, count: u32) {
    assert_eq!(heap.word(base - 4, 0), GUARD);
    assert_eq!(heap.word(base + count * 16, 0), GUARD);
}

fn insert(
    system: bool,
    heap: &mut Heap,
    source: u32,
    count: u32,
    position: u32,
    memory: &mut Memory,
) -> Result<u32, [u32; 6]> {
    if system {
        insert_system_records_49b0(
            heap,
            DESC,
            source,
            count,
            position,
            CALL,
            memory,
            &mut allocate,
            &mut delete,
        )
    } else {
        insert_nodes_37e0(
            heap,
            DESC,
            source,
            count,
            position,
            ERR,
            memory,
            &mut allocate,
            &mut delete,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn grow(
    system: bool,
    heap: &mut Heap,
    slot: u32,
    size: u32,
    source: u32,
    count: u32,
    position: u32,
    step: u32,
    memory: &mut Memory,
) -> Result<u32, [u32; 6]> {
    if system {
        grow_system_records_4e00(
            heap,
            slot,
            size,
            source,
            count,
            position,
            step,
            CALL,
            memory,
            &mut allocate,
            &mut delete,
        )
    } else {
        grow_nodes_3c00(
            heap,
            slot,
            size,
            source,
            count,
            position,
            step,
            ERR,
            memory,
            &mut allocate,
            &mut delete,
        )
    }
}

fn system_scenario() -> String {
    let (mut heap, mut memory) = setup();
    heap.set_word(DESC, 0x100392a8, 0);
    put(&mut heap, SRC, AUTO);
    put(&mut heap, SRC + 16, NEXT);
    put(&mut heap, SRC + 32, OTHER);
    assert_eq!(
        insert(true, &mut heap, SRC, 1, u32::MAX, &mut memory),
        Ok(1)
    );
    let original = heap.word(DESC + 12, 0);
    assert_eq!((heap.word(DESC + 4, 0), heap.word(DESC + 8, 0)), (1, 17));
    for n in 0..17 {
        assert_eq!(
            words::<4>(&heap, original + n * 16),
            if n == 0 { AUTO } else { DEFAULT }
        );
    }
    guard(&heap, original, 17);
    assert_eq!(
        insert(true, &mut heap, SRC + 16, 2, 0, &mut memory),
        Ok(original)
    );
    assert_eq!(words::<4>(&heap, original), NEXT);
    assert_eq!(words::<4>(&heap, original + 16), OTHER);
    assert_eq!(words::<4>(&heap, original + 32), AUTO);
    assert_eq!(words::<4>(&heap, original + 48), DEFAULT);
    assert_eq!(insert(true, &mut heap, 0, 0, 0, &mut memory), Ok(0));
    assert_eq!(insert(true, &mut heap, 0, 0, u32::MAX, &mut memory), Ok(2));
    for n in 0..16 {
        put(&mut heap, SRC + n * 16, if n == 0 { AUTO } else { OTHER });
    }
    assert_eq!(insert(true, &mut heap, SRC, 16, 2, &mut memory), Ok(19));
    let grown = heap.word(DESC + 12, 0);
    assert_ne!(grown, original);
    assert_eq!((heap.word(DESC + 4, 0), heap.word(DESC + 8, 0)), (19, 35));
    for n in 0..35 {
        let expected = match n {
            0 => NEXT,
            1 => OTHER,
            2 => AUTO,
            3..=17 => OTHER,
            18 => AUTO,
            _ => DEFAULT,
        };
        assert_eq!(words::<4>(&heap, grown + n * 16), expected);
    }
    guard(&heap, grown, 35);
    assert_eq!(
        memory.events,
        [
            (true, 272, 0x4e57),
            (true, 560, 0x4e57),
            (false, original, 0x4f6d)
        ]
    );
    delete(&mut memory, &mut heap, grown, 0);
    heap.set_word(DESC + 12, 0, 0);

    let slot = 0x5000;
    heap.blocks.insert(slot, vec![0]);
    assert_eq!(
        grow(true, &mut heap, slot, 0, 0, 0, u32::MAX, 0, &mut memory),
        Ok(0)
    );
    assert_eq!(
        grow(
            true,
            &mut heap,
            slot,
            0,
            0,
            u32::MAX,
            u32::MAX,
            0,
            &mut memory
        ),
        Ok(u32::MAX)
    );
    assert_eq!(
        grow(true, &mut heap, slot, 0, 0, 2, 0, 0, &mut memory),
        Ok(0)
    );
    let base = heap.word(slot, 0);
    assert_eq!(words::<4>(&heap, base), DEFAULT);
    assert_eq!(words::<4>(&heap, base + 16), DEFAULT);
    guard(&heap, base, 2);
    delete(&mut memory, &mut heap, base, 0);
    assert!(memory.blocks.is_empty());
    "49b0 append, middle, zero, growth, 4e00 direct default and signed count\n".into()
}

#[test]
fn system_insert_scenario() {
    assert_eq!(
        system_scenario(),
        "49b0 append, middle, zero, growth, 4e00 direct default and signed count\n"
    );
}

#[test]
fn both_families_copy_the_source_sequentially_after_moving_the_tail() {
    for system in [false, true] {
        let (mut heap, mut memory) = setup();
        let old = allocate(&mut memory, &mut heap, 5 * 16, 0);
        heap.set_word(DESC + 4, 3, 0);
        heap.set_word(DESC + 8, 5, 0);
        heap.set_word(DESC + 12, old, 0);
        for (i, value) in [AUTO, NEXT, OTHER].into_iter().enumerate() {
            put(&mut heap, old + i as u32 * 16, value);
        }
        memory.events.clear();
        // The source is read after the backward move, one dword at a time.
        assert_eq!(
            insert(system, &mut heap, old + 16, 2, 0, &mut memory),
            Ok(old)
        );
        for (i, value) in [NEXT, AUTO, AUTO, NEXT, OTHER].into_iter().enumerate() {
            assert_eq!(words::<4>(&heap, old + i as u32 * 16), value);
        }
        assert!(memory.events.is_empty());
        guard(&heap, old, 5);
        delete(&mut memory, &mut heap, old, 0);
    }
}

#[test]
fn both_growth_paths_copy_head_insert_tail_then_delete_and_publish() {
    for system in [false, true] {
        let (mut heap, mut memory) = setup();
        let old = allocate(&mut memory, &mut heap, 3 * 16, 0);
        for (i, value) in [AUTO, NEXT, OTHER].into_iter().enumerate() {
            put(&mut heap, old + i as u32 * 16, value);
        }
        heap.set_word(DESC + 12, old, 0);
        memory.events.clear();
        assert_eq!(
            grow(
                system,
                &mut heap,
                DESC + 12,
                3,
                old + 16,
                2,
                1,
                2,
                &mut memory
            ),
            Ok(0x774488dd)
        );
        let new = heap.word(DESC + 12, 0);
        for (i, value) in [AUTO, NEXT, OTHER, NEXT, OTHER].into_iter().enumerate() {
            assert_eq!(words::<4>(&heap, new + i as u32 * 16), value);
        }
        let default = if system {
            DEFAULT
        } else {
            [1, u32::MAX, u32::MAX, u32::MAX]
        };
        for i in 5..7 {
            assert_eq!(words::<4>(&heap, new + i * 16), default);
        }
        guard(&heap, new, 7);
        assert_eq!(
            memory.events,
            [
                (true, 112, if system { 0x4e57 } else { 0x3c57 }),
                (false, old, if system { 0x4f6d } else { 0x3d57 }),
            ]
        );
        delete(&mut memory, &mut heap, new, 0);
    }
}

#[test]
fn signed_bounds_errors_and_failed_growth_preserve_descriptor() {
    for system in [false, true] {
        let (mut heap, mut memory) = setup();
        heap.set_word(DESC + 4, 2, 0);
        let error = insert(system, &mut heap, 0, 0, 3, &mut memory).unwrap_err();
        assert_eq!(error, [0xe06d7363, 1, 3, 0x19930520, ERR, 0x1003a53c]);
        assert_eq!(heap.word(ERR + 4, 0), 3);
        assert!(grow(system, &mut heap, DESC + 12, 2, 0, 0, 3, 0, &mut memory).is_err());
        assert_eq!(
            grow(
                system,
                &mut heap,
                DESC + 12,
                2,
                0,
                u32::MAX,
                u32::MAX,
                0,
                &mut memory
            ),
            Ok(u32::MAX)
        );
        assert!(grow(
            system,
            &mut heap,
            DESC + 12,
            u32::MAX,
            0,
            1,
            u32::MAX,
            0,
            &mut memory
        )
        .is_err());
        assert!(memory.events.is_empty());
        memory.fail = true;
        assert!(insert(system, &mut heap, 0, 1, u32::MAX, &mut memory).is_err());
        assert_eq!(heap.word(ERR + 4, 0), 8);
        assert_eq!(words::<5>(&heap, DESC), [0, 2, 0, 0, 16]);
        assert_eq!(
            memory.events,
            [(true, 19 * 16, if system { 0x4e57 } else { 0x3c57 })]
        );
    }
}

#[test]
fn system_exceptions_use_the_supplied_image() {
    let (mut heap, mut memory) = setup();
    let call = PlayerRowCall {
        image: 0x20000000,
        ..CALL
    };
    heap.blocks
        .insert(call.image + 0x3d23c, vec![u32::from_le_bytes(*b"ins\0")]);
    heap.blocks
        .insert(call.image + 0x3d2a8, vec![u32::from_le_bytes(*b"bad\0")]);
    let error = insert_system_records_49b0(
        &mut heap,
        DESC,
        0,
        0,
        1,
        call,
        &mut memory,
        &mut allocate,
        &mut delete,
    )
    .unwrap_err();
    assert_eq!(
        error,
        [0xe06d7363, 1, 3, 0x19930520, ERR, call.image + 0x3a53c]
    );
    assert_eq!(heap.word(ERR, 0), call.image + 0x39be0);
    assert_eq!(heap.word(ERR + 8, 0), u32::from_le_bytes(*b"ins\0"));
    let error = grow_system_records_4e00(
        &mut heap,
        DESC + 12,
        0,
        0,
        0,
        1,
        0,
        call,
        &mut memory,
        &mut allocate,
        &mut delete,
    )
    .unwrap_err();
    assert_eq!(error[5], call.image + 0x3a53c);
    assert_eq!(heap.word(ERR, 0), call.image + 0x39be0);
    assert_eq!(heap.word(ERR + 8, 0), u32::from_le_bytes(*b"bad\0"));
    assert!(memory.events.is_empty());
}

#[test]
fn insert_reloads_size_and_step_after_delete() {
    for system in [false, true] {
        let (mut heap, mut memory) = setup();
        let old = allocate(&mut memory, &mut heap, 2 * 16, 0);
        put(&mut heap, old, AUTO);
        put(&mut heap, old + 16, NEXT);
        heap.set_word(DESC + 4, 2, 0);
        heap.set_word(DESC + 8, 2, 0);
        heap.set_word(DESC + 12, old, 0);
        heap.set_word(DESC + 16, 4, 0);
        memory.events.clear();
        memory
            .changes_on_delete
            .extend([(DESC + 4, 3), (DESC + 16, 9)]);
        assert_eq!(insert(system, &mut heap, 0, 1, 1, &mut memory), Ok(4));
        assert_eq!(
            (
                heap.word(DESC + 4, 0),
                heap.word(DESC + 8, 0),
                heap.word(DESC + 16, 0)
            ),
            (4, 13, 9)
        );
        assert_eq!(
            memory.events[0],
            (true, 7 * 16, if system { 0x4e57 } else { 0x3c57 })
        );
        let new = heap.word(DESC + 12, 0);
        assert_eq!(words::<4>(&heap, new), AUTO);
        assert_eq!(words::<4>(&heap, new + 32), NEXT);
        guard(&heap, new, 7);
        delete(&mut memory, &mut heap, new, 0);
    }
}

#[test]
#[ignore = "requires the x86 link-buffer oracle and GOG ArealMap.dll"]
fn system_insert_matches_original() {
    let exe = std::env::var_os("FPARKAN_AREALMAP_LINK_BUFFERS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-link-buffers.exe")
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
        system_scenario()
    );
}
