use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;
use crate::iron3d::get_i_game_5ba60;

mod cleanup;

const B: u32 = 0x3c470000;

#[test]
fn constructor_guard_matches_original() {
    // iron3d.dll RVA 0x11020, s7m32-guard.log G 0..2.
    const GUARD: u32 = 0x3c48_8000;
    const INITIAL: [u32; 3] = [0x3fda_fca5, 0x3fda_fca9, 0x3fda_fcad];
    const CASES: [(u32, u32, [u32; 3]); 3] = [
        (0x3c48_8000, 0x11043, INITIAL),
        (0x3c48_7ffc, 0x11049, [INITIAL[0], INITIAL[1], 0]),
        (0x3c48_7ff8, 0x11050, [INITIAL[0], 0, 0]),
    ];
    for (index, (this, rva, words)) in CASES.into_iter().enumerate() {
        let mut heap = Heap::default();
        heap.blocks.insert(GUARD - 12, INITIAL.to_vec());
        let mut expected_heap = heap.clone();
        expected_heap
            .blocks
            .get_mut(&(GUARD - 12))
            .unwrap()
            .copy_from_slice(&words);
        let mut pool = [0; 19];
        let mut new_calls = 0;
        let mut new = |_: &mut Heap, _: &mut [u32; 19], _: u32, _: u32| -> u32 {
            new_calls += 1;
            panic!("G {index}: unexpected operator new");
        };
        let fault = catch_unwind(AssertUnwindSafe(|| {
            construct_string_11020(&mut heap, &mut pool, this, &mut new)
        }))
        .expect_err("native call must fault");
        assert_eq!(heap, expected_heap, "G {index}, heap");
        assert_eq!(pool, [0; 19], "G {index}, pool");
        assert_eq!(new_calls, 0, "G {index}, operator new calls");
        let got = fault
            .downcast_ref::<String>()
            .expect("formatted Rust fault");
        let expected =
            format!("iron3d.dll RVA {rva:#x}: access to unmapped write address {GUARD:#x}");
        assert_eq!(got, &expected, "G {index}, fault RVA, direction, address");
    }
}

#[test]
fn constructor_rejects_read_only_mappings() {
    const BASE: u32 = 0x20000;
    for module in [false, true] {
        for (offset, rva) in [(4, 0x11049), (8, 0x11050)] {
            let this = BASE - offset;
            let mut heap = Heap::default();
            heap.blocks
                .insert(this, vec![u32::MAX; (offset / 4) as usize]);
            let bytes = std::sync::Arc::<[u8]>::from([0x5a; 8]);
            if module {
                heap.map_module(BASE, bytes);
            } else {
                heap.map_view(BASE, bytes);
            }
            assert!(heap.mapped(BASE));
            assert!(heap.is_writable(this));
            assert!(!heap.is_writable(BASE));
            assert_eq!(heap.word(BASE, 0), 0x5a5a5a5a);
            let mut expected_heap = heap.clone();
            expected_heap.blocks.get_mut(&this).unwrap().fill(0);
            let mut pool = [0; 19];
            let mut new = |_: &mut Heap, _: &mut [u32; 19], _: u32, _: u32| -> u32 {
                panic!("unexpected operator new");
            };
            let fault = catch_unwind(AssertUnwindSafe(|| {
                construct_string_11020(&mut heap, &mut pool, this, &mut new)
            }))
            .expect_err("write to read-only memory must fault");
            assert_eq!(heap, expected_heap);
            assert_eq!(pool, [0; 19]);
            assert_eq!(
                fault
                    .downcast_ref::<String>()
                    .expect("formatted Rust fault"),
                &format!("iron3d.dll RVA {rva:#x}: access to unmapped write address {BASE:#x}")
            );
        }
    }
}

fn parse(row: &str, kind: &str) -> Vec<u32> {
    let mut fields = row.split_ascii_whitespace();
    assert_eq!(fields.next(), Some(kind));
    fields
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect()
}

