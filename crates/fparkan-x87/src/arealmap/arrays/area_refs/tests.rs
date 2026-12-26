use super::*;
use std::{path::PathBuf, process::Command};

const GROUP: u32 = 0x1000;
const SOURCE: u32 = 0x7000;
const IMAGE: u32 = 0x1000_0000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x4000,
    seh: 0,
};
const DEFAULT: [u32; 2] = [0xffff_fff0, u32::MAX];

struct Memory {
    next: u32,
    staged: u32,
    staged_bytes: u32,
    events: Vec<u32>,
    count: u32,
    fail: bool,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            next: 0x10000,
            staged: 0,
            staged_bytes: 0,
            events: vec![],
            count: 0,
            fail: false,
        }
    }
}

fn append_data(out: &mut Vec<u32>, heap: &Heap, data: u32, words: u32) {
    out.extend((0..words).map(|i| heap.word(data + i * 4, 0)));
}

fn append_group(out: &mut Vec<u32>, heap: &Heap) {
    let size = heap.word(GROUP + 4, 0);
    let cap = heap.word(GROUP + 8, 0);
    let data = heap.word(GROUP + 12, 0);
    out.extend([size, cap, heap.word(GROUP + 16, 0), u32::from(data != 0)]);
    if data != 0 {
        append_data(out, heap, data, cap * 2);
    }
}

impl Memory {
    fn event(&mut self, heap: &Heap, kind: u32, site: u32, amount: u32) {
        self.count += 1;
        self.events.extend([kind, site, amount]);
        append_group(&mut self.events, heap);
        let separate = self.staged != 0 && self.staged != heap.word(GROUP + 12, 0);
        self.events.push(u32::from(separate));
        if separate {
            self.events.push(self.staged_bytes / 8);
            append_data(&mut self.events, heap, self.staged, self.staged_bytes / 4);
        }
    }
}

impl PlayerRowMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.event(heap, 1, site, bytes);
        if self.fail {
            return 0;
        }
        let at = self.next;
        self.next += 0x1000;
        assert!(heap
            .blocks
            .insert(at, vec![0xcac5_a171; bytes.div_ceil(4) as usize])
            .is_none());
        self.staged = at;
        self.staged_bytes = bytes;
        at
    }

    fn delete(&mut self, heap: &mut Heap, data: u32, site: u32) -> u32 {
        self.event(heap, 2, site, 0);
        assert!(heap.blocks.remove(&data).is_some());
        if self.staged == data {
            self.staged = 0;
            self.staged_bytes = 0;
        }
        0
    }
}

fn setup() -> (Heap, Memory) {
    let mut heap = Heap::default();
    heap.blocks
        .insert(GROUP, vec![IMAGE + 0x39ae4, 0, 0, 0, 16]);
    heap.blocks.insert(
        SOURCE,
        (0..16)
            .flat_map(|i| [0xfff0 | i, 0x1234_0000 + i])
            .collect(),
    );
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    for rva in [0x3d23c, 0x3d264, 0x3d27c, 0x3d2a8] {
        heap.blocks.insert(IMAGE + rva, vec![0]);
    }
    (heap, Memory::default())
}

fn report(out: &mut Vec<u32>, op: u32, result: u32, source: u32, heap: &Heap, memory: &mut Memory) {
    let is_source = source != 0 && result == source;
    out.extend([op, u32::from(is_source), if is_source { 0 } else { result }]);
    append_group(out, heap);
    out.push(memory.count);
    out.append(&mut memory.events);
    memory.count = 0;
}

fn sequence() -> Vec<u32> {
    let (mut heap, mut memory) = setup();
    let mut out = vec![];
    macro_rules! resize {
        ($op:expr, $size:expr) => {{
            let result =
                set_area_ref_size_4990(&mut heap, GROUP, $size, CALL, &mut memory).unwrap();
            report(&mut out, $op, result, 0, &heap, &mut memory);
        }};
    }
    macro_rules! insert {
        ($op:expr, $source:expr, $count:expr, $pos:expr) => {{
            let source = $source;
            let result =
                insert_area_refs_28190(&mut heap, GROUP, source, $count, $pos, CALL, &mut memory)
                    .unwrap();
            report(&mut out, $op, result, source, &heap, &mut memory);
        }};
    }
    resize!(0, 0);
    resize!(1, 3);
    insert!(2, SOURCE, 2, u32::MAX);
    insert!(3, SOURCE + 16, 2, 1);
    insert!(4, 0, 0, 0);
    insert!(5, 0, 1, 3);
    insert!(6, SOURCE, 14, 2);
    resize!(7, 1);
    let result = grow_area_refs_28140(&mut heap, GROUP, 4, CALL, &mut memory).unwrap();
    report(&mut out, 8, result, 0, &heap, &mut memory);
    resize!(9, 21);
    insert!(10, SOURCE, 0, u32::MAX);
    resize!(11, 0xffff_fff0);
    let result = grow_area_refs_28140(&mut heap, GROUP, 0xffff_fff0, CALL, &mut memory).unwrap();
    report(&mut out, 12, result, 0, &heap, &mut memory);
    assert_eq!(heap.word(GROUP + 12, 0), 0);
    out
}

#[test]
fn resize_and_insert_preserve_order_and_defaults() {
    let out = sequence();
    assert_eq!(&out[..8], &[0, 0, 0, 0, 0, 16, 0, 0]);
    let (mut heap, mut memory) = setup();
    assert_eq!(
        set_area_ref_size_4990(&mut heap, GROUP, 1, CALL, &mut memory),
        Ok(17)
    );
    let initial = heap.word(GROUP + 12, 0);
    for i in 0..17 {
        assert_eq!(
            [
                heap.word(initial + i * 8, 0),
                heap.word(initial + i * 8 + 4, 0)
            ],
            DEFAULT
        );
    }
    let slot = 0x2000;
    heap.blocks.insert(slot, vec![0]);
    build_storage_2ae50(&mut heap, slot, 3, SOURCE, CALL, &mut memory).unwrap();
    let data = heap.word(slot, 0);
    for i in 0..3 {
        assert_eq!(
            [heap.word(data + i * 8, 0), heap.word(data + i * 8 + 4, 0)],
            [heap.word(SOURCE, 0), heap.word(SOURCE + 4, 0)]
        );
    }
}

#[test]
fn invalid_position_and_failed_growth_keep_native_exception_state() {
    let (mut heap, mut memory) = setup();
    assert!(insert_area_refs_28190(&mut heap, GROUP, SOURCE, 1, 1, CALL, &mut memory).is_err());
    assert_eq!(heap.word(CALL.exception + 4, 0), 3);
    assert_eq!(
        set_area_ref_size_4990(&mut heap, GROUP, 2, CALL, &mut memory),
        Ok(18)
    );
    memory.fail = true;
    assert!(grow_area_refs_28140(&mut heap, GROUP, 3, CALL, &mut memory).is_err());
    assert_eq!(heap.word(CALL.exception + 4, 0), 8);
    assert_eq!(
        [
            heap.word(GROUP + 4, 0),
            heap.word(GROUP + 8, 0),
            heap.word(GROUP + 12, 0)
        ],
        [0; 3]
    );
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 area-reference oracle"]
fn sequence_matches_original() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_AREALMAP_AREA_REFS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-area-refs.exe")
        });
    let output = Command::new(exe)
        .arg(root.join("ArealMap.dll"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout.len() % 4, 0);
    let native: Vec<_> = output
        .stdout
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
        .collect();
    assert_eq!(sequence(), native);
}
