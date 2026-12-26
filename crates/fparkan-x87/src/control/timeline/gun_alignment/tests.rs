use super::*;
use crate::control::timeline::{TimelineBinding, TimelineClock, TimelineTrack};

const REQUEST: usize = 96;
const RESPONSE: usize = 48 + 4 + 80;

fn evaluate(words: [u32; 24]) -> ([u32; 12], X87Stack) {
    assert!(words[16] <= 1, "tracking must be a byte-sized boolean");
    assert!(matches!(words[21] & !0x3f, 0x1f80 | 0x9f80));
    let mut clock = TimelineClock {
        start_ms: words[0],
        end_ms: words[1],
        inverse_ms: words[2],
    };
    let mut child = TimelineTrack {
        binding: 0,
        current: words[3],
        previous: words[4],
        target: words[5],
        wrap: words[6] as u8,
    };
    let input = GunAlignmentInput {
        parent_target: words[7],
        parent_flags: words[8],
        child_binding: TimelineBinding {
            node: 0,
            binding_flags: words[12],
            authored_flags: words[12],
            initial: words[9],
            rate: words[10],
        },
        span: words[11],
        displacement: [words[13], words[14], words[15]],
        tracking: words[16] as u8,
        axis_scale: words[17],
        coefficient: words[18],
        velocity: words[19],
        weight: words[20],
    };
    let (mut mxcsr, mut scratch, mut errno) = (words[21], words[22], words[23]);
    let mut stack = X87Stack::EMPTY;
    let result = gun_alignment_28200(
        &mut clock,
        &mut child,
        &input,
        &mut stack,
        &mut mxcsr,
        &mut scratch,
        &mut errno,
    );
    assert_eq!(stack.tags, 0xffff, "unbalanced x87 stack for {words:08x?}");
    assert_eq!(stack.status & 0x3800, 0, "unexpected TOP for {words:08x?}");
    (
        [
            u32::from(result),
            clock.start_ms,
            clock.end_ms,
            clock.inverse_ms,
            child.current,
            child.previous,
            child.target,
            (words[6] & 0xffff_ff00) | u32::from(child.wrap),
            0x007f_0000 | u32::from(stack.status),
            mxcsr,
            scratch,
            errno,
        ],
        stack,
    )
}

fn family_request(input: [u32; 10]) -> [u32; 24] {
    let [weight, flags, wrap, parent, coefficient, velocity, x, y, z, tracking] = input;
    [
        0x447a_0000,
        0x448c_a000,
        0x3c03_126f,
        0x3f40_0000,
        0x3ecc_cccd,
        0x3f19_999a,
        0xabc1_2300 | wrap,
        parent,
        flags,
        0x3e80_0000,
        0x3f26_6666,
        0x3fc8_f5c3,
        8,
        x,
        y,
        z,
        tracking,
        0x3f80_0000,
        coefficient,
        velocity,
        weight,
        0x1f80,
        0x1122_3344,
        0x1234_5678,
    ]
}

#[test]
fn native_vectors() {
    for &(name, input, expected) in PACKETS {
        assert_eq!(evaluate(input).0, expected, "{name}, input {input:08x?}");
    }
    for &(name, input, expected) in FAMILIES {
        let words = family_request(input);
        assert_eq!(evaluate(words).0, expected, "{name}, input {words:08x?}");
    }
}

