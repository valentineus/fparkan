use super::*;
use crate::control::pose::{transition::PhaseDevice, velocity::BodyVelocityState};
use std::{cell::Cell, rc::Rc};

const REQUEST: usize = 2036;
const RESPONSE: usize = 2920;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
const QUARTER: u32 = 0x3e80_0000;

#[derive(Clone)]
struct Event {
    kind: u32,
    args: [u32; 16],
    mxcsr: u32,
    cell: u32,
    errno: u32,
    stack: X87Stack,
}

struct Host {
    events: Vec<Event>,
    shared: Rc<Cell<(u32, u32)>>,
    pivot: [u32; 3],
    scalar: Option<u32>,
    device: bool,
    flags: u32,
    divisor: u32,
    rate: u32,
    phase: u32,
}

impl Host {
    fn record(
        &mut self,
        kind: u32,
        args: &[u32],
        stack: &X87Stack,
        mxcsr: u32,
        cell: Option<u32>,
        errno: Option<u32>,
    ) {
        let (last_cell, last_errno) = self.shared.get();
        let mut event = Event {
            kind,
            args: [0; 16],
            mxcsr,
            cell: cell.unwrap_or(last_cell),
            errno: errno.unwrap_or(last_errno),
            stack: *stack,
        };
        event.args[..args.len()].copy_from_slice(args);
        self.events.push(event);
    }
}

impl PosePhaseHost for Host {
    type Error = ();

    fn update_mesh_sample(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), ()> {
        self.record(1, &[alpha, weight], stack, *mxcsr, Some(*cell), None);
        Ok(())
    }

    fn query_pivot(
        &mut self,
        output: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), ()> {
        assert_eq!(*output, [0; 3]);
        self.record(
            2,
            &[0, output[0], output[1], output[2]],
            stack,
            *mxcsr,
            Some(*cell),
            None,
        );
        *output = self.pivot;
        Ok(())
    }

    fn submit_scene(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), ()> {
        self.record(
            3 | (selector << 16),
            matrix,
            stack,
            *mxcsr,
            Some(*cell),
            None,
        );
        Ok(())
    }

    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, ()> {
        Ok(self.device.then_some(PhaseDevice {
            flags: self.flags,
            divisor: self.divisor,
            rate: &mut self.rate,
            phase: &mut self.phase,
        }))
    }
}

impl BodyVelocityHost for Host {
    type Error = ();

    fn scalar(
        &mut self,
        state: &BodyVelocityState,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<u32, ()> {
        let mut args = [0; 6];
        args[..3].copy_from_slice(&state.velocity);
        args[3..].copy_from_slice(&state.velocity_delta);
        self.record(4, &args, stack, *mxcsr, None, None);
        Ok(self.scalar.expect("scalar provider required"))
    }
}

impl BodyStepHost for Host {
    fn body_mesh_rotation(
        &mut self,
        first: [u32; 2],
        second: [u32; 2],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
        errno: &mut u32,
    ) -> Result<(), ()> {
        self.record(
            5,
            &[first[0], first[1], second[0], second[1]],
            stack,
            *mxcsr,
            Some(*cell),
            Some(*errno),
        );
        Ok(())
    }

