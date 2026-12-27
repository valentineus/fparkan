use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{cell::Cell, path::PathBuf, process::Command};

const REQUEST: usize = 124;
const RESPONSE: usize = 120;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn run(packet: &mut [u8]) -> u32 {
    let input = &packet[..REQUEST];
    let mut clock = BodyClock {
        enabled: word(input, 12) as u8,
        now: word(input, 8),
        elapsed: 0,
        baseline: 0,
    };
    let mut stack = X87Stack {
        status: u16::from_le_bytes(input[40..42].try_into().unwrap()),
        tags: u16::from_le_bytes(input[42..44].try_into().unwrap()),
        st: std::array::from_fn(|i| input[44 + 10 * i..54 + 10 * i].try_into().unwrap()),
    };
    let mut out = [0; RESPONSE];
    let world_called = Cell::new(false);
    let eax = phase_event_7830_15::<()>(
        word(input, 4),
        &mut clock,
        &mut stack,
        |clock, _| {
            world_called.set(true);
            clock.now = word(input, 20);
            clock.enabled = word(input, 24) as u8;
            Ok(word(input, 16))
        },
        |clock, argument, _| {
            put(&mut out, 16, 1);
            put(&mut out, 20, argument);
            put(&mut out, 24, clock.now);
            put(&mut out, 28, u32::from(clock.enabled));
            clock.now = word(input, 32);
            clock.enabled = word(input, 36) as u8;
            Ok(word(input, 28))
        },
    )
    .unwrap();
    put(&mut out, 0, eax);
    put(&mut out, 4, clock.now);
    put(&mut out, 8, u32::from(clock.enabled));
    put(&mut out, 12, u32::from(world_called.get()));
    out[32..34].copy_from_slice(&0x007f_u16.to_le_bytes());
    out[34..36].copy_from_slice(&stack.status.to_le_bytes());
    out[36..38].copy_from_slice(&stack.tags.to_le_bytes());
    out[40..120].copy_from_slice(stack.st.as_flattened());
    packet[REQUEST..].copy_from_slice(&out);
    0
}

fn packet(words: [u32; 10], stack: X87Stack) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    for (i, value) in words.into_iter().enumerate() {
        put(&mut packet, i * 4, value);
    }
    packet[40..42].copy_from_slice(&stack.status.to_le_bytes());
    packet[42..44].copy_from_slice(&stack.tags.to_le_bytes());
    packet[44..124].copy_from_slice(stack.st.as_flattened());
    packet
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_PHASE_EVENT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_phase_event.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn phase_event_branches_and_callback_order() {
    let mut clock = BodyClock {
        enabled: 7,
        now: 1.5_f32.to_bits(),
        ..BodyClock::new()
    };
    let mut stack = X87Stack::EMPTY;
    let result = phase_event_7830_15::<()>(
        5,
        &mut clock,
        &mut stack,
        |clock, _| {
            clock.now = 42;
            clock.enabled = 0;
            Ok(2)
        },
        |_, _, _| panic!("disabled phase"),
    );
    assert_eq!(result, Ok(0));
    assert_eq!(clock.now, 42);
    assert_eq!(
        phase_event_7830_15::<()>(
            2,
            &mut clock,
            &mut stack,
            |_, _| panic!("unexpected world"),
            |_, _, _| panic!("unexpected phase")
        ),
        Ok(1)
    );

    clock.now = 1.5_f32.to_bits();
    let result = phase_event_7830_15::<()>(
        5,
        &mut clock,
        &mut stack,
        |clock, _| {
            clock.now = 99;
            clock.enabled = 1;
            Ok(2)
        },
        |clock, argument, _| {
            assert_eq!((clock.now, argument), (99, 1.5_f32.to_bits()));
            Ok(0x1234_5678)
        },
    );
    assert_eq!(result, Ok(0x1234_5678));
}

