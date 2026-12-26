use super::{decode, encode, Words};
use crate::{control, oracle};
use proptest::prelude::*;

// Control.dll RVA 0x265c0. SHA-256 bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e.
// ST(0) is captured before the caller pops it. The final packet also records
// the gate/provider calls and checks all untouched words.
struct Case {
    velocity: [f32; 3],
    limits: [f32; 3],
    factor: f32,
    rate: f32,
    dt: f32,
    state: u32,
    real_gate: bool,
    gate_result: u32,
    provider: u32,
    st: u128,
    sw: u16,
}

const BASE: Case = Case {
    velocity: [0.0, -7.0, 2.0],
    limits: [5.0, 14.0, 7.0],
    factor: 0.8,
    rate: 2.5,
    dt: 0.25,
    state: 5,
    real_gate: false,
    gate_result: 0,
    provider: 1.0_f32.to_bits(),
    st: 0xbffd_8000_0000_0000_0000,
    sw: 0x3820,
};

const CASES: [Case; 16] = [
    BASE,
    Case {
        velocity: [-14.0, 1.0, 2.0],
        factor: 1.0,
        dt: 0.5,
        st: 0xbfff_a000_0000_0000_0000,
        sw: 0x3800,
        ..BASE
    },
    Case {
        velocity: [1.0, 2.0, -7.0],
        factor: 1.0,
        dt: 1.0,
        st: 0xbfff_a000_0000_0000_0000,
        sw: 0x3800,
        ..BASE
    },
    Case {
        factor: 0.0,
        st: 0x8000_0000_0000_0000_0000,
        sw: 0x3800,
        ..BASE
    },
    Case {
        velocity: [-0.0, 0.0, 0.0],
        factor: 1.0,
        rate: 1.0,
        dt: 1.0,
        st: 0,
        sw: 0x3800,
        ..BASE
    },
    Case {
        velocity: [f32::from_bits(0x7180_0000), 0.0, 0.0],
        limits: [f32::from_bits(0x2680_0000), 0.0, 0.0],
        factor: 1.0,
        rate: f32::from_bits(0x2680_0000),
        dt: f32::from_bits(0x3300_0000),
        st: 0xc04a_8000_0000_0000_0000,
        sw: 0x3800,
        ..BASE
    },
    Case {
        state: 0,
        st: 0,
        sw: 0x3800,
        ..BASE
    },
    Case {
        gate_result: 1,
        st: 0,
        sw: 0x3800,
        ..BASE
    },
    Case {
        gate_result: 2,
        ..BASE
    },
    Case {
        real_gate: true,
        ..BASE
    },
    Case {
        real_gate: true,
        provider: 0x8000_0000,
        st: 0,
        sw: 0x7800,
        ..BASE
    },
    Case {
        real_gate: true,
        provider: 0x7fc1_2345,
        st: 0,
        sw: 0x7d01,
        ..BASE
    },
    Case {
        velocity: [1.0, 0.0, 0.0],
        limits: [1.0, 0.0, 0.0],
        factor: 1.0,
        rate: 1.0,
        dt: 1.0,
        real_gate: true,
        provider: 1,
        st: 0xbfff_8000_0000_0000_0000,
        sw: 0x3802,
        ..BASE
    },
    Case {
        velocity: [1.0, 0.0, 0.0],
        limits: [1.0, 0.0, 0.0],
        factor: 1.0,
        rate: 1.0,
        dt: 1.0,
        real_gate: true,
        provider: 0,
        st: 0,
        sw: 0x7800,
        ..BASE
    },
    Case {
        velocity: [1.0, 0.0, 0.0],
        limits: [1.0, 0.0, 0.0],
        factor: 1.0,
        rate: 1.0,
        dt: 1.0,
        state: 0,
        real_gate: true,
        provider: 1,
        st: 0,
        sw: 0x3800,
        ..BASE
    },
    Case {
        real_gate: true,
        provider: 0xbf80_0000,
        ..BASE
    },
];

fn input(case: &Case) -> Words {
    let mut words = [0xa5a5_a5a5; 36];
    words[..16].copy_from_slice(&[
        case.state,
        0x89ab_cdef,
        case.provider,
        case.rate.to_bits(),
        0,
        case.dt.to_bits(),
        case.factor.to_bits(),
        1.0_f32.to_bits(),
        u32::from(case.real_gate),
        case.gate_result,
        0,
        1,
        0,
        0xeeee_eeee,
        0xdddd_dddd,
        0,
    ]);
    words[16..19].copy_from_slice(&case.velocity.map(f32::to_bits));
    words[19..22].copy_from_slice(&case.limits.map(f32::to_bits));
    words
}

