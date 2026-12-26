use super::*;

const THOUSAND: u32 = 0x447a_0000;
const RATE4: u32 = 0x4080_0000;
const HALF_TURN_ABOVE: u32 = 0x3f00_0001;

fn binding(flags: u32, rate: u32) -> TimelineBinding {
    TimelineBinding {
        node: 0x1234_5678,
        binding_flags: flags,
        authored_flags: 0xabc0_1234,
        initial: 0x3e80_0000,
        rate,
    }
}

fn row(binding: u32, previous: u32, target: u32) -> TimelineTrack {
    TimelineTrack {
        binding,
        current: 0xaabb_ccdd,
        previous,
        target,
        wrap: 0x80,
    }
}

fn clock(start_ms: u32, end_ms: u32) -> TimelineClock {
    TimelineClock {
        start_ms,
        end_ms,
        inverse_ms: 0xabcdef12,
    }
}

// Control.dll 0x22120, independently captured with CW=007f.
// Each case holds start, old end, previous, target, flags, multiplier, rate,
// new end and the x87 status word.
#[test]
fn deadline_matches_native_words_and_status() {
    #[rustfmt::skip]
    let cases = [
        // Ordinary travel, equality and an existing later deadline.
        (THOUSAND, THOUSAND, 0, HALF, 0, ONE, RATE4, 0x448c_a000, 0x0100),
        (THOUSAND, 0x448c_a000, 0, HALF, 0, ONE, RATE4, 0x448c_a000, 0x4000),
        (THOUSAND, 0x4492_4000, 0, HALF, 0, ONE, RATE4, 0x4492_4000, 0),
        (THOUSAND, THOUSAND, HALF, 0, 0, ONE, RATE4, 0x448c_a000, 0x0100),
        (THOUSAND, THOUSAND, 0, HALF, 0, HALF, RATE4, 0x449c_4000, 0x0100),
        // Cyclic direction and both sides of the half-turn boundary.
        (THOUSAND, THOUSAND, 0x3e00_0000, 0x3f60_0000, 1, ONE, RATE4, 0x4484_d000, 0x0100),
        (THOUSAND, THOUSAND, 0x3f60_0000, 0x3e00_0000, 1, ONE, RATE4, 0x4484_d000, 0x0100),
        (THOUSAND, THOUSAND, 0, HALF, 1, ONE, RATE4, 0x448c_a000, 0x0100),
        (0, 0, 0, 0x3eff_ffff, 1, ONE, RATE4, 0x42f9_ffff, 0x0120),
        (0, 0, 0, HALF_TURN_ABOVE, 1, ONE, RATE4, 0x42f9_fffe, 0x0120),
        (0, 0, HALF_TURN_ABOVE, 0, 1, ONE, RATE4, 0x42f9_fffe, 0x0120),
        (THOUSAND, THOUSAND, 0x3e00_0000, 0x3f60_0000, 0, ONE, RATE4, 0x4494_7000, 0x0100),
        (0, 0xc47a_0000, 0, 0x4010_0000, 1, ONE, RATE4, 0xc39c_4000, 0x0100),
        // Zero travel and equal signed-zero candidates.
        (THOUSAND, THOUSAND, HALF, HALF, 0, ONE, RATE4, THOUSAND, 0x4000),
        (0x8000_0000, 0, 0, 0x8000_0000, 0, ONE, RATE4, 0x8000_0000, 0x4000),
        (0, 0x8000_0000, 0x8000_0000, 0, 0, ONE, RATE4, 0, 0x4000),
        // Zero and negative rates retain the original division behavior.
        (THOUSAND, THOUSAND, 0, HALF, 0, ONE, 0, 0x7f80_0000, 0x0104),
        (THOUSAND, 0xc47a_0000, 0, HALF, 0, ONE, 0x8000_0000, 0xc47a_0000, 0x0004),
        (THOUSAND, 0xc47a_0000, 0, HALF, 0, ONE, 0xc080_0000, 0x445a_c000, 0x0100),
        // Extended intermediates survive binary32 overflow.
        (0, 0, 0, 0x7f7f_ffff, 0, 0x4000_0000, 0x7f7f_ffff, 0x43fa_0000, 0x0120),
        (0, 0, 0, 0x7f7f_ffff, 0, ONE, 0x7f7f_ffff, THOUSAND, 0x0120),
        // Denormals and unordered comparisons.
        (0, 0, 0, 1, 0, ONE, RATE4, 0x0000_00fa, 0x0102),
        (THOUSAND, THOUSAND, 0, 0x7f80_1234, 1, ONE, RATE4, 0xffc0_1234, 0x4501),
        (THOUSAND, THOUSAND, HALF, HALF, 0, ONE, 0, 0xffc0_0000, 0x4501),
        (THOUSAND, 0x7fc1_2345, 0, HALF, 0, ONE, RATE4, 0x448c_a000, 0x4501),
    ];
    for (i, (start, end, previous, target, flags, multiplier, rate, expected, status)) in
        cases.into_iter().enumerate()
    {
        let bindings = [binding(!flags, ONE), binding(flags, rate)];
        let rows = [row(0, HALF, 0), row(1, previous, target)];
        let mut timer = clock(start, end);
        let mut stack = X87Stack::EMPTY;
        timer
            .extend_end_22120(&bindings, &rows, 1, multiplier, &mut stack)
            .unwrap();
        assert_eq!(timer, clock(start, expected), "case {i}");
        assert_eq!(stack.status, status, "case {i}");
        assert_eq!(stack.tags, X87Stack::EMPTY.tags, "case {i}");
    }
}

