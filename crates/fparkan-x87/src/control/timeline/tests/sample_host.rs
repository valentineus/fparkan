use super::*;

fn fixture() -> (Vec<TimelineBinding>, Vec<TimelineTrack>) {
    split_rows(&[track(2, 0x110, 0, 0.0, 1.0), track(3, 0, 0, 0.0, 0.5)])
}

#[test]
fn callbacks_share_the_live_stack() {
    let (bindings, mut rows) = fixture();
    let mut stack = X87Stack::EMPTY;
    let mut calls = Vec::new();
    try_timeline_sample_on_stack_21a30(
        CLOCK,
        &bindings,
        &mut rows,
        1062.5_f32.to_bits(),
        &mut stack,
        |call, stack| {
            calls.push(call);
            match call {
                TimelineCall::Raw { node: 2, .. } => {
                    stack.fld_m32(2.0_f32.to_bits());
                    stack.fld_m32(3.0_f32.to_bits());
                    assert_ne!(stack.tags, X87Stack::EMPTY.tags);
                }
                TimelineCall::Offset => {
                    assert_ne!(stack.tags, X87Stack::EMPTY.tags);
                    assert_eq!(stack.fstp_m32(), 3.0_f32.to_bits());
                    assert_eq!(stack.fstp_m32(), 2.0_f32.to_bits());
                    stack.fld_m32(0);
                }
                _ => assert_eq!(stack.tags, X87Stack::EMPTY.tags),
            }
            Ok::<_, ()>(())
        },
    )
    .unwrap();
    assert!(matches!(
        calls.as_slice(),
        [
            TimelineCall::Raw { node: 2, .. },
            TimelineCall::Offset,
            TimelineCall::Pose { node: 2, .. },
            TimelineCall::Event { node: 2, .. },
            TimelineCall::Pose { node: 3, .. },
        ]
    ));
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
}

#[test]
fn offset_callback_keeps_extended_precision_until_the_native_store() {
    let track = SampleTrack {
        node: 2,
        binding_flags: 0,
        authored_flags: 0,
        previous: 0x3280_0000,
        target: 0x3280_0000,
        current: 0,
    };
    let (bindings, mut rows) = split_rows(&[track]);
    let mut stack = X87Stack::EMPTY;
    let mut phase = None;
    try_timeline_sample_on_stack_21a30(
        CLOCK,
        &bindings,
        &mut rows,
        CLOCK.start_ms,
        &mut stack,
        |call, stack| {
            match call {
                TimelineCall::Offset => {
                    // 0.5 + 2^-25 is halfway between adjacent binary32 values.
                    stack.fld_m80([0, 0, 0, 0, 0x80, 0, 0, 0x80, 0xfe, 0x3f]);
                }
                TimelineCall::Pose { phase: value, .. } => phase = Some(value),
                _ => unreachable!(),
            }
            Ok::<_, ()>(())
        },
    )
    .unwrap();
    assert_eq!(phase, Some(0x3f00_0001));
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);

    let (bindings, mut rows) = split_rows(&[track]);
    let mut rounded_phase = None;
    timeline_sample_21a30(
        CLOCK,
        &bindings,
        &mut rows,
        CLOCK.start_ms,
        &mut stack,
        |call| {
            if let TimelineCall::Pose { phase, .. } = call {
                rounded_phase = Some(phase);
            }
            0x3f00_0000
        },
    )
    .unwrap();
    assert_eq!(rounded_phase, Some(0x3f00_0000));
}

#[test]
fn each_callback_can_interrupt_after_the_current_track_write() {
    for stop in 0..4 {
        let (bindings, mut rows) = fixture();
        let mut stack = X87Stack::EMPTY;
        let mut calls = Vec::new();
        let result = try_timeline_sample_on_stack_21a30(
            CLOCK,
            &bindings,
            &mut rows,
            1062.5_f32.to_bits(),
            &mut stack,
            |call, stack| {
                calls.push(call);
                if calls.len() == stop + 1 {
                    stack.fld_m32(3.0_f32.to_bits());
                    Err(stop)
                } else {
                    if call == TimelineCall::Offset {
                        stack.fld_m32(0);
                    }
                    Ok(())
                }
            },
        );
        assert_eq!(result, Err(TimelineSampleError::Callback(stop)));
        assert_eq!(calls.len(), stop + 1);
        assert_eq!(rows[0].current, HALF);
        assert_eq!(rows[1].current, 0xdead_beef);
        assert_eq!(stack.fstp_m32(), 3.0_f32.to_bits());
        assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    }
}

#[test]
fn layout_failure_preserves_completed_rows() {
    let (bindings, mut rows) = fixture();
    rows[1].binding = 99;
    let mut stack = X87Stack::EMPTY;
    let mut calls = Vec::new();
    let result = try_timeline_sample_on_stack_21a30(
        CLOCK,
        &bindings,
        &mut rows,
        1062.5_f32.to_bits(),
        &mut stack,
        |call, stack| {
            calls.push(call);
            if call == TimelineCall::Offset {
                stack.fld_m32(0);
            }
            Ok::<_, ()>(())
        },
    );
    assert_eq!(
        result,
        Err(TimelineSampleError::Layout(TimelineError::MissingBinding {
            row: 1,
            binding: 99,
        }))
    );
    assert_eq!(calls.len(), 4);
    assert_eq!(rows[0].current, HALF);
    assert_eq!(rows[1].current, 0xdead_beef);
}