    fn body_mesh_blend(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
        errno: &mut u32,
    ) -> Result<(), ()> {
        self.record(
            1,
            &[alpha, weight],
            stack,
            *mxcsr,
            Some(*cell),
            Some(*errno),
        );
        Ok(())
    }
}

fn evaluate(input: &[u8]) -> Vec<u8> {
    assert_eq!(input.len(), REQUEST);
    let owner = &input[..packet::OWNER_BYTES];
    let alignment = word(input, 2032);
    let mesh = word(owner, 0x20) != 0;
    let state = packet::read_owner(owner, mesh, alignment & 0x1c == 0x1c);
    let mut state = state;
    let mut rng = words(input, 1864);
    let mut mxcsr = word(input, 1876);
    let mut cell = word(input, 1880);
    let mut errno = word(input, 1884);
    let mut stack = read_stack(input, 1888);
    let shared = Rc::new(Cell::new((cell, errno)));
    let mut host = Host {
        events: Vec::new(),
        shared: shared.clone(),
        pivot: words(input, 1996),
        scalar: (word(owner, 0x44) != 0).then(|| word(input, 2028)),
        device: word(owner, 0x38) != 0 && word(owner, 0x5c8) != 0,
        flags: word(input, 2012),
        divisor: word(input, 2016),
        rate: word(input, 2020),
        phase: word(input, 2024),
    };
    update_body_step_with_trace_5370(
        &mut state,
        &words(input, 1648),
        &words(input, 1756),
        &mut rng,
        &mut stack,
        &mut mxcsr,
        &mut cell,
        &mut errno,
        &mut host,
        |c| shared.set((c.cell, c.errno)),
    )
    .unwrap();
    let mut output = vec![0; RESPONSE];
    output[..owner.len()].copy_from_slice(owner);
    packet::write_owner(&mut output[..owner.len()], &state);
    put_words(&mut output, 1648, &rng);
    put_words(&mut output, 1660, &[mxcsr, cell, errno]);
    put_stack(&mut output, 1672, &stack);
    put_words(
        &mut output,
        1780,
        &[host.rate, host.phase, host.events.len() as u32],
    );
    for (i, event) in host.events.iter().enumerate() {
        assert!(i < 6);
        let at = 1792 + i * 188;
        put_words(&mut output, at, &[event.kind]);
        put_words(&mut output, at + 4, &event.args);
        put_words(
            &mut output,
            at + 68,
            &[event.mxcsr, event.cell, event.errno],
        );
        put_stack(&mut output, at + 80, &event.stack);
    }
    output
}

fn fixture(case: u32) -> Vec<u8> {
    let mut input = vec![0; REQUEST + RESPONSE];
    let owner = &mut input[..1648];
    for at in [0x1c, 0x20, 0x38, 0x44, 0x5c8] {
        put_words(owner, at, &[1]);
    }
    put_words(owner, 0x50, &[4]);
    put_words(owner, 0xd8, &[1000.0_f32.to_bits(), 1010.0_f32.to_bits()]);
    put_words(owner, 0xf0, &[20.0_f32.to_bits(), QUARTER, HALF]);
    put_words(owner, 0x104, &[0x10000, 0, 0x1234, 0x5678, 0x9abc, 0xdef0]);
    put_words(owner, 0x11c, &[QUARTER, 20.0_f32.to_bits()]);
    put_words(owner, 0x124, &[-3.0_f32; 3].map(f32::to_bits));
    put_words(owner, 0x130, &[3.0_f32; 3].map(f32::to_bits));
    put_words(
        owner,
        0x158,
        &[HALF, 0xbe80_0000, 0x3e00_0000, 500.0_f32.to_bits()],
    );
    put_words(
        owner,
        0x174,
        &[ONE, 0xbf00_0000, QUARTER, 1500.0_f32.to_bits()],
    );
    for at in [0x20c, 0x234, 0x244] {
        put_words(owner, at, &[ONE, 0, 0, 0]);
    }
    let mut identity = [0; 16];
    for i in [0, 5, 10, 15] {
        identity[i] = ONE;
    }
    for at in [0x264, 0x2a4, 0x2e4] {
        put_words(owner, at, &identity);
    }
    put_words(owner, 0x1bc, &[QUARTER, HALF, 0xbe80_0000]);
    put_words(owner, 0x1c8, &[0x3dcc_cccd, 0x3e4c_cccd, 0xbdcc_cccd]);
    match case {
        0 => put_words(owner, 0x104, &[0x100000]),
        1 => {}
        2 | 3 => {
            put_words(owner, 0x104, &[if case == 3 { 0x1000000 } else { 0 }]);
            put_words(owner, 0x120, &[0]);
        }
        4 | 10 => {
            put_words(owner, 0x120, &[5000.0_f32.to_bits()]);
            put_words(owner, 0x1c8, &[0, 20.0_f32.to_bits(), 0]);
            put_words(owner, 0x124, &[-50.0_f32; 3].map(f32::to_bits));
            put_words(owner, 0x130, &[50.0_f32; 3].map(f32::to_bits));
            if case == 10 {
                put_words(owner, 0x50, &[9]);
            }
        }
        5 => put_words(owner, 0x120, &[0]),
        6 => {
            put_words(owner, 0x104, &[0]);
            put_words(owner, 0x120, &[0]);
            put_words(owner, 0x1c8, &[0; 3]);
            put_words(owner, 0x1bc, &[0; 3]);
        }
        7 => put_words(owner, 0x104, &[0x50000]),
        8 => put_words(owner, 0x104, &[0]),
        9 => {
            put_words(owner, 0x20, &[0]);
            put_words(owner, 0x38, &[0]);
            put_words(owner, 0x5c8, &[0]);
        }
        11 => {
            put_words(owner, 0x104, &[0]);
            put_words(owner, 0x120, &[0]);
            put_words(owner, 0x124, &[0; 3]);
            put_words(owner, 0x130, &[0; 3]);
        }
        12 | 13 | 14 => {
            put_words(owner, 0x104, &[if case == 13 { 0x1000000 } else { 0 }]);
            put_words(owner, 0x120, &[0]);
            put_words(owner, 0x124, &[0xc000_0000, 0xbe80_0000, 0xbdcc_cccd]);
            put_words(owner, 0x130, &[0x4040_0000, 0x4000_0000, ONE]);
            put_words(owner, 0x1c8, &[0x4020_0000, 0, 0]);
            put_words(owner, 0x164, &[HALF]);
            put_words(owner, 0x180, &[0x3fc0_0000]);
            if case == 14 {
                put_words(owner, 0x20, &[0]);
                put_words(owner, 0x38, &[0]);
                put_words(owner, 0x5c8, &[0]);
            }
        }
        15 => {
            put_words(owner, 0x104, &[0x100000 | 0x1000000]);
            put_words(owner, 0x120, &[0]);
        }
        16 => put_words(owner, 0x120, &[0x8000_0000]),
        17 => {
            put_words(owner, 0x104, &[0]);
            put_words(owner, 0x120, &[0x7fc1_2345]);
        }
        18 => put_words(owner, 0x120, &[0x7f80_0000]),
        19 => {
            put_words(owner, 0x104, &[0]);
            put_words(owner, 0x120, &[1]);
        }
        20 => put_words(owner, 0x120, &[0xbf80_0000]),
        _ => panic!("unknown fixture {case}"),
    }
    let mut profile = [ONE; 27];
    profile[21] = if case == 8 { 3 } else { 0 };
    if matches!(case, 4 | 10 | 12..=14) {
        profile[6..9].fill(50.0_f32.to_bits());
    }
    put_words(&mut input, 1648, &profile);
    put_words(&mut input, 1756, &profile);
    put_words(
        &mut input,
        1864,
        &[0x1234_5678, 0x3780_0000, 0xdead_beef, 0x1f80, 0, 0],
    );
    put_stack(&mut input, 1888, &X87Stack::EMPTY);
    put_words(
        &mut input,
        1996,
        &[
            QUARTER,
            HALF,
            0xbe80_0000,
            0,
            0x0400_0000,
            5.0_f32.to_bits(),
            HALF,
            0,
            QUARTER,
            0x1c,
        ],
    );
    input
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(oracle_command(), REQUEST, RESPONSE, inputs)
}

fn run(packet: &mut [u8]) -> u32 {
    let result = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&result);
    0
}

