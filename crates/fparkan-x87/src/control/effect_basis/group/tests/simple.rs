use super::*;

const SIMPLE_REQUEST: usize = 532;
const SIMPLE_RESULT: usize = 168;

fn simple_packet(words: [u32; 133]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(SIMPLE_REQUEST + SIMPLE_RESULT, 0xa5);
    bytes
}

fn simple_original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_SIMPLE_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-group-simple.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/GOG Games/Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, SIMPLE_REQUEST, SIMPLE_RESULT, inputs)
}

fn run_simple(bytes: &mut [u8]) -> u32 {
    let words: [u32; 133] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let mut conditions = [0; 16];
    conditions.copy_from_slice(&bytes[20..36]);
    let mut state = EffectGroupState {
        conditions,
        condition_tail: words[4] as u8,
        serial: 0,
        owner: EffectGroupOwnerState::default(),
    };
    let mut owner_motion: [u32; 24] = words[9..33].try_into().unwrap();
    let mut vectors = [
        owner_motion[2..5].try_into().unwrap(),
        owner_motion[5..8].try_into().unwrap(),
        owner_motion[8..11].try_into().unwrap(),
        owner_motion[19..22].try_into().unwrap(),
    ];
    let mut host = host();
    host.clock_available = words[3] != 0;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    if words[0] != 0 {
        reset_body_motion_14400(&mut motion(&mut vectors));
    } else {
        let rows: [EffectRow; 4] =
            std::array::from_fn(|i| words[33 + i * 25..58 + i * 25].try_into().unwrap());
        let groups: [&[EffectRow]; 1] = [&rows[..words[2] as usize]];
        play_effect_group_2800(
            &mut state,
            &mut motion(&mut vectors),
            &inputs(&groups, &[], [0; 3]),
            words[1],
            &mut EffectArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                normalize_cell: &mut cell,
            },
            &mut host,
        )
        .unwrap();
    }
    owner_motion[2..5].copy_from_slice(&vectors[0]);
    owner_motion[5..8].copy_from_slice(&vectors[1]);
    owner_motion[8..11].copy_from_slice(&vectors[2]);
    owner_motion[19..22].copy_from_slice(&vectors[3]);
    let out = &mut bytes[SIMPLE_REQUEST..];
    out.fill(0);
    for (i, word) in owner_motion.into_iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out[96..112].copy_from_slice(&state.conditions);
    out[112..116].copy_from_slice(&(host.events.len() as u32).to_le_bytes());
    for (i, event) in host.events.into_iter().enumerate() {
        let Event::ClockControl(args) = event else {
            panic!("unexpected effect callback {event:?}");
        };
        for (j, word) in args.into_iter().enumerate() {
            let offset = 116 + i * 12 + j * 4;
            out[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    out[164..168].copy_from_slice(&1_u32.to_le_bytes());
    0
}

fn simple_input(kind: u32, direct: u32) -> [u32; 133] {
    let mut words = std::array::from_fn(|i| 0xa500_0000 | i as u32);
    words[..5].copy_from_slice(&[direct, 0, 1, 1, 0x80]);
    words[5..9].fill(0);
    words[33..58].fill(0);
    words[36] = kind;
    words
}

#[test]
fn simple_dispatch_resets_only_the_native_motion_words() {
    let mut packet = simple_packet(simple_input(0, 0));
    run_simple(&mut packet);
    let out = &packet[SIMPLE_REQUEST..];
    for i in 0..24 {
        let word = u32::from_le_bytes(out[4 * i..4 * i + 4].try_into().unwrap());
        if (2..11).contains(&i) || (19..22).contains(&i) {
            assert_eq!(word, 0, "word {i}");
        } else {
            assert_eq!(word, 0xa500_0000 | (i as u32 + 9), "word {i}");
        }
    }
    assert_eq!(out[111], 0x80);
}

#[test]
#[ignore = "requires the 32-bit simple Control oracle and GOG DLLs"]
fn simple_dispatch_matches_original() {
    let mut packets = Vec::new();
    for kind in [0, 1, 2, 6, 9, 16, 22, 23, 24, 25, 26, 28, u32::MAX] {
        for clock in [0, 1] {
            for flags in [0, 0x4000_0000, 0x8000_0000, 0x9000_0000] {
                let mut words = simple_input(kind, 0);
                words[3] = clock;
                words[33] = flags;
                packets.push(simple_packet(words));
            }
        }
    }
    for group in [0, 1, u32::MAX] {
        for direct in [0, 1] {
            let mut words = simple_input(0, direct);
            words[1] = group;
            words[2] = 4;
            for (i, kind) in [1, 0, 2, 6].into_iter().enumerate() {
                words[36 + 25 * i] = kind;
            }
            packets.push(simple_packet(words));
        }
    }
    for (i, (input, (_, expected))) in packets.iter().zip(simple_original(&packets)).enumerate() {
        let mut actual = input.clone();
        run_simple(&mut actual);
        assert_eq!(actual, expected, "case {i}");
    }
}

#[test]
#[ignore = "requires the 32-bit simple Control oracle and GOG DLLs"]
fn generated_simple_dispatch_matches_original() {
    use crate::property;
    use proptest::prelude::*;
    property::compare(
        "Control.dll +0x2800 simple types and +0x14400",
        property::seed(0x14400),
        1024,
        (
            any::<u32>(),
            any::<u32>(),
            any::<[u32; 4]>(),
            proptest::array::uniform24(any::<u32>()),
            proptest::array::uniform4((
                prop::sample::select(vec![0, 1, 2, 6, 9, 16, 22, 23, 24, 25, 26, 28]),
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
            )),
            0_u32..=4,
            0_u32..=1,
            0_u32..=1,
        ),
        |(tail, group, conditions, motion, rows, count, direct, clock)| {
            let mut words = [0; 133];
            words[..5].copy_from_slice(&[direct, group & 1, count, clock, tail]);
            words[5..9].copy_from_slice(&conditions);
            words[9..33].copy_from_slice(&motion);
            for (i, (kind, flags, mask, desired)) in rows.into_iter().enumerate() {
                let row = &mut words[33 + i * 25..58 + i * 25];
                row[..4].copy_from_slice(&[flags, mask, desired, kind]);
            }
            simple_packet(words)
        },
        simple_original,
        run_simple,
    );
}
