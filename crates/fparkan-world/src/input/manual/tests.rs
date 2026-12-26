use super::*;

#[cfg(test)]
#[path = "../../../../../tools/oracle/property.rs"]
mod property;

const REQUEST: usize = 22 * 4;
const RESPONSE: usize = 38 * 4;

fn evaluate(words: [u32; 22]) -> [u32; 38] {
    assert!(words[20] <= 1);
    let mut input = InputSnapshot {
        active: words[0],
        mouse_state: words[1],
        mouse_shift: [words[2] as i32, words[3] as i32, words[4] as i32],
        ..InputSnapshot::default()
    };
    let mut state = ManualMouseState {
        last_ms: words[5],
        pending: [words[6] as i32, words[7] as i32, words[8] as i32],
        committed: [words[9] as i32, words[10] as i32, words[11] as i32],
        publish_flag: words[12],
        had_xy_motion: words[13],
        history: [words[14], words[15]],
        filtered: [words[16], words[17]],
    };
    let elapsed = if input.active != 0 { words[19] } else { 0 };
    let now = state.last_ms.wrapping_add(elapsed);
    let mut stack = X87Stack::EMPTY;
    if words[20] != 0 {
        stack.fld_m32(words[21]);
    }
    manual_mouse_cadence_f100(&mut input, &mut state, now, words[18], &mut stack);
    let mut result = [0; 38];
    result[..18].copy_from_slice(&[
        elapsed,
        input.mouse_state,
        state.last_ms,
        state.pending[0] as u32,
        state.pending[1] as u32,
        state.pending[2] as u32,
        state.committed[0] as u32,
        state.committed[1] as u32,
        state.committed[2] as u32,
        state.publish_flag,
        state.had_xy_motion,
        state.history[0],
        state.history[1],
        state.filtered[0],
        state.filtered[1],
        0x007f,
        u32::from(stack.status),
        u32::from(stack.tags),
    ]);
    for (slot, bytes) in result[18..]
        .iter_mut()
        .zip(stack.st.as_flattened().chunks_exact(4))
    {
        *slot = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    result
}

fn packet(words: [u32; 22]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let words =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    for (slot, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(evaluate(words)) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_WORLD_MOUSE_CADENCE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/warbot-turret/world3d-mouse-cadence.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn sample() -> (InputSnapshot, ManualMouseState, X87Stack) {
    (
        InputSnapshot::default(),
        ManualMouseState::default(),
        X87Stack::EMPTY,
    )
}

#[test]
fn stock_motion_crosses_the_25_ms_boundary() {
    let (mut input, mut state, mut stack) = sample();
    let sensitivity = 0x3f80_0000;
    input.mouse_shift = [100, 100, 0];
    manual_mouse_cadence_f100(&mut input, &mut state, 40, sensitivity, &mut stack);
    assert_eq!(input.mouse_state, 1);
    assert_eq!(state.last_ms, 40);
    assert_eq!(state.pending, [0; 3]);
    assert_eq!(state.committed, [100, 100, 0]);
    assert_eq!((state.publish_flag, state.had_xy_motion), (0, 1));
    assert_eq!(state.filtered, [0x42be_0000, 0x42e4_0001]);
    assert_eq!(state.history, state.filtered);

    input.mouse_shift = [0; 3];
    manual_mouse_cadence_f100(&mut input, &mut state, 65, sensitivity, &mut stack);
    assert_eq!(state.committed, [100, 100, 0]);
    assert_eq!(state.publish_flag, 1);
    assert_eq!(state.filtered, [0x42c7_8000, 0x42ef_6667]);
    assert_eq!(state.history, state.filtered);
    assert_eq!(input.mouse_state, 1);

    manual_mouse_cadence_f100(&mut input, &mut state, 91, sensitivity, &mut stack);
    assert_eq!(state.committed, [0; 3]);
    assert_eq!(state.filtered, [0; 2]);
    assert_eq!(state.history, [0; 2]);
    assert_eq!(
        (state.publish_flag, state.had_xy_motion, input.mouse_state),
        (0, 0, 1)
    );
    let old_stack = stack;
    manual_mouse_cadence_f100(&mut input, &mut state, 116, sensitivity, &mut stack);
    assert_eq!(
        (state.publish_flag, state.had_xy_motion, input.mouse_state),
        (1, 0, 0)
    );
    assert_eq!(stack, old_stack);
}

#[test]
fn disabled_idle_and_z_only_preserve_the_native_cells() {
    let (mut input, _, mut stack) = sample();
    input.active = 0;
    input.mouse_state = 0x1234_5678;
    input.mouse_shift = [i32::MAX, i32::MIN, -1];
    let mut state = ManualMouseState {
        last_ms: u32::MAX - 5,
        pending: [i32::MAX, i32::MIN, -1],
        committed: [0, 0, 42],
        publish_flag: 0,
        had_xy_motion: 0,
        history: [0x8000_0000, 0x7fc0_1234],
        filtered: [0x3f00_0000, 0xff80_1234],
    };
    stack.fld_m32(0x3f80_0000);
    let before = (input.clone(), state, stack);
    manual_mouse_cadence_f100(&mut input, &mut state, 0, 0x3f80_0000, &mut stack);
    assert_eq!((input.clone(), state, stack), before);

    input.active = 1;
    manual_mouse_cadence_f100(&mut input, &mut state, 3, 0x3f80_0000, &mut stack);
    assert_eq!(state.last_ms, 3);
    assert_eq!(state.pending, [-2, 0, -2]);
    assert_eq!(state.committed, [0, 0, 42]);
    assert_eq!(state.publish_flag, 1);
    assert_eq!(state.history, before.1.history);
    assert_eq!(state.filtered, before.1.filtered);
    assert_eq!(input.mouse_state, 0);
    assert_eq!(stack, before.2);

    state.pending = [i32::MAX, i32::MIN, -1];
    input.mouse_shift = [1, -1, 2];
    state.had_xy_motion = 7;
    manual_mouse_cadence_f100(&mut input, &mut state, 3, 0x3f80_0000, &mut stack);
    assert_eq!(state.committed, [i32::MIN, i32::MAX, 1]);
    assert_eq!(state.pending, [0; 3]);
    assert_eq!(
        (state.publish_flag, state.had_xy_motion, input.mouse_state),
        (0, 1, 1)
    );
}

fn fixed() -> Vec<[u32; 22]> {
    let base = [
        1,
        0x1122_3344,
        100,
        100,
        0,
        1000,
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
        0x3f80_0000,
        40,
        0,
        0,
    ];
    let mut cases = vec![base];
    let mut repeat = base;
    repeat[2..5].fill(0);
    repeat[5] = 1040;
    repeat[9..12].copy_from_slice(&[100, 100, 0]);
    repeat[13] = 1;
    repeat[14..18].copy_from_slice(&[0x42be_0000, 0x42e4_0001, 0x42be_0000, 0x42e4_0001]);
    repeat[19] = 25;
    cases.push(repeat);
    let mut flush = repeat;
    flush[5] = 1065;
    flush[12] = 1;
    flush[14..18].copy_from_slice(&[0x42c7_8000, 0x42ef_6667, 0x42c7_8000, 0x42ef_6667]);
    flush[19] = 26;
    cases.push(flush);
    let mut idle_after_flush = base;
    idle_after_flush[2..5].fill(0);
    idle_after_flush[5] = 1091;
    idle_after_flush[19] = 25;
    cases.push(idle_after_flush);
    for (elapsed, raw, publish, had) in [
        (25, [0, 0, 0], 0, 1),
        (26, [0, 0, 0], 0, 1),
        (0, [0, 0, 0], 1, 0),
        (25, [1, u32::MAX, 2], 0, 0),
        (u32::MAX, [u32::MAX, 1, 0], 0, 1),
    ] {
        let mut words = base;
        words[2..5].copy_from_slice(&raw);
        words[5] = u32::MAX - 3;
        words[6..9].copy_from_slice(&[i32::MAX as u32, i32::MIN as u32, u32::MAX]);
        words[9..12].copy_from_slice(&[100, 100, 42]);
        words[12] = publish;
        words[13] = had;
        words[14..18].copy_from_slice(&[0x8000_0000, 0x7fc0_1234, 0x3f00_0000, 0xff80_1234]);
        words[19] = elapsed;
        words[20] = 1;
        words[21] = 0x3f80_0000;
        cases.push(words);
    }
    let mut disabled = cases[4];
    disabled[0] = 0;
    cases.push(disabled);
    let mut idle = cases[4];
    idle[2..5].fill(0);
    idle[6..12].fill(0);
    idle[13] = 0;
    cases.push(idle);
    idle[13] = 7;
    cases.push(idle);
    cases
}

#[test]
#[ignore = "requires GOG World3D.dll and the standalone x86 WinMM oracle"]
fn fixed_matches_original() {
    let inputs: Vec<_> = fixed().into_iter().map(packet).collect();
    for (i, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code);
        assert_eq!(actual, expected, "case {i}, input {input:02x?}");
    }
}

#[test]
#[ignore = "requires GOG World3D.dll and the standalone x86 WinMM oracle"]
fn generated_matches_original() {
    use proptest::{array::uniform3, prelude::*};
    let axis = || {
        prop_oneof![
            4 => any::<u32>(),
            3 => Just(0),
            1 => Just(1),
            1 => Just(u32::MAX),
            1 => Just(i32::MIN as u32),
        ]
    };
    let axes = || {
        prop_oneof![
            3 => uniform3(axis()),
            2 => Just([0; 3]),
            1 => axis().prop_map(|z| [0, 0, z]),
        ]
    };
    let word = || {
        prop_oneof![
            4 => any::<u32>(),
            3 => proptest::sample::select(vec![
                0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
                0x3d4c_cccd, 0x3f80_0000, 0xbf80_0000, 0x7f7f_ffff,
                0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0xff80_1234,
            ]),
        ]
        .boxed()
    };
    let flag = || prop_oneof![4 => Just(0), 3 => Just(1), 1 => any::<u32>()];
    let elapsed = prop_oneof![
        3 => any::<u32>(),
        5 => proptest::sample::select(vec![0, 1, 24, 25, 26, 40, u32::MAX]),
    ];
    let strategy = (
        (flag(), any::<u32>(), axes()),
        (any::<u32>(), axes(), axes()),
        (flag(), flag(), word(), word(), word(), word(), word()),
        (elapsed, any::<bool>(), word()),
    );
    for seed in [property::seed(0xf100), 0, u64::MAX] {
        property::compare(
            "World3D.dll RVA 0xf100 mouse cadence",
            seed,
            1024,
            strategy.clone(),
            |(
                (active, mouse_state, raw),
                (last, pending, committed),
                (publish, had, hx, hy, fx, fy, sensitivity),
                (elapsed, seeded, seed),
            )| {
                packet([
                    active,
                    mouse_state,
                    raw[0],
                    raw[1],
                    raw[2],
                    last,
                    pending[0],
                    pending[1],
                    pending[2],
                    committed[0],
                    committed[1],
                    committed[2],
                    publish,
                    had,
                    hx,
                    hy,
                    fx,
                    fy,
                    sensitivity,
                    elapsed,
                    u32::from(seeded),
                    seed,
                ])
            },
            native,
            run_packet,
        );
    }
}
