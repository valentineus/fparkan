use super::*;
use crate::{oracle, property};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const MANAGER: u32 = 0x200000;
const KEYS: u32 = 0x300000;
const RECEIVER: u32 = 0x350000;
const SCRATCH: u32 = IMAGE + 0x23b70;
const REQUEST: usize = 432;
const STEP: usize = 840;
const RESPONSE: usize = STEP * 4;

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|word| get(word, 0)).collect()
}

fn bytes_at(heap: &Heap, address: u32, length: usize) -> Vec<u8> {
    (0..length)
        .map(|i| byte(heap, address.wrapping_add(i as u32), 0).unwrap())
        .collect()
}

#[derive(Default)]
struct Host {
    allocations: u32,
    calls: usize,
    step: usize,
    action: [u32; 4],
    handles: [u32; 8],
    nested: bool,
    nested_result: u32,
    events: Vec<(u32, [u8; 64])>,
    null_allocation: bool,
    on_allocate: Option<(u32, u32)>,
    fail_wear: bool,
    change_arithmetic: bool,
}

impl RowAllocator for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, TransformError> {
        assert_eq!(rva, 0x64fc);
        if let Some((at, value)) = self.on_allocate.take() {
            write_word(heap, at, value, rva)?;
        }
        if self.null_allocation {
            return Ok(0);
        }
        self.allocations += 1;
        let address = 0x400000 + self.allocations * 0x1000;
        assert!(bytes <= 0x1000);
        assert!(heap
            .blocks
            .insert(address, vec![0xbaadf00d; (bytes as usize).div_ceil(4)])
            .is_none());
        Ok(address)
    }

    fn free(&mut self, heap: &mut Heap, block: u32, rva: u32) -> Result<(), TransformError> {
        assert_eq!(rva, 0x655d);
        assert!(heap.blocks.remove(&block).is_some());
        Ok(())
    }
}

