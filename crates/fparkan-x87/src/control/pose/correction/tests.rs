use super::*;
use std::cell::Cell;
use std::collections::HashMap;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const TWO: u32 = 0x4000_0000;
const HALF: u32 = 0x3f00_0000;
const REQUEST: [u32; 3] = [0x3e80_0000, 0xbf00_0000, HALF];
const FALLBACK: [u32; 3] = [0xbf80_0000, ZERO, 0x8000_0000];
const NORMAL: [u32; 3] = [ZERO, ZERO, ONE];
const SAVED: [u32; 3] = [0x8000_0000, HALF, 0xbf80_0000];

fn matrix(i: usize) -> [u32; 16] {
    [
        ONE,
        ZERO,
        ZERO,
        0x8000_0000,
        ZERO,
        ONE,
        ZERO,
        ZERO,
        ZERO,
        ZERO,
        ONE,
        ONE + 0x0080_0000 * i as u32,
        ZERO,
        ZERO,
        ZERO,
        ONE,
    ]
}

fn state() -> PoseCorrectionState {
    PoseCorrectionState {
        accumulator: TWO,
        saved_fallback: SAVED,
        prior: matrix(1),
        current: matrix(0),
        published: matrix(2),
    }
}

fn with_translation(mut matrix: [u32; 16], translation: [u32; 3]) -> [u32; 16] {
    for (index, value) in [3, 7, 11].into_iter().zip(translation) {
        matrix[index] = value;
    }
    matrix
}

struct NativeCase {
    name: &'static str,
    requested: [u32; 3],
    gates: [u8; 2],
    rate: u32,
    occupied: bool,
    accumulator: u32,
    fallback_saved: bool,
    xy: [u32; 2],
    z: [u32; 3],
    status: u16,
}

#[test]
fn correction_matches_native_vectors() {
    // Control.dll 0x15d60, native fixture tools/oracle/control_pose_correction.cpp.
    let cases = [
        NativeCase {
            name: "gate-a-cleared",
            requested: REQUEST,
            gates: [0, 1],
            rate: TWO,
            occupied: false,
            accumulator: ZERO,
            fallback_saved: true,
            xy: [0x3e80_0000, 0xbf00_0000],
            z: [0x3fc0_0000, 0x4020_0000, 0x4090_0000],
            status: 0,
        },
        NativeCase {
            name: "gate-b-cleared",
            requested: REQUEST,
            gates: [1, 0],
            rate: TWO,
            occupied: false,
            accumulator: ZERO,
            fallback_saved: true,
            xy: [0x3e80_0000, 0xbf00_0000],
            z: [0x3fc0_0000, 0x4020_0000, 0x4090_0000],
            status: 0,
        },
        NativeCase {
            name: "candidate-greater",
            requested: REQUEST,
            gates: [1, 1],
            rate: TWO,
            occupied: false,
            accumulator: ONE,
            fallback_saved: false,
            xy: [ZERO, ZERO],
            z: [0x3fe0_0000, 0x4030_0000, 0x4098_0000],
            status: 0,
        },
        NativeCase {
            name: "candidate-equal",
            requested: [REQUEST[0], REQUEST[1], 0x3f40_0000],
            gates: [1, 1],
            rate: TWO,
            occupied: false,
            accumulator: ONE,
            fallback_saved: false,
            xy: [ZERO, ZERO],
            z: [0x3fe0_0000, 0x4030_0000, 0x4098_0000],
            status: 0x4000,
        },
        NativeCase {
            name: "candidate-smaller",
            requested: [REQUEST[0], REQUEST[1], ONE],
            gates: [1, 1],
            rate: TWO,
            occupied: false,
            accumulator: ZERO,
            fallback_saved: true,
            xy: [0x3e80_0000, 0xbf00_0000],
            z: [TWO, 0x4040_0000, 0x40a0_0000],
            status: 0x0100,
        },
        NativeCase {
            name: "unordered-delta",
            requested: [REQUEST[0], REQUEST[1], 0x7fc1_2345],
            gates: [1, 1],
            rate: TWO,
            occupied: false,
            accumulator: ZERO,
            fallback_saved: true,
            xy: [0x3e80_0000, 0xbf00_0000],
            z: [0x7fc1_2345; 3],
            status: 0x4501,
        },
        NativeCase {
            name: "unordered-rate",
            requested: REQUEST,
            gates: [1, 1],
            rate: 0x7f81_2345,
            occupied: false,
            accumulator: ZERO,
            fallback_saved: true,
            xy: [0x3e80_0000, 0xbf00_0000],
            z: [0x3fc0_0000, 0x4020_0000, 0x4090_0000],
            status: 0x4501,
        },
        NativeCase {
            name: "occupied",
            requested: REQUEST,
            gates: [1, 1],
            rate: TWO,
            occupied: true,
            accumulator: ONE,
            fallback_saved: false,
            xy: [ZERO, ZERO],
            z: [0x3fe0_0000, 0x4030_0000, 0x4098_0000],
            status: 0x3000,
        },
    ];
    for case in cases {
        let mut actual = state();
        let mut stack = X87Stack::EMPTY;
        if case.occupied {
            stack.fld_m32(ONE);
            stack.fld_m32(ZERO);
        }
        let live = [stack.st[0], stack.st[1]];
        let queried = Cell::new(None);
        let published = Cell::new(None);
        correct_owner_pose_15d60(
            &mut actual,
            &mut stack,
            PoseCorrectionInput {
                requested: case.requested,
                fallback: FALLBACK,
                dt: HALF,
                gate_a: case.gates[0],
                gate_b: case.gates[1],
                normal: NORMAL,
            },
            |stack| {
                queried.set(Some((stack.status, stack.tags)));
                case.rate
            },
            |matrix, stack| published.set(Some((*matrix, stack.status, stack.tags))),
        );
        let xy = case.xy;
        let expected = PoseCorrectionState {
            accumulator: case.accumulator,
            saved_fallback: if case.fallback_saved { FALLBACK } else { SAVED },
            prior: with_translation(matrix(1), [xy[0], xy[1], case.z[1]]),
            current: with_translation(matrix(0), [xy[0], xy[1], case.z[0]]),
            published: with_translation(matrix(2), [xy[0], xy[1], case.z[2]]),
        };
        let tags = if case.occupied { 0x1fff } else { 0xffff };
        let entry_status = if case.occupied { 0x3000 } else { 0 };
        assert_eq!(actual, expected, "{}", case.name);
        assert_eq!(
            queried.get(),
            (case.gates[0] != 0 && case.gates[1] != 0).then_some((entry_status, tags)),
            "{}",
            case.name
        );
        assert_eq!(
            published.get(),
            Some((expected.published, case.status, tags)),
            "{}",
            case.name
        );
        assert_eq!(
            (stack.status, stack.tags),
            (case.status, tags),
            "{}",
            case.name
        );
        if case.occupied {
            assert_eq!([stack.st[0], stack.st[1]], live, "{}", case.name);
        }
    }
}

