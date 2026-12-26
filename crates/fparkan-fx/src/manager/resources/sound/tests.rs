use super::*;
use crate::manager::resources::{sound_rows::retire_sound_handle_6950, RowAllocator};
use crate::{oracle, property};
use fparkan_nres::{EntryId, NresDocument, ReadProfile};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const MANAGER: u32 = 0x210000;
const KEY: u32 = 0x200000;
const ARCHIVE: u32 = 0x500000;
const PAYLOAD: u32 = 0x6000_0000;
const STEPS: usize = 64;
const INPUT_STEP: usize = 28;
const OUTPUT_STEP: usize = 1116;
const REQUEST: usize = STEPS * INPUT_STEP;
const RESPONSE: usize = STEPS * OUTPUT_STEP;
const HEADERS: [u32; 5] = [KEYS, ARCHIVES, PAYLOADS, LENGTHS, REFERENCES];

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|word| get(word, 0)).collect()
}

fn make_key(which: u32) -> [u8; 64] {
    let archive: &[u8] = match which {
        1 => b"SOUNDS.LIB",
        4 => b"__fparkan_missing__.lib",
        5 => b"",
        _ => b"sounds.lib",
    };
    let name: &[u8] = match which {
        1 => b"HIT_SHLD.WAV",
        2 => b"exp_tree.wav",
        3 => b"__fparkan_missing__.wav",
        6 => b"",
        _ => b"hit_shld.wav",
    };
    let mut key = [0; 64];
    key[..archive.len()].copy_from_slice(archive);
    key[32..32 + name.len()].copy_from_slice(name);
    key
}

fn nul(bytes: &[u8; 32]) -> &[u8] {
    &bytes[..bytes.iter().position(|&b| b == 0).unwrap()]
}

fn hash(bytes: &[u8]) -> u32 {
    bytes.iter().fold(2166136261u32, |hash, &byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16777619)
    })
}

#[derive(Default)]
struct Host {
    document: Option<NresDocument>,
    allocation: u32,
    opens: u32,
    events: Vec<(&'static str, u32)>,
    raw: u32,
    mutate: bool,
    callback: [u32; 4],
    fail_open: bool,
    on_find: Option<(u32, u32)>,
    change_arithmetic: bool,
}

impl RowAllocator for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, TransformError> {
        self.events.push(("allocate", rva));
        self.allocation += 1;
        let address = 0x300000 + self.allocation * 0x10000;
        assert!(heap
            .blocks
            .insert(address, vec![0xa5a5_a5a5; (bytes as usize).div_ceil(4)])
            .is_none());
        Ok(address)
    }

    fn free(&mut self, heap: &mut Heap, address: u32, rva: u32) -> Result<(), TransformError> {
        self.events.push(("free", rva));
        assert!(heap.blocks.remove(&address).is_some());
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
        assert_eq!(callback, IMAGE + 0x6890);
        self.events.push(("register", rva));
        Ok(())
    }

    fn open_archive(
        &mut self,
        _: &mut Heap,
        key: &[u8; 32],
        mode: u32,
        rva: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(mode, 4);
        self.events.push(("open", rva));
        if self.fail_open || !nul(key).eq_ignore_ascii_case(b"sounds.lib") {
            Ok(0)
        } else {
            self.opens += 1;
            Ok(ARCHIVE)
        }
    }

