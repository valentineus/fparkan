use super::*;
use fparkan_x87::{fld32, terrain::packet_distance_on_stack};

const VERTICES: [[u32; 3]; 10] = [
    [0, 0, 0],
    [0x3f800000, 0x40000000, 0x40400000],
    [0x40200000, 0xc1080000, 0x41000000],
    [0x7f812346, 0x40a00000, 0x41800000],
    [0x43370ad1, 0x43723ae1, 0xc2f00100],
    [0x00800000, 0x80000000, 0x00000001],
    [0x7f7fffff, 0x7f7fffff, 0xff7fffff],
    [0x43fa2492, 0x443bf497, 0x423d0506],
    [0x3f800000, 0, 0],
    [0x40400000, 0, 0],
];

const EYES: [[u32; 3]; 8] = [
    [0, 0, 0],
    [0x3f800000, 0x40000000, 0x40400000],
    [0x43fa2492, 0x443bf497, 0x423d0506],
    [0x40400000, 0x40a00000, 0x41800000],
    [0x7fc12345, 0x443bf497, 0x423d0506],
    [0x3f000001, 0xc0400000, 0x80000001],
    [0x7f800000, 0x3f800000, 0xff800000],
    [0x00800000, 0, 0x80000000],
];

const INITIAL_KEYS: [u32; 8] = [
    0x41300000, 0x41000000, 0x40c00000, 0x40800000, 0x40400000, 0x40000000, 0x3f800000, 0x3e800000,
];

const PACKET: u32 = 0x12345678;
const NO_INSERT: u32 = 0xffffffff;

#[derive(Clone, Copy, Debug)]
struct Case {
    direct: bool,
    eye: usize,
    vertex: usize,
    depth: u32,
    alpha: u32,
    count: u32,
}

#[derive(Clone, Copy, Debug)]
struct Expected {
    status: u16,
    tags: u16,
    scratch: u32,
    mxcsr: u32,
    position: u32,
    key: u32,
    count: u32,
}

fn run(case: Case, expected: Expected) -> X87Stack {
    let mut queue = SortedPackets::new_1f8b0();
    for (i, key) in INITIAL_KEYS
        .into_iter()
        .take(case.count as usize)
        .enumerate()
    {
        queue.insert_26d50(i as u32, [i as u32, key]).unwrap();
    }
    assert_eq!(queue.count, case.count);
    let mut expected_pairs = queue.pairs.clone();
    let capacity = queue.capacity;
    let mut stack = X87Stack::EMPTY;
    stack.st = [fld32(1.0); 8];
    for _ in 0..case.depth {
        stack.fld_m32(0x3f800000);
    }
    let mut scratch = 0xdead1234;
    let mut mxcsr = 0x1fa0;
    let mut calls = 0;
    let mut distance = |stack: &mut X87Stack| {
        calls += 1;
        packet_distance_on_stack(
            stack,
            VERTICES[case.vertex],
            EYES[case.eye],
            &mut scratch,
            &mut mxcsr,
        );
    };
    if case.direct {
        distance(&mut stack);
        assert_eq!(
            (expected.position, expected.key, expected.count),
            (NO_INSERT, 0, 0)
        );
        assert_eq!(calls, 1);
    } else {
        let al = queue
            .submit_25b40_stack(&mut stack, PACKET, case.alpha, distance)
            .unwrap();
        assert_eq!(al, 0, "{case:?} AL");
        assert_eq!(
            calls,
            u32::from(expected.position != NO_INSERT),
            "{case:?} distance calls"
        );
        if expected.position != NO_INSERT {
            let index = expected.position as usize;
            let count = case.count as usize;
            expected_pairs.copy_within(index..count, index + 1);
            expected_pairs[index] = [PACKET, expected.key];
        } else {
            assert_eq!(expected.key, 0);
        }
    }
    assert_eq!(queue.count_1e470(), expected.count, "{case:?} count");
    assert_eq!(queue.capacity, capacity, "{case:?} capacity");
    assert_eq!(queue.pairs, expected_pairs, "{case:?} array");
    assert_eq!(stack.status, expected.status, "{case:?} status");
    assert_eq!(stack.tags, expected.tags, "{case:?} tags");
    assert_eq!(scratch, expected.scratch, "{case:?} scratch");
    assert_eq!(mxcsr, expected.mxcsr, "{case:?} MXCSR");
    stack
}