fn packet(words: [u32; 24]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let words =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    let (results, stack) = evaluate(words);
    let (fields, registers) = bytes[REQUEST..].split_at_mut(52);
    for (slot, value) in fields
        .chunks_exact_mut(4)
        .zip(results.into_iter().chain([u32::from(stack.tags)]))
    {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    registers.copy_from_slice(stack.st.as_flattened());
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::{path::PathBuf, process::Command};
    let executable = std::env::var_os("FPARKAN_CONTROL_GUN_ALIGNMENT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/warbot-turret/control-gun-alignment.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(executable);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 gun alignment oracle"]
fn fixed_matches_original() {
    let inputs: Vec<_> = PACKETS
        .iter()
        .map(|(_, words, _)| packet(*words))
        .chain(
            FAMILIES
                .iter()
                .map(|(_, words, _)| packet(family_request(*words))),
        )
        .collect();
    for (i, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code, "case {i}");
        assert_eq!(actual, expected, "case {i}, input {input:02x?}");
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 gun alignment oracle"]
fn generated_matches_original() {
    use crate::property;
    use proptest::{array::uniform3, prelude::*};

    let scalar = || {
        prop_oneof![
            3 => any::<u32>(),
            5 => any::<u32>().prop_map(|v| (v & 0x807f_ffff) | 0x3f00_0000),
            4 => proptest::sample::select(vec![
                0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
                0x3e80_0000, 0x3f00_0000, 0x3f80_0000, 0xbf80_0000,
                0x7f7f_ffff, 0xff7f_ffff, 0x7f80_0000, 0xff80_0000,
                0x7fc1_2345, 0xffc5_4321, 0x7f81_2345, 0xff81_2345,
            ]),
        ]
        .boxed()
    };
    let weight = prop_oneof![
        3 => scalar(),
        5 => proptest::sample::select(vec![
            0, 0x3f00_0000, 0x3f7f_ffff, 0x3f80_0000, 0x3f80_0001, 0x4000_0000,
        ]),
    ];
    let strategy = (
        uniform3(scalar()),
        uniform3(scalar()),
        (any::<u32>(), scalar(), any::<u32>()),
        (scalar(), scalar(), scalar(), any::<u32>()),
        uniform3(scalar()),
        (any::<bool>(), scalar(), scalar(), scalar(), weight),
        (any::<bool>(), 0u32..64, any::<u32>(), any::<u32>()),
    );
    for seed in [property::seed(0x28200), 0, u64::MAX] {
        property::compare(
            "Control.dll RVA 0x28200",
            seed,
            1024,
            strategy.clone(),
            |(
                clock,
                child,
                (wrap, parent, flags),
                authored,
                displacement,
                (tracking, axis, coefficient, velocity, weight),
                (flush, sticky, scratch, errno),
            )| {
                let (initial, rate, span, child_flags) = authored;
                packet([
                    clock[0],
                    clock[1],
                    clock[2],
                    child[0],
                    child[1],
                    child[2],
                    wrap,
                    parent,
                    flags,
                    initial,
                    rate,
                    span,
                    child_flags,
                    displacement[0],
                    displacement[1],
                    displacement[2],
                    u32::from(tracking),
                    axis,
                    coefficient,
                    velocity,
                    weight,
                    (if flush { 0x9f80 } else { 0x1f80 }) | sticky,
                    scratch,
                    errno,
                ])
            },
            native,
            run_packet,
        );
    }
}

// Native Control.dll 0x28200 vectors. The ten inputs below are weight,
// parent flags, wrap byte, parent target, coefficient, velocity, XYZ, tracking.
#[rustfmt::skip]
const FAMILIES: &[(&str, [u32; 10], [u32; 12])] = &[
    ("blend-start", [0x00000000, 0x00000000, 0x00000000, 0x3f600000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000000, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3e800000, 0xabc12300, 0x007f0100, 0x00001f80, 0x11223344, 0x12345678]),
    ("blend-by-half-parent-inverted", [0x3f000000, 0x00000002, 0x00000000, 0x3f600000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000000, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f100000, 0xabc12300, 0x007f0100, 0x00001f80, 0x11223344, 0x12345678]),
    ("blend-last-before-1", [0x3f7fffff, 0x00000000, 0x00000000, 0x3f600000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000000, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f5fffff, 0xabc12300, 0x007f0120, 0x00001f80, 0x11223344, 0x12345678]),
    ("blend-negative", [0xc0000000, 0x00000000, 0x00000080, 0x3f600000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000000, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x00000000, 0xabc12380, 0x007f0100, 0x00001f80, 0x11223344, 0x12345678]),
    ("blend-unordered-wrap", [0x7fc02143, 0x00000000, 0x00000080, 0x3f600000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000000, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x7fc02143, 0xabc12380, 0x007f4501, 0x00001f80, 0x11223344, 0x12345678]),
    ("blend-unordered-clamp", [0x7fc02143, 0x00000000, 0x00000000, 0x3f600000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000000, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f800000, 0xabc12300, 0x007f0101, 0x00001f80, 0x11223344, 0x12345678]),
    ("manual-exact-1", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000001, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f4000, 0x00001f80, 0x11223344, 0x12345678]),
    ("manual-after-1-inverted", [0x3f800001, 0x00000002, 0x00000000, 0x3f600000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000001, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3e800000, 0x3e800000, 0x3e000000, 0xabc12300, 0x007f4000, 0x00001f80, 0x11223344, 0x12345678]),
    ("manual-unordered-parent-clamp", [0x3f800000, 0x00000000, 0x00000000, 0x7fc02143, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000001, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f800000, 0xabc12300, 0x007f4001, 0x00001f80, 0x11223344, 0x12345678]),
    ("manual-unordered-parent-wrap", [0x3f800000, 0x00000000, 0x00000080, 0x7fc02143, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000001, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x7fc02143, 0xabc12380, 0x007f4001, 0x00001f80, 0x11223344, 0x12345678]),
    ("manual-wrap-positive-once", [0x3f800000, 0x00000000, 0x00000080, 0x40200000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000001, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3fc00000, 0xabc12380, 0x007f4000, 0x00001f80, 0x11223344, 0x12345678]),
    ("manual-wrap-negative-once", [0x3f800000, 0x00000000, 0x00000080, 0xc0200000, 0x00000000, 0x00000000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000001, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0xbfc00000, 0xabc12380, 0x007f4000, 0x00001f80, 0x11223344, 0x12345678]),
    ("manual-nonzero-ballistic-inputs", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x3e4ccccd, 0x42200000, 0x40a00000, 0x00000000, 0x00000000, 0x00000000], [0x00000001, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0000, 0x00001f80, 0x11223344, 0x12345678]),
    ("tracking-zero-gain-deadline", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x00000000, 0x42200000, 0x40a00000, 0x00000000, 0x00000000, 0x00000001], [0x00000001, 0x447a0000, 0x449509d9, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0120, 0x00001f80, 0x11223344, 0x12345678]),
    ("tracking-discriminant-positive", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x3e4ccccd, 0x42200000, 0x40a00000, 0x00000000, 0x00000000, 0x00000001], [0x00000001, 0x447a0000, 0x4496fbea, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f629707, 0xabc12300, 0x007f0120, 0x00001fa0, 0x41000000, 0x12345678]),
    ("tracking-discriminant-negative", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x3e4ccccd, 0x3ecccccd, 0x40a00000, 0x00000000, 0x00000000, 0x00000001], [0x00000000, 0x447a0000, 0x449509d9, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0120, 0x00001f80, 0x11223344, 0x12345678]),
    ("tracking-discriminant-zero", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x3f800000, 0x3f800000, 0x3f800000, 0x00000000, 0x00000000, 0x00000001], [0x00000000, 0x447a0000, 0x449509d9, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0120, 0x00001f80, 0x11223344, 0x12345678]),
    ("tracking-time-zero", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x3f800000, 0x3f800000, 0x00000000, 0x00000000, 0x00000000, 0x00000001], [0x00000000, 0x447a0000, 0x449509d9, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0120, 0x00001f80, 0x11223344, 0x12345678]),
    ("tracking-gain-unordered", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x7fc01234, 0x3f800000, 0x40a00000, 0x00000000, 0x00000000, 0x00000001], [0x00000001, 0x447a0000, 0x449509d9, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0121, 0x00001f80, 0x11223344, 0x12345678]),
    ("tracking-vector-unordered", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x3e4ccccd, 0x42200000, 0x7fc01234, 0x00000000, 0x00000000, 0x00000001], [0x00000000, 0x447a0000, 0x449509d9, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0121, 0x00001f80, 0x11223344, 0x12345678]),
    ("tracking-blend-skips-clock", [0x3f000000, 0x00000000, 0x00000000, 0x3f600000, 0x3e4ccccd, 0x42200000, 0x40a00000, 0x00000000, 0x00000000, 0x00000001], [0x00000000, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f100000, 0xabc12300, 0x007f0100, 0x00001f80, 0x11223344, 0x12345678]),
    ("tracking-three-axes-inverted", [0x3f800000, 0x00000002, 0x00000080, 0x3f600000, 0xc0400000, 0x40a00000, 0x3ecccccd, 0x3f4ccccd, 0xbf333333, 0x00000001], [0x00000001, 0x447a0000, 0x448f7881, 0x3c03126f, 0x3e800000, 0x3e800000, 0x3e1da5aa, 0xabc12380, 0x007f0120, 0x00001fa0, 0x4086734f, 0x12345678]),
    ("tracking-last-legal-magnitude", [0x3f800000, 0x00000000, 0x00000000, 0x3f600000, 0x3c23d70a, 0x40000000, 0x7f7fffff, 0x00000000, 0x00000000, 0x00000001], [0x00000000, 0x447a0000, 0x449509d9, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0128, 0x00001f80, 0x11223344, 0x12345678]),
];

