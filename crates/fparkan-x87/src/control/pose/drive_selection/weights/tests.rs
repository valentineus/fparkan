use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{cell::Cell, path::PathBuf, process::Command};

mod live;

const REQUEST: usize = 852;
const RESPONSE: usize = 164;
const FP: usize = 756;
const LOWER: [usize; 6] = [9, 10, 11, 15, 16, 17];
const UPPER: [usize; 6] = [12, 13, 14, 18, 19, 20];
const SENTINEL: u32 = 0xdead_beef;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_words(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (index, &value) in values.iter().enumerate() {
        put(bytes, at + 4 * index, value);
    }
}

fn put_fp(bytes: &mut [u8], at: usize, stack: &X87Stack, mxcsr: u32) {
    put_words(
        bytes,
        at,
        &[
            0x007f,
            u32::from(stack.status),
            u32::from(stack.tags),
            mxcsr,
        ],
    );
    bytes[at + 16..at + 96].copy_from_slice(stack.st.as_flattened());
}

fn read_fp(bytes: &[u8], at: usize) -> (X87Stack, u32) {
    assert_eq!(word(bytes, at), 0x007f);
    let stack = X87Stack {
        status: word(bytes, at + 4).try_into().unwrap(),
        tags: word(bytes, at + 8).try_into().unwrap(),
        st: std::array::from_fn(|i| {
            bytes[at + 16 + 10 * i..at + 26 + 10 * i]
                .try_into()
                .unwrap()
        }),
    };
    (stack, word(bytes, at + 12))
}

#[derive(Clone, Debug)]
struct Case {
    count: u32,
    states: [[u32; 39]; 4],
    authored: [u32; 16],
    initial: [u32; 16],
    stack: X87Stack,
    mxcsr: u32,
}

impl Case {
    fn new(count: u32) -> Self {
        Self {
            count,
            states: [[0; 39]; 4],
            authored: [ONE; 16],
            initial: [SENTINEL; 16],
            stack: X87Stack::EMPTY,
            mxcsr: 0x1f80,
        }
    }

    fn packet(&self) -> Vec<u8> {
        let mut bytes = vec![0; REQUEST + RESPONSE];
        put(&mut bytes, 0, self.count);
        for (index, state) in self.states.iter().enumerate() {
            put_words(&mut bytes, 4 + index * 156, state);
        }
        put_words(&mut bytes, 628, &self.authored);
        put_words(&mut bytes, 692, &self.initial);
        put_fp(&mut bytes, FP, &self.stack, self.mxcsr);
        bytes
    }
}

