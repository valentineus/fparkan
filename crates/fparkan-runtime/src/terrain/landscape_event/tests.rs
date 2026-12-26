use super::*;

#[path = "tests/live.rs"]
pub(crate) mod live;

const PARENT: u32 = 0x1000_0000;
const CHILD: u32 = 0xc001_c0de;
const AREA: u32 = 0x1000_8000;
const GRID: u32 = 0x1000_9000;
const ROWS: u32 = 0x1000_a000;
const SECONDARY: u32 = 0x1000_b000;

fn nz(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value).unwrap()
}

fn heap(width: u32, height: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(PARENT, vec![0; 0x7bec / 4]);
    heap.blocks.insert(GRID, vec![0; 10]);
    let cells = width.wrapping_mul(height);
    heap.blocks.insert(ROWS, vec![0; (cells * 3) as usize]);
    for (address, value) in [
        (PARENT + 0x7be8, AREA),
        (PARENT + 0x7b5c, GRID),
        (PARENT + 0x7b6c, ROWS),
        (GRID + 0x14, 0x3f80_0000),
        (GRID + 0x18, 0x3f80_0000),
        (GRID + 0x1c, width),
        (GRID + 0x20, height),
        (GRID + 0x24, cells),
    ] {
        heap.set_word(address, value, 0);
    }
    for row in 0..cells {
        let data = 0x7100_0000 + row * 0x100;
        heap.blocks.insert(data, vec![0xabad_1dea; 8]);
        heap.set_word(ROWS + 12 * row, data, 0);
        heap.set_word(ROWS + 12 * row + 8, 8, 0);
    }
    heap
}

struct Host {
    mesh: OwnedPoseMesh,
    sphere: [u32; 4],
    matrix: [u32; 16],
    class: u32,
    query: u32,
    calls: Vec<u32>,
    allocation: u32,
    fail: bool,
    external: bool,
    provider_calls: u32,
}

impl Host {
    fn new() -> Self {
        let mut mesh = OwnedPoseMesh::new();
        *mesh.view().root_world = [
            0,
            0xbf80_0000,
            0,
            0x4080_0000,
            0x3f80_0000,
            0,
            0,
            0x40a0_0000,
            0,
            0,
            0x3f80_0000,
            0x40c0_0000,
            0,
            0,
            0,
            0x3f80_0000,
        ];
        Self {
            mesh,
            sphere: [0x4000_0000, 0x4040_0000, 0x4080_0000, 0x3f00_0000],
            matrix: [0; 16],
            class: 4,
            query: 0x8000_0000,
            calls: Vec::new(),
            allocation: 0,
            fail: false,
            external: false,
            provider_calls: 0,
        }
    }
}

impl LandscapeEventHost for Host {
    fn area_event(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        area: u32,
        child: u32,
        event: u32,
    ) -> u32 {
        assert_eq!((area, child), (AREA, CHILD));
        assert!(event <= 3);
        self.calls.push(0x1354e);
        let mut allocate =
            |host: &mut Host, heap: &mut Heap, bytes, rva| host.allocate(heap, bytes, rva);
        let mut delete = |host: &mut Host, heap: &mut Heap, address, rva| {
            host.delete(heap, address, rva);
            0
        };
        let mut kind = |host: &mut Host, _: &mut Heap, child| {
            assert_eq!(child, CHILD);
            host.calls.push(0x13575);
            host.class
        };
        let mut object_id =
            |_: &mut Host, _: &mut Heap, _: u32| -> u32 { panic!("unexpected ArealMap object ID") };
        let mut queue = |_: &mut Host, _: &mut Heap| -> u32 { panic!("unexpected ArealMap queue") };
        let mut system =
            |_: &mut Host, _: &mut Heap, _: u32| -> u32 { panic!("unexpected ArealMap system") };
        let mut query = |_: &mut Host, _: &mut Heap, _: u32, _: u32, _: &mut u32| -> u32 {
            panic!("unexpected ArealMap query")
        };
        let mut log = |_: &mut Host, _: &mut Heap, _: u32, _: u32, _: u32| -> u32 {
            panic!("unexpected ArealMap log")
        };
        let mut notify = |_: &mut Host, _: &mut Heap, _: u32, _: u32, _: u32| -> u32 {
            panic!("unexpected ArealMap notification")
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
        assert_eq!(child, CHILD);
        self.calls.push(0x13575);
        self.class
    }

    fn query_interface(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        child: u32,
        iid: u32,
    ) -> (u32, u32) {
        assert_eq!((child, iid), (CHILD, 0x18));
        self.calls.push(0x13598);
        (self.query, SECONDARY)
    }

    fn child_matrix(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        child: u32,
        selector: u32,
    ) -> [u32; 16] {
        assert_eq!((child, selector), (CHILD, 0));
        self.calls.push(0x135a8);
        self.matrix
    }

    fn sphere_binding(&mut self, secondary: NonZeroU32) -> LandscapeSphereBinding<'_> {
        assert_eq!(secondary.get(), SECONDARY);
        self.calls.push(0x13616);
        if self.external {
            LandscapeSphereBinding::External(self)
        } else {
            LandscapeSphereBinding::AniMesh {
                mesh: &mut self.mesh,
                sphere: &self.sphere,
            }
        }
    }

