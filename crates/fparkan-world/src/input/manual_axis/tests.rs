use super::*;

mod dispatch;

#[path = "../../../../../tools/oracle/property.rs"]
mod property;

const REQUEST: usize = 33 * 4;
const RESPONSE: usize = 23 * 4;

fn evaluate(input: [u32; 33]) -> [u32; 23] {
    assert!(input[23] <= 255 && input[27] <= 255 && input[31] <= 1);
    let mut row = ManualAxisRow {
        scan: input[0],
        transition_kind: input[1],
        command: input[2],
        value: input[3],
        baseline: input[4],
        duration: input[5],
        active: input[6],
        started: input[7],
    };
    let original = row;
    let manager = ManualAxisManager {
        command_19_20: ManualAxisOverride {
            enabled: input[23] as u8,
            baseline: input[24],
            magnitude: input[25],
            duration: input[26],
        },
        command_4: ManualAxisOverride {
            enabled: input[27] as u8,
            baseline: input[28],
            magnitude: input[29],
            duration: input[30],
        },
    };
    let sources = ManualAxisSources {
        now_ms: input[9],
        filtered: [input[10], input[11]],
        mouse_sign: [input[12], input[13]],
        joystick: std::array::from_fn(|i| input[14 + i] as i32),
        joystick_sign: [input[20], input[21]],
        joystick_sensitivity: input[22],
    };
    let mut stack = X87Stack::EMPTY;
    if input[31] != 0 {
        stack.fld_m32(input[32]);
    }
    manual_axis_value_10a50(&mut row, input[8], &manager, &sources, &mut stack);
    assert_eq!(
        row,
        ManualAxisRow {
            active: row.active,
            ..original
        }
    );
    let mut output = [0; 23];
    output[0] = row.active;
    output[1] = 0x007f_0000 | u32::from(stack.status);
    output[2] = u32::from(stack.tags);
    let registers: Vec<u8> = stack.st.into_iter().flatten().collect();
    for (word, bytes) in output[3..].iter_mut().zip(registers.chunks_exact(4)) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    output
}

fn packet(input: [u32; 33]) -> Vec<u8> {
    let mut bytes: Vec<_> = input.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let input =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    for (chunk, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(evaluate(input)) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_AXIS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/ai-manual-axis/world3d_manual_axis.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg("value").arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn native_vectors() {
    for &(name, input, expected) in FIXED {
        assert_eq!(evaluate(input), expected, "{name}, input {input:08x?}");
    }
}

#[test]
#[ignore = "requires the GOG World3D.dll and standalone x86 manual-axis oracle"]
fn fixed_matches_original() {
    let inputs: Vec<_> = FIXED.iter().map(|(_, input, _)| packet(*input)).collect();
    for (input, (code, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code);
        assert_eq!(actual, expected, "input {input:02x?}");
    }
}

#[test]
#[ignore = "requires the GOG World3D.dll and standalone x86 manual-axis oracle"]
fn generated_matches_original() {
    use proptest::{
        array::{uniform2, uniform3, uniform6},
        prelude::*,
    };

    let scalar = || {
        prop_oneof![
            3 => any::<u32>(),
            6 => any::<u32>().prop_map(|v| (v & 0x807f_ffff) | 0x3f00_0000),
            5 => proptest::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001,
                0x007f_ffff, 0x0080_0000, 0x3c23_d70a, 0x3f7f_be77, 0xbf7f_be77,
                0x3f80_0000, 0xbf80_0000, 0x7f7f_ffff, 0xff7f_ffff, 0x7f80_0000,
                0xff80_0000, 0x7fc1_2345, 0xffc5_4321, 0x7f81_2345, 0xff81_2345]),
        ]
        .boxed()
    };
    let scan = prop_oneof![
        6 => proptest::sample::select(vec![0x1fe, 0x1ff, 0x24e, 0x24f, 0x250, 0x251, 0x252, 0x253]),
        4 => proptest::sample::select(vec![0, 0x1fd, 0x200, 0x24d, 0x254, u32::MAX]),
        1 => any::<u32>(),
    ];
    let timing = prop_oneof![3 => any::<u32>(), 5 => 0u32..2000, 3 => proptest::sample::select(vec![0, 1, 99, 100, 101, 0x8000_0000, u32::MAX])];
    let strategy = (
        scan,
        (
            0u32..4,
            proptest::sample::select(vec![0, 4, 5, 6, 19, 20, u32::MAX]),
        ),
        uniform3(scalar()),
        (timing.clone(), timing.clone(), any::<u32>()),
        (
            uniform2(scalar()),
            uniform2(scalar()),
            uniform2(scalar()),
            scalar(),
        ),
        uniform6(any::<u32>()),
        (
            (any::<u8>(), uniform2(scalar()), timing.clone()),
            (any::<u8>(), uniform2(scalar()), timing),
        ),
        (any::<bool>(), scalar(), any::<u32>()),
    );
    for seed in [property::seed(0x10a50), 0, u64::MAX] {
        property::compare(
            "World3D.dll RVA 0x10a50",
            seed,
            1024,
            strategy.clone(),
            |(
                scan,
                (kind, command),
                values,
                (duration, elapsed, started),
                (filtered, mouse_sign, joystick_sign, sensitivity),
                joystick,
                ((enabled19, words19, duration19), (enabled4, words4, duration4)),
                (seeded, seed, active),
            )| {
                packet([
                    scan,
                    kind,
                    command,
                    values[0],
                    values[1],
                    duration,
                    active,
                    started,
                    values[2],
                    started.wrapping_add(elapsed),
                    filtered[0],
                    filtered[1],
                    mouse_sign[0],
                    mouse_sign[1],
                    joystick[0],
                    joystick[1],
                    joystick[2],
                    joystick[3],
                    joystick[4],
                    joystick[5],
                    joystick_sign[0],
                    joystick_sign[1],
                    sensitivity,
                    u32::from(enabled19),
                    words19[0],
                    words19[1],
                    duration19,
                    u32::from(enabled4),
                    words4[0],
                    words4[1],
                    duration4,
                    u32::from(seeded),
                    seed,
                ])
            },
            native,
            run_packet,
        );
    }
}

