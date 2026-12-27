use super::*;

const WORLD: u32 = 0x1000;
const SPHERE: u32 = 0x2000;
const MASK: u32 = 0x3000;
const OUTPUT: u32 = 0x4000;
const LIST: u32 = 0x6000;
const NODES: u32 = 0x10000;
const REPLY_SIZE: usize = 4752;

fn node(id: u32) -> u32 {
    NODES + 0x100 * id
}

fn id(address: u32) -> u32 {
    assert!(address >= NODES && (address - NODES) % 0x100 == 0);
    let id = (address - NODES) / 0x100;
    assert!(id < 54);
    id
}

struct Host {
    scenario: u32,
    events: Vec<[u32; 4]>,
    allocations: Vec<(u32, u32)>,
    releases: Vec<u32>,
    next: u32,
    mutate_growth: bool,
    fail_allocation: Option<u32>,
}

impl Host {
    fn bit(&self, bit: u32) -> bool {
        self.scenario & (1 << bit) != 0
    }

    fn event(&mut self, code: u32, id: u32, a: u32, b: u32) {
        self.events.push([code, id, a, b]);
    }
}

impl CollectHost for Host {
    type Error = ();

    fn first_landscape_79d0(
        &mut self,
        _: &mut Heap,
        queue: u32,
        _: &mut X87Stack,
    ) -> Result<u32, ()> {
        assert_eq!(queue, 0x55);
        self.event(1, 0, queue, 0);
        Ok(if self.bit(7) { 0 } else { node(0) })
    }

    fn scene_class(&mut self, _: &mut Heap, scene: u32, _: &mut X87Stack) -> Result<u32, ()> {
        let id = id(scene);
        let class = id % 16;
        self.event(2, id, class, 0);
        Ok(class)
    }

    fn query_provider(
        &mut self,
        _: &mut Heap,
        scene: u32,
        iid: u32,
        out: &mut Option<u32>,
        _: &mut X87Stack,
    ) -> Result<u32, ()> {
        assert_eq!(iid, 0x18);
        let id = id(scene);
        let result = if (id == 0 && self.bit(2)) || (id == 2 && self.bit(3)) {
            0
        } else {
            0x8000_0001
        };
        self.event(3, id, iid, result);
        if result != 0 {
            *out = Some(scene);
        }
        Ok(result)
    }

    fn sphere(
        &mut self,
        _: &mut Heap,
        provider: u32,
        selector: u32,
        out: &mut [u32; 4],
        _: &mut X87Stack,
    ) -> Result<(), ()> {
        assert_eq!((selector, *out), (2, [0; 4]));
        let id = id(provider);
        out[0] = match if self.bit(6) { 0 } else { id % 4 } {
            1 => 0x4000_0000,
            2 => 0x4040_0000,
            3 => 0x7fc1_2345,
            _ => 0,
        };
        out[3] = 0x3f80_0000;
        self.event(4, id, selector, out[3]);
        Ok(())
    }

    fn children(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        endpoints: [u32; 2],
        radius: u32,
        out: &mut Option<u32>,
        _: &mut X87Stack,
    ) -> Result<u32, ()> {
        assert_eq!(endpoints, [SPHERE; 2]);
        assert_eq!(radius, heap.word(SPHERE + 12, 0));
        let id = id(scene);
        if id == 1 && self.bit(5) {
            heap.set_word(LIST + 4, node(3), 0);
        }
        let count = if id != 0 {
            0
        } else if self.bit(4) {
            u32::MAX
        } else if self.bit(6) {
            53
        } else {
            3
        };
        self.event(5, id, count, radius);
        if count != 0 && count != u32::MAX {
            *out = Some(LIST);
        }
        Ok(count)
    }

    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, ()> {
        self.allocations.push((bytes, rva));
        if self.fail_allocation == Some(rva) {
            return Ok(0);
        }
        let address = self.next;
        self.next += 0x1000;
        heap.blocks
            .insert(address, vec![0xcccc_cccc; bytes.div_ceil(4) as usize]);
        if self.mutate_growth && rva == 0x17421 {
            // The native code rereads capacity, not count, after allocation.
            heap.set_word(WORLD + 0x8c, 0, 0);
            heap.set_word(WORLD + 0x90, 2, 0);
        }
        Ok(address)
    }

