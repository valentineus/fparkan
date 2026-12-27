use super::*;
use crate::control::{owner_init::phase_event::phase_event_7830_15, pose::clock::BodyClock};
use crate::{oracle, property};
use proptest::{
    array::{uniform16, uniform2, uniform3, uniform4},
    prelude::*,
};
use std::{cell::Cell, path::PathBuf, process::Command};

const REQUEST: usize = 464;
const RESPONSE: usize = 312;
const LEGACY_RESPONSE: usize = 304;
const ONE: u32 = 0x3f80_0000;
const QUARTER: u32 = 0x3e80_0000;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn short(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + i * 4))
}

fn put_words(bytes: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Event {
    kind: u32,
    alpha: u32,
    weight: u32,
    cell: u32,
    mxcsr: u32,
    status: u16,
    tags: u16,
}

struct Host {
    options: u32,
    pivot: [u32; 3],
    flags: u32,
    divisor: u32,
    rate: u32,
    phase: u32,
    submitted: [u32; 16],
    events: Vec<Event>,
    steps: Vec<u32>,
    fail: Option<u32>,
}

impl Host {
    fn event(
        &mut self,
        kind: u32,
        alpha: u32,
        weight: u32,
        stack: &X87Stack,
        mxcsr: u32,
        cell: u32,
    ) {
        self.steps.push(kind);
        self.events.push(Event {
            kind,
            alpha,
            weight,
            cell,
            mxcsr,
            status: stack.status,
            tags: stack.tags,
        });
    }

    fn check(&self, kind: u32) -> Result<(), u32> {
        if self.fail == Some(kind) {
            Err(kind)
        } else {
            Ok(())
        }
    }
}

impl PosePhaseHost for Host {
    type Error = u32;

    fn update_mesh_sample(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error> {
        assert_ne!(self.options & 1, 0);
        self.event(1, alpha, weight, stack, *mxcsr, *cell);
        self.check(1)
    }

    fn query_pivot(
        &mut self,
        pivot: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error> {
        assert_eq!(*pivot, [0; 3]);
        self.event(2, 0, 0, stack, *mxcsr, *cell);
        self.check(2)?;
        *pivot = self.pivot;
        Ok(())
    }

    fn submit_scene(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error> {
        assert_eq!(selector, 2);
        self.event(3, 0, 0, stack, *mxcsr, *cell);
        self.check(3)?;
        self.submitted = *matrix;
        Ok(())
    }

    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, Self::Error> {
        assert_eq!(self.steps.last(), Some(&3));
        self.steps.push(4);
        self.check(4)?;
        if self.options & 6 != 6 {
            return Ok(None);
        }
        Ok(Some(PhaseDevice {
            flags: self.flags,
            divisor: self.divisor,
            rate: &mut self.rate,
            phase: &mut self.phase,
        }))
    }
}

fn decode(request: &[u8]) -> (OwnerPhaseState, Host, X87Stack, u32, u32, u32) {
    assert_eq!(request.len(), REQUEST);
    assert!(word(request, 40) < 4);
    let state = OwnerPhaseState {
        mesh_attached: word(request, 20) & 1 != 0,
        start: word(request, 4),
        duration: word(request, 8),
        old_weight: word(request, 12),
        new_weight: word(request, 16),
        phase_enabled: word(request, 24) as u8,
        phase_blocked: word(request, 28) as u8,
        phase_base: word(request, 52),
        phase_scale: word(request, 56),
        last_offset: words(request, 60),
        cached_delta: words(request, 72),
        pose: PoseInterpolationState {
            flags: word(request, 84),
            relative: words(request, 188),
            previous: words(request, 204),
            current: words(request, 220),
            prior: words(request, 236),
            base: words(request, 300),
            published: words(request, 364),
            old_pivot: words(request, 428),
            new_pivot: words(request, 440),
        },
    };
    let host = Host {
        options: word(request, 20),
        pivot: words(request, 452),
        flags: word(request, 32),
        divisor: word(request, 36),
        rate: word(request, 44),
        phase: word(request, 48),
        submitted: [0; 16],
        events: Vec::new(),
        steps: Vec::new(),
        fail: None,
    };
    let stack = X87Stack {
        status: short(request, 104),
        tags: short(request, 106),
        st: std::array::from_fn(|i| request[108 + 10 * i..118 + 10 * i].try_into().unwrap()),
    };
    (
        state,
        host,
        stack,
        word(request, 100),
        word(request, 96),
        word(request, 0),
    )
}

fn evaluate(request: &[u8]) -> [u8; RESPONSE] {
    let (mut state, mut host, mut stack, mut mxcsr, mut cell, clock) = decode(request);
    let before = state;
    // Fixture identities are resolved only at the EAX boundary. The native
    // oracle checks the corresponding real scene and row-table addresses.
    let scene = if host.options & 2 != 0 {
        0x6100_0000
    } else {
        0
    };
    let rows = 0x6200_00c3;
    let resolve = |eax| match eax {
        PhaseEax::OwnerScene => scene,
        PhaseEax::DeviceRows { al } => (rows & 0xffff_ff00) | u32::from(al),
    };
    let outcome = if host.options & 8 != 0 {
        let world_ms = if host.options & 16 != 0 { 2 } else { 0 };
        assert!(if world_ms == 2 {
            matches!(clock, 0x3fc0_0000 | 0x4020_0000)
        } else {
            matches!(clock, 0x3e80_0000 | 0x3e80_0001 | 0x8000_0000)
        });
        let mut body_clock = BodyClock {
            now: clock,
            enabled: 1,
            ..BodyClock::new()
        };
        let outcome = Cell::new(None);
        let eax = phase_event_7830_15::<u32>(
            5,
            &mut body_clock,
            &mut stack,
            |_, _| Ok(world_ms),
            |_, captured, stack| {
                let result = update_owner_phase_59a0_eax(
                    &mut state, captured, stack, &mut mxcsr, &mut cell, &mut host,
                )?;
                outcome.set(Some(result));
                Ok(resolve(result))
            },
        )
        .unwrap();
        let outcome = outcome
            .get()
            .expect("the confirmed kind-5 call reaches +0x59a0");
        assert_eq!(eax, resolve(outcome));
        outcome
    } else {
        update_owner_phase_59a0_eax(
            &mut state, clock, &mut stack, &mut mxcsr, &mut cell, &mut host,
        )
        .unwrap()
    };
    assert_eq!(
        state,
        OwnerPhaseState {
            pose: PoseInterpolationState {
                published: state.pose.published,
                ..before.pose
            },
            ..before
        }
    );
    assert_eq!(host.submitted, state.pose.published);
    let mut result = Vec::with_capacity(RESPONSE);
    put_words(&mut result, &state.pose.published);
    put_words(&mut result, &host.submitted);
    put_words(&mut result, &[host.rate, host.phase, cell, mxcsr]);
    for value in [0x007f, stack.status, stack.tags, host.events.len() as u16] {
        result.extend_from_slice(&value.to_le_bytes());
    }
    result.extend_from_slice(stack.st.as_flattened());
    for event in &host.events {
        put_words(
            &mut result,
            &[
                event.kind,
                event.alpha,
                event.weight,
                event.cell,
                event.mxcsr,
            ],
        );
        result.extend_from_slice(&event.status.to_le_bytes());
        result.extend_from_slice(&event.tags.to_le_bytes());
    }
    assert!(host.events.len() <= 3);
    result.resize(LEGACY_RESPONSE, 0);
    match outcome {
        PhaseEax::OwnerScene => put_words(&mut result, &[0, 0]),
        PhaseEax::DeviceRows { al } => put_words(&mut result, &[1, u32::from(al)]),
    }
    result.try_into().unwrap()
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let response = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&response);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_POSE_TRANSITION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-transition-world.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn fixed(case: usize) -> Vec<u8> {
    let (clock, duration, options, enabled, blocked, device_flags, flags) = match case {
        0 => (0xbf80_0000, ONE, 7, 0, 0, 0, 0),
        1 => (0x8000_0000, ONE, 7, 1, 0, 0, 0x10000),
        2 => (QUARTER - 1, ONE, 7, 1, 0, 0, 0),
        3 => (QUARTER, ONE, 7, 1, 0, 0x0400_0000, 0),
        4 => (QUARTER + 1, ONE, 7, 1, 1, 0, 0x10000),
        5 => (0x4000_0000, ONE, 7, 0, 0, 0, 0x10000),
        6 => (0, 0, 7, 1, 0, 0, 0),
        7 => (QUARTER, ONE, 6, 0, 0, 0, 0x10000),
        8 => (QUARTER, ONE, 3, 1, 0, 0, 0),
        9 => (QUARTER, ONE, 5, 1, 0, 0, 0),
        _ => panic!("unknown fixed case"),
    };
    let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
    put_words(
        &mut packet,
        &[
            clock,
            0,
            duration,
            0x3e00_0000,
            0x3f40_0000,
            options,
            enabled,
            blocked,
            device_flags,
            0x4000_0000,
            3,
            0x7fc1_2345,
            0x7fc3_4567,
            0x40a0_0000,
            0x4000_0000,
            QUARTER,
            0x3e00_0000,
            0x3f00_0000,
            0x3fc0_0000,
            0xbf80_0000,
            0x4080_0000,
            flags,
            0,
            0,
            ONE,
            0x1f80,
        ],
    );
    packet.extend_from_slice(&0_u16.to_le_bytes());
    packet.extend_from_slice(&0xffff_u16.to_le_bytes());
    packet.extend_from_slice(&[0; 80]);
    let q = [ONE, 0, 0, 0];
    let rotation = [0x3f35_04f3, 0, 0, 0x3f35_04f3];
    let matrix = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];
    let mut prior = matrix;
    [prior[3], prior[7], prior[11]] = [0x4000_0000, ONE, 0x4080_0000];
    put_words(&mut packet, &rotation);
    put_words(&mut packet, &q);
    put_words(&mut packet, &rotation);
    put_words(&mut packet, &prior);
    put_words(&mut packet, &matrix);
    put_words(&mut packet, &[0x7fc0_def1; 16]);
    put_words(&mut packet, &[ONE, 0, QUARTER, 0, ONE, 0, QUARTER, 0, ONE]);
    assert_eq!(packet.len(), REQUEST);
    packet.resize(REQUEST + RESPONSE, 0);
    packet
}

fn unhex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn owner_phase_matches_native_vectors() {
    for (case, expected) in FIXED_RESPONSES.iter().enumerate() {
        let request = fixed(case);
        let actual = evaluate(&request[..REQUEST]);
        assert_eq!(&actual[..LEGACY_RESPONSE], unhex(expected), "case {case}");
        // Native EAX was checked against the fixture's scene or row-table
        // address before normalization. Case 4 retains AL=1.
        let (kind, al) = match case {
            4 => (1, 1),
            0..=7 => (1, 0),
            _ => (0, 0),
        };
        assert_eq!(
            (word(&actual, 304), word(&actual, 308)),
            (kind, al),
            "case {case}"
        );
    }
}

#[test]
#[ignore = "requires the 32-bit control-pose-transition-world.exe and GOG DLLs"]
fn composed_phase_event_matches_original() {
    let inputs: Vec<_> = [
        (0x3e80_0000_u32, false),
        (0x3e80_0001, false),
        (0x8000_0000, false),
        (0x3fc0_0000, true),
        (0x4020_0000, true),
    ]
    .into_iter()
    .map(|(clock, tick_two)| {
        let mut input = fixed(3);
        input[..4].copy_from_slice(&clock.to_le_bytes());
        let options = word(&input, 20) | 8 | if tick_two { 16 } else { 0 };
        input[20..24].copy_from_slice(&options.to_le_bytes());
        input
    })
    .collect();
    let expected = original(&inputs);
    for (mut input, (_, result)) in inputs.into_iter().zip(expected) {
        run(&mut input);
        assert_eq!(input, result);
    }
}

#[test]
fn host_errors_stop_at_the_failing_boundary() {
    for fail in 1..=4 {
        let packet = fixed(0);
        let (mut state, mut host, mut stack, mut csr, mut cell, clock) = decode(&packet[..REQUEST]);
        let before = state;
        host.fail = Some(fail);
        assert_eq!(
            update_owner_phase_59a0(&mut state, clock, &mut stack, &mut csr, &mut cell, &mut host),
            Err(fail),
        );
        assert_eq!(host.steps, (1..=fail).collect::<Vec<_>>());
        if fail <= 2 {
            assert_eq!(state.pose.published, before.pose.published);
        }
        if fail < 4 {
            assert_eq!(host.submitted, [0; 16]);
        }
        assert_eq!((host.rate, host.phase), (0x7fc1_2345, 0x7fc3_4567));
    }
}

fn word_strategy() -> BoxedStrategy<u32> {
    prop_oneof![
        3 => any::<u32>(),
        3 => any::<u32>().prop_map(|n| (n & 0x807f_ffff) | 0x3f00_0000),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            QUARTER - 1, QUARTER, QUARTER + 1, 0x3f7f_ffff, ONE, ONE + 1,
            0x7f7f_ffff, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345,
            0xffc5_4321, 0x7f81_2345, 0xff81_2345,
        ]),
    ]
    .boxed()
}

#[test]
#[ignore = "requires the 32-bit control-pose-transition-world.exe and GOG DLLs"]
fn owner_phase_generated_matches_original() {
    let strategy = || {
        (
            (
                word_strategy(),
                word_strategy(),
                word_strategy(),
                any::<bool>(),
            ),
            (
                word_strategy(),
                word_strategy(),
                word_strategy(),
                word_strategy(),
            ),
            (0_u32..8, any::<u8>(), any::<u8>(), any::<u32>(), 0_u32..4),
            (any::<u32>(), any::<bool>(), any::<u32>(), any::<u32>()),
            uniform3(uniform4(word_strategy()).boxed()).boxed(),
            uniform3(uniform16(word_strategy()).boxed()).boxed(),
            uniform3(uniform3(word_strategy()).boxed()).boxed(),
            uniform2(uniform3(word_strategy()).boxed()).boxed(),
            uniform3(word_strategy()),
            (any::<bool>(), any::<u16>(), any::<bool>()),
        )
    };
    for seed in [property::seed(0x59a0), property::seed(0x59a1)] {
        property::compare(
            "Control.dll RVA 0x59a0",
            seed,
            1024,
            strategy(),
            |(
                (clock, start, duration, timed),
                (old_weight, new_weight, old_rate, old_phase),
                (options, enabled, blocked, device_flags, selector),
                (flags, direct, cell, csr),
                quats,
                matrices,
                pivots,
                owner_pivots,
                [phase_base, phase_scale, divisor],
                (flush, flags16, occupied),
            )| {
                let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
                let flags = (flags & !0x10000) | if direct { 0x10000 } else { 0 };
                let (clock, start, duration) = if timed {
                    (clock, 0, ONE)
                } else {
                    (clock, start, duration)
                };
                put_words(
                    &mut packet,
                    &[
                        clock,
                        start,
                        duration,
                        old_weight,
                        new_weight,
                        options,
                        u32::from(enabled),
                        u32::from(blocked),
                        device_flags,
                        divisor,
                        selector,
                        old_rate,
                        old_phase,
                        phase_base,
                        phase_scale,
                    ],
                );
                put_words(&mut packet, &pivots[0]);
                put_words(&mut packet, &pivots[1]);
                let mxcsr = 0x1f80 | (csr & 0x3f) | if flush { 0x8000 } else { 0 };
                put_words(&mut packet, &[flags, 0, 0, cell, mxcsr]);
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.tags = 0x3fff;
                    stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
                }
                stack.status = (if occupied { 0x3800 } else { 0 }) | (flags16 & 0x473f);
                packet.extend_from_slice(&stack.status.to_le_bytes());
                packet.extend_from_slice(&stack.tags.to_le_bytes());
                packet.extend_from_slice(stack.st.as_flattened());
                for quat in quats {
                    put_words(&mut packet, &quat);
                }
                for matrix in matrices {
                    put_words(&mut packet, &matrix);
                }
                for pivot in owner_pivots {
                    put_words(&mut packet, &pivot);
                }
                put_words(&mut packet, &pivots[2]);
                assert_eq!(packet.len(), REQUEST);
                packet.resize(REQUEST + RESPONSE, 0);
                packet
            },
            original,
            run,
        );
    }
}

