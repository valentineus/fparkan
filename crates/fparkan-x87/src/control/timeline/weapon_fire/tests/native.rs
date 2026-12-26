use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 22 * 4;
const STEP: usize = 34 * 4;
const RESPONSE: usize = 4 * STEP;
type Input = [u32; REQUEST / 4];

fn base() -> Input {
    [
        0,
        150,
        0x3e80_0000,
        0x3e00_0000,
        ONE,
        0,
        ONE,
        0,
        0x447a_0000,
        0x447a_0000,
        ONE,
        0x4316_0000,
        u32::MAX,
        13,
        4,
        10,
        13,
        13,
        22,
        0x3fc0_0000,
        0,
        4,
    ]
}

fn packet(input: &Input) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    for (bytes, word) in packet[..REQUEST].chunks_exact_mut(4).zip(input) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    packet
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_WEAPON_FIRE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_weapon_fire.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn run(packet: &mut [u8]) -> u32 {
    let input: Input =
        std::array::from_fn(|i| u32::from_le_bytes(packet[4 * i..4 * i + 4].try_into().unwrap()));
    let mut host = Host {
        device_key: input[13],
        effect_group: input[12] as i32,
        effect_keys: input[15..15 + input[14] as usize].to_vec(),
        clock: TimelineClock {
            start_ms: input[8],
            end_ms: input[9],
            inverse_ms: input[10],
        },
        rounds: input[1] as i32,
        delay: input[11],
        ..Host::default()
    };
    host.states[1] = input[0];
    host.tracks[1] = TimelineTrack {
        binding: 1,
        current: input[2],
        previous: input[3],
        target: input[4],
        wrap: input[5] as u8,
    };
    host.bindings[1].rate = input[6];
    host.bindings[1].binding_flags = input[7];
    if input[20] & 2 != 0 {
        host.name[0] = b'W';
    }
    if input[20] & 4 != 0 {
        host.archive[0] = b'B';
    }
    let mut stack = X87Stack::EMPTY;
    if input[20] & 1 != 0 {
        stack.fld_m32(input[19]);
    }
    let mut mxcsr = 0x1f80;
    let mut normalize_cell = 0;
    let mut owner_marker = 0;
    for reply in packet[REQUEST..]
        .chunks_exact_mut(STEP)
        .take(input[21] as usize)
    {
        host.events.clear();
        let eax = advance_weapon_2a190(
            &mut host,
            DEVICE,
            1,
            &mut WeaponFireArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                normalize_cell: &mut normalize_cell,
            },
        )
        .unwrap();
        for event in &host.events {
            if let Event::Effect(index) = event {
                if (*index as usize) < host.effect_keys.len() {
                    owner_marker = 0xab;
                }
            }
        }
        let (kind, word) = match eax {
            WeaponFireEax::Word(word) => (0, word),
            WeaponFireEax::AuthoredBinding {
                binding,
                status_high,
            } => {
                assert_eq!(binding, 1);
                (1, u32::from(status_high) << 8)
            }
        };
        let track = host.tracks[1];
        let words = [
            host.states[1],
            host.rounds as u32,
            track.current,
            track.previous,
            track.target,
            host.clock.start_ms,
            host.clock.end_ms,
            host.clock.inverse_ms,
            owner_marker,
            kind,
            word,
            u32::from(stack.status),
            u32::from(stack.tags),
            mxcsr,
        ];
        for (bytes, word) in reply.chunks_exact_mut(4).zip(words) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
        for (bytes, word) in reply[56..].chunks_exact_mut(10).zip(stack.st) {
            bytes.copy_from_slice(&word);
        }
    }
    0
}

