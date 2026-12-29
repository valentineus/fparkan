use super::*;
use crate::{oracle, property};
use fparkan_nres::{decode, ReadProfile};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const NATIVE_OWNER: u32 = 0x0510_0000;
const NATIVE_BUFFER: u32 = 0x0511_0000;
const OUTPUT: u32 = 0x0512_0000;
const BOUNDS_WORDS: usize = 28;
const BOUNDS_PACKET: usize = 228;
const WORLD_PACKET: usize = 4;
const WORLD_REPLY: usize = 240;

fn root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}

fn original(inputs: &[Vec<u8>], mode: &str, request: usize, reply: usize) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_TERRAIN_WORLD_OWNER_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/s7m34-registration/terrain-world-owner.exe")
            .into_os_string()
    });
    let mut command = Command::new(exe);
    command.arg(root().join("Terrain.dll")).arg(mode);
    oracle::standalone_results(command, request, reply, inputs)
}

fn input_words(input: &[u8]) -> Vec<u32> {
    input
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect()
}

fn write_words(out: &mut [u8], words: impl IntoIterator<Item = u32>) {
    for (bytes, value) in out.chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&value.to_le_bytes());
    }
}

fn bounds_packet(selector: u32, words: Vec<u32>) -> Vec<u8> {
    assert_eq!(words.len(), 2 * BOUNDS_WORDS);
    let mut packet: Vec<_> = [selector]
        .into_iter()
        .chain(words)
        .flat_map(u32::to_le_bytes)
        .collect();
    packet.resize(2 * BOUNDS_PACKET, 0);
    packet
}

fn run_bounds(packet: &mut [u8]) -> u32 {
    let (input, out) = packet.split_at_mut(BOUNDS_PACKET);
    let words = input_words(input);
    let mut heap = Heap::default();
    let source = NATIVE_OWNER + 0x7b78;
    let mut landscape = vec![0; 0x7bf0 / 4];
    landscape[0x7b78 / 4..0x7b78 / 4 + BOUNDS_WORDS].copy_from_slice(&words[1..1 + BOUNDS_WORDS]);
    heap.blocks.insert(NATIVE_OWNER, landscape);
    heap.blocks
        .insert(OUTPUT, words[1 + BOUNDS_WORDS..].to_vec());
    let eax = copy_world_data_11240(&mut heap, NATIVE_OWNER + 0x138, words[0], OUTPUT + 8);
    let source = (0..BOUNDS_WORDS).map(|i| heap.word(source + i as u32 * 4, 0));
    write_words(
        out,
        [eax]
            .into_iter()
            .chain(source)
            .chain(heap.blocks[&OUTPUT].iter().copied()),
    );
    0
}

fn original_bounds(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    original(inputs, "--bounds-stdio", BOUNDS_PACKET, BOUNDS_PACKET)
}

const SCALAR_PACKET: usize = 172;
const SCALAR_WORDS: usize = SCALAR_PACKET / 4;

fn scalar_packet(operation: u32, words: Vec<u32>) -> Vec<u8> {
    assert_eq!(words.len(), SCALAR_WORDS - 1);
    let mut packet: Vec<u8> = std::iter::once(operation)
        .chain(words)
        .flat_map(u32::to_le_bytes)
        .collect();
    packet.resize(SCALAR_PACKET * 2, 0);
    packet
}

fn run_scalar(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(SCALAR_PACKET);
    let words = input_words(input);
    let mut heap = Heap::default();
    heap.blocks.insert(NATIVE_OWNER - 4, words[1..40].to_vec());
    heap.blocks
        .insert(NATIVE_BUFFER - 4, words[40..43].to_vec());
    let target = match words[0] % 3 {
        0 => NATIVE_BUFFER,
        1 => NATIVE_OWNER + 0x10,
        _ => NATIVE_OWNER + 0xc,
    };
    let eax = if words[0] < 3 {
        world_scalar_address_17ac0(&mut heap, NATIVE_OWNER, target)
    } else {
        set_world_scalar_17ad0(&mut heap, NATIVE_OWNER, target)
    };
    write_words(
        output,
        std::iter::once(eax)
            .chain(heap.blocks[&(NATIVE_OWNER - 4)].iter().copied())
            .chain(heap.blocks[&(NATIVE_BUFFER - 4)].iter().copied()),
    );
    0
}

