use super::*;

const PACKET: usize = 384;
const ROWS: usize = 6;
const TRACE_COUNT: usize = 30;
const TRACE: usize = 31;
const STATUS: usize = 95;
const CLOCK: TimelineClock = TimelineClock {
    start_ms: 0x447a_0000, // 1000
    end_ms: 0x448c_a000,   // 1125
    inverse_ms: 0x3c03_126f,
};

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(clock: TimelineClock, now: u32, offset: u32, rows: &[TimelineTrack]) -> Vec<u8> {
    assert!(rows.len() <= 4);
    let mut bytes = vec![0xa5; PACKET];
    for (i, value) in [
        now,
        clock.start_ms,
        clock.end_ms,
        clock.inverse_ms,
        rows.len() as u32,
        offset,
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut bytes, i, value);
    }
    for (i, row) in rows.iter().enumerate() {
        for (j, value) in [
            row.node,
            row.binding_flags,
            row.authored_flags,
            row.previous,
            row.target,
            row.current,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut bytes, ROWS + 6 * i + j, value);
        }
    }
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), PACKET);
    let count = word(bytes, 4) as usize;
    if count > 4 || (count != 0 && word(bytes, ROWS + 1) & 0x40 != 0) {
        return 1;
    }
    let clock = TimelineClock {
        start_ms: word(bytes, 1),
        end_ms: word(bytes, 2),
        inverse_ms: word(bytes, 3),
    };
    let offset = word(bytes, 5);
    let mut rows: [TimelineTrack; 4] = std::array::from_fn(|i| {
        let at = ROWS + i * 6;
        TimelineTrack {
            node: word(bytes, at),
            binding_flags: word(bytes, at + 1),
            authored_flags: word(bytes, at + 2),
            previous: word(bytes, at + 3),
            target: word(bytes, at + 4),
            current: word(bytes, at + 5),
        }
    });
    let mut stack = X87Stack::EMPTY;
    let mut trace = Vec::new();
    let result = timeline_sample_21a30(
        clock,
        &mut rows[..count],
        word(bytes, 0),
        &mut stack,
        |call| {
            let (record, result) = match call {
                TimelineCall::Raw { node, current } => ([1, node, current, 0], 0),
                TimelineCall::Offset => ([2, 0, offset, 0], offset),
                TimelineCall::Pose {
                    node,
                    phase,
                    weight,
                } => ([3, node, phase, weight], 0),
                TimelineCall::Event { node, code, mask } => ([4, node, code, mask], 0),
            };
            trace.push(record);
            result
        },
    );
    assert_eq!(result, Ok(()));
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    assert_eq!(stack.status & 0x3800, 0);
    for (i, row) in rows[..count].iter().enumerate() {
        put(bytes, ROWS + 6 * i + 5, row.current);
    }
    assert!(trace.len() <= 16);
    put(bytes, TRACE_COUNT, trace.len() as u32);
    for (i, record) in trace.iter().enumerate() {
        for (j, &value) in record.iter().enumerate() {
            put(bytes, TRACE + 4 * i + j, value);
        }
    }
    put(bytes, STATUS, u32::from(stack.status));
    0
}

fn track(
    node: u32,
    binding_flags: u32,
    authored_flags: u32,
    previous: f32,
    target: f32,
) -> TimelineTrack {
    TimelineTrack {
        node,
        binding_flags,
        authored_flags,
        previous: previous.to_bits(),
        target: target.to_bits(),
        current: 0xdead_beef,
    }
}

fn sample(now: f32, offset: f32, rows: &mut [TimelineTrack]) -> (Vec<TimelineCall>, u16) {
    let mut stack = X87Stack::EMPTY;
    let mut calls = Vec::new();
    timeline_sample_21a30(CLOCK, rows, now.to_bits(), &mut stack, |call| {
        calls.push(call);
        offset.to_bits()
    })
    .unwrap();
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    (calls, stack.status)
}

