use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const ROWS: usize = 8;
const STEPS: usize = 3;
const STACK_AT: usize = 68 * 4;
const REQUEST: usize = STACK_AT + 108;
const STEP_BYTES: usize = 400;
const RESPONSE: usize = STEPS * STEP_BYTES;

#[derive(Clone, Copy, Debug)]
struct Binding {
    initial: u32,
    flags: u32,
    points: [u32; 2],
}

#[derive(Clone, Debug)]
struct Case {
    steps: usize,
    initialized: u8,
    descriptor_flags: u32,
    axes: [u32; 3],
    raw: [u32; 3],
    cache: [u32; 3],
    flags: u32,
    elapsed: u32,
    aim: [u32; 2],
    tags: Vec<u32>,
    counts: [usize; STEPS],
    tracks: [u32; ROWS],
    bindings: [Binding; ROWS],
    seed: Vec<u32>,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn seed_stack(seed: &[u32]) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    for &value in seed {
        stack.fld_m32(value);
    }
    stack
}

fn encode(case: Case) -> Vec<u8> {
    assert!((1..=STEPS).contains(&case.steps) && case.tags.len() <= ROWS && case.seed.len() <= 3);
    assert!(case.initialized != 0 || case.counts[0] >= 2);
    let mut packet = vec![0; REQUEST + RESPONSE];
    for (i, value) in [
        case.steps as u32,
        u32::from(case.initialized),
        case.descriptor_flags,
    ]
    .into_iter()
    .chain(case.axes)
    .chain(case.raw)
    .chain(case.cache)
    .chain([
        case.flags,
        case.elapsed,
        case.aim[0],
        case.aim[1],
        case.tags.len() as u32,
    ])
    .enumerate()
    {
        put(&mut packet, i * 4, value);
    }
    for (i, tag) in case.tags.into_iter().enumerate() {
        put(&mut packet, (17 + i) * 4, tag);
    }
    for (i, count) in case.counts.into_iter().enumerate() {
        put(&mut packet, (25 + i) * 4, count as u32);
    }
    for (i, track) in case.tracks.into_iter().enumerate() {
        put(&mut packet, (28 + i) * 4, track);
    }
    for (i, binding) in case.bindings.into_iter().enumerate() {
        for (j, value) in [
            binding.initial,
            binding.flags,
            binding.points[0],
            binding.points[1],
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut packet, (36 + 4 * i + j) * 4, value);
        }
    }
    let stack = seed_stack(&case.seed);
    put(&mut packet, STACK_AT, 0x007f);
    put(&mut packet, STACK_AT + 4, u32::from(stack.status));
    put(&mut packet, STACK_AT + 8, u32::from(stack.tags));
    for (i, register) in stack.st.iter().enumerate() {
        let at = STACK_AT + 28 + 10 * i;
        packet[at..at + 10].copy_from_slice(register);
    }
    packet
}

fn put_stack(output: &mut [u8], at: usize, stack: &X87Stack) {
    let abridged = (0..8).fold(0_u32, |mask, i| {
        mask | (u32::from((stack.tags >> (2 * i)) & 3 != 3) << i)
    });
    for (i, value) in [
        0x007f,
        u32::from(stack.status),
        u32::from(stack.tags),
        abridged,
    ]
    .into_iter()
    .enumerate()
    {
        put(output, at + 4 * i, value);
    }
    for (i, register) in stack.st.iter().enumerate() {
        let offset = at + 16 + 10 * i;
        output[offset..offset + 10].copy_from_slice(register);
    }
}

