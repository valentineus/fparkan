use super::*;
use crate::{oracle, property};
use fparkan_nres::{EntryId, NresDocument, ReadProfile};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const ARCHIVE: u32 = 0x500000;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    Register(u32, u32),
    Open([u8; 32], u32, u32),
    Find(u32, [u8; 32], u32),
    Address(u32, u32, u32, u32),
    Length(u32, u32, u32),
    Release(u32, u32),
    Allocate(u32, u32),
    Free(u32, u32),
}

#[derive(Default)]
struct Host {
    events: Vec<Event>,
    next: u32,
    fail_at: Option<usize>,
    on_open: Option<(u32, u32)>,
    on_release: Option<(u32, u32)>,
}

impl Host {
    fn event(&mut self, event: Event, rva: u32) -> Result<(), TransformError> {
        let index = self.events.len();
        self.events.push(event);
        if self.fail_at == Some(index) {
            Err(TransformError::Call { rva, address: 0 })
        } else {
            Ok(())
        }
    }
}

impl RowAllocator for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, TransformError> {
        self.event(Event::Allocate(bytes, rva), rva)?;
        self.next += 1;
        let address = 0x300000 + self.next * 0x10000;
        assert!(heap
            .blocks
            .insert(address, vec![0xbaadf00d; (bytes as usize).div_ceil(4)])
            .is_none());
        Ok(address)
    }

    fn free(&mut self, heap: &mut Heap, block: u32, rva: u32) -> Result<(), TransformError> {
        self.event(Event::Free(block, rva), rva)?;
        assert!(heap.blocks.remove(&block).is_some());
        Ok(())
    }
}

impl CatalogHost for Host {
    fn register_cleanup(
        &mut self,
        _: &mut Heap,
        callback: u32,
        rva: u32,
    ) -> Result<(), TransformError> {
        self.event(Event::Register(callback, rva), rva)
    }

    fn open_archive(
        &mut self,
        heap: &mut Heap,
        key: &[u8; 32],
        mode: u32,
        rva: u32,
    ) -> Result<u32, TransformError> {
        self.event(Event::Open(*key, mode, rva), rva)?;
        if let Some((address, value)) = self.on_open.take() {
            write_word(heap, address, value, rva)?;
        }
        Ok(if key[..12].eq_ignore_ascii_case(b"effects.rlb\0") {
            ARCHIVE
        } else {
            0
        })
    }

    fn find_resource(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        key: &[u8; 32],
        rva: u32,
    ) -> Result<u32, TransformError> {
        self.event(Event::Find(receiver, *key, rva), rva)?;
        Ok(if key[..11].eq_ignore_ascii_case(b"r_shield_g\0") {
            0
        } else if key[..10].eq_ignore_ascii_case(b"exp_rbr_l\0") {
            1
        } else {
            u32::MAX
        })
    }

    fn resource_address(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        ordinal: u32,
        touch: u32,
        rva: u32,
    ) -> Result<u32, TransformError> {
        self.event(Event::Address(receiver, ordinal, touch, rva), rva)?;
        Ok(if ordinal == 0 { 0 } else { 0x600001 })
    }

    fn resource_length(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        ordinal: u32,
        rva: u32,
    ) -> Result<u32, TransformError> {
        self.event(Event::Length(receiver, ordinal, rva), rva)?;
        Ok(100 + ordinal)
    }

    fn release_archive(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        rva: u32,
    ) -> Result<(), TransformError> {
        self.event(Event::Release(receiver, rva), rva)?;
        if let Some((address, value)) = self.on_release.take() {
            write_word(heap, address, value, rva)?;
        }
        Ok(())
    }
}

fn key(bytes: &[u8]) -> [u8; 32] {
    assert!(bytes.len() < 32);
    let mut key = [0x77; 32];
    key[..bytes.len()].copy_from_slice(bytes);
    key[bytes.len()] = 0;
    key
}

fn fresh() -> (Heap, Host) {
    let mut heap = Heap::default();
    heap.blocks.insert(IMAGE + NAMES, vec![0xeeeeeeee; 20]);
    let mut host = Host::default();
    initialize_catalog_41d0(&mut heap, IMAGE, &mut host).unwrap();
    (heap, host)
}

fn open(heap: &mut Heap, host: &mut Host, name: &[u8]) -> Result<u32, CatalogError> {
    let mut scratch = [0xa5; 64];
    open_resource_4320(
        heap,
        IMAGE,
        0,
        Some(&key(b"effects.rlb")),
        Some(&key(name)),
        &mut scratch,
        host,
    )
}

