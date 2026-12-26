use super::*;

fn binding(initial: u32, binding_flags: u32) -> TimelineBinding {
    TimelineBinding {
        node: 0,
        binding_flags,
        authored_flags: 0,
        initial,
        rate: 0,
    }
}

fn source(binding: u32, current: u32, previous: u32, target: u32, wrap: u8) -> TimelineTrack {
    TimelineTrack {
        binding,
        current,
        previous,
        target,
        wrap,
    }
}

#[test]
fn initialize_preserves_positive_phases_and_reseeds_only_missing_words() {
    let negative = 0xbf80_0000;
    let mut bindings = [binding(HALF, 3), binding(0x3de3_8e39, 0)];
    let mut rows = [
        source(0, negative, negative, negative, 0xff),
        source(1, negative, negative, negative, 0x56),
        source(0, 0xffff_ffff, 0x8000_0000, ONE, 0xfe),
    ];
    let old = rows;
    let mut stack = X87Stack::EMPTY;
    initialize_tracks_219b0(&bindings, &mut rows[..0], &mut stack).unwrap();
    assert_eq!(rows, old);
    assert_eq!(stack, X87Stack::EMPTY);

    initialize_tracks_219b0(&bindings, &mut rows, &mut stack).unwrap();
    assert_eq!(
        rows,
        [
            source(0, HALF, HALF, HALF, 1),
            source(1, 0x3de3_8e39, 0x3de3_8e39, 0x3de3_8e39, 0),
            source(0, HALF, 0x8000_0000, ONE, 1),
        ]
    );
    assert_eq!(stack.status, 0x0001);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);

    // Shared bindings can change between initialization calls. Positive
    // phases survive while the wrap byte follows the effective flags.
    bindings[0] = binding(0x3f40_0000, 0x102);
    bindings[1] = binding(0x3e00_0000, 0x101);
    let mut stack = X87Stack::EMPTY;
    initialize_tracks_219b0(&bindings, &mut rows, &mut stack).unwrap();
    assert_eq!(
        rows,
        [
            source(0, HALF, HALF, HALF, 0),
            source(1, 0x3de3_8e39, 0x3de3_8e39, 0x3de3_8e39, 1),
            source(0, HALF, 0x8000_0000, ONE, 0),
        ]
    );
    assert_eq!(stack.status, 0);
}

#[test]
fn initialize_preserves_signed_zero_and_infinity_and_replaces_unordered() {
    let bindings = [binding(0x7f80_0344, 0xff), binding(0x7f80_0765, 2)];
    let mut rows = [
        source(0, 0x7f80_0000, 0, 0x8000_0000, 0xef),
        source(1, 0x8000_0001, 0x7f80_0123, 0x7fc2_3456, 0),
    ];
    let mut stack = X87Stack::EMPTY;
    initialize_tracks_219b0(&bindings, &mut rows, &mut stack).unwrap();
    assert_eq!(
        rows,
        [
            source(0, 0x7f80_0000, 0, 0x8000_0000, 1),
            source(1, 0x7fc0_0765, 0x7fc0_0765, 0x7fc0_0765, 0),
        ]
    );
    assert_eq!(stack.status, 0x4503);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
}

#[test]
fn missing_binding_is_reported_at_the_source_row() {
    let bindings = [binding(HALF, 1)];
    let mut rows = [source(0, 0xbf80_0000, 0, 0, 0), source(3, 0, 0, 0, 0)];
    let last = rows[1];
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        initialize_tracks_219b0(&bindings, &mut rows, &mut stack),
        Err(TimelineError::MissingBinding { row: 1, binding: 3 })
    );
    assert_eq!(rows[0].current, HALF);
    assert_eq!(rows[1], last);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);

    let mut rows = [source(3, 0, 0, 0, 0)];
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        timeline_sample_21a30(CLOCK, &bindings, &mut rows, 0, &mut stack, |_| panic!()),
        Err(TimelineError::MissingBinding { row: 0, binding: 3 })
    );
    assert_eq!(stack, X87Stack::EMPTY);
}

