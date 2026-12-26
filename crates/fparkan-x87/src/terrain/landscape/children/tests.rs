use super::*;

const LAND: u32 = 0x10000;
const GRID: u32 = 0x20000;
const ROW_A: u32 = 0x21000;
const ROW_B: u32 = 0x22000;
const DATA_A: u32 = 0x23000;
const DATA_B: u32 = 0x24000;
const POINT: u32 = 0x25000;
const OUT: u32 = 0x25100;
const CHILD: u32 = 0x30000;
const SECONDARY: u32 = 0x31000;
const INITIAL: u32 = 0x40000;
const ALLOC: u32 = 0x50000;
const FALLBACK: u32 = 0x70000;
const MATRIX: u32 = 0x71000;
const VALUES: [u32; 8] = [
    0xbf800000, 0, 0x3f000000, 0x3f800000, 0x3fc00000, 0x40200000, 0x40600000, 0x40a00000,
];
const SMALL: [u32; 4] = [0, 0x3f800000, 0x40000000, 0x40400000];
const RADII: [u32; 8] = [
    0x3e800000, 0x3f000000, 0x3f800000, 0x3fc00000, 0x40000000, 0xbe800000, 0xbf800000, 0xc0000000,
];
const Z_VALUES: [u32; 8] = [
    0, 0x3f000000, 0x3f800000, 0x40000000, 0xbf800000, 0x40400000, 0x7fc12345, 0x7f800000,
];
const VALUE_QUARTERS: [i32; 8] = [-4, 0, 2, 4, 6, 10, 14, 20];
const RADIUS_QUARTERS: [i32; 8] = [1, 2, 4, 6, 8, -1, -4, -8];
const SPHERES: [[u32; 4]; 4] = [
    [0, 0, 0, 0],
    [0x3f800000, 0x3f800000, 0x3f800000, 0x3f000000],
    [0x40000000, 0x3f800000, 0, 0x3f800000],
    [0x40400000, 0x40400000, 0x40000000, 0x3fc00000],
];
const MATRIX_POS: [[u32; 3]; 4] = [
    [0, 0, 0],
    [0x3f800000, 0x40000000, 0],
    [0x40000000, 0x3f800000, 0x3f800000],
    [0x40400000, 0x40400000, 0x40000000],
];
const EVENTS: usize = 128;
const SAMPLE: usize = 16;
const WORDS: usize = 9 + 2 * EVENTS + SAMPLE + 24 + 15 + 3;
const RESPONSE: usize = WORDS * 4 + 80;

fn put(heap: &mut Heap, address: u32, value: u32) {
    heap.set_word(address, value, 0);
}
fn get(heap: &Heap, address: u32) -> u32 {
    heap.word(address, 0)
}

struct Host {
    seed: u32,
    radius: bool,
    script: u32,
    depth: usize,
    secondary_seen: [bool; 2],
    matrix_seen: [bool; 2],
    nested_result: Option<u32>,
    nested_output_matches: bool,
    mutate_on_allocate: Option<(u32, u32)>,
    alias_allocation: Option<u32>,
    preserve_release: bool,
    cell: u32,
    queries: u32,
    spheres: u32,
    events: Vec<[u32; 2]>,
    allocations: u32,
    initial_capacity: u32,
    initial_present: bool,
    interface_base: Option<u32>,
}

impl Host {
    fn event(&mut self, kind: u32, id: u32) {
        self.events.push([kind, id]);
    }
}

impl LandscapeChildrenHost for Host {
    type Error = ();

    fn query(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        errno: &mut u32,
        child: u32,
        iid: u32,
        output: &mut Option<u32>,
    ) -> Result<u32, ()> {
        assert_eq!(iid, 0x18);
        let id = (child - CHILD) / 0x100;
        assert!(id < 4);
        self.event(1, id);
        self.queries += 1;
        if self.radius {
            if self.queries == 1 {
                if self.script % 4 == 0 {
                    put(heap, LAND + 0x7b70, ROW_B);
                    for row in 0..12 {
                        put(heap, DATA_A + row * 32, CHILD + ((id + 1) % 4) * 0x100);
                    }
                }
                if self.script % 7 == 0 {
                    put(heap, GRID + 0x20, 3);
                }
                if self.script % 17 == 0 {
                    self.depth += 1;
                    let result =
                        landscape_children_12200(heap, stack, errno, LAND, POINT, OUT, self)
                            .unwrap();
                    self.depth -= 1;
                    self.nested_result = Some(result);
                    self.nested_output_matches = get(heap, OUT) == get(heap, LAND + 0x7c0c);
                }
            }
            if (self.script + id * 3) % 5 == 0 {
                return Ok(0);
            }
            if !self.secondary_seen[self.depth] || self.script % 7 != 0 {
                *output = Some(SECONDARY + id * 0x100);
                self.secondary_seen[self.depth] = true;
            }
            return Ok(1);
        }
        if self.queries == 1 && self.seed % 4 == 0 {
            let row = ROW_A + self.cell * 12;
            put(heap, row + 4, (get(heap, row + 4) + 2) % 6);
        }
        if (self.seed + id * 3) % 5 == 0 {
            return Ok(0);
        }
        if let Some(base) = self.interface_base {
            *output = Some(if base == 0 { 0 } else { base + id * 0x100 });
        }
        Ok(1)
    }

