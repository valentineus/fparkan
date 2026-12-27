use super::*;

const REQUEST: usize = 168;
const RESULT: usize = 728;

fn packet(words: [u32; 42]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESULT, 0xa5);
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_SPATIAL_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-group-spatial.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/GOG Games/Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST, RESULT, inputs)
}

fn run(bytes: &mut [u8]) -> u32 {
    let words: [u32; 42] =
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
    host.source_available = words[34] != 0;
    host.position_result = words[35..39].try_into().unwrap();
    host.scene = words[39];
    let mut stack = X87Stack::EMPTY;
    if words[40] >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if words[40] >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    let mut mxcsr = words[41];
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
            Event::Find(names) => std::iter::once(1)
                .chain(
                    names
                        .chunks_exact(4)
                        .map(|b| u32::from_le_bytes(b.try_into().unwrap())),
                )
                .collect(),
            Event::SpatialSource(mode) => vec![2, *mode],
            Event::Scene(scene) => vec![3, *scene],
            Event::Create(resource, context, id) => vec![4, *resource, context[0], context[1], *id],
            Event::Matrix(id, mode, matrix) => [5, *id, *mode].into_iter().chain(*matrix).collect(),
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

fn input() -> [u32; 42] {
    let mut words = [0; 42];
    words[3] = 5;
    words[4] = 0x8765_4321;
    words[7] = u32::MAX;
    for (i, word) in words[9..25].iter_mut().enumerate() {
        *word = 0x4141_4100 + i as u32;
    }
    words[29..35].copy_from_slice(&[0x80, u32::MAX, 0, 0x1234_5678, 1, 1]);
    words[35..39].copy_from_slice(&[0x3f80_0000, 0x8000_0000, 0x7fc1_2345, 0x4000_0000]);
    words[39..42].copy_from_slice(&[10, 0, 0x1f80]);
    words
}

#[test]
fn spatial_dispatch_preserves_selector_and_callback_order() {
    let mut bytes = packet(input());
    run(&mut bytes);
    let out = &bytes[REQUEST..];
    let word = |i: usize| u32::from_le_bytes(out[4 * i..4 * i + 4].try_into().unwrap());
    assert_eq!(word(0), 1);
    assert_eq!(word(19), 2);
    assert_eq!(word(38), 3);
    assert_eq!(word(57), 4);
    assert_eq!(word(60), 0);
    assert_eq!(word(61), 0x5677_ffff);
    assert_eq!(word(76), 5);
    assert_eq!(word(77), 0x5677_ffff);
    assert_eq!(word(78), 2);
    assert_eq!(word(608 / 4), 5);
    assert_eq!(word(612 / 4), u32::MAX);
}

#[test]
#[ignore = "requires the 32-bit spatial Control oracle and GOG DLLs"]
fn spatial_matches_original() {
    let mut inputs = Vec::new();
    for manager in [0, 1] {
        for source in [0, 1] {
            for group in [0, 1] {
                for scale in [
                    0,
                    0x8000_0000,
                    0x3f80_0000,
                    0xbf80_0000,
                    0x7f80_0000,
                    0x7f80_0001,
                    1,
                ] {
                    for mode in 0..3 {
                        let mut words = input();
                        words[31] = group;
                        words[33] = manager;
                        words[34] = source;
                        words[38] = scale;
                        words[40] = mode;
                        inputs.push(packet(words));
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
                "spatial case {i}, offset {offset:#x}: Rust {:#04x}, original {:#04x}",
                actual[offset], expected[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires the 32-bit spatial Control oracle and GOG DLLs"]
fn generated_spatial_matches_original() {
    use crate::property;
    use proptest::prelude::*;
    let word = || {
        prop_oneof![
            3 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x007f_ffff, 0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_0001]),
            5 => 0x3e80_0000_u32..0x4080_0000,
            1 => any::<u32>(),
        ]
    };
    property::compare(
        "Control.dll +0x2800 type 5",
        property::seed(0x2805),
        1024,
        (
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
            any::<[u32; 4]>(),
            proptest::array::uniform4(word()),
            0_u32..=1,
            0_u32..=1,
            0_u32..=1,
            0_u32..=2,
        ),
        |(value, selector, node, conditions, position, group, manager, source, mode)| {
            let mut words = input();
            words[4] = node;
            words[7] = selector;
            words[25..29].copy_from_slice(&conditions);
            words[31..35].copy_from_slice(&[group, value, manager, source]);
            words[35..39].copy_from_slice(&position);
            words[40] = mode;
            packet(words)
        },
        original,
        run,
    );
}