#[test]
fn saved_native_phase_vectors() {
    // Control.dll +0x7830, GOG. The last register retains the popped value.
    const ZERO: [u8; 10] = [0; 10];
    const POSITIVE: [u8; 10] = [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0x3f];
    const NEGATIVE: [u8; 10] = [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0xbf];
    const NAN: [u8; 10] = [0, 0, 0, 0, 0, 0x45, 0x23, 0xc1, 0xff, 0x7f];
    let cases = [
        (2, 0, 0, 0, [1, 0, 1, 0, 0, 0, 0, 0], 0, ZERO),
        (
            5,
            0x3fc0_0000,
            2,
            1,
            [0x1234_5678, 42, 7, 1, 1, 0x3fc0_0000, 99, 1],
            0x0220,
            POSITIVE,
        ),
        (
            5,
            0x3fc0_0000,
            3,
            1,
            [3, 99, 1, 1, 0, 0, 0, 0],
            0x0220,
            POSITIVE,
        ),
        (
            5,
            0xbfc0_0000,
            0xffff_fffe,
            0,
            [0xffff_ff00, 99, 0, 1, 0, 0, 0, 0],
            0x0220,
            NEGATIVE,
        ),
        (
            5,
            0x7fc1_2345,
            0,
            1,
            [0x1234_5678, 42, 7, 1, 1, 0x7fc1_2345, 99, 1],
            1,
            NAN,
        ),
        (
            5,
            0x7f81_2345,
            0,
            1,
            [0x1234_5678, 42, 7, 1, 1, 0x7f81_2345, 99, 1],
            1,
            NAN,
        ),
    ];
    for (kind, now, world, enabled, expected, status, last) in cases {
        let mut input = packet(
            [0, kind, now, 1, world, 99, enabled, 0x1234_5678, 42, 7],
            X87Stack::EMPTY,
        );
        run(&mut input);
        let out = &input[REQUEST..];
        assert_eq!(
            std::array::from_fn::<_, 8, _>(|i| word(out, i * 4)),
            expected
        );
        assert_eq!(
            &out[32..40],
            &[0x7f, 0, status as u8, (status >> 8) as u8, 0xff, 0xff, 0, 0]
        );
        assert_eq!(&out[40..110], &[0; 70]);
        assert_eq!(&out[110..120], &last);
    }
}

#[test]
#[ignore = "requires the 32-bit control_phase_event.exe and GOG DLLs"]
fn phase_event_matches_original() {
    const PAIRS: [(u32, u32); 13] = [
        (0, 0),
        (0x8000_0000, 0),
        (1, 0),
        (0x8000_0001, 0),
        (0x3f00_0000, 0),
        (0x3fc0_0000, 2),
        (0x4020_0000, 2),
        (0xbfc0_0000, u32::MAX - 1),
        (0x4f80_0000, 0),
        (0x7f80_0000, 0),
        (0xff80_0000, 0),
        (0x7fc1_2345, 0),
        (0x7f81_2345, 0),
    ];
    let strategy = (
        0_u32..6,
        any::<usize>(),
        proptest::array::uniform8(any::<u32>()),
        any::<u16>(),
        any::<bool>(),
    );
    for seed in [property::seed(0x7830_15), property::seed(0x7a30)] {
        property::compare(
            "Control.dll 0x7830/0x15, World3D.dll 0x7a30",
            seed,
            1024,
            strategy.clone(),
            |(case, index, data, status, occupied)| {
                let (now, converted) = PAIRS[index % PAIRS.len()];
                let mut words = [
                    0,
                    5,
                    now,
                    data[0] & 255,
                    converted,
                    data[1],
                    data[2] & 255,
                    data[3],
                    data[4],
                    data[5] & 255,
                ];
                match case {
                    0 => words[1] = data[6] | 1,
                    1 => words[4] ^= 0x8000_0000,
                    2 => words[6] = 0,
                    3 => words[6] = 1,
                    4 => {
                        words[2] = data[7];
                        words[4] = data[6];
                    }
                    _ => {
                        words[1] = 0;
                        words[4] = data[7];
                    }
                }
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.tags = 0x3fff;
                    stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
                }
                stack.status = (status & 0x473f) | if occupied { 0x3800 } else { 0 };
                packet(words, stack)
            },
            original,
            run,
        );
    }
}