fn original_scalar(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    original(inputs, "--scalar-stdio", SCALAR_PACKET, SCALAR_PACKET)
}

#[test]
#[ignore = "requires GOG Terrain.dll and the standalone x86 fixture"]
fn scalar_slots_match_native_with_aliases() {
    let mut inputs = Vec::new();
    for operation in 0..6 {
        for value in [0, 0x8000_0000, 0x4120_0000, 0x7fc0_1234, u32::MAX] {
            let mut words = vec![0xa55a_c33c; SCALAR_WORDS - 1];
            words[4] = value;
            words[5] = value.rotate_left(7);
            words[40] = value.rotate_right(9);
            inputs.push(scalar_packet(operation, words));
        }
    }
    compare_fixed(inputs, original_scalar, run_scalar);
}

#[test]
#[ignore = "requires GOG Terrain.dll and the standalone x86 fixture"]
fn generated_scalar_slots_match_native() {
    property::compare(
        "Terrain.dll 0x17ac0/0x17ad0",
        property::seed(0x17ac0),
        1024,
        (
            0u32..6,
            prop::collection::vec(any::<u32>(), SCALAR_WORDS - 1),
        ),
        |(operation, words)| scalar_packet(operation, words),
        original_scalar,
        run_scalar,
    );
}

#[test]
#[ignore = "requires GOG Terrain.dll, Land.msh files and the standalone x86 fixture"]
fn bounds_from_native_terrain_and_original_maps() {
    let root = root();
    let mut inputs = Vec::new();
    for map in ["AutoMAP", "Tut_1", "Tut_2", "11", "23", "31", "41"] {
        let bytes = std::fs::read(root.join("DATA/MAPS").join(map).join("Land.msh")).unwrap();
        let resource = decode(Arc::from(bytes), ReadProfile::Compatible).unwrap();
        let id = resource.find_type(2).unwrap();
        let payload = resource.payload_with_touch(id, 0).unwrap();
        let coordinates = input_words(&payload[..96]);
        for selector in [0, 2, u32::MAX] {
            let mut words = vec![0xa55a_c33c; 2 * BOUNDS_WORDS];
            words[2..26].copy_from_slice(&coordinates);
            inputs.push(bounds_packet(selector, words));
        }
    }
    compare_fixed(inputs, original_bounds, run_bounds);
}

#[test]
#[ignore = "requires GOG Terrain.dll and the standalone x86 fixture"]
fn generated_bounds_match_native_terrain() {
    property::compare(
        "Terrain.dll 0x11240",
        property::seed(0x11240),
        1024,
        (
            prop_oneof![Just(0u32), Just(2u32), any::<u32>()],
            prop::collection::vec(any::<u32>(), 2 * BOUNDS_WORDS),
        ),
        |(selector, words)| bounds_packet(selector, words),
        original_bounds,
        run_bounds,
    );
}

fn run_world(packet: &mut [u8]) -> u32 {
    let (input, out) = packet.split_at_mut(WORLD_PACKET);
    let cycles = input_words(input)[0];
    let mut heap = Heap::default();
    heap.blocks.insert(SLOT, vec![0; 2]);
    let fields = [
        0, 4, 8, 0xc, 0x1c, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x34, 0x38, 0x3c, 0x40, 0x44, 0x48, 0x4c,
        0x50, 0x54, 0x88, 0x8c, 0x90,
    ];
    for i in 0..cycles {
        let owner = get_world_166a0(
            &mut heap,
            IMAGE,
            |heap, size, rva| {
                let address = match (size, rva) {
                    (0x94, 0x166b5) => NATIVE_OWNER,
                    (0xc8, 0x166f9) => NATIVE_BUFFER,
                    _ => panic!("unexpected allocation {size:#x} at {rva:#x}"),
                };
                assert!(heap
                    .blocks
                    .insert(address, vec![0xbaad_f00d; size as usize / 4])
                    .is_none());
                address
            },
            |_| 0,
        );
        let cached = get_world_166a0(
            &mut heap,
            IMAGE,
            |_, _, _| panic!("cached owner allocates"),
            |_| panic!("cached owner queries queue"),
        );
        let mut output = vec![
            owner,
            cached,
            heap.word(SLOT, 0),
            heap.word(FLAG, 0),
            heap.word(owner + 8, 0),
        ];
        output.extend(fields.map(|offset| heap.word(owner + offset, 0)));
        let released =
            release_world_167d0(&mut heap, owner, IMAGE, u32::MAX, |heap, address, _| {
                assert!(heap.blocks.remove(&address).is_some());
                0
            });
        output.extend([released, heap.word(SLOT, 0), heap.word(FLAG, 0)]);
        let start = i as usize * 120;
        write_words(&mut out[start..start + 120], output);
    }
    assert_eq!(heap.blocks.len(), 1);
    0
}

