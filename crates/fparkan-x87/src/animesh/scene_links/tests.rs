use super::*;

const BASE: u32 = 0x20000;
const PARENT: u32 = BASE + 0x100;
const CHILD: u32 = BASE + 0x400;
const PARENT_TABLE: u32 = BASE + 0x700;
const CHILD_TABLE: u32 = BASE + 0x780;
const LIST: u32 = BASE + 0x800;
const ALLOCATION: u32 = BASE + 0x900;
const ARENA_WORDS: usize = 1024;
const EVENT_WORDS: usize = 8;
const MAX_EVENTS: usize = 16;
const REQUEST_BYTES: usize = 6 * 4;
const RESPONSE_BYTES: usize = (2 + EVENT_WORDS * MAX_EVENTS + ARENA_WORDS) * 4;

struct Context {
    input: [u32; 6],
    events: Vec<[u32; EVENT_WORDS]>,
    allocations: u32,
    queries: u32,
}

impl Context {
    fn event(&mut self, event: [u32; EVENT_WORDS]) {
        assert!(self.events.len() < MAX_EVENTS);
        self.events.push(event);
    }

    fn allocate(&mut self, _: &mut Heap, bytes: u32, _: u32) -> u32 {
        let address = ALLOCATION + 0x80 * self.allocations;
        self.allocations += 1;
        self.event([5, bytes, address, 0, 0, 0, 0, 0]);
        address
    }

    fn release(&mut self, heap: &mut Heap, address: u32, _: u32) {
        self.event([
            6,
            address,
            heap.word(PARENT + 0x10, 0),
            heap.word(PARENT + 0x14, 0),
            heap.word(PARENT + 0x18, 0),
            0,
            0,
            0,
        ]);
    }

    fn query(&mut self, heap: &mut Heap, parent: u32, id: u32, out: &mut u32) -> u32 {
        assert_eq!((parent, id), (PARENT, 6));
        self.event([
            1,
            parent,
            id,
            *out,
            heap.word(PARENT + 0x14, 0),
            heap.word(CHILD + 8, 0),
            0,
            0,
        ]);
        self.queries += 1;
        let mode = self.input[5];
        if mode & (if self.queries == 1 { 4 } else { 8 }) == 0 {
            *out = PARENT;
        }
        if mode & (if self.queries == 1 { 1 } else { 2 }) != 0 {
            0
        } else {
            0x8000_0001
        }
    }

    fn set_parent(&mut self, heap: &mut Heap, child: u32, parent: u32, joint: u32) -> u32 {
        assert_eq!(child, CHILD);
        self.event([
            2,
            child,
            parent,
            joint,
            heap.word(CHILD + 8, 0),
            heap.word(CHILD + 0xc, 0),
            0,
            0,
        ]);
        heap.set_word(CHILD + 8, parent, 0);
        heap.set_word(CHILD + 0xc, joint, 0);
        0x1234_5678
    }

    fn notify(&mut self, heap: &mut Heap, this: u32, other: u32, kind: u32) -> u32 {
        assert!([PARENT, CHILD].contains(&this) && [PARENT, CHILD].contains(&other));
        self.event([
            3,
            this,
            other,
            kind,
            heap.word(PARENT + 0x14, 0),
            heap.word(CHILD + 8, 0),
            heap.word(CHILD + 0xc, 0),
            heap.word(CHILD + 0x128, 0),
        ]);
        0x6800_1000 | kind
    }

    fn dirty(&mut self, heap: &mut Heap, child: u32) -> u32 {
        assert_eq!(child, CHILD);
        self.event([4, child, 0, 0, 0, 0, 0, 0]);
        heap.set_word(CHILD + 0x11c, 1, 0);
        1
    }

    fn report(&mut self, _: &mut Heap, site: u32) -> u32 {
        self.event([7, site, 0, 0, 0, 0, 0, 0]);
        0x6800_0000 | site
    }
}

