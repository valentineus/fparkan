use super::*;

const REQUEST: usize = 432;
const RESULT: usize = 72;

fn packet(words: [u32; 108]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESULT, 0xa5);
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_MANAGER_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-group-manager.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/GOG Games/Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST, RESULT, inputs)
}

fn run(bytes: &mut [u8]) -> u32 {
    let words: [u32; 108] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let mut state = EffectGroupState {
        conditions: bytes[16..32].try_into().unwrap(),
        condition_tail: words[3] as u8,
        serial: 0,
        owner: EffectGroupOwnerState::default(),
    };
    let rows: [EffectRow; 4] =
        std::array::from_fn(|i| words[8 + i * 25..33 + i * 25].try_into().unwrap());
    let group: &[EffectRow] = &rows[..words[1] as usize];
    let mut host = host();
    host.available = words[2] != 0;
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    play_effect_group_2800(
        &mut state,
        &mut motion(&mut [[0; 3]; 4]),
        &EffectGroupInputs {
            group_values: &[0x1234_5678, 0x1020_3040, 0xffff_0001],
            ..inputs(&[group, group, group], &[], [0; 3])
        },
        words[0],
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
    out[..16].copy_from_slice(&state.conditions);
    out[16..20].copy_from_slice(&(host.events.len() as u32).to_le_bytes());
    for (i, event) in host.events.into_iter().enumerate() {
        let Event::Manager(command, id) = event else {
            panic!("unexpected effect callback {event:?}");
        };
        let (slot, argument) = match command {
            EffectManagerCommand::Slot18 => (0x18_u32, 0),
            EffectManagerCommand::Slot2c(arg) => (0x2c, arg),
            EffectManagerCommand::Slot30 => (0x30, 0),
            EffectManagerCommand::Slot3c => (0x3c, 0),
            EffectManagerCommand::Slot40 => (0x40, 0),
        };
        for (j, word) in [slot, id, argument].into_iter().enumerate() {
            let offset = 20 + i * 12 + j * 4;
            out[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    out[68..72].copy_from_slice(&1_u32.to_le_bytes());
    0
}

#[test]
fn manager_slots_keep_wrapping_ids_and_arguments() {
    let row = {
        let mut row = [0; 25];
        row[4] = u32::MAX;
        row[5] = 0x1234_5678;
        row
    };
    for (kind, command) in [
        (8, EffectManagerCommand::Slot18),
        (10, EffectManagerCommand::Slot2c(0x1234_5678)),
        (11, EffectManagerCommand::Slot30),
        (18, EffectManagerCommand::Slot3c),
        (19, EffectManagerCommand::Slot40),
    ] {
        assert_eq!(manager_command(kind, 1, &row), Some((command, 0xffff)));
    }
}

#[test]
#[ignore = "requires the 32-bit manager Control oracle and GOG DLLs"]
fn manager_slots_match_original() {
    let mut inputs = Vec::new();
    for kind in [8, 10, 11, 18, 19, 6, 28] {
        for manager in [0, 1] {
            for group in [0, 1, 2, 3, u32::MAX] {
                for id in [0, 0xffff, 0x10000, u32::MAX] {
                    let mut words = [0; 108];
                    words[..4].copy_from_slice(&[group, 1, manager, 0x80]);
                    words[11] = kind;
                    words[12] = id;
                    words[13] = 0xdead_beef;
                    inputs.push(packet(words));
                }
            }
        }
    }
    for (i, (input, (_, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run(&mut actual);
        assert_eq!(actual, expected, "case {i}");
    }
}

#[test]
#[ignore = "requires the 32-bit manager Control oracle and GOG DLLs"]
fn generated_manager_slots_match_original() {
    use crate::property;
    use proptest::prelude::*;
    property::compare(
        "Control.dll +0x2800 manager slots",
        property::seed(0x2808),
        1024,
        (
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
            any::<[u32; 4]>(),
            proptest::array::uniform4((
                prop::sample::select(vec![8, 10, 11, 18, 19, 6, 28]),
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
            )),
            0_u32..=4,
            0_u32..=3,
            0_u32..=1,
        ),
        |(tail, group, flags, conditions, rows, count, group_index, manager)| {
            let mut words = [0; 108];
            words[..4].copy_from_slice(&[
                if group & 1 == 0 {
                    group_index
                } else {
                    u32::MAX
                },
                count,
                manager,
                tail,
            ]);
            words[4..8].copy_from_slice(&conditions);
            for (i, (kind, mask, desired, id, argument, flags2)) in rows.into_iter().enumerate() {
                let row = &mut words[8 + 25 * i..33 + 25 * i];
                row[..6].copy_from_slice(&[
                    (flags & 0xf000_0000) | (flags2 & 0x6000_0000),
                    mask,
                    desired,
                    kind,
                    id,
                    argument,
                ]);
            }
            packet(words)
        },
        original,
        run,
    );
}