    fn find_resource(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        key: &[u8; 32],
        rva: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(receiver, ARCHIVE);
        self.events.push(("find", rva));
        if let Some((at, value)) = self.on_find.take() {
            write_word(heap, at, value, rva)?;
        }
        Ok(if let Some(document) = &self.document {
            document.find_bytes(nul(key)).map_or(u32::MAX, |id| id.0)
        } else if nul(key).eq_ignore_ascii_case(b"hit_shld.wav") {
            0
        } else if nul(key).eq_ignore_ascii_case(b"exp_tree.wav") {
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
        assert_eq!((receiver, touch), (ARCHIVE, 0));
        self.events.push(("address", rva));
        Ok(PAYLOAD + ordinal)
    }

    fn resource_length(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        ordinal: u32,
        rva: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(receiver, ARCHIVE);
        self.events.push(("length", rva));
        Ok(self
            .document
            .as_ref()
            .map_or(100 + ordinal, |doc| doc.entry_size(EntryId(ordinal))))
    }

    fn release_archive(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        rva: u32,
    ) -> Result<(), TransformError> {
        assert_eq!(receiver, ARCHIVE);
        self.events.push(("release", rva));
        self.opens = self.opens.checked_sub(1).unwrap();
        Ok(())
    }
}

impl SoundProviderHost for Host {
    fn create_sound(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        count: u32,
        parameters: [u32; 2],
        rva: u32,
        arithmetic: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError> {
        assert_eq!((receiver, count), (0x1234, 1));
        self.events.push(("sound", rva));
        self.callback = [
            1,
            parameters[1],
            u32::from(parameters[0] != 0),
            read_word(heap, MANAGER + 0x8c, rva)?,
        ];
        if self.mutate {
            let replacement = make_key(2);
            for (i, &byte) in replacement[32..].iter().enumerate() {
                write_byte(heap, KEY + 32 + i as u32, byte, rva)?;
            }
        }
        if self.change_arithmetic {
            arithmetic.stack.fld_m32(0x3f80_0000);
            *arithmetic.mxcsr = 0x1fa0;
            *arithmetic.cell = 0x3f7f_f800;
        }
        Ok(self.raw)
    }
}

fn fresh() -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(IMAGE + 0x23b00, vec![0; 0x300 / 4]);
    heap.blocks.insert(MANAGER, vec![0; 0xb8 / 4]);
    write_word(&mut heap, MANAGER + 0x2c, 0x1234, 0).unwrap();
    heap.blocks.insert(KEY, vec![0; 16]);
    heap
}

fn lookup(
    heap: &mut Heap,
    key: u32,
    mode: u32,
    scratch: u32,
    host: &mut Host,
) -> Result<u32, TransformError> {
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    get_sound_65a0(
        heap,
        IMAGE,
        MANAGER,
        key,
        mode,
        scratch,
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        host,
    )
}

#[test]
fn handles_reuse_modes_missing_payload_and_retirement() {
    let mut heap = fresh();
    let mut host = Host {
        raw: 33,
        ..Host::default()
    };
    heap.blocks.insert(KEY, words(&make_key(0)));
    for (mode, flags) in [0, 0x200, 2, 0x202, 0].into_iter().enumerate() {
        assert_eq!(
            lookup(&mut heap, KEY, mode as u32, 0x76543210, &mut host),
            Ok(32)
        );
        assert_eq!(host.callback, [1, flags, 1, mode as u32]);
    }
    assert_eq!(read_word(&heap, IMAGE + KEYS + 8, 0), Ok(1));
    let refs = read_word(&heap, IMAGE + REFERENCES + 4, 0).unwrap();
    assert_eq!(read_word(&heap, refs, 0), Ok(5));
    assert_eq!(retire_sound_handle_6950(&mut heap, MANAGER, 32), Ok(0));
    host.events.clear();
    assert_eq!(lookup(&mut heap, KEY, 3, 0, &mut host), Ok(32));
    assert!(host.events.is_empty());
    assert_eq!(read_word(&heap, refs, 0), Ok(6));
    let rows = read_word(&heap, MANAGER + 0x88, 0).unwrap();
    assert_eq!(read_word(&heap, rows + 4, 0), Ok(0x76543201));

    heap.blocks.insert(KEY, words(&make_key(3)));
    host.raw = 0;
    assert_eq!(
        lookup(&mut heap, KEY, 2, 0x76543210, &mut host),
        Ok(u32::MAX)
    );
    assert_eq!(host.callback, [1, 2, 0, 5]);
    let rows = read_word(&heap, MANAGER + 0x88, 0).unwrap();
    assert_eq!(read_word(&heap, rows + 5 * 12 + 4, 0), Ok(0x76543201));
    assert_eq!(read_word(&heap, rows + 5 * 12 + 8, 0), Ok(u32::MAX));
    release_sound_catalog_6890(&mut heap, IMAGE, &mut host).unwrap();
    assert_eq!(host.opens, 0);
}

#[test]
fn live_key_and_counts_are_read_after_resource_callbacks() {
    let mut heap = fresh();
    let mut host = Host {
        raw: 1,
        ..Host::default()
    };
    heap.blocks.insert(KEY, words(&make_key(0)));
    // The callback changes the caller's key before the catalog copies it.
    host.on_find = Some((KEY + 32, u32::from_le_bytes(*b"exp_")));
    assert_eq!(lookup(&mut heap, KEY, 0, 0, &mut host), Ok(0));
    let keys = read_word(&heap, IMAGE + KEYS + 4, 0).unwrap();
    assert_eq!(
        read_word(&heap, keys + 32, 0),
        Ok(u32::from_le_bytes(*b"exp_"))
    );
    assert_eq!(lookup(&mut heap, keys, 3, 0, &mut host), Ok(0));
    assert_eq!(read_word(&heap, IMAGE + KEYS + 8, 0), Ok(1));
    assert_eq!(retire_sound_handle_6950(&mut heap, MANAGER, 0), Ok(0));
    host.mutate = true;
    heap.blocks.insert(KEY, words(&make_key(2)));
    assert_eq!(lookup(&mut heap, KEY, 1, 0, &mut host), Ok(0));
    release_sound_catalog_6890(&mut heap, IMAGE, &mut host).unwrap();
    assert_eq!(host.opens, 0);
}

#[test]
fn callback_count_changes_select_overwrite_and_cleanup_releases_live_rows() {
    let mut heap = fresh();
    let mut host = Host {
        raw: 1,
        ..Host::default()
    };
    heap.blocks.insert(KEY, words(&make_key(0)));
    assert_eq!(lookup(&mut heap, KEY, 0, 0, &mut host), Ok(0));
    heap.blocks.insert(KEY, words(&make_key(2)));
    host.on_find = Some((IMAGE + KEYS + 8, 2));
    assert_eq!(lookup(&mut heap, KEY, 0, 0, &mut host), Ok(0));
    assert_eq!(read_word(&heap, IMAGE + KEYS + 8, 0), Ok(2));
    for header in [ARCHIVES, PAYLOADS, LENGTHS, REFERENCES] {
        assert_eq!(read_word(&heap, IMAGE + header + 8, 0), Ok(1));
    }
    host.events.clear();
    release_sound_catalog_6890(&mut heap, IMAGE, &mut host).unwrap();
    assert_eq!(host.opens, 0);
    assert_eq!(
        host.events
            .iter()
            .map(|(event, _)| *event)
            .collect::<Vec<_>>(),
        ["release", "release", "free", "free", "free", "free", "free"]
    );
    for (header, table) in [
        (KEYS, 0x1e4f4),
        (ARCHIVES, 0x1e4f0),
        (PAYLOADS, 0x1e5f8),
        (LENGTHS, 0x1e4f8),
        (REFERENCES, 0x1e4f8),
    ] {
        assert_eq!(read_word(&heap, IMAGE + header, 0), Ok(IMAGE + table));
    }
    assert_eq!(heap.byte(IMAGE + INITIALIZED, 0) & 1, 1);
}

#[test]
fn archive_call_reads_only_the_terminated_component() {
    let mut heap = fresh();
    heap.blocks.remove(&KEY);
    heap.blocks.insert(KEY, vec![u32::from_le_bytes(*b"s\0xx")]);
    heap.blocks
        .insert(KEY + 32, vec![u32::from_le_bytes(*b"x\0xx")]);
    let mut host = Host {
        raw: 1,
        ..Host::default()
    };
    assert_eq!(lookup(&mut heap, KEY, 0, 0, &mut host), Ok(0));
    assert_eq!(host.callback, [1, 0, 0, 0]);
    assert_eq!(
        host.events
            .iter()
            .filter(|(event, _)| *event == "open")
            .count(),
        1
    );
}

#[test]
fn sound_callback_shares_the_callers_arithmetic() {
    let mut heap = fresh();
    heap.blocks.insert(KEY, words(&make_key(0)));
    let mut host = Host {
        raw: 1,
        change_arithmetic: true,
        ..Host::default()
    };
    let mut stack = X87Stack::EMPTY;
    let mut expected = stack;
    expected.fld_m32(0x3f80_0000);
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    assert_eq!(
        get_sound_65a0(
            &mut heap,
            IMAGE,
            MANAGER,
            KEY,
            0,
            0,
            &mut EffectArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                cell: &mut cell
            },
            &mut host
        ),
        Ok(0)
    );
    assert_eq!((stack, mxcsr, cell), (expected, 0x1fa0, 0x3f7f_f800));
}

fn sequence(input: impl IntoIterator<Item = [u32; 7]>) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    let mut count = 0;
    for (step, row) in input.into_iter().enumerate() {
        assert!(step < STEPS);
        for (i, value) in row.into_iter().enumerate() {
            put(&mut packet, step * INPUT_STEP + i * 4, value);
        }
        count += 1;
    }
    assert_eq!(count, STEPS);
    packet
}