fn run(packet: &mut [u8]) -> u32 {
    let input = decode(packet);
    let mut output = input;
    let stack = control::drive_rate(
        input[0],
        input[16..19].try_into().unwrap(),
        input[19..22].try_into().unwrap(),
        input[6],
        input[5],
        || {
            if input[8] == 0 {
                output[15] += 1;
                Ok::<_, ()>((input[9], 0))
            } else {
                Ok(control::resource_gate(
                    input[1],
                    0,
                    super::query(&input, &mut output),
                ))
            }
        },
        || Ok(input[3]),
    )
    .unwrap();
    super::write_result(packet, output, Some(stack.st[0]), stack.status);
    0
}

#[test]
fn drive_rate_gate_precedes_descriptor() {
    use std::cell::Cell;

    let step = Cell::new(0);
    let one = 1.0_f32.to_bits();
    for (state, gate, expected_calls) in [(0, 0, 0), (5, 1, 1), (5, 0, 2), (5, 2, 2)] {
        step.set(0);
        let stack = control::drive_rate(
            state,
            [one, 0, 0],
            [one, 0, 0],
            one,
            one,
            || {
                assert_eq!(step.get(), 0);
                step.set(1);
                Ok::<_, ()>((gate, 0x4000))
            },
            || {
                assert_eq!(step.get(), 1);
                step.set(2);
                Ok(one)
            },
        )
        .unwrap();
        assert_eq!(step.get(), expected_calls);
        if expected_calls < 2 {
            assert_eq!(stack.st[0], [0; 10]);
            assert_eq!(stack.status, if state == 0 { 0x3800 } else { 0x7800 });
        }
    }
}

#[test]
fn drive_rate_matches_captured_results() {
    for (index, case) in CASES.iter().enumerate() {
        let mut expected = encode(input(case));
        let mut words = decode(&expected);
        if case.state != 0 {
            if case.real_gate {
                words[12..15].copy_from_slice(&[1, 0x89ab_cdef, 1]);
            } else {
                words[15] = 1;
            }
        }
        expected.copy_from_slice(&encode(words));
        expected[128..138].copy_from_slice(&case.st.to_le_bytes()[..10]);
        expected[138..140].copy_from_slice(&case.sw.to_le_bytes());
        let mut rust = encode(input(case));
        assert_eq!(run(&mut rust), 0, "case {index} EAX");
        assert_eq!(rust, expected, "case {index} ST/SW or side effects");
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 oracle"]
fn drive_rate_matches_original() {
    let inputs: Vec<_> = CASES.iter().map(|case| encode(input(case))).collect();
    super::compare_original(0x265c0, &inputs, run);
}

fn value_bits() -> impl Strategy<Value = u32> {
    let ordinary = (-100_i16..=100).prop_map(|n| (f32::from(n) * 0.125).to_bits());
    let normal =
        (any::<bool>(), 1_u32..255, 0_u32..=0x007f_ffff).prop_map(|(sign, exponent, mantissa)| {
            (u32::from(sign) << 31) | (exponent << 23) | mantissa
        });
    let special = prop::sample::select(vec![
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x807f_ffff,
        0x0080_0000,
        0x7f7f_ffff,
        0xff7f_ffff,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0xffc1_2345,
        0x7f81_2345,
        0xff81_2345,
    ]);
    prop_oneof![5 => ordinary, 3 => normal, 3 => special, 1 => any::<u32>()]
}

fn components() -> impl Strategy<Value = [u32; 3]> {
    prop_oneof![
        5 => (value_bits(), value_bits(), value_bits()).prop_map(|(x, y, z)| [x, y, z]),
        2 => value_bits().prop_map(|v| [v, v, v]),
        2 => (value_bits(), value_bits(), 0_usize..3).prop_map(|(max, other, axis)| {
            let mut values = [other; 3];
            values[axis] = max;
            values
        }),
    ]
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 oracle"]
fn generated_drive_rate_matches_original() {
    crate::property::compare(
        "Control.dll RVA 0x265c0",
        crate::property::seed(0x265c0),
        2048,
        (
            components(),
            components(),
            value_bits(),
            value_bits(),
            value_bits(),
            prop_oneof![3 => Just(5_u32), 1 => Just(0), 1 => 1_u32..=u32::MAX],
            any::<bool>(),
            0_u32..=2,
            value_bits(),
        ),
        |(velocity, limits, rate, factor, dt, state, real, gate, provider)| {
            let mut words = input(&BASE);
            words[0] = state;
            words[2] = provider;
            words[3] = rate;
            words[5] = dt;
            words[6] = factor;
            words[8] = u32::from(real);
            words[9] = gate;
            words[16..19].copy_from_slice(&velocity);
            words[19..22].copy_from_slice(&limits);
            encode(words)
        },
        |inputs| {
            oracle::original_results("Control.dll", 0x265c0, 0x3b18c, "controlresource", inputs)
        },
        run,
    );
}