#[test]
fn recoil_uses_binary32_factor_before_the_product() {
    for (now, expected) in [(1010.0, 0x3d23_d70b), (1051.0, 0x3e50_e561)] {
        let mut rows = [track(0, 0, 0, 0.0, 0.5)];
        let (calls, status) = sample(now, 0.0, &mut rows);
        assert_eq!(rows[0].current, expected);
        assert_eq!(
            calls,
            [
                TimelineCall::Offset,
                TimelineCall::Pose {
                    node: 0,
                    phase: expected,
                    weight: ONE
                },
            ]
        );
        assert_eq!(status, 0x0120);
        // The old f64 calculation rounds one bit lower on these samples.
        let old = (0.5_f64 * (f64::from(now) - 1000.0) / 125.0) as f32;
        assert_eq!(old.to_bits(), expected - 1);
    }
}

#[test]
fn synthetic_flags_and_offset_keep_binding_and_authored_flags_separate() {
    let mut rows = [
        track(2, 1, 1, 0.0, 0.0855),
        track(8, 0, 0, 0.0, 1.0 / 9.0 + 0.171),
    ];
    let (calls, status) = sample(1125.0, -0.125, &mut rows);
    assert_eq!(
        [rows[0].current, rows[1].current],
        [0x3daf_1aa0, 0x3e90_70de]
    );
    assert_eq!(
        calls,
        [
            TimelineCall::Offset,
            TimelineCall::Pose {
                node: 2,
                phase: 0x3f75_e354,
                weight: ONE
            },
            TimelineCall::Pose {
                node: 8,
                phase: 0x3e90_70de,
                weight: ONE
            },
        ]
    );
    assert_eq!(status, 0x0100);
}

#[test]
fn warbot_authored_rows_with_controlled_targets_and_offset() {
    // CTL rows 2/3 from the LTW-3 and MTW-5 assets. Binding flags are
    // copied from the authored rows. Times, targets and offset are controlled.
    for pitch_node in [8, 7] {
        for (now, offset, yaw_target, pitch_target, raw, pose, status) in [
            (
                1000.0,
                0.0,
                0x3f00_0000,
                0x3de3_8e39,
                [0x3f00_0000, 0x3de3_8e39],
                [0x3f00_0000, 0x3de3_8e39],
                0x0100,
            ),
            (
                1062.5,
                0.0,
                0x3f20_0000,
                0x3e90_70de,
                [0x3f10_0000, 0x3e49_546c],
                [0x3ee0_0000, 0x3e49_546c],
                0x0120,
            ),
            (
                1125.0,
                -0.125,
                0x3f20_0000,
                0x3e90_70de,
                [0x3f20_0000, 0x3e90_70de],
                [0x3f00_0000, 0x3e90_70de],
                0x0120,
            ),
        ] {
            let mut rows = [
                track(1, 3, 3, 0.5, f32::from_bits(yaw_target)),
                track(
                    pitch_node,
                    0,
                    0,
                    f32::from_bits(0x3de3_8e39),
                    f32::from_bits(pitch_target),
                ),
            ];
            let (calls, actual_status) = sample(now, offset, &mut rows);
            assert_eq!([rows[0].current, rows[1].current], raw);
            assert_eq!(
                calls,
                [
                    TimelineCall::Offset,
                    TimelineCall::Pose {
                        node: 1,
                        phase: pose[0],
                        weight: ONE
                    },
                    TimelineCall::Pose {
                        node: pitch_node,
                        phase: pose[1],
                        weight: ONE
                    },
                ]
            );
            assert_eq!(actual_status, status);
        }
    }
}

#[test]
fn cyclic_midpoint_keeps_exact_endpoint_and_link_uses_raw_current() {
    let mut rows = [
        track(2, 1, 1, 0.875, 0.125),
        track(8, 1, 1, 0.125, 0.875),
        track(9, 0x150, 2, 0.0, 0.0),
    ];
    let (calls, _) = sample(1062.5, 0.0, &mut rows);
    assert_eq!(
        [rows[0].current, rows[1].current, rows[2].current],
        [ONE, ZERO, ZERO]
    );
    assert_eq!(
        calls,
        [
            TimelineCall::Offset,
            TimelineCall::Pose {
                node: 2,
                phase: ONE,
                weight: ONE
            },
            TimelineCall::Pose {
                node: 8,
                phase: ZERO,
                weight: ONE
            },
            TimelineCall::Raw {
                node: 9,
                current: ZERO
            },
            TimelineCall::Pose {
                node: 9,
                phase: ONE,
                weight: ONE
            },
            TimelineCall::Event {
                node: 9,
                code: 0x100,
                mask: 0x20
            },
        ]
    );
}

