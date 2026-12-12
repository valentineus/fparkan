use crate::MissionScriptHostEffect::{self, MissionCompleted, MissionFailed, NoChange, Unhandled};
use crate::MissionScriptOutcome::{self, Active, Completed, Failed};
use crate::{apply_recovered_script_host_callback, MissionMode, VmHostCallbackCommand};

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

// Вход: режим, команда, значение, запрет AutoDemo, статус, флаг приложения.
// Для повторного вызова исход намеренно расходится со статусом.
const VECTORS: &[(
    [u32; 6],
    MissionScriptOutcome,
    MissionScriptHostEffect,
    u32,
    MissionScriptOutcome,
)] = &[
    ([0, 0, 0, 0, 5, 127], Active, MissionFailed, 1, Failed),
    ([0, 0, 0, 0, 1, 127], Completed, NoChange, 1, Completed),
    ([0, 0, 1, 0, 1, 127], Active, MissionCompleted, 0, Completed),
    ([0, 0, 1, 0, 0, 127], Failed, NoChange, 0, Failed),
    ([0, 0, 0, 0, 0, 127], Completed, MissionFailed, 1, Failed),
    ([0, 0, 0, 1, 5, 127], Active, Unhandled, 5, Active),
    ([1, 0, 0, 0, 5, 127], Active, Unhandled, 5, Active),
    ([0, 0, 2, 0, 5, 127], Active, Unhandled, 5, Active),
    ([0, 0, 0, 0, 4, 1], Active, MissionFailed, 1, Failed),
    ([0, 0, 1, 0, 4, 0], Active, MissionCompleted, 0, Completed),
    ([2, 5, 0, 1, 5, 127], Active, Unhandled, 5, Active),
    ([0, 0, u32::MAX, 0, 5, 127], Active, Unhandled, 5, Active),
];

fn packet(input: [u32; 6]) -> Vec<u8> {
    let mut bytes = vec![0xa5; 64];
    for (slot, value) in bytes.chunks_exact_mut(4).zip(input.into_iter().chain([0])) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn read_word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn run_callback(bytes: &mut [u8], outcome: &mut MissionScriptOutcome) -> MissionScriptHostEffect {
    let mode = if read_word(bytes, 12) == 0 {
        MissionMode::SingleMission
    } else {
        MissionMode::AutoDemo
    };
    let mut status = read_word(bytes, 16);
    let effect = apply_recovered_script_host_callback(
        mode,
        &mut status,
        outcome,
        VmHostCallbackCommand {
            mode: read_word(bytes, 0),
            first: read_word(bytes, 4),
            second: read_word(bytes, 8),
        },
    );
    bytes[16..20].copy_from_slice(&status.to_le_bytes());
    effect
}

#[test]
fn script_host_preserves_recorded_mission_result_transitions() {
    for &(input, mut outcome, expected_effect, expected_status, expected_outcome) in VECTORS {
        let mut actual = packet(input);
        let mut expected = actual.clone();
        expected[16..20].copy_from_slice(&expected_status.to_le_bytes());
        assert_eq!(
            run_callback(&mut actual, &mut outcome),
            expected_effect,
            "{input:?}"
        );
        assert_eq!(outcome, expected_outcome, "{input:?}");
        assert_eq!(actual, expected, "{input:?}");
    }
}

// Нативные ожидания для обвязки: Rust возвращает эффект и меняет исход со
// статусом. Вызов звука, запись app+0x157 и EAX проверяются только у DLL.
fn expected_native_result(bytes: &mut [u8]) -> u32 {
    let old_status = read_word(bytes, 16);
    let old_flag = read_word(bytes, 20);
    let mut outcome = Active;
    let (voice, flag): (&[u8], u32) = match run_callback(bytes, &mut outcome) {
        MissionFailed => (b"VOICE_MISSION_FAIL\0", 0),
        MissionCompleted => (b"VOICE_MISSION_COMPLETE\0", 1),
        NoChange | Unhandled => return 1,
    };
    bytes[20..24].copy_from_slice(&flag.to_le_bytes());
    for (slot, value) in bytes[24..40]
        .chunks_exact_mut(4)
        .zip([1, old_status, old_flag, 0])
    {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    bytes[40..40 + voice.len()].copy_from_slice(voice);
    1
}

// SHA-256 d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa
#[test]
#[ignore = "requires the original 32-bit GOG iron3d.dll"]
fn mission_result_matches_iron3d_dll() {
    let inputs: Vec<_> = VECTORS.iter().map(|&(input, ..)| packet(input)).collect();
    oracle::compare_abi(
        "iron3d.dll",
        0x611d0,
        0xe42cc,
        "missionresult",
        &inputs,
        expected_native_result,
    );
}
