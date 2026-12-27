use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const OWNER: std::ops::Range<usize> = 3..706;
const SOURCE: std::ops::Range<usize> = 706..712;
const VELOCITY: std::ops::Range<usize> = 712..715;
const OUTPUT: std::ops::Range<usize> = 715..718;
const STACK: std::ops::Range<usize> = 718..740;
const RESULT: usize = 740;
const CALLS: usize = 741;
const RECEIVER: usize = 742;
const ARGUMENT: usize = 743;
const WORDS: usize = 744;

fn run(packet: &mut [u32; WORDS]) {
    let mut owner: [u32; 0xafc / 4] = packet[OWNER].try_into().unwrap();
    let source: [u32; 6] = packet[SOURCE].try_into().unwrap();
    let velocity: [u32; 3] = packet[VELOCITY].try_into().unwrap();
    let mut output: [u32; 3] = packet[OUTPUT].try_into().unwrap();
    let mut stack = X87Stack::EMPTY;
    stack.status = packet[STACK.start] as u16;
    stack.tags = packet[STACK.start + 1] as u16;
    for (byte, word) in stack.st.iter_mut().flatten().zip(
        packet[STACK.start + 2..STACK.end]
            .iter()
            .flat_map(|v| v.to_le_bytes()),
    ) {
        *byte = word;
    }
    packet[RESULT..=ARGUMENT].fill(0);
    match packet[0] {
        0 => dispatch_0cad0(packet[1], &mut owner, packet[2], |receiver, argument| {
            packet[CALLS] += 1;
            packet[RECEIVER] = 0x220;
            packet[ARGUMENT] = argument;
            receiver[0] ^= 0x35ab_9e21;
            receiver[1] = argument;
        }),
        1 => prepare_limits_1f4b0((&mut owner[..57]).try_into().unwrap(), &source, &mut stack),
        2 => {
            project_motion_1f8c0(
                owner[..57].try_into().unwrap(),
                &source,
                &velocity,
                &mut output,
                &mut stack,
            );
            packet[RESULT] = 1;
        }
        3 => {
            packet[RESULT] = u32::from(continue_motion_20090(
                owner[..57].try_into().unwrap(),
                &velocity,
                &mut stack,
            ));
        }
        _ => unreachable!(),
    }
    packet[OWNER].copy_from_slice(&owner);
    packet[OUTPUT].copy_from_slice(&output);
    packet[STACK.start] = u32::from(stack.status);
    packet[STACK.start + 1] = u32::from(stack.tags);
    for (word, bytes) in packet[STACK.start + 2..STACK.end]
        .iter_mut()
        .zip(stack.st.as_flattened().chunks_exact(4))
    {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
}

fn bytes(packet: [u32; WORDS]) -> Vec<u8> {
    packet.into_iter().flat_map(u32::to_le_bytes).collect()
}

fn run_bytes(input: &mut [u8]) -> u32 {
    let mut packet = [0; WORDS];
    for (word, bytes) in packet.iter_mut().zip(input.chunks_exact(4)) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    run(&mut packet);
    for (bytes, word) in input.chunks_exact_mut(4).zip(packet) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    0
}

#[test]
fn gate_short_circuit_and_owner_extent() {
    dispatch_0cad0(1, &mut [], 0, |_, _| panic!("global gate"));
    assert!(std::panic::catch_unwind(|| dispatch_0cad0(0, &mut [], 0, |_, _| {})).is_err());
    for global in [0, 1, u32::MAX] {
        for flag in [0, 0x7fff_ffff, 0x8000_0000, u32::MAX] {
            for enabled in [0, 0x10, 0xffff_ffef, u32::MAX] {
                let mut owner = [0x1234_5678; 0xafc / 4];
                owner[0xaf8 / 4] = flag;
                owner[0xa04 / 4] = enabled;
                let mut called = false;
                dispatch_0cad0(global, &mut owner, 0x7654_3210, |embedded, arg| {
                    assert_eq!(arg, 0x7654_3210);
                    assert_eq!(embedded[0], 0x1234_5678);
                    embedded[0] = arg;
                    called = true;
                });
                let expected = global == 0 && flag & 0x8000_0000 == 0 && enabled & 0x10 != 0;
                assert_eq!(called, expected);
                assert_eq!(
                    owner[0x220 / 4],
                    if expected { 0x7654_3210 } else { 0x1234_5678 }
                );
            }
        }
    }
}

#[test]
fn motion_boundaries() {
    let mut owner = [0xdead_beef; 57];
    let mut stack = X87Stack::EMPTY;
    prepare_limits_1f4b0(
        &mut owner,
        &[
            4.0_f32.to_bits(),
            3.0_f32.to_bits(),
            99,
            88,
            10.0_f32.to_bits(),
            7,
        ],
        &mut stack,
    );
    assert_eq!(
        (owner[0xa0 / 4], owner[0xac / 4], owner[0xd8 / 4]),
        (2.0_f32.to_bits(), 6.0_f32.to_bits(), 2.0_f32.to_bits())
    );
    assert_eq!(owner[0x90 / 4], 7);
    assert_eq!(owner[0x98 / 4], 0);
    assert_eq!(owner[0x00 / 4], 0xdead_beef);

    owner[0x40 / 4] = 0;
    owner[0x44 / 4] = 0;
    let mut output = [0xffff_ffff; 3];
    project_motion_1f8c0(
        &owner,
        &[3.0_f32.to_bits(), 4.0_f32.to_bits(), 0, 0, 0, 0],
        &[1.0_f32.to_bits(), 0, 0],
        &mut output,
        &mut stack,
    );
    // Behavior.dll 0x1f8c0, with the engine's 0x007f control word.
    assert_eq!(output, [0xbf23_d70a, 0x3ef5_c28f, 0]);
    owner[0x30 / 4] = 0;
    let before = stack;
    assert!(continue_motion_20090(&owner, &[0; 3], &mut stack));
    assert_eq!(stack, before);
}

#[test]
fn continue_motion_native_boundaries() {
    // Count, length, forward limit, target X, direction X, request X,
    // expected EAX and status. The vectors are from the GOG x86 fixture.
    for (count, length, limit, target, direction, request, result, status) in [
        (0, 5.0_f32, 1.0_f32, 5.0_f32, 1.0_f32, 1.0_f32, true, 0x0000),
        (1, 0.5, 1.0, 5.0, 1.0, 1.0, true, 0x0100),
        (1, 5.0, 0.5, 5.0, 1.0, 1.0, false, 0x0000),
        (1, 5.0, 0.5, 1.0, 1.0, 1.0, true, 0x0100),
        (1, 5.0, 1.0, 5.0, 1.0, 1.0, false, 0x0000),
        (1, 5.0, 1.0, 1.0, 1.0, 1.0, true, 0x0100),
        (1, 5.0, 1.0, -2.0, 1.0, 1.0, true, 0x0100),
        (1, 5.0, 1.0, 5.0, 0.0, 1.0, true, 0x4005),
    ] {
        let mut object = [0; 57];
        object[0x30 / 4] = count;
        object[0x78 / 4] = length.to_bits();
        object[0x5c / 4] = limit.to_bits();
        object[0x4c / 4] = target.to_bits();
        object[0x6c / 4] = direction.to_bits();
        object[0x80 / 4] = 1.0_f32.to_bits();
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            continue_motion_20090(&object, &[request.to_bits(), 0, 0], &mut stack),
            result
        );
        assert_eq!((stack.status, stack.tags), (status, 0xffff));
    }
}

