use super::*;
use fparkan_x87::ngi32::mixer::{get_volume_d0b0, mix_ce30, set_volume_d080};
use fparkan_x87::X87Stack;
use std::panic::{catch_unwind, AssertUnwindSafe};

const CD: [u32; 5] = [0x18, 4, 1, 0, 4];
const WAVE: [u32; 5] = [0x18, 6, 1, 0, 4];
const GUARD: u32 = 0xbaadf00d;

#[test]
fn mixer_answers_match_profile() {
    let mut dx7 = Dx7::captured();
    assert_eq!(dx7.mixer_get_num_devs(), 3);
    for id in 0..3 {
        let mut caps = [GUARD; 12];
        assert_eq!(dx7.mixer_get_dev_caps_a(id, &mut caps, 0x30), 0);
        assert_eq!(&caps[..2], &[0x680001, 0xa00]);
        assert_eq!(&caps[2..10], &[GUARD; 8]);
        assert_eq!(&caps[10..], &[0, 1]);
        for (component, index, target, control_id) in [(0x1005, 0, 0, 4), (0x1008, 1, id, 6)] {
            let mut line = [GUARD; 42];
            line[0] = 0xa8;
            line[6] = component;
            assert_eq!(dx7.mixer_get_line_info_a(id, &mut line, 3), 0);
            assert_eq!(
                &line[..10],
                &[
                    0xa8,
                    0,
                    index,
                    index << 16,
                    0x80000001,
                    0,
                    component,
                    1,
                    0,
                    2
                ]
            );
            assert_eq!(&line[10..30], &[GUARD; 20]);
            assert_eq!(&line[30..34], &[index, target, 0x640001, 0xa00]);
            assert_eq!(&line[34..], &[GUARD; 8]);
            let mut control = [GUARD; 37];
            let header = [0x18, line[3], 0x50030001, 1, 0x94];
            assert_eq!(
                dx7.mixer_get_line_controls_a(id, &header, 2, &mut control),
                0
            );
            assert_eq!(&control[..5], &[0x94, control_id, 0x50030001, 1, 0]);
            assert_eq!(&control[5..25], &[GUARD; 20]);
            assert_eq!(
                &control[25..],
                &[0, 0xffff, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0]
            );
        }
    }
}

#[test]
fn mixer_startup_and_restore_match_native() {
    // s7m15-origin-20261224-065731/native.log, lines 3766–4041, 4057–4244
    // and 19926–20111, MIX through MOUT for both controls.
    let mut dx7 = Dx7::captured();
    assert_eq!(dx7.mixer_values, [[0x3333; 2]; 3]);
    let mut stack = X87Stack {
        status: 0x120,
        ..X87Stack::EMPTY
    };
    for kind in [2, 1] {
        let mut volume = 0;
        assert_eq!(mix_ce30(&mut dx7, &mut stack, kind, 0, &mut volume), 1);
        assert_eq!(volume, 0x3e4ccccd);
        assert_eq!((stack.status, stack.tags), (0x120, 0xffff));
        assert_eq!(dx7.mixer_values, [[0x3333; 2]; 3]);
    }
    for kind in [2, 1] {
        stack.status = 0x120;
        assert_eq!(set_volume_d080(&mut dx7, &mut stack, kind, 0x3e4ccccc), 1);
        assert_eq!((stack.status, stack.tags), (0x320, 0xffff));
        assert_eq!(dx7.mixer_values, [[0x3333; 2]; 3]);
    }
    stack.status = 0x127;
    for kind in [2, 1] {
        let mut volume = 0x3e4ccccd;
        assert_eq!(mix_ce30(&mut dx7, &mut stack, kind, 1, &mut volume), 1);
        assert_eq!(volume, 0x3e4ccccd);
        assert_eq!((stack.status, stack.tags), (0x127, 0xffff));
        assert_eq!(dx7.mixer_values, [[0x3333; 2]; 3]);
    }
    assert_eq!(set_volume_d080(&mut dx7, &mut stack, 2, 0x3f000000), 1);
    assert_eq!(dx7.mixer_values, [[0x3333, 0x8000]; 3]);
    assert_eq!(Dx7::captured().mixer_values, [[0x3333; 2]; 3]);
}

#[test]
fn mixer_keeps_distinct_raw_values_and_reads_the_last_device() {
    let mut dx7 = Dx7::captured();
    for (id, cd, wave) in [(0, 0, 0xffff), (1, 0x1234, 0x5678), (2, 0xffff, 0)] {
        for (header, value) in [(&CD, cd), (&WAVE, wave)] {
            assert_eq!(dx7.mixer_set_control_details(id, header, 0, value), 0);
            let mut raw = GUARD;
            assert_eq!(dx7.mixer_get_control_details_a(id, header, 0, &mut raw), 0);
            assert_eq!(raw, value);
        }
    }
    assert_eq!(
        dx7.mixer_values,
        [[0, 0xffff], [0x1234, 0x5678], [0xffff, 0]]
    );
    let mut stack = X87Stack::EMPTY;
    for (kind, expected) in [(1, 0x3f800000), (2, 0)] {
        let mut volume = GUARD;
        assert_eq!(
            get_volume_d0b0(&mut dx7, &mut stack, kind, 0x32000000, &mut volume),
            1
        );
        assert_eq!(volume, expected);
    }
}

#[test]
fn mixer_rejects_requests_outside_the_profile() {
    let mut dx7 = Dx7::captured();
    let calls: [(fn(&mut Dx7) -> u32, &str); 5] = [
        (|m| m.mixer_get_dev_caps_a(3, &mut [0; 12], 0x30), "0xce88"),
        (|m| m.mixer_get_line_info_a(0, &mut [0; 42], 3), "0xceb9"),
        (
            |m| m.mixer_get_line_controls_a(1, &[0; 5], 2, &mut [0; 37]),
            "0xcf07",
        ),
        (
            |m| m.mixer_get_control_details_a(2, &CD, 1, &mut 0),
            "0xd006",
        ),
        (
            |m| m.mixer_set_control_details(0, &[0x18, 5, 1, 0, 4], 0, 0),
            "0xcfec",
        ),
    ];
    for (call, rva) in calls {
        let error = catch_unwind(AssertUnwindSafe(|| call(&mut dx7)))
            .expect_err("unsupported mixer request");
        let message = error
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| error.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(message.contains(rva), "{message}");
    }
    assert_eq!(dx7.mixer_values, [[0x3333; 2]; 3]);
}
