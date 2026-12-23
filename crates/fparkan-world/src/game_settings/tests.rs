//! GOG World3D.dll SHA-256
//! 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.

use super::*;

#[test]
fn settings_table_initializes_the_empty_records_at_a150() {
    let table = SettingsTable::new_a150();
    assert_eq!(table.count, 0);
    assert_eq!(table.entries, [[0xffff, 0]; 128]);
}

#[test]
fn set_a3b0_matches_the_native_option_vectors() {
    // s7j4-settings.txt, 140 O rows. The object IDs identify the addresses
    // selected by the original; the captured unaligned index is a DWORD.
    let keys = [0x001a001e, 0x0019001e, 0x001e001e, 0xff12000a, 0xffffffff];
    let index_low = [0x001a, 0x0019, 0x001e, 0xff12, 0xffff];
    let values = [0, 1, 0x8055ffff, 0x12345678];
    let index_high = [0x00000000, 0x00010000, 0xffff0000, 0x56780000];
    let objects = [
        [None, None, None, None, None],
        [None, None, None, None, None],
        [None, None, None, Some(2), None],
        [None, None, None, Some(2), None],
        [None, None, None, Some(2), None],
        [Some(5), Some(5), Some(5), Some(2), None],
        [Some(5), Some(5), Some(5), Some(2), None],
    ];
    for (n, expected_objects) in objects.into_iter().enumerate() {
        let mut table = SettingsTable {
            count: n as u32,
            entries: [[0xabcdffff, 0]; 128],
        };
        for (j, entry) in table.entries[..n].iter_mut().enumerate() {
            let section = if j == 0 || j >= 4 { 0x1e } else { 0xa };
            let object = if j == 0 || j == 2 { 0 } else { (j + 1) as u32 };
            *entry = [0xc0de0000 | section, object];
        }
        let original = table.entries;
        for ((key, low), object) in keys.into_iter().zip(index_low).zip(expected_objects) {
            for (value, high) in values.into_iter().zip(index_high) {
                let mut seen = None;
                let eax = table.set_a3b0(key, value, |object, index, value| {
                    assert!(seen.replace([object, index, value]).is_none());
                    0xe8ff00ee
                });
                let context = (n, key, value);
                assert_eq!(
                    seen,
                    object.map(|id| [id, high | low, value]),
                    "{context:08x?}"
                );
                assert_eq!(
                    eax,
                    object.map_or(n as u32, |_| 0xe8ff00ee),
                    "{context:08x?}"
                );
                assert_eq!(table.count, n as u32);
                assert_eq!(table.entries, original);
            }
        }
    }
}

#[test]
fn preset_a600_matches_native_mutating_callbacks() {
    // s7j4-settings.txt, 30 Q rows. In case 0 the stored addresses are
    // nonempty, but count is zero. In cases 2..4 the callback mutates the table.
    let expected: [(u32, &[u32], u32); 6] = [
        (0, &[], 0),
        (3, &[1, 3], 3),
        (3, &[1, 3, 6], 4),
        (3, &[1], 0),
        (3, &[1, 5, 3], 3),
        (3, &[1, 2, 3], 3),
    ];
    for preset in [0, 1, 2, 3, 0xffffffff] {
        for (case, (initial_count, objects, count)) in expected.into_iter().enumerate() {
            let mut table = SettingsTable {
                count: initial_count,
                entries: [[0xabcdffff, 0]; 128],
            };
            table.entries[0][1] = 1;
            table.entries[1][1] = if case == 5 { 2 } else { 0 };
            table.entries[2][1] = 3;
            let mut expected_entries = table.entries;
            if case == 2 {
                expected_entries[3][1] = 6;
            }
            if case == 4 {
                expected_entries[1][1] = 5;
            }
            let mut calls = Vec::new();
            let eax = table.preset_a600(preset, |state, object, argument| {
                let first = calls.is_empty();
                calls.push([object, argument]);
                if case == 2 && first {
                    state.count = 4;
                    state.entries[3][1] = 6;
                }
                if case == 3 {
                    state.count = 0;
                }
                if case == 4 {
                    state.entries[1][1] = 5;
                }
                0x12345678
            });
            let expected_calls = objects
                .iter()
                .map(|&object| [object, preset])
                .collect::<Vec<_>>();
            assert_eq!(calls, expected_calls, "case={case} preset={preset:08x}");
            assert_eq!(eax, count);
            assert_eq!(table.count, count);
            assert_eq!(table.entries, expected_entries);
        }
    }
}

#[test]
fn register_a640_matches_native_registration_and_overflow() {
    // s7j4-settings.txt, 30 A rows: count, hole, expected count, position.
    let cases = [
        (0, None, 1, 0),
        (1, None, 2, 1),
        (1, Some(0), 1, 0),
        (2, None, 3, 2),
        (2, Some(0), 2, 0),
        (2, Some(1), 2, 1),
        (127, None, 128, 127),
        (127, Some(0), 127, 0),
        (127, Some(1), 127, 1),
        (127, Some(125), 127, 125),
        (128, None, 129, 128),
        (128, Some(0), 128, 0),
        (128, Some(1), 128, 1),
        (128, Some(125), 128, 125),
        (128, Some(127), 128, 127),
    ];
    for (count, hole, expected_count, pos) in cases {
        for object in [0, 0xfefdfcfb] {
            let mut table = SettingsTable {
                count,
                entries: [[0xabcdffff, 0]; 128],
            };
            for j in 0..count {
                if Some(j) != hole {
                    table.entries[j as usize][1] = j + 90;
                }
            }
            let mut expected = table.entries;
            let mut messages = 0;
            let eax = table.register_a640(0x5555001e, object, |state, text, source| {
                messages += 1;
                assert_eq!((state.count, text, source), (129, 0x10023e38, 0));
                assert_eq!(state.entries, expected);
                0x1788ccee
            });
            if pos < 128 {
                expected[pos as usize] = [0xabcd001e, object];
                assert_eq!(messages, 0);
                assert_eq!(eax, pos);
            } else {
                assert_eq!(messages, 1);
                assert_eq!(eax, 0x1788ccee);
            }
            assert_eq!(table.count, expected_count);
            assert_eq!(table.entries, expected);
        }
    }
}

#[test]
fn register_a640_keeps_duplicate_sections_and_reuses_zero_addresses() {
    let mut table = SettingsTable::new_a150();
    assert_eq!(
        table.register_a640(0xaaaa001e, 7, |_, _, _| unreachable!()),
        0
    );
    assert_eq!(
        table.register_a640(0xbbbb001e, 0, |_, _, _| unreachable!()),
        1
    );
    assert_eq!(table.count, 2);
    assert_eq!(
        table.register_a640(0xcccc001e, 9, |_, _, _| unreachable!()),
        1
    );
    assert_eq!(table.count, 2);
    assert_eq!(&table.entries[..2], &[[0x001e, 7], [0x001e, 9]]);
    assert_eq!(
        table.set_a3b0(0x001a001e, 1, |object, index, value| {
            assert_eq!([object, index, value], [7, 0x0001001a, 1]);
            0xfeedface
        }),
        0xfeedface
    );
}