fn rust_result(bytes: &mut [u8]) -> u32 {
    let states: [[u32; 39]; 4] =
        std::array::from_fn(|i| std::array::from_fn(|j| word(bytes, 4 + i * 156 + j * 4)));
    let authored = std::array::from_fn::<_, 16, _>(|i| word(bytes, 628 + i * 4));
    let mut output = std::array::from_fn::<_, 16, _>(|i| word(bytes, 692 + i * 4));
    let (mut stack, mxcsr) = read_fp(bytes, FP);
    initialize_transition_weights_1790(
        word(bytes, 0),
        |i| states.get(i as usize),
        &authored,
        &mut output,
        &mut stack,
    )
    .unwrap();
    put_words(bytes, REQUEST, &output);
    put(bytes, REQUEST + 64, 1);
    put_fp(bytes, REQUEST + 68, &stack, mxcsr);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DRIVE_WEIGHTS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-drive-weights/control-drive-weights.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn three_states() -> Case {
    let mut case = Case::new(3);
    let limits = [
        (0x77, [1., -2., 3., 4., -5., 6.], [3., 2., 5., 8., 1., 10.]),
        (0x55, [-1., 0., 4., 2., 3., -1.], [1., 4., 6., 4., 5., 1.]),
        (0x33, [2., 3., -1., -2., 4., 0.], [4., 5., 1., 2., 6., 2.]),
    ];
    for (state, (mask, lower, upper)) in case.states.iter_mut().zip(limits) {
        state[0] = mask;
        for axis in 0..6 {
            state[LOWER[axis]] = f32::to_bits(lower[axis]);
            state[UPPER[axis]] = f32::to_bits(upper[axis]);
        }
    }
    case.authored = [
        1., 2., 3., 0., 4., 5., 6., 0., 7., 8., 9., 0., 0., 0., 0., 0.,
    ]
    .map(f32::to_bits);
    case
}

#[test]
fn three_state_weights_match_native_vector() {
    let mut bytes = three_states().packet();
    assert_eq!(rust_result(&mut bytes), 0);
    let expected = [
        0x40c0_0000,
        0x41d0_0000,
        0x4210_0000,
        0,
        0x4140_0000,
        0x4220_0000,
        0x42cc_0000,
        0,
        0x41e0_0000,
    ];
    for (index, &value) in expected.iter().enumerate() {
        assert_eq!(word(&bytes, REQUEST + index * 4), value);
    }
    for index in expected.len()..16 {
        assert_eq!(word(&bytes, REQUEST + index * 4), SENTINEL);
    }
    let (stack, mxcsr) = read_fp(&bytes, REQUEST + 68);
    assert_eq!((stack.status, stack.tags, mxcsr), (0, 0xffff, 0x1f80));
}

#[test]
fn missing_inputs_preserve_the_native_partial_stack_and_writes() {
    let case = three_states();
    let mut stack = X87Stack::EMPTY;
    let mut output = [SENTINEL; 4];
    assert_eq!(
        initialize_transition_weights_1790(
            0,
            |_| panic!("no state read"),
            &[],
            &mut output,
            &mut stack
        ),
        Ok(())
    );
    assert_eq!((stack, output), (X87Stack::EMPTY, [SENTINEL; 4]));
    assert_eq!(
        initialize_transition_weights_1790(1, |_| None, &[], &mut output, &mut stack),
        Err(DriveWeightError {
            rva: 0x17cd,
            kind: DriveWeightErrorKind::MissingState { index: 0 }
        })
    );
    assert_eq!(stack, X87Stack::EMPTY);

    let calls = Cell::new(0);
    assert_eq!(
        initialize_transition_weights_1790(
            1,
            |_| {
                calls.set(calls.get() + 1);
                (calls.get() == 1).then_some(&case.states[0])
            },
            &[],
            &mut output,
            &mut stack
        ),
        Err(DriveWeightError {
            rva: 0x17dd,
            kind: DriveWeightErrorKind::MissingState { index: 0 }
        })
    );
    let mut expected = X87Stack::EMPTY;
    expected.fld_m32(case.states[0][9]);
    expected.fadd_m32(case.states[0][12]);
    expected.fld_m32(case.states[0][10]);
    expected.fadd_m32(case.states[0][13]);
    assert_eq!(stack, expected);
    assert_eq!(output, [SENTINEL; 4]);

    let mut missing_weight_stack = X87Stack::EMPTY;
    let mut missing_output_stack = X87Stack::EMPTY;
    let mut first = [SENTINEL; 4];
    let mut second = [SENTINEL; 1];
    let source = |i: u32| case.states.get(i as usize);
    assert_eq!(
        initialize_transition_weights_1790(
            2,
            source,
            &[ONE],
            &mut first,
            &mut missing_weight_stack
        ),
        Err(DriveWeightError {
            rva: 0x198c,
            kind: DriveWeightErrorKind::MissingAuthored { index: 1 }
        })
    );
    assert_eq!(
        initialize_transition_weights_1790(
            2,
            source,
            &[ONE, 0x4000_0000],
            &mut second,
            &mut missing_output_stack
        ),
        Err(DriveWeightError {
            rva: 0x1999,
            kind: DriveWeightErrorKind::MissingOutput { index: 1 }
        })
    );
    assert_eq!(first[0], second[0]);
    assert_ne!(first[0], SENTINEL);
    assert_eq!(&first[1..], &[SENTINEL; 3]);
    missing_weight_stack.fmul_m32(0x4000_0000);
    assert_eq!(missing_weight_stack, missing_output_stack);
}

fn stack_seed(seed: u8) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    match seed {
        0 => {}
        1 => stack.fld_m32(0x3fc0_0000),
        2 => {
            stack.fld_m32(0x8000_0000);
            stack.fld_m32(0x7fc0_1234);
        }
        3 => {
            stack.fld_m32(1);
            stack.fcomp_m32(0);
            stack.fld_m32(ONE);
        }
        _ => unreachable!(),
    }
    stack
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = vec![Case::new(0), three_states()];
    let flags = [1, 2, 4, 0x10, 0x20, 0x40];
    for mask in 0..64 {
        let mut case = three_states();
        case.count = 2;
        case.states[1][0] = flags.iter().enumerate().fold(0, |out, (i, &flag)| {
            out | if mask & (1 << i) != 0 { flag } else { 0 }
        });
        case.stack = stack_seed((mask % 4) as u8);
        cases.push(case);
    }
    for value in [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x0080_0000,
        0x7f7f_ffff,
        0x7f80_0000,
        0xff80_0000,
        0x7fc0_1234,
        0xffc0_1234,
        0x7f80_0001,
        0xff80_0001,
    ] {
        for axis in 0..6 {
            let mut case = three_states();
            case.states[0][LOWER[axis]] = value;
            case.states[1][UPPER[axis]] = value;
            case.authored[0] = value;
            case.stack = stack_seed(axis as u8 % 4);
            cases.push(case);
        }
    }
    cases
}