// Native World3D.dll 0x10a50, including all x87 register payloads.
const fn fixed_input(changes: &[(usize, u32)]) -> [u32; 33] {
    let mut words = [
        0x00000200, 0x00000001, 0x00000005, 0x3f000000, 0x3e800000, 0x00000064, 0x87654321,
        0x00000064, 0x3e800000, 0x0000007d, 0x42c80000, 0xc2c80000, 0x3f800000, 0xbf800000,
        0x00000019, 0xffffffe7, 0x00000003, 0x0000ffff, 0x0000002a, 0xffffffd6, 0x3f800000,
        0xbf800000, 0x3f800000, 0x00000000, 0x3e000000, 0x3f400000, 0x00000064, 0x00000000,
        0x3e800000, 0x3f000000, 0x00000064, 0x00000000, 0x00000000,
    ];
    let mut i = 0;
    while i < changes.len() {
        words[changes[i].0] = changes[i].1;
        i += 1;
    }
    words
}
const fn fixed_output(changes: &[(usize, u32)]) -> [u32; 23] {
    let mut words = [0; 23];
    let mut i = 0;
    while i < changes.len() {
        words[changes[i].0] = changes[i].1;
        i += 1;
    }
    words
}
#[rustfmt::skip]
const FIXED: &[(&str, [u32; 33], [u32; 23])] = &[
    ("mouse-1fe-zero", fixed_input(&[(0, 0x000001fe), (10, 0x00000000), (11, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff)])),
    ("mouse-1fe-negative-zero", fixed_input(&[(0, 0x000001fe), (10, 0x80000000), (11, 0x80000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff), (5, 0x00008000)])),
    ("mouse-1fe-positive", fixed_input(&[(0, 0x000001fe), (11, 0x42c80000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999a00), (5, 0x00003ffd)])),
    ("mouse-1fe-negative", fixed_input(&[(0, 0x000001fe), (10, 0xc2c80000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999a00), (5, 0x0000bffd)])),
    ("mouse-1fe-clamp-positive", fixed_input(&[(0, 0x000001fe), (10, 0x447a0000), (11, 0x447a0000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe)])),
    ("mouse-1fe-clamp-negative", fixed_input(&[(0, 0x000001fe), (10, 0xc47a0000), (11, 0xc47a0000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bffe)])),
    ("mouse-1fe-infinity", fixed_input(&[(0, 0x000001fe), (10, 0x7f800000), (11, 0x7f800000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe)])),
    ("mouse-1fe-negative-infinity", fixed_input(&[(0, 0x000001fe), (10, 0xff800000), (11, 0xff800000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3900), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bffe)])),
    ("mouse-1fe-qnan", fixed_input(&[(0, 0x000001fe), (10, 0x7fc01234), (11, 0x7fc01234)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x00007fff)])),
    ("mouse-1fe-snan", fixed_input(&[(0, 0x000001fe), (10, 0xff801234), (11, 0xff801234)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x0000ffff)])),
    ("mouse-1fe-denormal", fixed_input(&[(0, 0x000001fe), (10, 0x00000001), (11, 0x00000001)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3802), (2, 0x00003fff), (4, 0xc49ba600), (5, 0x00003f61)])),
    ("mouse-1ff-zero", fixed_input(&[(0, 0x000001ff), (10, 0x00000000), (11, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff), (5, 0x00008000)])),
    ("mouse-1ff-negative-zero", fixed_input(&[(0, 0x000001ff), (10, 0x80000000), (11, 0x80000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff)])),
    ("mouse-1ff-positive", fixed_input(&[(0, 0x000001ff), (11, 0x42c80000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999a00), (5, 0x0000bffd)])),
    ("mouse-1ff-negative", fixed_input(&[(0, 0x000001ff), (10, 0xc2c80000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999a00), (5, 0x00003ffd)])),
    ("mouse-1ff-clamp-positive", fixed_input(&[(0, 0x000001ff), (10, 0x447a0000), (11, 0x447a0000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bffe)])),
    ("mouse-1ff-clamp-negative", fixed_input(&[(0, 0x000001ff), (10, 0xc47a0000), (11, 0xc47a0000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe)])),
    ("mouse-1ff-infinity", fixed_input(&[(0, 0x000001ff), (10, 0x7f800000), (11, 0x7f800000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bffe)])),
    ("mouse-1ff-negative-infinity", fixed_input(&[(0, 0x000001ff), (10, 0xff800000), (11, 0xff800000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3900), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe)])),
    ("mouse-1ff-qnan", fixed_input(&[(0, 0x000001ff), (10, 0x7fc01234), (11, 0x7fc01234)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x00007fff)])),
    ("mouse-1ff-snan", fixed_input(&[(0, 0x000001ff), (10, 0xff801234), (11, 0xff801234)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x0000ffff)])),
    ("mouse-1ff-denormal", fixed_input(&[(0, 0x000001ff), (10, 0x00000001), (11, 0x00000001)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3802), (2, 0x00003fff), (4, 0xc49ba600), (5, 0x0000bf61)])),
    ("mouse-limit-00000000--2", fixed_input(&[(0, 0x000001fe), (10, 0x4326aaa9)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe)])),
    ("mouse-limit-80000000--2", fixed_input(&[(0, 0x000001fe), (10, 0xc326aaa9)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bffe)])),
    ("mouse-limit-00000000--1", fixed_input(&[(0, 0x000001fe), (10, 0x4326aaaa)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe)])),
    ("mouse-limit-80000000--1", fixed_input(&[(0, 0x000001fe), (10, 0xc326aaaa)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bffe)])),
    ("mouse-limit-00000000-0", fixed_input(&[(0, 0x000001fe), (10, 0x4326aaab)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe)])),
    ("mouse-limit-80000000-0", fixed_input(&[(0, 0x000001fe), (10, 0xc326aaab)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bffe)])),
    ("mouse-limit-00000000-1", fixed_input(&[(0, 0x000001fe), (10, 0x4326aaac)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe)])),
    ("mouse-limit-80000000-1", fixed_input(&[(0, 0x000001fe), (10, 0xc326aaac)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bffe)])),
    ("mouse-limit-00000000-2", fixed_input(&[(0, 0x000001fe), (10, 0x4326aaad)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe)])),
    ("mouse-limit-80000000-2", fixed_input(&[(0, 0x000001fe), (10, 0xc326aaad)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bffe)])),
    ("joystick-0-positive", fixed_input(&[(0, 0x0000024e), (14, 0x0000000f)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x00003ffb)])),
    ("joystick-0-negative", fixed_input(&[(0, 0x0000024e), (14, 0xfffffff1)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x0000bffb)])),
    ("joystick-0-max", fixed_input(&[(0, 0x0000024e), (14, 0x7fffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003fff)])),
    ("joystick-0-min", fixed_input(&[(0, 0x0000024e), (14, 0x80000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3900), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-0-zero", fixed_input(&[(0, 0x0000024e), (14, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff)])),
    ("joystick-1-positive", fixed_input(&[(0, 0x0000024f), (15, 0x0000000f)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x0000bffb)])),
    ("joystick-1-negative", fixed_input(&[(0, 0x0000024f), (15, 0xfffffff1)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x00003ffb)])),
    ("joystick-1-max", fixed_input(&[(0, 0x0000024f), (15, 0x7fffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-1-min", fixed_input(&[(0, 0x0000024f), (15, 0x80000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003fff)])),
    ("joystick-1-zero", fixed_input(&[(0, 0x0000024f), (15, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff), (5, 0x00008000)])),
    ("joystick-2-positive", fixed_input(&[(0, 0x00000250), (16, 0x0000000f)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x00003ffb)])),
    ("joystick-2-negative", fixed_input(&[(0, 0x00000250), (16, 0xfffffff1)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x0000bffb)])),
    ("joystick-2-max", fixed_input(&[(0, 0x00000250), (16, 0x7fffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003fff)])),
    ("joystick-2-min", fixed_input(&[(0, 0x00000250), (16, 0x80000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3900), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-2-zero", fixed_input(&[(0, 0x00000250), (16, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff)])),
    ("joystick-3-positive", fixed_input(&[(0, 0x00000251), (17, 0x0000000f)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-3-negative", fixed_input(&[(0, 0x00000251), (17, 0xfffffff1)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-3-max", fixed_input(&[(0, 0x00000251), (17, 0x7fffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003fff)])),
    ("joystick-3-min", fixed_input(&[(0, 0x00000251), (17, 0x80000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003fff)])),
    ("joystick-3-zero", fixed_input(&[(0, 0x00000251), (17, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-4-positive", fixed_input(&[(0, 0x00000252), (18, 0x0000000f)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x00003ffb)])),
    ("joystick-4-negative", fixed_input(&[(0, 0x00000252), (18, 0xfffffff1)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x0000bffb)])),
    ("joystick-4-max", fixed_input(&[(0, 0x00000252), (18, 0x7fffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003fff)])),
    ("joystick-4-min", fixed_input(&[(0, 0x00000252), (18, 0x80000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3900), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-4-zero", fixed_input(&[(0, 0x00000252), (18, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff)])),
    ("joystick-5-positive", fixed_input(&[(0, 0x00000253), (19, 0x0000000f)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x00003ffb)])),
    ("joystick-5-negative", fixed_input(&[(0, 0x00000253), (19, 0xfffffff1)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x99999900), (5, 0x0000bffb)])),
    ("joystick-5-max", fixed_input(&[(0, 0x00000253), (19, 0x7fffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003fff)])),
    ("joystick-5-min", fixed_input(&[(0, 0x00000253), (19, 0x80000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3900), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-5-zero", fixed_input(&[(0, 0x00000253), (19, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff)])),
    ("joystick-251-adjust-0000ffff", fixed_input(&[(0, 0x00000251)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff)])),
    ("joystick-251-adjust-00010000", fixed_input(&[(0, 0x00000251), (17, 0x00010000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xa3d70a00), (5, 0x00003ff7)])),
    ("joystick-251-adjust-00000000", fixed_input(&[(0, 0x00000251), (17, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3920), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-251-adjust-8000ffff", fixed_input(&[(0, 0x00000251), (17, 0x8000ffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3900), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("joystick-251-adjust-ffffffff", fixed_input(&[(0, 0x00000251), (17, 0xffffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3900), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("default-zero-duration-zero", fixed_input(&[(3, 0x00000000), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff)])),
    ("default-zero-duration-neg-zero", fixed_input(&[(3, 0x80000000), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00007fff), (5, 0x00008000)])),
    ("default-zero-duration-above", fixed_input(&[(3, 0x3f7fbe78), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003fff)])),
    ("default-zero-duration-equal", fixed_input(&[(3, 0x3f7fbe77), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xffbe7700), (5, 0x00003ffe)])),
    ("default-zero-duration-below", fixed_input(&[(3, 0x3f7fbe76), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xffbe7600), (5, 0x00003ffe)])),
    ("default-zero-duration-negative-above", fixed_input(&[(3, 0xbf7fbe78), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3900), (2, 0x00003fff), (4, 0x80000000), (5, 0x0000bfff)])),
    ("default-zero-duration-negative-equal", fixed_input(&[(3, 0xbf7fbe77), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7800), (2, 0x00003fff), (4, 0xffbe7700), (5, 0x0000bffe)])),
    ("default-zero-duration-negative-below", fixed_input(&[(3, 0xbf7fbe76), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xffbe7600), (5, 0x0000bffe)])),
    ("default-zero-duration-qnan", fixed_input(&[(3, 0x7fc01234), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x00007fff)])),
    ("default-zero-duration-snan", fixed_input(&[(3, 0xff801234), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x0000ffff)])),
    ("default-zero-duration-infinity", fixed_input(&[(3, 0x7f800000), (5, 0x00000000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003fff)])),
    ("override-19-3f000000", fixed_input(&[(2, 0x00000013), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x90000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffa8000)])),
    ("override-19-bf000000", fixed_input(&[(2, 0x00000013), (3, 0xbf000000), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xe0000000), (5, 0x00003ffc), (19, 0x80000000), (20, 0x00003fff), (22, 0x3ffa8000)])),
    ("override-19-80000000", fixed_input(&[(2, 0x00000013), (3, 0x80000000), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x90000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffa8000)])),
    ("override-19-7fc01234", fixed_input(&[(2, 0x00000013), (3, 0x7fc01234), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00003fff), (4, 0xe0000000), (5, 0x00003ffc), (19, 0x80000000), (20, 0x00003fff), (22, 0x3ffa8000)])),
    ("override-19-ff801234", fixed_input(&[(2, 0x00000013), (3, 0xff801234), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00003fff), (4, 0xe0000000), (5, 0x00003ffc), (19, 0x80000000), (20, 0x00003fff), (22, 0x3ffa8000)])),
    ("override-20-3f000000", fixed_input(&[(2, 0x00000014), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x90000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffa8000)])),
    ("override-20-bf000000", fixed_input(&[(2, 0x00000014), (3, 0xbf000000), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xe0000000), (5, 0x00003ffc), (19, 0x80000000), (20, 0x00003fff), (22, 0x3ffa8000)])),
    ("override-20-80000000", fixed_input(&[(2, 0x00000014), (3, 0x80000000), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x90000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffa8000)])),
    ("override-20-7fc01234", fixed_input(&[(2, 0x00000014), (3, 0x7fc01234), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00003fff), (4, 0xe0000000), (5, 0x00003ffc), (19, 0x80000000), (20, 0x00003fff), (22, 0x3ffa8000)])),
    ("override-20-ff801234", fixed_input(&[(2, 0x00000014), (3, 0xff801234), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00003fff), (4, 0xe0000000), (5, 0x00003ffc), (19, 0x80000000), (20, 0x00003fff), (22, 0x3ffa8000)])),
    ("override-4-3f000000", fixed_input(&[(2, 0x00000004), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xa0000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffd), (22, 0x3ffb8000)])),
    ("override-4-bf000000", fixed_input(&[(2, 0x00000004), (3, 0xbf000000), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffc), (19, 0xc0000000), (20, 0x00003ffe), (22, 0x3ffb8000)])),
    ("override-4-80000000", fixed_input(&[(2, 0x00000004), (3, 0x80000000), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xa0000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffd), (22, 0x3ffb8000)])),
    ("override-4-7fc01234", fixed_input(&[(2, 0x00000004), (3, 0x7fc01234), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffc), (19, 0xc0000000), (20, 0x00003ffe), (22, 0x3ffb8000)])),
    ("override-4-ff801234", fixed_input(&[(2, 0x00000004), (3, 0xff801234), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffc), (19, 0xc0000000), (20, 0x00003ffe), (22, 0x3ffb8000)])),
    ("override-5-3f000000", fixed_input(&[(23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xa0000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffd), (22, 0x3ffb8000)])),
    ("override-5-bf000000", fixed_input(&[(3, 0xbf000000), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffc), (19, 0xc0000000), (20, 0x00003ffe), (22, 0x3ffb8000)])),
    ("override-5-80000000", fixed_input(&[(3, 0x80000000), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffc), (19, 0x80000000), (20, 0x00003ffd), (22, 0x3ffb8000)])),
    ("override-5-7fc01234", fixed_input(&[(3, 0x7fc01234), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffc), (19, 0xc0123400), (20, 0x0000ffff), (22, 0x3ffb8000)])),
    ("override-5-ff801234", fixed_input(&[(3, 0xff801234), (23, 0x00000002), (27, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffc), (19, 0xc0123400), (20, 0x00007fff), (22, 0x3ffb8000)])),
    ("timed-0-start", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0x3f000000), (9, 0x00000064)]), fixed_output(&[(1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-0-middle", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0x3f000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffd8000)])),
    ("timed-0-near-end", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c7)]), fixed_output(&[(1, 0x007f3920), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (22, 0x3ff8a3d7)])),
    ("timed-0-end", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c8)]), fixed_output(&[(1, 0x007f3900), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe)])),
    ("timed-0-past", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c9)]), fixed_output(&[(1, 0x007f3920), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe)])),
    ("timed-0-wrap", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0x3f000000), (7, 0xfffffffe), (9, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xb9999a00), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (21, 0x34000000), (22, 0x3ffdf333)])),
    ("timed-0-negative-duration", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0x3f000000), (5, 0xffffffff), (9, 0x00000065)]), fixed_output(&[(1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3fff8000)])),
    ("timed-0-signed-duration-min", fixed_input(&[(1, 0x00000000), (3, 0x3e800000), (4, 0x3f000000), (5, 0x80000000), (7, 0x00000000), (8, 0x3f400000), (9, 0xffffffff)]), fixed_output(&[(1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3fffc000)])),
    ("timed-0-overshoot", fixed_input(&[(1, 0x00000000), (3, 0x3e99999a), (4, 0x40000000), (9, 0x00000096)]), fixed_output(&[(1, 0x007f3800), (2, 0x00003fff), (4, 0x99999a00), (5, 0x00003ffd), (19, 0xccccd000), (20, 0x00003ffa), (22, 0x3fff8000)])),
    ("timed-0-undershoot", fixed_input(&[(1, 0x00000000), (3, 0x3e800000), (4, 0x3dcccccd), (8, 0x3f400000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xb3333300), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (21, 0xd0000000), (22, 0x3ffacccc)])),
    ("timed-0-unordered-target", fixed_input(&[(1, 0x00000000), (3, 0x7fc01234), (4, 0x3f000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00007fff), (19, 0xc0123400), (20, 0x0000ffff), (22, 0x3ffd8000)])),
    ("timed-0-unordered-previous", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0x3f000000), (8, 0x7f801234), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x00007fff), (19, 0xc0123400), (20, 0x0000ffff), (21, 0x34000000), (22, 0xffffc012)])),
    ("timed-0-unordered-baseline", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0xff801234), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x0000ffff), (19, 0x80000000), (20, 0x00003ffe), (21, 0x34000000), (22, 0x7fffc012)])),
    ("timed-1-start", fixed_input(&[(3, 0x3f400000), (4, 0x3f000000), (9, 0x00000064)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe)])),
    ("timed-1-middle", fixed_input(&[(3, 0x3f400000), (4, 0x3f000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffd8000)])),
    ("timed-1-near-end", fixed_input(&[(3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c7)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xbeb85200), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (21, 0xa4000000), (22, 0x3ffdfd70)])),
    ("timed-1-end", fixed_input(&[(3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c8)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-1-past", fixed_input(&[(3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c9)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-1-wrap", fixed_input(&[(3, 0x3f400000), (4, 0x3f000000), (7, 0xfffffffe), (9, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x8ccccd00), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (21, 0xd0000000), (22, 0x3ff9cccc)])),
    ("timed-1-negative-duration", fixed_input(&[(3, 0x3f400000), (4, 0x3f000000), (5, 0xffffffff), (9, 0x00000065)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-1-signed-duration-min", fixed_input(&[(3, 0x3e800000), (4, 0x3f000000), (5, 0x80000000), (7, 0x00000000), (8, 0x3f400000), (9, 0xffffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3fff8000)])),
    ("timed-1-overshoot", fixed_input(&[(3, 0x3e99999a), (4, 0x40000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x99999a00), (5, 0x00003ffd), (19, 0xccccd000), (20, 0x00003ffa), (22, 0x3fff8000)])),
    ("timed-1-undershoot", fixed_input(&[(3, 0x3e800000), (4, 0x3dcccccd), (8, 0x3f400000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xb3333300), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (21, 0xd0000000), (22, 0x3ffacccc)])),
    ("timed-1-unordered-target", fixed_input(&[(3, 0x7fc01234), (4, 0x3f000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00007fff), (19, 0xc0123400), (20, 0x0000ffff), (22, 0x3ffd8000)])),
    ("timed-1-unordered-previous", fixed_input(&[(3, 0x3f400000), (4, 0x3f000000), (8, 0x7f801234), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x00007fff), (19, 0xc0123400), (20, 0x0000ffff), (21, 0x34000000), (22, 0xffffc012)])),
    ("timed-1-unordered-baseline", fixed_input(&[(3, 0x3f400000), (4, 0xff801234), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x0000ffff), (19, 0x80000000), (20, 0x00003ffe), (21, 0x34000000), (22, 0x7fffc012)])),
    ("timed-2-start", fixed_input(&[(1, 0x00000002), (3, 0x3f400000), (4, 0x3f000000), (9, 0x00000064)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe)])),
    ("timed-2-middle", fixed_input(&[(1, 0x00000002), (3, 0x3f400000), (4, 0x3f000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffd8000)])),
    ("timed-2-near-end", fixed_input(&[(1, 0x00000002), (3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c7)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xbeb85200), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (21, 0xa4000000), (22, 0x3ffdfd70)])),
    ("timed-2-end", fixed_input(&[(1, 0x00000002), (3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c8)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-2-past", fixed_input(&[(1, 0x00000002), (3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c9)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-2-wrap", fixed_input(&[(1, 0x00000002), (3, 0x3f400000), (4, 0x3f000000), (7, 0xfffffffe), (9, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x8ccccd00), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (21, 0xd0000000), (22, 0x3ff9cccc)])),
    ("timed-2-negative-duration", fixed_input(&[(1, 0x00000002), (3, 0x3f400000), (4, 0x3f000000), (5, 0xffffffff), (9, 0x00000065)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-2-signed-duration-min", fixed_input(&[(1, 0x00000002), (3, 0x3e800000), (4, 0x3f000000), (5, 0x80000000), (7, 0x00000000), (8, 0x3f400000), (9, 0xffffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3fff8000)])),
    ("timed-2-overshoot", fixed_input(&[(1, 0x00000002), (3, 0x3e99999a), (4, 0x40000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x99999a00), (5, 0x00003ffd), (19, 0xccccd000), (20, 0x00003ffa), (22, 0x3fff8000)])),
    ("timed-2-undershoot", fixed_input(&[(1, 0x00000002), (3, 0x3e800000), (4, 0x3dcccccd), (8, 0x3f400000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xb3333300), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (21, 0xd0000000), (22, 0x3ffacccc)])),
    ("timed-2-unordered-target", fixed_input(&[(1, 0x00000002), (3, 0x7fc01234), (4, 0x3f000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00007fff), (19, 0xc0123400), (20, 0x0000ffff), (22, 0x3ffd8000)])),
    ("timed-2-unordered-previous", fixed_input(&[(1, 0x00000002), (3, 0x3f400000), (4, 0x3f000000), (8, 0x7f801234), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x00007fff), (19, 0xc0123400), (20, 0x0000ffff), (21, 0x34000000), (22, 0xffffc012)])),
    ("timed-2-unordered-baseline", fixed_input(&[(1, 0x00000002), (3, 0x3f400000), (4, 0xff801234), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x0000ffff), (19, 0x80000000), (20, 0x00003ffe), (21, 0x34000000), (22, 0x7fffc012)])),
    ("timed-4294967295-start", fixed_input(&[(1, 0xffffffff), (3, 0x3f400000), (4, 0x3f000000), (9, 0x00000064)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe)])),
    ("timed-4294967295-middle", fixed_input(&[(1, 0xffffffff), (3, 0x3f400000), (4, 0x3f000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffd8000)])),
    ("timed-4294967295-near-end", fixed_input(&[(1, 0xffffffff), (3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c7)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xbeb85200), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (21, 0xa4000000), (22, 0x3ffdfd70)])),
    ("timed-4294967295-end", fixed_input(&[(1, 0xffffffff), (3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c8)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-4294967295-past", fixed_input(&[(1, 0xffffffff), (3, 0x3f400000), (4, 0x3f000000), (9, 0x000000c9)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-4294967295-wrap", fixed_input(&[(1, 0xffffffff), (3, 0x3f400000), (4, 0x3f000000), (7, 0xfffffffe), (9, 0x00000003)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x8ccccd00), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (21, 0xd0000000), (22, 0x3ff9cccc)])),
    ("timed-4294967295-negative-duration", fixed_input(&[(1, 0xffffffff), (3, 0x3f400000), (4, 0x3f000000), (5, 0xffffffff), (9, 0x00000065)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0xc0000000), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffe8000)])),
    ("timed-4294967295-signed-duration-min", fixed_input(&[(1, 0xffffffff), (3, 0x3e800000), (4, 0x3f000000), (5, 0x80000000), (7, 0x00000000), (8, 0x3f400000), (9, 0xffffffff)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0x80000000), (5, 0x00003ffd), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3fff8000)])),
    ("timed-4294967295-overshoot", fixed_input(&[(1, 0xffffffff), (3, 0x3e99999a), (4, 0x40000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3800), (2, 0x00003fff), (4, 0x99999a00), (5, 0x00003ffd), (19, 0xccccd000), (20, 0x00003ffa), (22, 0x3fff8000)])),
    ("timed-4294967295-undershoot", fixed_input(&[(1, 0xffffffff), (3, 0x3e800000), (4, 0x3dcccccd), (8, 0x3f400000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3820), (2, 0x00003fff), (4, 0xb3333300), (5, 0x00003ffe), (19, 0x80000000), (20, 0x00003ffe), (21, 0xd0000000), (22, 0x3ffacccc)])),
    ("timed-4294967295-unordered-target", fixed_input(&[(1, 0xffffffff), (3, 0x7fc01234), (4, 0x3f000000), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3801), (2, 0x00007fff), (19, 0xc0123400), (20, 0x0000ffff), (22, 0x3ffd8000)])),
    ("timed-4294967295-unordered-previous", fixed_input(&[(1, 0xffffffff), (3, 0x3f400000), (4, 0x3f000000), (8, 0x7f801234), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x00007fff), (19, 0xc0123400), (20, 0x0000ffff), (21, 0x34000000), (22, 0xffffc012)])),
    ("timed-4294967295-unordered-baseline", fixed_input(&[(1, 0xffffffff), (3, 0x3f400000), (4, 0xff801234), (9, 0x00000096)]), fixed_output(&[(0, 0x87654321), (1, 0x007f7d01), (2, 0x0000bfff), (4, 0xc0123400), (5, 0x0000ffff), (19, 0x80000000), (20, 0x00003ffe), (21, 0x34000000), (22, 0x7fffc012)])),
    ("mouse-1fe-positive-seeded", fixed_input(&[(0, 0x000001fe), (11, 0x42c80000), (31, 0x00000001), (32, 0xbf400000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3020), (2, 0x00000fff), (4, 0x99999a00), (5, 0x00003ffd), (7, 0xbffec000)])),
    ("joystick-3-max-seeded", fixed_input(&[(0, 0x00000251), (17, 0x7fffffff), (31, 0x00000001), (32, 0xbf400000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3020), (2, 0x00000fff), (4, 0x80000000), (5, 0x00003fff), (7, 0xbffec000)])),
    ("timed-0-middle-seeded", fixed_input(&[(1, 0x00000000), (3, 0x3f400000), (4, 0x3f000000), (9, 0x00000096), (31, 0x00000001), (32, 0xbf400000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3000), (2, 0x00000fff), (4, 0x80000000), (5, 0x00003ffe), (7, 0xbffec000), (19, 0x80000000), (20, 0x00003ffe), (22, 0x3ffd8000)])),
    ("override-19-7fc01234-seeded", fixed_input(&[(2, 0x00000013), (3, 0x7fc01234), (23, 0x00000002), (27, 0x00000003), (31, 0x00000001), (32, 0xbf400000)]), fixed_output(&[(0, 0x87654321), (1, 0x007f3001), (2, 0x00000fff), (4, 0xe0000000), (5, 0x00003ffc), (7, 0xbffec000), (19, 0x80000000), (20, 0x00003fff), (22, 0x3ffa8000)])),
];