struct Snapshot<'a> {
    pool: &'a [u32],
    changes: &'a [u32],
}

impl<'a> Snapshot<'a> {
    fn parse(words: &'a [u32]) -> (Self, &'a [u32]) {
        let (pool, tail) = words.split_at(19);
        let (&n, tail) = tail.split_first().unwrap();
        let (changes, tail) = tail.split_at(n as usize * 2);
        (Self { pool, changes }, tail)
    }

    fn check(&self, heap: &Heap, pool: &[u32; 19], seed: &[u32], index: u32, stage: &str) {
        assert_eq!(pool, self.pool, "P {index:x} {stage}, pool");
        let mut expected = seed.to_vec();
        for change in self.changes.chunks_exact(2) {
            assert_eq!(change[0] % 4, 0, "P {index:x} {stage}, snapshot offset");
            expected[(change[0] / 4) as usize] = change[1];
        }
        assert_eq!(heap.blocks.len(), 1, "P {index:x} {stage}, blocks");
        assert!(
            heap.views.is_empty() && heap.modules.is_empty(),
            "P {index:x} {stage}, mappings"
        );
        let actual = &heap.blocks[&B];
        assert_eq!(
            actual.len(),
            expected.len(),
            "P {index:x} {stage}, block length"
        );
        if actual != &expected {
            let (word, (&got, &want)) = actual
                .iter()
                .zip(&expected)
                .enumerate()
                .find(|(_, (a, b))| a != b)
                .unwrap();
            panic!(
                "P {index:x} {stage}, B+{:04x}: actual {got:08x}, expected {want:08x}",
                word * 4
            );
        }
    }
}

struct Request<'a> {
    site: u32,
    bytes: u32,
    heap_alloc: Option<(u32, u32, Snapshot<'a>)>,
}