fn execute(input: [u32; 6]) -> Vec<u32> {
    assert!(input[0] <= 1 && input[1] <= input[2] && input[2] <= 10);
    let mut arena: Vec<_> = (0..ARENA_WORDS as u32).map(|i| 0xbaad_0000 + i).collect();
    let mut field = |address: u32, value: u32| arena[((address - BASE) / 4) as usize] = value;
    field(PARENT, PARENT_TABLE);
    field(CHILD, CHILD_TABLE);
    field(PARENT + 0x10, if input[4] & 4 == 0 { LIST } else { 0 });
    field(PARENT + 0x14, input[1]);
    field(PARENT + 0x18, input[2]);
    field(
        CHILD + 8,
        if input[5] & 16 != 0 {
            0x4433_9900
        } else if input[0] != 0 {
            PARENT
        } else {
            0
        },
    );
    field(CHILD + 0xc, 0x7712_3456);
    field(CHILD + 0x128, 0x6677_4422);
    field(CHILD + 0x12c, 0x8899_aabb);
    field(CHILD + 0x11c, 0);
    field(PARENT_TABLE, 0x1111_0000);
    field(PARENT_TABLE + 0x50, 0x1111_0050);
    field(CHILD_TABLE + 0xc, 0x2222_000c);
    field(CHILD_TABLE + 8, 0x2222_0008);
    field(CHILD_TABLE + 0x50, 0x2222_0050);
    field(CHILD_TABLE + 0x30, 0x2222_0030);
    for i in 0..10 {
        field(
            LIST + 4 * i,
            if i < input[1] && (i == input[3] || (input[4] & 1 != 0 && i == input[3] + 1)) {
                CHILD
            } else {
                0x1200_0000 + i
            },
        );
    }
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, arena);
    let mut context = Context {
        input,
        events: Vec::new(),
        allocations: 0,
        queries: 0,
    };
    let result = if input[0] == 0 {
        attach_child_17580(
            &mut heap,
            PARENT,
            CHILD,
            if input[4] & 2 != 0 { u32::MAX } else { 0 },
            CHILD,
            &mut context,
            |_, heap, child| Ok(heap.word(child + 8, 0)),
            |c, h, n, r| Ok(c.allocate(h, n, r)),
            |c, h, p, r| {
                c.release(h, p, r);
                Ok(())
            },
            |c, h, p, id, out| Ok(c.query(h, p, id, out)),
            |c, h, p, to, j| Ok(c.set_parent(h, p, to, j)),
            |c, h, p, q, k| Ok(c.notify(h, p, q, k)),
            |c, h, r| Ok(c.report(h, r)),
        )
    } else {
        detach_child_17680(
            &mut heap,
            PARENT,
            CHILD,
            CHILD,
            &mut context,
            |c, h, n, r| Ok(c.allocate(h, n, r)),
            |c, h, p, id, out| Ok(c.query(h, p, id, out)),
            |c, h, p, to, j| Ok(c.set_parent(h, p, to, j)),
            |c, h, p, q, k| Ok(c.notify(h, p, q, k)),
            |c, h, p| Ok(c.dirty(h, p)),
            |c, h, r| Ok(c.report(h, r)),
        )
    }
    .unwrap_or_else(|_: ()| panic!("unexpected host error"));
    let mut output = vec![result, context.events.len() as u32];
    for i in 0..MAX_EVENTS {
        output.extend_from_slice(context.events.get(i).unwrap_or(&[0; EVENT_WORDS]));
    }
    let arena = heap.blocks.remove(&BASE).unwrap();
    output.extend_from_slice(&arena);
    output
}

#[test]
fn attach_and_detach_preserve_events_and_state() {
    for operation in 0..=1 {
        for mode in 0..32 {
            let output = execute([operation, 3, 10, 1, 3, mode]);
            assert_eq!(output[0], if operation == 0 { 0x6800_1006 } else { 1 });
            assert!(output[1] >= 5);
        }
    }
}

