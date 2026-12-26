use super::*;

mod capture;
mod oracle;

const STOCK: [u32; 3] = [0x3f00_0000, 0x3de3_8e39, 0];
const SHIFT: [u32; 3] = [0x3e80_0000, 0x3e00_0000, 0x3e80_0000];

fn bindings() -> [TimelineBinding; 2] {
    [
        TimelineBinding {
            node: 1,
            binding_flags: 3,
            authored_flags: 3,
            initial: STOCK[0],
            rate: 0x3f26_6666,
        },
        TimelineBinding {
            node: 8,
            binding_flags: 0,
            authored_flags: 0,
            initial: STOCK[1],
            rate: 0x3f19_999a,
        },
    ]
}

fn rows() -> [TimelineTrack; 2] {
    [
        TimelineTrack {
            binding: 0,
            current: 0x3f30_0000,
            previous: 0x3f20_0000,
            target: 0x3f10_0000,
            wrap: 1,
        },
        TimelineTrack {
            binding: 1,
            current: 0x3e90_0000,
            previous: 0x3e80_0000,
            target: 0x3e70_0000,
            wrap: 0,
        },
    ]
}

fn state(mode: u32, raw: [u32; 3], elapsed: u32) -> TimelinePoseState {
    TimelinePoseState {
        clock: TimelineClock {
            start_ms: 0x447a_0000,
            end_ms: 0x448c_a000,
            inverse_ms: 0x3c03_126f,
        },
        flags: 0x0102_0305,
        mode,
        raw,
        cache: STOCK,
        cache_elapsed_ms: elapsed,
        validity: 0,
        readiness: 0,
    }
}

fn input(complement: bool, delta_ms: u32) -> TimelinePoseInput {
    TimelinePoseInput {
        owner_start_ms: 0x4496_0000,
        owner_end_ms: 0x4498_8000,
        hold_end: false,
        complement,
        mode_400_accepted: false,
        spans: [0x40c8_f5c3, 0x3fc9_0f4f],
        delta_ms,
    }
}

fn update(
    state: &mut TimelinePoseState,
    input: TimelinePoseInput,
    rows: &mut [TimelineTrack],
) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    let (mut mxcsr, mut errno) = (0x1f80, 0x1234_5678);
    update_phases_27470(
        state,
        input,
        &bindings(),
        rows,
        &mut stack,
        &mut mxcsr,
        &mut errno,
        |_, _, _, _| Err::<(), _>("unexpected angle"),
    )
    .unwrap();
    assert_eq!((mxcsr, errno), (0x1f80, 0x1234_5678));
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    stack
}