#[test]
#[ignore = "requires GOG Terrain.dll and the standalone x86 fixture"]
fn world_lifetime_matches_the_normally_loaded_terrain_module() {
    let inputs = [1u32, 2]
        .into_iter()
        .map(|cycles| {
            let mut packet = vec![0; WORLD_PACKET + WORLD_REPLY];
            packet[..4].copy_from_slice(&cycles.to_le_bytes());
            packet
        })
        .collect();
    compare_fixed(
        inputs,
        |inputs| original(inputs, "--world-stdio", WORLD_PACKET, WORLD_REPLY),
        run_world,
    );
}

#[test]
#[ignore = "requires GOG Terrain, Net, World3D and the interposed x86 fixture"]
fn getworld_allocation_failures_and_live_queue_match_native() {
    const REPLY: usize = 64;
    const QUEUE: u32 = 0x0513_0000;
    let inputs: Vec<_> = (0u32..=2)
        .map(|failure| {
            let mut packet = vec![0; 4 + REPLY];
            packet[..4].copy_from_slice(&failure.to_le_bytes());
            packet
        })
        .collect();
    let expected = original(&inputs, "--getworld-probe-stdio", 4, REPLY);
    assert_eq!(expected.len(), inputs.len());
    let mut heap = Heap::default();
    heap.blocks.insert(SLOT, vec![0; 2]);
    for (failure, (eax, bytes)) in (0u32..=2).zip(expected) {
        assert_eq!(eax, 0);
        let mut sizes = [0; 2];
        let mut allocations = 0;
        let mut queue_calls = 0;
        let owner = get_world_166a0(
            &mut heap,
            IMAGE,
            |heap, size, _| {
                sizes[allocations] = size;
                allocations += 1;
                if allocations as u32 == failure {
                    return 0;
                }
                let address = if size == 0x94 {
                    NATIVE_OWNER
                } else {
                    NATIVE_BUFFER
                };
                assert!(heap
                    .blocks
                    .insert(address, vec![0; size as usize / 4])
                    .is_none());
                address
            },
            |_| {
                queue_calls += 1;
                QUEUE
            },
        );
        let cached = get_world_166a0(&mut heap, IMAGE, |_, _, _| panic!(), |_| panic!());
        let storage = if owner == 0 {
            0
        } else {
            heap.word(owner + 0x88, 0)
        };
        let owner_busy = heap.blocks.contains_key(&owner);
        let storage_busy = heap.blocks.contains_key(&storage);
        let mut words = vec![
            allocations as u32,
            sizes[0],
            sizes[1],
            queue_calls,
            (owner != 0) as u32,
            (cached == owner) as u32,
            (heap.word(SLOT, 0) == owner) as u32,
            heap.word(FLAG, 0),
            (storage != 0) as u32,
            (owner != 0 && heap.word(owner + 8, 0) == QUEUE) as u32,
            if owner == 0 {
                0
            } else {
                heap.word(owner + 0xc, 0)
            },
        ];
        let released = release_world_167d0(&mut heap, owner, IMAGE, 0, |heap, address, _| {
            assert!(heap.blocks.remove(&address).is_some());
            0
        });
        words.extend([
            released,
            heap.word(FLAG, 0),
            (heap.word(SLOT, 0) == owner) as u32,
            (owner_busy && !heap.blocks.contains_key(&owner)) as u32,
            (storage_busy && !heap.blocks.contains_key(&storage)) as u32,
        ]);
        let actual: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        assert_eq!(actual, bytes[4..], "GetWorld failure index {failure}");
    }
    assert_eq!(heap.blocks.len(), 1);
}

