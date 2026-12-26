use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

mod fixed;

const REQUEST: usize = 828;
const RESPONSE: usize = 592;
const BODY: usize = 109;
const COMMAND: usize = 436;
const BASE: usize = 472;
const ACTIVE: usize = 580;
const ENV: usize = 716;
const OUT_ENV: usize = 480;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn short(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + 4 * i))
}

fn put_words(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (i, value) in values.iter().enumerate() {
        bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn body_words<const N: usize>(body: &[u32; BODY], at: usize) -> [u32; N] {
    std::array::from_fn(|i| body[at / 4 + i])
}

fn read_state(body: &[u32; BODY]) -> BodyRotationState {
    let v = |at: usize| [body[at / 4], body[at / 4 + 1], body[at / 4 + 2]];
    BodyRotationState {
        requested: v(0x08),
        velocity: v(0x14),
        angular_input: v(0x20),
        phase: v(0x2c),
        yaw_phase: body[0x38 / 4],
        yaw_step: body[0x3c / 4],
        target_angles: v(0x40),
        rotation: body_words(body, 0x58),
        terrain_angles: v(0x68),
        previous_auxiliary: body_words(body, 0x80),
        auxiliary: body_words(body, 0x90),
        auxiliary_angles: v(0xa0),
        current: body_words(body, 0xb0),
        prior: body_words(body, 0xf0),
        velocity_delta: v(0x170),
        angle_cache: v(0x17c),
        angle_delta: v(0x188),
        device_group_20_ratio: body[0x1a0 / 4],
        device_group_40_ratio: body[0x1a4 / 4],
        use_velocity_scale: body[0x1a8 / 4] as u8,
        phase_drive: (body[0x1a8 / 4] >> 8) as u8,
    }
}

fn write_state(body: &mut [u32; BODY], state: &BodyRotationState) {
    for (at, values) in [
        (0x08, state.requested.as_slice()),
        (0x14, state.velocity.as_slice()),
        (0x20, state.angular_input.as_slice()),
        (0x2c, state.phase.as_slice()),
        (0x40, state.target_angles.as_slice()),
        (0x58, state.rotation.as_slice()),
        (0x68, state.terrain_angles.as_slice()),
        (0x80, state.previous_auxiliary.as_slice()),
        (0x90, state.auxiliary.as_slice()),
        (0xa0, state.auxiliary_angles.as_slice()),
        (0xb0, state.current.as_slice()),
        (0xf0, state.prior.as_slice()),
        (0x170, state.velocity_delta.as_slice()),
        (0x17c, state.angle_cache.as_slice()),
        (0x188, state.angle_delta.as_slice()),
    ] {
        body[at / 4..at / 4 + values.len()].copy_from_slice(values);
    }
    body[0x38 / 4] = state.yaw_phase;
    body[0x3c / 4] = state.yaw_step;
    body[0x1a0 / 4] = state.device_group_20_ratio;
    body[0x1a4 / 4] = state.device_group_40_ratio;
    body[0x1a8 / 4] = (body[0x1a8 / 4] & 0xffff_0000)
        | u32::from(state.use_velocity_scale)
        | (u32::from(state.phase_drive) << 8);
}

fn evaluate(request: &[u8]) -> Vec<u8> {
    assert_eq!(request.len(), REQUEST);
    assert_eq!(word(request, 688), 0x14780);
    assert_eq!(short(request, ENV), 0x007f);
    let mut body = words(request, 0);
    let mut state = read_state(&body);
    let commands = BodyRotationCommands {
        flags: word(request, COMMAND + 4),
        selectors: word(request, COMMAND + 8),
    };
    let base = words(request, BASE);
    let active = words(request, ACTIVE);
    let flags = word(request, 696);
    let mut mxcsr = word(request, 708);
    let cell = word(request, 712);
    let mut errno = word(request, 824);
    let mut stack = X87Stack {
        status: short(request, ENV + 4),
        tags: short(request, ENV + 8),
        st: std::array::from_fn(|i| {
            request[ENV + 28 + 10 * i..ENV + 38 + 10 * i]
                .try_into()
                .unwrap()
        }),
    };
    update_body_rotation_14780(
        &mut state,
        commands,
        &base,
        &active,
        word(request, 692),
        flags as u8,
        word(request, 704) as u8,
        flags & 0x1_0000 != 0 && (flags >> 8) & 15 == 12,
        &mut stack,
        &mut mxcsr,
        &mut errno,
    );
    write_state(&mut body, &state);
    let mut out = vec![0; RESPONSE];
    put_words(&mut out, 0, &body);
    out[COMMAND..COMMAND + 36].copy_from_slice(&request[COMMAND..COMMAND + 36]);
    put_words(&mut out, 472, &[mxcsr, cell]);
    for (at, value) in [(0, 0x007f), (4, stack.status), (8, stack.tags)] {
        out[OUT_ENV + at..OUT_ENV + at + 2].copy_from_slice(&value.to_le_bytes());
    }
    out[OUT_ENV + 28..OUT_ENV + 108].copy_from_slice(stack.st.as_flattened());
    put_words(&mut out, 588, &[errno]);
    out
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let response = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&response);
    0
}

fn oracle_command() -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_BODY_ROTATION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-body-rotation.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    command
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the 32-bit control-body-rotation.exe and GOG DLLs"]
fn vector_constructor_preserves_all_three_words() {
    property::compare(
        "Control.dll RVA 0x3600",
        property::seed(0x3600),
        512,
        proptest::array::uniform3(float_word()),
        |input| {
            let mut packet = vec![0; 32];
            put_words(&mut packet, 0, &input);
            packet
        },
        |inputs| {
            let mut command = oracle_command();
            command.arg("--vector");
            oracle::standalone_results(command, 12, 20, inputs)
        },
        |packet| {
            let [x, y, z] = words(packet, 0);
            let [a, b, c] = vector_3600(x, y, z);
            put_words(packet, 12, &[0x0123_4567, a, b, c, 0x89ab_cdef]);
            0
        },
    );
}

fn float_word() -> BoxedStrategy<u32> {
    prop_oneof![
        4 => any::<u32>().prop_map(|bits| (bits & 0x807f_ffff) | 0x3f00_0000),
        2 => any::<u32>(),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x3f00_0000, 0xbf00_0000,
            0x3f80_0000, 0xbf80_0000, 0x4000_0000, 0x7f80_0000,
            0xff80_0000, 0x7fc0_00b1, 0x7f80_00b1, 0xffc1_2345,
        ]),
    ]
    .boxed()
}

