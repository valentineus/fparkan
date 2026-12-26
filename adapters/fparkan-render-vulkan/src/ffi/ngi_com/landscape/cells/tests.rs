use crate::ffi::dx7_tests::started_textures;
use fparkan_x87::ngi32::driver::Heap;

const UNWRITTEN: u32 = 0xbaadf00d;
const BASE: u32 = 0x3a870000;
const GRID: u32 = 0x3a879000;

fn allocations(mask: u32, lost: u32, count: usize) -> Vec<u32> {
    (0..count as u32)
        .map(|i| {
            if (i < 32 && mask & (1 << i) != 0) || lost == i + 1 {
                0
            } else {
                0x39000000 + i * 0x2000
            }
        })
        .collect()
}

fn read_hex(row: &str, kind: &str) -> Vec<u32> {
    let mut fields = row.split_ascii_whitespace();
    assert_eq!(fields.next(), Some(kind));
    fields
        .map(|n| u32::from_str_radix(n, 16).unwrap())
        .collect()
}

fn check_heap_after_release(heap: &Heap, mut expected: Heap, frees: &[u32], row: &str) {
    for address in frees {
        assert!(expected.blocks.remove(address).is_some(), "{row}");
    }
    assert!(heap == &expected, "heap after release, {row}");
}

fn check_ctor(row: &str) {
    let values = read_hex(row, "V");
    let [rva, dst, lost, eax, ptr, count, cap, released, alloc_count, alloc_size, free_count, frees @ ..] =
        values.as_slice()
    else {
        panic!("malformed vector {row}");
    };
    assert_eq!(*alloc_count, 1, "{row}");
    assert_eq!(*free_count as usize, frees.len(), "{row}");
    let allocation = allocations(0, *lost, 1);
    assert_eq!(allocation[0], *ptr, "{row}");
    let bytes: usize = match rva {
        0x164b0 => 0x28,
        0x1f880 => 0x190,
        0x164e0 => 0x14,
        _ => panic!("unknown cell constructor {rva:#x}"),
    };
    assert_eq!(bytes.next_multiple_of(16), *alloc_size as usize, "{row}");

    let (mut dx7, mut ngi) = started_textures();
    // Placing the block relative to dst also models the unaligned native inputs.
    let guard = dst - 4;
    ngi.heap.blocks.insert(guard, vec![UNWRITTEN; 5]);
    let mut expected = ngi.heap.clone();
    let releases = dx7.release_log.len();
    dx7.queue_news(allocation);
    let result = match rva {
        0x164b0 => ngi.init_cell_pairs_164b0(&mut dx7, *dst),
        0x1f880 => ngi.init_layer_array_1f880(&mut dx7, *dst),
        0x164e0 => ngi.init_cell_pointers_164e0(&mut dx7, *dst),
        _ => unreachable!(),
    };
    dx7.queue_news([]);
    assert_eq!(result, *eax, "{row}");
    expected.blocks.get_mut(&guard).unwrap()[1..4].copy_from_slice(&[*ptr, *count, *cap]);
    if *ptr != 0 {
        assert!(
            expected
                .blocks
                .insert(*ptr, vec![UNWRITTEN; bytes / 4])
                .is_none(),
            "{row}"
        );
    }
    assert!(ngi.heap == expected, "heap after cell constructor, {row}");
    assert_eq!(dx7.release_log.len(), releases, "{row}");

    let changed = [u32::MAX, 0xabba3951];
    for heap in [&mut ngi.heap, &mut expected] {
        heap.blocks.get_mut(&guard).unwrap()[2..4].copy_from_slice(&changed);
    }
    assert_eq!(
        ngi.destroy_cell_list_2cc90(&mut dx7, *dst),
        *released,
        "{row}"
    );
    let frees_log: Vec<_> = frees.iter().map(|&address| [2, address, 0, 0]).collect();
    assert_eq!(dx7.release_log[releases..], frees_log, "{row}");
    check_heap_after_release(&ngi.heap, expected, frees, row);
}

