use super::*;
use crate::{oracle, property};
use fparkan_nres::{decode, ReadProfile};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

const REQUEST: usize = 192;
const REPLY: usize = 224;
const FIELD_VALUE: u32 = 0x266f_19dc;
const FIELDS: [u32; 6] = [0x55378, 0x5537c, 0x55380, 0x55540, 0x55544, 0x55548];

fn gog_root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let binary = std::env::var_os("FPARKAN_AI_WORLD_BOUNDS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
                "../../target/oracle/layer1/render-vtable/s7m34-registration/ai_world_bounds.exe",
            )
        });
    let mut command = Command::new(binary);
    command.arg(gog_root().join("AI.dll"));
    oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

fn push_word(packet: &mut Vec<u8>, word: u32) {
    packet.extend(word.to_le_bytes());
}

fn packet(index: u32, rows: [u32; 24], stack: X87Stack) -> Vec<u8> {
    let mut packet = Vec::with_capacity(REQUEST + REPLY);
    for word in [index, 0x7f, u32::from(stack.status), u32::from(stack.tags)] {
        push_word(&mut packet, word);
    }
    for register in stack.st {
        packet.extend(register);
    }
    for row in rows {
        push_word(&mut packet, row);
    }
    assert_eq!(packet.len(), REQUEST);
    packet.resize(REQUEST + REPLY, 0);
    packet
}

fn replay(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(REQUEST);
    let read = |index: usize| u32::from_le_bytes(input[index..index + 4].try_into().unwrap());
    let stack = X87Stack {
        status: read(8) as u16,
        tags: read(12) as u16,
        st: std::array::from_fn(|i| input[16 + 10 * i..26 + 10 * i].try_into().unwrap()),
    };
    let mut heap = fixture();
    for (i, field) in FIELDS.into_iter().enumerate() {
        heap.set_word(IMAGE + field, FIELD_VALUE + i as u32, 0);
    }
    let rows: [u32; 24] = std::array::from_fn(|i| read(96 + 4 * i));
    for (i, row) in rows.into_iter().enumerate() {
        heap.set_word(SOURCE + 4 * i as u32, row, 0);
    }
    let before = heap.clone();
    let mut stack = stack;
    let eax = world_bounds_f9d0(
        &mut heap,
        &mut stack,
        IMAGE,
        SCRATCH,
        |_| QUEUE,
        |_, slot, queue| {
            assert_eq!((slot, queue), (FIRST, QUEUE));
            Ok(SCENE)
        },
        |heap, slot, scene, iid, out| {
            assert_eq!((slot, scene, iid, out), (QUERY, SCENE, 0x18, SCRATCH));
            heap.set_word(out, INTERFACE, 0);
            Ok(1)
        },
        |heap, slot, interface, selector, out| {
            assert_eq!(
                (slot, interface, selector, out),
                (COPY, INTERFACE, 2, POINTS)
            );
            Ok(copy_world_data_11240(heap, interface, selector, out))
        },
    )
    .unwrap();

    let mut reply = Vec::with_capacity(REPLY);
    for word in [
        construct_points_10050(POINTS).wrapping_sub(POINTS),
        point_10070(POINTS, read(0)).wrapping_sub(POINTS),
        eax.wrapping_sub(POINTS),
    ] {
        push_word(&mut reply, word);
    }
    for field in FIELDS {
        push_word(&mut reply, heap.word(IMAGE + field, 0));
    }
    for word in [0x7f, u32::from(stack.status), u32::from(stack.tags)] {
        push_word(&mut reply, word);
    }
    for register in stack.st {
        reply.extend(register);
    }
    for i in 0..24 {
        assert_eq!(heap.word(SOURCE + 4 * i, 0), before.word(SOURCE + 4 * i, 0));
        push_word(&mut reply, heap.word(POINTS + 4 * i, 0));
    }
    output.copy_from_slice(&reply);
    0
}

fn stack(depth: usize, flags: u16) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    for i in 0..depth {
        stack.fld_m32(((i as f32 + 1.0) * -1.5).to_bits());
    }
    stack.status |= flags;
    stack
}

#[test]
#[ignore = "requires the GOG map files and standalone x86 AI.dll fixture"]
fn world_bounds_accept_real_terrain_rows_and_match_the_native_ai_tail() {
    let inputs: Vec<_> = ["AutoMAP", "Tut_1", "Tut_2", "11", "23", "31", "41"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let file = gog_root().join("DATA/MAPS").join(name).join("Land.msh");
            let resource = decode(
                Arc::from(std::fs::read(file).unwrap()),
                ReadProfile::Compatible,
            )
            .unwrap();
            let id = resource.find_type(2).unwrap();
            let payload = resource.payload_with_touch(id, 0).unwrap();
            let points = std::array::from_fn(|i| {
                u32::from_le_bytes(payload[4 * i..4 * i + 4].try_into().unwrap())
            });
            packet(index as u32, points, stack(index, index as u16 & 0x3f))
        })
        .collect();
    let expected = native(&inputs);
    for (i, (mut packet, result)) in inputs.into_iter().zip(expected).enumerate() {
        assert_eq!(replay(&mut packet), result.0, "map case {i}");
        assert_eq!(packet, result.1, "map case {i}");
    }
}

#[test]
#[ignore = "requires the standalone x86 AI.dll fixture"]
fn generated_points_match_the_native_ai_tail_and_helpers() {
    let position = prop_oneof![
        2 => prop::sample::select(vec![
            0,
            0x8000_0000,
            1,
            0x807f_ffff,
            0x0080_0000,
            0x7f7f_ffff,
            0x7f80_0000,
            0xff80_0000,
            0x7fc1_0000,
            0xff81_2345,
        ]),
        5 => any::<u32>(),
    ];
    property::compare(
        "AI.dll 0x0fa0d 0x10050 0x10070",
        property::seed(0xf9d0),
        1024,
        (
            prop_oneof![0..8u32, any::<u32>()],
            0..=6usize,
            prop::sample::select(vec![0, 1, 0x20, 0x100, 0x400, 0x4000, 0x4523]),
            prop::collection::vec(position, 24),
        ),
        |(index, depth, flags, rows)| packet(index, rows.try_into().unwrap(), stack(depth, flags)),
        native,
        replay,
    );
}
