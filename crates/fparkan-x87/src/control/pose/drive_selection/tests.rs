use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 720;
const RESPONSE: usize = 104;
const AXES: [u32; 6] = [1, 2, 4, 0x10, 0x20, 0x40];
const LOWER: [usize; 6] = [9, 10, 11, 15, 16, 17];
const UPPER: [usize; 6] = [12, 13, 14, 18, 19, 20];

#[derive(Clone, Debug)]
struct Case {
    words: [u32; 39],
    linear: [u32; 3],
    angular: [u32; 3],
    contacts: [SupportMember; 4],
    references: [SupportReference; 4],
    count: u32,
    action: u32,
    stack: X87Stack,
    mxcsr: u32,
}

impl Case {
    fn new() -> Self {
        let mut words = [0; 39];
        words[37] = 1;
        words[38] = u32::MAX;
        for axis in 0..6 {
            words[LOWER[axis]] = 0xbf80_0000;
            words[UPPER[axis]] = 0x3f80_0000;
        }
        Self {
            words,
            linear: [0; 3],
            angular: [0; 3],
            contacts: [SupportMember::default(); 4],
            references: [SupportReference::default(); 4],
            count: 0,
            action: 0xff,
            stack: X87Stack::EMPTY,
            mxcsr: 0x1f80,
        }
    }

    fn select(&self, stack: &mut X87Stack) -> Result<bool, DriveSelectionError> {
        drive_state_matches_1000(
            &self.words,
            self.linear,
            self.angular,
            &self.contacts,
            &self.references,
            self.count,
            self.action,
            stack,
        )
    }
}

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

fn read_words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|index| word(bytes, at + 4 * index))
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

fn read_fp(bytes: &[u8], at: usize) -> X87Stack {
    assert_eq!(word(bytes, at), 0x007f);
    X87Stack {
        status: word(bytes, at + 4).try_into().unwrap(),
        tags: word(bytes, at + 8).try_into().unwrap(),
        st: std::array::from_fn(|index| {
            bytes[at + 16 + index * 10..at + 26 + index * 10]
                .try_into()
                .unwrap()
        }),
    }
}

fn packet(case: &Case) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    put_words(&mut bytes, 0, &case.words);
    put_words(&mut bytes, 160, &case.linear);
    put_words(&mut bytes, 172, &case.angular);
    put_words(&mut bytes, 184, &[case.count, case.action]);
    for (index, contact) in case.contacts.iter().enumerate() {
        put_words(&mut bytes, 192 + 16 * index, &contact.words);
    }
    for (index, reference) in case.references.iter().enumerate() {
        put_words(&mut bytes, 256 + 92 * index, &reference.words);
    }
    put_fp(&mut bytes, 624, &case.stack, case.mxcsr);
    bytes
}

fn rust_result(bytes: &mut [u8]) -> u32 {
    let mut stack = read_fp(bytes, 624);
    let contacts: [SupportMember; 4] = std::array::from_fn(|index| SupportMember {
        words: read_words(bytes, 192 + 16 * index),
    });
    let references: [SupportReference; 4] = std::array::from_fn(|index| SupportReference {
        words: read_words(bytes, 256 + 92 * index),
    });
    let result = drive_state_matches_1000(
        &read_words(bytes, 0),
        read_words(bytes, 160),
        read_words(bytes, 172),
        &contacts,
        &references,
        word(bytes, 184),
        word(bytes, 188),
        &mut stack,
    )
    .unwrap();
    let mxcsr = word(bytes, 636);
    put_words(bytes, REQUEST, &[u32::from(result), 1]);
    put_fp(bytes, REQUEST + 8, &stack, mxcsr);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DRIVE_SELECTION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-drive-selection/control-drive-selection.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn red() -> Case {
    let mut case = Case::new();
    case.words[0] = 1;
    for axis in 0..6 {
        case.words[UPPER[axis]] = 0x7fc0_0000;
    }
    case.action = 0;
    case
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
            stack.fld_m32(0x3f80_0000);
        }
        _ => unreachable!(),
    }
    stack
}