// Fully packed independent native cases, including distinct clock and state words.
#[rustfmt::skip]
const PACKETS: &[(&str, [u32; 24], [u32; 12])] = &[
    ("solver-positive", [0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3ecccccd, 0x3f19999a, 0xabc12300, 0x3f600000, 0x00000000, 0x3e800000, 0x3f266666, 0x3fc8f5c3, 0x00000008, 0x40a00000, 0x00000000, 0x00000000, 0x00000001, 0x3f800000, 0x3e4ccccd, 0x42200000, 0x3f800000, 0x00001f80, 0x11223344, 0x12345678], [0x00000001, 0x447a0000, 0x4496fbea, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f629707, 0xabc12300, 0x007f0120, 0x00001fa0, 0x41000000, 0x12345678]),
    ("solver-negative", [0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3ecccccd, 0x3f19999a, 0xabc12300, 0x3f600000, 0x00000000, 0x3e800000, 0x3f266666, 0x3fc8f5c3, 0x00000008, 0x40a00000, 0x00000000, 0x00000000, 0x00000001, 0x3f800000, 0x3e4ccccd, 0x3ecccccd, 0x3f800000, 0x00001f80, 0x11223344, 0x12345678], [0x00000000, 0x447a0000, 0x449509d9, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0120, 0x00001f80, 0x11223344, 0x12345678]),
    ("blend-half", [0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3ecccccd, 0x3f19999a, 0xabc12300, 0x3f600000, 0x00000000, 0x3e800000, 0x3f266666, 0x3fc8f5c3, 0x00000008, 0x40a00000, 0x00000000, 0x00000000, 0x00000001, 0x3f800000, 0x3e4ccccd, 0x42200000, 0x3f000000, 0x00001f80, 0x11223344, 0x12345678], [0x00000000, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f100000, 0xabc12300, 0x007f0100, 0x00001f80, 0x11223344, 0x12345678]),
    ("manual", [0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3ecccccd, 0x3f19999a, 0xabc12300, 0x3f600000, 0x00000000, 0x3e800000, 0x3f266666, 0x3fc8f5c3, 0x00000008, 0x40a00000, 0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x3e4ccccd, 0x42200000, 0x3f800000, 0x00001f80, 0x11223344, 0x12345678], [0x00000001, 0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0000, 0x00001f80, 0x11223344, 0x12345678]),
    ("zero-time", [0x447a0000, 0x448ca000, 0x3c03126f, 0x3f400000, 0x3ecccccd, 0x3f19999a, 0xabc12300, 0x3f600000, 0x00000000, 0x3e800000, 0x3f266666, 0x3fc8f5c3, 0x00000008, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x3f800000, 0x3f800000, 0x3f800000, 0x3f800000, 0x00001f80, 0x11223344, 0x12345678], [0x00000000, 0x447a0000, 0x449509d9, 0x3c03126f, 0x3f400000, 0x3f400000, 0x3f600000, 0xabc12300, 0x007f0120, 0x00001f80, 0x11223344, 0x12345678]),
    ("reduced-18446744073709551615", [0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00800000, 0x00000001, 0x3f800000, 0x00800000, 0x3f800000, 0x3f800000, 0x00001fb1, 0x00000000, 0x00000000], [0x00000001, 0x00000000, 0x7f800000, 0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000, 0x007f012f, 0x00001fb1, 0xffc00000, 0x00000021]),
    ("reduced-164352", [0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00800000, 0x3f800000, 0x00000001, 0x3f800000, 0x3f800000, 0x51ddb92b, 0x3f800000, 0x00001f99, 0x00000000, 0x00000000], [0x00000001, 0x00000000, 0x7f800000, 0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000, 0x007f012f, 0x00001fb9, 0xffc00000, 0x00000021]),
];
