use super::*;
use crate::control::pose::{
    body_step::{BodyStepMotion, BodyStepState},
    interpolation::PoseInterpolationState,
    transition::OwnerPhaseState,
};
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 232;
const RESPONSE: usize = 328;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + 4 * i))
}

fn put(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (i, value) in values.iter().enumerate() {
        bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn state() -> BodyStepState {
    BodyStepState {
        phase: OwnerPhaseState {
            mesh_attached: false,
            start: 0,
            duration: 0,
            old_weight: 0,
            new_weight: 0,
            pose: PoseInterpolationState {
                flags: 0,
                old_pivot: [0; 3],
                new_pivot: [0; 3],
                relative: [0; 4],
                previous: [0; 4],
                current: [0; 4],
                prior: [0; 16],
                base: [0; 16],
                published: [0; 16],
            },
            phase_base: 0,
            phase_scale: 0,
            last_offset: [0; 3],
            cached_delta: [0; 3],
            phase_enabled: 0,
            phase_blocked: 0,
        },
        motion: BodyStepMotion {
            requested: [0; 3],
            velocity: [0; 3],
            angular_input: [0; 3],
            phase: [0; 3],
            target_angles: [0; 3],
            terrain_angles: [0; 3],
            auxiliary_angles: [0; 3],
            velocity_delta: [0; 3],
            slope: [0; 3],
            device_group_20_ratio: 0,
            device_group_40_ratio: 0,
            use_velocity_scale: 0,
            slope_enabled: 0,
        },
        clock: 0,
        blend: 0,
        elapsed: 0,
        lower: [0; 3],
        upper: [0; 3],
        first_direction: [0; 3],
        first_duration: 0,
        second_direction: [0; 3],
        second_duration: 0,
        selectors: 0,
        mesh_rotation_first: [0; 2],
        mesh_rotation_second: [0; 2],
        displacement_velocity: [0; 3],
        owner_mode: 0,
        scene_enabled: 0,
        matrix_aligned: false,
    }
}

fn put_fp(bytes: &mut [u8], at: usize, stack: &X87Stack) {
    bytes[at..at + 2].copy_from_slice(&0x007f_u16.to_le_bytes());
    bytes[at + 2..at + 4].copy_from_slice(&stack.status.to_le_bytes());
    bytes[at + 4..at + 6].copy_from_slice(&stack.tags.to_le_bytes());
    bytes[at + 8..at + 88].copy_from_slice(stack.st.as_flattened());
}

fn evaluate(input: &[u8]) -> Vec<u8> {
    assert_eq!(input.len(), REQUEST);
    let mut clock = BodyClock {
        enabled: u8::try_from(word(input, 8)).unwrap(),
        now: word(input, 12),
        elapsed: word(input, 16),
        baseline: word(input, 20),
    };
    let mut state = state();
    state.phase.start = word(input, 24);
    state.clock = word(input, 28);
    state.phase.duration = word(input, 32);
    state.phase.old_weight = word(input, 36);
    state.phase.new_weight = word(input, 40);
    let count = word(input, 44) as usize;
    assert!(count <= 8);
    let mut devices: [TimelineClock; 8] = std::array::from_fn(|i| {
        let [start_ms, end_ms, inverse_ms] = words(input, 48 + 12 * i);
        TimelineClock {
            start_ms,
            end_ms,
            inverse_ms,
        }
    });
    let mxcsr = word(input, 144);
    let mut stack = X87Stack {
        status: u16::from_le_bytes(input[148..150].try_into().unwrap()),
        tags: u16::from_le_bytes(input[150..152].try_into().unwrap()),
        st: std::array::from_fn(|i| input[152 + 10 * i..162 + 10 * i].try_into().unwrap()),
    };
    let mut callback = None;
    match word(input, 0) {
        1 => {
            let argument = convert_body_tick_7830(word(input, 4), &mut stack);
            callback = Some((argument, stack));
        }
        2 => {
            let tick = begin_physical_tick_bcf0(&mut clock, &mut state, word(input, 4), &mut stack);
            assert_ne!(
                tick,
                BodyTick::Ready,
                "native fixture cannot enter the live scene"
            );
        }
        3 => seed_device_clocks_2dbd0(&mut devices[..count], word(input, 4), &mut stack),
        op => panic!("unknown clock operation {op}"),
    }
    let mut out = vec![0; RESPONSE];
    put(
        &mut out,
        0,
        &[
            u32::from(clock.enabled),
            clock.now,
            clock.elapsed,
            clock.baseline,
            state.phase.start,
            state.clock,
            state.phase.duration,
            state.phase.old_weight,
            state.phase.new_weight,
        ],
    );
    for (i, device) in devices.iter().enumerate() {
        put(
            &mut out,
            36 + 12 * i,
            &[device.start_ms, device.end_ms, device.inverse_ms],
        );
    }
    put(&mut out, 132, &[mxcsr]);
    put_fp(&mut out, 136, &stack);
    if let Some((argument, stack)) = callback {
        put(&mut out, 224, &[1, argument, mxcsr]);
        put_fp(&mut out, 236, &stack);
        put(&mut out, 324, &[1]);
    }
    out
}

fn run(packet: &mut [u8]) -> u32 {
    let out = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&out);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_BODY_CLOCK_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-body-clock.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn packet(words: [u32; 36], mxcsr: u32, stack: X87Stack) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    put(&mut packet, 0, &words);
    put(&mut packet, 144, &[mxcsr]);
    packet[148..150].copy_from_slice(&stack.status.to_le_bytes());
    packet[150..152].copy_from_slice(&stack.tags.to_le_bytes());
    packet[152..232].copy_from_slice(stack.st.as_flattened());
    packet
}

#[test]
fn fixed_native_clock_boundaries() {
    for (raw, expected, extended) in [
        (
            0x1d75_e972,
            0x4deb_af4c,
            [0, 0, 0, 0, 0x90, 0x4b, 0xaf, 0xeb, 0x1b, 0x40],
        ),
        (
            u32::MAX,
            0x4f80_0000,
            [0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0x1e, 0x40],
        ),
    ] {
        let mut data = [0; 36];
        data[0] = 1;
        data[1] = raw;
        let input = packet(data, 0x1f80, X87Stack::EMPTY);
        let out = evaluate(&input[..REQUEST]);
        assert_eq!(word(&out, 224), 1);
        assert_eq!(word(&out, 228), expected);
        assert_eq!(&out[138..142], &[0x20, 0x02, 0xff, 0xff]);
        assert_eq!(&out[214..224], &extended);
        assert_eq!(&out[136..224], &out[236..324]);
        assert_eq!(word(&out, 324), 1);
    }
    for (enabled, old, now, elapsed, sw) in [
        (0, 0, ONE, ONE, 0x4000_u16),
        (1, ONE, ONE, 0, 0x0100_u16),
        (1, 0, 0x3f00_0000, 0x3f00_0000, 0x0100_u16),
    ] {
        let mut data = [0; 36];
        data[..4].copy_from_slice(&[2, now, enabled, old]);
        let input = packet(data, 0x1f80, X87Stack::EMPTY);
        let out = evaluate(&input[..REQUEST]);
        assert_eq!(u16::from_le_bytes(out[138..140].try_into().unwrap()), sw);
        assert_eq!(word(&out, 8), elapsed);
    }
}

fn float_word() -> impl Strategy<Value = u32> + Clone {
    prop_oneof![
        3 => any::<u32>(),
        3 => any::<u32>().prop_map(|v| (v & 0x807f_ffff) | 0x3f00_0000),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, ONE, 0xbf80_0000,
            0x3f7f_ffff, 0x3f80_0001, 0x7f80_0000, 0xff80_0000,
            0x7fc1_2345, 0x7f81_2345,
        ]),
    ]
}