fn check_cells(row: &str) {
    let values = read_hex(row, "C");
    let [count, mask, lost, shorten, a, b, c, tail @ ..] = values.as_slice() else {
        panic!("malformed vector {row}");
    };
    let mut tail = tail;
    let (count, shorten) = (*count, *shorten);
    let (mut dx7, mut ngi) = started_textures();
    let mut owner = vec![UNWRITTEN; 0x7d40 / 4];
    owner[0x7b60 / 4] = GRID;
    owner[0x7b6c / 4] = 0x87984321;
    ngi.heap.blocks.insert(BASE, owner);
    let mut grid = vec![UNWRITTEN; 10];
    grid[0x24 / 4] = count;
    ngi.heap.blocks.insert(GRID, grid);
    let mut expected = ngi.heap.clone();

    let cells = (count as i32).max(0) as usize;
    let array_bytes = count.wrapping_mul(12).wrapping_add(4) as usize;
    let mut requests = Vec::new();
    for (field, ptr, list_bytes) in [(0x7b64, *a, 0x28), (0x7b70, *b, 0x190), (0x7b68, *c, 0x14)] {
        expected.blocks.get_mut(&BASE).unwrap()[field / 4] = ptr;
        requests.push((ptr.saturating_sub(4), array_bytes));
        if ptr == 0 {
            continue;
        }
        let (words, rest) = tail.split_at(1 + cells * 3);
        tail = rest;
        assert_eq!(words[0], count, "{row}");
        assert_eq!(words.len() * 4, array_bytes, "{row}");
        assert!(
            expected.blocks.insert(ptr - 4, words.to_vec()).is_none(),
            "{row}"
        );
        for list in words[1..].chunks_exact(3) {
            let address = list[0];
            requests.push((address, list_bytes));
            if address != 0 {
                assert!(
                    expected
                        .blocks
                        .insert(address, vec![UNWRITTEN; list_bytes / 4])
                        .is_none(),
                    "{row}"
                );
            }
        }
    }

    let (&alloc_count, tail) = tail.split_first().unwrap();
    assert_eq!(requests.len(), alloc_count as usize, "{row}");
    let (alloc_sizes, tail) = tail.split_at(alloc_count as usize);
    let (&free_count, frees) = tail.split_first().unwrap();
    assert_eq!(frees.len(), free_count as usize, "{row}");
    let allocation = allocations(*mask, *lost, alloc_count as usize);
    for (index, &(address, bytes)) in requests.iter().enumerate() {
        assert_eq!(address, allocation[index], "{row}, allocation {index}");
        assert_eq!(
            bytes.next_multiple_of(16),
            alloc_sizes[index] as usize,
            "{row}, allocation {index}"
        );
    }

    let releases = dx7.release_log.len();
    dx7.queue_news(allocation);
    ngi.init_cells_fb00(&mut dx7, BASE);
    dx7.queue_news([]);
    assert!(ngi.heap == expected, "heap after cell creation, {row}");
    assert_eq!(dx7.release_log.len(), releases, "{row}");
    for heap in [&mut ngi.heap, &mut expected] {
        if shorten != 0 {
            for &ptr in [a, b, c].into_iter().filter(|&&ptr| ptr != 0) {
                heap.blocks.get_mut(&(ptr - 4)).unwrap()[0] = count.wrapping_sub(1);
            }
        }
        heap.blocks.get_mut(&GRID).unwrap()[0x24 / 4] = 0x12345678;
    }
    ngi.destroy_cells_1011a(&mut dx7, BASE + 4);
    let frees_log: Vec<_> = frees.iter().map(|&address| [2, address, 0, 0]).collect();
    assert_eq!(dx7.release_log[releases..], frees_log, "{row}");
    check_heap_after_release(&ngi.heap, expected, frees, row);
}