    fn sphere(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        secondary: u32,
        mode: u32,
        output: &mut [u32; 4],
    ) -> Result<u32, ()> {
        assert_eq!(mode, 2);
        assert_eq!(*output, [0; 4]);
        let id = (secondary - SECONDARY) / 0x100;
        assert!(id < 4);
        self.event(2, id);
        self.spheres += 1;
        if self.radius {
            if (self.script + id) % 7 == 0 {
                return Ok(0);
            }
            *output = SPHERES[id as usize];
            if self.script % 11 == 0 && id == 2 {
                output[2] = 0x7fc12345;
            }
            if self.script % 13 == 0 && id == 3 {
                output[3] = 0xbf800000;
            }
            return Ok(self.script ^ id);
        }
        if self.spheres == 1 && self.seed % 3 == 0 {
            put(heap, LAND + 0x7b70, ROW_B);
        }
        if (self.seed + id) % 7 == 0 {
            return Ok(0);
        }
        *output = [
            SMALL[id as usize],
            SMALL[id as usize],
            0x7fc12345,
            [0, 0x3f800000, 0x40000000, 0x41200000][((self.seed + id) % 4) as usize],
        ];
        Ok(self.seed ^ id)
    }

    fn allocate(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        bytes: u32,
    ) -> Result<u32, ()> {
        if let Some((address, value)) = self.mutate_on_allocate.take() {
            put(heap, address, value);
        }
        if let Some(address) = self.alias_allocation.take() {
            return Ok(address);
        }
        let address = ALLOC + self.allocations * 0x1000;
        self.allocations += 1;
        assert!(bytes <= 0x1000);
        assert!(heap
            .blocks
            .insert(address, vec![0xcccccccc; bytes.div_ceil(4) as usize])
            .is_none());
        Ok(address)
    }

    fn release(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        address: u32,
    ) -> Result<(), ()> {
        if self.preserve_release {
            assert_eq!(address, INITIAL);
        } else {
            assert!(heap.blocks.remove(&address).is_some());
        }
        Ok(())
    }

    fn scene_children(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        scene: u32,
        output: u32,
    ) -> Result<u32, ()> {
        assert_eq!((scene, output), (LAND + 4, OUT));
        self.event(3, 0);
        put(heap, output, FALLBACK);
        Ok(0x12345678)
    }

    fn scene_matrix(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: &mut u32,
        child: u32,
        selector: u32,
        output: &mut u32,
    ) -> Result<u32, ()> {
        assert_eq!(selector, 0);
        let id = (child - CHILD) / 0x100;
        assert!(id < 4);
        self.event(4, id);
        if !self.matrix_seen[self.depth] {
            let y = VALUE_QUARTERS[((self.seed >> 3) & 7) as usize];
            let radius = RADIUS_QUARTERS[((self.seed >> 9) & 7) as usize];
            assert_eq!(*output, (y + radius).div_euclid(4) as u32);
        }
        if !self.matrix_seen[self.depth] || self.script % 5 != 0 {
            *output = MATRIX + id * 0x100;
            self.matrix_seen[self.depth] = true;
        }
        Ok(0x87654321 ^ self.script)
    }
}