#[test]
fn interpolated_duration_matches_fixed_native_bits() {
    let input = fixture(12);
    let out = evaluate(&input[..REQUEST]);
    assert_eq!(word(&out, 0xd8), 0x447c_8000);
    assert_eq!(word(&out, 0xdc), 0x44ae_76dc);
    assert_eq!(
        words::<3>(&out, 0xf0),
        [0x43c0_db6e, 0x3f00_0000, 0x3eed_b6dc]
    );
    assert_eq!(
        words::<3>(&out, 0x1c8),
        [0x4038_af8b, 0x3ec5_7c58, 0xbec5_7c58]
    );
    assert_eq!(
        words::<3>(&out, 0x200),
        [0x3ff2_f685, 0xbf72_f685, 0x3ef2_f685]
    );
    assert_eq!(
        words::<16>(&out, 0x264),
        [
            ONE,
            0,
            0,
            0x3f3b_6db7,
            0,
            ONE,
            0,
            0xbebb_6db7,
            0,
            0,
            ONE,
            0x3e3b_6db7,
            0,
            0,
            0,
            ONE,
        ]
    );
    assert_eq!(
        words::<3>(&out, 1648),
        [0x1234_5678, 0x3780_0000, 0xdead_beef]
    );
    assert_eq!((short(&out, 1676), short(&out, 1680)), (0x0120, 0xffff));
    assert_eq!(word(&out, 1788), 5);
    assert_eq!(
        (0..5)
            .map(|i| word(&out, 1792 + i * 188))
            .collect::<Vec<_>>(),
        [1, 2, 0x20003, 5, 1]
    );
}

