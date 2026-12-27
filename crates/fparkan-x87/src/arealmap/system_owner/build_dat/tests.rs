use super::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const GROUPS: u32 = IMAGE + 0x42ff8;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x4000,
    seh: 0x8888_0000,
};
struct Host {
    input: Vec<u8>,
    offset: usize,
    next: u32,
    open: bool,
    fail_open: bool,
    fail_alloc: bool,
    errors: Vec<(u32, u32)>,
    events: Vec<(bool, u32, u32)>,
}

impl Host {
    fn new(input: Vec<u8>) -> Self {
        Self {
            input,
            offset: 0,
            next: 0,
            open: false,
            fail_open: false,
            fail_alloc: false,
            errors: Vec::new(),
            events: Vec::new(),
        }
    }
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.events.push((true, bytes, site));
        if self.fail_alloc {
            return 0;
        }
        self.next += 1;
        let address = 0x2000_0000 + self.next * 0x10000;
        assert!(bytes <= 0x10000);
        assert!(heap
            .blocks
            .insert(address, vec![0xcccc_cccc; bytes.div_ceil(4) as usize])
            .is_none());
        address
    }
    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        self.events.push((false, address, site));
        assert!(heap.blocks.remove(&address).is_some());
        0xabcdef01
    }
}

impl BuildDatHost for Host {
    fn open_build_dat(&mut self, _: &mut Heap, name: u32, mode: u32, site: u32) -> u32 {
        assert_eq!(
            (name, mode, site),
            (IMAGE + 0x3e64c, IMAGE + 0x3e648, 0x2d79f)
        );
        assert!(!self.open);
        if self.fail_open {
            return 0;
        }
        self.open = true;
        self.offset = 0;
        1
    }
    fn read_build_dat(&mut self, _: &mut Heap, file: u32, _: u32) -> Option<u8> {
        assert!(self.open && file == 1);
        let mut byte = *self.input.get(self.offset)?;
        self.offset += 1;
        if byte == 0x1a {
            return None;
        }
        if byte == b'\r' && self.input.get(self.offset) == Some(&b'\n') {
            self.offset += 1;
            byte = b'\n';
        }
        Some(byte)
    }
    fn close_build_dat(&mut self, _: &mut Heap, file: u32, site: u32) {
        assert!(self.open && file == 1);
        assert_eq!(site, 0x2d741);
        self.open = false;
    }
    fn build_dat_error(&mut self, _: &mut Heap, message: u32, site: u32) {
        self.errors.push((message, site));
    }
}

