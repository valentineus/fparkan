//! Control.dll +2800 type 7 dispatch to the owner amount and stage paths.

use super::*;

#[test]
fn node_delta_uses_clock_index_and_rereads_dirty_after_the_call() {
    for (clock, dirty, ordinal) in [
        (0, false, 7),
        (1, true, 7),
        (2, true, 8),
        (u32::MAX, false, 5),
    ] {
        let mut row = [0; 25];
        row[3] = 7;
        row[4] = 7;
        let mut host = host();
        host.clock_index = clock;
        host.node_amount = 0x3fc0_0000;
        host.node_dirty = !dirty;
        host.node_dirty_after = Some(dirty);
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let mut cell = 0;
        play_effect_group_2800(
            &mut state(),
            &mut motion(&mut [[0; 3]; 4]),
            &EffectGroupInputs {
                group_values: &[0x1234],
                ..inputs(&[&[row]], &[], [0; 3])
            },
            0,
            &mut EffectArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                normalize_cell: &mut cell,
            },
            &mut host,
        )
        .unwrap();
        let mut expected = vec![
            Event::ClockIndex(0x1234),
            Event::NodeDelta(ordinal, 0xbfc0_0000, 1),
        ];
        if dirty {
            expected.push(Event::NodeStage(ordinal, 1));
        }
        assert_eq!(host.events, expected);
    }
}