#[test]
fn manual_phase_and_cache_match_native_vectors() {
    // raw, complement, initial elapsed, delta, targets, final elapsed, publish.
    let cases = [
        (
            STOCK,
            true,
            0x4379_0000,
            0,
            [0x3f00_0000, 0x3f63_8e39],
            0x4379_0000,
            false,
        ),
        (
            SHIFT,
            true,
            0x4379_0000,
            0x3f00_0000,
            [0x3f40_0000, 0x3f60_0000],
            0x4379_8000,
            false,
        ),
        (
            SHIFT,
            true,
            0x4379_0000,
            0x3f80_0000,
            [0x3f40_0000, 0x3f60_0000],
            0x437a_0000,
            false,
        ),
        (
            SHIFT,
            true,
            0x4379_0000,
            0x3fc0_0000,
            [0x3f40_0000, 0x3f60_0000],
            0,
            true,
        ),
        (
            SHIFT,
            true,
            0x3f80_0000,
            0xbfc0_0000,
            [0x3f40_0000, 0x3f60_0000],
            0xbf00_0000,
            false,
        ),
        (
            [STOCK[0], STOCK[1], 0x3f00_0000],
            true,
            0x437a_0000,
            0x3f80_0000,
            [0x3f00_0000, 0x3f63_8e39],
            0,
            true,
        ),
        (
            SHIFT,
            false,
            0,
            0x4180_0000,
            [0x3e80_0000, 0x3e00_0000],
            0x4180_0000,
            false,
        ),
        (
            [0x4010_0000, 0xbfc0_0000, 0],
            true,
            0,
            0x4180_0000,
            [0xbe80_0000, 0x3f80_0000],
            0x4180_0000,
            false,
        ),
        (
            [0xc010_0000, 0x3fc0_0000, 0],
            true,
            0,
            0x4180_0000,
            [0x4010_0000, 0],
            0x4180_0000,
            false,
        ),
        (
            [0x7f80_1234, STOCK[1], 0],
            true,
            0x437a_0000,
            0x3f80_0000,
            [0x7fc0_1234, 0x3f63_8e39],
            0x437a_0000,
            false,
        ),
        (
            [STOCK[0], 0x7fc0_5678, 0],
            true,
            0x437a_0000,
            0x3f80_0000,
            [0x3f00_0000, 0x3f80_0000],
            0x437a_0000,
            false,
        ),
        (
            SHIFT,
            true,
            0x437a_0000,
            0x7fc0_1a2b,
            [0x3f40_0000, 0x3f60_0000],
            0x7fc0_1a2b,
            false,
        ),
    ];
    for (raw, complement, elapsed, delta, targets, final_elapsed, publish) in cases {
        let mut state = state(0x200, raw, elapsed);
        let old_clock = state.clock;
        let mut tracks = rows();
        if raw[0] == 0x7f80_1234 {
            tracks[0].wrap = 0x80;
        }
        update(&mut state, input(complement, delta), &mut tracks);
        assert_eq!(
            [tracks[0].target, tracks[1].target],
            targets,
            "raw {raw:08x?}"
        );
        assert_eq!(
            [tracks[0].previous, tracks[1].previous],
            [0x3f30_0000, 0x3e90_0000]
        );
        assert_eq!(state.cache_elapsed_ms, final_elapsed, "raw {raw:08x?}");
        assert_eq!(state.cache, if publish { raw } else { STOCK });
        assert_eq!(state.flags, if publish { 0x010a_0305 } else { 0x0102_0305 });
        assert_eq!(state.clock, old_clock);
    }
}

#[test]
fn manual_clock_and_rejected_pose_match_native_vectors() {
    let cases = [
        // mode, complement, start/end, owner start/end, output start/end, targets.
        (
            0x100,
            false,
            0x447a_0000,
            0x447a_0000,
            0x4496_0000,
            0x4498_8000,
            0x447a_0000,
            0x44d1_2276,
            [0x3e80_0000, 0x3e00_0000],
        ),
        (
            0x100,
            false,
            0x447a_0000,
            0x448c_a000,
            0x4496_0000,
            0x4498_8000,
            0x4496_0000,
            0x4498_8000,
            [0x3f2c_ac08, 0x3e89_db23],
        ),
        (
            0x100,
            false,
            0x447a_0000,
            0x448c_a000,
            0x4498_8000,
            0x4496_0000,
            0x4498_8000,
            0x4496_0000,
            [0x3f33_53f8, 0x3e96_24dd],
        ),
        (
            0x100,
            true,
            0x447a_0000,
            0x7fc0_1234,
            0x4496_0000,
            0x4498_8000,
            0x447a_0000,
            0x44f8_b2aa,
            [0x3f40_0000, 0x3f60_0000],
        ),
        (
            0x400,
            true,
            0x447a_0000,
            0x448c_a000,
            0x4496_0000,
            0x4498_8000,
            0x4496_0000,
            0x4498_8000,
            [0x3f2c_ac08, 0x3e89_db23],
        ),
        (
            0x400,
            true,
            0x447a_0000,
            0x447a_0000,
            0x4496_0000,
            0x4498_8000,
            0x447a_0000,
            0x44a1_0ec5,
            [0x3f00_0000, 0x3de3_8e38],
        ),
        (
            0x400,
            false,
            0x447a_0000,
            0x447a_0000,
            0x4496_0000,
            0x4498_8000,
            0x447a_0000,
            0x44a1_0ec5,
            [0x3f00_0000, 0x3de3_8e39],
        ),
    ];
    for (mode, complement, start, end, owner_start, owner_end, out_start, out_end, targets) in cases
    {
        let mut state = state(mode, SHIFT, 0x4379_0000);
        state.clock.start_ms = start;
        state.clock.end_ms = end;
        let mut input = input(complement, 0x3fc0_0000);
        input.owner_start_ms = owner_start;
        input.owner_end_ms = owner_end;
        let mut tracks = rows();
        update(&mut state, input, &mut tracks);
        assert_eq!(
            [tracks[0].target, tracks[1].target],
            targets,
            "mode {mode:03x}"
        );
        assert_eq!(state.clock.start_ms, out_start);
        assert_eq!(state.clock.end_ms, out_end);
        if mode == 0x400 {
            assert_eq!(
                state.raw,
                if complement {
                    [0x3f00_0000, 0x3f63_8e39, 0x3f80_0000]
                } else {
                    STOCK
                }
            );
        }
    }
}