#[test]
fn shared_deadline_keeps_the_largest_travel_time_in_either_order() {
    let bindings = [binding(1, RATE4), binding(0, 0x4000_0000)];
    let rows = [row(0, 0, HALF), row(1, 0x3e80_0000, 0x3f40_0000)];
    for (first, second) in [(0, 1), (1, 0)] {
        let mut timer = clock(THOUSAND, THOUSAND);
        let mut stack = X87Stack::EMPTY;
        timer
            .extend_end_22120(&bindings, &rows, first, ONE, &mut stack)
            .unwrap();
        assert_eq!(
            timer.end_ms,
            if first == 0 { 0x448c_a000 } else { 0x449c_4000 }
        );
        assert_eq!(stack.status, 0x0100);
        timer
            .extend_end_22120(&bindings, &rows, second, ONE, &mut stack)
            .unwrap();
        assert_eq!(timer, clock(THOUSAND, 0x449c_4000));
        assert_eq!(stack.status, if first == 0 { 0x0100 } else { 0 });
        assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    }
}

#[test]
fn authored_gun_rate_and_recorded_clock_reach_the_native_deadline() {
    // Single.01 LTW-3 component 10, o_gun_ba_10.ctl row 1. The clock
    // is from AutoDemo trace 233055, records 8, 10 and 11. This combines
    // authored data with a recorded clock for a controlled comparison.
    let bindings = [binding(0, ONE), binding(0, 0x4020_0000)];
    let rows = [row(0, HALF, 0), row(1, 0, HALF)];
    let mut timer = clock(0x4d16_5d25, 0x4d16_5d25);
    let mut stack = X87Stack::EMPTY;
    timer
        .extend_end_22120(&bindings, &rows, 1, ONE, &mut stack)
        .unwrap();
    assert_eq!(timer, clock(0x4d16_5d25, 0x4d16_5d32));
    assert_eq!(stack.status, 0x0120);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
}

#[test]
fn invalid_deadline_inputs_leave_clock_and_x87_untouched() {
    let mut timer = clock(THOUSAND, THOUSAND);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(HALF);
    let old_stack = stack;
    let old_timer = timer;
    let bindings = [binding(0, RATE4)];
    let rows = [row(0, 0, HALF), row(3, 0, HALF)];
    assert_eq!(
        timer.extend_end_22120(&bindings, &rows, 2, ONE, &mut stack),
        Err(TimelineError::MissingRow { row_position: 2 })
    );
    assert_eq!(
        timer.extend_end_22120(&bindings, &rows, 1, ONE, &mut stack),
        Err(TimelineError::MissingBinding { row: 1, binding: 3 })
    );
    assert_eq!(timer, old_timer);
    assert_eq!(stack, old_stack);
}

// Header, binding words, track words and replies match the deadline oracle.
const BINDINGS: usize = 9;
const TRACKS: usize = 29;
const REPLY: usize = 49;
const WORDS: usize = 53;