fn floating_word() -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => any::<u32>(),
        3 => prop::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3f7f_ffff, 0x3f80_0000, 0x3f80_0001, 0xbf80_0000, 0x7f7f_ffff,
            0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0xff80_1234,
        ]),
        2 => (-1000_i16..=1000).prop_map(|v| (f32::from(v) / 8.0).to_bits()),
    ]
}

fn generated_packet(mode: u32, seed: u32, flags: u32, values: [u32; 32]) -> Vec<u8> {
    let mut packet = [0; WORDS];
    packet[0] = mode;
    packet[1] = flags & 1;
    packet[2] = seed;
    let mut random = seed;
    for word in &mut packet[OWNER] {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        *word = random;
    }
    for (i, &offset) in [
        0x30, 0x40, 0x44, 0x48, 0x4c, 0x50, 0x54, 0x58, 0x5c, 0x6c, 0x70, 0x74, 0x78, 0x7c, 0x80,
        0xaf8, 0xa04,
    ]
    .iter()
    .enumerate()
    {
        packet[OWNER.start + offset / 4] = values[i];
    }
    if flags & 2 == 0 {
        packet[OWNER.start + 0x30 / 4] = 0;
    }
    if flags & 4 != 0 {
        packet[OWNER.start + 0x78 / 4] = 0x3f80_0000;
    }
    if flags & 8 != 0 {
        packet[OWNER.start + 0x5c / 4] = 0x3f80_0000;
    }
    packet[SOURCE].copy_from_slice(&values[17..23]);
    packet[VELOCITY].copy_from_slice(&values[23..26]);
    packet[OUTPUT].copy_from_slice(&values[26..29]);
    packet[STACK.start] = 0;
    packet[STACK.start + 1] = 0xffff;
    if flags & 16 != 0 {
        // A live ST(0) and sticky exceptions exercise preservation across calls.
        packet[STACK.start] = 0x3820;
        packet[STACK.start + 1] = 0x3fff;
        packet[STACK.start + 3] = 0x8000_0000;
        packet[STACK.start + 4] = 0x0000_3fff;
    }
    bytes(packet)
}

