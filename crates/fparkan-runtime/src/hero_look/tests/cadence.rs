use super::stock_look;
use fparkan_world::{manual_mouse_cadence_f100, InputSnapshot, ManualMouseState};
use fparkan_x87::X87Stack;
use std::f32::consts::TAU;

/// The two profiles have identical clock and filter words in
/// world-manual-clock.tsv. The legacy look has no WinMM cadence state.
#[test]
fn manual_mouse_cadence_matches_clock_rows_and_compares_legacy_look() {
    let mut look = stock_look();
    let mut mouse = ManualMouseState::default();
    let mut input = InputSnapshot::default();
    let mut stack = X87Stack::EMPTY;
    let mut first_difference = None;

    for (index, (now, raw, committed, publish, filter)) in [
        (
            40,
            [100, 100, 0],
            [100, 100, 0],
            0,
            [0x42be_0000, 0x42e4_0001],
        ),
        (65, [0, 0, 0], [100, 100, 0], 1, [0x42c7_8000, 0x42ef_6667]),
    ]
    .into_iter()
    .enumerate()
    {
        input.mouse_shift = raw;
        manual_mouse_cadence_f100(&mut input, &mut mouse, now, 0x3f80_0000, &mut stack);
        assert_eq!(mouse.last_ms, now, "row {index}");
        assert_eq!(mouse.pending, [0; 3], "row {index}");
        assert_eq!(mouse.committed, committed, "row {index}");
        assert_eq!(mouse.publish_flag, publish, "row {index}");
        assert_eq!(mouse.filtered, filter, "row {index}");

        look.advance([raw[0] as f32, raw[1] as f32], TAU, false, false);
        let legacy = look.filtered.map(f32::to_bits);
        if legacy != filter && first_difference.is_none() {
            first_difference = Some((index, legacy, filter));
        }
    }

    match first_difference {
        Some((index, legacy, reference)) => eprintln!(
            "legacy look first differs on row {index} with {legacy:08x?}, reference {reference:08x?}"
        ),
        None => eprintln!("legacy look matches both recorded filter rows"),
    }
}