#[test]
fn initialize_open_duplicate_hole_and_release() {
    let (mut heap, mut host) = fresh();
    assert_eq!(host.events, [Event::Register(IMAGE + 0x4260, 0x4251)]);
    for (offset, table) in [
        (NAMES, 0x1e4f4),
        (ARCHIVES, 0x1e4f0),
        (PAYLOADS, 0x1e4ec),
        (LENGTHS, 0x1e4f8),
        (REFERENCES, 0x1e4f8),
    ] {
        assert_eq!(read_word(&heap, IMAGE + offset, 0), Ok(IMAGE + table));
        for i in [4, 8, 12] {
            assert_eq!(read_word(&heap, IMAGE + offset + i, 0), Ok(0));
        }
    }
    host.events.clear();
    assert_eq!(open(&mut heap, &mut host, b"r_shield_g"), Ok(0));
    assert_eq!(read_word(&heap, IMAGE + NAMES + 8, 0), Ok(1));
    let payloads = read_word(&heap, IMAGE + PAYLOADS + 4, 0).unwrap();
    assert_eq!(read_word(&heap, payloads, 0), Ok(0));
    assert_eq!(host.events.len(), 9);
    host.events.clear();
    assert_eq!(open(&mut heap, &mut host, b"R_SHIELD_G"), Ok(0));
    assert!(host.events.is_empty());
    let refs = read_word(&heap, IMAGE + REFERENCES + 4, 0).unwrap();
    assert_eq!(read_word(&heap, refs, 0), Ok(2));
    write_word(&mut heap, refs, u32::MAX, 0).unwrap();
    assert_eq!(open(&mut heap, &mut host, b"r_shield_g"), Ok(0));
    assert_eq!(read_word(&heap, refs, 0), Ok(0));
    assert_eq!(open(&mut heap, &mut host, b"exp_rbr_l"), Ok(0));
    assert_eq!(read_word(&heap, IMAGE + NAMES + 8, 0), Ok(1));
    assert_eq!(read_word(&heap, refs, 0), Ok(1));
    host.events.clear();
    release_catalog_4260(&mut heap, IMAGE, &mut host).unwrap();
    assert_eq!(host.events.len(), 6);
    assert_eq!(host.events[0], Event::Release(ARCHIVE, 0x4282));
    let free_sites: Vec<_> = host.events[1..]
        .iter()
        .map(|event| match event {
            Event::Free(_, site) => *site,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(free_sites, [0x42a4, 0x42bd, 0x42d9, 0x42f5, 0x4311]);
}

#[test]
fn missing_keys_and_failures_preserve_scratch_and_prior_effects() {
    let (mut heap, mut host) = fresh();
    host.events.clear();
    let mut scratch = [0xa5; 64];
    assert_eq!(
        open_resource_4320(
            &mut heap,
            IMAGE,
            0,
            None,
            Some(&key(b"x")),
            &mut scratch,
            &mut host
        ),
        Ok(u32::MAX)
    );
    assert_eq!(
        (scratch[0], scratch[32], scratch[33], scratch[34]),
        (0, b'x', 0, 0xa5)
    );
    assert!(host.events.is_empty());
    assert_eq!(
        open_resource_4320(
            &mut heap,
            IMAGE,
            0,
            Some(&[1; 32]),
            None,
            &mut scratch,
            &mut host
        ),
        Err(CatalogError::UnterminatedInput {
            half: KeyHalf::Archive,
            rva: 0x4334
        })
    );
    assert_eq!(open(&mut heap, &mut host, b"missing"), Ok(u32::MAX));
    assert!(matches!(
        &host.events[..],
        [
            Event::Open(_, 4, 0x4419),
            Event::Find(ARCHIVE, _, 0x444c),
            Event::Release(ARCHIVE, 0x445a)
        ]
    ));
    host.events.clear();
    host.fail_at = Some(2);
    assert_eq!(
        open(&mut heap, &mut host, b"r_shield_g"),
        Err(CatalogError::Effect(TransformError::Call {
            rva: 0x446f,
            address: 0
        }))
    );
    assert_eq!(read_word(&heap, IMAGE + NAMES + 8, 0), Ok(0));
    assert_eq!(host.events.len(), 3);
}

#[test]
fn callbacks_can_change_the_count_before_publication() {
    let (mut heap, mut host) = fresh();
    assert_eq!(open(&mut heap, &mut host, b"r_shield_g"), Ok(0));
    host.on_open = Some((IMAGE + NAMES + 8, 2));
    host.events.clear();
    assert_eq!(open(&mut heap, &mut host, b"exp_rbr_l"), Ok(1));
    assert_eq!(read_word(&heap, IMAGE + NAMES + 8, 0), Ok(2));
    assert_eq!(read_word(&heap, IMAGE + ARCHIVES + 8, 0), Ok(1));
    assert_eq!(read_word(&heap, IMAGE + REFERENCES + 8, 0), Ok(1));
    assert!(!host
        .events
        .iter()
        .any(|event| matches!(event, Event::Allocate(..))));
    host.on_release = Some((IMAGE + NAMES + 8, 1));
    host.events.clear();
    release_catalog_4260(&mut heap, IMAGE, &mut host).unwrap();
    assert_eq!(
        host.events
            .iter()
            .filter(|event| matches!(event, Event::Release(..)))
            .count(),
        1
    );
}

const STEPS: usize = 1024;
const INPUT_STEP: usize = 68;
const OUTPUT_STEP: usize = 252;
const REQUEST: usize = STEPS * INPUT_STEP;
const RESPONSE: usize = STEPS * OUTPUT_STEP;
const PAYLOAD_BASE: u32 = 0x6000_0000;

fn root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}

fn nul_bytes(key: &[u8; 32]) -> &[u8] {
    &key[..key.iter().position(|&byte| byte == 0).unwrap()]
}

struct NativeHost {
    memory: Host,
    document: NresDocument,
    opens: u32,
}

impl RowAllocator for NativeHost {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, TransformError> {
        self.memory.allocate(heap, bytes, rva)
    }

    fn free(&mut self, heap: &mut Heap, block: u32, rva: u32) -> Result<(), TransformError> {
        self.memory.free(heap, block, rva)
    }
}

impl CatalogHost for NativeHost {
    fn register_cleanup(
        &mut self,
        heap: &mut Heap,
        callback: u32,
        rva: u32,
    ) -> Result<(), TransformError> {
        self.memory.register_cleanup(heap, callback, rva)
    }

    fn open_archive(
        &mut self,
        _: &mut Heap,
        key: &[u8; 32],
        mode: u32,
        _: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(mode, 4);
        if nul_bytes(key).eq_ignore_ascii_case(b"effects.rlb") {
            self.opens += 1;
            Ok(ARCHIVE)
        } else {
            Ok(0)
        }
    }

    fn find_resource(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        key: &[u8; 32],
        _: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(receiver, ARCHIVE);
        Ok(self
            .document
            .find_bytes(nul_bytes(key))
            .map_or(u32::MAX, |id| id.0))
    }

    fn resource_address(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        ordinal: u32,
        touch: u32,
        _: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!((receiver, touch), (ARCHIVE, 0));
        assert!(self
            .document
            .payload_offset(EntryId(ordinal), touch)
            .is_some());
        Ok(PAYLOAD_BASE + ordinal)
    }

    fn resource_length(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        ordinal: u32,
        _: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(receiver, ARCHIVE);
        Ok(self.document.entry_size(EntryId(ordinal)))
    }

    fn release_archive(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        _: u32,
    ) -> Result<(), TransformError> {
        assert_eq!(receiver, ARCHIVE);
        self.opens = self.opens.checked_sub(1).unwrap();
        Ok(())
    }
}

fn hash(bytes: &[u8]) -> u32 {
    bytes.iter().fold(2166136261u32, |hash, byte| {
        (hash ^ u32::from(*byte)).wrapping_mul(16777619)
    })
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn run_sequence(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let data = std::fs::read(root().join("effects.rlb")).expect("GOG effects.rlb");
    let document = fparkan_nres::decode(data.into(), ReadProfile::Strict).unwrap();
    let mut host = NativeHost {
        memory: Host::default(),
        document,
        opens: 0,
    };
    let mut heap = Heap::default();
    heap.blocks.insert(IMAGE + NAMES, vec![0; 20]);
    initialize_catalog_41d0(&mut heap, IMAGE, &mut host).unwrap();
    for step in 0..STEPS {
        let at = step * INPUT_STEP;
        let present = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let archive: [u8; 32] = bytes[at + 4..at + 36].try_into().unwrap();
        let name: [u8; 32] = bytes[at + 36..at + 68].try_into().unwrap();
        let mut scratch = [0xa5; 64];
        let result = open_resource_4320(
            &mut heap,
            IMAGE,
            0,
            (present & 1 != 0).then_some(&archive),
            (present & 2 != 0).then_some(&name),
            &mut scratch,
            &mut host,
        )
        .unwrap();
        let out = &mut bytes[REQUEST + step * OUTPUT_STEP..REQUEST + (step + 1) * OUTPUT_STEP];
        out.fill(0);
        put(out, 0, result);
        let headers = [NAMES, ARCHIVES, PAYLOADS, LENGTHS, REFERENCES];
        for (i, header) in headers.into_iter().enumerate() {
            let base = IMAGE + header;
            put(out, 4 + i * 16, read_word(&heap, base, 0).unwrap() - IMAGE);
            put(
                out,
                8 + i * 16,
                u32::from(read_word(&heap, base + 4, 0).unwrap() != 0),
            );
            put(out, 12 + i * 16, read_word(&heap, base + 8, 0).unwrap());
            put(out, 16 + i * 16, read_word(&heap, base + 12, 0).unwrap());
        }
        let count = read_word(&heap, IMAGE + NAMES + 8, 0).unwrap();
        assert!(count <= 2);
        let arrays = headers.map(|header| read_word(&heap, IMAGE + header + 4, 0).unwrap());
        for row in 0..count {
            let dst = 84 + row as usize * 84;
            for half in 0..2u32 {
                for i in 0..32u32 {
                    let value = heap.byte(arrays[0] + row * 64 + half * 32 + i, 0);
                    out[dst + (half * 32 + i) as usize] = value;
                    if value == 0 {
                        break;
                    }
                }
            }
            let archive = read_word(&heap, arrays[1] + row * 4, 0).unwrap();
            let payload = read_word(&heap, arrays[2] + row * 4, 0).unwrap();
            let length = read_word(&heap, arrays[3] + row * 4, 0).unwrap();
            let refs = read_word(&heap, arrays[4] + row * 4, 0).unwrap();
            let digest = if payload == 0 {
                0
            } else {
                hash(
                    host.document
                        .payload(EntryId(payload - PAYLOAD_BASE))
                        .unwrap(),
                )
            };
            for (i, value) in [
                u32::from(archive != 0),
                u32::from(payload != 0),
                length,
                refs,
                digest,
            ]
            .into_iter()
            .enumerate()
            {
                put(out, dst + 64 + i * 4, value);
            }
        }
    }
    release_catalog_4260(&mut heap, IMAGE, &mut host).unwrap();
    assert_eq!(host.opens, 0);
    0
}

fn sequence(steps: impl IntoIterator<Item = (u32, u8)>) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    let mut count = 0;
    for (step, (case, tail)) in steps.into_iter().enumerate() {
        assert!(step < STEPS);
        let (present, archive, name): (u32, &[u8], &[u8]) = match case {
            0 => (0, b"effects.rlb", b"r_shield_g"),
            1 => (1, b"effects.rlb", b"r_shield_g"),
            2 => (3, b"__fparkan_missing__.rlb", b"r_shield_g"),
            3 => (3, b"effects.rlb", b"never_resource"),
            4 => (3, b"effects.rlb", b"r_shield_g"),
            5 => (3, b"EFFECTS.RLB", b"R_SHIELD_G"),
            6 => (3, b"effects.rlb", b"exp_rbr_l"),
            7 => (3, b"EFFECTS.RLB", b"EXP_RBR_L"),
            _ => unreachable!(),
        };
        let at = step * INPUT_STEP;
        put(&mut bytes, at, present);
        bytes[at + 4..at + INPUT_STEP].fill(tail);
        for (start, key) in [(at + 4, archive), (at + 36, name)] {
            bytes[start..start + key.len()].copy_from_slice(key);
            bytes[start + key.len()] = 0;
        }
        count += 1;
    }
    assert_eq!(count, STEPS);
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    assert_eq!(
        inputs.len(),
        1,
        "each packet is a complete cold catalog sequence"
    );
    let exe = std::env::var_os("FPARKAN_EFFECT_MANAGER_RESOURCES_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/contact-support-18800/stage-cascade/effect-manager-resources.exe")
            .into_os_string()
    });
    let root = root().canonicalize().unwrap();
    let mut command = Command::new(exe);
    command
        .current_dir(&root)
        .arg(root.join("AniMesh.dll"))
        .arg("--catalog");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the GOG resource archive and x86 Effect oracle"]
fn linked_catalog_matches_original() {
    let mut packet = sequence((0..STEPS).map(|step| ((step % 8) as u32, step as u8)));
    let (eax, expected) = original(std::slice::from_ref(&packet)).pop().unwrap();
    assert_eq!(run_sequence(&mut packet), eax);
    if let Some(at) = packet
        .iter()
        .zip(&expected)
        .position(|(actual, expected)| actual != expected)
    {
        panic!(
            "catalog step {} byte {:#x}: Rust {:02x}, original {:02x}",
            (at - REQUEST) / OUTPUT_STEP,
            (at - REQUEST) % OUTPUT_STEP,
            packet[at],
            expected[at]
        );
    }
}

#[test]
#[ignore = "requires the GOG resource archive and x86 Effect oracle"]
fn generated_catalog_sequence_matches_original() {
    property::compare(
        "Effect.dll RVA 0x41d0/0x4320 linked catalog sequence",
        property::seed(0x4320),
        1,
        prop::collection::vec((0u32..8, any::<u8>()), STEPS),
        sequence,
        original,
        run_sequence,
    );
}