fn check_pool(row: &str, checked_index: usize) {
    let values = parse(row, "P");
    let &[index, op, size, count, total, cur, left, mask, fail, tweak, game, fault_rva, fault_op, fault_addr, eax, after_count, num_new, ref tail @ ..] =
        values.as_slice()
    else {
        panic!("invalid pool vector {row}");
    };
    assert_eq!(index as usize, checked_index);
    let mut requests = Vec::with_capacity(num_new as usize);
    let mut tail = tail;
    for _ in 0..num_new {
        let &[site, bytes, has_heap, ref rest @ ..] = tail else {
            panic!("missing allocation request in P {index:x}");
        };
        tail = rest;
        let heap_alloc = match has_heap {
            0 => None,
            1 => {
                let &[aligned, address, ref rest @ ..] = tail else {
                    panic!("missing HeapAlloc fields in P {index:x}");
                };
                let (snapshot, rest) = Snapshot::parse(rest);
                tail = rest;
                Some((aligned, address, snapshot))
            }
            _ => panic!("unknown allocation class in P {index:x}"),
        };
        requests.push(Request {
            site,
            bytes,
            heap_alloc,
        });
    }
    let (final_state, rest) = Snapshot::parse(tail);
    assert!(rest.is_empty(), "unexpected data in P {index:x}");

    let mut heap = Heap::default();
    heap.blocks.insert(
        B,
        (0..0x10000 / 4)
            .map(|i| 0xa55aa55a ^ (i * 0x9e37))
            .collect(),
    );
    let mut pool = [0; 19];
    for j in 0..16u32 {
        let address = B + 0x2000 + 0x100 * j;
        heap.set_word(address, address + 0x80, 0);
        heap.set_word(address + 0x80, 0, 0);
        pool[j as usize] = if (mask >> j) & 1 != 0 { address } else { 0 };
    }
    heap.set_word(B + 0x800, index, 0);
    pool[16..].copy_from_slice(&[total, cur, cur.wrapping_add(left)]);
    let seed = heap.blocks[&B].clone();

    let mut new_calls = 0;
    let mut heap_calls = 0u32;
    let mut new = |heap: &mut Heap, pool: &mut [u32; 19], site, bytes: u32| {
        let expected = requests.get(new_calls).unwrap_or_else(|| {
            panic!("P {index:x}: unexpected operator new at {site:#x} with {bytes:#x} bytes")
        });
        assert_eq!(
            (site, bytes),
            (expected.site, expected.bytes),
            "P {index:x}, new #{new_calls}"
        );
        new_calls += 1;
        let has_heap = bytes <= 0xffffffe0;
        assert_eq!(
            has_heap,
            expected.heap_alloc.is_some(),
            "P {index:x}, CRT size range"
        );
        if let Some((aligned, expected_addr, snapshot)) = &expected.heap_alloc {
            let j = heap_calls;
            let rounded = bytes.max(1).wrapping_add(15) & !15;
            let address = if (fail >> j) & 1 != 0 {
                0
            } else {
                B + 0x6000 + 0x3000 * j
            };
            assert_eq!(
                (rounded, address),
                (*aligned, *expected_addr),
                "P {index:x}, HeapAlloc #{j}"
            );
            snapshot.check(heap, pool, &seed, index, &format!("HeapAlloc #{j}"));
            if j == 0 {
                if tweak & 1 != 0 {
                    pool[16] = pool[16].wrapping_add(0x128);
                }
                if tweak & 2 != 0 {
                    pool[4] = B + 0x2400;
                }
            }
            heap_calls += 1;
            address
        } else {
            0
        }
    };
    let mut count = count;
    let mut invoke = || match op {
        0 => chunk_alloc_2890(&mut heap, &mut pool, size, &mut count, &mut new),
        1 => allocate_2c10(&mut heap, &mut pool, size, &mut new),
        2 => construct_string_11020(&mut heap, &mut pool, B + 0x100, &mut new),
        3 => get_i_game_5ba60(&game),
        _ => panic!("P {index:x}: invalid op {op:x}"),
    };
    if fault_rva == 0 {
        assert_eq!(
            (fault_op, fault_addr),
            (0, 0),
            "P {index:x}, fault metadata"
        );
        assert_eq!(invoke(), eax, "P {index:x}, EAX");
    } else {
        let panic =
            catch_unwind(AssertUnwindSafe(invoke)).expect_err("expected native address fault");
        let direction = match fault_op {
            0 => "read",
            1 => "write",
            _ => panic!("P {index:x}: invalid fault direction {fault_op:x}"),
        };
        let expected = format!(
            "iron3d.dll RVA {fault_rva:#x}: access to unmapped {direction} address {fault_addr:#x}"
        );
        assert_eq!(
            panic.downcast_ref::<String>().expect("address fault"),
            &expected,
            "P {index:x}"
        );
    }
    assert_eq!(new_calls, requests.len(), "P {index:x}, operator new calls");
    assert_eq!(count, after_count, "P {index:x}, count");
    final_state.check(&heap, &pool, &seed, index, "final");
}