fn deadline_packet(
    clock: TimelineClock,
    bindings: &[TimelineBinding],
    rows: &[TimelineTrack],
    calls: [(u32, u32); 2],
) -> Vec<u8> {
    assert!((2..=4).contains(&bindings.len()) && (2..=4).contains(&rows.len()));
    let mut bytes = vec![0xa5; 4 * WORDS];
    for (i, value) in [
        clock.start_ms,
        clock.end_ms,
        clock.inverse_ms,
        bindings.len() as u32,
        rows.len() as u32,
        calls[0].0,
        calls[0].1,
        calls[1].0,
        calls[1].1,
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut bytes, i, value);
    }
    for (i, binding) in bindings.iter().enumerate() {
        for (j, value) in [
            binding.node,
            binding.binding_flags,
            binding.authored_flags,
            binding.initial,
            binding.rate,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut bytes, BINDINGS + 5 * i + j, value);
        }
    }
    for (i, row) in rows.iter().enumerate() {
        for (j, value) in [
            row.binding,
            row.current,
            row.previous,
            row.target,
            (0xcafe_ab00 ^ ((i as u32) << 8)) | u32::from(row.wrap),
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut bytes, TRACKS + 5 * i + j, value);
        }
    }
    bytes
}

fn run_deadline_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), WORDS * 4);
    let binding_count = word(bytes, 3) as usize;
    let row_count = word(bytes, 4) as usize;
    if !(2..=4).contains(&binding_count)
        || !(2..=4).contains(&row_count)
        || (0..row_count).any(|i| word(bytes, TRACKS + 5 * i) as usize >= binding_count)
        || word(bytes, 5) as usize >= row_count
        || word(bytes, 7) as usize >= row_count
    {
        return 1;
    }
    let bindings: [TimelineBinding; 4] = std::array::from_fn(|i| {
        let at = BINDINGS + 5 * i;
        TimelineBinding {
            node: word(bytes, at),
            binding_flags: word(bytes, at + 1),
            authored_flags: word(bytes, at + 2),
            initial: word(bytes, at + 3),
            rate: word(bytes, at + 4),
        }
    });
    let rows: [TimelineTrack; 4] = std::array::from_fn(|i| {
        let at = TRACKS + 5 * i;
        TimelineTrack {
            binding: word(bytes, at),
            current: word(bytes, at + 1),
            previous: word(bytes, at + 2),
            target: word(bytes, at + 3),
            wrap: word(bytes, at + 4) as u8,
        }
    });
    let mut timer = TimelineClock {
        start_ms: word(bytes, 0),
        end_ms: word(bytes, 1),
        inverse_ms: word(bytes, 2),
    };
    let mut stack = X87Stack::EMPTY;
    for i in 0..2 {
        let position = word(bytes, 5 + 2 * i);
        let multiplier = word(bytes, 6 + 2 * i);
        timer
            .extend_end_22120(
                &bindings[..binding_count],
                &rows[..row_count],
                position,
                multiplier,
                &mut stack,
            )
            .unwrap();
        assert_eq!(timer.start_ms, word(bytes, 0));
        assert_eq!(timer.inverse_ms, word(bytes, 2));
        assert_eq!(stack.tags, X87Stack::EMPTY.tags);
        assert_eq!(stack.status & 0x3800, 0);
        put(bytes, REPLY + 2 * i, timer.end_ms);
        put(bytes, REPLY + 2 * i + 1, u32::from(stack.status));
    }
    0
}

