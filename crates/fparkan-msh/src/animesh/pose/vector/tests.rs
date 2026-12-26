use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::Path, process::Command};

const REQUEST: usize = 176;
const RESPONSE: usize = 180;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn half(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn put_word(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let (input, out) = packet.split_at_mut(REQUEST);
    let mut stack = X87Stack {
        status: half(input, 26),
        tags: half(input, 28),
        st: [[0; 10]; 8],
    };
    stack.st.as_flattened_mut().copy_from_slice(&input[32..112]);
    let mut scale = word(input, 20);
    let (eax_bytes, output) = out.split_at_mut(4);
    output.copy_from_slice(input);
    let memory = &mut output[112..176];
    let control = half(input, 24);
    let dest = word(input, 4) as usize;
    let left = word(input, 8) as usize;
    let right = word(input, 12) as usize;
    let eax = match word(input, 0) {
        0 => vector_add_12c50(memory, dest, left, right, control, &mut stack).unwrap() as u32,
        1 => vector_subtract_12c80(memory, dest, left, right, control, &mut stack).unwrap() as u32,
        2 => initialize_key_scale_13030(&mut scale, word(input, 16), control, &mut stack).unwrap(),
        op => panic!("unknown operation {op}"),
    };
    put_word(eax_bytes, 0, eax);
    put_word(output, 20, scale);
    output[26..28].copy_from_slice(&stack.status.to_le_bytes());
    output[28..30].copy_from_slice(&stack.tags.to_le_bytes());
    output[32..112].copy_from_slice(stack.st.as_flattened());
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_POSE_VECTORS_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/animesh_pose_vectors.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("AniMesh.dll"))
        .arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[derive(Clone, Debug)]
struct Case {
    op: u32,
    offsets: [u32; 3],
    eax: u32,
    scale: u32,
    control: u16,
    status: u16,
    live: bool,
    memory: [u8; 64],
}

fn encode(c: Case) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in [
        c.op,
        c.offsets[0],
        c.offsets[1],
        c.offsets[2],
        c.eax,
        c.scale,
    ]
    .into_iter()
    .enumerate()
    {
        put_word(&mut bytes, i * 4, value);
    }
    bytes[24..26].copy_from_slice(&c.control.to_le_bytes());
    let status = (if c.live { 0x3800 } else { 0 }) | (c.status & 0x473f);
    bytes[26..28].copy_from_slice(&status.to_le_bytes());
    bytes[28..30].copy_from_slice(&(if c.live { 0x3fff_u16 } else { 0xffff }).to_le_bytes());
    if c.live {
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3f812345);
        bytes[32..42].copy_from_slice(&stack.st[0]);
    }
    bytes[112..176].copy_from_slice(&c.memory);
    bytes
}

fn bits() -> impl Strategy<Value = u32> {
    const SPECIAL: [u32; 20] = [
        0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x00800000, 0x3f800000, 0xbf800000, 0x3f800001,
        0x33800000, 0x33000000, 0x00800001, 0x7f7fffff, 0xff7fffff, 0x7f800000, 0xff800000,
        0x7fc12345, 0xffc54321, 0x7f812345, 0xff854321,
    ];
    prop_oneof![3 => any::<u32>(), 5 => proptest::sample::select(SPECIAL.to_vec())]
}

fn case() -> impl Strategy<Value = Case> {
    let offsets = prop_oneof![
        3 => proptest::array::uniform3(0_u32..=52),
        5 => (0_u32..=40, 0_u32..=12, 0_u32..=12).prop_map(|(base, l, r)| [base, base + l, base + r]),
        3 => (0_u32..=52).prop_map(|p| [p, p, p]),
        2 => (0_u32..=40, 0_u32..=12).prop_map(|(p, d)| [p + d, p, p + d]),
    ];
    let memory = prop_oneof![
        2 => (proptest::array::uniform32(any::<u8>()), proptest::array::uniform32(any::<u8>()))
            .prop_map(|(a, b)| std::array::from_fn(|i| if i < 32 { a[i] } else { b[i - 32] })),
        4 => proptest::array::uniform16(bits()).prop_map(|words| {
            let mut bytes = [0; 64];
            for (i, word) in words.into_iter().enumerate() { bytes[4*i..4*i+4].copy_from_slice(&word.to_le_bytes()); }
            bytes
        }),
    ];
    (
        0_u32..=2,
        offsets,
        any::<u32>(),
        any::<u32>(),
        proptest::sample::select(vec![CONTROL, 0x027f, 0x037f]),
        any::<u16>(),
        any::<bool>(),
        memory,
    )
        .prop_map(
            |(op, offsets, eax, scale, control, status, live, memory)| Case {
                op,
                offsets,
                eax,
                scale,
                control: if op == 2 { control } else { CONTROL },
                status,
                live,
                memory,
            },
        )
}