fn root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}

fn run_sequence(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let bytes = std::fs::read(root().join("sounds.lib")).expect("GOG sounds.lib");
    let document = fparkan_nres::decode(bytes.into(), ReadProfile::Strict).unwrap();
    let mut host = Host {
        document: Some(document),
        ..Host::default()
    };
    let mut heap = fresh();
    for step in 0..STEPS {
        let at = step * INPUT_STEP;
        let [op, which, mode, raw, scratch, selector, mutate] =
            std::array::from_fn(|i| get(packet, at + i * 4));
        assert!(op <= 2 && which <= 7 && (mutate == 0 || which != 7));
        heap.blocks.insert(KEY, words(&make_key(which)));
        host.raw = raw;
        host.mutate = mutate != 0;
        host.callback = [0; 4];
        let catalog_count = read_word(&heap, IMAGE + KEYS + 8, 0).unwrap();
        let key = if which == 7 && catalog_count != 0 {
            read_word(&heap, IMAGE + KEYS + 4, 0).unwrap() + selector % catalog_count * 64
        } else {
            KEY
        };
        let result = match op {
            0 => lookup(&mut heap, key, mode, scratch, &mut host).unwrap(),
            1 => {
                let count = read_word(&heap, MANAGER + 0x8c, 0).unwrap();
                let rows = read_word(&heap, MANAGER + 0x88, 0).unwrap();
                let handle = if count != 0 && selector & 1 != 0 {
                    read_word(&heap, rows + ((selector >> 1) % count) * 12 + 8, 0).unwrap()
                } else {
                    raw
                };
                retire_sound_handle_6950(&mut heap, MANAGER, handle).unwrap()
            }
            2 => {
                if selector < catalog_count {
                    let refs = read_word(&heap, IMAGE + REFERENCES + 4, 0).unwrap();
                    let address = refs + selector * 4;
                    let old = read_word(&heap, address, 0).unwrap();
                    write_word(&mut heap, address, 0, 0).unwrap();
                    old
                } else {
                    u32::MAX
                }
            }
            _ => unreachable!(),
        };
        let out = &mut packet[REQUEST + step * OUTPUT_STEP..REQUEST + (step + 1) * OUTPUT_STEP];
        out.fill(0);
        put(out, 0, result);
        put(out, 4, u32::from(heap.byte(IMAGE + INITIALIZED, 0)));
        for (i, header) in HEADERS.into_iter().enumerate() {
            let header = IMAGE + header;
            for (j, value) in [
                match read_word(&heap, header, 0).unwrap() {
                    0 => 0,
                    table => table.wrapping_sub(IMAGE),
                },
                u32::from(read_word(&heap, header + 4, 0).unwrap() != 0),
                read_word(&heap, header + 8, 0).unwrap(),
                read_word(&heap, header + 12, 0).unwrap(),
            ]
            .into_iter()
            .enumerate()
            {
                put(out, 8 + i * 16 + j * 4, value);
            }
        }
        let rows = read_word(&heap, MANAGER + 0x88, 0).unwrap();
        let row_count = read_word(&heap, MANAGER + 0x8c, 0).unwrap();
        for (i, value) in [
            u32::from(rows != 0),
            row_count,
            read_word(&heap, MANAGER + 0x90, 0).unwrap(),
            host.callback[0],
            host.callback[1],
            host.callback[2],
            host.callback[3],
        ]
        .into_iter()
        .enumerate()
        {
            put(out, 88 + i * 4, value);
        }
        for (i, byte) in out[116..180].iter_mut().enumerate() {
            *byte = heap.byte(KEY + i as u32, 0);
        }
        assert!(row_count <= 64);
        let count = read_word(&heap, IMAGE + KEYS + 8, 0).unwrap();
        assert!(count <= 2);
        let arrays = HEADERS.map(|header| read_word(&heap, IMAGE + header + 4, 0).unwrap());
        for row in 0..count {
            let at = 180 + row as usize * 84;
            for i in 0..64 {
                out[at + i] = heap.byte(arrays[0] + row * 64 + i as u32, 0);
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
                        .as_ref()
                        .unwrap()
                        .payload(EntryId(payload - PAYLOAD))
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
                put(out, at + 64 + i * 4, value);
            }
        }
        for row in 0..row_count {
            for i in 0..3 {
                let value = read_word(&heap, rows + row * 12 + i * 4, 0).unwrap();
                put(out, 348 + row as usize * 12 + i as usize * 4, value);
            }
        }
    }
    release_sound_catalog_6890(&mut heap, IMAGE, &mut host).unwrap();
    // The fixture can clear a reference directly, just as the native input
    // does. Cleanup then deliberately leaves that archive unreleased.
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_SOUND_PROVIDER_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/effect_sound_provider.exe")
            .into_os_string()
    });
    let root = root().canonicalize().unwrap();
    inputs
        .iter()
        .map(|input| {
            // Every sequence needs a fresh process-wide catalog and atexit handler.
            let mut command = Command::new(&exe);
            command
                .current_dir(&root)
                .arg(root.join("AniMesh.dll"))
                .arg("--stdio");
            oracle::standalone_results(command, REQUEST, RESPONSE, std::slice::from_ref(input))
                .pop()
                .unwrap()
        })
        .collect()
}