#[test]
#[ignore = "requires the 32-bit control-body-clock.exe and GOG DLLs"]
fn body_clocks_match_original() {
    let strategy = || {
        (
            0_u32..6,
            proptest::array::uniform32(float_word()),
            proptest::array::uniform4(float_word()),
            any::<u16>(),
            any::<bool>(),
            any::<u32>(),
        )
    };
    for seed in [property::seed(0x7830), property::seed(0x2dbd0)] {
        property::compare(
            "Control.dll body clocks 0x7830, 0xbcf0, 0x2dbd0",
            seed,
            1024,
            strategy(),
            |(kind, first, last, status, occupied, csr)| {
                let mut data = [0; 36];
                data[..32].copy_from_slice(&first);
                data[32..].copy_from_slice(&last);
                data[2] &= 0xff;
                data[11] %= 9;
                match kind {
                    0 => data[0] = 1,
                    1 => {
                        data[0] = 2;
                        data[2] = 0;
                    }
                    2 => {
                        data[0] = 2;
                        data[2] = 1;
                        data[1] = data[3];
                    }
                    3 => {
                        data[0] = 2;
                        data[2] = 1;
                        data[3] = 0;
                        data[1] &= 0x3f7f_ffff;
                    }
                    4 => {
                        data[0] = 2;
                        data[2] = 1;
                        data[3] = 0x3f80_0000 + (data[3] & 0x007f_ffff);
                        data[1] = data[3] - 1;
                    }
                    _ => data[0] = 3,
                }
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.tags = 0x3fff;
                    stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
                }
                stack.status = (status & 0x473f) | if occupied { 0x3800 } else { 0 };
                packet(data, 0x1f80 | (csr & 0xe03f), stack)
            },
            original,
            run,
        );
    }
}