fn setup(seed: u32, radius: bool) -> (Heap, Host) {
    let script = if radius { seed >> 12 } else { seed };
    let mut heap = Heap::default();
    for (base, words) in [
        (LAND, 0x7c18 / 4),
        (GRID, 9),
        (ROW_A, 36),
        (ROW_B, 36),
        (DATA_A, 96),
        (DATA_B, 96),
        (POINT, 7),
        (OUT, 1),
    ] {
        heap.blocks.insert(base, vec![0; words]);
    }
    for id in 0..4 {
        let matrix = MATRIX + id * 0x100;
        heap.blocks.insert(matrix, vec![0; 0x30 / 4]);
        for (axis, offset) in [0x0c, 0x1c, 0x2c].into_iter().enumerate() {
            put(&mut heap, matrix + offset, MATRIX_POS[id as usize][axis]);
        }
    }
    for (offset, value) in [(0x7b60, GRID), (0x7b70, ROW_A), (0x7c10, 2)] {
        put(&mut heap, LAND + offset, value);
    }
    for (offset, value) in [
        (4, 0),
        (8, 0),
        (0x14, 0x3f800000),
        (0x18, 0x3f800000),
        (0x1c, 3),
        (0x20, 4),
    ] {
        put(&mut heap, GRID + offset, value);
    }
    let x = seed as usize % 8;
    let y = (seed as usize / 8) % 8;
    let point = if radius {
        let mut z = Z_VALUES[((seed >> 6) & 7) as usize];
        if z == 0x7f800000 && script & 1 != 0 {
            z |= 0x80000000;
        }
        [
            VALUES[x],
            VALUES[y],
            z,
            VALUES[x],
            VALUES[y],
            z,
            RADII[((seed >> 9) & 7) as usize],
        ]
    } else {
        [
            VALUES[x],
            VALUES[y],
            0,
            if seed % 13 == 0 {
                0x42c60000
            } else {
                VALUES[x]
            },
            VALUES[y],
            0,
            match seed % 3 {
                0 => 0x80000000,
                1 => 0,
                _ => 0x7fc12345,
            },
        ]
    };
    for (i, value) in point.into_iter().enumerate() {
        put(&mut heap, POINT + 4 * i as u32, value);
    }
    put(&mut heap, OUT, 0x1234);
    let clamp =
        |i: usize, n: u32| (f32::from_bits(VALUES[i]).floor() as i32).clamp(0, n as i32 - 1) as u32;
    let cell = clamp(x, 3) * 4 + clamp(y, 4);
    for row in 0..12u32 {
        let count = if radius {
            (script + row * 2) % 3
        } else {
            (seed + row * 3) % 6
        };
        for (table, data, extra) in [(ROW_A, DATA_A, 0), (ROW_B, DATA_B, 1)] {
            put(&mut heap, table + row * 12, data + row * 32);
            put(
                &mut heap,
                table + row * 12 + 4,
                if extra == 0 {
                    count
                } else if radius {
                    (count + 1) % 3
                } else {
                    (count + 1) % 6
                },
            );
            put(&mut heap, table + row * 12 + 8, 8);
            for j in 0..8 {
                let id = (seed / 3 + row + j * 2 + extra) % 4;
                put(&mut heap, data + row * 32 + j * 4, CHILD + id * 0x100);
            }
        }
    }
    let cap = [0, 1, 3, 100][script as usize % 4];
    let present = script % 5 != 0;
    put(&mut heap, LAND + 0x7c14, cap);
    if present {
        heap.blocks
            .insert(INITIAL, vec![0xabcdef01; cap.max(1) as usize]);
        put(&mut heap, LAND + 0x7c0c, INITIAL);
    }
    (
        heap,
        Host {
            seed,
            radius,
            script,
            depth: 0,
            secondary_seen: [false; 2],
            matrix_seen: [false; 2],
            nested_result: None,
            nested_output_matches: false,
            mutate_on_allocate: None,
            alias_allocation: None,
            preserve_release: false,
            cell,
            queries: 0,
            spheres: 0,
            events: vec![],
            allocations: 0,
            initial_capacity: cap,
            initial_present: present,
            interface_base: Some(SECONDARY),
        },
    )
}