#[test]
#[ignore = "requires the x86 weapon fire oracle and GOG Control.dll"]
fn phases_and_effect_lookup_match_original() {
    let mut inputs = vec![packet(&base())];
    for (state, ammo, wrap, rate, flags, group, key, count, seed) in [
        (0, 150, 0, ONE, 0, 0, 13, 4, 0),
        (0, 150, 0, ONE, 0, 2, 13, 4, 0),
        (0, 150, 1, ONE, 1, 1, 13, 4, 1),
        (0, 4, 0, ONE, 0, 1, 17, 4, 0),
        (0, 4, 0, ONE, 0, -2, 17, 4, 0),
        (0, 4, 0, ONE, 0, 0, 17, 0, 0),
        (0, 4, 0, ONE, 0, i32::MIN, 17, 4, 0),
        (3, 150, 2, 0, 1, -1, 9, 4, 0),
        (3, 150, 0, 0x7f80_1234, 0, -1, 22, 4, 0),
        (3, 150, 0, ONE, 0, -1, 13, 4, 2),
        (3, 150, 0, ONE, 0, -1, 13, 4, 4),
        (1, 0, 255, ONE, 0, -1, 22, 4, 1),
        (1, -1, 1, ONE, 1, -1, 22, 4, 0),
        (1, -2, 0, ONE, 0, -1, 17, 4, 1),
        (1, i32::MIN, 0, ONE, 0, -1, 22, 4, 0),
        (5, 150, 0, ONE, 0, -1, 22, 4, 0),
        (0x10005, 150, 0, ONE, 0, -1, 22, 4, 0),
        (u32::MAX, 150, 0, ONE, 0, -1, 22, 4, 1),
    ] {
        let mut input = base();
        input[0] = state;
        input[1] = ammo as u32;
        input[5] = wrap;
        input[6] = rate;
        input[7] = flags;
        input[12] = group as u32;
        input[13] = key;
        input[14] = count;
        input[20] = seed;
        inputs.push(packet(&input));
    }
    // Hero's physical factory-2 key 13, recorded at wind-up and completion.
    // The isolated vector reuses the observed ammunition count.
    let mut hero = base();
    hero[1] = 500;
    hero[13] = 0;
    inputs.push(packet(&hero));
    for (index, ((_, expected), mut actual)) in native(&inputs).into_iter().zip(inputs).enumerate()
    {
        assert_eq!(run(&mut actual), 0);
        assert_eq!(actual, expected, "native weapon fire vector {index}");
    }
}

#[test]
#[ignore = "requires the x86 weapon fire oracle and GOG Control.dll"]
fn phases_match_original_proptest() {
    let float_word = || {
        prop_oneof![
            4 => prop::sample::select(vec![0, 0x8000_0000, HALF, ONE, 0xbf80_0000,
                0x3e80_0000, 0x3e00_0000, 0x7f80_0000, 0xff80_0000, 0x7f80_1234, 0x7fc0_4321, 1]),
            1 => any::<u32>(),
        ]
    };
    let strategy = (
        (prop_oneof![5 => 0u32..6, 1 => any::<u32>()],
         prop_oneof![4 => prop::sample::select(vec![0, 150, 4, u32::MAX, u32::MAX - 1, 0x8000_0000]), 1 => any::<u32>()]),
        (float_word(), float_word(), float_word(), any::<u8>(), float_word(), any::<u32>()),
        (float_word(), float_word(), float_word()),
        (prop_oneof![5 => -3i32..=4, 1 => any::<i32>()], 10u32..=15, 0u32..=4),
        (float_word(), any::<bool>(), 1u32..=4),
    ).prop_map(|((state, rounds), (current, previous, target, wrap, rate, flags),
                 (start, end, delay), (effect_group, key, count), (seed, occupied, repeat))| {
        [state, rounds, current, previous, target, u32::from(wrap), rate, flags,
         start, end, ONE, delay, effect_group as u32, key, count, 10, 11, 11, 12,
         seed, u32::from(occupied), repeat]
    });
    property::compare(
        "Control.dll RVA 0x2a190 and 0x221e0",
        property::seed(0x2a190),
        1024,
        strategy,
        |input| packet(&input),
        native,
        run,
    );
}