fn clocks_from_words(values: [u32; 12]) -> (BodyClock, BodyStepState) {
    let mut state = state();
    state.phase.start = values[2];
    state.clock = values[3];
    state.phase.duration = values[8];
    state.phase.old_weight = values[9];
    state.phase.new_weight = values[10];
    (
        BodyClock {
            enabled: values[4] as u8,
            now: values[5],
            elapsed: values[6],
            baseline: values[7],
        },
        state,
    )
}

fn clock_words(mut values: [u32; 12], clock: BodyClock, state: &BodyStepState) -> [u32; 12] {
    values[2] = state.phase.start;
    values[3] = state.clock;
    values[4] = (values[4] & !0xff) | u32::from(clock.enabled);
    values[5..8].copy_from_slice(&[clock.now, clock.elapsed, clock.baseline]);
    values[8..11].copy_from_slice(&[
        state.phase.duration,
        state.phase.old_weight,
        state.phase.new_weight,
    ]);
    values
}

fn unhex(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0);
    text.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
#[ignore = "requires FPARKAN_CONTROL_BODY_CLOCK_REPLAY from a local CDB capture"]
fn body_clocks_replay_attachment_and_first_step() {
    let path = std::env::var_os("FPARKAN_CONTROL_BODY_CLOCK_REPLAY")
        .expect("path to the body clock replay");
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows = 0;
    for line in text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let mut columns = line.split('\t');
        let label = columns.next().unwrap();
        let bootstrap = unhex(columns.next().unwrap());
        let tick = unhex(columns.next().unwrap());
        assert!(columns.next().is_none(), "{label}");
        assert_eq!(bootstrap.len(), 112, "{label}");
        assert_eq!(tick.len(), 112, "{label}");
        let initial = words::<12>(&bootstrap, 8);
        let (mut clock, mut state) = clocks_from_words(initial);
        let mut stack = X87Stack::EMPTY;
        let first_attachment =
            begin_body_attachment_31868(&mut clock, word(&bootstrap, 4), &mut stack);
        assert_eq!(
            u32::from(first_attachment),
            word(&bootstrap, 108),
            "{label}: event 4 initialization branch from command queue length"
        );
        let adjusted = attach_body_clocks_318d9(
            &mut clock,
            &mut state,
            NonZeroU32::new(word(&bootstrap, 0)).unwrap(),
            &mut stack,
        );
        assert_eq!(
            adjusted,
            word(&bootstrap, 104),
            "{label}: event 4 clock argument passed to Control+0x2dbd0"
        );
        assert_eq!(
            clock_words(initial, clock, &state),
            words::<12>(&bootstrap, 56),
            "{label}: attachment"
        );

        let now = convert_body_tick_7830(word(&tick, 0), &mut stack);
        assert_eq!(now, word(&tick, 4), "{label}: message 1");
        assert_eq!(
            word(&tick, 12),
            1,
            "{label}: capture must link the tick to the step"
        );
        let before = words::<12>(&tick, 16);
        assert_eq!(
            clock_words(initial, clock, &state),
            before,
            "{label}: tick input"
        );
        assert_eq!(
            begin_physical_tick_bcf0(&mut clock, &mut state, now, &mut stack),
            BodyTick::Ready,
            "{label}"
        );
        assert!(physical_step_due_bcf0(&state, now, &mut stack), "{label}");
        assert_eq!(
            clock_words(before, clock, &state),
            words::<12>(&tick, 64),
            "{label}: first step"
        );
        rows += 1;
    }
    assert_ne!(rows, 0, "empty body clock replay");
}

#[test]
fn constructor_and_attachment_conditions() {
    assert_eq!(
        BodyClock::new(),
        BodyClock {
            enabled: 1,
            now: 0,
            elapsed: 0,
            baseline: 0
        }
    );
    for (old, initialize) in [
        (0, true),
        (0x8000_0000, true),
        (0x7fc1_2345, true),
        (0x7f81_2345, true),
        (0x3f80_0000, false),
        (0xbf80_0000, false),
    ] {
        for mode in [0, 4] {
            let mut clock = BodyClock {
                now: old,
                elapsed: 11,
                baseline: 22,
                enabled: 0xff,
            };
            let mut stack = X87Stack::EMPTY;
            assert_eq!(
                begin_body_attachment_31868(&mut clock, mode, &mut stack),
                initialize
            );
            assert_eq!(
                clock,
                BodyClock {
                    enabled: u8::from(mode != 0),
                    now: old,
                    elapsed: 11,
                    baseline: 22
                }
            );
        }
    }
}