const TARGETS: [u32; 13] = [
    0,
    0x8000_0000,
    1,
    0x8000_0001,
    0x3f40_0000,
    ONE,
    0x3f80_0001,
    0x4010_0000,
    0xc010_0000,
    0x7f80_0000,
    0xff80_0000,
    0x7fc1_2345,
    0x7f80_0111,
];
// Native target word and SW for the clamped and wrapped paths.
const CLAMPED: [(u32, u16); 13] = [
    (0, 0x4000),
    (0x8000_0000, 0x4000),
    (1, 0x0102),
    (0, 0x0002),
    (0x3f40_0000, 0x0100),
    (ONE, 0x0100),
    (ONE, 0x0100),
    (ONE, 0x0100),
    (0, 0),
    (ONE, 0x0100),
    (0, 0),
    (ONE, 0x0101),
    (ONE, 0x0101),
];
const WRAPPED: [(u32, u16); 13] = [
    (0, 0x4000),
    (0x8000_0000, 0x4000),
    (1, 0x0002),
    (ONE, 0x0122),
    (0x3f40_0000, 0),
    (ONE, 0),
    (0x3400_0000, 0),
    (0x3fa0_0000, 0),
    (0xbfa0_0000, 0x0100),
    (0x7f80_0000, 0),
    (0xff80_0000, 0x0100),
    (0x7fc1_2345, 0x4501),
    (0x7fc0_0111, 0x4501),
];

#[test]
fn set_target_matches_native_words_and_status() {
    for wrap in [0, 1, 0x80] {
        for (i, target) in TARGETS.into_iter().enumerate() {
            let mut row = source(0xfedc_ba98, 0x3e90_0000, 0x3e40_0000, 0x3f10_0000, wrap);
            let mut stack = X87Stack::EMPTY;
            row.set_target_2b370(target, &mut stack);
            let (expected, status) = if wrap == 0 { CLAMPED[i] } else { WRAPPED[i] };
            assert_eq!(
                row,
                source(0xfedc_ba98, 0x3e90_0000, 0x3e90_0000, expected, wrap),
                "target={target:08x} wrap={wrap:02x}"
            );
            assert_eq!(stack.status, status, "target={target:08x} wrap={wrap:02x}");
            assert_eq!(stack.tags, X87Stack::EMPTY.tags);
        }
    }
}

const INIT_WORDS: usize = 39;
const TRACKS: usize = 18;

fn init_packet(bindings: &[TimelineBinding], rows: &[TimelineTrack], high: [u32; 4]) -> Vec<u8> {
    assert!(bindings.len() <= 4 && rows.len() <= 4);
    let mut bytes = vec![0xa5; INIT_WORDS * 4];
    put(&mut bytes, 0, rows.len() as u32);
    put(&mut bytes, 1, bindings.len() as u32);
    for (i, binding) in bindings.iter().enumerate() {
        for (j, value) in [
            binding.node,
            binding.binding_flags,
            binding.authored_flags,
            binding.initial,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut bytes, 2 + 4 * i + j, value);
        }
    }
    for (i, row) in rows.iter().enumerate() {
        for (j, value) in [
            row.binding,
            row.current,
            row.previous,
            row.target,
            (high[i] & 0xffff_ff00) | u32::from(row.wrap),
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut bytes, TRACKS + 5 * i + j, value);
        }
    }
    bytes
}

fn run_init_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), INIT_WORDS * 4);
    let count = word(bytes, 0) as usize;
    let binding_count = word(bytes, 1) as usize;
    if count > 4
        || binding_count > 4
        || (0..count).any(|i| word(bytes, TRACKS + i * 5) as usize >= binding_count)
    {
        return 1;
    }
    let bindings: [TimelineBinding; 4] = std::array::from_fn(|i| TimelineBinding {
        node: word(bytes, 2 + 4 * i),
        binding_flags: word(bytes, 3 + 4 * i),
        authored_flags: word(bytes, 4 + 4 * i),
        initial: word(bytes, 5 + 4 * i),
        rate: 0,
    });
    let mut rows: [TimelineTrack; 4] = std::array::from_fn(|i| {
        let at = TRACKS + 5 * i;
        source(
            word(bytes, at),
            word(bytes, at + 1),
            word(bytes, at + 2),
            word(bytes, at + 3),
            word(bytes, at + 4) as u8,
        )
    });
    let mut stack = X87Stack::EMPTY;
    initialize_tracks_219b0(&bindings[..binding_count], &mut rows[..count], &mut stack).unwrap();
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    for (i, row) in rows[..count].iter().enumerate() {
        let at = TRACKS + i * 5;
        put(bytes, at + 1, row.current);
        put(bytes, at + 2, row.previous);
        put(bytes, at + 3, row.target);
        let upper = word(bytes, at + 4) & 0xffff_ff00;
        put(bytes, at + 4, upper | u32::from(row.wrap));
    }
    put(bytes, 38, u32::from(stack.status));
    0
}