#[test]
fn selected_native_link_vectors() {
    // AniMesh.dll +0x17580/+0x17680, captured with an already-parented child,
    // a failed second query, a missing child and a duplicate list entry.
    let vectors: &[([u32; 6], u32, &[[u32; EVENT_WORDS]])] = &[
        (
            [0, 10, 10, 0, 2, 18],
            0x6800_1006,
            &[
                [7, 0x22690, 0, 0, 0, 0, 0, 0],
                [5, 0x50, 0x20900, 0, 0, 0, 0, 0],
                [6, LIST, LIST, 10, 10, 0, 0, 0],
                [1, PARENT, 6, CHILD, 11, 0x4433_9900, 0, 0],
                [2, CHILD, PARENT, u32::MAX, 0x4433_9900, 0x7712_3456, 0, 0],
                [1, PARENT, 6, CHILD, 11, PARENT, 0, 0],
                [7, 0x22638, 0, 0, 0, 0, 0, 0],
                [3, PARENT, CHILD, 2, 11, PARENT, u32::MAX, 0x6677_4422],
                [3, CHILD, PARENT, 6, 11, PARENT, u32::MAX, 0x6677_4422],
            ],
        ),
        (
            [1, 3, 10, 1, 1, 0],
            1,
            &[
                [2, CHILD, 0, u32::MAX, PARENT, 0x7712_3456, 0, 0],
                [1, PARENT, 6, PARENT, 2, 0, 0, 0],
                [3, PARENT, CHILD, 3, 2, 0, u32::MAX, 0x6677_4422],
                [1, PARENT, 6, CHILD, 2, 0, 0, 0],
                [3, CHILD, PARENT, 7, 2, 0, u32::MAX, 0x6677_4422],
                [4, CHILD, 0, 0, 0, 0, 0, 0],
            ],
        ),
        (
            [1, 1, 10, 11, 0, 1],
            1,
            &[
                [7, 0x22730, 0, 0, 0, 0, 0, 0],
                [2, CHILD, 0, u32::MAX, PARENT, 0x7712_3456, 0, 0],
                [1, PARENT, 6, PARENT, 1, 0, 0, 0],
                [7, 0x226d8, 0, 0, 0, 0, 0, 0],
                [3, PARENT, CHILD, 3, 1, 0, u32::MAX, 0x6677_4422],
                [1, PARENT, 6, CHILD, 1, 0, 0, 0],
                [3, CHILD, PARENT, 7, 1, 0, u32::MAX, 0x6677_4422],
                [4, CHILD, 0, 0, 0, 0, 0, 0],
            ],
        ),
    ];
    for &(input, eax, events) in vectors {
        let output = execute(input);
        assert_eq!(
            (output[0], output[1]),
            (eax, events.len() as u32),
            "{input:?}"
        );
        for (actual, expected) in output[2..2 + events.len() * EVENT_WORDS]
            .chunks_exact(EVENT_WORDS)
            .zip(events)
        {
            assert_eq!(actual, expected, "{input:?}");
        }
    }
}

#[test]
#[ignore = "requires the original AniMesh.dll and the x86 scene-link oracle"]
fn scene_links_match_original() {
    use std::{path::PathBuf, process::Command};
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/animesh_scene_links.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut cases: Vec<[u32; 6]> = Vec::new();
    for operation in 0..=1 {
        for count in [0, 1, 3, 9, 10] {
            for capacity in [count, 10] {
                for pos in [0, 1, count / 2, count, 11] {
                    for flags in 0..8 {
                        if flags & 4 != 0 && count != 0 {
                            continue;
                        }
                        for mode in 0..32 {
                            cases.push([operation, count, capacity, pos, flags, mode]);
                        }
                    }
                }
            }
        }
    }
    let inputs: Vec<Vec<u8>> = cases
        .iter()
        .map(|case| {
            let mut bytes: Vec<_> = case.iter().flat_map(|v| v.to_le_bytes()).collect();
            bytes.resize(REQUEST_BYTES + RESPONSE_BYTES, 0);
            bytes
        })
        .collect();
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).current_dir(root);
    let results =
        crate::oracle::standalone_results(command, REQUEST_BYTES, RESPONSE_BYTES, &inputs);
    assert_eq!(results.len(), cases.len());
    for (case, (status, bytes)) in cases.into_iter().zip(results) {
        assert_eq!(status, 0, "case {case:?}");
        let actual: Vec<_> = bytes[REQUEST_BYTES..]
            .chunks_exact(4)
            .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
            .collect();
        let expected = execute(case);
        assert_eq!(actual.len(), expected.len(), "case {case:?}");
        if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "case {case:?}, word {i}: original {:#x}, Rust {:#x}",
                actual[i], expected[i]
            );
        }
    }
}