fn run(seed: u32) -> Vec<u8> {
    let radius = seed & 0x80000000 != 0;
    let seed = seed & 0x7fffffff;
    let (mut heap, mut host) = setup(seed, radius);
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let result = landscape_children_12200(
        &mut heap, &mut stack, &mut errno, LAND, POINT, OUT, &mut host,
    )
    .unwrap();
    let scratch = get(&heap, LAND + 0x7c0c);
    let count = get(&heap, LAND + 0x7c10);
    let cap = get(&heap, LAND + 0x7c14);
    let out = get(&heap, OUT);
    let token = if scratch == 0 {
        0
    } else if scratch == INITIAL {
        1
    } else {
        2
    };
    let out_token = if out == 0x1234 {
        3
    } else if out == FALLBACK {
        2
    } else if out == 0 {
        0
    } else {
        assert_eq!(out, scratch);
        1
    };
    let table = u32::from(get(&heap, LAND + 0x7b70) == ROW_B);
    let mut words = vec![
        result,
        count,
        cap,
        token,
        out_token,
        table,
        host.queries,
        host.spheres,
        host.events.len() as u32,
    ];
    assert!(host.events.len() <= EVENTS);
    words.extend(host.events.into_iter().flatten());
    words.resize(9 + EVENTS * 2, 0);
    let valid = if scratch == 0 {
        0
    } else {
        let initial = if host.initial_present {
            host.initial_capacity
        } else {
            0
        };
        if !radius && seed % 13 == 0 {
            initial
        } else {
            initial.max(count)
        }
    };
    for i in 0..SAMPLE as u32 {
        let value = if i < valid {
            get(&heap, scratch + i * 4)
        } else {
            0
        };
        let normalized = (0..4)
            .find(|id| value == CHILD + id * 0x100)
            .map_or(value, |id| 0x90000000 | id);
        words.push(normalized);
    }
    for row in 0..12 {
        for table in [ROW_A, ROW_B] {
            words.push(get(&heap, table + row * 12 + 4));
        }
    }
    words.push(get(&heap, GRID + 0x20));
    for row in 0..12 {
        let child = get(&heap, DATA_A + row * 32);
        let id = (child - CHILD) / 0x100;
        assert!(id < 4);
        words.push(id);
    }
    words.extend([
        host.nested_result.unwrap_or(u32::MAX),
        u32::from(host.nested_output_matches),
    ]);
    words.extend([errno, u32::from(stack.status), u32::from(stack.tags)]);
    let mut reply: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    reply.extend_from_slice(stack.st.as_flattened());
    assert_eq!(reply.len(), RESPONSE);
    reply
}

#[test]
fn point_queries_and_fallbacks() {
    for seed in 0..1024 {
        assert_eq!(run(seed).len(), RESPONSE);
    }
}

#[test]
fn ordered_radius_bounds_and_matrix_fallback() {
    // Each packet keeps its geometry and callback script independent.
    let cases = [
        (1, 1, 0, 0, 0),
        (3, 3, 1, 2, 4),
        (3, 3, 1, 2, 0),
        (3, 3, 1, 5, 7),
        (4, 4, 2, 7, 15),
        (3, 3, 6, 2, 10),
        (3, 3, 7, 2, 11),
        (5, 5, 7, 2, 12),
    ];
    let mut saw_matrix = false;
    let mut saw_sphere = false;
    let mut saw_multiple_cells = false;
    let mut saw_reentry = false;
    for (x, y, z, radius, script) in cases {
        let packet = 0x80000000 | x | y << 3 | z << 6 | radius << 9 | script << 12;
        let bytes = run(packet);
        let word = |i: usize| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap());
        let events = word(8) as usize;
        for i in 0..events {
            match word(9 + 2 * i) {
                2 => saw_sphere = true,
                4 => saw_matrix = true,
                _ => {}
            }
        }
        saw_multiple_cells |= word(6) > 2;
        let extra = 9 + 2 * EVENTS + SAMPLE + 24;
        saw_reentry |= word(extra + 13) != u32::MAX && word(extra + 14) == 1;
    }
    assert!(saw_matrix && saw_sphere && saw_multiple_cells && saw_reentry);
}

#[test]
fn reports_missing_interface() {
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    for (interface, rva) in [(None, 0x125fd), (Some(0), 0x12608)] {
        let (mut heap, mut host) = setup(2, false);
        host.interface_base = interface;
        assert_eq!(
            landscape_children_12200(
                &mut heap, &mut stack, &mut errno, LAND, POINT, OUT, &mut host
            ),
            Err(LandscapeChildrenError::UninitializedInterface { rva })
        );
        assert_eq!(host.spheres, 0);
    }
}

#[test]
fn append_preserves_live_and_captured_sources_across_allocation() {
    for captured in [false, true] {
        let (mut heap, mut host) = setup(1, false);
        let mut stack = X87Stack::EMPTY;
        let mut errno = 0;
        let original = CHILD + 0x100;
        let changed = CHILD + 0x200;
        put(&mut heap, POINT, original);
        put(&mut heap, LAND + 0x7c0c, 0);
        put(&mut heap, LAND + 0x7c10, 0);
        put(&mut heap, LAND + 0x7c14, 3);
        host.mutate_on_allocate = Some((POINT, changed));
        let source = if captured {
            ChildSource::Captured(original)
        } else {
            ChildSource::Slot(POINT)
        };
        append_child(
            &mut heap, &mut stack, &mut errno, LAND, 0, source, &mut host,
        )
        .unwrap();
        let list = get(&heap, LAND + 0x7c0c);
        assert_eq!(get(&heap, list), if captured { original } else { changed });
        assert_eq!(get(&heap, LAND + 0x7c10), 1);
    }
}