fn target_packet(row: TimelineTrack, high: u32, target: u32) -> Vec<u8> {
    [
        row.binding,
        row.current,
        row.previous,
        row.target,
        (high & 0xffff_ff00) | u32::from(row.wrap),
        target,
        0xa5a5_a5a5,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect()
}

fn run_target_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), 28);
    let mut row = source(
        word(bytes, 0),
        word(bytes, 1),
        word(bytes, 2),
        word(bytes, 3),
        word(bytes, 4) as u8,
    );
    let mut stack = X87Stack::EMPTY;
    row.set_target_2b370(word(bytes, 5), &mut stack);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    put(bytes, 2, row.previous);
    put(bytes, 3, row.target);
    put(bytes, 6, u32::from(stack.status));
    0
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 oracle"]
fn key_vectors_match_original() {
    let bindings = [binding(HALF, 3), binding(0x3de3_8e39, 0)];
    let rows = [
        source(0, 0xbf80_0000, 0xbf80_0000, 0xbf80_0000, 0xff),
        source(1, 0xbf80_0000, 0xbf80_0000, 0xbf80_0000, 0x56),
        source(0, 0xffff_ffff, 0x8000_0000, ONE, 0xfe),
    ];
    let high = [0xaabb_cc00, 0x1a2b_3c00, 0xdead_ca00, 0x1122_3300];
    let inputs = [
        init_packet(&bindings, &rows[..0], high),
        init_packet(&bindings, &rows, high),
        init_packet(
            &[binding(0x3f40_0000, 0x102), binding(0x3e00_0000, 0x101)],
            &rows,
            high,
        ),
        init_packet(
            &[binding(0x7f80_0344, 0xff), binding(0x7f80_0765, 2)],
            &[
                source(0, 0x7f80_0000, 0, 0x8000_0000, 0xef),
                source(1, 0x8000_0001, 0x7f80_0123, 0x7fc2_3456, 0),
            ],
            high,
        ),
    ];
    crate::oracle::compare_abi(
        "Control.dll",
        0x219b0,
        0,
        "controltimelineinit",
        &inputs,
        run_init_packet,
    );
    let mut inputs = Vec::new();
    for wrap in [0, 1, 0x80] {
        for target in TARGETS {
            inputs.push(target_packet(
                source(0xfedc_ba98, 0x3e90_0000, 0x3e40_0000, 0x3f10_0000, wrap),
                0xcafe_ab00,
                target,
            ));
        }
    }
    crate::oracle::compare_abi(
        "Control.dll",
        0x2b370,
        0,
        "controltimelinetarget",
        &inputs,
        run_target_packet,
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
        HALF,
        ONE,
        0x3f80_0001,
        0xbf80_0000,
        0x4010_0000,
        0xc010_0000,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0xffc1_2345,
        0x7f80_0111,
    ];
    prop_oneof![
        3 => any::<u32>(),
        4 => proptest::sample::select(special),
        4 => (any::<u32>(), 0x7c_u32..=0x82).prop_map(|(v, e)| (v & 0x807f_ffff) | (e << 23)),
    ]
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 oracle"]
fn initialize_generated_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;

    property::compare(
        "Control.dll RVA 0x219b0",
        property::seed(0x219b0),
        1024,
        (
            1_usize..=4,
            0_usize..=4,
            proptest::array::uniform4((any::<u32>(), any::<u32>(), any::<u32>(), bits())),
            proptest::array::uniform4((
                any::<u32>(),
                bits(),
                bits(),
                bits(),
                any::<u8>(),
                any::<u32>(),
            )),
        ),
        |(binding_count, count, binding_data, track_data)| {
            let bindings = binding_data.map(|(node, binding_flags, authored_flags, initial)| {
                TimelineBinding {
                    node,
                    binding_flags,
                    authored_flags,
                    initial,
                    rate: 0,
                }
            });
            let rows = track_data.map(|(index, current, previous, target, wrap, _)| {
                source(
                    index % binding_count as u32,
                    current,
                    previous,
                    target,
                    wrap,
                )
            });
            let high = track_data.map(|(_, _, _, _, _, high)| high);
            init_packet(&bindings[..binding_count], &rows[..count], high)
        },
        |inputs| oracle::original_results("Control.dll", 0x219b0, 0, "controltimelineinit", inputs),
        run_init_packet,
    );
}

#[test]
#[ignore = "requires GOG Control.dll and the x86 oracle"]
fn target_generated_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;

    let wrap = prop_oneof![
        3 => any::<u8>(),
        5 => proptest::sample::select(vec![0_u8, 1, 0x80, 0xff]),
    ];
    property::compare(
        "Control.dll RVA 0x2b370",
        property::seed(0x2b370),
        1024,
        (
            any::<u32>(),
            bits(),
            bits(),
            bits(),
            wrap,
            any::<u32>(),
            bits(),
        ),
        |(binding, current, previous, old_target, wrap, high, target)| {
            target_packet(
                source(binding, current, previous, old_target, wrap),
                high,
                target,
            )
        },
        |inputs| {
            oracle::original_results("Control.dll", 0x2b370, 0, "controltimelinetarget", inputs)
        },
        run_target_packet,
    );
}