fn check_live(row: &str, checked_index: usize) {
    let values = parse(row, "L");
    let &[index, line, _id, _event, _ret, game, igame_eax, this, first_eax, second_eax, ref tail @ ..] =
        values.as_slice()
    else {
        panic!("invalid live vector {row}");
    };
    assert_eq!(index as usize, checked_index);
    assert_eq!(
        tail.len(),
        31 + 33 + 35 + 35 + 31 + 31,
        "L {index:x} at {line:x}"
    );
    let (start, tail) = tail.split_at(31);
    let (one, tail) = tail.split_at(33);
    let (two, _) = tail.split_at(35);

    assert_eq!(
        get_i_game_5ba60(&game),
        igame_eax,
        "L {index:x}, game pointer"
    );
    let mut heap = Heap::default();
    let mut pool: [u32; 19] = start[..19].try_into().unwrap();
    let addresses = [start[0], start[19], start[21]];
    for (address, words) in addresses.into_iter().zip(start[19..25].chunks_exact(2)) {
        assert!(
            heap.blocks.insert(address, words.to_vec()).is_none(),
            "L {index:x}"
        );
    }
    assert!(
        heap.blocks.insert(this, start[25..31].to_vec()).is_none(),
        "L {index:x}"
    );
    let before = heap.clone();
    let mut new = |_: &mut Heap, _: &mut [u32; 19], site, bytes| {
        panic!("L {index:x}: unexpected operator new at {site:#x} with {bytes:#x} bytes")
    };

    for (issued, (snapshot, eax)) in [(one, first_eax), (two, second_eax)]
        .into_iter()
        .enumerate()
    {
        let destination = this.wrapping_add(issued as u32 * 12);
        let result = construct_string_11020(&mut heap, &mut pool, destination, &mut new);
        assert_eq!(result, eax, "L {index:x}, constructor {issued}");
        assert_eq!(
            pool,
            snapshot[..19],
            "L {index:x}, constructor {issued}, pool"
        );

        let mut expected = before.clone();
        expected
            .blocks
            .get_mut(&this)
            .unwrap()
            .copy_from_slice(&snapshot[25..31]);
        for (i, data) in snapshot[31..].chunks_exact(2).enumerate() {
            assert_eq!(
                snapshot[25 + 3 * i],
                addresses[i],
                "L {index:x}, buffer order"
            );
            expected
                .blocks
                .get_mut(&addresses[i])
                .unwrap()
                .copy_from_slice(data);
        }
        assert_eq!(heap, expected, "L {index:x}, constructor {issued}, heap");
        for (address, words) in [snapshot[0], snapshot[19], snapshot[21]]
            .into_iter()
            .zip(snapshot[19..25].chunks_exact(2))
        {
            if let Some(block) = heap.blocks.get(&address) {
                assert_eq!(block, words, "L {index:x}, remaining links");
            }
        }
    }
    cleanup::check(row, checked_index);
}