#[test]
#[ignore = "requires the 32-bit control-body-step.exe and GOG DLLs"]
fn fixed_body_steps_match_original() {
    let inputs: Vec<_> = (0..21).map(fixture).collect();
    let outputs = original(&inputs);
    for (case, (input, (_, expected))) in inputs.iter().zip(outputs).enumerate() {
        let actual = evaluate(&input[..REQUEST]);
        let differences: Vec<_> = actual
            .chunks_exact(4)
            .zip(expected[REQUEST..].chunks_exact(4))
            .enumerate()
            .filter_map(|(i, (a, b))| {
                let a = u32::from_le_bytes(a.try_into().unwrap());
                let b = u32::from_le_bytes(b.try_into().unwrap());
                (a != b).then_some((i * 4, a, b))
            })
            .collect();
        if !differences.is_empty() {
            panic!(
                "case {case} first differences (offset, Rust, native): {:x?}",
                &differences[..differences.len().min(24)]
            );
        }
    }
}

#[test]
#[ignore = "requires the 32-bit control-body-step.exe and GOG DLLs"]
fn generated_body_steps_match_original() {
    let strategy = (
        0_u32..21,
        any::<u32>(),
        0_usize..6,
        0_usize..5,
        0_u32..4,
        any::<bool>(),
        any::<bool>(),
    );
    for seed in [property::seed(0x5370), property::seed(0x1005_370)] {
        property::compare(
            "Control.dll RVA 0x5370",
            seed,
            1024,
            strategy.clone(),
            |(case, random, time, speed, alignment, scale, slope)| {
                let mut input = fixture(case);
                let elapsed = [
                    0,
                    0x3f80_0000,
                    0x4120_0000,
                    0x41a0_0000,
                    0x43fa_0000,
                    0x459c_4000,
                ][time];
                let speeds = [0, QUARTER, 0xbe80_0000, HALF, 0x3fc0_0000];
                let owner = &mut input[..1648];
                if case != 0 && case != 15 {
                    put_words(owner, 0x120, &[elapsed]);
                }
                put_words(
                    owner,
                    0x1c8,
                    &[
                        speeds[speed],
                        speeds[(speed + 1) % 5],
                        speeds[(speed + 2) % 5],
                    ],
                );
                owner[0x35c] = u8::from(scale);
                owner[0x35e] = u8::from(slope);
                put_words(
                    &mut input,
                    1864,
                    &[random, 0x3780_0000, random.rotate_left(7)],
                );
                put_words(
                    &mut input,
                    2032,
                    &[alignment * 4 | if random & 1 != 0 { 0x10 } else { 0 }],
                );
                input
            },
            original,
            run,
        );
    }
}