#[test]
fn event_zero_nonzero_and_unordered_use_c3() {
    let mut rows = [track(2, 0x100, 0, 0.0, 0.0), track(8, 0x100, 0, 0.0, 0.5)];
    let (calls, _) = sample(1125.0, 0.0, &mut rows);
    assert_eq!(
        calls[2],
        TimelineCall::Event {
            node: 2,
            code: 0x100,
            mask: 0x20
        }
    );
    assert_eq!(
        calls[4],
        TimelineCall::Event {
            node: 8,
            code: 0x101,
            mask: 0x20
        }
    );

    let mut row = track(2, 0x101, 1, 0.0, 0.0);
    row.target = 0x7fc1_2345;
    let (calls, status) = sample(1125.0, 0.0, std::slice::from_mut(&mut row));
    assert_eq!(row.current, 0x7fc1_2345);
    assert_eq!(
        calls[2],
        TimelineCall::Event {
            node: 2,
            code: 0x100,
            mask: 0x20
        }
    );
    assert_eq!(status, 0x4501);
}

#[test]
fn first_link_is_rejected_without_writes_or_callbacks() {
    let mut rows = [track(2, 0x40, 0, 0.0, 1.0)];
    let original = rows;
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        timeline_sample_21a30(CLOCK, &mut rows, 0, &mut stack, |_| panic!(
            "unexpected callback"
        )),
        Err(TimelineError::FirstRowLinked)
    );
    assert_eq!(rows, original);
    assert_eq!(stack, X87Stack::EMPTY);
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 oracle"]
fn generated_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;

    fn bits() -> impl Strategy<Value = u32> {
        const SPECIAL: [u32; 16] = [
            0,
            0x8000_0000,
            1,
            0x8000_0001,
            0x007f_ffff,
            0x0080_0000,
            0x3eff_ffff,
            HALF,
            0x3f00_0001,
            0x3f7f_ffff,
            ONE,
            0xbf80_0000,
            0x7f80_0000,
            0xff80_0000,
            0x7fc1_2345,
            0x7f80_0111,
        ];
        prop_oneof![
            3 => any::<u32>(),
            4 => proptest::sample::select(SPECIAL.to_vec()),
            5 => (any::<u32>(), 0x7c_u32..=0x82).prop_map(|(v, e)| (v & 0x807f_ffff) | (e << 23)),
        ]
    }
    fn flags() -> impl Strategy<Value = u32> {
        prop_oneof![
            2 => any::<u32>(),
            5 => proptest::sample::select(vec![0_u32, 1, 2, 3, 4, 0x10, 0x40, 0x100,
                0x101, 0x110, 0x150, 0x111, 0x14]),
        ]
    }
    property::compare(
        "Control.dll RVA 0x21a30",
        property::seed(0x21a30),
        1024,
        (
            bits(),
            bits(),
            bits(),
            bits(),
            bits(),
            0_usize..=4,
            proptest::array::uniform4((
                any::<u32>(),
                flags(),
                flags(),
                bits(),
                bits(),
                any::<u32>(),
            )),
        ),
        |(now, start_ms, end_ms, inverse_ms, offset, count, values)| {
            let mut rows = values.map(
                |(node, binding_flags, authored_flags, previous, target, current)| TimelineTrack {
                    node,
                    binding_flags,
                    authored_flags,
                    previous,
                    target,
                    current,
                },
            );
            // A native first-row link reads before the array. The explicit
            // guard is tested separately, while generated calls remain valid.
            rows[0].binding_flags &= !0x40;
            packet(
                TimelineClock {
                    start_ms,
                    end_ms,
                    inverse_ms,
                },
                now,
                offset,
                &rows[..count],
            )
        },
        |inputs| oracle::original_results("Control.dll", 0x21a30, 0, "controltimeline", inputs),
        run_packet,
    );
}
