use super::*;
use crate::arealmap::arrays::player_rows::{PlayerRowCall, PlayerRowMemory};
use crate::ngi32::driver::Heap;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const GROUP: u32 = 0x4000;
const EXCEPTION: u32 = 0x8000;
const OLD: u32 = 0x1122_3344;
const NEW: u32 = 0x5566_7788;
const GUARD: u32 = 0xa55a_563c;
const REQUEST: usize = 9 * 4;
const RESPONSE: usize = 96 * 4;

struct Host {
    input: [u32; 9],
    events: Vec<[u32; 8]>,
}

fn group_words(heap: &Heap) -> [u32; 5] {
    std::array::from_fn(|index| heap.word(GROUP + index as u32 * 4, 0))
}

impl Host {
    fn event(&mut self, heap: &Heap, kind: u32, site: u32, arg: u32) {
        let mut event = [kind, site, arg, 0, 0, 0, 0, 0];
        event[3..].copy_from_slice(&group_words(heap));
        self.events.push(event);
    }
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.event(heap, 1, site, bytes);
        if self.input[6] & 2 != 0 {
            heap.set_word(GROUP + 16, self.input[5], 0);
        }
        if self.input[3] != 0 {
            0
        } else {
            NEW
        }
    }
    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        self.event(heap, 0, site, address);
        if self.input[6] & 1 != 0 {
            heap.set_word(GROUP + 16, self.input[4], 0);
        }
        0x1234_5678
    }
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(input: [u32; 9]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in input.into_iter().enumerate() {
        put(&mut bytes, i, value);
    }
    bytes
}

fn run(bytes: &mut [u8], image: u32, message: &[u8]) -> u32 {
    let input = std::array::from_fn(|index| word(bytes, index));
    let mut heap = Heap::default();
    heap.blocks.insert(
        GROUP - 4,
        vec![
            GUARD,
            0xabcd_ef01,
            input[7],
            input[8],
            if input[2] != 0 { OLD } else { 0 },
            input[0],
            GUARD,
        ],
    );
    heap.blocks.insert(EXCEPTION, vec![GUARD; 66]);
    let message_words: Vec<_> = message
        .chunks_exact(4)
        .map(|v| u32::from_le_bytes(v.try_into().unwrap()))
        .collect();
    heap.blocks.insert(image + 0x3d264, message_words);
    let mut host = Host {
        input,
        events: Vec::new(),
    };
    let result = resize_system_bounds_array_42d0(
        &mut heap,
        GROUP,
        input[1],
        PlayerRowCall {
            image,
            exception: EXCEPTION,
            seh: 0,
        },
        &mut host,
    );
    assert_eq!(heap.word(GROUP - 4, 0), GUARD);
    assert_eq!(heap.word(GROUP + 20, 0), GUARD);
    let reply = &mut bytes[REQUEST..];
    match result {
        Ok(value) => put(reply, 1, value),
        Err(record) => {
            put(reply, 0, 1);
            for (i, value) in record.into_iter().enumerate() {
                put(reply, 7 + i, value);
            }
            let exception = &heap.bytes(EXCEPTION, 0)[..263];
            reply[13 * 4..13 * 4 + 263].copy_from_slice(exception);
            // The wire format uses the preferred image base.
            put(reply, 13, IMAGE + 0x39be0);
        }
    }
    for (i, value) in group_words(&heap).into_iter().enumerate() {
        put(reply, 2 + i, value);
    }
    put(reply, 79, host.events.len() as u32);
    for (i, event) in host.events.into_iter().enumerate() {
        for (j, value) in event.into_iter().enumerate() {
            put(reply, 80 + i * 8 + j, value);
        }
    }
    0
}

#[test]
fn signed_capacity_and_reentrant_step_changes() {
    let message = [0; 256];
    let mut bytes = packet([8, (-8i32) as u32, 1, 0, 11, 17, 3, 42, 99]);
    run(&mut bytes, IMAGE, &message);
    let reply = &bytes[REQUEST..];
    assert_eq!(word(reply, 1), 9);
    assert_eq!(
        [word(reply, 3), word(reply, 4), word(reply, 6)],
        [(-8i32) as u32, 9, 17]
    );
    assert_eq!(word(reply, 79), 2);
    assert_eq!((word(reply, 80), word(reply, 88)), (0, 1));
    assert_eq!(word(reply, 90), 12);

    let mut failed = packet([1, 1, 1, 1, 8, 0, 1, 99, 77]);
    run(&mut failed, 0x2000_0000, &message);
    let reply = &failed[REQUEST..];
    assert_eq!(word(reply, 0), 1);
    assert_eq!(word(reply, 13), 0x1003_9be0);
    assert_eq!(word(reply, 14), 8);
    assert_eq!(word(reply, 5), 0);
    assert_eq!(word(reply, 7), 0xe06d_7363);
    assert_eq!(word(reply, 12), 0x2003_a53c);
}

