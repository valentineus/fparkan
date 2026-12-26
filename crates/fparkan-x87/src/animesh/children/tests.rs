use super::*;

const IMAGE: u32 = 0x10000000;
const MESH: u32 = 0x20000;
const POINT: u32 = 0x30000;
const PROVIDERS: u32 = 0x31000;
const PROVIDERS_B: u32 = 0x31100;
const SCENES: u32 = 0x32000;
const SCENES_B: u32 = 0x32100;
const OUT: u32 = 0x33000;
const DESC: u32 = 0x34000;
const INITIAL: u32 = 0x50000;
const ALLOC: u32 = 0x60000;
const PROVIDER: u32 = 0x40000;
const SCENE: u32 = 0x35000;
const Z: u32 = 0;
const O: u32 = 0x3f800000;
const H: u32 = 0x3f000000;
const T: u32 = 0x40000000;
const N: u32 = 0xbf800000;
const Q: u32 = 0x7fc12345;
const POINTS: [[u32; 7]; 12] = [
    [Z, Z, Z, Z, Z, Z, Z],
    [O, Z, Z, O, Z, Z, H],
    [Z, Z, Z, T, Z, Z, H],
    [N, Z, Z, 0x40400000, Z, Z, Z],
    [Z, Z, Z, Z, Z, T, O],
    [T, Z, Z, Z, Z, Z, Z],
    [Z, Z, Z, O, O, Z, Z],
    [Q, Z, Z, Q, Z, Z, O],
    [Z, Z, Z, Z, Z, Z, Q],
    [1, Z, Z, 1, Z, Z, 1],
    [Z, 0x80000000, Z, 0x80000000, Z, 0x80000000, 0x80000000],
    [Z, Z, Z, T, T, T, 0x3e800000],
];
const SPHERES: [[u32; 4]; 4] = [[Z, Z, Z, Z], [O, Z, Z, H], [O, O, O, O], [T, Z, Z, H]];
const EVENTS: usize = 8;
const SAMPLE: usize = 8;
const WORDS: usize = 9 + EVENTS + SAMPLE + 2;
const RESPONSE: usize = WORDS * 4 + 80;

fn put(heap: &mut Heap, address: u32, value: u32) {
    heap.set_word(address, value, 0);
}
fn get(heap: &Heap, address: u32) -> u32 {
    heap.word(address, 0)
}

struct Host {
    seed: u32,
    calls: Vec<u32>,
    allocations: u32,
    registrations: u32,
    fail_allocation: bool,
    mutate_scene_on_growth: bool,
}

impl MeshChildrenHost for Host {
    type Error = ();
    fn register_cleanup(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        callback: u32,
    ) -> Result<u32, ()> {
        assert_eq!(callback, IMAGE + 0x14560);
        self.registrations += 1;
        Ok(0xffffffff)
    }
    fn allocate(&mut self, heap: &mut Heap, _: &mut X87Stack, bytes: u32) -> Result<u32, ()> {
        if self.fail_allocation {
            return Ok(0);
        }
        if self.mutate_scene_on_growth && self.allocations == 1 {
            put(heap, SCENES_B + 4, SCENE + 0x40);
            put(heap, MESH + 0x2c4, SCENES);
        }
        let ptr = ALLOC + self.allocations * 0x1000;
        self.allocations += 1;
        assert!(bytes <= 0x1000);
        assert!(heap
            .blocks
            .insert(ptr, vec![0xcccccccc; bytes.div_ceil(4) as usize])
            .is_none());
        Ok(ptr)
    }
    fn release(&mut self, heap: &mut Heap, _: &mut X87Stack, address: u32) -> Result<(), ()> {
        assert!(heap.blocks.remove(&address).is_some());
        Ok(())
    }
    fn sphere(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        provider: u32,
        mode: u32,
        output: &mut [u32; 4],
    ) -> Result<u32, ()> {
        assert_eq!(mode, 2);
        assert_eq!(*output, [0; 4]);
        let id = (provider - PROVIDER) / 0x100;
        assert!(id < 4 && self.calls.len() < EVENTS);
        self.calls.push(id);
        if self.calls.len() == 1 {
            if self.seed % 3 == 0 {
                put(heap, MESH + 0x2d4, PROVIDERS_B);
                put(heap, MESH + 0x2c4, SCENES_B);
            }
            if self.seed % 5 == 0 {
                put(heap, MESH + 0x2d8, (self.seed / 5) % 6);
            }
        }
        if self.calls.len() == 2 && self.seed % 13 == 0 {
            put(heap, IMAGE + 0x27180, 0);
        }
        *output = SPHERES[id as usize];
        if self.seed % 17 == 0 {
            output[3] = Q;
        }
        if self.seed % 19 == 0 {
            output[0] = 1;
        }
        Ok(self.seed ^ id)
    }
}

