use std::sync::Arc;

use super::{scene, tree};
use crate::ngi32::driver::Heap;

const BASE: u32 = 0x3a870000;
const T: u32 = BASE + 0x254;
const D: u32 = BASE + 0x1020;
const V: u32 = BASE + 0x1820;
const N: u32 = BASE + 0x3020;
const E: u32 = BASE + 0x7000;
const CHILD: u32 = BASE + 0x6000;
const Q: u32 = BASE + 0x6200;
const OBJ: u32 = BASE + 0x6300;
const SYS: u32 = BASE + 0x6400;
const SEED: u32 = 0x87000000;

struct Callbacks {
    loss: u32,
    allocations: u32,
    kind: u32,
    id: u32,
    mode: u32,
    id_calls: u32,
    trace: Vec<u32>,
    log_calls: Vec<u32>,
}

impl Callbacks {
    fn allocate(&mut self, _: &mut Heap, bytes: u32, site: u32) -> u32 {
        assert!(matches!(site, 0x3c57 | 0x6486));
        let rounded = bytes.max(1).wrapping_add(15) & !15;
        self.trace.extend([0x39054, rounded]);
        let address = N + 0x500 * self.allocations;
        self.allocations += 1;
        if self.allocations == self.loss {
            0
        } else {
            address
        }
    }

    fn delete(&mut self, _: &mut Heap, pointer: u32, site: u32) -> u32 {
        assert!(matches!(site, 0x3d57 | 0x6526));
        assert_ne!(pointer, 0);
        self.trace.extend([0x39050, pointer]);
        0x774488dd
    }

    fn kind(&mut self, _: &mut Heap, child: u32) -> u32 {
        assert_eq!(child, CHILD);
        self.trace.extend([0x2c, child, self.kind]);
        self.kind
    }

    fn object_id(&mut self, _: &mut Heap, child: u32) -> u32 {
        assert_eq!(child, CHILD);
        let value = match self.id_calls {
            0 => self.id,
            1 => self.id ^ 0x5a00008d,
            _ => panic!("unexpected additional ID query"),
        };
        self.id_calls += 1;
        self.trace.extend([0x24, child, value]);
        value
    }

    fn get_queue(&mut self, _: &mut Heap) -> u32 {
        let q = if self.mode == 0 { 0 } else { Q };
        self.trace.extend([0x39100, q]);
        q
    }

    fn system(&mut self, _: &mut Heap, q: u32) -> u32 {
        assert_eq!(q, Q);
        let object = if self.mode == 1 { 0 } else { OBJ };
        self.trace.extend([0x30, q, object]);
        object
    }

    fn query(&mut self, _: &mut Heap, object: u32, interface: u32, out: &mut u32) -> u32 {
        assert_eq!((object, interface, *out), (OBJ, 0x302, 0));
        if self.mode != 3 {
            *out = if self.mode == 6 { u32::MAX } else { SYS };
        }
        let result = match self.mode {
            2 => 0,
            5 => 0x80000000,
            _ => 1,
        };
        self.trace.extend([interface, object, result, *out]);
        result
    }

    fn log_call(&mut self, _: &mut Heap, method: u32, this: u32, argument: u32) -> u32 {
        assert_eq!(this, 0x10043420);
        self.log_calls.push(method);
        match method {
            0x2d360 => assert_eq!(argument, 0),
            0x2ced0 | 0x2d0f0 => self.trace.extend([method, argument]),
            _ => panic!("unknown log method {method:#x}"),
        }
        this
    }

    fn notify(&mut self, _: &mut Heap, slot: u32, area: u32, id: u32) -> u32 {
        assert_eq!((area, id), (BASE, self.id));
        self.trace.extend([slot, area, id]);
        match slot {
            0xb0 => 0xcafe0012,
            0xb4 => 0xcafe0003,
            _ => panic!("unknown notify slot {slot:#x}"),
        }
    }
}

fn words(heap: &Heap, address: u32, count: usize) -> &[u32] {
    &heap.blocks[&BASE][((address - BASE) / 4) as usize..][..count]
}

fn state(heap: &Heap) -> Vec<u32> {
    let mut state = Vec::with_capacity(231);
    for (address, count) in [(T, 11), (D, 48), (V, 12), (N, 80), (N + 0x500, 80)] {
        state.extend_from_slice(words(heap, address, count));
    }
    state
}