#[test]
#[ignore = "requires the x86 Control drive weights oracle and GOG DLLs"]
fn fixed_cases_match_original() {
    let inputs: Vec<_> = fixed_cases().iter().map(Case::packet).collect();
    for (i, (input, (returned, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(rust_result(&mut actual), returned, "case {i}");
        assert_eq!(actual, expected, "case {i}");
    }
}

fn bits() -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff,
            0x0080_0000, ONE, 0xbf80_0000, 0x7f7f_ffff, 0x7f80_0000, 0xff80_0000,
            0x7fc0_1234, 0xffc0_1234, 0x7f80_0001, 0xff80_0001]),
        4 => (-2048i32..=2048).prop_map(|v| ((v as f32) / 16.0).to_bits()),
        2 => any::<u32>(),
    ]
}

#[test]
#[ignore = "requires the x86 Control drive weights oracle and GOG DLLs"]
fn generated_cases_match_original() {
    let strategy = || {
        (
            0u32..=4,
            proptest::collection::vec(any::<u32>(), 4),
            proptest::collection::vec(bits(), 48),
            proptest::collection::vec(bits(), 16),
            0u8..4,
            prop::sample::select(vec![0x1f80u32, 0x1fa2, 0x9f80]),
        )
    };
    for seed in [property::seed(0x1790), property::seed(0x1791)] {
        property::compare(
            "Control.dll RVA 0x1790",
            seed,
            512,
            strategy(),
            |(count, masks, limits, authored, fp, mxcsr)| {
                let mut case = Case::new(count);
                for i in 0..4 {
                    case.states[i][0] = masks[i];
                    for axis in 0..6 {
                        case.states[i][LOWER[axis]] = limits[i * 12 + axis * 2];
                        case.states[i][UPPER[axis]] = limits[i * 12 + axis * 2 + 1];
                    }
                }
                case.authored = authored.try_into().unwrap();
                case.stack = stack_seed(fp);
                case.mxcsr = mxcsr;
                case.packet()
            },
            original,
            rust_result,
        );
    }
}
