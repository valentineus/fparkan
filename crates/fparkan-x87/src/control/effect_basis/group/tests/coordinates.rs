use super::*;

const REQUEST: usize = 436;
const RESULT: usize = 180;

fn packet(words: [u32; 109]) -> Vec<u8> {
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESULT, 0xa5);
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_COORDINATES_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-group-coordinates.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/GOG Games/Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST, RESULT, inputs)
}

fn run(bytes: &mut [u8]) -> u32 {
    let words: [u32; 109] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let mut state = EffectGroupState {
        conditions: bytes[20..36].try_into().unwrap(),
        condition_tail: words[4] as u8,
        serial: 0,
        owner: EffectGroupOwnerState::default(),
    };
    let rows: [EffectRow; 4] =
        std::array::from_fn(|i| words[9 + i * 25..34 + i * 25].try_into().unwrap());
    let group: &[EffectRow] = &rows[..words[1] as usize];
    let mut host = host();
    let mut stack = X87Stack::EMPTY;
    if words[2] >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if words[2] >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    let mut mxcsr = words[3];
    let mut cell = 0;
    play_effect_group_2800(
        &mut state,
        &mut motion(&mut [[0; 3]; 4]),
        &inputs(&[group, group, group], &[], [0; 3]),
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
    for (i, event) in host.events.iter().enumerate() {
        let Event::Coordinate(slot, xyz) = event else {
            panic!("unexpected effect callback {event:?}");
        };
        let slot: u32 = match slot {
            EffectCoordinateSlot::Slot0c => 0x0c,
            EffectCoordinateSlot::Slot10 => 0x10,
        };
        for (j, word) in [slot, xyz[0], xyz[1], xyz[2]].into_iter().enumerate() {
            let offset = i * 16 + j * 4;
            out[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    out[64..68].copy_from_slice(&(host.events.len() as u32).to_le_bytes());
    out[68..84].copy_from_slice(&state.conditions);
    out[84..88].copy_from_slice(&u32::from(stack.status).to_le_bytes());
    out[88..92].copy_from_slice(&u32::from(stack.tags).to_le_bytes());
    out[92..172].copy_from_slice(&stack.st.concat());
    out[172..176].copy_from_slice(&mxcsr.to_le_bytes());
    out[176..180].copy_from_slice(&1_u32.to_le_bytes());
    0
}

#[test]
fn coordinate_slots_keep_signed_integer_scale_and_order() {
    let mut words = [0; 109];
    words[..5].copy_from_slice(&[0, 2, 0, 0x1f80, 0x80]);
    words[12..16].copy_from_slice(&[12, i32::MIN as u32, 0, i32::MAX as u32]);
    words[37..41].copy_from_slice(&[13, 1000, (-1000_i32) as u32, 1]);
    let mut bytes = packet(words);
    run(&mut bytes);
    let out = &bytes[REQUEST..];
    assert_eq!(u32::from_le_bytes(out[0..4].try_into().unwrap()), 0x0c);
    assert_eq!(u32::from_le_bytes(out[8..12].try_into().unwrap()), 0);
    assert_eq!(u32::from_le_bytes(out[16..20].try_into().unwrap()), 0x10);
    assert_eq!(
        u32::from_le_bytes(out[20..24].try_into().unwrap()),
        1.0_f32.to_bits()
    );
    assert_eq!(
        u32::from_le_bytes(out[24..28].try_into().unwrap()),
        (-1.0_f32).to_bits()
    );
}

#[test]
#[ignore = "requires the 32-bit coordinate Control oracle and GOG DLLs"]
fn coordinates_match_original() {
    let mut inputs = Vec::new();
    for kind in [12, 13] {
        for value in [
            0,
            1,
            u32::MAX,
            0x8000_0000,
            0x7fff_ffff,
            16_777_217,
            (-1000_i32) as u32,
        ] {
            for mode in 0..3 {
                let mut words = [0; 109];
                words[..5].copy_from_slice(&[0, 1, mode, 0x1f80, 0x80]);
                words[12..16].copy_from_slice(&[kind, value, value.wrapping_neg(), !value]);
                inputs.push(packet(words));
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
#[ignore = "requires the 32-bit coordinate Control oracle and GOG DLLs"]
fn generated_coordinates_match_original() {
    use crate::property;
    use proptest::prelude::*;
    property::compare(
        "Control.dll +0x2800 coordinates",
        property::seed(0x280c),
        1024,
        (
            any::<u32>(),
            any::<[u32; 4]>(),
            proptest::array::uniform4((
                prop::sample::select(vec![12, 13, 6, 9, 16, 22, 28]),
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
            )),
            0_u32..=4,
            0_u32..=2,
            0_u32..=3,
            0_u32..=1,
        ),
        |(tail, conditions, rows, count, mode, group, csr_mode)| {
            let mut words = [0; 109];
            words[..5].copy_from_slice(&[
                group,
                count,
                mode,
                if csr_mode == 0 { 0x1f80 } else { 0x9f80 },
                tail,
            ]);
            words[5..9].copy_from_slice(&conditions);
            for (i, (kind, flags, x, y, z)) in rows.into_iter().enumerate() {
                let row = &mut words[9 + i * 25..34 + i * 25];
                row[..7].copy_from_slice(&[flags, conditions[0], conditions[1], kind, x, y, z]);
            }
            packet(words)
        },
        original,
        run,
    );
}