#[test]
fn landscape_collision_faces_keep_native_capacity_and_group_bytes() {
    const OLD: u32 = 0x3900_0000;
    const NEW: u32 = 0x3900_2000;
    const STREAM: u32 = 0x3900_4000;
    let old_words = [11, 0xaabb_ccdd, 22, 0x1122_3344, 33, 0x5566_7788];
    for (before, after, capacity, expected_table, expected_words) in
        [(1, 3, 3, OLD, 6), (2, 4, 104, NEW, 208)]
    {
        let (mut dx7, mut ngi) = started_textures();
        let mut owner = vec![UNWRITTEN; 0x7d40 / 4];
        owner[0x278 / 4] = OLD;
        owner[0x27c / 4] = before;
        owner[0x280 / 4] = 3;
        owner[0x28c / 4] = 2;
        owner[0x2f4 / 4] = STREAM;
        ngi.heap.blocks.insert(BASE, owner);
        ngi.heap.blocks.insert(OLD, old_words.to_vec());
        let mut expected = ngi.heap.clone();
        let owner = expected.blocks.get_mut(&BASE).unwrap();
        owner[0x170 / 4] = BASE + 0x7c48;
        owner[0x278 / 4] = expected_table;
        owner[0x27c / 4] = after;
        owner[0x280 / 4] = capacity;
        let mut descriptors = vec![UNWRITTEN; expected_words];
        descriptors[..6].copy_from_slice(&[
            STREAM,
            0xaabb_cc00,
            STREAM + 0x1c,
            0x1122_3300,
            33,
            0x5566_7788,
        ]);
        if expected_table == NEW {
            expected.blocks.remove(&OLD);
            dx7.queue_news([NEW]);
        }
        expected.blocks.insert(expected_table, descriptors);
        let releases = dx7.release_log.len();
        ngi.init_collision_faces_fc73(&mut dx7, BASE);
        let expected_releases: &[[u32; 4]] = if expected_table == NEW {
            &[[2, OLD, 0, 0]]
        } else {
            &[]
        };
        assert_eq!(&dx7.release_log[releases..], expected_releases);
        assert!(
            ngi.heap == expected,
            "the face slots, padding and owner fields"
        );
    }
}

#[test]
fn landscape_cell_constructors_match_original() {
    // Terrain.dll 0x164b0, 0x1f880, 0x164e0 and 0x2cc90, s7m26-ctors.log.
    for row in "
V 164b0 3a879000 0 3a879000 39000000 0 5 1 1 30 1 39000000
V 164b0 3a879000 1 3a879000 0 0 5 0 1 30 0
V 164b0 3a879001 0 3a879001 39000000 0 5 1 1 30 1 39000000
V 164b0 3a879002 1 3a879002 0 0 5 0 1 30 0
V 1f880 3a879000 0 3a879000 39000000 0 64 1 1 190 1 39000000
V 1f880 3a879000 1 3a879000 0 0 64 0 1 190 0
V 1f880 3a879003 1 3a879003 0 0 64 0 1 190 0
V 164e0 3a879000 0 3a879000 39000000 0 5 1 1 20 1 39000000
V 164e0 3a879000 1 3a879000 0 0 5 0 1 20 0
V 164e0 3a879003 0 3a879003 39000000 0 5 1 1 20 1 39000000
V 164e0 3a87a01c 1 3a87a01c 0 0 5 0 1 20 0
"
    .trim()
    .lines()
    {
        check_ctor(row);
    }
}