fn check_vector(row: &str, index: usize) {
    let mut fields = row.split_ascii_whitespace();
    let family = fields.next().unwrap();
    let values: Vec<_> = fields
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect();
    let (op, x, y, loss, kind, event, id, mode, n, cn, ci, step, body) =
        match (family, values.as_slice()) {
            ("T", &[op, x, y, loss, n, cn, ci, step, ref body @ ..]) => {
                (op, x, y, loss, 0, 0, 0, 0, n, cn, ci, step, body)
            }
            ("U", &[op, kind, event, id, mode, n, cn, ci, step, ref body @ ..]) => {
                (op, 0, 0, 0, kind, event, id, mode, n, cn, ci, step, body)
            }
            _ => panic!("invalid vector {index}: {row}"),
        };
    let (nodes, output) = body.split_at(n as usize * 5);
    let &[eax, thrown, len, ref tail @ ..] = output else {
        panic!("missing output, vector {index}: {row}");
    };
    let (expected_trace, tail) = tail.split_at(len as usize);
    let (&changes, tail) = tail.split_first().unwrap();
    let (patches, exception) = tail.split_at(changes as usize * 2);

    let mut heap = Heap::default();
    heap.blocks
        .insert(BASE, (0..0x8000 / 4).map(|i| SEED + i * 4).collect());
    heap.map_module(0x1003d23c, Arc::from(&b"MAttay<T>::Insert()\0"[..]));
    heap.map_module(0x1003d2a8, Arc::from(&b"InsertToArray() Fail...\n\0"[..]));
    for (i, value) in [
        0x100393d0, 0x10039224, n, cn, D, step, 0x10039360, n, ci, V, step,
    ]
    .into_iter()
    .enumerate()
    {
        heap.set_word(T + i as u32 * 4, value, 0);
    }
    for (i, node) in nodes.chunks_exact(5).enumerate() {
        for (offset, &value) in [0, 4, 8, 12].into_iter().zip(&node[..4]) {
            heap.set_word(D + i as u32 * 16 + offset, value, 0);
        }
        heap.set_word(V + i as u32 * 4, node[4], 0);
    }
    let mut expected_state = state(&heap);
    for patch in patches.chunks_exact(2) {
        let i = patch[0] as usize;
        assert_ne!(
            expected_state[i], patch[1],
            "redundant patch in vector {index}: {row}"
        );
        expected_state[i] = patch[1];
    }

    let mut ctx = Callbacks {
        loss,
        allocations: 0,
        kind,
        id,
        mode,
        id_calls: 0,
        trace: Vec::new(),
        log_calls: Vec::new(),
    };
    let mut allocate = Callbacks::allocate;
    let mut delete = Callbacks::delete;
    let mut get_queue = Callbacks::get_queue;
    let mut system = Callbacks::system;
    let mut query = Callbacks::query;
    let result = match (family, op) {
        ("T", 0x7940) => Ok(tree::compare_7940(x, y)),
        ("T", 0x12690) => tree::unused_12690(&mut heap, T, E, &mut ctx, &mut allocate, &mut delete),
        ("T", 0x24fc0) => Ok(tree::find_24fc0(&heap, T, x, y)),
        ("T", 0x24e50) => {
            tree::insert_24e50(&mut heap, T, x, y, E, &mut ctx, &mut allocate, &mut delete)
        }
        ("T", 0x25860) => Ok(tree::unlink_25860(&mut heap, T, x, y)),
        ("U", 0x14580) => Ok(scene::get_system_14580(
            &mut heap,
            &mut ctx,
            &mut get_queue,
            &mut system,
            &mut query,
        )),
        ("U", 0x1f660) => scene::scene_event_1f660(
            &mut heap,
            BASE,
            CHILD,
            event,
            E,
            &mut ctx,
            &mut allocate,
            &mut delete,
            &mut Callbacks::kind,
            &mut Callbacks::object_id,
            &mut get_queue,
            &mut system,
            &mut query,
            &mut Callbacks::log_call,
            &mut Callbacks::notify,
        ),
        _ => panic!("unknown operation {op:#x}, vector {index}: {row}"),
    };
    let (returned, did_throw) = match result {
        Ok(eax) => {
            assert!(
                exception.is_empty(),
                "missing exception, vector {index}: {row}"
            );
            for (i, &word) in words(&heap, E, 66).iter().enumerate() {
                assert_eq!(
                    word,
                    SEED + (E - BASE) + i as u32 * 4,
                    "vector {index}: {row}"
                );
            }
            (eax, 0)
        }
        Err(record) => {
            assert_eq!(
                exception.len(),
                15,
                "unexpected exception, vector {index}: {row}"
            );
            assert_eq!(
                record,
                exception[..6],
                "exception record, vector {index}: {row}"
            );
            ctx.trace.extend([0x3904c, heap.word(E + 4, 0)]);
            let mut expected = [0; 66];
            expected[..9].copy_from_slice(&exception[6..]);
            expected[65] = SEED;
            assert_eq!(
                words(&heap, E, 66),
                expected,
                "exception object, vector {index}: {row}"
            );
            (0xfceccccc, 1)
        }
    };
    assert_eq!(
        (returned, did_throw),
        (eax, thrown),
        "vector {index}: {row}"
    );
    assert_eq!(ctx.trace, expected_trace, "trace, vector {index}: {row}");
    let expected_log: &[u32] = if expected_trace
        .windows(2)
        .any(|pair| pair[0] == 0x2ced0 && matches!(pair[1], 0x1003eda4 | 0x1003edb8))
    {
        &[0x2d360, 0x2ced0, 0x2d0f0, 0x2ced0]
    } else {
        &[]
    };
    assert_eq!(
        ctx.log_calls, expected_log,
        "log dispatch, vector {index}: {row}"
    );
    for (word, (actual, expected)) in state(&heap).into_iter().zip(expected_state).enumerate() {
        assert_eq!(
            actual, expected,
            "vector {index}: {row}\nstate word {word:#x}: actual {actual:#010x}, expected {expected:#010x}"
        );
    }
}