#[test]
#[ignore = "requires GOG Terrain.dll and the extended standalone x86 fixture"]
fn world_lifetime_observes_native_heap_releases() {
    const REPLY: usize = 84;
    let mut packet = vec![0; 4 + REPLY];
    packet[..4].copy_from_slice(&1u32.to_le_bytes());
    let inputs = vec![packet; 2];
    let expected = original(&inputs, "--lifetime-detail-stdio", 4, REPLY);
    assert_eq!(expected.len(), inputs.len());
    let mut heap = Heap::default();
    heap.blocks.insert(SLOT, vec![0; 2]);
    for (index, (eax, bytes)) in expected.into_iter().enumerate() {
        assert_eq!(eax, 0);
        let mut words = vec![heap.word(FLAG, 0), (heap.word(SLOT, 0) == 0) as u32];
        let create = |heap: &mut Heap| {
            get_world_166a0(
                heap,
                IMAGE,
                |heap, size, _| {
                    let address = if size == 0x94 {
                        NATIVE_OWNER
                    } else {
                        NATIVE_BUFFER
                    };
                    assert!(heap
                        .blocks
                        .insert(address, vec![0; size as usize / 4])
                        .is_none());
                    address
                },
                |_| 0,
            )
        };
        let owner = create(&mut heap);
        let storage = heap.word(owner + 0x88, 0);
        let cached = get_world_166a0(&mut heap, IMAGE, |_, _, _| panic!(), |_| panic!());
        words.extend([
            (cached == owner) as u32,
            (storage != 0) as u32,
            heap.blocks.contains_key(&owner) as u32,
            heap.blocks.contains_key(&storage) as u32,
        ]);
        let delete = |heap: &mut Heap, address, _| {
            assert!(heap.blocks.remove(&address).is_some());
            0
        };
        let released = release_world_167d0(&mut heap, owner, IMAGE, 0, delete);
        let owner_after = heap.blocks.contains_key(&owner) as u32;
        let storage_after = heap.blocks.contains_key(&storage) as u32;
        let final_flag = heap.word(FLAG, 0);
        let null_eax = release_world_167d0(&mut heap, 0, IMAGE, 0, delete);
        words.extend([
            owner_after,
            storage_after,
            null_eax,
            heap.word(FLAG, 0),
            (heap.word(SLOT, 0) == owner) as u32,
            released,
            final_flag,
        ]);
        let mut empty = Heap::default();
        empty.blocks.insert(NATIVE_OWNER, vec![0; 0x94 / 4]);
        destroy_world_16760(&mut empty, NATIVE_OWNER, IMAGE, 0, |_, _, _| panic!());
        words.extend([
            (empty.word(NATIVE_OWNER, 0) == IMAGE + 0x64628) as u32,
            empty.word(NATIVE_OWNER + 0x88, 0),
        ]);
        let second = create(&mut heap);
        let second_storage = heap.word(second + 0x88, 0);
        let storage_before = heap.blocks.contains_key(&second_storage) as u32;
        destroy_world_16760(&mut heap, second, IMAGE, 0, delete);
        words.extend([
            storage_before,
            heap.blocks.contains_key(&second_storage) as u32,
            heap.blocks.contains_key(&second) as u32,
            (heap.word(second, 0) == IMAGE + 0x64628) as u32,
            (heap.word(second + 0x88, 0) == second_storage) as u32,
        ]);
        heap.set_word(second + 0x88, 0, 0);
        release_world_167d0(&mut heap, second, IMAGE, 0, delete);
        words.push(heap.blocks.contains_key(&second) as u32);
        let actual: Vec<u8> = words.into_iter().flat_map(u32::to_le_bytes).collect();
        assert_eq!(actual, bytes[4..], "native lifetime detail packet {index}");
    }
    assert_eq!(heap.blocks.len(), 1);
}

fn compare_fixed(
    inputs: Vec<Vec<u8>>,
    original: impl FnOnce(&[Vec<u8>]) -> Vec<(u32, Vec<u8>)>,
    run: impl Fn(&mut [u8]) -> u32,
) {
    let expected = original(&inputs);
    assert_eq!(inputs.len(), expected.len());
    for (i, (mut packet, (eax, memory))) in inputs.into_iter().zip(expected).enumerate() {
        assert_eq!(run(&mut packet), eax, "case {i} program return");
        assert_eq!(packet, memory, "case {i} EAX and bytes");
    }
}