#[test]
#[ignore = "requires the x86 vector oracle and GOG AniMesh.dll"]
fn matches_original_properties() {
    property::compare(
        "AniMesh.dll RVA 0x12c50/0x12c80/0x13030",
        property::seed(0x12c50_13030),
        1024,
        case(),
        encode,
        original,
        run,
    );
}

fn real(significand: u64, exponent: u16) -> [u8; 10] {
    let mut bytes = [0; 10];
    bytes[..8].copy_from_slice(&significand.to_le_bytes());
    bytes[8..].copy_from_slice(&exponent.to_le_bytes());
    bytes
}

// The game's +0x13030 entry had EAX=base+0x13030, CW=027f, SW=0020,
// TW=ffff and scale=0. The initial register bytes here are synthetic.
#[test]
fn startup_scale_preserves_eax_and_x87_state() {
    for (control, significand) in [
        (0x007f, 0x8001000000000000),
        (0x027f, 0x8001000200040000),
        (0x037f, 0x8001000200040008),
    ] {
        let mut stack = X87Stack::EMPTY;
        stack.status = 0x0020;
        let mut scale = 0;
        let eax = initialize_key_scale_13030(&mut scale, 0x028a3030, control, &mut stack).unwrap();
        assert_eq!((eax, scale), (0x028a3030, 0x38000100));
        let mut expected = X87Stack::EMPTY;
        expected.status = 0x0020;
        expected.st[7] = real(significand, 0x3ff0);
        assert_eq!(stack, expected);
    }
}

// The destination begins one byte after the left operand and one byte
// before the right operand. The complete memory and x87 images were captured
// from the GOG DLL with CW=007f.
#[test]
fn unaligned_overlapping_vectors_preserve_native_words() {
    for subtract in [false, true] {
        let mut memory = std::array::from_fn::<_, 64, _>(|i| (i * 71 + 19) as u8);
        let mut expected_memory = memory;
        expected_memory[20..32].copy_from_slice(if subtract {
            &[
                0xe6, 0x2d, 0x74, 0x3b, 0x02, 0x49, 0x90, 0x57, 0x1e, 0x65, 0xac, 0x73,
            ]
        } else {
            &[
                0xe6, 0x2d, 0x74, 0xbb, 0x02, 0x49, 0x90, 0xd7, 0x1e, 0x65, 0xac, 0xf3,
            ]
        });
        let mut stack = X87Stack::EMPTY;
        let result = if subtract {
            vector_subtract_12c80(&mut memory, 20, 19, 21, CONTROL, &mut stack)
        } else {
            vector_add_12c50(&mut memory, 20, 19, 21, CONTROL, &mut stack)
        };
        assert_eq!(result.unwrap(), 20);
        assert_eq!(memory, expected_memory);
        let mut expected = X87Stack::EMPTY;
        expected.status = 0x0020;
        for (i, (significand, exponent)) in [
            (0xf42de60000000000, 0x3ff6),
            (0x9049020000000000, 0x402f),
            (0xac651e0000000000, 0x4067),
        ]
        .into_iter()
        .enumerate()
        {
            expected.st[5 + i] = real(significand, exponent | if subtract { 0 } else { 0x8000 });
        }
        assert_eq!(stack, expected);
    }
}

#[test]
#[ignore = "requires the x86 vector oracle and GOG AniMesh.dll"]
fn all_nearby_byte_aliases_match_original() {
    let mut inputs = Vec::new();
    for op in 0..2 {
        for control in [CONTROL] {
            for left in [8, 9, 12, 16, 19, 20, 21, 24, 28, 31, 32] {
                for right in [8, 9, 12, 16, 19, 20, 21, 24, 28, 31, 32] {
                    let mut memory = [0; 64];
                    for (i, byte) in memory.iter_mut().enumerate() {
                        *byte = (i * 71 + 19) as u8;
                    }
                    inputs.push(encode(Case {
                        op,
                        offsets: [20, left, right],
                        eax: 0x89abcdef,
                        scale: 0xdeadbeef,
                        control,
                        status: 0,
                        live: false,
                        memory,
                    }));
                }
            }
        }
    }
    let results = original(&inputs);
    for (i, (input, (eax, expected))) in inputs.iter().zip(results).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        assert_eq!(actual, expected, "alias case {i}");
    }
}