    fn allocate(&mut self, heap: &mut Heap, bytes: u32, _: u32) -> u32 {
        self.calls.push(0xa);
        let ordinal = self.allocation;
        self.allocation += 1;
        if self.fail {
            return 0;
        }
        let addr = 0x7200_0000 + ordinal * 0x1000;
        heap.blocks
            .insert(addr, vec![0; bytes.next_multiple_of(4) as usize / 4]);
        addr
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, _: u32) {
        self.calls.push(0xd);
        if address != 0 {
            assert!(heap.blocks.remove(&address).is_some());
        }
    }
}

impl LandscapeSphereProvider for Host {
    fn sphere(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        secondary: NonZeroU32,
        mode: u32,
        output: &mut [u32; 4],
    ) {
        assert_eq!((secondary.get(), mode), (SECONDARY, 2));
        assert_eq!(*output, [0; 4]);
        self.provider_calls += 1;
        *output = self.sphere;
    }
}

#[test]
fn moving_mesh_uses_live_root_and_shared_rows() {
    let mut heap = heap(8, 8);
    let mut host = Host::new();
    let mut errno = 0x55ac_00ff;
    let mut stack = X87Stack::EMPTY;
    let mut receiver = LandscapeReceiver::new(&mut heap, &mut errno, nz(PARENT));
    receiver.event(nz(CHILD), 0, &mut stack, &mut host);
    receiver.event(nz(CHILD), 1, &mut stack, &mut host);
    assert_eq!(
        host.calls.iter().filter(|&&call| call == 0x13616).count(),
        2
    );
    assert_eq!(errno, 0x55ac_00ff);
    assert_eq!(stack.tags, 0xffff);
    assert_eq!(*host.mesh.view().root_world.get(3).unwrap(), 0x4080_0000);
    assert_eq!(heap.word(ROWS + 20 * 12 + 4, 0), 0);
}

#[test]
fn common_classes_skip_queries_and_fallback_uses_matrix() {
    let mut heap = heap(2, 2);
    let mut host = Host::new();
    let mut errno = 0;
    let mut stack = X87Stack::EMPTY;
    host.class = 6;
    let mut receiver = LandscapeReceiver::new(&mut heap, &mut errno, nz(PARENT));
    receiver.event(nz(CHILD), 0, &mut stack, &mut host);
    assert_eq!(host.calls, [0x1354e, 0x13575, 0x13575]);
    host.calls.clear();
    host.class = 4;
    host.query = 0;
    receiver.event(nz(CHILD), 1, &mut stack, &mut host);
    assert!(host
        .calls
        .starts_with(&[0x1354e, 0x13575, 0x13575, 0x13598, 0x135a8]));
    assert!(!host.calls.contains(&0x13616));
}

#[test]
fn external_interface_supplies_world_sphere() {
    let mut heap = heap(8, 8);
    let mut host = Host::new();
    host.external = true;
    let mut errno = 0;
    let mut stack = X87Stack::EMPTY;
    let result = LandscapeReceiver::new(&mut heap, &mut errno, nz(PARENT)).event(
        nz(CHILD),
        1,
        &mut stack,
        &mut host,
    );
    assert_eq!(result, 2);
    assert_eq!(host.provider_calls, 1);
    assert_eq!(host.calls, [0x1354e, 0x13575, 0x13575, 0x13598, 0x13616]);
    for row in 0..64 {
        let in_bounds = matches!(row, 10 | 11 | 18 | 19);
        assert_eq!(heap.word(ROWS + row * 12 + 4, 0), u32::from(in_bounds));
        if in_bounds {
            let data = heap.word(ROWS + row * 12, 0);
            assert_eq!(heap.word(data, 0), CHILD);
        }
    }
}

fn words(line: &str, prefix: &str) -> Vec<u32> {
    line.strip_prefix(prefix)
        .unwrap_or_else(|| panic!("expected {prefix} in {line}"))
        .split_ascii_whitespace()
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect()
}

