use super::*;

const EXCEPTION: u32 = 0x8000;
const FAULT_CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: EXCEPTION,
    seh: 0,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Event {
    kind: u32,
    site: u32,
    id: u32,
    size: u32,
}

struct FaultMemory {
    failure: u32,
    next: u32,
    allocations: Vec<(u32, u32, bool)>,
    events: Vec<Event>,
}

impl FaultMemory {
    fn new(failure: u32) -> Self {
        Self {
            failure,
            next: 0x10_0000,
            allocations: Vec::new(),
            events: Vec::new(),
        }
    }

    fn normalize(&self, value: u32) -> u32 {
        for (id, &(address, size, active)) in self.allocations.iter().enumerate().rev() {
            if active && value >= address && value - address < size {
                return 0x8000_0000 | ((id as u32) << 16) | (value - address);
            }
        }
        value
    }
}

impl PlayerRowMemory for FaultMemory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        let id = self.allocations.len() as u32;
        self.events.push(Event {
            kind: 1,
            site,
            id,
            size: bytes,
        });
        if id == self.failure {
            self.allocations.push((0, bytes, false));
            return 0;
        }
        let address = self.next;
        self.next += ((bytes + 15) & !15) + 16;
        assert!(heap
            .blocks
            .insert(address, vec![0xcccc_cccc; bytes.div_ceil(4) as usize])
            .is_none());
        self.allocations.push((address, bytes, true));
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        let id = self
            .allocations
            .iter()
            .rposition(|&(a, _, active)| active && a == address)
            .unwrap_or_else(|| panic!("unknown allocation {address:#x} at {site:#x}"));
        self.events.push(Event {
            kind: 0,
            site,
            id: id as u32,
            size: 0,
        });
        self.allocations[id].2 = false;
        assert!(heap.blocks.remove(&address).is_some());
        0
    }
}

impl SystemAreaMemory for FaultMemory {
    fn release_aux(&mut self, _: &mut Heap, _: u32, _: u32, _: u32, _: u32) -> u32 {
        panic!("unexpected auxiliary object during construction")
    }
}

fn setup_fault(image: std::sync::Arc<[u8]>) -> Heap {
    let (mut heap, _) = setup();
    heap.views.insert(IMAGE, image);
    heap.blocks.insert(EXCEPTION, vec![0xcccc_cccc; 66]);
    heap
}

fn words(line: &str) -> Vec<u32> {
    line.split_whitespace()
        .skip(1)
        .map(|s| u32::from_str_radix(s, 16).unwrap())
        .collect()
}

#[test]
fn constructor_unwinds_each_failed_allocation() {
    for failure in 0..182u32 {
        let (mut heap, _) = setup();
        heap.blocks.insert(EXCEPTION, vec![0xcccc_cccc; 66]);
        // A synthetic message keeps this regression independent of the GOG installation.
        heap.blocks
            .insert(IMAGE + 0x3d264, vec![u32::from_le_bytes(*b"test"), 0]);
        let mut memory = FaultMemory::new(failure);
        let result = construct_system_1cfb0(
            &mut heap,
            OWNER,
            0x1234,
            FAULT_CALL,
            &mut memory,
            || 0,
            |_, _| panic!("BuildDat must follow the failing allocation"),
        );
        assert!(result.is_err(), "failure {failure}");
        assert_eq!(heap.word(EXCEPTION + 4, 0), 8, "failure {failure}");
        assert!(
            memory.allocations.iter().all(|&(_, _, active)| !active),
            "failure {failure} leaked"
        );
        assert_eq!(heap.blocks.len(), 4, "failure {failure}");
        for index in 0..3 {
            assert_eq!(
                heap.word(IMAGE + 0x42d88 + index * 4, 0),
                u32::from(failure >= 174),
                "failure {failure}, counter {index}"
            );
        }
    }
}

#[test]
#[ignore = "requires the GOG installation and the x86 System unwind oracle"]
fn all_constructor_allocation_failures_match_native_unwind() {
    use std::{path::PathBuf, process::Command, sync::Arc};
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_UNWIND_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/tmp/arealmap-system-unwind.exe")
        });
    let output = Command::new(oracle)
        .current_dir(&root)
        .arg(root.join("ArealMap.dll"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let image: Arc<[u8]> = std::fs::read(root.join("ArealMap.dll")).unwrap().into();
    let mut lines = text.lines();
    for failure in 0..182u32 {
        let header = lines.next().expect("failure header");
        assert!(header.starts_with("F "));
        let expected = words(header);
        assert_eq!(expected[0], failure);
        assert_eq!(expected.len(), 1 + 6 + 0x2ac / 4 + 3);
        let bytes = lines.next().expect("exception bytes");
        let exception: Vec<_> = bytes
            .split_whitespace()
            .skip(1)
            .map(|s| u8::from_str_radix(s, 16).unwrap())
            .collect();
        assert_eq!(exception.len(), 263);
        let mut events = Vec::new();
        loop {
            let line = lines.next().expect("end of failure case");
            if line == "END" {
                break;
            }
            assert!(line.starts_with("E "));
            let w = words(line);
            events.push(Event {
                kind: w[0],
                site: w[1],
                id: w[2],
                size: w[3],
            });
        }
        let mut heap = setup_fault(image.clone());
        let mut memory = FaultMemory::new(failure);
        let actual = construct_system_1cfb0(
            &mut heap,
            OWNER,
            0x1234,
            FAULT_CALL,
            &mut memory,
            || 0,
            |_, _| panic!("allocation failure must precede BuildDat"),
        );
        assert_eq!(
            actual,
            Err(expected[1..7].try_into().unwrap()),
            "failure {failure}"
        );
        assert_eq!(
            heap.bytes(EXCEPTION, 0)[..263],
            exception,
            "exception for failure {failure}"
        );
        let owner = &expected[7..7 + 0x2ac / 4];
        for (index, &expected_word) in owner.iter().enumerate() {
            let actual = memory.normalize(heap.word(OWNER + index as u32 * 4, 0));
            assert_eq!(
                actual,
                expected_word,
                "failure {failure}, owner +{:#x}",
                index * 4
            );
        }
        for index in 0..3 {
            assert_eq!(
                heap.word(IMAGE + 0x42d88 + index * 4, 0),
                expected[7 + 0x2ac / 4 + index as usize],
                "failure {failure}, counter {index}"
            );
        }
        assert_eq!(
            memory.events.len(),
            events.len(),
            "failure {failure}, trace length"
        );
        for (index, (&actual, &expected)) in memory.events.iter().zip(&events).enumerate() {
            assert_eq!(actual, expected, "failure {failure}, event {index}");
        }
        assert!(
            memory.allocations.iter().all(|&(_, _, active)| !active),
            "failure {failure} leaked"
        );
    }
    assert!(lines.next().is_none());
}