fn startup() -> Case {
    // ACTIVE and REFERENCES from the captured first attachment. The caller
    // supplied count zero, so the references are present but never read.
    let mut case = Case::new();
    case.words = [
        0x00000077,
        0x000850c7,
        0,
        0,
        0,
        0x3f800000,
        0x3f800000,
        0x3f800000,
        0x437a0000,
        0xbf000000,
        0xc0266666,
        0xbf000000,
        0x3f000000,
        0x40266666,
        0x3f000000,
        0xbf800000,
        0xbf800000,
        0xbdcccccd,
        0x3f800000,
        0x3f800000,
        0x3dcccccd,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        u32::MAX,
        u32::MAX,
        u32::MAX,
    ];
    let refs = [
        0,
        5,
        u32::MAX,
        0xbf87adc1,
        0x3f5ab38f,
        0xc0422b8a,
        0,
        0,
        0,
        0,
        0xfffffffe,
        8,
        0x030d3ea0,
        0x033a0000,
        0,
        0x20,
        0,
        0xfffffffe,
        u32::MAX,
        u32::MAX,
        u32::MAX,
        1,
        0x100,
        0,
        0x0c,
        u32::MAX,
        0x3f8851ea,
        0x3f5a3cf5,
        0xc0429ebe,
        0,
        0,
        0,
        2,
        0xfffffffe,
        8,
        0x030d3ea0,
        0x033a0000,
        0,
        0x20,
        0,
        0xfffffffe,
        u32::MAX,
        u32::MAX,
        u32::MAX,
        1,
        0x100,
    ];
    for (reference, words) in case.references.iter_mut().zip(refs.chunks_exact(23)) {
        reference.words.copy_from_slice(words);
    }
    case.stack.status = 0x20;
    case.mxcsr = 0x1fa2;
    case
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = vec![red(), startup()];
    let values = [
        0xff80_0000,
        0xbf80_0001,
        0xbf80_0000,
        0x8000_0000,
        0,
        0x3f80_0000,
        0x3f80_0001,
        0x7f80_0000,
        0x7fc0_1234,
        0x7fa0_1234,
    ];
    for (axis, flag) in AXES.into_iter().enumerate() {
        for value in values {
            for seed in 0..4 {
                let mut case = Case::new();
                case.words[0] = flag;
                if axis < 3 {
                    case.linear[axis] = value;
                } else {
                    case.angular[axis - 3] = value;
                }
                case.stack = stack_seed(seed);
                cases.push(case);
            }
        }
        for bound in [0x7fc0_1234, 0x7fa0_1234, 0x8000_0000, 0] {
            let mut lower = Case::new();
            lower.words[0] = flag;
            lower.words[LOWER[axis]] = bound;
            cases.push(lower);
            let mut upper = Case::new();
            upper.words[0] = flag;
            upper.words[UPPER[axis]] = bound;
            cases.push(upper);
        }
    }
    for count in 0..=4 {
        for flags in [0, 0x100, 0x200, 0x300] {
            for present in [0u8, 1, 0x80, 0xff] {
                let mut case = Case::new();
                case.count = count;
                for index in 0..4 {
                    case.contacts[index].words[1] = flags;
                    case.references[index].words[22] = u32::from(present) << 8;
                }
                cases.push(case);
            }
        }
    }
    for duration in [0, 1, u32::MAX] {
        for action in [0, 0xff, u32::MAX] {
            for requested in [0, 0xff, u32::MAX] {
                let mut case = Case::new();
                case.words[37] = duration;
                case.words[38] = action;
                case.action = requested;
                cases.push(case);
            }
        }
    }
    cases
}

#[test]
fn unordered_upper_is_accepted_and_lower_is_rejected() {
    let case = red();
    let mut stack = case.stack;
    assert_eq!(case.select(&mut stack), Ok(true));
    assert_eq!(
        stack,
        X87Stack {
            status: 0x4501,
            ..X87Stack::EMPTY
        }
    );
    let mut lower = Case::new();
    lower.words[0] = 1;
    lower.words[LOWER[0]] = 0x7fc0_0000;
    let mut stack = lower.stack;
    assert_eq!(lower.select(&mut stack), Ok(false));
    assert_eq!(stack.status, 0x4501);
    let case = startup();
    let mut stack = case.stack;
    assert_eq!(case.select(&mut stack), Ok(true));
    assert_eq!(stack.status, 0x0120);
}