impl MaterialHost for Host {
    fn wear(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        text: u32,
        rva: u32,
        arithmetic: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError> {
        assert_eq!((receiver, text, rva), (RECEIVER, SCRATCH, 0x64b7));
        let count = read_word(heap, MANAGER + 0x7c, rva)?;
        let mut name = [0; 64];
        for (i, dst) in name.iter_mut().enumerate() {
            *dst = byte(heap, text + i as u32, rva)?;
            if *dst == 0 {
                break;
            }
        }
        self.events.push((count, name));
        let handle = self.handles[self.calls];
        self.calls += 1;
        if self.change_arithmetic {
            *arithmetic.mxcsr |= 0x20;
            arithmetic.stack.fld_m32(0x3f80_0000);
        }
        if self.fail_wear {
            return Err(TransformError::Call {
                rva,
                address: receiver,
            });
        }
        if !self.nested {
            let action = self.action[self.step];
            if action & 1 != 0 {
                self.nested = true;
                let result =
                    get_material_6400(heap, IMAGE, MANAGER, KEYS + 4 * 64, arithmetic, self);
                self.nested = false;
                self.nested_result = result?;
            }
            if action & 2 != 0 {
                for i in 0..16 {
                    let value = read_word(heap, KEYS + 5 * 64 + i * 4, rva)?;
                    write_word(heap, KEYS + self.step as u32 * 64 + i * 4, value, rva)?;
                }
            }
        }
        Ok(handle)
    }
}

fn lookup(
    heap: &mut Heap,
    image: u32,
    manager: u32,
    key: u32,
    host: &mut Host,
) -> Result<u32, TransformError> {
    get_material_6400(
        heap,
        image,
        manager,
        key,
        &mut EffectArithmetic {
            stack: &mut X87Stack::EMPTY,
            mxcsr: &mut 0x1f80,
            cell: &mut 0,
        },
        host,
    )
}

fn heap_with_keys(request: &[u8]) -> Heap {
    let mut heap = Heap::default();
    let mut manager = vec![0; 0xb8 / 4];
    manager[0x10 / 4] = RECEIVER;
    heap.blocks.insert(MANAGER, manager);
    heap.blocks.insert(SCRATCH, vec![0xa5a5a5a5; 16]);
    heap.blocks.insert(KEYS, words(&request[..384]));
    heap
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let mut heap = heap_with_keys(packet);
    let mut host = Host {
        action: std::array::from_fn(|i| get(packet, 384 + i * 4)),
        handles: std::array::from_fn(|i| get(packet, 400 + i * 4)),
        ..Host::default()
    };
    let output = &mut packet[REQUEST..];
    output.fill(0);
    for step in 0..4 {
        host.step = step;
        host.events.clear();
        host.nested_result = 0;
        let key = KEYS + step as u32 * 64;
        let result = lookup(&mut heap, IMAGE, MANAGER, key, &mut host).unwrap();
        let count = read_word(&heap, MANAGER + 0x7c, 0).unwrap();
        let capacity = read_word(&heap, MANAGER + 0x80, 0).unwrap();
        let rows = read_word(&heap, MANAGER + 0x78, 0).unwrap();
        let out = &mut output[step * STEP..(step + 1) * STEP];
        for (i, value) in [
            result,
            count,
            capacity,
            host.nested_result,
            host.events.len() as u32,
        ]
        .into_iter()
        .enumerate()
        {
            put(out, i * 4, value);
        }
        assert!(count <= 8 && capacity <= 9);
        if count != 0 {
            let data = bytes_at(&heap, rows, count as usize * 68);
            out[20..20 + data.len()].copy_from_slice(&data);
        }
        if capacity > count {
            let spare = rows + count * 68;
            for (i, value) in [
                u32::from(byte(&heap, spare, 0).unwrap()),
                u32::from(byte(&heap, spare + 32, 0).unwrap()),
                read_word(&heap, spare + 64, 0).unwrap(),
            ]
            .into_iter()
            .enumerate()
            {
                put(out, 564 + i * 4, value);
            }
        }
        out[576..640].copy_from_slice(&bytes_at(&heap, SCRATCH, 64));
        out[640..704].copy_from_slice(&bytes_at(&heap, key, 64));
        for (i, (count, text)) in host.events.iter().enumerate() {
            let at = 704 + i * 68;
            put(out, at, *count);
            out[at + 4..at + 68].copy_from_slice(text);
        }
    }
    0
}

fn key(archive: &[u8], name: &[u8], tail: u8) -> [u8; 64] {
    assert!(archive.len() < 32 && name.len() < 32);
    let mut key = [tail; 64];
    for (offset, text) in [(0, archive), (32, name)] {
        key[offset..offset + text.len()].copy_from_slice(text);
        key[offset + text.len()] = 0;
    }
    key
}

fn sequence((kinds, tails, actions, handles): ([u8; 6], [u8; 6], [u32; 4], [u32; 8])) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    for i in 0..6 {
        let (archive, name): (&[u8], &[u8]) = match kinds[i] {
            0 => (b"", b"NE_shield_g"),
            1 => (b"material.lib", b""),
            2 => (b"material.lib", b"NE_shield_g"),
            3 => (b"MATERIAL.LIB", b"ne_SHIELD_G"),
            4 => (b"material.lib", b"NE_shield_w"),
            5 => (b"material.lib", b"ENV_wave_G"),
            6 => (b"other.lib", b"NE_shield_g"),
            7 => (b"material.lib", b"0123456789abcdefghijklmnopqrstu"),
            _ => unreachable!(),
        };
        packet[i * 64..(i + 1) * 64].copy_from_slice(&key(archive, name, tails[i]));
    }
    for (i, value) in actions.into_iter().chain(handles).enumerate() {
        put(&mut packet, 384 + i * 4, value);
    }
    packet
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_MANAGER_MATERIAL_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/validation-20261226/effect_manager_material/effect-manager-material.exe")
            .into_os_string()
    });
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").unwrap_or_else(|| {
        PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll").into_os_string()
    });
    let mut command = Command::new(exe);
    command.arg(dll).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn miss_hit_reentry_and_mutation_preserve_raw_rows() {
    let mut packet = sequence((
        [2, 5, 4, 0, 4, 5],
        [0x11, 0x22, 0x33, 0x44, 0x55, 0x66],
        [3, 0, 0, 0],
        [0x12345678, 0xffffffff, 0x87654321, 0, 0, 0, 0, 0],
    ));
    run(&mut packet);
    let out = &packet[REQUEST..];
    assert_eq!(
        [
            get(out, 0),
            get(out, 4),
            get(out, 8),
            get(out, 12),
            get(out, 16)
        ],
        [0x56780000, 2, 3, 0xffff0000, 2]
    );
    assert_eq!(&out[20..84], &packet[4 * 64..5 * 64]);
    assert_eq!(&out[88..152], &packet[5 * 64..6 * 64]);
    assert_eq!(&out[576..595], b"1\r\n0 NE_shield_w\r\n\0");
    assert_eq!(get(out, STEP), 0x56780000);
    assert_eq!(get(out, STEP + 16), 0);
    assert_eq!(get(out, 3 * STEP), u32::MAX);
    assert_eq!(get(out, 3 * STEP + 16), 0);
}