#[test]
fn packet_queue_stack_distance_from_original() {
    // s7j7c-stack.txt, D, eye=0, ix=0/1 and depth=0.
    for (vertex, st0, status, tags, scratch) in [
        (0, 0xffffc000000000000000u128, 0x3801, 0xbfff, 0x7f800000),
        (1, 0x4000ef6c000000000000u128, 0x3800, 0x3fff, 0x3e88d000),
    ] {
        let case = Case {
            direct: true,
            eye: 0,
            vertex,
            depth: 0,
            alpha: 0x3f800000,
            count: 0,
        };
        let expected = Expected {
            status,
            tags,
            scratch,
            mxcsr: 0x1fa0,
            position: NO_INSERT,
            key: 0,
            count: 0,
        };
        let stack = run(case, expected);
        assert_eq!(stack.st[0], st0.to_le_bytes()[..10], "{case:?} ST(0)");
    }
}

#[test]
fn packet_queue_stack_submit_from_original() {
    // s7j7c-stack.txt, S, eye=0, ix=2 and count0=8.
    for (depth, alpha, status, tags, scratch, position, key, count) in [
        (0, 0x3f800000, 0x0000, 0xffff, 0x3dab9000, 0, 0x413eff50, 9),
        (0, 0x00000000, 0x4000, 0xffff, 0xdead1234, NO_INSERT, 0, 8),
        (0, 0x80000000, 0x4000, 0xffff, 0xdead1234, NO_INSERT, 0, 8),
        (0, 0x00000001, 0x0002, 0xffff, 0x3dab9000, 0, 0x413eff50, 9),
        (0, 0x7fc00000, 0x4501, 0xffff, 0xdead1234, NO_INSERT, 0, 8),
        (0, 0x7f800001, 0x4501, 0xffff, 0xdead1234, NO_INSERT, 0, 8),
        (0, 0xff800000, 0x0000, 0xffff, 0x3dab9000, 0, 0x413eff50, 9),
        (0, 0xbf000000, 0x0000, 0xffff, 0x3dab9000, 0, 0x413eff50, 9),
        (4, 0x3f800000, 0x6541, 0xc0ff, 0xffc00000, 3, 0xffc00000, 9),
        (4, 0x00000001, 0x6543, 0xc0ff, 0xffc00000, 3, 0xffc00000, 9),
        (7, 0x3f800000, 0x4d41, 0xff03, 0xffc00000, 3, 0xffc00000, 9),
        (8, 0x3f800000, 0x4541, 0xc000, 0xdead1234, NO_INSERT, 0, 8),
    ] {
        let case = Case {
            direct: false,
            eye: 0,
            vertex: 2,
            depth,
            alpha,
            count: 8,
        };
        let expected = Expected {
            status,
            tags,
            scratch,
            mxcsr: 0x1fa0,
            position,
            key,
            count,
        };
        run(case, expected);
    }
}

fn hex(word: &str) -> u32 {
    u32::from_str_radix(word, 16).unwrap()
}

fn real(word: &str) -> Real {
    assert_eq!(word.len(), 20);
    std::array::from_fn(|i| u8::from_str_radix(&word[2 * i..2 * i + 2], 16).unwrap())
}

#[test]
#[ignore = "requires the complete original GOG s7j7c-stack.txt capture"]
fn terrain_packet_stack_matches_original() {
    let path = std::env::var("FPARKAN_PACKET_STACK").expect("FPARKAN_PACKET_STACK");
    let trace = std::fs::read_to_string(path).unwrap();
    let mut counts = [0; 2];
    let mut lines = trace.lines();
    for line in lines.by_ref().take(3072) {
        let words: Vec<_> = line.split_whitespace().collect();
        assert_eq!(words.len(), 21);
        let direct = match words[0] {
            "D" => true,
            "S" => false,
            _ => panic!("unknown operation in {line}"),
        };
        let case = Case {
            direct,
            eye: hex(words[1]) as usize,
            vertex: hex(words[2]) as usize,
            depth: hex(words[3]),
            alpha: hex(words[4]),
            count: hex(words[5]),
        };
        let expected = Expected {
            status: hex(words[6]).try_into().unwrap(),
            tags: hex(words[7]).try_into().unwrap(),
            scratch: hex(words[8]),
            mxcsr: hex(words[9]),
            position: hex(words[18]),
            key: hex(words[19]),
            count: hex(words[20]),
        };
        let stack = run(case, expected);
        let registers: [Real; 8] = std::array::from_fn(|i| real(words[10 + i]));
        assert_eq!(stack.st, registers, "{case:?} x87 registers");
        counts[usize::from(!direct)] += 1;
    }
    assert_eq!(counts, [480, 2592]);
    assert_eq!(lines.next(), Some("OK 1/1"));
    assert_eq!(lines.next(), None);
    eprintln!(
        "matched 3072 x87 states, {} distances and {} submits",
        counts[0], counts[1]
    );
}