// The native fixture owns all 64 rows. Object identities are mapped to CHILD.
fn replay_heap(input: &[u32]) -> Heap {
    let mut heap = heap(8, 8);
    for (index, &word) in input[..6].iter().enumerate() {
        let offset = [4, 8, 0x14, 0x18, 0x1c, 0x20][index];
        heap.set_word(GRID + offset, word, 0);
    }
    for row in 0..64 {
        let data = 0x7100_0000 + row * 0x100;
        let block = heap.blocks.get_mut(&data).unwrap();
        for (slot, word) in block.iter_mut().enumerate() {
            *word = data + slot as u32;
        }
    }
    heap.set_word(ROWS + 20 * 12 + 4, 4, 0);
    let data = 0x7100_0000 + 20 * 0x100;
    heap.set_word(data + 4, CHILD, 0);
    heap.set_word(data + 12, CHILD, 0);
    heap
}

#[test]
#[ignore = "requires Terrain/ArealMap/AniMesh GOG native replay TSV"]
fn landscape_body_matches_native_replay() {
    let path = std::env::var_os("FPARKAN_TERRAIN_LANDSCAPE_BODY_REPLAY")
        .expect("set FPARKAN_TERRAIN_LANDSCAPE_BODY_REPLAY to terrain-native.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text.lines();
    let input = words(lines.next().unwrap(), "INPUT ");
    assert_eq!(input.len(), 45);
    assert_eq!(&input[4..9], &[8, 8, 0x120, 0x20, 0x1fa2]);
    let mut heap = replay_heap(&input);
    let mut expected_heap = heap.clone();
    let mut host = Host::new();
    host.sphere.copy_from_slice(&input[9..13]);
    let mut errno = None;
    for event in 0..2 {
        let fields = words(lines.next().unwrap(), "E ");
        assert_eq!(fields.len(), 18);
        let &[number, eax, cw, sw, tags, mxcsr, errno_before, errno_after, sphere_eax, sx, sy, sz, radius, ref order @ ..] =
            fields.as_slice()
        else {
            panic!("invalid event record {fields:?}");
        };
        assert_eq!(number, event);
        assert_eq!((cw, mxcsr), (0x7f, input[8]));
        assert_eq!(*errno.get_or_insert(errno_before), errno_before);
        let mut errno_value = errno.unwrap();
        *host.mesh.view().root_world = input[13 + event as usize * 16..29 + event as usize * 16]
            .try_into()
            .unwrap();
        let mut stack = X87Stack {
            status: input[6 + event as usize] as u16,
            ..X87Stack::EMPTY
        };
        let mut sphere_stack = stack;
        let mut bounds = [0; 4];
        let root = *host.mesh.view().root_world;
        let actual_sphere_eax =
            mesh_sphere_14580(&host.sphere, &root, 2, &mut bounds, &mut sphere_stack);
        assert_eq!(actual_sphere_eax, sphere_eax, "event {event}");
        assert_eq!(bounds, [sx, sy, sz, radius], "event {event}");
        host.calls.clear();
        let actual_eax = LandscapeReceiver::new(&mut heap, &mut errno_value, nz(PARENT)).event(
            nz(CHILD),
            event,
            &mut stack,
            &mut host,
        );
        assert_eq!(actual_eax, eax, "event {event}");
        assert_eq!(errno_value, errno_after, "event {event}");
        assert_eq!(
            (u32::from(stack.status), u32::from(stack.tags)),
            (sw, tags),
            "event {event}"
        );
        assert_eq!(host.calls, order, "event {event}");
        errno = Some(errno_value);
        for row in 0..64 {
            let row_fields = words(lines.next().unwrap(), "R ");
            assert_eq!(row_fields.len(), 12);
            let &[number, index, count, limit, ref data @ ..] = row_fields.as_slice() else {
                panic!("invalid row {row_fields:?}");
            };
            assert_eq!((number, index, limit), (event, row, 8));
            let data_addr = 0x7100_0000 + row * 0x100;
            assert_eq!(expected_heap.word(ROWS + row * 12, 0), data_addr);
            expected_heap.set_word(ROWS + row * 12 + 4, count, 0);
            expected_heap
                .blocks
                .get_mut(&data_addr)
                .unwrap()
                .copy_from_slice(data);
        }
        assert_eq!(heap, expected_heap, "heap after event {event}");
    }
    assert_eq!(lines.next(), Some("DONE 2"));
    assert!(lines.next().is_none());
}