#[test]
#[ignore = "requires the SHA-checked GOG Behavior.dll and the x86 behavior-motion fixture"]
fn original_motion() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let exe = std::env::var_os("FPARKAN_BEHAVIOR_MOTION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/oracle/behavior-motion/behavior-motion.exe"));
    let dll = std::env::var_os("FPARKAN_BEHAVIOR_DLL")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/shadow-probe/Parkan - Iron Strategy/Behavior.dll"));
    let strategy = (
        0u32..4,
        any::<u32>(),
        any::<u32>(),
        prop::array::uniform32(floating_word()),
    );
    property::compare(
        "Behavior.dll RVA 0x0cad0/0x1f4b0/0x1f8c0/0x20090",
        property::seed(0x1fc00),
        1024,
        strategy,
        |(mode, seed, flags, values)| generated_packet(mode, seed, flags, values),
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(&dll);
            oracle::standalone_results(command, WORDS * 4, WORDS * 4, inputs)
        },
        run_bytes,
    );
}

// Control +0xc2f1 (return +0xc2f4) called Behavior +0xcad0 three times
// with global +0x5d378 == 1 in the 2026-12-27 capture. The first two calls
// had the same receiver, the third a different one. None reads the receiver.
// The remaining 97 returns do not identify the gate or arguments.
const CLOSED_GATE_ARGUMENTS: [u32; 3] = [0x21fa_3340, 0x21fa_3440, 0x21fa_3340];

#[test]
fn captured_closed_gate_does_not_read_the_owner() {
    for argument in CLOSED_GATE_ARGUMENTS {
        dispatch_0cad0(1, &mut [], argument, |_, _| {
            panic!("unexpected physical step")
        });
    }
}

// Run with cargo test -p fparkan-x87 --lib captured_closed_gate -- --include-ignored.
#[test]
#[ignore = "requires the SHA-checked GOG Behavior.dll and the x86 behavior-motion fixture"]
fn captured_closed_gate_matches_original() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let exe = std::env::var_os("FPARKAN_BEHAVIOR_MOTION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/oracle/behavior-motion/behavior-motion.exe"));
    let dll = std::env::var_os("FPARKAN_BEHAVIOR_DLL")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target/shadow-probe/Parkan - Iron Strategy/Behavior.dll"));
    let inputs: Vec<_> = CLOSED_GATE_ARGUMENTS
        .into_iter()
        .map(|argument| {
            let mut packet = [0; WORDS];
            packet[1] = 1;
            packet[2] = argument;
            packet[STACK.start + 1] = 0xffff;
            bytes(packet)
        })
        .collect();
    let mut command = Command::new(exe);
    command.arg(dll);
    let originals = oracle::standalone_results(command, WORDS * 4, WORDS * 4, &inputs);
    for (input, (eax, original)) in inputs.into_iter().zip(originals) {
        let mut actual = input;
        assert_eq!(run_bytes(&mut actual), eax);
        assert_eq!(actual, original);
    }
}