const LIVE: &str = r#"L 0 149e 11000000 1 87c6 3ba4b58 3ba4b58 1af388 1af388 1af394 3ba9958 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba9960 455255 3ba81c0 5f5445 3ba99a8 455255 1af3bc 25a7ff9 1af3f4 271f5e9 3fd9999a aff0cd0 3ba9960 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba81c0 5f5445 3ba99a8 455255 3ba4a90 206c0072 3ba9958 3ba9958 3ba9960 271f5e9 3fd9999a aff0cd0 3ba9900 455255 3ba81c0 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba99a8 455255 3ba4a90 206c0072 bcfb150 0 3ba9958 3ba9958 3ba9960 3ba9960 3ba9960 3ba9968 3ba9900 455255 3ba8100 5f5445 3ba81c0 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba99a8 455255 3ba4a90 206c0072 bcfb150 0 3ba9958 3ba9958 3ba9960 3ba9960 3ba9960 3ba9968 3ba9900 455255 3ba8100 5f5445 3ba9960 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba81c0 5f5445 3ba99a8 455255 3ba4a90 206c0072 3ba9958 3ba9958 3ba9960 3ba9960 3ba9960 3ba9968 3ba9958 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba9960 455255 3ba81c0 5f5445 3ba99a8 455255 3ba9958 3ba9958 3ba9960 3ba9960 3ba9960 3ba9968
L 1 15cb 1b000001 1 87c6 3ba4b58 3ba4b58 1af040 1af040 1af04c 3ba81c0 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba99a8 455255 3ba4a90 206c0072 bcfb150 0 1 b06c2885 0 5c0 170 20 3ba99a8 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba4a90 206c0072 bcfb150 0 bcfb148 376461 3ba81c0 3ba81c0 3ba81c8 5c0 170 20 3ba9900 455255 3ba4a90 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 bcfb150 0 bcfb148 376461 bcfb140 6e650065 3ba81c0 3ba81c0 3ba81c8 3ba99a8 3ba99a8 3ba99b0 3ba9900 455255 3ba4a00 206c0072 3ba4a90 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 bcfb150 0 bcfb148 376461 bcfb140 6e650065 3ba81c0 3ba81c0 3ba81c8 3ba99a8 3ba99a8 3ba99b0 3ba9900 455255 3ba4a00 206c0072 3ba99a8 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba4a90 206c0072 bcfb150 0 bcfb148 376461 3ba81c0 3ba81c0 3ba81c8 3ba99a8 3ba99a8 3ba99b0 3ba81c0 bcf43e8 bcfb8d0 bcfa7d0 3ba6f78 bceaf48 3ba1188 3ba1108 bcf7360 3ba71a8 0 bceb7c0 bce8e38 bcff9b0 3ba6488 bce8258 fb10 bcfbc68 bcfbc70 3ba99a8 455255 3ba4a90 206c0072 bcfb150 0 3ba81c0 3ba81c0 3ba81c8 3ba99a8 3ba99a8 3ba99b0
L 9d 13aa8 1b000001 2 885b 3ba4b58 3ba4b58 1afd74 1afd74 1afd80 3ba9960 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 3ba4a90 5f5445 bcfb150 0 bcfb148 376461 3bd8e0f 3bd8288 3bd0000 1afdb8 770ddae3 0 3ba4a90 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 bcfb150 0 bcfb148 376461 bcfb078 6e650065 3ba9960 3ba9960 3ba9968 1afdb8 770ddae3 0 3ba4a00 5f5445 bcfb150 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 bcfb148 376461 bcfb078 6e650065 bcfb080 3634203d 3ba9960 3ba9960 3ba9968 3ba4a90 3ba4a90 3ba4a98 3ba4a00 5f5445 bcfb100 0 bcfb150 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 bcfb148 376461 bcfb078 6e650065 bcfb080 3634203d 3ba9960 3ba9960 3ba9968 3ba4a90 3ba4a90 3ba4a98 3ba4a00 5f5445 bcfb100 0 3ba4a90 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 bcfb150 0 bcfb148 376461 bcfb078 6e650065 3ba9960 3ba9960 3ba9968 3ba4a90 3ba4a90 3ba4a98 3ba9960 bcf1bc8 bcf17c8 3ba0e48 3ba6f78 bceae28 bcfba38 bd5a0d8 bcf7360 3ba71a8 0 bceb760 bce8ea0 bcff9b0 3ba6488 bce8258 12358 bd65f80 bd66af0 3ba4a90 5f5445 bcfb150 0 bcfb148 376461 3ba9960 3ba9960 3ba9968 3ba4a90 3ba4a90 3ba4a98"#;