#[test]
fn reads_only_reached_contacts_and_references() {
    let mut case = Case::new();
    let mut stack = case.stack;
    assert_eq!(
        drive_state_matches_1000(
            &case.words,
            case.linear,
            case.angular,
            &[],
            &[],
            0,
            0,
            &mut stack
        ),
        Ok(true)
    );
    assert_eq!(
        drive_state_matches_1000(
            &case.words,
            case.linear,
            case.angular,
            &[],
            &[],
            1,
            0,
            &mut stack
        ),
        Err(DriveSelectionError::MissingContact { index: 0 })
    );
    let mut contact = SupportMember::default();
    assert_eq!(
        drive_state_matches_1000(
            &case.words,
            case.linear,
            case.angular,
            &[contact],
            &[],
            1,
            0,
            &mut stack
        ),
        Ok(true)
    );
    contact.words[1] = 0x300;
    assert_eq!(
        drive_state_matches_1000(
            &case.words,
            case.linear,
            case.angular,
            &[contact],
            &[],
            1,
            0,
            &mut stack
        ),
        Err(DriveSelectionError::MissingReference { index: 0 })
    );
    case.words[0] = 1;
    case.linear[0] = 0xc000_0000;
    assert_eq!(
        drive_state_matches_1000(
            &case.words,
            case.linear,
            case.angular,
            &[],
            &[],
            1,
            0,
            &mut stack
        ),
        Ok(false)
    );
}

#[test]
#[ignore = "requires the x86 Control.dll drive selection oracle and GOG DLLs"]
fn fixed_cases_match_original() {
    let inputs: Vec<_> = fixed_cases().iter().map(packet).collect();
    for (index, (input, (returned, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(rust_result(&mut actual), returned);
        assert_eq!(actual, expected, "fixed case {index}");
    }
}

fn lane() -> impl Strategy<Value = (u32, u32, u32)> {
    prop_oneof![
        5 => Just((0, 0xbf80_0000, 0x3f80_0000)),
        2 => Just((0x8000_0000, 0, 0x8000_0000)),
        2 => Just((0, 0xbf80_0000, 0x7fc0_0000)),
        2 => Just((0, 0x7fc0_0000, 0x3f80_0000)),
        3 => (any::<u32>(), any::<u32>(), any::<u32>()),
        2 => (prop::sample::select(vec![0, 0x8000_0000, 0x7f80_0000, 0xff80_0000,
                  0x7fc0_0001, 0x7fa0_0001, 1, 0x8000_0001]), Just(0xbf80_0000), Just(0x3f80_0000)),
    ]
}

#[test]
#[ignore = "requires the x86 Control.dll drive selection oracle and GOG DLLs"]
fn generated_cases_match_original() {
    for seed in [property::seed(0x1000), property::seed(0x1001)] {
        let contact = (
            prop::sample::select(vec![0u32, 0x100, 0x200, 0x300]),
            prop::sample::select(vec![0u8, 1, 0x80, 0xff]),
            any::<u32>(),
        );
        let strategy = (
            0u32..64,
            proptest::array::uniform6(lane()),
            proptest::array::uniform4(contact),
            0u32..=4,
            prop::sample::select(vec![0u32, 1, u32::MAX]),
            prop::sample::select(vec![0u32, 1, u32::MAX]),
            0u8..4,
            prop::sample::select(vec![0x1f80u32, 0x1fa2, 0x9f80]),
        );
        property::compare(
            "Control.dll RVA 0x1000",
            seed,
            1024,
            strategy,
            |(axes, lanes, contacts, count, duration, action, fp, mxcsr)| {
                let mut case = Case::new();
                case.words[0] = AXES
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| axes & (1 << index) != 0)
                    .fold(0, |bits, (_, flag)| bits | flag);
                for (index, (velocity, lower, upper)) in lanes.into_iter().enumerate() {
                    if index < 3 {
                        case.linear[index] = velocity;
                    } else {
                        case.angular[index - 3] = velocity;
                    }
                    case.words[LOWER[index]] = lower;
                    case.words[UPPER[index]] = upper;
                }
                for (index, (flags, present, junk)) in contacts.into_iter().enumerate() {
                    case.contacts[index].words = [junk, flags | (junk & !0x300), !junk, junk];
                    case.references[index].words.fill(junk);
                    case.references[index].words[22] =
                        (case.references[index].words[22] & !0xff00) | (u32::from(present) << 8);
                }
                case.count = count;
                case.words[37] = duration;
                case.words[38] = action;
                case.action = 1;
                case.stack = stack_seed(fp);
                case.mxcsr = mxcsr;
                packet(&case)
            },
            original,
            rust_result,
        );
    }
}