fn host(seed: u32) -> Host {
    Host {
        seed,
        calls: vec![],
        allocations: 0,
        registrations: 0,
        fail_allocation: false,
        mutate_scene_on_growth: false,
    }
}

fn setup(seed: u32, direct: bool) -> (Heap, Host, u32, u32, u32) {
    let mut heap = Heap::default();
    for (base, n) in [
        (IMAGE + 0x27078, 1),
        (IMAGE + 0x27178, 4),
        (MESH, 0x2dc / 4),
        (POINT, 7),
        (PROVIDERS, 6),
        (PROVIDERS_B, 6),
        (SCENES, 6),
        (SCENES_B, 6),
        (OUT, 1),
        (DESC, 4),
    ] {
        heap.blocks.insert(base, vec![0; n]);
    }
    let cap = [0, 1, 3, 8][seed as usize % 4];
    let old_count = if cap == 0 { 0 } else { (seed / 4) % (cap + 1) };
    let descriptor = if direct { DESC } else { IMAGE + 0x27178 };
    let cold = seed == 0 && !direct;
    heap.try_store_u8(IMAGE + 0x27078, if cold { 0xa4 } else { 0xa5 })
        .unwrap();
    put(
        &mut heap,
        descriptor,
        if direct { 0x87654321 } else { IMAGE + 0x2061c },
    );
    if cap != 0 && !cold {
        heap.blocks
            .insert(INITIAL, (0..cap).map(|i| 0xabc00000 + i).collect());
        put(&mut heap, descriptor + 4, INITIAL);
        put(&mut heap, descriptor + 8, old_count);
        put(&mut heap, descriptor + 12, cap);
    }
    for (i, value) in POINTS[seed as usize % POINTS.len()].into_iter().enumerate() {
        put(&mut heap, POINT + i as u32 * 4, value);
    }
    for i in 0..6u32 {
        for (providers, scenes, extra) in [(PROVIDERS, SCENES, 0), (PROVIDERS_B, SCENES_B, 1)] {
            let id = (seed / 3 + i * 3 + extra) % 4;
            let ptr = if (seed + i) % 7 == 0 {
                0
            } else {
                PROVIDER + id * 0x100
            };
            put(&mut heap, providers + 4 * i, ptr);
            put(
                &mut heap,
                scenes + 4 * i,
                SCENE + 4 * ((seed + i + extra) % 3),
            );
        }
    }
    put(&mut heap, MESH + 0x2d4, PROVIDERS);
    put(&mut heap, MESH + 0x2c4, SCENES);
    put(&mut heap, MESH + 0x2d8, (seed + 2) % 6);
    put(&mut heap, OUT, 0x1234);
    (heap, host(seed), descriptor, cap, old_count)
}

fn run(packet: u32) -> Vec<u8> {
    let direct = packet & 0x80000000 != 0;
    let seed = packet & 0x7fffffff;
    let (mut heap, mut host, descriptor, old_cap, old_count) = setup(seed, direct);
    let mut stack = X87Stack::EMPTY;
    if seed & 0x20 != 0 {
        stack.fld_m32(O);
    }
    let requested = if seed / 32 % 10 == 9 {
        u32::MAX
    } else {
        seed / 32 % 10
    };
    let result = if direct {
        resize_0bcf0(&mut heap, &mut stack, descriptor, requested, &mut host).unwrap()
    } else {
        scene_children_142d0(&mut heap, &mut stack, MESH, IMAGE, POINT, OUT, &mut host).unwrap()
    };
    let ptr = get(&heap, descriptor + 4);
    let count = get(&heap, descriptor + 8);
    let cap = get(&heap, descriptor + 12);
    let out = get(&heap, OUT);
    let out_token = if out == 0x1234 {
        0
    } else {
        assert_eq!(out, ptr);
        1
    };
    let mut words = vec![
        result,
        u32::from(heap.byte(IMAGE + 0x27078, 0)),
        get(&heap, descriptor),
        u32::from(ptr != 0),
        count,
        cap,
        out_token,
        get(&heap, MESH + 0x2d8),
        host.calls.len() as u32,
    ];
    words.extend(host.calls);
    words.resize(9 + EVENTS, 0);
    let valid = if ptr == 0 {
        0
    } else if direct {
        if requested.wrapping_add(1) > old_cap {
            old_count
        } else {
            old_cap
        }
    } else {
        count
    };
    for i in 0..SAMPLE as u32 {
        words.push(if i < valid {
            get(&heap, ptr + i * 4)
        } else {
            0
        });
    }
    words.extend([u32::from(stack.status), u32::from(stack.tags)]);
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.extend_from_slice(stack.st.as_flattened());
    assert_eq!(bytes.len(), RESPONSE);
    bytes
}