#[test]
fn child_lookup_returns_first_index_and_append_returns_old_count() {
    let (mut heap, mut host) = setup(1, false);
    let count = LAND + 0x7c10;
    let src = ChildSource::Captured(9);
    put(&mut heap, LAND + 0x7c0c, INITIAL);
    put(&mut heap, LAND + 0x7c14, 4);
    put(&mut heap, count, 1);
    heap.blocks.insert(INITIAL, vec![5, 0, 0, 0]);
    assert_eq!(find_child_16540(&heap, count, INITIAL, src), u32::MAX);
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    for expected in 1..=2 {
        assert_eq!(
            append_child_16430(&mut heap, &mut stack, &mut errno, LAND, src, &mut host).unwrap(),
            expected
        );
    }
    assert_eq!(find_child_16540(&heap, count, INITIAL, src), 1);
    assert_eq!(get(&heap, count), 3);
    put(&mut heap, count, u32::MAX);
    assert_eq!(find_child_16540(&heap, count, INITIAL, src), u32::MAX);
}

#[test]
fn growth_copies_overlapping_words_forward() {
    let (mut heap, mut host) = setup(1, false);
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    heap.blocks.insert(INITIAL, vec![1, 2, 3, 4, 5, 6, 7]);
    put(&mut heap, LAND + 0x7c0c, INITIAL);
    put(&mut heap, LAND + 0x7c10, 3);
    put(&mut heap, LAND + 0x7c14, 3);
    host.alias_allocation = Some(INITIAL + 4);
    host.preserve_release = true;
    append_child(
        &mut heap,
        &mut stack,
        &mut errno,
        LAND,
        INITIAL,
        ChildSource::Captured(9),
        &mut host,
    )
    .unwrap();
    assert_eq!(&heap.blocks[&INITIAL][..5], &[1, 1, 1, 1, 9]);
    assert_eq!(get(&heap, LAND + 0x7c0c), INITIAL + 4);
    assert_eq!(get(&heap, LAND + 0x7c10), 4);
    assert_eq!(get(&heap, LAND + 0x7c14), 13);
}

#[test]
#[ignore = "requires x86 Terrain child-list fixture and GOG installation"]
fn native_point_queries() {
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_TERRAIN_CHILDREN_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain_landscape_children.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(PathBuf::from(root).join("Terrain.dll"));
    let cases: Vec<_> = (0..4096u32)
        .map(|seed| {
            let mut packet = seed.to_le_bytes().to_vec();
            packet.resize(4 + RESPONSE, 0);
            packet
        })
        .collect();
    for (seed, (_, native)) in crate::oracle::standalone_results(command, 4, RESPONSE, &cases)
        .into_iter()
        .enumerate()
    {
        let actual = run(seed as u32);
        if let Some(i) = actual.iter().zip(&native[4..]).position(|(a, b)| a != b) {
            panic!(
                "Terrain 12200 seed {seed}, byte {i}, word {}: Rust {:02x}, native {:02x}",
                i / 4,
                actual[i],
                native[4 + i]
            );
        }
    }
}

#[test]
#[ignore = "requires x86 Terrain child-list fixture and GOG installation"]
fn native_radius_queries() {
    use std::{path::PathBuf, process::Command};

    let command = || {
        let exe = std::env::var_os("FPARKAN_TERRAIN_CHILDREN_ORACLE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/oracle/terrain_landscape_children.exe")
            });
        let root = std::env::var_os("FPARKAN_GOG_ROOT")
            .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
        let mut cmd = Command::new(exe);
        cmd.arg(PathBuf::from(root).join("Terrain.dll"));
        cmd
    };
    crate::property::compare(
        "Terrain.dll RVA 0x12200 ordered radius",
        crate::property::seed(0x12252),
        2048,
        (0u32..8, 0u32..8, 0u32..8, 0u32..8, 0u32..0x80000),
        |(x, y, z, radius, script)| {
            let seed = 0x80000000 | x | y << 3 | z << 6 | radius << 9 | script << 12;
            let mut packet = seed.to_le_bytes().to_vec();
            packet.resize(4 + RESPONSE, 0);
            packet
        },
        |inputs| crate::oracle::standalone_results(command(), 4, RESPONSE, inputs),
        |packet| {
            let seed = u32::from_le_bytes(packet[..4].try_into().unwrap());
            packet[4..].copy_from_slice(&run(seed));
            0
        },
    );
}