    fn release(&mut self, heap: &mut Heap, address: u32, _: u32) -> Result<(), ()> {
        self.releases.push(address);
        if address != 0 {
            assert!(heap.blocks.remove(&address).is_some());
        }
        Ok(())
    }
}

fn fixture(scenario: u32) -> (Host, Heap, X87Stack) {
    let mut heap = Heap::default();
    for (base, words) in [
        (WORLD, 0x94 / 4),
        (SPHERE, 4),
        (MASK, 1),
        (OUTPUT, 1),
        (LIST, 53),
    ] {
        heap.blocks.insert(base, vec![0; words]);
    }
    heap.set_word(WORLD + 8, 0x55, 0);
    heap.set_word(
        WORLD + 0x8c,
        if scenario & 0x100 != 0 { 0 } else { 0x77 },
        0,
    );
    heap.set_word(OUTPUT, 0xdead_beef, 0);
    heap.set_word(MASK, if scenario & 2 != 0 { 0xaaaa } else { 0xffff }, 0);
    let sphere = if scenario & 0x200 != 0 {
        [0x3f00_0001, 0xbf00_0001, 0x3e80_0001, 0x3f80_0001]
    } else {
        [0, 0, 0, 0x3f80_0000]
    };
    for (i, value) in sphere.into_iter().enumerate() {
        heap.set_word(SPHERE + 4 * i as u32, value, 0);
    }
    for i in 0..53 {
        heap.set_word(LIST + 4 * i, node(i + 1), 0);
    }
    if scenario & 0x400 != 0 {
        heap.blocks.insert(0x180000, vec![node(53); 50]);
        heap.set_word(WORLD + 0x88, 0x180000, 0);
        heap.set_word(WORLD + 0x90, 50, 0);
    }
    let mut stack = X87Stack {
        status: 0x0120,
        ..X87Stack::EMPTY
    };
    if scenario & 0x200 != 0 {
        stack.fld_m32(0x3f12_3456);
    }
    (
        Host {
            scenario,
            events: Vec::new(),
            allocations: Vec::new(),
            releases: Vec::new(),
            next: 0x200000,
            mutate_growth: false,
            fail_allocation: None,
        },
        heap,
        stack,
    )
}