#[derive(Default)]
struct PlayerHost {
    allocations: u32,
    live: Vec<u32>,
}

impl crate::arealmap::arrays::player_rows::PlayerRowMemory for PlayerHost {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        if site == 0x433d {
            return 0;
        }
        self.allocations += 1;
        let address = 0x0200_0000 + self.allocations * 0x10000;
        heap.blocks
            .insert(address, vec![GUARD; bytes.div_ceil(4).max(1) as usize]);
        self.live.push(address);
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, _: u32) -> u32 {
        let index = self.live.iter().position(|&v| v == address).unwrap();
        self.live.swap_remove(index);
        assert!(heap.blocks.remove(&address).is_some());
        0x1234_5678
    }
}

impl crate::arealmap::player::PlayerOwnerMemory for PlayerHost {}

#[test]
fn player_owner_failure_uses_loaded_image_for_exception() {
    use crate::arealmap::arrays::player_rows::PlayerRowCall;
    use crate::arealmap::player::{construct_player_owner_1010, grow_player_words_42d0};

    for image in [IMAGE, 0x2000_0000] {
        let setup = || {
            let mut heap = Heap::default();
            heap.blocks.insert(image + 0x42d7c, vec![17, 4, 6]);
            heap.blocks.insert(image + 0x3d264, vec![0x0061_6263; 64]);
            heap.blocks.insert(EXCEPTION, vec![GUARD; 66]);
            (heap, PlayerHost::default())
        };
        let call = PlayerRowCall {
            image,
            exception: EXCEPTION,
            seh: 0,
        };
        let (mut direct, mut direct_host) = setup();
        direct.blocks.insert(GROUP, vec![0, 0, 0, 0, 16]);
        let expected = grow_player_words_42d0(&mut direct, GROUP, 8, call, &mut direct_host);
        assert!(expected.is_err());
        let (mut owner, mut host) = setup();
        owner.blocks.insert(0x10000, vec![GUARD; 45]);
        let actual = construct_player_owner_1010(&mut owner, 0x10000, 0x1234, call, &mut host);
        assert_eq!(actual, expected);
        assert_eq!(
            owner.bytes(EXCEPTION, 0)[..263],
            direct.bytes(EXCEPTION, 0)[..263]
        );
        assert_eq!(owner.word(EXCEPTION, 0), image + 0x39be0);
        assert!(host.live.is_empty());
    }
}

fn command() -> Command {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_BOUNDS_ARRAY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-bounds-array.exe")
        });
    let mut command = Command::new(oracle);
    command.arg(root.join("ArealMap.dll")).current_dir(root);
    command
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(command(), REQUEST, RESPONSE, inputs)
}

fn original_message() -> Vec<u8> {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let dll = std::fs::read(root.join("ArealMap.dll")).expect("read original DLL");
    // In this verified edition .data has identical RVA and raw offsets.
    dll[0x3d264..0x3d364].to_vec()
}

fn run_original(bytes: &mut [u8], message: &[u8]) -> u32 {
    run(bytes, IMAGE, message)
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 System bounds array oracle"]
fn fixed_cases_match_original() {
    let limits = [0, 1, 8, 0x7fff_ffff, 0x8000_0000, u32::MAX];
    let mut inputs = Vec::new();
    for step in limits {
        for size in limits {
            for old in 0..2 {
                for fail in 0..2 {
                    for mutations in 0..4 {
                        inputs.push(packet([step, size, old, fail, 3, 17, mutations, 91, 101]));
                    }
                }
            }
        }
    }
    let message = original_message();
    for (input, (expected_eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_original(&mut actual, &message), expected_eax);
        assert_eq!(actual, expected, "input {:02x?}", &input[..REQUEST]);
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 System bounds array oracle"]
fn generated_cases_match_original() {
    let bits = prop_oneof![
        3 => proptest::sample::select(vec![0, 1, 2, 8, 0x7fff_ffff, 0x8000_0000, u32::MAX]),
        2 => any::<u32>(),
    ];
    let message = original_message();
    property::compare(
        "ArealMap.dll RVA 0x42d0 System bounds",
        property::seed(0x42d0),
        1024,
        (
            bits.clone(),
            bits.clone(),
            any::<bool>(),
            any::<bool>(),
            bits.clone(),
            bits.clone(),
            0u32..4,
            bits.clone(),
            bits,
        ),
        |(step, size, old, fail, delete_step, alloc_step, mutations, length, capacity)| {
            packet([
                step,
                size,
                old.into(),
                fail.into(),
                delete_step,
                alloc_step,
                mutations,
                length,
                capacity,
            ])
        },
        original,
        |bytes| run_original(bytes, &message),
    );
}