#[test]
fn attachment_preserves_raw_and_adjusted_rounding() {
    // The captured startup timestamp rounds the two stores independently.
    for (raw, adjusted, absolute) in [
        (1, 0xc2c6_0000, 0x3f80_0000),
        (99, 0xbf80_0000, 0x42c6_0000),
        (100, 0, 0x42c8_0000),
        (101, 0x3f80_0000, 0x42ca_0000),
        (491_334_865, 0x4dea_4963, 0x4dea_4967),
        (0x1d74_f6d6, 0x4deb_a7b4, 0x4deb_a7b7),
        (u32::MAX, 0x4f80_0000, 0x4f80_0000),
    ] {
        let mut clock = BodyClock::new();
        let mut state = state();
        state.elapsed = 0x437a_0000; // Command duration at owner +0x120.
        state.phase.duration = 123;
        state.phase.old_weight = 456;
        state.phase.new_weight = 789;
        let mut stack = X87Stack::EMPTY;
        let result = attach_body_clocks_318d9(
            &mut clock,
            &mut state,
            NonZeroU32::new(raw).unwrap(),
            &mut stack,
        );
        assert_eq!(result, adjusted);
        assert_eq!(
            clock,
            BodyClock {
                enabled: 1,
                now: adjusted,
                elapsed: adjusted,
                baseline: adjusted
            }
        );
        assert_eq!([state.phase.start, state.clock], [absolute; 2]);
        assert_eq!(state.elapsed, 0x437a_0000);
        assert_eq!(
            [
                state.phase.duration,
                state.phase.old_weight,
                state.phase.new_weight
            ],
            [123, 456, 789]
        );
    }
}

#[test]
fn tick_thresholds_and_seed_endpoints() {
    let mut clock = BodyClock {
        enabled: 1,
        now: 0x447a_0000,
        elapsed: 0,
        baseline: 17,
    };
    let mut state = state();
    state.clock = 0x447a_0000;
    state.elapsed = 0x437a_0000;
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        begin_physical_tick_bcf0(&mut clock, &mut state, 0x447a_2000, &mut stack),
        BodyTick::Rejected
    );
    assert_eq!(clock.now, 0x447a_0000);
    assert_eq!(clock.elapsed, 0x3f00_0000);
    assert_eq!(
        begin_physical_tick_bcf0(&mut clock, &mut state, 0x447a_4000, &mut stack),
        BodyTick::Ready
    );
    assert_eq!(clock.elapsed, ONE);
    assert!(physical_step_due_bcf0(&state, 0x447a_4000, &mut stack));
    assert!(!physical_step_due_bcf0(&state, 0x7fc1_2345, &mut stack));
    clock.enabled = 0;
    assert_eq!(
        begin_physical_tick_bcf0(&mut clock, &mut state, 0x447a_8000, &mut stack),
        BodyTick::TimingOnly
    );
    assert_eq!(
        [clock.now, clock.baseline, state.phase.start, state.clock],
        [0x447a_8000; 4]
    );
    assert_eq!(state.elapsed, 0x437a_0000);

    let mut devices = [
        TimelineClock {
            start_ms: 0x3f80_0000,
            end_ms: 0,
            inverse_ms: 11,
        },
        TimelineClock {
            start_ms: 0x8000_0000,
            end_ms: 0x3f80_0000,
            inverse_ms: 22,
        },
        TimelineClock {
            start_ms: 0x7fc1_2345,
            end_ms: 0x3f80_0000,
            inverse_ms: 33,
        },
        TimelineClock {
            start_ms: 0x3f80_0000,
            end_ms: 0x4000_0000,
            inverse_ms: 44,
        },
    ];
    seed_device_clocks_2dbd0(&mut devices, 0x4040_0000, &mut stack);
    for (i, device) in devices.iter().enumerate() {
        assert_eq!(device.inverse_ms, [11, 22, 33, 44][i]);
        if i < 3 {
            assert_eq!([device.start_ms, device.end_ms], [0x4040_0000; 2]);
        } else {
            assert_eq!([device.start_ms, device.end_ms], [0x3f80_0000, 0x4000_0000]);
        }
    }
}