fn hex(value: &str) -> u32 {
    u32::from_str_radix(value, 16).unwrap_or_else(|error| panic!("invalid hex {value:?}: {error}"))
}

fn words<const N: usize>(value: &str) -> [u32; N] {
    let values: Vec<_> = value.split(',').map(hex).collect();
    values
        .try_into()
        .unwrap_or_else(|v: Vec<u32>| panic!("expected {N} words, got {}", v.len()))
}

#[test]
#[ignore = "requires FPARKAN_POSE_CORRECTION_REPLAY from the original-game capture"]
fn correction_game_replays_native() {
    let path = std::env::var_os("FPARKAN_POSE_CORRECTION_REPLAY")
        .expect("set FPARKAN_POSE_CORRECTION_REPLAY");
    let data = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    let mut lines = data.lines();
    let header = lines
        .next()
        .expect("missing TSV header")
        .trim_start_matches('\u{feff}');
    let columns: HashMap<_, _> = header
        .split('\t')
        .enumerate()
        .map(|(i, name)| (name, i))
        .collect();
    assert_eq!(
        columns.len(),
        header.split('\t').count(),
        "duplicate column"
    );
    let mut count = 0;
    let mut previous_line = 0;
    for row in lines {
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields.len(), columns.len(), "invalid replay row");
        let field = |name: &str| {
            fields[*columns
                .get(name)
                .unwrap_or_else(|| panic!("missing column {name}"))]
        };
        let entry: usize = field("entry_line").parse().unwrap();
        let end: usize = field("return_line").parse().unwrap();
        assert!(
            previous_line < entry && entry < end,
            "unordered lines {entry}, {end}"
        );
        previous_line = entry;
        assert_eq!(hex(field("cw")), 0x007f, "line {entry}: CW");
        let entry_status = hex(field("entry_sw")) as u16;
        let entry_tags = hex(field("entry_tw")) as u16;
        assert_eq!(
            entry_tags, 0xffff,
            "line {entry}: capture must have an empty x87 stack"
        );
        let input = PoseCorrectionInput {
            requested: words(field("requested")),
            fallback: words(field("fallback")),
            dt: hex(field("dt")),
            gate_a: hex(field("gate_a")) as u8,
            gate_b: hex(field("gate_b")) as u8,
            normal: words(field("normal")),
        };
        let mut state = PoseCorrectionState {
            accumulator: hex(field("before_acc")),
            saved_fallback: words(field("before_saved")),
            prior: words(field("before_prior")),
            current: words(field("before_current")),
            published: words(field("before_published")),
        };
        let mut stack = X87Stack {
            status: entry_status,
            tags: entry_tags,
            ..X87Stack::EMPTY
        };
        let queried = Cell::new(None);
        let published = Cell::new(None);
        correct_owner_pose_15d60(
            &mut state,
            &mut stack,
            input,
            |stack| {
                queried.set(Some((stack.status, stack.tags)));
                hex(field("coefficient"))
            },
            |matrix, _| published.set(Some(*matrix)),
        );
        if field("rate_sw").is_empty() {
            assert_eq!(
                queried.get(),
                None,
                "line {entry}: unexpected coefficient query"
            );
        } else {
            assert_eq!(
                queried.get(),
                Some((hex(field("rate_sw")) as u16, hex(field("rate_tw")) as u16)),
                "line {entry}: coefficient query"
            );
        }
        let expected = PoseCorrectionState {
            accumulator: hex(field("after_acc")),
            saved_fallback: words(field("after_saved")),
            prior: words(field("after_prior")),
            current: words(field("after_current")),
            published: words(field("after_published")),
        };
        assert_eq!(state, expected, "line {entry}: owner state");
        assert_eq!(
            published.get(),
            Some(words(field("scene_published"))),
            "line {entry}: scene publication"
        );
        // The scene publisher has its own x87 work. Its condition bits are
        // outside this leaf's callback, while TOP and tags survive.
        assert_eq!(
            (stack.status & 0x3800, stack.tags),
            (
                hex(field("return_sw")) as u16 & 0x3800,
                hex(field("return_tw")) as u16
            ),
            "line {entry}: x87 return stack"
        );
        count += 1;
    }
    assert!(count > 0, "empty pose correction capture");
}