fn run(scenario: u32) -> Vec<u8> {
    let (mut host, mut heap, mut stack) = fixture(scenario);
    let direct = host.bit(8);
    let eax = if direct {
        collect_17340(
            &mut host,
            &mut heap,
            WORLD,
            node(0),
            SPHERE,
            MASK,
            WORLD + 0x88,
            &mut stack,
        )
        .unwrap();
        0
    } else {
        collect_174b0(
            &mut host, &mut heap, WORLD, SPHERE, MASK, OUTPUT, &mut stack,
        )
        .unwrap()
    };
    let output_changed = u32::from(heap.word(OUTPUT, 0) != 0xdead_beef);
    let count = heap.word(WORLD + 0x8c, 0);
    let capacity = heap.word(WORLD + 0x90, 0);
    let mut ids = [u32::MAX; 100];
    if count != 0x77 {
        assert!(count <= 100);
        let data = heap.word(WORLD + 0x88, 0);
        for i in 0..count {
            ids[i as usize] = id(heap.word(data + i * 4, 0));
        }
    }
    if host.bit(10) && capacity == 50 {
        let data = heap.word(WORLD + 0x88, 0);
        for i in 0..50 {
            ids[i] = id(heap.word(data + i as u32 * 4, 0));
        }
    }
    let mut world = std::array::from_fn::<_, 37, _>(|i| heap.word(WORLD + i as u32 * 4, 0));
    world[0x88 / 4] = u32::from(world[0x88 / 4] != 0);
    let mut bytes = Vec::with_capacity(REPLY_SIZE);
    for word in [eax, output_changed, count, capacity]
        .into_iter()
        .chain(world)
        .chain(ids)
        .chain([u32::from(stack.status), u32::from(stack.tags)])
    {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(stack.st.as_flattened());
    bytes.extend_from_slice(&(host.events.len() as u32).to_le_bytes());
    assert!(host.events.len() <= 256);
    host.events.resize(256, [0; 4]);
    for event in host.events {
        for word in event {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    assert_eq!(bytes.len(), REPLY_SIZE);
    bytes
}

#[test]
fn collection_grows_and_visits_children_after_rejected_parents() {
    let bytes = run(64 | 2 | 4);
    let word = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    assert_eq!(word(4), 1);
    assert!(word(12) >= 50);
    let event_count = word(652) as usize;
    let events: Vec<_> = (0..event_count).map(|i| word(656 + 16 * i)).collect();
    assert_eq!(&events[..3], &[1, 2, 5]);
    assert!(events.contains(&3));
    let dense = run(64);
    assert_eq!(u32::from_le_bytes(dense[12..16].try_into().unwrap()), 100);
    let absent = run(128);
    assert_eq!(
        &absent[..16],
        &[0, 0, 0, 0, 0, 0, 0, 0, 0x77, 0, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn growth_rereads_capacity_and_keeps_partial_fault_effects() {
    let (mut host, mut heap, mut stack) = fixture(16);
    heap.blocks.insert(0x8000, vec![node(10), node(11), 0, 0]);
    heap.set_word(WORLD + 0x88, 0x8000, 0);
    heap.set_word(WORLD + 0x8c, 2, 0);
    heap.set_word(WORLD + 0x90, 2, 0);
    host.mutate_growth = true;
    collect_17340(
        &mut host,
        &mut heap,
        WORLD,
        node(0),
        SPHERE,
        MASK,
        WORLD + 0x88,
        &mut stack,
    )
    .unwrap();
    let data = heap.word(WORLD + 0x88, 0);
    assert_eq!(heap.word(data, 0), node(0));
    assert_eq!(heap.word(data + 4, 0), node(11));
    assert_eq!(heap.word(WORLD + 0x90, 0), 52);
    assert_eq!(host.allocations[0], (208, 0x17421));
    assert_eq!(host.releases, [0x8000]);

    let (mut host, mut heap, mut stack) = fixture(0);
    host.fail_allocation = Some(0x17421);
    assert_eq!(
        collect_174b0(&mut host, &mut heap, WORLD, SPHERE, MASK, OUTPUT, &mut stack),
        Err(CollectError::Memory {
            rva: 0x17465,
            address: 0
        })
    );
    assert_eq!(heap.word(WORLD + 0x88, 0), 0);
    assert_eq!(heap.word(WORLD + 0x90, 0), 50);
    assert_eq!(heap.word(OUTPUT, 0), 0xdead_beef);
}

// GOG Terrain.dll AF87D1B2E728A0BE73C52BE3B44CC196AB46DA7799F25A15D40F8C9B0B425EAD.
#[test]
#[ignore = "requires the x86 Terrain world-collect fixture and GOG installation"]
fn native_collect_exhaustive() {
    use crate::oracle;
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_TERRAIN_COLLECT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain_world_collect.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Terrain.dll")).arg("--stdio");
    let inputs: Vec<_> = (0..2048u32)
        .map(|scenario| {
            let mut packet = Vec::with_capacity(4 + REPLY_SIZE);
            packet.extend_from_slice(&scenario.to_le_bytes());
            packet.resize(4 + REPLY_SIZE, 0);
            packet
        })
        .collect();
    let original = oracle::standalone_results(command, 4, REPLY_SIZE, &inputs);
    for (scenario, (_, packet)) in original.iter().enumerate() {
        let actual = run(scenario as u32);
        let expected = &packet[4..];
        if let Some(i) = actual.iter().zip(expected).position(|(a, b)| a != b) {
            panic!("Terrain collect scenario {scenario:#05x}, reply byte {i}: Rust {:02x}, native {:02x}", actual[i], expected[i]);
        }
    }
}
