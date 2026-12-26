use super::ClanAiEvents;
use crate::clan_problem_priority::StartPass;
use fparkan_script::{
    parse_varset, Handler2Record, Handler2RecordKey, ScriptEvent, ScriptPackage, VarSetDefault,
};
use std::collections::BTreeSet;

// ai.dll c19cd6cd... RVA 0x59f0 and 0x1bf0. The local x86 fixture and its
// vectors.tsv are under target/oracle/ai-problems0-20261226. Rebuild and run
// with the PowerShell commands at the top of Problems0Oracle.cs.
// Each row contains kind, the two key words, payload, priority bits, record
// +0x2c (word_3), and counter.
const C: [u32; 7] = [3, 0x80000011, 0, 90, 0x3e800000, 70, 2];
const A: [u32; 7] = [3, 0x80000010, 0, 91, 0x3f0b851f, 11, 4];
const B: [u32; 7] = [4, 0x80000020, 0, 93, 0x3f0cd403, 12, 3];
const A_RAISED: [u32; 7] = [3, 0x80000010, 0, 94, 0x3f0cd403, 11, 8];
const A_TIED: [u32; 7] = [3, 0x80000010, 0, 95, 0x3f0cd403, 11, 12];
const D: [u32; 7] = [3, 0x80000010, 1, 96, 0x3e4ccccd, 13, 1];

fn row(record: &Handler2Record) -> [u32; 7] {
    [
        record.key.word_0,
        record.key.argument_0,
        record.key.argument_1,
        record.argument_2,
        record.scalar_1.to_bits(),
        record.word_3,
        record.counter,
    ]
}

#[test]
fn native_submit_then_start_pass() {
    let varset = parse_varset(b"VAR(DWORD, PBM_A, 3)\nVAR(DWORD, PBM_B, 4)\n").unwrap();
    let events = [
        "PBM_A_Start\0",
        "PBM_A_Continue\0",
        "PBM_B_Start\0",
        "PBM_B_Continue\0",
    ]
    .into_iter()
    .map(|name| ScriptEvent {
        name_len: (name.len() - 1) as u32,
        name_raw: name.as_bytes().to_vec(),
        event_word: 0,
        instructions: Vec::new(),
    })
    .collect();
    let package = ScriptPackage {
        opcode_handler_count: 73,
        events,
        trailing_bytes: Vec::new(),
        raw: Vec::<u8>::new().into(),
    };
    // Inputs and expected rows come from the x86 fixture, including lower-weight
    // rejection and two refreshes with different incoming increments.
    let submissions = [
        (0, 0x3e800000, 2, 70, 0x80000011, 0, 90),
        (0, 0x3f0b851f, 4, 11, 0x80000010, 0, 91),
        (1, 0x3f0cd403, 3, 12, 0x80000020, 0, 93),
        (0, 0x3f000000, 99, 22, 0x80000010, 0, 92),
        (0, 0x3f0cd403, 99, 23, 0x80000010, 0, 94),
        (0, 0x3f0cd403, 100, 24, 0x80000010, 0, 95),
        (0, 0x3e4ccccd, 1, 13, 0x80000010, 1, 96),
    ];
    let snapshots: [&[[u32; 7]]; 7] = [
        &[C],
        &[C, A],
        &[C, A, B],
        &[C, A, B],
        &[C, A_RAISED, B],
        &[C, A_TIED, B],
        &[C, A_TIED, B, D],
    ];
    for scenario in 0..2 {
        let mut ai = ClanAiEvents::default();
        for (step, &(kind, weight, increment, word_3, key0, key1, payload)) in
            submissions.iter().enumerate()
        {
            let values = [
                VarSetDefault::Dword(3),
                VarSetDefault::Dword(4),
                VarSetDefault::FloatBits(weight),
                VarSetDefault::Dword(increment),
                VarSetDefault::Dword(word_3),
                VarSetDefault::Dword(key0),
                VarSetDefault::Dword(key1),
                VarSetDefault::Dword(payload),
            ];
            ai.submit_problem(0, &package, &varset, &values, &[kind, 2, 3, 4, 5, 6, 7])
                .unwrap();
            let actual: Vec<_> = ai.problems[&0].records().iter().map(row).collect();
            assert_eq!(actual, snapshots[step], "scenario {scenario}, step {step}");
        }

        let records = ai.problems[&0].records();
        let mut pass = StartPass::default();
        let mut active = BTreeSet::<Handler2RecordKey>::new();
        let mut dispatches = Vec::new();
        // The native dispatch hook leaves record 1 ready in scenario 0 and
        // marks every other dispatched record active. This reproduces the
        // fixture's chosen callback outcomes without a game world.
        loop {
            let batch = pass.next_batch(records, |key| active.contains(&key));
            if batch.is_empty() {
                break;
            }
            let mut stalled = false;
            for record in batch.iter().rev() {
                let index = records
                    .iter()
                    .position(|entry| entry.key == record.key)
                    .unwrap();
                dispatches.push((
                    index,
                    record.key.word_0,
                    record.key.argument_0,
                    record.key.argument_1,
                ));
                if scenario == 0 && index == 1 {
                    stalled = true;
                } else {
                    active.insert(record.key);
                }
            }
            if stalled {
                pass.stop_after_batch();
            }
        }
        let expected = if scenario == 0 {
            vec![(1, 3, 0x80000010, 0), (2, 4, 0x80000020, 0)]
        } else {
            vec![
                (1, 3, 0x80000010, 0),
                (2, 4, 0x80000020, 0),
                (0, 3, 0x80000011, 0),
                (3, 3, 0x80000010, 1),
            ]
        };
        assert_eq!(dispatches, expected, "scenario {scenario}");
        let final_rows: Vec<_> = records.iter().map(row).collect();
        assert_eq!(final_rows, [C, A_TIED, B, D], "scenario {scenario}");
        // The native final +0x18 words are 0,0,1,0 in scenario 0 and
        // 1,1,1,1 in scenario 1. The callback supplies these outcomes here.
        let active_words: Vec<_> = records
            .iter()
            .map(|record| u8::from(active.contains(&record.key)))
            .collect();
        let expected_active = if scenario == 0 {
            [0, 0, 1, 0]
        } else {
            [1, 1, 1, 1]
        };
        assert_eq!(active_words, expected_active, "scenario {scenario}");
    }
}