#[test]
#[ignore = "requires SHA-checked GOG images, sounds.lib and x86 Effect oracle"]
fn linked_sound_sequence_matches_original() {
    let mut packet = sequence((0..STEPS).map(|step| {
        let cases = [
            [0, 0, 0, 33, 0x76543210, 0, 0],
            [0, 1, 1, 34, 0x11223344, 0, 0],
            [0, 2, 2, 0, 0xaabbccdd, 0, 1],
            [0, 3, 3, 0, 0x76543210, 0, 0],
            [1, 0, 0, 32, 0, 1, 0],
            [0, 7, 3, 55, 0x10101010, 0, 0],
            [0, 4, 0, 0, 0, 0, 0],
            [0, 5, 0, 0, 0, 0, 0],
            [0, 6, 0, 0, 0, 0, 0],
            [2, 0, 0, 0, 0, 0, 0],
            [0, 2, 0, 41, 0x99887766, 0, 0],
            [0, 7, u32::MAX, 43, 0x12345678, 1, 0],
        ];
        cases[step % cases.len()]
    }));
    let (eax, expected) = original(std::slice::from_ref(&packet)).pop().unwrap();
    assert_eq!(run_sequence(&mut packet), eax);
    if let Some(at) = packet.iter().zip(&expected).position(|(a, b)| a != b) {
        panic!(
            "sound step {} byte {:#x}: Rust {:02x}, original {:02x}",
            (at - REQUEST) / OUTPUT_STEP,
            (at - REQUEST) % OUTPUT_STEP,
            packet[at],
            expected[at]
        );
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images, sounds.lib and x86 Effect oracle"]
fn generated_sound_sequences_match_original() {
    let step = (
        0u32..3,
        0u32..8,
        prop_oneof![0u32..6, any::<u32>()],
        prop_oneof![Just(0), Just(1), Just(u32::MAX), any::<u32>()],
        any::<u32>(),
        0u32..4,
        any::<bool>(),
    );
    property::compare(
        "Effect.dll RVA 0x65a0 sound provider",
        property::seed(0x65a0),
        16,
        prop::collection::vec(step, STEPS),
        |rows| {
            sequence(
                rows.into_iter()
                    .map(|(op, key, mode, raw, scratch, selector, mutate)| {
                        [
                            op,
                            key,
                            mode,
                            raw,
                            scratch,
                            selector,
                            u32::from(mutate && key != 7),
                        ]
                    }),
            )
        },
        original,
        run_sequence,
    );
}