#[test]
fn areal_tree_vectors() {
    // ArealMap.dll tree and scene entry points in s7m30-tree.log and s7m30-event.log.
    let tree = r#"T 7940 0 0 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 0 0 0 0
T 7940 0 1 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 ffffffff 0 0 0
T 7940 0 80000000 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 ffffffff 0 0 0
T 7940 1 0 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 1 0 0 0
T 7940 80000000 0 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 1 0 0 0
T 24fc0 0 0 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 ffffffff 0 0 0
T 24e50 337a320 0 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 0 0 0 1 b 0
T 25860 0 0 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 ffffffff 0 0 0
T 12690 0 0 1 1 1 11 10 1 ffffffff ffffffff ffffffff 337a320 fceccccc 1 4 39054 120 3904c 8 1 7 2 e06d7363 1 3 19930520 3a877000 1003a53c 10039be0 8 65736e49 6f547472 61727241 20292879 6c696146 a2e2e2e 0
T 12690 0 0 0 1 11 1 10 1 ffffffff ffffffff ffffffff 337a320 1 0 4 39054 50 39050 3a871820 5 2 2 7 2 8 12 9 3a873020 47 337a320
T 12690 0 0 1 1 11 1 10 1 ffffffff ffffffff ffffffff 337a320 fceccccc 1 4 39054 50 3904c 8 0 e06d7363 1 3 19930520 3a877000 1003a53c 10039be0 8 65736e49 6f547472 61727241 20292879 6c696146 a2e2e2e 0
T 12690 0 0 1 1 1 1 10 1 ffffffff ffffffff ffffffff 337a320 fceccccc 1 4 39054 50 3904c 8 0 e06d7363 1 3 19930520 3a877000 1003a53c 10039be0 8 65736e49 6f547472 61727241 20292879 6c696146 a2e2e2e 0
T 12690 0 0 2 1 1 1 10 1 ffffffff ffffffff ffffffff 337a320 fceccccc 1 8 39054 50 39050 3a871820 39054 120 3904c 8 4 7 2 8 12 9 3a873020 47 337a320 e06d7363 1 3 19930520 3a877000 1003a53c 10039be0 8 65736e49 6f547472 61727241 20292879 6c696146 a2e2e2e 0
T 24fc0 81000000 0 0 1 3 3 2 0 ffffffff ffffffff ffffffff 81000000 0 0 0 0
T 24e50 0 0 1 1 1 3 2 0 ffffffff ffffffff ffffffff 81000000 fceccccc 1 4 39054 40 3904c 8 1 7 2 e06d7363 1 3 19930520 3a877000 1003a53c 10039be0 8 65736e49 6f547472 61727241 20292879 6c696146 a2e2e2e 0
T 24e50 0 0 0 1 3 1 2 0 ffffffff ffffffff ffffffff 81000000 1 0 4 39054 10 39050 3a871820 b 2 2 7 2 8 4 9 3a873020 d 1 f 0 10 0 11 ffffffff 12 ffffffff 47 81000000 48 0
T 24e50 0 0 1 1 3 1 2 0 ffffffff ffffffff ffffffff 81000000 fceccccc 1 4 39054 10 3904c 8 0 e06d7363 1 3 19930520 3a877000 1003a53c 10039be0 8 65736e49 6f547472 61727241 20292879 6c696146 a2e2e2e 0
T 12690 0 0 0 1 1 1 2 0 ffffffff ffffffff ffffffff 81000000 1 0 8 39054 10 39050 3a871820 39054 40 39050 3a871020 17 2 2 3 4 4 3a873520 7 2 8 4 9 3a873020 47 81000000 97 0 98 ffffffff 99 ffffffff 9a ffffffff 9b 1 9c ffffffff 9d ffffffff 9e ffffffff 9f 1 a0 ffffffff a1 ffffffff a2 ffffffff a3 1 a4 ffffffff a5 ffffffff a6 ffffffff
T 24e50 0 0 0 1 1 1 2 0 ffffffff ffffffff ffffffff 81000000 1 0 8 39054 10 39050 3a871820 39054 40 39050 3a871020 18 2 2 3 4 4 3a873520 7 2 8 4 9 3a873020 47 81000000 48 0 97 0 98 ffffffff 99 1 9a ffffffff 9b 0 9c 0 9d ffffffff 9e ffffffff 9f 1 a0 ffffffff a1 ffffffff a2 ffffffff a3 1 a4 ffffffff a5 ffffffff a6 ffffffff
T 24e50 0 0 1 1 1 1 2 0 ffffffff ffffffff ffffffff 81000000 fceccccc 1 4 39054 10 3904c 8 0 e06d7363 1 3 19930520 3a877000 1003a53c 10039be0 8 65736e49 6f547472 61727241 20292879 6c696146 a2e2e2e 0
T 12690 0 0 2 1 1 1 2 0 ffffffff ffffffff ffffffff 81000000 fceccccc 1 8 39054 10 39050 3a871820 39054 40 3904c 8 4 7 2 8 4 9 3a873020 47 81000000 e06d7363 1 3 19930520 3a877000 1003a53c 10039be0 8 65736e49 6f547472 61727241 20292879 6c696146 a2e2e2e 0
T 24e50 0 0 2 1 1 1 2 0 ffffffff ffffffff ffffffff 81000000 fceccccc 1 8 39054 10 39050 3a871820 39054 40 3904c 8 4 7 2 8 4 9 3a873020 47 81000000 e06d7363 1 3 19930520 3a877000 1003a53c 10039be0 8 65736e49 6f547472 61727241 20292879 6c696146 a2e2e2e 0
T 25860 0 1 0 3 5 5 2 1 ffffffff 1 2 81000000 0 0 ffffffff ffffffff 10000000 0 0 ffffffff ffffffff f0000000 1 0 0 1 d ffffffff
T 25860 0 2 0 3 5 5 2 1 ffffffff 1 2 81000000 0 0 ffffffff ffffffff 10000000 0 0 ffffffff ffffffff f0000000 2 0 0 1 e ffffffff
T 25860 2 ffffffff 0 3 5 5 2 0 ffffffff 1 1 81000000 2 0 ffffffff ffffffff 10000000 1 0 ffffffff ffffffff f0000000 2 0 0 1 14 ffffffff
T 24fc0 7fffffff 0 0 7 9 9 2 1 ffffffff 1 2 81000000 1 0 3 4 10000000 0 0 6 5 f0000000 0 1 ffffffff ffffffff 0 1 1 ffffffff ffffffff 7fffffff 0 2 ffffffff ffffffff ffffffff 0 2 ffffffff ffffffff 81000000 ffffffff 0 0 0
T 24e50 81000000 0 0 7 9 9 2 1 ffffffff 1 2 81000000 1 0 3 4 10000000 0 0 6 5 f0000000 0 1 ffffffff ffffffff 0 1 1 ffffffff ffffffff 7fffffff 0 2 ffffffff ffffffff ffffffff 0 2 ffffffff ffffffff 81000000 4 0 0 4 1b 0 1c 6 26 4 3f 81000000
T 12690 0 0 0 7 9 9 2 1 ffffffff 1 2 81000000 1 0 3 4 10000000 0 0 6 5 f0000000 0 1 ffffffff ffffffff 0 1 1 ffffffff ffffffff 7fffffff 0 2 ffffffff ffffffff ffffffff 0 2 ffffffff ffffffff 81000000 4 0 0 0
T 12690 0 0 0 8 8 a 2 0 ffffffff 1 2 81000000 1 0 ffffffff 4 10000000 0 0 6 5 f0000000 1 ffffffff ffffffff ffffffff 0 0 1 7 ffffffff 7fffffff 0 2 ffffffff ffffffff ffffffff 0 2 ffffffff ffffffff 81000000 0 4 ffffffff ffffffff 11111111 3 0 0 0
T 24e50 11111111 0 0 8 8 a 2 0 ffffffff 1 2 81000000 1 0 ffffffff 4 10000000 0 0 6 5 f0000000 1 ffffffff ffffffff ffffffff 0 0 1 7 ffffffff 7fffffff 0 2 ffffffff ffffffff ffffffff 0 2 ffffffff ffffffff 81000000 0 4 ffffffff ffffffff 11111111 3 0 0 4 17 0 18 7 2a 3 3e 11111111"#;
    let events = r#"U 14580 0 0 0 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 0 0 2 39100 0 0
U 14580 0 0 0 1 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 0 0 5 39100 3a876200 30 3a876200 0 0
U 14580 0 0 0 2 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 0 0 9 39100 3a876200 30 3a876200 3a876300 302 3a876300 0 3a876400 0
U 14580 0 0 0 3 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 0 0 9 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 0 0
U 14580 0 0 0 4 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 3a876400 0 9 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 0
U 14580 0 0 0 5 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 3a876400 0 9 39100 3a876200 30 3a876200 3a876300 302 3a876300 80000000 3a876400 0
U 14580 0 0 0 6 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 ffffffff 0 9 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 ffffffff 0
U 1f660 0 0 1500000c 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 0 0 3 2c 3a876000 0 0
U 1f660 5 1 1500000c 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 5 0 3 2c 3a876000 5 0
U 1f660 a 0 1500000c 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 0 0 5 2c 3a876000 a 39100 0 0
U 1f660 a 0 1500000c 4 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 0 0 f 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 1500000c 0
U 1f660 a 1 1500000c 4 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 cafe0012 0 1b 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 1500000c 24 3a876000 4f000081 2ced0 1003eda4 2d0f0 4f000081 2ced0 1003edac b0 3a870000 1500000c 2 b 0 3b 1500000c
U 1f660 a 3 1500000c 4 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 ffffffff 0 f 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 1500000c 0
U 1f660 a 4 1500000c 4 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 4 0 f 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 1500000c 0
U 1f660 10a 0 1500000c 0 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 10a 0 3 2c 3a876000 10a 0
U 1f660 a 3 0 4 1 11 11 10 1 ffffffff ffffffff ffffffff 337a320 1 0 f 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 0 0
U 1f660 a 1 81000000 4 1 3 3 2 0 ffffffff ffffffff ffffffff 81000000 0 0 f 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 81000000 0
U 1f660 a 1 f0000000 4 1 1 1 2 0 ffffffff ffffffff ffffffff 81000000 cafe0012 0 23 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 f0000000 24 3a876000 aa00008d 2ced0 1003eda4 2d0f0 aa00008d 2ced0 1003edac 39054 10 39050 3a871820 39054 40 39050 3a871020 b0 3a870000 f0000000 18 2 2 3 4 4 3a873520 7 2 8 4 9 3a873020 47 81000000 48 f0000000 97 0 98 ffffffff 99 ffffffff 9a 1 9b 0 9c 0 9d ffffffff 9e ffffffff 9f 1 a0 ffffffff a1 ffffffff a2 ffffffff a3 1 a4 ffffffff a5 ffffffff a6 ffffffff
U 1f660 a 3 81000000 4 1 3 3 2 0 ffffffff ffffffff ffffffff 81000000 cafe0003 0 1b 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 81000000 24 3a876000 db00008d 2ced0 1003edb8 2d0f0 db00008d 2ced0 1003edc0 b4 3a870000 81000000 1 b 1
U 1f660 a 1 f0000000 4 3 5 5 2 0 ffffffff 1 2 81000000 0 0 ffffffff ffffffff 10000000 0 0 ffffffff ffffffff f0000000 2 0 f 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 f0000000 0
U 1f660 a 3 10000000 4 3 5 5 2 0 ffffffff 1 2 81000000 0 0 ffffffff ffffffff 10000000 0 0 ffffffff ffffffff f0000000 cafe0003 0 1b 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 10000000 24 3a876000 4a00008d 2ced0 1003edb8 2d0f0 4a00008d 2ced0 1003edc0 b4 3a870000 10000000 3 d ffffffff f 1 10 ffffffff
U 1f660 a 3 81000000 4 3 5 5 2 0 ffffffff 1 2 81000000 0 0 ffffffff ffffffff 10000000 0 0 ffffffff ffffffff f0000000 cafe0003 0 1b 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 81000000 24 3a876000 db00008d 2ced0 1003edb8 2d0f0 db00008d 2ced0 1003edc0 b4 3a870000 81000000 1 b 1
U 1f660 a 3 fffffffe 4 3 5 5 2 0 ffffffff 1 2 81000000 0 0 ffffffff ffffffff 10000000 0 0 ffffffff ffffffff f0000000 ffffffff 0 f 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 fffffffe 0
U 1f660 a 1 0 4 3 5 5 2 1 ffffffff 1 2 81000000 0 0 ffffffff ffffffff 10000000 0 0 ffffffff ffffffff f0000000 cafe0012 0 1b 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 0 24 3a876000 5a00008d 2ced0 1003eda4 2d0f0 5a00008d 2ced0 1003edac b0 3a870000 0 8 2 4 7 4 11 3 17 0 18 1 19 ffffffff 1a ffffffff 3e 0
U 1f660 a 1 f0000000 4 3 5 5 2 0 ffffffff 1 2 81000000 0 0 ffffffff ffffffff 10000000 3 0 ffffffff ffffffff f0000000 cafe0012 0 1b 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 f0000000 24 3a876000 aa00008d 2ced0 1003eda4 2d0f0 aa00008d 2ced0 1003edac b0 3a870000 f0000000 1 13 0
U 1f660 a 1 81000000 4 7 9 9 2 1 ffffffff 1 ffffffff 81000000 1 0 3 ffffffff 10000000 1 ffffffff 6 5 f0000000 1 1 ffffffff ffffffff 0 1 ffffffff ffffffff ffffffff 7fffffff 0 2 ffffffff ffffffff ffffffff 0 2 ffffffff ffffffff 81000000 cafe0012 0 1b 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 81000000 24 3a876000 db00008d 2ced0 1003eda4 2d0f0 db00008d 2ced0 1003edac b0 3a870000 81000000 4 e 3 17 0 18 0 3e 81000000
U 1f660 a 3 81000000 4 7 9 9 2 0 ffffffff ffffffff 2 81000000 1 ffffffff ffffffff 4 10000000 0 0 6 5 f0000000 0 1 ffffffff ffffffff 0 0 1 ffffffff ffffffff 7fffffff 0 2 ffffffff ffffffff ffffffff 0 2 ffffffff ffffffff 81000000 cafe0003 0 1b 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 81000000 24 3a876000 db00008d 2ced0 1003edb8 2d0f0 db00008d 2ced0 1003edc0 b4 3a870000 81000000 1 b 1
U 1f660 a 2 0 4 7 9 9 2 0 ffffffff ffffffff 2 81000000 1 ffffffff ffffffff 4 10000000 0 0 6 5 f0000000 3 ffffffff ffffffff ffffffff 0 0 1 ffffffff ffffffff 7fffffff 0 2 ffffffff ffffffff ffffffff 0 2 ffffffff ffffffff 81000000 cafe0012 0 1b 2c 3a876000 a 39100 3a876200 30 3a876200 3a876300 302 3a876300 1 3a876400 24 3a876000 0 24 3a876000 5a00008d 2ced0 1003eda4 2d0f0 5a00008d 2ced0 1003edac b0 3a870000 0 3 d 3 17 0 18 0"#;
    for vectors in [tree, events] {
        for (index, row) in vectors.lines().enumerate() {
            check_vector(row, index);
        }
    }
}

#[test]
#[ignore = "requires the native ArealMap.dll tree and event vectors"]
fn areal_tree_matches_original_full() {
    for (env, count, family) in [
        ("FPARKAN_S7M30_TREE", 3766, 'T'),
        ("FPARKAN_S7M30_EVENT", 1989, 'U'),
    ] {
        let path = std::env::var_os(env).unwrap_or_else(|| panic!("set {env}"));
        let text = std::fs::read_to_string(path).unwrap();
        let mut rows = text.lines();
        for index in 0..count {
            let row = rows.next().unwrap();
            assert!(row.starts_with(family), "vector {index}: {row}");
            check_vector(row, index);
        }
        assert_eq!(rows.next(), Some(format!("OK {count}").as_str()));
        assert_eq!(rows.next(), None);
    }
}