#[test]
fn landscape_cells_match_original() {
    // Terrain.dll 0xe8a0 @0xfb00 and 0xfff0 @0x1011a, s7m26-cells.log.
    for row in "
C 0 0 0 0 39000004 39002004 39004004 0 0 0 3 10 10 10 3 39000000 39004000 39002000
C 0 7 0 0 0 0 0 3 10 10 10 0
C 1 0 0 0 39000004 39004004 39008004 1 39002000 0 5 1 39006000 0 64 1 3900a000 0 5 6 10 30 10 190 10 20 6 39002000 39000000 3900a000 39008000 39006000 39004000
C 1 2a 0 0 39000004 39004004 39008004 1 0 0 5 1 0 0 64 1 0 0 5 6 10 30 10 190 10 20 3 39000000 39008000 39004000
C 1 3f 0 0 0 0 0 3 10 10 10 0
C 2 0 1 0 0 39002004 39008004 2 39004000 0 64 39006000 0 64 2 3900a000 0 5 3900c000 0 5 7 20 20 190 190 20 20 20 6 3900c000 3900a000 39008000 39006000 39004000 39002000
C 2 0 2 0 39000004 39006004 3900c004 2 0 0 5 39004000 0 5 2 39008000 0 64 3900a000 0 64 2 3900e000 0 5 39010000 0 5 9 20 30 30 20 190 190 20 20 20 8 39004000 39000000 39010000 3900e000 3900c000 3900a000 39008000 39006000
C 2 0 4 0 39000004 0 39008004 2 39002000 0 5 39004000 0 5 2 3900a000 0 5 3900c000 0 5 7 20 30 30 20 20 20 20 6 39004000 39002000 39000000 3900c000 3900a000 39008000
C 2 0 5 0 39000004 39006004 3900c004 2 39002000 0 5 39004000 0 5 2 0 0 64 3900a000 0 64 2 3900e000 0 5 39010000 0 5 9 20 30 30 20 190 190 20 20 20 8 39004000 39002000 39000000 39010000 3900e000 3900c000 3900a000 39006000
C 2 0 8 0 39000004 39006004 3900c004 2 39002000 0 5 39004000 0 5 2 39008000 0 64 3900a000 0 64 2 0 0 5 39010000 0 5 9 20 30 30 20 190 190 20 20 20 8 39004000 39002000 39000000 39010000 3900c000 3900a000 39008000 39006000
C 2 0 9 0 39000004 39006004 3900c004 2 39002000 0 5 39004000 0 5 2 39008000 0 64 3900a000 0 64 2 3900e000 0 5 0 0 5 9 20 30 30 20 190 190 20 20 20 8 39004000 39002000 39000000 3900e000 3900c000 3900a000 39008000 39006000
C 2 0 0 1 39000004 39006004 3900c004 2 39002000 0 5 39004000 0 5 2 39008000 0 64 3900a000 0 64 2 3900e000 0 5 39010000 0 5 9 20 30 30 20 190 190 20 20 20 6 39002000 39000000 3900e000 3900c000 39008000 39006000
C 3 55 0 0 0 39002004 3900a004 3 0 0 64 39006000 0 64 0 0 64 3 0 0 5 3900e000 0 5 39010000 0 5 9 30 30 190 190 190 30 20 20 20 5 39010000 3900e000 3900a000 39006000 39002000
C 6 0 0 0 39000004 3900e004 3901c004 6 39002000 0 5 39004000 0 5 39006000 0 5 39008000 0 5 3900a000 0 5 3900c000 0 5 6 39010000 0 64 39012000 0 64 39014000 0 64 39016000 0 64 39018000 0 64 3901a000 0 64 6 3901e000 0 5 39020000 0 5 39022000 0 5 39024000 0 5 39026000 0 5 39028000 0 5 15 50 30 30 30 30 30 30 50 190 190 190 190 190 190 50 20 20 20 20 20 20 15 3900c000 3900a000 39008000 39006000 39004000 39002000 39000000 39028000 39026000 39024000 39022000 39020000 3901e000 3901c000 3901a000 39018000 39016000 39014000 39012000 39010000 3900e000
C c0000000 0 0 0 39000004 39002004 39004004 c0000000 c0000000 c0000000 3 10 10 10 3 39000000 39004000 39002000
".trim().lines() {
        check_cells(row);
    }
}

#[test]
#[ignore = "requires native Terrain.dll vectors"]
fn landscape_cells_match_original_full() {
    for (env, count, check) in [
        ("FPARKAN_S7M26_CTORS", 36, check_ctor as fn(&str)),
        ("FPARKAN_S7M26_CELLS", 234, check_cells),
    ] {
        let path = std::env::var_os(env).unwrap_or_else(|| panic!("set {env}"));
        let text = std::fs::read_to_string(path).unwrap();
        let mut rows = text.lines();
        for _ in 0..count {
            check(rows.next().unwrap());
        }
        assert_eq!(rows.next(), Some(format!("OK {count}").as_str()));
        assert_eq!(rows.next(), None);
    }
}