#[test]
fn allocation_failure_and_snapshot_order_are_visible() {
    let packet = sequence(([2, 0, 0, 0, 0, 0], [0x77; 6], [0; 4], [0x1234; 8]));
    let mut heap = heap_with_keys(&packet);
    let mut host = Host {
        null_allocation: true,
        ..Host::default()
    };
    assert_eq!(
        lookup(&mut heap, IMAGE, MANAGER, KEYS, &mut host),
        Err(TransformError::Write {
            rva: 0x6594,
            address: 0
        })
    );
    assert_eq!(read_word(&heap, MANAGER + 0x7c, 0), Ok(1));
    assert_eq!(read_word(&heap, MANAGER + 0x80, 0), Ok(0));

    let mut heap = heap_with_keys(&packet);
    let mut host = Host {
        on_allocate: Some((KEYS, 0x41414141)),
        ..Host::default()
    };
    lookup(&mut heap, IMAGE, MANAGER, KEYS, &mut host).unwrap();
    let rows = read_word(&heap, MANAGER + 0x78, 0).unwrap();
    assert_eq!(read_word(&heap, rows, 0), Ok(get(&packet, 0)));
    assert_eq!(read_word(&heap, KEYS, 0), Ok(0x41414141));

    let mut heap = heap_with_keys(&packet);
    let mut host = Host {
        fail_wear: true,
        ..Host::default()
    };
    assert_eq!(
        lookup(&mut heap, IMAGE, MANAGER, KEYS, &mut host),
        Err(TransformError::Call {
            rva: 0x64b7,
            address: RECEIVER
        })
    );
    assert_eq!(read_word(&heap, MANAGER + 0x7c, 0), Ok(0));
    assert_eq!(&bytes_at(&heap, SCRATCH, 18), b"1\r\n0 NE_shield_g\r\n");
}

#[test]
fn invalid_input_reports_the_first_native_read() {
    let packet = sequence(([0; 6], [0; 6], [0; 4], [0; 8]));
    let mut heap = heap_with_keys(&packet);
    let mut host = Host::default();
    assert_eq!(
        lookup(&mut heap, IMAGE, MANAGER, 0, &mut host),
        Err(TransformError::Read {
            rva: 0x6414,
            address: 0
        })
    );
    assert_eq!(
        lookup(&mut heap, IMAGE, MANAGER, KEYS, &mut host),
        Ok(u32::MAX)
    );
    assert!(host.events.is_empty());
}

#[test]
fn material_reentry_shares_the_callers_arithmetic() {
    let packet = sequence(([2, 0, 0, 0, 4, 0], [0; 6], [1, 0, 0, 0], [0x1234; 8]));
    let mut heap = heap_with_keys(&packet);
    let mut host = Host {
        action: [1, 0, 0, 0],
        handles: [0x1234; 8],
        change_arithmetic: true,
        ..Host::default()
    };
    let mut stack = X87Stack::EMPTY;
    let mut expected = stack;
    expected.fld_m32(0x3f80_0000);
    expected.fld_m32(0x3f80_0000);
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    get_material_6400(
        &mut heap,
        IMAGE,
        MANAGER,
        KEYS,
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        &mut host,
    )
    .unwrap();
    assert_eq!(host.calls, 2);
    assert_eq!(stack, expected);
    assert_eq!(mxcsr, 0x1fa0);
}

#[test]
fn null_receiver_faults_after_formatting_before_the_callback() {
    let packet = sequence(([2; 6], [0; 6], [0; 4], [0; 8]));
    let mut heap = heap_with_keys(&packet);
    write_word(&mut heap, MANAGER + 0x10, 0, 0).unwrap();
    let mut host = Host::default();
    assert_eq!(
        lookup(&mut heap, IMAGE, MANAGER, KEYS, &mut host),
        Err(TransformError::Read {
            rva: 0x64af,
            address: 0
        })
    );
    assert_eq!(&bytes_at(&heap, SCRATCH, 18), b"1\r\n0 NE_shield_g\r\n");
    assert_eq!(read_word(&heap, MANAGER + 0x78, 0), Ok(0));
    assert_eq!(read_word(&heap, MANAGER + 0x7c, 0), Ok(0));
    assert!(host.events.is_empty());
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn linked_material_sequence_matches_original() {
    let mut packet = sequence((
        [2, 3, 4, 5, 6, 7],
        [0x11, 0x22, 0x33, 0x44, 0x55, 0x66],
        [3, 0, 1, 2],
        [
            0,
            u32::MAX,
            0x8234abcd,
            0x76543210,
            0x11112222,
            0x33334444,
            0,
            1,
        ],
    ));
    let (eax, expected) = original(std::slice::from_ref(&packet)).pop().unwrap();
    assert_eq!(run(&mut packet), eax);
    if let Some(at) = packet.iter().zip(&expected).position(|(a, b)| a != b) {
        panic!(
            "material step {} byte {:#x}: Rust {:02x}, original {:02x}",
            (at - REQUEST) / STEP,
            (at - REQUEST) % STEP,
            packet[at],
            expected[at]
        );
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn generated_material_sequences_match_original() {
    let handles = prop::array::uniform8(prop_oneof![Just(0), Just(u32::MAX), any::<u32>()]);
    property::compare(
        "Effect.dll RVA 0x6400 material cache",
        property::seed(0x6400),
        1024,
        (
            prop::array::uniform6(0u8..8),
            prop::array::uniform6(any::<u8>()),
            prop::array::uniform4(0u32..4),
            handles,
        ),
        sequence,
        original,
        run,
    );
}
