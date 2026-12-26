use super::*;

// The trace records CW/SW/TW/MXCSR, without the residual x87 register bytes.
#[test]
#[ignore = "requires FPARKAN_CONTROL_DRIVE_SELECTION_REPLAY pointing to a live trace"]
fn live_weights_match_original() {
    let path = std::env::var_os("FPARKAN_CONTROL_DRIVE_SELECTION_REPLAY")
        .expect("set FPARKAN_CONTROL_DRIVE_SELECTION_REPLAY to the trace TSV");
    let trace = std::fs::read_to_string(path).expect("read drive selection trace");
    let mut input = None;
    let mut result = None;
    let mut states = Vec::new();
    let mut rows = Vec::new();
    for line in trace.lines() {
        let mut fields = line.split('\t');
        let name = fields.next().unwrap();
        if !matches!(name, "WEIGHTS_IN" | "WEIGHTS_OUT" | "WEIGHTS" | "STATE") {
            continue;
        }
        let words: Vec<u32> = fields
            .map(|word| u32::from_str_radix(word, 16).expect("hexadecimal trace word"))
            .collect();
        match name {
            "WEIGHTS_IN" => {
                assert!(input.replace(words).is_none(), "duplicate WEIGHTS_IN");
            }
            "WEIGHTS_OUT" => {
                assert!(result.replace(words).is_none(), "duplicate WEIGHTS_OUT");
            }
            "STATE" => states.push(words),
            "WEIGHTS" => rows.push(words),
            _ => unreachable!(),
        }
    }
    let input = input.expect("WEIGHTS_IN");
    let result = result.expect("WEIGHTS_OUT");
    assert_eq!(input.len(), 6);
    assert_eq!(result.len(), 5);
    assert_eq!((input[0], input[1]), (53, 2));
    assert_eq!((input[2], result[0]), (0x007f, 0x007f));
    assert_eq!(input[5], result[3], "MXCSR changed");
    let count = input[0] as usize;
    let mut records = vec![[0; 39]; count];
    let mut authored = vec![0; count * count];
    let mut expected = vec![0; count * count];
    assert_eq!(states.len(), count);
    assert_eq!(rows.len(), count);
    let mut seen_states = vec![false; count];
    let mut seen_rows = vec![false; count];
    for state in states {
        assert_eq!(state.len(), 40);
        let index = state[0] as usize;
        assert!(!std::mem::replace(&mut seen_states[index], true));
        records[index].copy_from_slice(&state[1..]);
    }
    for row in rows {
        assert_eq!(row.len(), 1 + 2 * count);
        let index = row[0] as usize;
        assert!(!std::mem::replace(&mut seen_rows[index], true));
        let range = index * count..(index + 1) * count;
        authored[range.clone()].copy_from_slice(&row[1..=count]);
        expected[range].copy_from_slice(&row[1 + count..]);
    }
    let records_before = records.clone();
    let authored_before = authored.clone();
    let mut weights = vec![SENTINEL; count * count];
    let mut stack = X87Stack {
        status: input[3].try_into().unwrap(),
        tags: input[4].try_into().unwrap(),
        ..X87Stack::EMPTY
    };
    initialize_transition_weights_1790(
        count as u32,
        |index| records.get(index as usize),
        &authored,
        &mut weights,
        &mut stack,
    )
    .unwrap();
    assert_eq!(records, records_before, "state input changed");
    assert_eq!(authored, authored_before, "authored input changed");
    for (index, (actual, expected)) in weights.iter().zip(expected).enumerate() {
        assert_eq!(
            *actual,
            expected,
            "weight [{}, {}]",
            index / count,
            index % count
        );
    }
    assert_eq!(u32::from(stack.status), result[1], "x87 status");
    assert_eq!(u32::from(stack.tags), result[2], "x87 tags");
}