#[test]
fn pool_matches_original() {
    // iron3d.dll 0x2890, 0x2c10, 0x11020 and 0x5ba60 in s7m32-packed.log and s7m32-live.log.
    let pool = r#"P 0 3 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0
P 1 3 0 0 0 0 0 0 0 0 1 0 0 0 1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0
P 2 3 0 0 0 0 0 0 0 0 85002004 0 0 0 85002004 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0
P 3 3 0 0 0 0 0 0 0 0 ffffffff 0 0 0 ffffffff 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0
P 4 2 8 0 0 0 0 0 0 0 3c470d78 0 0 0 3c470100 0 1 2cd5 140 1 140 3c476000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3 100 0 104 0 108 0 3c476008 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 140 3c4760a0 3c476140 17 100 3c476000 104 3c476000 108 3c476008 6000 ab8f8d00 6008 3c476010 6010 3c476018 6018 3c476020 6020 3c476028 6028 3c476030 6030 3c476038 6038 3c476040 6040 3c476048 6048 3c476050 6050 3c476058 6058 3c476060 6060 3c476068 6068 3c476070 6070 3c476078 6078 3c476080 6080 3c476088 6088 3c476090 6090 3c476098 6098 0
P 5 2 8 0 222 3c474000 8 0 0 0 3c470d78 0 0 0 3c470100 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 222 3c474008 3c474008 4 100 3c474000 104 3c474000 108 3c474008 4000 acb9d500
P 6 2 8 0 80 3c474000 d0 ffff 0 0 3c470d78 0 0 0 3c470100 0 0 3c472080 3c472100 3c472200 3c472300 3c472400 3c472500 3c472600 3c472700 3c472800 3c472900 3c472a00 3c472b00 3c472c00 3c472d00 3c472e00 3c472f00 80 3c474000 3c4740d0 4 100 3c472000 104 3c472000 108 3c472008 2000 3c472000
P 7 2 8 0 8 3c474000 0 8000 1 0 3c470d78 0 0 0 3c470100 0 1 2cd5 140 1 140 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c472f00 8 3c474000 3c474000 3 100 0 104 0 108 0 3c472f08 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c472f80 8 3c472f80 3c472f80 13 100 3c472f00 104 3c472f00 108 3c472f08 2f00 3c472f00 2f08 3c472f10 2f10 3c472f18 2f18 3c472f20 2f20 3c472f28 2f28 3c472f30 2f30 3c472f38 2f38 3c472f40 2f40 3c472f48 2f48 3c472f50 2f50 3c472f58 2f58 3c472f60 2f60 3c472f68 2f68 3c472f70 2f70 3c472f78 2f78 0
P 8 2 8 0 104 3c474000 0 0 1 1 3c470d78 0 0 0 3c470100 0 2 2cd5 150 1 150 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 104 3c474000 3c474000 3 100 0 104 0 108 0 2d1e 150 1 150 3c479000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 22c 0 0 3 100 0 104 0 108 0 3c479008 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 37c 3c4790a0 3c479150 17 100 3c479000 104 3c479000 108 3c479008 9000 b3651900 9008 3c479010 9010 3c479018 9018 3c479020 9020 3c479028 9028 3c479030 9030 3c479038 9038 3c479040 9040 3c479048 9048 3c479050 9050 3c479058 9058 3c479060 9060 3c479068 9068 3c479070 9070 3c479078 9078 3c479080 9080 3c479088 9088 3c479090 9090 3c479098 9098 0
P 9 0 18 4 800 3c474000 60 0 0 0 3c470d78 0 0 0 3c474000 4 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 800 3c474060 3c474060 0
P a 0 18 4 800 3c474000 30 0 0 0 3c470d78 0 0 0 3c474000 2 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 800 3c474030 3c474030 0
P b 0 18 4 800 3c474000 10 2 0 0 3c470d78 0 0 0 3c476000 4 1 28f4 140 1 140 3c476000 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 800 3c474000 3c474010 1 4000 3c472100 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 940 3c476060 3c476140 1 4000 3c472100
P c 0 18 4 800 3c474000 0 0 1 1 3c470d78 0 0 0 3c479000 4 2 28f4 140 1 140 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 800 3c474000 3c474000 0 2943 140 1 140 3c479000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 928 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 a68 3c479060 3c479140 0
P d 0 18 4 800 3c474000 0 8000 1 0 3c470d78 0 0 0 3c472f00 4 1 28f4 140 1 140 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c472f00 800 3c474000 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c472f80 800 3c472f60 3c472f80 0
P e 0 18 4 800 3c474000 8 4 1 0 3c470d78 0 0 0 3c472200 1 1 28f4 140 1 140 0 3c474000 0 3c472200 0 0 0 0 0 0 0 0 0 0 0 0 0 800 3c474000 3c474008 1 4000 0 3c474000 0 3c472280 0 0 0 0 0 0 0 0 0 0 0 0 0 800 3c472218 3c472218 1 4000 0
P f 0 90 4 800 3c474000 8 2 1 0 3c470d78 0 0 0 3c479000 4 2 28f4 500 1 500 0 3c474000 3c472100 0 0 0 0 0 0 0 0 0 0 0 0 0 0 800 3c474000 3c474008 1 4000 0 2943 500 1 500 3c479000 3c474000 3c472100 0 0 0 0 0 0 0 0 0 0 0 0 0 0 800 0 0 1 4000 0 3c474000 3c472100 0 0 0 0 0 0 0 0 0 0 0 0 0 0 d00 3c479240 3c479500 1 4000 0
P 10 0 18 4 800 3c474000 8 0 3 0 3c470d78 0 0 0 0 4 2 28f4 140 1 140 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 800 3c474000 3c474008 1 4000 0 2943 140 1 140 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 800 0 0 1 4000 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 940 60 140 1 4000 0
P 11 0 18 4 800 3c474000 0 0 1 2 3c470d78 0 0 0 3c472400 1 1 28f4 140 1 140 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 800 3c474000 3c474000 0 0 0 0 0 3c472480 0 0 0 0 0 0 0 0 0 0 0 800 3c472418 3c472428 0
P 12 0 8 10000001 1 3c474000 0 0 0 0 3c470d78 0 0 0 3c476000 2 1 28f4 10 1 10 3c476000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1 3c474000 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 11 3c476010 3c476010 0
P 13 0 40 4000000 0 3c474000 0 0 0 0 3c470d78 0 0 0 3c474000 4000000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c474000 3c474000 0
P 14 0 8 0 0 3c474000 0 0 0 0 3c470d78 0 0 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c474000 3c474000 0
P 15 1 81 0 0 0 0 0 0 0 3c470d78 0 0 0 3c476000 0 1 2c22 81 1 90 3c476000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0
P 16 1 81 0 0 0 0 0 1 0 3c470d78 0 0 0 0 0 1 2c22 81 1 90 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0
P 17 1 80 0 0 3c474000 a00 0 0 0 3c470d78 0 0 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c474080 0 3c474a00 3c474a00 13 4080 3c474100 4100 3c474180 4180 3c474200 4200 3c474280 4280 3c474300 4300 3c474380 4380 3c474400 4400 3c474480 4480 3c474500 4500 3c474580 4580 3c474600 4600 3c474680 4680 3c474700 4700 3c474780 4780 3c474800 4800 3c474880 4880 3c474900 4900 3c474980 4980 0
P 18 1 49 0 0 3c474000 9f 0 0 0 3c470d78 0 0 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c474050 3c47409f 0
P 19 1 11 0 0 3c474000 30 0 0 0 3c470d78 0 0 0 3c474000 0 0 0 0 3c474018 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c474030 3c474030 1 4018 0
P 1a 1 11 0 101 3c474000 10 2 0 0 3c470d78 0 0 0 3c476000 0 1 2cd5 3d0 1 3d0 3c476000 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 101 3c474000 3c474010 1 4000 3c472100 0 3c474000 3c476018 0 0 0 0 0 0 0 0 0 0 0 0 0 4d1 3c4761e0 3c4763d0 14 4000 3c472100 6018 3c476030 6030 3c476048 6048 3c476060 6060 3c476078 6078 3c476090 6090 3c4760a8 60a8 3c4760c0 60c0 3c4760d8 60d8 3c4760f0 60f0 3c476108 6108 3c476120 6120 3c476138 6138 3c476150 6150 3c476168 6168 3c476180 6180 3c476198 6198 3c4761b0 61b0 3c4761c8 61c8 0
P 1b 1 11 0 101 3c474000 0 0 1 1 3c470d78 0 0 0 3c479000 0 2 2cd5 3d0 1 3d0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 101 3c474000 3c474000 0 2d1e 3d0 1 3d0 3c479000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 229 0 0 0 0 0 3c479018 0 0 0 0 0 0 0 0 0 0 0 0 0 5f9 3c4791e0 3c4793d0 13 9018 3c479030 9030 3c479048 9048 3c479060 9060 3c479078 9078 3c479090 9090 3c4790a8 90a8 3c4790c0 90c0 3c4790d8 90d8 3c4790f0 90f0 3c479108 9108 3c479120 9120 3c479138 9138 3c479150 9150 3c479168 9168 3c479180 9180 3c479198 9198 3c4791b0 91b0 3c4791c8 91c8 0
P 1c 1 11 0 101 3c474000 8 8000 1 0 3c470d78 0 0 0 3c472f00 0 1 2cd5 3d0 1 3d0 0 3c474000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c472f00 101 3c474000 3c474008 1 4000 0 3c474000 0 3c472f18 0 0 0 0 0 0 0 0 0 0 0 0 3c472f80 101 3c472f78 3c472f80 5 2f18 3c472f30 2f30 3c472f48 2f48 3c472f60 2f60 0 4000 0
P 1d 1 11 0 101 3c474000 0 0 1 2 3c470d78 0 0 0 3c472400 0 1 2cd5 3d0 1 3d0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 101 3c474000 3c474000 0 0 0 0 0 3c472480 0 0 0 0 0 0 0 0 0 0 0 101 3c472418 3c472428 0
P 1e 1 11 0 ffffffff 3c474000 0 0 0 1 3c470d78 0 0 0 3c476000 0 1 2cd5 100003c0 1 100003c0 3c476000 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 ffffffff 3c474000 3c474000 0 0 0 3c476018 0 0 0 0 0 0 0 0 0 0 0 0 0 100004e7 3c4761e0 4c4763c0 13 6018 3c476030 6030 3c476048 6048 3c476060 6060 3c476078 6078 3c476090 6090 3c4760a8 60a8 3c4760c0 60c0 3c4760d8 60d8 3c4760f0 60f0 3c476108 6108 3c476120 6120 3c476138 6138 3c476150 6150 3c476168 6168 3c476180 6180 3c476198 6198 3c4761b0 61b0 3c4761c8 61c8 0
P 1f 1 ffffffe1 0 0 3c474000 0 0 0 0 3c470d78 0 0 0 0 0 1 2c22 ffffffe1 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c474000 3c474000 0
P 20 1 ffffffff 0 0 3c474000 0 0 0 0 3c470d78 0 0 0 0 0 1 2c22 ffffffff 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c474000 3c474000 0
P 21 1 0 0 0 3c474000 0 0 0 0 3c470d78 2c37 0 90109024 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c474000 3c474000 0
P 22 1 8 0 0 3c474000 0 0 3 0 3c470d78 2d65 1 8 0 0 2 2cd5 140 1 140 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 3c474000 3c474000 0 2d1e 140 1 140 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 8 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 140 a0 140 0
P 23 1 40 0 80 3c474000 0 0 3 0 3c470d78 2d65 1 40 0 0 2 2cd5 a08 1 a10 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 80 3c474000 3c474000 0 2d1e a08 1 a10 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 80 0 0 0 0 0 0 0 0 0 0 40 0 0 0 0 0 0 0 0 a88 500 a08 0"#;
    assert_eq!(pool.lines().count(), 36);
    for (index, row) in pool.lines().enumerate() {
        check_pool(row, index);
    }

    assert_eq!(LIVE.lines().count(), 3);
    for (index, row) in [0, 1, 0x9d].into_iter().zip(LIVE.lines()) {
        check_live(row, index);
    }
}

#[test]
#[ignore = "requires native iron3d.dll pool vectors and AutoDemo snapshots"]
fn pool_matches_original_full() {
    for (env, count, check) in [
        ("FPARKAN_S7M32_PACKED", 2372, check_pool as fn(&str, usize)),
        ("FPARKAN_S7M32_LIVE", 158, check_live),
    ] {
        let path = std::env::var_os(env).unwrap_or_else(|| panic!("set {env}"));
        let text = std::fs::read_to_string(path).unwrap();
        if env == "FPARKAN_S7M32_LIVE" {
            cleanup::check_lifetimes(&text);
        }
        let mut rows = text.lines();
        for index in 0..count {
            check(rows.next().unwrap(), index);
        }
        assert_eq!(rows.next(), None);
    }
}