fn packet(
    body_values: Vec<u32>,
    base: Vec<u32>,
    active: Vec<u32>,
    selectors: [u8; 3],
    flags: u32,
    mode: (u8, u8, u8, bool, bool),
    dt: u32,
    env: (u16, bool, u32, u32),
) -> Vec<u8> {
    let mut out = vec![0; REQUEST + RESPONSE];
    assert_eq!(body_values.len(), BODY);
    put_words(&mut out, 0, &body_values);
    let (scale, phase, owner, aligned, bypass) = mode;
    let packed_mode =
        (word(&out, 0x1a8) & 0xffff_0000) | u32::from(scale) | (u32::from(phase) << 8);
    put_words(&mut out, 0x1a8, &[packed_mode]);
    put_words(
        &mut out,
        COMMAND + 4,
        &[
            flags,
            u32::from_le_bytes([selectors[0], selectors[1], selectors[2], 0]),
        ],
    );
    put_words(&mut out, BASE, &base);
    put_words(&mut out, ACTIVE, &active);
    let alignment = (if aligned { 0x1_0c00 } else { 0 }) | u32::from(bypass);
    put_words(
        &mut out,
        688,
        &[0x14780, dt, alignment, 0, u32::from(owner)],
    );
    let (status, occupied, csr, errno) = env;
    put_words(&mut out, 708, &[0x1f80 | (csr & 0xe03f), 0]);
    out[ENV..ENV + 2].copy_from_slice(&0x007f_u16.to_le_bytes());
    let status = (status & 0x473f) | if occupied { 0x3800 } else { 0 };
    out[ENV + 4..ENV + 6].copy_from_slice(&status.to_le_bytes());
    let tags = if occupied { 0x3fff_u16 } else { 0xffff };
    out[ENV + 8..ENV + 10].copy_from_slice(&tags.to_le_bytes());
    if occupied {
        out[ENV + 35..ENV + 38].copy_from_slice(&[0x80, 0xff, 0x3f]);
    }
    put_words(&mut out, 824, &[errno]);
    out
}

#[test]
#[ignore = "requires the 32-bit control-body-rotation.exe and GOG DLLs"]
fn body_rotation_generated_matches_original() {
    let strategy = (
        proptest::collection::vec(float_word(), BODY),
        proptest::collection::vec(float_word(), 27),
        proptest::collection::vec(float_word(), 27),
        proptest::array::uniform3(
            (
                proptest::sample::select(vec![0_u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 127]),
                any::<bool>(),
            )
                .prop_map(|(code, negative)| code | if negative { 0x80 } else { 0 }),
        ),
        prop_oneof![
            3 => any::<u32>(),
            2 => proptest::sample::select(vec![0_u32, 0x50, 0xa0, 0xf0]),
        ],
        (
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
        ),
        float_word(),
        (any::<u16>(), any::<bool>(), any::<u32>(), any::<u32>()),
    );
    for seed in [property::seed(0x14780), property::seed(0x14781)] {
        property::compare(
            "Control.dll RVA 0x14780",
            seed,
            1024,
            strategy.clone(),
            |(
                body,
                base,
                active,
                selectors,
                flags,
                (scale, phase, owner, aligned, bypass),
                dt,
                env,
            )| {
                packet(
                    body,
                    base,
                    active,
                    selectors,
                    flags,
                    (scale as u8, phase as u8, owner as u8, aligned, bypass),
                    dt,
                    env,
                )
            },
            original,
            run,
        );
    }
}

fn unhex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
#[ignore = "requires FPARKAN_CONTROL_BODY_ROTATION_LIVE_REPLAY from a local CDB capture"]
fn body_rotation_replays_observed_state() {
    let path = std::env::var_os("FPARKAN_CONTROL_BODY_ROTATION_LIVE_REPLAY")
        .expect("path to the body rotation replay");
    let content = std::fs::read_to_string(path).unwrap();
    let mut rows = 0;
    for line in content
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let mut columns = line.split('\t');
        let label = columns.next().unwrap();
        let request = unhex(columns.next().unwrap());
        let observed = unhex(columns.next().unwrap());
        assert!(columns.next().is_none(), "{label}: unexpected extra column");
        assert_eq!(observed.len(), 486, "{label}");
        let actual = evaluate(&request);
        let mut projection = actual[..480].to_vec();
        for offset in [0, 4, 8] {
            projection.extend_from_slice(&actual[OUT_ENV + offset..OUT_ENV + offset + 2]);
        }
        assert_eq!(projection, observed, "{label}");
        rows += 1;
    }
    assert_ne!(rows, 0, "empty body rotation replay");
}
