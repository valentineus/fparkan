//! Replay the captured landscape calls with the live typed mesh receiver.

use super::super::*;
use std::num::NonZeroU32;

fn words(text: &str) -> Vec<u32> {
    assert_eq!(text.len() % 8, 0);
    (0..text.len())
        .step_by(8)
        .map(|at| {
            let bytes = std::array::from_fn(|i| {
                u8::from_str_radix(&text[at + i * 2..at + i * 2 + 2], 16).unwrap()
            });
            u32::from_le_bytes(bytes)
        })
        .collect()
}

fn array<const N: usize>(text: &str) -> [u32; N] {
    words(text).try_into().unwrap()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    index: usize,
    pointer: u32,
    count: u32,
    capacity: u32,
    data: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    descriptors: [u32; 192],
    rows: Vec<Row>,
}

impl Snapshot {
    fn parse(descriptors: &str, rows: &str) -> Self {
        let descriptors: [u32; 192] = array(descriptors);
        let words = words(rows);
        let mut tail = words.as_slice();
        let mut rows = Vec::<Row>::new();
        while !tail.is_empty() {
            assert!(tail.len() >= 4);
            let (index, pointer, count, capacity) = (tail[0] as usize, tail[1], tail[2], tail[3]);
            assert!(index < 64 && rows.last().is_none_or(|row| row.index < index));
            assert_eq!(
                &descriptors[index * 3..index * 3 + 3],
                &[pointer, count, capacity]
            );
            let end = 4 + capacity as usize;
            assert!(tail.len() >= end && pointer != 0);
            rows.push(Row {
                index,
                pointer,
                count,
                capacity,
                data: tail[4..end].to_vec(),
            });
            tail = &tail[end..];
        }
        Self { descriptors, rows }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct GridEvent {
    pub(crate) header: [u32; 50],
    grid: [u32; 9],
    before: Snapshot,
    after: Snapshot,
}

#[derive(Clone, Debug)]
pub(crate) struct GridPair {
    pub(crate) events: [GridEvent; 2],
}

/// Load the independently captured grid pairs in their recorded order.
pub(crate) fn load_pairs() -> Vec<GridPair> {
    let path = std::env::var_os("FPARKAN_TERRAIN_LANDSCAPE_GRID_REPLAY")
        .expect("set FPARKAN_TERRAIN_LANDSCAPE_GRID_REPLAY to terrain-grid.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    let mut events = Vec::new();
    for line in text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let f: Vec<_> = line.split('\t').collect();
        assert_eq!(f.len(), 9);
        assert_eq!(f[0], "event");
        let pair: usize = f[1].parse().unwrap();
        let kind: usize = f[2].parse().unwrap();
        assert_eq!((pair, kind), (events.len() / 2, events.len() % 2));
        let event = GridEvent {
            header: array(f[3]),
            grid: array(f[4]),
            before: Snapshot::parse(f[5], f[7]),
            after: Snapshot::parse(f[6], f[8]),
        };
        assert_eq!(&event.header[10..15], &[2, 2, 4, 4, 0x007f]);
        assert_eq!(&event.grid[7..9], &[8, 8]);
        if kind == 1 {
            let previous: &GridEvent = events.last().unwrap();
            assert_eq!(previous.after, event.before);
            assert_eq!(previous.grid, event.grid);
            assert_eq!(&previous.header[..7], &event.header[..7]);
        }
        events.push(event);
    }
    assert_eq!(events.len(), 4);
    let mut events = events.into_iter();
    let mut pairs = Vec::new();
    while let Some(first) = events.next() {
        pairs.push(GridPair {
            events: [first, events.next().unwrap()],
        });
    }
    pairs
}

/// The captured descriptors and touched backing remain live across both calls.
/// Identity substitutions apply to object IDs in row contents and receiver slots.
pub(crate) struct GridFixture {
    pair: GridPair,
    heap: Heap,
    errno: u32,
    parent: NonZeroU32,
    child: NonZeroU32,
    secondary: NonZeroU32,
    next: usize,
}

impl GridFixture {
    pub(crate) fn new(
        pair: &GridPair,
        parent: NonZeroU32,
        child: NonZeroU32,
        secondary: NonZeroU32,
    ) -> Self {
        let first = &pair.events[0];
        let h = &first.header;
        assert_eq!((h[7], h[8], h[9]), (4, 1, h[2] + 4));
        let mut heap = Heap::default();
        assert!(heap
            .blocks
            .insert(parent.get(), vec![0; 0x7bec / 4])
            .is_none());
        assert!(heap.blocks.insert(h[5], first.grid.to_vec()).is_none());
        assert!(heap
            .blocks
            .insert(h[6], first.before.descriptors.to_vec())
            .is_none());
        for (offset, value) in [(0x7be8, h[4]), (0x7b5c, h[5]), (0x7b6c, h[6])] {
            heap.set_word(parent.get() + offset, value, 0);
        }
        let mut fixture = Self {
            pair: pair.clone(),
            heap,
            errno: h[18],
            parent,
            child,
            secondary,
            next: 0,
        };
        for row in &first.before.rows {
            let data = fixture.identities(&row.data);
            assert!(fixture.heap.blocks.insert(row.pointer, data).is_none());
        }
        fixture
    }

    fn identities(&self, words: &[u32]) -> Vec<u32> {
        let h = &self.pair.events[0].header;
        words
            .iter()
            .map(|&word| {
                if word == h[1] {
                    self.child.get()
                } else if word == h[3] {
                    self.parent.get()
                } else {
                    word
                }
            })
            .collect()
    }

    fn check_snapshot(&self, snapshot: &Snapshot) {
        let h = &self.pair.events[0].header;
        for (index, &word) in snapshot.descriptors.iter().enumerate() {
            assert_eq!(
                self.heap.word(h[6] + 4 * index as u32, 0),
                word,
                "descriptor word {index}"
            );
        }
        for row in &snapshot.rows {
            assert_eq!(
                self.heap.blocks[&row.pointer],
                self.identities(&row.data),
                "row {}",
                row.index
            );
        }
    }

    /// Run with the caller's live mesh and arithmetic state. Borrowed geometry
    /// may differ from the grid capture while the touched cells remain equal.
    pub(crate) fn event(
        &mut self,
        kind: u32,
        mesh: &mut OwnedPoseMesh,
        stack: &mut X87Stack,
        mxcsr: u32,
        native_geometry: bool,
    ) {
        assert_eq!(
            kind as usize, self.next,
            "out-of-order terrain notification"
        );
        let event = &self.pair.events[self.next];
        let h = &event.header;
        assert_eq!(
            [
                u32::from(stack.status),
                u32::from(stack.tags),
                mxcsr,
                self.errno
            ],
            h[15..19],
            "event {kind} entry"
        );
        assert_eq!((h[14], h[19]), (0x007f, 0x007f));
        let root = *mesh.view().root_world;
        if native_geometry {
            assert_eq!(root, h[30..46], "event {kind} root");
        }
        let sphere: [u32; 4] = h[26..30].try_into().unwrap();
        let mut sphere_stack = *stack;
        let mut world = [0; 4];
        let sphere_eax = mesh_sphere_14580(&sphere, &root, 2, &mut world, &mut sphere_stack);
        assert_eq!(sphere_eax, h[25], "event {kind} sphere EAX");
        if native_geometry || root == h[30..46] {
            assert_eq!(world, h[46..50], "event {kind} sphere");
        }
        self.check_snapshot(&event.before);
        let mut host = GridHost {
            event,
            mesh,
            sphere,
            child: self.child,
            secondary: self.secondary,
            calls: Vec::new(),
        };
        let eax = LandscapeReceiver::new(&mut self.heap, &mut self.errno, self.parent)
            .event(self.child, kind, stack, &mut host);
        assert_eq!(eax, h[24], "event {kind} EAX");
        assert_eq!(host.calls, [0x1354e, 0x13575, 0x13575, 0x13598, 0x13616]);
        assert_eq!(
            [
                u32::from(stack.status),
                u32::from(stack.tags),
                mxcsr,
                self.errno
            ],
            h[20..24],
            "event {kind} return"
        );
        self.check_snapshot(&event.after);
        self.next += 1;
    }

    pub(crate) fn calls(&self) -> usize {
        self.next
    }
}

struct GridHost<'a> {
    event: &'a GridEvent,
    mesh: &'a mut OwnedPoseMesh,
    sphere: [u32; 4],
    child: NonZeroU32,
    secondary: NonZeroU32,
    calls: Vec<u32>,
}

impl LandscapeEventHost for GridHost<'_> {
    fn area_event(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        area: u32,
        child: u32,
        event: u32,
    ) -> u32 {
        assert_eq!((area, child), (self.event.header[4], self.child.get()));
        assert!(event <= 1);
        self.calls.push(0x1354e);
        let mut allocate =
            |_: &mut Self, _: &mut Heap, _: u32, _: u32| -> u32 { panic!("unexpected allocation") };
        let mut delete =
            |_: &mut Self, _: &mut Heap, _: u32, _: u32| -> u32 { panic!("unexpected release") };
        let mut kind = |host: &mut Self, _: &mut Heap, child| {
            assert_eq!(child, host.child.get());
            host.calls.push(0x13575);
            host.event.header[7]
        };
        let mut object_id =
            |_: &mut Self, _: &mut Heap, _: u32| -> u32 { panic!("unexpected object ID") };
        let mut queue = |_: &mut Self, _: &mut Heap| -> u32 { panic!("unexpected queue") };
        let mut system =
            |_: &mut Self, _: &mut Heap, _: u32| -> u32 { panic!("unexpected system") };
        let mut query = |_: &mut Self, _: &mut Heap, _: u32, _: u32, _: &mut u32| -> u32 {
            panic!("unexpected query")
        };
        let mut log = |_: &mut Self, _: &mut Heap, _: u32, _: u32, _: u32| -> u32 {
            panic!("unexpected log")
        };
        let mut notify = |_: &mut Self, _: &mut Heap, _: u32, _: u32, _: u32| -> u32 {
            panic!("unexpected notification")
        };
        fparkan_x87::arealmap::scene::scene_event_1f660(
            heap,
            area,
            child,
            event,
            0,
            self,
            &mut allocate,
            &mut delete,
            &mut kind,
            &mut object_id,
            &mut queue,
            &mut system,
            &mut query,
            &mut log,
            &mut notify,
        )
        .expect("class 4 returns before the ArealMap tree")
    }

