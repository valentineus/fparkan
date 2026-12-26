use super::*;
use crate::manager::resources::{catalog::CatalogHost, RowAllocator};
use crate::{oracle, property};
use fparkan_nres::{EntryId, NresDocument, ReadProfile};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const COMMAND: u32 = 0x40000;
const MANAGER: u32 = 0x20000;
const ALTERNATE: u32 = 0x22000;
const DESCRIPTOR: u32 = 0x30000;
const ORIGINAL: u32 = 0x1001;
const REPLACEMENT: u32 = 0x1002;
const ALT_ROWS: u32 = 0x6000;
const IMAGE_HEADERS: u32 = IMAGE + 0x23b00;
const ARCHIVE: u32 = 0x7000;
const PAYLOAD: u32 = 0x6000_0000;
const REQUEST: usize = 40;
const RESPONSE: usize = 612;

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|b| get(b, 0)).collect()
}
fn root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}
fn document(name: &str) -> NresDocument {
    let bytes = std::fs::read(root().join(name)).expect("GOG resource archive");
    fparkan_nres::decode(bytes.into(), ReadProfile::Strict).unwrap()
}
fn nul(key: &[u8; 32]) -> &[u8] {
    &key[..key.iter().position(|&byte| byte == 0).unwrap()]
}

#[derive(Default)]
struct Host {
    sound: Option<NresDocument>,
    allocations: u32,
    raw: u32,
    actions: u32,
    replacement: u32,
    destroying: bool,
    create: [u32; 4],
    stops: u32,
    stop: [[u32; 5]; 2],
    freed_table: Option<u32>,
}
impl RowAllocator for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, _: u32) -> Result<u32, TransformError> {
        self.allocations += 1;
        let address = 0x10000 + self.allocations * 0x1000;
        assert!(heap
            .blocks
            .insert(address, vec![0xa5a5_a5a5; (bytes as usize).div_ceil(4)])
            .is_none());
        Ok(address)
    }
    fn free(&mut self, heap: &mut Heap, address: u32, _: u32) -> Result<(), TransformError> {
        if address == COMMAND {
            self.freed_table = Some(read_word(heap, address, 0)?);
        }
        assert!(heap.blocks.remove(&address).is_some());
        Ok(())
    }
}
impl CatalogHost for Host {
    fn register_cleanup(&mut self, _: &mut Heap, _: u32, _: u32) -> Result<(), TransformError> {
        Ok(())
    }
    fn open_archive(
        &mut self,
        _: &mut Heap,
        key: &[u8; 32],
        mode: u32,
        _: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(mode, 4);
        Ok(if nul(key).eq_ignore_ascii_case(b"sounds.lib") {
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
        _: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(receiver, ARCHIVE);
        Ok(if let Some(doc) = &self.sound {
            doc.find_bytes(nul(key)).map_or(u32::MAX, |id| id.0)
        } else if nul(key).eq_ignore_ascii_case(b"hit_shld.wav") {
            0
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
        _: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!((receiver, touch), (ARCHIVE, 0));
        Ok(PAYLOAD + ordinal)
    }
    fn resource_length(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        ordinal: u32,
        _: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!(receiver, ARCHIVE);
        Ok(self
            .sound
            .as_ref()
            .map_or(100, |doc| doc.entry_size(EntryId(ordinal))))
    }
    fn release_archive(
        &mut self,
        _: &mut Heap,
        receiver: u32,
        _: u32,
    ) -> Result<(), TransformError> {
        assert_eq!(receiver, ARCHIVE);
        Ok(())
    }
}
impl SoundProviderHost for Host {
    fn create_sound(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        count: u32,
        args: [u32; 2],
        rva: u32,
        _: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError> {
        assert_eq!((receiver, count), (ORIGINAL, 1));
        self.create = [
            1,
            args[1],
            u32::from(args[0] != 0),
            read_word(heap, MANAGER + 0x8c, rva)?,
        ];
        if self.actions & 1 != 0 {
            write_word(heap, COMMAND + 0x18, REPLACEMENT, rva)?;
        }
        Ok(self.raw)
    }
}
impl SoundCommandHost for Host {
    fn stop_sound(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        handle: u32,
        rva: u32,
        _: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError> {
        assert!(receiver == ORIGINAL || receiver == REPLACEMENT);
        let i = self.stops as usize;
        assert!(i < 2);
        self.stops += 1;
        self.stop[i] = [
            receiver,
            handle,
            read_word(heap, COMMAND + 0x9c, rva)?,
            u32::from(read_word(heap, COMMAND, rva)? == IMAGE + 0x1f048),
            match read_word(heap, COMMAND + 0x20, rva)? {
                MANAGER => 0x2001,
                ALTERNATE => 0x2002,
                other => other,
            },
        ];
        if self.destroying && self.actions & 2 != 0 {
            write_word(heap, COMMAND + 0x98, self.replacement, rva)?;
            write_word(heap, COMMAND + 0x20, ALTERNATE, rva)?;
        }
        Ok(0x12345678)
    }
}

fn heap_for(descriptor: &[u8; 0x94], replacement: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(IMAGE_HEADERS, vec![0; 0x300 / 4]);
    heap.blocks.insert(MANAGER, vec![0; 0xb8 / 4]);
    heap.blocks.insert(ALTERNATE, vec![0; 0xb8 / 4]);
    heap.blocks
        .insert(COMMAND - 4, vec![0xa5a5_a5a5; 0xa0 / 4 + 2]);
    heap.blocks.insert(DESCRIPTOR, words(descriptor));
    heap.blocks
        .insert(ALT_ROWS, vec![u32::MAX, 0x76543201, replacement]);
    for (at, value) in [
        (COMMAND + 0x24, DESCRIPTOR),
        (MANAGER + 0x2c, ORIGINAL),
        (MANAGER + 0x20, 0x2345),
        (ALTERNATE + 0x88, ALT_ROWS),
        (ALTERNATE + 0x8c, 1),
        (ALTERNATE + 0x90, 1),
    ] {
        write_word(&mut heap, at, value, 0).unwrap();
    }
    heap
}
fn descriptor(input: &[u8], doc: &NresDocument) -> [u8; 0x94] {
    let name: &[u8] = if get(input, 0) == 0 {
        b"eng_rm_01"
    } else {
        b"step_rm"
    };
    let id = doc.find_bytes(name).unwrap();
    let payload = doc.payload(id).unwrap();
    let mut desc: [u8; 0x94] = payload[0x3c..0x3c + 0x94].try_into().unwrap();
    assert_eq!(desc[0], 2);
    if get(input, 4) != 0 {
        put(&mut desc, 4, get(input, 8));
    }
    match get(input, 12) {
        0 => (),
        1 => {
            for (at, value) in [
                (0x10, 0x80000000),
                (0x1c, 1),
                (0x40, 0x7fa12345),
                (0x44, 0xff800000),
                (0x48, 0x80000000),
                (0x4c, 0),
            ] {
                put(&mut desc, at, value);
            }
        }
        2 => {
            let values = [
                0, 0x80000000, 1, 0x807fffff, 0x7f800000, 0xff800000, 0x7f812345, 0xffc56789,
                0x3f800000, 0xbf400000,
            ];
            let mut seed = get(input, 16);
            for at in (0x10..=0x4c).step_by(4) {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                put(
                    &mut desc,
                    at,
                    values[((seed >> 16) % values.len() as u32) as usize],
                );
            }
        }
        _ => unreachable!(),
    }
    if get(input, 24) & 8 != 0 {
        desc[0x74..0x94].fill(0);
        let name = b"__fparkan_missing__.wav";
        desc[0x74..0x74 + name.len()].copy_from_slice(name);
    }
    desc
}
fn capture_command(heap: &Heap, out: &mut [u8], at: usize) {
    for i in 0..40u32 {
        let mut value = read_word(heap, COMMAND + i * 4, 0).unwrap();
        if i == 0 && (value == IMAGE + 0x1f048 || value == IMAGE + 0x1e1e0) {
            value -= IMAGE;
        }
        if i == 0x20 / 4 {
            value = match value {
                MANAGER => 0x2001,
                ALTERNATE => 0x2002,
                other => other,
            };
        }
        if i == 0x24 / 4 && value == DESCRIPTOR {
            value = 0x3000;
        }
        put(out, at + i as usize * 4, value);
    }
}
fn capture_float(out: &mut [u8], at: usize, stack: &X87Stack, mxcsr: u32) {
    for (i, value) in [0x7f, u32::from(stack.status), u32::from(stack.tags), mxcsr]
        .into_iter()
        .enumerate()
    {
        put(out, at + i * 4, value);
    }
    for (dst, reg) in out[at + 16..at + 96].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
}
fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let scratch = get(packet, 32);
    let flags = get(packet, 36);
    let desc = descriptor(&packet[..REQUEST], &document("effects.rlb"));
    let mut heap = heap_for(&desc, get(packet, 28));
    let mut host = Host {
        sound: Some(document("sounds.lib")),
        raw: get(packet, 20),
        actions: get(packet, 24),
        replacement: get(packet, 28),
        ..Host::default()
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let out = &mut packet[REQUEST..];
    out.fill(0);
    {
        let mut arithmetic = EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        };
        initialize_op2_12d10(
            &mut heap,
            IMAGE,
            COMMAND,
            MANAGER,
            0,
            scratch,
            &mut arithmetic,
            &mut host,
        )
        .unwrap();
    }
    capture_float(out, 420, &stack, mxcsr);
    capture_command(&heap, out, 100);
    if host.actions & 4 != 0 {
        write_word(&mut heap, COMMAND + 0x18, 0, 0).unwrap();
    }
    host.destroying = true;
    let result = destroy_op2_12cc0(
        &mut heap,
        IMAGE,
        COMMAND,
        flags,
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        &mut host,
    )
    .unwrap();
    assert_eq!(result, COMMAND);
    put(out, 0, 0x4000);
    for (i, value) in host.create.into_iter().enumerate() {
        put(out, 4 + i * 4, value);
    }
    put(out, 20, host.stops);
    for (i, row) in host.stop.into_iter().enumerate() {
        for (j, value) in row.into_iter().enumerate() {
            put(out, 24 + i * 20 + j * 4, value);
        }
    }
    let rows = read_word(&heap, MANAGER + 0x88, 0).unwrap();
    let count = read_word(&heap, MANAGER + 0x8c, 0).unwrap();
    assert!(count <= 1);
    for (i, value) in [
        u32::from(rows != 0),
        count,
        read_word(&heap, MANAGER + 0x90, 0).unwrap(),
        if count == 0 {
            0
        } else {
            read_word(&heap, rows, 0).unwrap()
        },
        if count == 0 {
            0
        } else {
            read_word(&heap, rows + 4, 0).unwrap()
        },
        if count == 0 {
            0
        } else {
            read_word(&heap, rows + 8, 0).unwrap()
        },
    ]
    .into_iter()
    .enumerate()
    {
        put(out, 64 + i * 4, value);
    }
    for i in 0..3u32 {
        put(
            out,
            88 + i as usize * 4,
            read_word(&heap, ALT_ROWS + i * 4, 0).unwrap(),
        );
    }
    capture_command(&heap, out, 260);
    capture_float(out, 516, &stack, mxcsr);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_COMMAND_OP2_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/effect_command_op2.exe")
            .into_os_string()
    });
    let root = root().canonicalize().unwrap();
    inputs
        .iter()
        .map(|input| {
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

fn packet(row: [u32; 10]) -> Vec<u8> {
    let mut data = vec![0; REQUEST + RESPONSE];
    for (i, word) in row.into_iter().enumerate() {
        put(&mut data, i * 4, word);
    }
    data
}

#[test]
fn destructor_flag_frees_after_publishing_the_base_table() {
    let mut desc = [0; 0x94];
    desc[0] = 2;
    let mut heap = heap_for(&desc, 0);
    heap.blocks.remove(&(COMMAND - 4));
    heap.blocks.insert(COMMAND, vec![0xa5a5a5a5; 0xa0 / 4]);
    write_word(&mut heap, COMMAND + 0x98, u32::MAX, 0).unwrap();
    let mut host = Host::default();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = EffectArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    assert_eq!(
        destroy_op2_12cc0(&mut heap, IMAGE, COMMAND, 0x100, &mut arithmetic, &mut host),
        Ok(COMMAND)
    );
    assert_eq!(host.freed_table, None);
    assert_eq!(
        destroy_op2_12cc0(&mut heap, IMAGE, COMMAND, 1, &mut arithmetic, &mut host),
        Ok(COMMAND)
    );
    assert_eq!(host.freed_table, Some(IMAGE + 0x1e1e0));
    assert!(!heap.mapped(COMMAND));
}

#[test]
fn vector_fault_preserves_the_third_difference_on_x87() {
    let mut desc = [0; 0x94];
    for (at, value) in [
        (0x10, 0x3f800000),
        (0x14, 0x40000000),
        (0x18, 0x40400000),
        (0x1c, 0x40800000),
        (0x20, 0x40a00000),
        (0x24, 0x40c00000),
    ] {
        put(&mut desc, at, value);
    }
    let mut heap = heap_for(&desc, 0);
    heap.blocks.remove(&(COMMAND - 4));
    heap.blocks.insert(COMMAND, vec![0; 0x34 / 4]);
    heap.blocks.insert(COMMAND + 0x40, vec![0; 3]);
    heap.blocks.insert(COMMAND + 0x94, vec![0]);
    write_word(&mut heap, COMMAND + 0x24, DESCRIPTOR, 0).unwrap();
    let mut stack = X87Stack::EMPTY;
    let mut expected = stack;
    for (end, start) in [
        (0x40800000, 0x3f800000),
        (0x40a00000, 0x40000000),
        (0x40c00000, 0x40400000),
    ] {
        expected.fld_m32(end);
        expected.fsub_m32(start);
        if end != 0x40c00000 {
            expected.fstp_m32();
        }
    }
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    assert_eq!(
        initialize_op2_12d10(
            &mut heap,
            IMAGE,
            COMMAND,
            MANAGER,
            0,
            0,
            &mut EffectArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                cell: &mut cell
            },
            &mut Host::default()
        ),
        Err(TransformError::Write {
            rva: 0x12d9a,
            address: COMMAND + 0x34
        })
    );
    assert_eq!(stack, expected);
}

#[test]
#[ignore = "requires SHA-checked GOG images, resource archives and x86 Effect oracle"]
fn linked_op2_cases_match_original() {
    let inputs: Vec<_> = (0..6)
        .map(|i| {
            let actions = [0, 0, 1, 3, 9, 5][i];
            packet([
                (i % 2) as u32,
                u32::from(i >= 2),
                [2, 0, 1, 2, 3, u32::MAX][i],
                u32::from(i >= 2),
                0,
                if i == 4 { 0 } else { 0x42 + i as u32 },
                actions,
                0x777,
                0x76543210,
                0,
            ])
        })
        .collect();
    let expected = original(&inputs);
    for (i, (mut input, (eax, original))) in inputs.into_iter().zip(expected).enumerate() {
        assert_eq!(run(&mut input), eax);
        if let Some(at) = input.iter().zip(&original).position(|(a, b)| a != b) {
            panic!(
                "Op2 case {i} output offset {:#x}: Rust {:02x}, original {:02x}",
                at - REQUEST,
                input[at],
                original[at]
            );
        }
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images, resource archives and x86 Effect oracle"]
fn generated_op2_valid_shapes_match_original() {
    let shapes = (
        0u32..2,
        any::<bool>(),
        prop_oneof![0u32..5, Just(u32::MAX), any::<u32>()],
        0u32..3,
        any::<u32>(),
        prop_oneof![Just(0), Just(1), Just(u32::MAX), any::<u32>()],
        0u32..16,
        any::<u32>(),
        any::<u32>(),
    );
    property::compare(
        "Effect.dll RVA 0x12d10/0x12cc0 Op2",
        property::seed(0x12d10),
        16,
        shapes,
        |(name, override_mode, mode, special, seed, raw, actions, replacement, scratch)| {
            packet([
                name,
                u32::from(override_mode),
                mode,
                special,
                seed,
                raw,
                actions,
                replacement,
                scratch,
                0,
            ])
        },
        original,
        run,
    );
}
