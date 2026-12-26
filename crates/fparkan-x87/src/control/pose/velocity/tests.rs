use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{convert::Infallible, path::PathBuf, process::Command};

mod direction_matrix;
mod fixed;

const REQUEST: usize = 384;
const RESPONSE: usize = 236;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn short(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + i * 4))
}

fn put_words(bytes: &mut Vec<u8>, words: &[u32]) {
    for value in words {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

fn put_fp(bytes: &mut Vec<u8>, stack: &X87Stack) {
    for value in [0x007f, stack.status, stack.tags, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(stack.st.as_flattened());
}

#[derive(Default)]
struct Provider {
    scalar: u32,
    observed: Option<(X87Stack, u32, [u32; 3], [u32; 3])>,
}

impl BodyVelocityHost for Provider {
    type Error = Infallible;

    fn scalar(
        &mut self,
        state: &BodyVelocityState,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<u32, Self::Error> {
        assert!(self.observed.is_none());
        self.observed = Some((*stack, *mxcsr, state.velocity, state.velocity_delta));
        Ok(self.scalar)
    }
}

fn evaluate(request: &[u8]) -> Vec<u8> {
    assert_eq!(request.len(), REQUEST);
    let mut state = BodyVelocityState {
        requested: words(request, 0),
        velocity: words(request, 12),
        velocity_delta: words(request, 24),
        current: words(request, 36),
        prior: words(request, 100),
        slope: words(request, 164),
        skip_velocity_ramp: request[296],
        slope_enabled: request[297],
        scene_enabled: request[298],
    };
    let profile = words(request, 176);
    let mut stack = X87Stack {
        status: short(request, 300),
        tags: short(request, 302),
        st: std::array::from_fn(|i| request[304 + 10 * i..314 + 10 * i].try_into().unwrap()),
    };
    let mut mxcsr = word(request, 292);
    let mut provider = Provider {
        scalar: word(request, 288),
        ..Provider::default()
    };
    update_body_velocity_153c0(
        &mut state,
        &profile,
        word(request, 284),
        request[299],
        &mut stack,
        &mut mxcsr,
        &mut provider,
    )
    .unwrap();
    let mut out = Vec::with_capacity(RESPONSE);
    put_words(&mut out, &state.velocity);
    put_words(&mut out, &state.velocity_delta);
    put_words(&mut out, &[mxcsr]);
    put_fp(&mut out, &stack);
    if let Some((stack, mxcsr, velocity, previous)) = provider.observed {
        put_words(&mut out, &[1, mxcsr]);
        put_fp(&mut out, &stack);
        put_words(&mut out, &velocity);
        put_words(&mut out, &previous);
    } else {
        out.resize(RESPONSE, 0);
    }
    assert_eq!(out.len(), RESPONSE);
    out
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let response = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&response);
    0
}

fn oracle_command() -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_BODY_VELOCITY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-body-velocity.exe")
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

fn float_word() -> BoxedStrategy<u32> {
    prop_oneof![
        3 => any::<u32>(),
        4 => any::<u32>().prop_map(|word| (word & 0x807f_ffff) | 0x3f00_0000),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3f00_0000, ONE, NEG_ONE, 0x4000_0000, 0x7f7f_ffff, 0xff7f_ffff,
            0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xffc5_4321, 0x7f81_2345,
        ]),
    ]
    .boxed()
}

fn packet(
    mut values: Vec<u32>,
    mode: u32,
    flags: [u8; 4],
    status: u16,
    occupied: bool,
    csr: u32,
) -> Vec<u8> {
    assert_eq!(values.len(), 74);
    values[44 + 21] = mode;
    values[73] = 0x1f80 | (csr & 0x603f) | if csr & 0x8000 != 0 { 0x8000 } else { 0 };
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    put_words(&mut bytes, &values);
    bytes.extend_from_slice(&flags);
    let mut stack = X87Stack::EMPTY;
    if occupied {
        stack.tags = 0x3fff;
        stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
    }
    stack.status = (if occupied { 0x3800 } else { 0 }) | (status & 0x473f);
    bytes.extend_from_slice(&stack.status.to_le_bytes());
    bytes.extend_from_slice(&stack.tags.to_le_bytes());
    bytes.extend_from_slice(stack.st.as_flattened());
    assert_eq!(bytes.len(), REQUEST);
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

#[test]
#[ignore = "requires the 32-bit control-body-velocity.exe and GOG DLLs"]
fn body_velocity_generated_matches_original() {
    let strategy = (
        proptest::collection::vec(float_word(), 74),
        proptest::sample::select(vec![0, 1, 2, 3, 4, u32::MAX]),
        (
            proptest::sample::select(vec![0, 1, 0x80, 0xff]),
            proptest::sample::select(vec![0, 1, 0x80, 0xff]),
            proptest::sample::select(vec![0, 1, 0x80, 0xff]),
            proptest::sample::select(vec![0, 1, 0x80, 0xff]),
        ),
        (any::<u16>(), any::<bool>(), any::<u32>()),
    );
    for seed in [property::seed(0x153c0), property::seed(0x153c1)] {
        property::compare(
            "Control.dll RVA 0x153c0",
            seed,
            1024,
            strategy.clone(),
            |(values, mode, (disabled, slope, scene, bypass), (status, occupied, csr))| {
                packet(
                    values,
                    mode,
                    [disabled, slope, scene, bypass],
                    status,
                    occupied,
                    csr,
                )
            },
            original,
            run,
        );
    }
}

#[test]
#[ignore = "requires the 32-bit control-body-velocity.exe and GOG DLLs"]
fn slope_thresholds_match_original() {
    let (_, base) = fixed::vectors()
        .find(|(name, _)| *name == "slope-active")
        .unwrap();
    let slope_z = prop_oneof![
        4 => proptest::sample::select(vec![
            0x3f0a_513f_u32, 0x3f0a_5140, 0x3f0a_5141,
            0x3f3f_ffff, 0x3f40_0000, 0x3f40_0001,
            0x3f45_289f, 0x3f45_28a0, 0x3f45_28a1,
        ]),
        5 => 0x3f0a_5140_u32..=0x3f45_28a0,
    ];
    for seed in [property::seed(0x15725), property::seed(0x15733)] {
        property::compare(
            "Control.dll RVA 0x153c0 slope thresholds",
            seed,
            1024,
            slope_z.clone(),
            |z| {
                let mut input = base.clone();
                input[43 * 4..44 * 4].copy_from_slice(&z.to_le_bytes());
                // The larger time lets the new target determine the output near the thresholds.
                input[71 * 4..72 * 4].copy_from_slice(&0x3f80_0000_u32.to_le_bytes());
                input[REQUEST..].fill(0);
                input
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
#[ignore = "requires FPARKAN_CONTROL_BODY_VELOCITY_LIVE_REPLAY from a local CDB capture"]
fn body_velocity_replays_observed_velocity_and_fp() {
    let path = std::env::var_os("FPARKAN_CONTROL_BODY_VELOCITY_LIVE_REPLAY")
        .expect("path to the body velocity replay");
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
        assert_eq!(observed.len(), 34, "{label}");
        let actual = evaluate(&request);
        assert_eq!(&actual[..34], &observed, "{label}");
        rows += 1;
    }
    assert_ne!(rows, 0, "empty body velocity replay");
}