#[test]
fn first_axis_can_extend_the_clock_before_the_second_axis() {
    let mut state = state(0x400, [0; 3], 0);
    state.clock.start_ms = 0;
    state.clock.end_ms = 0;
    let mut bindings = bindings();
    for binding in &mut bindings {
        binding.initial = 0;
        binding.rate = ONE;
        binding.binding_flags = 0;
    }
    let mut rows = rows();
    for row in &mut rows {
        row.current = 0;
        row.wrap = 0;
    }
    let mut input = input(false, 0);
    input.hold_end = true;
    input.mode_400_accepted = true;
    input.spans = [ONE; 2];
    let mut stack = X87Stack::EMPTY;
    let (mut mxcsr, mut errno) = (0x1f80, 0);
    let mut calls = Vec::new();
    update_phases_27470(
        &mut state,
        input,
        &bindings,
        &mut rows,
        &mut stack,
        &mut mxcsr,
        &mut errno,
        |axis, stack, _, _| {
            calls.push(axis);
            stack.fld_m32(if axis == 0 { 0x3f00_0000 } else { ONE });
            Ok::<_, ()>(())
        },
    )
    .unwrap();
    assert_eq!(calls, [0, 1]);
    assert_eq!(state.clock.end_ms, 0x43fa_0000);
    assert_eq!([rows[0].target, rows[1].target], [0x3f00_0000; 2]);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
}

#[test]
fn readiness_uses_requested_phases_and_yaw_flags() {
    let mut rows = rows();
    rows[0].current = 0;
    rows[1].current = 0;
    for (flags, phases, validity, expected, expected_validity) in [
        (0, [0x3e80_0000, 0x3e00_0000], 1, 0x3f40_0000, 1),
        (1, [0x3e80_0000, 0x3e00_0000], 1, 0x3f00_0000, 1),
        (0, [0, 0], 1, ONE, 0),
        (0, [0x4000_0000, 0], 1, 0, 1),
        (0, [0, 0], 2, ONE, 2),
    ] {
        let mut state = state(0x400, [0; 3], 0);
        state.validity = validity;
        let mut yaw = bindings()[0];
        yaw.binding_flags = flags;
        let mut stack = X87Stack::EMPTY;
        update_readiness(&mut state, &rows, yaw, phases, &mut stack);
        assert_eq!(
            (state.readiness, state.validity),
            (expected, expected_validity)
        );
        assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    }
}

#[test]
fn invalid_bindings_and_angle_errors_are_reported() {
    let mut state = state(0x400, SHIFT, 0);
    let original = state;
    let mut tracks = rows();
    tracks[1].binding = 99;
    let mut stack = X87Stack::EMPTY;
    let (mut mxcsr, mut errno) = (0x1f80, 0);
    let mut input = input(false, 0);
    input.mode_400_accepted = true;
    assert_eq!(
        update_phases_27470(
            &mut state,
            input,
            &bindings(),
            &mut tracks,
            &mut stack,
            &mut mxcsr,
            &mut errno,
            |_, _, _, _| Err::<(), _>("angle")
        ),
        Err(TimelinePoseError::Timeline(TimelineError::MissingBinding {
            row: 1,
            binding: 99
        }))
    );
    assert_eq!(state, original);
    tracks[1].binding = 1;
    let mut calls = Vec::new();
    assert_eq!(
        update_phases_27470(
            &mut state,
            input,
            &bindings(),
            &mut tracks,
            &mut stack,
            &mut mxcsr,
            &mut errno,
            |axis, stack, _, _| {
                calls.push(axis);
                if axis == 1 {
                    return Err("angle");
                }
                stack.fld_m32(0);
                Ok(())
            }
        ),
        Err(TimelinePoseError::Angle("angle"))
    );
    assert_eq!(calls, [0, 1]);
    assert_eq!(state.clock.end_ms, input.owner_end_ms);
}