#[test]
fn point_segment_and_resize() {
    for seed in 0..1024 {
        assert_eq!(run(seed).len(), RESPONSE);
        assert_eq!(run(seed | 0x80000000).len(), RESPONSE);
    }
}

#[test]
fn failed_resize_still_stores_count() {
    let (mut heap, mut host, desc, _, _) = setup(0, true);
    host.fail_allocation = true;
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        resize_0bcf0(&mut heap, &mut stack, desc, 3, &mut host).unwrap(),
        0
    );
    assert_eq!(
        (
            get(&heap, desc + 4),
            get(&heap, desc + 8),
            get(&heap, desc + 12)
        ),
        (0, 3, 0)
    );
    assert_eq!(stack, X87Stack::EMPTY);
}

#[test]
fn scene_slot_is_captured_before_growth_and_read_afterward() {
    let (mut heap, mut host, _, _, _) = setup(0, false);
    host.mutate_scene_on_growth = true;
    let mut stack = X87Stack::EMPTY;
    let count =
        scene_children_142d0(&mut heap, &mut stack, MESH, IMAGE, POINT, OUT, &mut host).unwrap();
    assert!(count > 0);
    let data = get(&heap, IMAGE + 0x2717c);
    assert_eq!(get(&heap, data), SCENE + 0x40);
}

#[test]
fn output_aliases_count_and_return_reloads_it() {
    let (mut heap, mut host, _, _, _) = setup(0, false);
    let mut stack = X87Stack::EMPTY;
    let count = scene_children_142d0(
        &mut heap,
        &mut stack,
        MESH,
        IMAGE,
        POINT,
        IMAGE + 0x27180,
        &mut host,
    )
    .unwrap();
    assert_ne!(count, 0);
    assert_eq!(count, get(&heap, IMAGE + 0x2717c));
    assert_eq!(count, get(&heap, IMAGE + 0x27180));
}

#[test]
fn resize_copies_forward_and_reloads_pointer() {
    struct AliasHost;
    impl MeshChildrenHost for AliasHost {
        type Error = ();
        fn register_cleanup(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<u32, ()> {
            unreachable!()
        }
        fn allocate(&mut self, heap: &mut Heap, _: &mut X87Stack, _: u32) -> Result<u32, ()> {
            // The destination starts at the descriptor's old pointer field.
            put(heap, DESC + 4, INITIAL);
            Ok(DESC + 4)
        }
        fn release(&mut self, _: &mut Heap, _: &mut X87Stack, address: u32) -> Result<(), ()> {
            // The first copy overwrote the old pointer field.
            assert_eq!(address, 0x12345678);
            Ok(())
        }
        fn sphere(
            &mut self,
            _: &mut Heap,
            _: &mut X87Stack,
            _: u32,
            _: u32,
            _: &mut [u32; 4],
        ) -> Result<u32, ()> {
            unreachable!()
        }
    }
    let (mut heap, _, desc, _, _) = setup(1, true);
    heap.blocks.insert(INITIAL, vec![0x12345678, 0x11111111]);
    // One copied word overwrites the count as well. The original count is
    // reloaded after allocation and the requested count is stored last.
    put(&mut heap, desc + 8, 1);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        resize_0bcf0(&mut heap, &mut stack, desc, 2, &mut AliasHost).unwrap(),
        3
    );
    assert_eq!(
        (
            get(&heap, desc + 4),
            get(&heap, desc + 8),
            get(&heap, desc + 12)
        ),
        (desc + 4, 2, 3)
    );
}

#[test]
#[ignore = "requires x86 AniMesh child fixture and GOG installation"]
fn native_children() {
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_ANIMESH_CHILDREN_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_scene_children.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    let scenarios: Vec<_> = (0..1024u32)
        .chain((0..1024u32).map(|s| s | 0x80000000))
        .collect();
    let inputs: Vec<_> = scenarios
        .iter()
        .map(|s| {
            let mut p = s.to_le_bytes().to_vec();
            p.resize(4 + RESPONSE, 0);
            p
        })
        .collect();
    for (seed, (_, native)) in scenarios.into_iter().zip(crate::oracle::standalone_results(
        command, 4, RESPONSE, &inputs,
    )) {
        let actual = run(seed);
        if let Some(i) = actual.iter().zip(&native[4..]).position(|(a, b)| a != b) {
            panic!(
                "AniMesh children {seed:#x}, byte {i}, word {}: Rust {:02x}, native {:02x}",
                i / 4,
                actual[i],
                native[4 + i]
            );
        }
    }
}