const FIXED_RESPONSES: [&str; 10] = [
    // negative
    concat!(
        "0000803f0000000000000000000020bf000000000000803f00000000000000be",
        "00000000000000000000803f0000483f0000000000000000000000000000803f",
        "0000803f0000000000000000000020bf000000000000803f00000000000000be",
        "00000000000000000000803f0000483f0000000000000000000000000000803f",
        "0000e0bf6745c37f0000b53f801f00007f002000ffff03000000000000000000",
        "00000000000000000080fd3f0000000000000000000000000000000000000000",
        "00000000000000000080000000000000000000000000000000000090ffbf0000",
        "0000000000e0ffbf01000000000000000000003e0000803f801f00000000ffff",
        "0200000000000000000000000000b53f801f00002000ffff0300000000000000",
        "000000000000b53f801f00002000ffff",
    ),
    // signed-zero
    concat!(
        "0000803f000000000000000000000000000000000000803f0000000000000000",
        "00000000000000000000803f000000000000000000000000000000000000803f",
        "0000803f000000000000000000000000000000000000803f0000000000000000",
        "00000000000000000000803f000000000000000000000000000000000000803f",
        "0000e0bf000040400000b53f801f00007f002000ffff02000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "00000000000000000080000000000000000000000000000000000090ffbf0000",
        "0000000000c0004001000000000000800000003e0000803f801f00000000ffff",
        "0300000000000000000000000000b53f801f00002000ffff0000000000000000",
        "00000000000000000000000000000000",
    ),
    // quarter-previous
    concat!(
        "f708353fd10035bf0000000049ef923ed100353ff708353f00000000536331bf",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "f708353fd10035bf0000000049ef923ed100353ff708353f00000000536331bf",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "0000a0bf000060400000b53fa01f00007f002000ffff03000000000000000000",
        "000000000000006f84ecfc3f000000000000000000000000000000bae9c3fb3f",
        "000000000000000000800000000000bae9c3fd3f00000000000000e0febf0000",
        "0000000000e0004001000000ffff7f3effff3f3f0000803f801f00002000ffff",
        "0200000000000000000000000000b53fa01f00002000ffff0300000000000000",
        "000000000000b53fa01f00002000ffff",
    ),
    // quarter
    concat!(
        "f708353fd10035bf000000004cef923ed100353ff708353f00000000536331bf",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "f708353fd10035bf000000004cef923ed100353ff708353f00000000536331bf",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "0000a03f000060400000b53fa01f00007f002000ffff03000000000000000000",
        "000000000000006f84ecfc3f000000000000000000000000000000bae9c3fb3f",
        "000000000000000000800000000000bae9c3fd3f00000000000000e0febf0000",
        "0000000000e00040010000000000803e0000403f0000803f801f00000040ffff",
        "0200000000000000000000000000b53fa01f00002000ffff0300000000000000",
        "000000000000b53fa01f00002000ffff",
    ),
    // quarter-next
    concat!(
        "f608353fd30035bf000000000100003fd300353ff608353f000000000100803e",
        "00000000000000000000803f0100803f0000000000000000000000000000803f",
        "f608353fd30035bf000000000100003fd300353ff608353f000000000100803e",
        "00000000000000000000803f0100803f0000000000000000000000000000803f",
        "0000a0bf6745c37f0000b53fa01f00007f002000ffff02000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000000000000000800000000000bce9c3fd3f00000000000000e0febf0000",
        "0000000000a0ffbf010000000100803e0000403f0000803f801f00000001ffff",
        "0300000000000000000000000000b53fa01f00002000ffff0000000000000000",
        "00000000000000000000000000000000",
    ),
    // above-one
    concat!(
        "fff17fbfe0f9dfb90000000000000040e0f9df39fff17fbf000000000000803f",
        "00000000000000000000803f000080400000000000000000000000000000803f",
        "fff17fbfe0f9dfb90000000000000040e0f9df39fff17fbf000000000000803f",
        "00000000000000000000803f000080400000000000000000000000000000803f",
        "0000803e6745c37f0000b53fa01f00007f002000ffff02000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "00000000000000000080000000000000f9fffe3f0000000000000080fcbf0000",
        "000000000080fd3f010000000000803f0000403f0000803f801f00000001ffff",
        "0300000000000000000000000000b53fa01f00002000ffff0000000000000000",
        "00000000000000000000000000000000",
    ),
    // zero-duration
    concat!(
        "fff17fbfe0f9dfb900000000c0fa3f3fe0f9df39fff17fbf00000000000028b9",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "fff17fbfe0f9dfb900000000c0fa3f3fe0f9df39fff17fbf00000000000028b9",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "0000803e0000a0400000b53fa01f00007f002100ffff03000000000000000000",
        "000000000000000000e0f03f00000000000000000000000000000000f9fffc3f",
        "00000000000000000080000000000000f9fffe3f0000000000000080fcbf0000",
        "0000000000a00140010000000000803f0000403f0000803f801f00000101ffff",
        "0200000000000000000000000000b53fa01f00002100ffff0300000000000000",
        "000000000000b53fa01f00002100ffff",
    ),
    // no-mesh
    concat!(
        "f708353fd10035bf000000000000003fd100353ff708353f000000000000803e",
        "00000000000000000000803f0000803f0000000000000000000000000000803f",
        "f708353fd10035bf000000000000003fd100353ff708353f000000000000803e",
        "00000000000000000000803f0000803f0000000000000000000000000000803f",
        "0000a0bf6745c37f0000b53fa01f00007f002000ffff01000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "000000000000000000800000000000bae9c3fd3f00000000000000e0febf0000",
        "0000000000a0ffbf0300000000000000000000000000b53fa01f00002000ffff",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "00000000000000000000000000000000",
    ),
    // no-device
    concat!(
        "f708353fd10035bf000000004cef923ed100353ff708353f00000000536331bf",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "f708353fd10035bf000000004cef923ed100353ff708353f00000000536331bf",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "4523c17f6745c37f0000b53fa01f00007f002000ffff03000000000000000000",
        "000000000000006f84ecfc3f000000000000000000000000000000bae9c3fb3f",
        "000000000000000000800000000000bae9c3fd3f000000000000000000800000",
        "0000000000f0fe3f010000000000803e0000403f0000803f801f00000040ffff",
        "0200000000000000000000000000b53fa01f00002000ffff0300000000000000",
        "000000000000b53fa01f00002000ffff",
    ),
    // no-link
    concat!(
        "f708353fd10035bf000000004cef923ed100353ff708353f00000000536331bf",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "f708353fd10035bf000000004cef923ed100353ff708353f00000000536331bf",
        "00000000000000000000803f0000703f0000000000000000000000000000803f",
        "4523c17f6745c37f0000b53fa01f00007f002000ffff03000000000000000000",
        "000000000000006f84ecfc3f000000000000000000000000000000bae9c3fb3f",
        "000000000000000000800000000000bae9c3fd3f000000000000000000800000",
        "0000000000f0fe3f010000000000803e0000403f0000803f801f00000040ffff",
        "0200000000000000000000000000b53fa01f00002000ffff0300000000000000",
        "000000000000b53fa01f00002000ffff",
    ),
];
