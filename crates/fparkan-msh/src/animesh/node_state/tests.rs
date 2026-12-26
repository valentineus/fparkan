use super::*;
use proptest::prelude::*;
use std::path::Path;
use std::process::Command;

const REQUEST: usize = 36;
const RESPONSE: usize = 116;
const STRIDE: usize = 0x130;

fn node(stage: u32, value: u32) -> RuntimeNodeProperties {
    RuntimeNodeProperties {
        parent: 0x1234_5678,
        flags_upper: [0x12, 0x34, 0x56],
        hidden: 0x53,
        own_phases: 0x7a,
        world_rotation: 0xa5,
        state: MeshNodeState {
            type1_value_bits: value,
            visible_stage: stage,
        },
    }
}

fn initial_stack(mode: u32) -> X87Stack {
    X87Stack {
        status: [0, 0x3022, 0][mode as usize],
        tags: [0xffff, 0x0fff, 0][mode as usize],
        st: std::array::from_fn(|i| [0, 0, 0, 0, 0, 0, 0, 0x80 + i as u8, 0xff, 0x3f]),
    }
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(words: [u32; 9]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in words.into_iter().enumerate() {
        put(&mut bytes, 4 * i, value);
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let words: [u32; 9] = std::array::from_fn(|i| word(bytes, 4 * i));
    let [s0, v0, s1, v1, ordinal, operation, selector, value, mode] = words;
    let mut nodes = [node(s0, v0), node(s1, v1)];
    let mut stack = initial_stack(mode);
    let result = match operation {
        0 => {
            let mut raw = vec![0xa5; 2 * STRIDE];
            for (i, n) in nodes.iter().enumerate() {
                put(&mut raw, i * STRIDE + 0x1c, n.state.visible_stage);
                put(&mut raw, i * STRIDE + 0x124, n.state.type1_value_bits);
            }
            let mut expected = raw.clone();
            let index = ordinal.wrapping_mul(0x130) as usize / STRIDE;
            put(&mut expected, index * STRIDE + 0x1c, value);
            let raw_result = crate::set_node_stage(&mut raw, ordinal, value).unwrap();
            let result = set_node_stage_5810(&mut nodes, ordinal, value).unwrap();
            assert_eq!(result, raw_result);
            assert_eq!(raw, expected);
            result
        }
        1 => {
            set_node_type1_5750(&mut nodes, ordinal, selector, value, &mut stack).unwrap();
            0
        }
        _ => panic!("invalid operation {operation}"),
    };
    let reply = &mut bytes[REQUEST..];
    for (i, value) in [
        result,
        nodes[0].state.visible_stage,
        nodes[0].state.type1_value_bits,
        nodes[1].state.visible_stage,
        nodes[1].state.type1_value_bits,
        0x007f,
        u32::from(stack.status),
        u32::from(stack.tags),
        0x1f80,
    ]
    .into_iter()
    .enumerate()
    {
        put(reply, 4 * i, value);
    }
    for (destination, register) in reply[36..].chunks_exact_mut(10).zip(stack.st) {
        destination.copy_from_slice(&register);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_NODE_STATE_ORACLE")
        .expect("set FPARKAN_ANIMESH_NODE_STATE_ORACLE");
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").expect("set FPARKAN_ANIMESH_DLL");
    let mut command = Command::new(exe);
    command.arg(Path::new(&dll));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn wrapped_ordinals_and_skipped_values_preserve_state() {
    let mut nodes = [node(0x1234, 0x3f80_0000), node(0x5678, 0xbf80_0000)];
    let before = nodes;
    let mut stack = initial_stack(1);
    let old_stack = stack;
    set_node_type1_5750(&mut nodes, u32::MAX, 0x100_00c8, 0x7f80_0001, &mut stack).unwrap();
    assert_eq!((nodes, stack), (before, old_stack));
    assert_eq!(
        set_node_stage_5810(&mut nodes, 0x1000_0001, u32::MAX).unwrap(),
        u32::MAX
    );
    assert_eq!(nodes[0], before[0]);
    assert_eq!(nodes[1].state.visible_stage, u32::MAX);
    set_node_type1_5750(&mut nodes, 0x1000_0001, 0x200, 0x8000_0000, &mut stack).unwrap();
    assert_eq!(nodes[1].state.type1_value_bits, 0x8000_0000);

    let mut expected_stack = stack;
    expected_stack.fld_m32(0x7f80_0001);
    assert!(
        set_node_type1_5750(&mut nodes, 2, 0x200, 0x7f80_0001, &mut stack)
            .unwrap_err()
            .to_string()
            .contains("0x5750")
    );
    assert_eq!(stack, expected_stack);
    assert!(set_node_stage_5810(&mut nodes, 2, 0)
        .unwrap_err()
        .to_string()
        .contains("0x5810"));
}

#[test]
fn native_node_state_snapshots() {
    for row in NATIVE_VECTORS.lines() {
        let mut words = row.split_whitespace();
        let mut next = || u32::from_str_radix(words.next().unwrap(), 16).unwrap();
        let [ordinal, operation, selector, value, mode] = [next(), next(), next(), next(), next()];
        let mut actual = packet([
            0,
            0x3f80_0000,
            4,
            0x8000_0000,
            ordinal,
            operation,
            selector,
            value,
            mode,
        ]);
        let mut expected = actual.clone();
        let reply = &mut expected[REQUEST..];
        for i in 0..9 {
            put(reply, 4 * i, next());
        }
        for (destination, register) in reply[36..106]
            .chunks_exact_mut(10)
            .zip(initial_stack(mode).st)
        {
            destination.copy_from_slice(&register);
        }
        let last = words.next().unwrap();
        assert_eq!(last.len(), 20);
        for i in 0..10 {
            reply[106 + i] = u8::from_str_radix(&last[2 * i..2 * i + 2], 16).unwrap();
        }
        assert!(words.next().is_none());
        assert_eq!(run(&mut actual), 0);
        assert_eq!(actual, expected, "{row}");
    }
}

// AniMesh.dll RVA 0x5750/0x5810. Inputs, output words and final ST(7) from
// the native snapshots. ST(0)..ST(6) retain the seeded bytes.
const NATIVE_VECTORS: &str = r#"00000000 00000000 00000200 ffffffff 00000001 ffffffff ffffffff 3f800000 00000004 80000000 0000007f 00003022 00000fff 00001f80 0000000000000087ff3f
00000001 00000000 00000000 0000037f 00000000 0000037f 00000000 3f800000 0000037f 80000000 0000007f 00000000 0000ffff 00001f80 0000000000000087ff3f
00000000 00000001 00000200 00000000 00000000 00000000 00000000 00000000 00000004 80000000 0000007f 00000000 0000ffff 00001f80 00000000000000000000
00000001 00000001 00000200 80000000 00000000 00000000 00000000 3f800000 00000004 80000000 0000007f 00000000 0000ffff 00001f80 00000000000000000080
00000000 00000001 00000200 00000001 00000001 00000000 00000000 00000001 00000004 80000000 0000007f 00003022 00000fff 00001f80 00000000000000806a3f
00000001 00000001 00000200 ff800000 00000001 00000000 00000000 3f800000 00000004 ff800000 0000007f 00003022 00000fff 00001f80 0000000000000080ffff
00000000 00000001 00000200 ffc12345 00000001 00000000 00000000 ffc12345 00000004 80000000 0000007f 00003022 00000fff 00001f80 00000000004523c1ffff
00000001 00000001 00000200 7f812345 00000000 00000000 00000000 3f800000 00000004 7fc12345 0000007f 00000001 0000ffff 00001f80 00000000004523c1ff7f
00000000 00000001 00000200 3f800000 00000002 00000000 00000000 ffc00000 00000004 80000000 0000007f 00000041 0000c000 00001f80 00000000000000c0ffff
ffffffff 00000001 80000200 7f812345 00000001 00000000 00000000 3f800000 00000004 80000000 0000007f 00003022 00000fff 00001f80 0000000000000087ff3f
fffffffe 00000001 00000000 00000001 00000002 00000000 00000000 3f800000 00000004 80000000 0000007f 00000000 00000000 00001f80 0000000000000087ff3f"#;

#[test]
#[ignore = "requires SHA-checked x86 AniMesh node-state oracle and GOG AniMesh.dll"]
fn fixed_node_state_matches_original() {
    let mut inputs = Vec::new();
    for mode in 0..3 {
        for (operation, selector, value) in [
            (0, 0, 0xffff_ffff),
            (1, 0x1ff, 0x7f80_0001),
            (1, 0x200, 0x3f00_0000),
            (1, 0x200, 0x8000_0000),
            (1, 0x200, 0x7fc1_2345),
            (1, 0x200, 0x7f80_0001),
            (1, 0x200, 0xff80_0000),
        ] {
            for ordinal in [0, 1, 0x1000_0000, 0x1000_0001] {
                inputs.push(packet([
                    0x1234_5678,
                    0x3f80_0000,
                    0x8765_4321,
                    0xbf80_0000,
                    ordinal,
                    operation,
                    selector,
                    value,
                    mode,
                ]));
            }
        }
    }
    for (index, (mut actual, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut actual), eax, "case {index} EAX");
        assert_eq!(actual, expected, "case {index} state");
    }
}

#[test]
#[ignore = "requires SHA-checked x86 AniMesh node-state oracle and GOG AniMesh.dll"]
fn generated_node_state_matches_original() {
    let value = prop_oneof![
        any::<u32>(),
        proptest::sample::select(vec![
            0,
            0x8000_0000,
            1,
            0x007f_ffff,
            0x0080_0000,
            0x3f80_0000,
            0x7f80_0000,
            0xff80_0000,
            0x7fc0_0000,
            0x7f80_0001,
            0xffbf_ffff,
        ]),
        (any::<bool>(), 1_u32..=0x007f_ffff)
            .prop_map(|(negative, payload)| ((negative as u32) << 31) | 0x7f80_0000 | payload),
    ];
    let selector = prop_oneof![Just(0x200), Just(0x1ff), Just(0x201), any::<u32>()];
    crate::property::compare(
        "AniMesh.dll RVA 0x5750 and 0x5810",
        crate::property::seed(0x5750),
        1024,
        (
            any::<[u32; 4]>(),
            prop_oneof![0_u32..2, 0x1000_0000_u32..=0x1000_0001],
            0_u32..2,
            selector,
            value,
            0_u32..3,
        ),
        |(initial, ordinal, operation, selector, value, mode)| {
            packet([
                initial[0], initial[1], initial[2], initial[3], ordinal, operation, selector,
                value, mode,
            ])
        },
        original,
        run,
    );
}
