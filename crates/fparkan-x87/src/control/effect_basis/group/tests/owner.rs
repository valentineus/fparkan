// Control.dll +2800 types 15 and 17.
use super::*;

const REQUEST: usize = 180;
const RESULT: usize = 744;

fn packet(words: [u32; 45]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESULT, 0xa5);
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_OWNER_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-group-owner.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/GOG Games/Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST, RESULT, inputs)
}

fn run(bytes: &mut [u8]) -> u32 {
    let words: [u32; 45] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let row = words[..25].try_into().unwrap();
    let mut state = EffectGroupState {
        conditions: bytes[100..116].try_into().unwrap(),
        condition_tail: words[29] as u8,
        serial: words[30],
        owner: EffectGroupOwnerState {
            link: words[41],
            class: words[34],
            flags: words[35],
            clock_offset: words[36],
            clock: words[37],
            selector: words[38],
            scheduled_clock: words[39],
            link_active: words[40] as u8,
        },
    };
    let mut host = host();
    host.schedule_available = words[33] != 0;
    host.link_replacement = words[42];
    let mut stack = X87Stack::EMPTY;
    if words[43] >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if words[43] >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    let mut mxcsr = words[44];
    let mut cell = 0;
    play_effect_group_2800(
        &mut state,
        &mut motion(&mut [[0; 3]; 4]),
        &EffectGroupInputs {
            group_values: &[words[32]],
            ..inputs(&[&[row]], &[], [0; 3])
        },
        words[31],
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            normalize_cell: &mut cell,
        },
        &mut host,
    )
    .unwrap();
    let out = &mut bytes[REQUEST..];
    out.fill(0);
    for (i, event) in host.events.iter().enumerate() {
        let words = match event {
            Event::Schedule(selector, payload, scheduled_selector, scheduled_clock) => [
                1,
                *selector,
                payload[0],
                payload[1],
                *scheduled_selector,
                *scheduled_clock,
            ],
            Event::Release(link, active) => [2, *link, u32::from(*active), 0, 0, 0],
            _ => panic!("unexpected effect callback {event:?}"),
        };
        for (j, word) in words.into_iter().enumerate() {
            let offset = (i * 19 + j) * 4;
            out[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    for (offset, value) in [
        (608, host.events.len() as u32),
        (612, state.serial),
        (632, state.owner.link),
        (636, state.owner.selector),
        (640, state.owner.scheduled_clock),
        (644, u32::from(state.owner.link_active)),
        (648, u32::from(stack.status)),
        (652, u32::from(stack.tags)),
        (736, mxcsr),
        (740, 1),
    ] {
        out[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    out[616..632].copy_from_slice(&state.conditions);
    out[656..736].copy_from_slice(&stack.st.concat());
    0
}

fn input(kind: u32) -> [u32; 45] {
    let mut words = [0; 45];
    words[3] = kind;
    words[29..45].copy_from_slice(&[
        0x80,
        u32::MAX,
        0,
        0x1234_5678,
        1,
        0,
        0,
        0x3f80_0000,
        u32::MAX,
        0,
        0xabcd_ef01,
        0xff,
        1,
        2,
        0,
        0x1f80,
    ]);
    words
}

#[test]
fn owner_scheduling_and_release_order() {
    let mut bytes = packet(input(15));
    run(&mut bytes);
    let out = &bytes[REQUEST..];
    let word = |i: usize| u32::from_le_bytes(out[4 * i..4 * i + 4].try_into().unwrap());
    assert_eq!([word(0), word(1), word(2), word(3)], [1, 0x15, 7, 0]);
    assert_eq!(word(159), 0xfffe);
    assert_eq!(word(160), 0x4f80_0000);
    let mut bytes = packet(input(17));
    run(&mut bytes);
    let out = &bytes[REQUEST..];
    let word = |i: usize| u32::from_le_bytes(out[4 * i..4 * i + 4].try_into().unwrap());
    assert_eq!([word(0), word(1), word(2)], [2, 1, 0]);
    assert_eq!(word(158), 2);
    assert_eq!(word(161), 0);
}

#[test]
fn repeated_owner_rows_keep_the_native_writes() {
    let mut rows = [[0; 25]; 4];
    for (row, kind) in rows.iter_mut().zip([15, 15, 17, 17]) {
        row[3] = kind;
    }
    let mut state = state();
    state.owner.link = 1;
    state.owner.link_active = 0xff;
    state.owner.clock = 10;
    state.owner.clock_offset = 0x3f80_0000;
    let mut host = host();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let result = play_effect_group_2800(
        &mut state,
        &mut motion(&mut [[0; 3]; 4]),
        &inputs(&[&rows], &[], [0; 3]),
        0,
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            normalize_cell: &mut cell,
        },
        &mut host,
    );
    assert_eq!(result, Err(EffectGroupError::MissingOwnerLink { row: 3 }));
    assert_eq!(
        host.events,
        [
            Event::Schedule(0x15, [7, 0], 0xfffe, 0x4130_0000),
            Event::Release(1, 0)
        ]
    );
    assert_eq!(state.owner.selector, 0xfffe);
    assert_eq!(state.owner.scheduled_clock, 0x4130_0000);
    assert_eq!(state.owner.link, 0);
    assert_eq!(state.owner.link_active, 0);
    assert_eq!(state.serial, u32::MAX);
}

#[test]
#[ignore = "requires the 32-bit owner Control oracle and GOG DLLs"]
fn owner_matches_original() {
    let mut inputs = Vec::new();
    for kind in [15, 17] {
        for target in [0, 1] {
            for class in [0, 3] {
                for flags in [0, 0x1000_0000] {
                    for selector in [0, 0xfffe, u32::MAX] {
                        for mode in 0..3 {
                            let mut words = input(kind);
                            words[33..36].copy_from_slice(&[target, class, flags]);
                            words[38] = selector;
                            words[43] = mode;
                            inputs.push(packet(words));
                        }
                    }
                }
            }
        }
    }
    for (i, (input, (_, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run(&mut actual);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "owner case {i}, offset {offset:#x}: Rust {:#04x}, original {:#04x}",
                actual[offset], expected[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires the 32-bit owner Control oracle and GOG DLLs"]
fn generated_owner_matches_original() {
    use crate::property;
    use proptest::prelude::*;
    let float_bits = || {
        prop_oneof![
            3 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_0001]),
            4 => 0x3e80_0000_u32..0x4080_0000,
            1 => any::<u32>(),
        ]
    };
    property::compare(
        "Control.dll +0x2800 types 15/17",
        property::seed(0x280f),
        1024,
        (
            prop::sample::select(vec![15_u32, 17]),
            any::<[u32; 4]>(),
            float_bits(),
            any::<u32>(),
            prop_oneof![Just(0xfffe), any::<u32>()],
            any::<u32>(),
            0_u32..=1,
            0_u32..=1,
            0_u32..=2,
            0_u32..=2,
        ),
        |(
            kind,
            conditions,
            offset,
            clock,
            selector,
            scheduled,
            target,
            group,
            replacement,
            mode,
        )| {
            let mut words = input(kind);
            words[25..29].copy_from_slice(&conditions);
            words[33] = target;
            words[34] = if conditions[0] & 1 == 0 {
                3
            } else {
                conditions[1]
            };
            words[35] = conditions[2];
            words[36] = offset;
            words[37] = clock;
            words[38] = selector;
            words[39] = scheduled;
            words[31] = group;
            words[42] = replacement;
            words[43] = mode;
            packet(words)
        },
        original,
        run,
    );
}