const REQUEST_BYTES: usize = 252;
const RESPONSE_BYTES: usize = 380;

fn write_words(bytes: &mut Vec<u8>, words: &[u32]) {
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
}

fn read_words<const N: usize>(bytes: &[u8]) -> [u32; N] {
    assert_eq!(bytes.len(), N * 4);
    std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()))
}

fn run_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST_BYTES + RESPONSE_BYTES);
    let (request, response) = packet.split_at_mut(REQUEST_BYTES);
    let words = read_words::<62>(&request[..248]);
    let initial_status = u16::from_le_bytes(request[248..250].try_into().unwrap());
    let occupied = u16::from_le_bytes(request[250..252].try_into().unwrap());
    assert!(occupied <= 1 && initial_status & !0x473f == 0);
    let input = PoseCorrectionInput {
        requested: words[0..3].try_into().unwrap(),
        fallback: words[3..6].try_into().unwrap(),
        dt: words[57],
        gate_a: words[58] as u8,
        gate_b: words[59] as u8,
        normal: NORMAL,
    };
    let mut state = PoseCorrectionState {
        saved_fallback: words[6..9].try_into().unwrap(),
        prior: words[9..25].try_into().unwrap(),
        current: words[25..41].try_into().unwrap(),
        published: words[41..57].try_into().unwrap(),
        accumulator: words[60],
    };
    // The native fixture initializes the empty register payloads before the call.
    let mut stack = X87Stack {
        st: std::array::from_fn(|i| {
            let mut value = [0; 10];
            value[0] = i as u8 + 1;
            value[7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
            value
        }),
        ..X87Stack::EMPTY
    };
    if occupied != 0 {
        stack.fld_m32(ONE);
        stack.fld_m32(ZERO);
    }
    stack.status = (stack.status & 0x3800) | initial_status;
    let calls = std::cell::RefCell::new(Vec::new());
    let submitted = Cell::new(None);
    correct_owner_pose_15d60(
        &mut state,
        &mut stack,
        input,
        |stack| {
            calls.borrow_mut().push((1_u32, stack.status));
            words[61]
        },
        |matrix, stack| {
            calls.borrow_mut().push((2_u32, stack.status));
            submitted.set(Some(*matrix));
        },
    );
    let mut output = Vec::with_capacity(RESPONSE_BYTES);
    write_words(&mut output, &[state.accumulator]);
    write_words(&mut output, &state.saved_fallback);
    for matrix in [
        state.prior,
        state.current,
        state.published,
        submitted.get().unwrap(),
    ] {
        write_words(&mut output, &matrix);
    }
    for word in [0x007f, stack.status, stack.tags, 0] {
        output.extend_from_slice(&word.to_le_bytes());
    }
    output.extend_from_slice(stack.st.as_flattened());
    let calls = calls.into_inner();
    write_words(&mut output, &[calls.len() as u32]);
    for (kind, status) in &calls {
        output.extend_from_slice(&kind.to_le_bytes());
        output.extend_from_slice(&status.to_le_bytes());
        output.extend_from_slice(&0_u16.to_le_bytes());
    }
    output.resize(RESPONSE_BYTES, 0);
    response.copy_from_slice(&output);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::path::PathBuf;
    use std::process::Command;

    let executable = std::env::var_os("FPARKAN_POSE_CORRECTION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-correction.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(executable);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST_BYTES, RESPONSE_BYTES, inputs)
}

#[derive(Debug)]
struct Generated {
    vectors: [[u32; 3]; 3],
    matrices: [[u32; 16]; 3],
    gates: [u32; 2],
    dt: u32,
    accumulator: u32,
    coefficient: u32,
    status: u16,
    occupied: bool,
}

fn generated_packet(input: Generated) -> Vec<u8> {
    let mut packet = Vec::with_capacity(REQUEST_BYTES + RESPONSE_BYTES);
    for vector in input.vectors {
        write_words(&mut packet, &vector);
    }
    for matrix in input.matrices {
        write_words(&mut packet, &matrix);
    }
    write_words(
        &mut packet,
        &[
            input.dt,
            input.gates[0],
            input.gates[1],
            input.accumulator,
            input.coefficient,
        ],
    );
    packet.extend_from_slice(&(input.status & 0x473f).to_le_bytes());
    packet.extend_from_slice(&u16::from(input.occupied).to_le_bytes());
    assert_eq!(packet.len(), REQUEST_BYTES);
    packet.resize(REQUEST_BYTES + RESPONSE_BYTES, 0);
    packet
}

fn generated_comparison(seed: u64) {
    use crate::property;
    use proptest::array::{uniform16, uniform2, uniform3};
    use proptest::prelude::*;

    let word = || {
        prop_oneof![
            5 => any::<u32>(),
            3 => any::<u32>().prop_map(|bits| (bits & 0x807f_ffff) | 0x3f00_0000),
            3 => proptest::sample::select(vec![
                0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
                0x3f00_0000, ONE, TWO, 0x7f7f_ffff, 0xff7f_ffff, 0x7f80_0000,
                0xff80_0000, 0x7fc1_2345, 0xffc5_4321, 0x7f81_2345, 0xff81_2345,
            ]),
        ]
        .boxed()
    };
    let gate = || {
        prop_oneof![
            3 => any::<u32>(),
            3 => proptest::sample::select(vec![0, 1, 0x100, 0x101, u32::MAX]),
        ]
        .boxed()
    };
    let strategy = (
        uniform3(uniform3(word())),
        uniform3(uniform16(word())),
        uniform2(gate()),
        (word(), word(), word()),
        (any::<u16>(), any::<bool>(), 0_u8..8),
    )
        .prop_map(
            |(
                mut vectors,
                matrices,
                mut gates,
                (mut dt, mut accumulator, mut coefficient),
                (status, occupied, mode),
            )| {
                // Keep a separate family with known greater, equal and smaller candidates.
                if mode < 5 {
                    vectors[0] = [
                        0x3e80_0000,
                        0xbf00_0000,
                        [0, HALF, 0x3f40_0000, ONE, 0xbf80_0000][mode as usize],
                    ];
                    gates = [1, 1];
                    dt = HALF;
                    accumulator = TWO;
                    coefficient = TWO;
                }
                Generated {
                    vectors,
                    matrices,
                    gates,
                    dt,
                    accumulator,
                    coefficient,
                    status,
                    occupied,
                }
            },
        );
    property::compare(
        "Control.dll RVA 0x15d60",
        seed,
        1024,
        strategy,
        generated_packet,
        original,
        run_packet,
    );
}

#[test]
#[ignore = "requires the 32-bit control-pose-correction.exe and GOG DLLs"]
fn correction_generated_matches_original() {
    generated_comparison(crate::property::seed(0x15d60));
    generated_comparison(crate::property::seed(0x15d61));
}
