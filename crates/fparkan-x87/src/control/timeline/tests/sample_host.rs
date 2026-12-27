use super::*;

fn fixture() -> (Vec<TimelineBinding>, Vec<TimelineTrack>) {
    split_rows(&[track(2, 0x110, 0, 0.0, 1.0), track(3, 0, 0, 0.0, 0.5)])
}

#[test]
fn callbacks_share_the_live_stack() {
    let (bindings, mut rows) = fixture();
    let mut stack = X87Stack::EMPTY;
    let mut calls = Vec::new();
    try_timeline_sample_21a30(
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
                    return Ok(0);
                }
                _ => assert_eq!(stack.tags, X87Stack::EMPTY.tags),
            }
            Ok::<_, ()>(0)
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
fn each_callback_can_interrupt_after_the_current_track_write() {
    for stop in 0..4 {
        let (bindings, mut rows) = fixture();
        let mut stack = X87Stack::EMPTY;
        let mut calls = Vec::new();
        let result = try_timeline_sample_21a30(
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
                    Ok(0)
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
    let result = try_timeline_sample_21a30(
        CLOCK,
        &bindings,
        &mut rows,
        1062.5_f32.to_bits(),
        &mut stack,
        |call, _| {
            calls.push(call);
            Ok::<_, ()>(0)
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
