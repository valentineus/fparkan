use super::*;

const IMAGE: u32 = 0x1000_0000;
const OBJECT: u32 = 0x5000;
const OBJECT_WORDS: usize = 0xc3c / 4;
const GLOBALS: u32 = IMAGE + 0x66b88;
const SCRATCH: u32 = IMAGE + 0x5d0e0;
const SCALE: u32 = IMAGE + 0x59670;
const REQUEST: usize = 14 * 4;
const RESPONSE: usize = (1 + 2 + 5 + OBJECT_WORDS + 2) * 4 + 80;

fn packet(request: [u32; 14]) -> Vec<u8> {
    let mut bytes: Vec<_> = request.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let mut q = [0; 14];
    for (word, bytes) in q.iter_mut().zip(packet[..REQUEST].chunks_exact(4)) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    let [op, source, destination, owner, first, second, lo, hi, a, b, c, d, e, seed] = q;
    assert!(op < 4 && source <= 0x80 && destination <= 0x80);
    let mut heap = Heap::default();
    heap.blocks.insert(
        OBJECT,
        (0..OBJECT_WORDS)
            .map(|i| seed ^ (i as u32).wrapping_mul(0x9e37_79b9))
            .collect(),
    );
    heap.blocks.insert(GLOBALS, vec![a, b, c, d, e]);
    heap.blocks.insert(SCRATCH, vec![lo, hi]);
    heap.blocks.insert(SCALE, vec![0x447a_0000]);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f80_0000);
    stack.fld_m32(0);
    let dest = OBJECT + destination;
    let result = match op {
        0 => copy::copy_12_da70(&mut heap, dest, OBJECT + source),
        1 => copy::copy_20_da90(&mut heap, dest, OBJECT + source),
        2 => timer::configure_df60(&mut heap, &mut stack, dest, first, second, IMAGE),
        3 => {
            construct_prefix_3600(&mut heap, &mut stack, OBJECT, owner, IMAGE);
            OBJECT
        }
        _ => unreachable!(),
    };
    let mut bytes = Vec::with_capacity(RESPONSE);
    let mut word = |value: u32| bytes.extend(value.to_le_bytes());
    word(result - OBJECT);
    for address in [SCRATCH, SCRATCH + 4] {
        word(heap.word(address, 0));
    }
    for i in 0..5 {
        word(heap.word(GLOBALS + i * 4, 0));
    }
    for i in 0..OBJECT_WORDS {
        word(heap.word(OBJECT + i as u32 * 4, 0));
    }
    word(u32::from(stack.status));
    word(u32::from(stack.tags));
    for register in stack.st {
        bytes.extend(register);
    }
    assert_eq!(bytes.len(), RESPONSE);
    packet[REQUEST..].copy_from_slice(&bytes);
    0
}

#[test]
fn overlapping_copies_follow_the_native_load_order() {
    for (length, copy) in [
        (3, copy_12_da70 as fn(&mut Heap, u32, u32) -> u32),
        (5, copy_20_da90 as fn(&mut Heap, u32, u32) -> u32),
    ] {
        let mut heap = Heap::default();
        heap.blocks.insert(OBJECT, vec![10, 20, 30, 40, 50, 60, 70]);
        assert_eq!(copy(&mut heap, OBJECT + 4, OBJECT), OBJECT + 4);
        let expected: &[u32] = if length == 3 {
            &[10, 10, 10, 30, 50, 60, 70]
        } else {
            &[10, 10, 10, 10, 10, 50, 70]
        };
        assert_eq!(heap.blocks[&OBJECT], expected);
    }
}

#[test]
fn constructor_prefix_preserves_holes_and_records_the_outer_owner() {
    let mut request = [0; 14];
    request[0] = 3;
    request[3] = 0x8765_4321;
    request[8..13].copy_from_slice(&[11, 22, 33, 44, 55]);
    request[13] = 0xa5a5_0000;
    let mut input = packet(request);
    run(&mut input);
    let result_word = |offset: usize| {
        let start = REQUEST + (8 + offset / 4) * 4;
        u32::from_le_bytes(input[start..start + 4].try_into().unwrap())
    };
    assert_eq!(result_word(0), IMAGE + 0x59488);
    assert_eq!(result_word(0x58), 0x8765_4321);
    assert_eq!(
        result_word(0x60),
        request[13] ^ (0x60 / 4_u32).wrapping_mul(0x9e37_79b9)
    );
    assert_eq!(result_word(0xa8), (31 << 16) | 31);
    assert_eq!(result_word(0xac), 0xbf80_0000);
    assert_eq!(result_word(0x7c), IMAGE + 0x5943c);
    assert_eq!(
        result_word(0xb8),
        request[13] ^ (0xb8 / 4_u32).wrapping_mul(0x9e37_79b9)
    );
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_prefix_and_helpers_match_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/behavior_construct.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let float = prop_oneof![
        Just(0),
        Just(0x8000_0000),
        Just(1),
        Just(0x7f80_0000),
        Just(0xff80_0000),
        Just(0x7fc0_1234),
        Just(0x7f80_0001),
        Just(0x4000_0000),
        any::<u32>(),
    ];
    let offsets = prop_oneof![
        (0_u32..=0x80, 0_u32..=0x80),
        (0_u32..=0x70, -8_i32..=8)
            .prop_map(|(a, delta)| (a, (a as i32 + delta).clamp(0, 0x80) as u32)),
    ];
    property::compare(
        "Behavior.dll RVA 0xda70/0xda90/0xdf60/0x3600",
        property::seed(0x3600),
        256,
        (
            0_u32..4,
            offsets,
            any::<u32>(),
            float.clone(),
            float,
            any::<[u32; 2]>(),
            any::<[u32; 5]>(),
            any::<u32>(),
        ),
        |(op, (source, destination), owner, first, second, scratch, globals, seed)| {
            packet([
                op,
                source,
                destination,
                owner,
                first,
                second,
                scratch[0],
                scratch[1],
                globals[0],
                globals[1],
                globals[2],
                globals[3],
                globals[4],
                seed,
            ])
        },
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(root.join("Behavior.dll"));
            oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
        },
        run,
    );
}