#[test]
fn deadline_packet_rejects_out_of_range_before_either_call() {
    let bindings = [binding(1, RATE4), binding(0, ONE)];
    let rows = [row(0, 0, HALF), row(1, 0, HALF)];
    let input = deadline_packet(
        clock(THOUSAND, THOUSAND),
        &bindings,
        &rows,
        [(0, ONE), (1, ONE)],
    );
    for (index, value) in [(3, 1), (4, 1), (5, 2), (7, 2), (TRACKS, 2)] {
        let mut bytes = input.clone();
        put(&mut bytes, index, value);
        let before = bytes.clone();
        assert_eq!(run_deadline_packet(&mut bytes), 1);
        assert_eq!(bytes, before);
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 oracle"]
fn deadline_vectors_match_original() {
    let bindings = [binding(1, RATE4), binding(0, 0x4000_0000)];
    let rows = [row(0, 0, HALF), row(1, 0x3e80_0000, 0x3f40_0000)];
    let mut inputs = Vec::new();
    for calls in [
        [(0, ONE), (1, ONE)],
        [(1, ONE), (0, ONE)],
        [(0, HALF), (0, ONE)],
    ] {
        inputs.push(deadline_packet(
            clock(THOUSAND, THOUSAND),
            &bindings,
            &rows,
            calls,
        ));
    }
    let cases = [
        (0x8000_0000, 0, 0, 0x8000_0000, 0, ONE, RATE4),
        (0, 0x8000_0000, 0x8000_0000, 0, 0, ONE, RATE4),
        (0, 0, 0, 0x7f7f_ffff, 0, 0x4000_0000, 0x7f7f_ffff),
        (0, 0, 0, 0x7f7f_ffff, 0, ONE, 0x7f7f_ffff),
        (0, 0, 0, 0x3eff_ffff, 1, ONE, RATE4),
        (0, 0, 0, HALF_TURN_ABOVE, 1, ONE, RATE4),
        (THOUSAND, THOUSAND, 0, 0x7f80_1234, 1, ONE, RATE4),
        (0x4d16_5d25, 0x4d16_5d25, 0, HALF, 0, ONE, 0x4020_0000),
    ];
    for (start, end, previous, target, flags, multiplier, rate) in cases {
        let bindings = [binding(!flags, ONE), binding(flags, rate)];
        let rows = [row(0, HALF, 0), row(1, previous, target)];
        inputs.push(deadline_packet(
            clock(start, end),
            &bindings,
            &rows,
            [(1, multiplier), (1, multiplier)],
        ));
    }
    crate::oracle::compare_abi(
        "Control.dll",
        0x22120,
        0,
        "controltimelinedeadline",
        &inputs,
        run_deadline_packet,
    );
}

fn bits() -> impl proptest::strategy::Strategy<Value = u32> {
    use proptest::prelude::*;
    let special = vec![
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x0080_0000,
        0x3eff_ffff,
        HALF,
        HALF_TURN_ABOVE,
        ONE,
        0xbf80_0000,
        RATE4,
        THOUSAND,
        0x7f7f_ffff,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f80_1234,
        0x4d16_5d25,
    ];
    prop_oneof![
        3 => any::<u32>(),
        5 => proptest::sample::select(special),
        4 => (-256_i32..=256).prop_map(|n| (n as f32 / 8.0).to_bits()),
        3 => (any::<u32>(), 0x7c_u32..=0x90).prop_map(|(v, e)| (v & 0x807f_ffff) | (e << 23)),
    ]
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 oracle"]
fn deadline_generated_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;

    property::compare(
        "Control.dll RVA 0x22120",
        property::seed(0x22120),
        1024,
        (
            bits(),
            bits(),
            any::<u32>(),
            2_usize..=4,
            2_usize..=4,
            proptest::array::uniform4((any::<u32>(), any::<u32>(), any::<u32>(), bits(), bits())),
            proptest::array::uniform4((any::<u32>(), bits(), bits(), bits(), any::<u8>())),
            any::<u32>(),
            any::<u32>(),
            any::<bool>(),
            bits(),
            bits(),
        ),
        |(
            start,
            end,
            inverse,
            binding_count,
            row_count,
            binding_data,
            row_data,
            a,
            b,
            repeat,
            m0,
            m1,
        )| {
            let bindings =
                binding_data.map(|(node, binding_flags, authored_flags, initial, rate)| {
                    TimelineBinding {
                        node,
                        binding_flags,
                        authored_flags,
                        initial,
                        rate,
                    }
                });
            let first_binding = row_data[0].0 % binding_count as u32;
            let rows: [TimelineTrack; 4] = std::array::from_fn(|i| {
                let (index, current, previous, target, wrap) = row_data[i];
                let binding = match i {
                    0 => first_binding,
                    1 => {
                        (first_binding + 1 + index % (binding_count as u32 - 1))
                            % binding_count as u32
                    }
                    _ => index % binding_count as u32,
                };
                TimelineTrack {
                    binding,
                    current,
                    previous,
                    target,
                    wrap,
                }
            });
            let p0 = a % row_count as u32;
            let p1 = if repeat {
                p0
            } else {
                (p0 + 1 + b % (row_count as u32 - 1)) % row_count as u32
            };
            deadline_packet(
                TimelineClock {
                    start_ms: start,
                    end_ms: end,
                    inverse_ms: inverse,
                },
                &bindings[..binding_count],
                &rows[..row_count],
                [(p0, m0), (p1, m1)],
            )
        },
        |inputs| {
            oracle::original_results("Control.dll", 0x22120, 0, "controltimelinedeadline", inputs)
        },
        run_deadline_packet,
    );
}
