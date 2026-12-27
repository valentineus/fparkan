// Control.dll +2800 type 14: scene clock and manager context.
use super::*;

const REQUEST: usize = 152;
const RESULT: usize = 728;

fn packet(words: [u32; 38]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESULT, 0xa5);
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_TEMPORAL_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-group-temporal.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/GOG Games/Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST, RESULT, inputs)
}

fn run(bytes: &mut [u8]) -> u32 {
    let words: [u32; 38] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let row = words[..25].try_into().unwrap();
    let mut state = EffectGroupState {
        conditions: bytes[100..116].try_into().unwrap(),
        condition_tail: words[29] as u8,
        serial: words[30],
        owner: EffectGroupOwnerState::default(),
    };
    let mut host = host();
    host.available = words[33] != 0;
    host.clock_index = words[34];
    host.scene = words[35];
    let mut stack = X87Stack::EMPTY;
    if words[36] >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if words[36] >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    let mut mxcsr = words[37];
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
        let words: Vec<u32> = match event {
            Event::ClockIndex(group) => vec![1, *group],
            Event::Scene(scene) => vec![2, *scene],
            Event::ManagerContext(context, id) => vec![3, context[0], context[1], *id],
            _ => panic!("unexpected effect callback {event:?}"),
        };
        for (j, word) in words.into_iter().enumerate() {
            let offset = (i * 19 + j) * 4;
            out[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    out[608..612].copy_from_slice(&(host.events.len() as u32).to_le_bytes());
    out[612..616].copy_from_slice(&state.serial.to_le_bytes());
    out[616..632].copy_from_slice(&state.conditions);
    out[632..636].copy_from_slice(&u32::from(stack.status).to_le_bytes());
    out[636..640].copy_from_slice(&u32::from(stack.tags).to_le_bytes());
    out[640..720].copy_from_slice(&stack.st.concat());
    out[720..724].copy_from_slice(&mxcsr.to_le_bytes());
    out[724..728].copy_from_slice(&1_u32.to_le_bytes());
    0
}

fn input() -> [u32; 38] {
    let mut words = [0; 38];
    words[3] = 14;
    words[4] = 0xdead_beef;
    words[5] = 0x8765_4321;
    words[7] = u32::MAX;
    words[29..38].copy_from_slice(&[0x80, u32::MAX, 0, 0x1234_5678, 1, 3, 10, 0, 0x1f80]);
    words
}

#[test]
fn temporal_dispatch_saturates_the_clock_index_and_preserves_serial() {
    for (index, node) in [
        (0, 0x8765_4321),
        (1, 0x8765_4321),
        (2, 0x8765_4322),
        (u32::MAX, 0x8765_431f),
    ] {
        let mut words = input();
        words[34] = index;
        let mut bytes = packet(words);
        run(&mut bytes);
        let out = &bytes[REQUEST..];
        let word = |i: usize| u32::from_le_bytes(out[4 * i..4 * i + 4].try_into().unwrap());
        assert_eq!(word(0), 1);
        assert_eq!(word(1), 0x1234_5678);
        assert_eq!(word(19), 2);
        assert_eq!(word(20), 11);
        assert_eq!(word(38), 3);
        assert_eq!(word(39), 11);
        assert_eq!(word(40), node);
        assert_eq!(word(41), 0x3525_beef);
        assert_eq!(word(152), 3);
        assert_eq!(word(153), u32::MAX);
    }
}

#[test]
#[ignore = "requires the 32-bit temporal Control oracle and GOG DLLs"]
fn temporal_matches_original() {
    let mut inputs = Vec::new();
    for manager in [0, 1] {
        for group in [0, 1] {
            for index in [0, 1, 2, 0x7fff_ffff, 0x8000_0000, u32::MAX] {
                for mode in 0..3 {
                    let mut words = input();
                    words[31] = group;
                    words[33] = manager;
                    words[34] = index;
                    words[36] = mode;
                    inputs.push(packet(words));
                }
            }
        }
    }
    for (i, (input, (_, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run(&mut actual);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "temporal case {i}, offset {offset:#x}: Rust {:#04x}, original {:#04x}",
                actual[offset], expected[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires the 32-bit temporal Control oracle and GOG DLLs"]
fn generated_temporal_matches_original() {
    use crate::property;
    use proptest::prelude::*;
    property::compare(
        "Control.dll +0x2800 type 14",
        property::seed(0x280e),
        1024,
        (
            any::<[u32; 3]>(),
            any::<[u32; 4]>(),
            any::<u32>(),
            any::<u32>(),
            prop_oneof![Just(0), Just(1), Just(2), Just(u32::MAX), any::<u32>()],
            0_u32..=1,
            0_u32..=1,
            0_u32..=2,
        ),
        |(values, conditions, serial, scene, index, group, manager, mode)| {
            let mut words = input();
            words[4..7].copy_from_slice(&values);
            words[25..29].copy_from_slice(&conditions);
            words[30] = serial;
            words[31] = group;
            words[33] = manager;
            words[34] = index;
            words[35] = scene;
            words[36] = mode;
            packet(words)
        },
        original,
        run,
    );
}