fn setup() -> Heap {
    let mut heap = Heap::default();
    heap.blocks
        .insert(GROUPS, vec![0; (12 * 0x58 / 4) as usize]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks.insert(IMAGE + 0x3ff84, vec![64]);
    for (rva, message) in [
        (0x3e64c, b"BuildDat.lst\0".as_slice()),
        (0x3ff10, b"MFile::Read()\0".as_slice()),
        (0x3d264, b"CreateArray(): Low mem\n\0".as_slice()),
        (
            0x3d27c,
            b"CreateArray(): Pointer is allready used\n\0".as_slice(),
        ),
    ] {
        let mut words = vec![0u32; message.len().div_ceil(4)];
        for (index, byte) in message.iter().enumerate() {
            words[index / 4] |= u32::from(*byte) << ((index % 4) * 8);
        }
        heap.blocks.insert(IMAGE + rva, words);
    }
    for (i, &(name, mask)) in BUILD_DAT_CATEGORIES.iter().enumerate() {
        let group = GROUPS + i as u32 * 0x58;
        heap.bytes_mut(group, 0)[..name.len()].copy_from_slice(name.as_bytes());
        for (offset, value) in [(0x40, mask), (0x44, IMAGE + 0x397e0), (0x54, 16)] {
            heap.set_word(group + offset, value, 0);
        }
    }
    heap
}

fn synthetic(first: &str, rows: &str) -> Vec<u8> {
    let mut text = format!("// ignored\r\n{first}\r\n{rows}");
    for (name, _) in &BUILD_DAT_CATEGORIES[1..] {
        text.push_str(&format!("{name} 0\r\n"));
    }
    text.into_bytes()
}

fn append_word(output: &mut Vec<u8>, value: u32) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn snapshot(heap: &Heap) -> Vec<u8> {
    let mut output = Vec::new();
    for i in 0..12 {
        let group = GROUPS + i * 0x58;
        let name = c_string(heap, group, 0);
        append_word(&mut output, name.len() as u32);
        output.extend_from_slice(&name);
        assert_eq!(heap.word(group + 0x44, 0), IMAGE + 0x397e0);
        for offset in [0x40, 0x48, 0x4c, 0x54] {
            append_word(&mut output, heap.word(group + offset, 0));
        }
        let rows = heap.word(group + 0x50, 0);
        let cookie = heap.word(rows - 4, 0);
        append_word(&mut output, cookie);
        for index in 0..cookie {
            let row = rows + index * 12;
            assert_eq!(heap.word(row, 0), IMAGE + 0x39be8);
            let capacity = heap.word(row + 4, 0);
            let data = heap.word(row + 8, 0);
            append_word(&mut output, capacity);
            append_word(&mut output, u32::from(data != 0));
            if data != 0 {
                output.extend_from_slice(&heap.bytes(data, 0)[..capacity as usize + 1]);
            }
        }
    }
    output
}

#[test]
fn reload_replaces_each_group_and_preserves_capacity_bytes() {
    let mut heap = setup();
    let mut host = Host::new(synthetic(
        "prefix Bunker_Small +2 // ignored",
        "\"A.dat\"\r\n\"B.dat\"\r\n",
    ));
    load_build_dat_1d34e(&mut heap, CALL, GROUPS, &mut host).unwrap();
    assert!(!host.open && host.errors.is_empty());
    assert_eq!(heap.word(GROUPS + 0x48, 0), 2);
    assert_eq!(heap.word(GROUPS + 0x4c, 0), 18);
    let rows = heap.word(GROUPS + 0x50, 0);
    let first = heap.word(rows + 8, 0);
    assert_eq!(heap.word(rows + 4, 0), 69);
    assert_eq!(&heap.bytes(first, 0)[..6], b"A.dat\0");
    assert!(heap.bytes(first, 0)[6..70].iter().all(|&v| v == 0));
    let before = host.events.len();
    load_build_dat_1d34e(&mut heap, CALL, GROUPS, &mut host).unwrap();
    assert!(!host.open && host.errors.is_empty());
    assert_eq!(host.events[before].0, false);
    assert!(host.events[before..]
        .iter()
        .any(|&(allocate, _, site)| !allocate && site == 0x3538));
}

#[test]
fn open_read_allocation_and_invalid_quote_follow_native_handlers() {
    let mut heap = setup();
    let mut host = Host::new(Vec::new());
    host.fail_open = true;
    assert!(load_build_dat_1d34e(&mut heap, CALL, GROUPS, &mut host).is_err());
    assert!(!host.open && host.errors.is_empty());
    host.fail_open = false;
    assert!(load_build_dat_1d34e(&mut heap, CALL, GROUPS, &mut host).is_ok());
    assert!(!host.open && host.errors == [(IMAGE + 0x3e690, 0x1d50f)]);

    let mut host = Host::new(synthetic("Bunker_Small 1", "unquoted\r\n"));
    load_build_dat_1d34e(&mut heap, CALL, GROUPS, &mut host).unwrap();
    assert_eq!(host.errors, [(IMAGE + 0x3e660, 0x1d4f4)]);
    let row = heap.word(GROUPS + 0x50, 0);
    assert_eq!(heap.word(row + 8, 0), 0);

    let mut host = Host::new(synthetic("Bunker_Small 1", "\"a\"\r\n"));
    host.fail_alloc = true;
    load_build_dat_1d34e(&mut heap, CALL, GROUPS, &mut host).unwrap();
    assert!(!host.open && host.errors == [(IMAGE + 0x3e690, 0x1d50f)]);
    assert_eq!(heap.word(GROUPS + 0x50, 0), 0);
}

#[test]
fn signed_counts_and_quote_extraction_match_constructor_branches() {
    assert_eq!(decimal_2e673(b"\x0b-4294967297x"), u32::MAX);
    assert_eq!(decimal_2e673(b" +4294967297x"), 1);
    let mut heap = setup();
    let mut host = Host::new(synthetic("Bunker_Small -16", ""));
    load_build_dat_1d34e(&mut heap, CALL, GROUPS, &mut host).unwrap();
    assert!(host.errors.is_empty());
    assert_eq!(heap.word(GROUPS + 0x48, 0), (-16i32) as u32);
    assert_eq!(heap.word(GROUPS + 0x4c, 0), 0);
    assert_eq!(heap.word(GROUPS + 0x50, 0), 0);
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 BuildDat oracle"]
fn real_build_dat_matches_two_native_constructors() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_BUILD_DAT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-build-dat.exe")
        });
    let native = Command::new(oracle)
        .arg(root.join("ArealMap.dll"))
        .current_dir(&root)
        .output()
        .expect("launch native BuildDat oracle");
    assert!(
        native.status.success(),
        "native oracle: {} {}",
        native.status,
        String::from_utf8_lossy(&native.stderr)
    );
    let mut heap = setup();
    let mut host = Host::new(std::fs::read(root.join("BuildDat.lst")).unwrap());
    let mut actual = Vec::new();
    for _ in 0..2 {
        load_build_dat_1d34e(&mut heap, CALL, GROUPS, &mut host).unwrap();
        assert!(host.errors.is_empty() && !host.open);
        actual.extend(snapshot(&heap));
    }
    assert_eq!(actual.len(), native.stdout.len());
    if let Some(offset) = actual.iter().zip(&native.stdout).position(|(a, b)| a != b) {
        panic!(
            "native BuildDat byte {offset:#x}: expected {:02x}, got {:02x}",
            native.stdout[offset], actual[offset]
        );
    }
}