fn execute(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(REQUEST);
    assert_eq!(output.len(), RESPONSE);
    assert_eq!(word(input, STACK_AT), 0x007f);
    let steps = word(input, 0) as usize;
    let mut children = TurretChildren {
        initialized: word(input, 4) as u8,
        primary: vec![Some(0), Some(1), Some(2)],
        secondary: vec![Some(7), Some(6), Some(5)],
    };
    let mut fields = TurretModeFields {
        raw: std::array::from_fn(|i| word(input, (6 + i) * 4)),
        cache: std::array::from_fn(|i| word(input, (9 + i) * 4)),
        flags: word(input, 12 * 4),
        cache_elapsed_ms: word(input, 13 * 4),
        aim: fparkan_x87::control::manual_phase::TurretAimReset {
            ec: word(input, 14 * 4),
            f0: word(input, 15 * 4),
        },
        ..TurretModeFields::new()
    };
    let axes = std::array::from_fn(|i| word(input, (3 + i) * 4));
    let bindings: [Binding; ROWS] = std::array::from_fn(|i| Binding {
        initial: word(input, (36 + 4 * i) * 4),
        flags: word(input, (37 + 4 * i) * 4),
        points: [word(input, (38 + 4 * i) * 4), word(input, (39 + 4 * i) * 4)],
    });
    let rows = bindings.map(|b| TimelineBinding {
        node: 0,
        binding_flags: b.flags,
        authored_flags: b.flags,
        initial: b.initial,
        rate: 0,
    });
    let tracks: [TimelineTrack; ROWS] = std::array::from_fn(|i| TimelineTrack {
        binding: word(input, (28 + i) * 4),
        current: 0,
        previous: 0,
        target: 0,
        wrap: 0,
    });
    let mut host = Probe {
        tags: (0..word(input, 16 * 4) as usize)
            .map(|i| word(input, (17 + i) * 4))
            .collect(),
        calls: Vec::new(),
        fail_at: None,
    };
    let mut stack = X87Stack {
        status: word(input, STACK_AT + 4) as u16,
        tags: word(input, STACK_AT + 8) as u16,
        ..X87Stack::EMPTY
    };
    for (i, register) in stack.st.iter_mut().enumerate() {
        let at = STACK_AT + 28 + i * 10;
        register.copy_from_slice(&input[at..at + 10]);
    }
    output.fill(0);
    for step in 0..steps {
        let count = word(input, (25 + step) * 4) as usize;
        host.calls.clear();
        children
            .rebuild_bindings_27170(
                &mut fields,
                &rows,
                &tracks[..count],
                word(input, 8),
                axes,
                &mut host,
                &mut stack,
            )
            .unwrap();
        let out = &mut output[step * STEP_BYTES..(step + 1) * STEP_BYTES];
        for (i, value) in fields.raw.into_iter().chain(fields.cache).enumerate() {
            put(out, 4 * i, value);
        }
        put(out, 24, u32::from(children.initialized));
        put(out, 28, children.primary().len() as u32);
        put(out, 32, children.secondary().len() as u32);
        for (i, value) in children.primary().iter().enumerate() {
            put(out, 36 + 4 * i, value.unwrap_or(u32::MAX));
        }
        for (i, value) in children.secondary().iter().enumerate() {
            put(out, 68 + 4 * i, value.unwrap_or(u32::MAX));
        }
        put(out, 100, host.calls.len() as u32);
        for (i, &(tag, cursor)) in host.calls.iter().enumerate() {
            put(out, 104 + 8 * i, tag);
            put(out, 108 + 8 * i, cursor);
        }
        if count >= 2 {
            let points = resolve_child_points_28130(&tracks[..count], |binding| {
                bindings.get(binding as usize).map(|b| b.points)
            })
            .unwrap();
            put(out, 296, points.child_110);
            put(out, 300, points.child_114);
        }
        put_stack(out, 304, &stack);
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_TURRET_CHILDREN_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_turret_children.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn base() -> Case {
    let mut axes = [0; 3];
    initialize_turret_axes_293f0(&mut axes);
    Case {
        steps: 3,
        initialized: 0,
        descriptor_flags: 0x0400_0000,
        axes,
        raw: [0, 0, 0x3e00_0000],
        cache: [0x3f00_0000; 3],
        flags: 0x1234_5678,
        elapsed: 0x8765_4321,
        aim: [3, 0],
        tags: vec![2, 30, 24, 2, 24],
        counts: [8, 4, 0],
        tracks: std::array::from_fn(|i| i as u32),
        bindings: std::array::from_fn(|i| Binding {
            initial: [0x3e80_0000, 0x3f40_0000][i % 2],
            flags: match i {
                3 => 0x40,
                5 => 0x2000,
                _ => 8,
            },
            points: [12 + i as u32, 15 + i as u32],
        }),
        seed: vec![0x8000_0000, 0x3f80_0000],
    }
}

#[test]
#[ignore = "requires x86 Control turret children oracle and GOG Control.dll"]
fn fixed_matches_original() {
    let mut cases = vec![base()];
    for initialized in [0, 1, 0x80, 0xff] {
        for invert in [false, true] {
            let mut case = base();
            case.initialized = initialized;
            case.descriptor_flags = if invert { 0x0400_0000 } else { 0 };
            case.axes = [0, 0x3f80_0000, 0x8000_0000];
            case.raw = [0x7f80_1234, 0x8000_0000, 1];
            case.tags.clear();
            case.counts = [2, 8, 1];
            cases.push(case);
        }
    }
    let inputs: Vec<_> = cases.into_iter().map(encode).collect();
    for (input, (code, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(execute(&mut actual), code);
        assert_eq!(actual, expected, "input {input:02x?}");
    }
}

#[test]
#[ignore = "requires x86 Control turret children oracle and GOG Control.dll"]
fn generated_matches_original() {
    let bits = || {
        prop_oneof![2 => any::<u32>(), 4 => proptest::sample::select(vec![
            0, 1, 0x8000_0000, 0x3f80_0000, 0x7f80_0000, 0xff80_0000,
            0x7fc0_1234, 0x7f80_1234, u32::MAX,
        ])]
    };
    let flags = || prop_oneof![2 => any::<u32>(), 4 => proptest::sample::select(vec![0, 8, 0x40, 0x2000, 0x2040])];
    let binding = (bits(), flags(), proptest::array::uniform2(bits())).prop_map(
        |(initial, flags, points)| Binding {
            initial,
            flags,
            points,
        },
    );
    let strategy = (
        1usize..=STEPS,
        prop_oneof![3 => Just(0u8), 2 => any::<u8>()],
        prop_oneof![2 => any::<u32>(), 3 => proptest::sample::select(vec![0, 0x0400_0000])],
        prop_oneof![
            2 => proptest::array::uniform3(bits()),
            2 => proptest::sample::select(vec![[0; 3], [0x3f80_0000; 3]]),
        ],
        proptest::array::uniform3(bits()),
        proptest::array::uniform3(bits()),
        proptest::array::uniform2(bits()),
        proptest::collection::vec(
            proptest::sample::select(vec![0, 1, 2, 24, 30, 31]),
            0..=ROWS,
        ),
        (2usize..=ROWS, 0usize..=ROWS, 0usize..=ROWS),
        proptest::array::uniform8(0u32..ROWS as u32),
        proptest::array::uniform8(binding),
        proptest::collection::vec(bits(), 0..=3),
    )
        .prop_map(
            |(
                steps,
                initialized,
                descriptor_flags,
                axes,
                raw,
                cache,
                aim,
                tags,
                counts,
                tracks,
                bindings,
                seed,
            )| Case {
                steps,
                initialized,
                descriptor_flags,
                axes,
                raw,
                cache,
                flags: 0x1234_5678,
                elapsed: 0x8765_4321,
                aim,
                tags,
                counts: [counts.0, counts.1, counts.2],
                tracks,
                bindings,
                seed,
            },
        );
    property::compare(
        "Control.dll RVA 0x27170 / 0x28130 child points",
        property::seed(0x27170),
        1024,
        strategy,
        encode,
        native,
        execute,
    );
}