    fn child_class(&mut self, _: &mut Heap, _: &mut X87Stack, child: u32) -> u32 {
        assert_eq!(child, self.child.get());
        self.calls.push(0x13575);
        self.event.header[7]
    }

    fn query_interface(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        child: u32,
        iid: u32,
    ) -> (u32, u32) {
        assert_eq!((child, iid), (self.child.get(), 0x18));
        self.calls.push(0x13598);
        (self.event.header[8], self.secondary.get())
    }

    fn child_matrix(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32, _: u32) -> [u32; 16] {
        panic!("unexpected fallback matrix")
    }

    fn sphere_binding(&mut self, secondary: NonZeroU32) -> LandscapeSphereBinding<'_> {
        assert_eq!(secondary, self.secondary);
        self.calls.push(0x13616);
        LandscapeSphereBinding::AniMesh {
            mesh: self.mesh,
            sphere: &self.sphere,
        }
    }

    fn allocate(&mut self, _: &mut Heap, _: u32, _: u32) -> u32 {
        panic!("unexpected allocation")
    }

    fn delete(&mut self, _: &mut Heap, _: u32, _: u32) {
        panic!("unexpected release")
    }
}

#[test]
#[ignore = "set FPARKAN_TERRAIN_LANDSCAPE_GRID_REPLAY to a local terrain-grid.tsv"]
fn landscape_grid_matches_live_native_calls() {
    let pairs = load_pairs();
    for pair in &pairs {
        let h = &pair.events[0].header;
        let nz = |word| NonZeroU32::new(word).unwrap();
        let mut fixture = GridFixture::new(pair, nz(h[3]), nz(h[1]), nz(h[9]));
        let mut mesh = OwnedPoseMesh::new();
        for (kind, event) in pair.events.iter().enumerate() {
            let h = &event.header;
            *mesh.view().root_world = h[30..46].try_into().unwrap();
            // Other game calls occur between these captures. Their entry state
            // is supplied independently, while the same terrain heap persists.
            let mut stack = X87Stack {
                status: h[15] as u16,
                tags: h[16] as u16,
                ..X87Stack::EMPTY
            };
            fixture.event(kind as u32, &mut mesh, &mut stack, h[17], true);
        }
        assert_eq!(fixture.calls(), 2);
    }
}
