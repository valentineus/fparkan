use super::{
    camera_motion_offset_234c0, camera_motion_update_23ab0, motion_from_device, word, write_motion,
    X87Stack,
};
use std::collections::{BTreeSet, HashMap};
use std::str::Lines;

struct Table<'a> {
    columns: HashMap<&'a str, usize>,
    rows: Lines<'a>,
}

impl<'a> Table<'a> {
    fn new(data: &'a str) -> Self {
        let mut lines = data.lines();
        let header = lines
            .next()
            .expect("missing TSV header")
            .trim_start_matches('\u{feff}');
        Self {
            columns: header
                .split('\t')
                .enumerate()
                .map(|(i, name)| (name, i))
                .collect(),
            rows: lines,
        }
    }

    fn field<'r>(&self, row: &'r str, name: &str) -> &'r str {
        let index = *self
            .columns
            .get(name)
            .unwrap_or_else(|| panic!("missing column {name}"));
        row.split('\t')
            .nth(index)
            .unwrap_or_else(|| panic!("missing value for {name}"))
    }
}

fn trace(variable: &str) -> String {
    let path = std::env::var_os(variable).unwrap_or_else(|| panic!("set {variable}"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

fn empty_stack(status: u16, tags: u16) -> X87Stack {
    assert_eq!(tags, 0xffff, "the capture must have an empty x87 stack");
    X87Stack {
        status,
        tags,
        // The capture has no payloads for empty registers. Distinct finite
        // sentinels expose accidental reads without affecting valid operations.
        st: std::array::from_fn(|i| {
            let mut value = [0; 10];
            value[..8].copy_from_slice(&(0x8000_0000_0000_0000_u64 | i as u64).to_le_bytes());
            value[8..].copy_from_slice(&(0x3fff_u16 + i as u16).to_le_bytes());
            value
        }),
    }
}

fn hex(value: &str) -> u32 {
    u32::from_str_radix(value, 16).unwrap_or_else(|error| panic!("invalid hex {value:?}: {error}"))
}

fn words<const N: usize>(value: &str) -> [u32; N] {
    let result: Vec<_> = value.split(',').map(hex).collect();
    result
        .try_into()
        .unwrap_or_else(|v: Vec<u32>| panic!("expected {N} words, got {}", v.len()))
}

fn check_device(stage: &str, line: usize, device: &[u8], expected: [u32; 14], skip_offset: bool) {
    for (i, expected) in expected.into_iter().enumerate() {
        if skip_offset && (7..10).contains(&i) {
            continue;
        }
        let actual = word(device, 0xa0 + i * 4);
        assert!(
            actual == expected,
            "{stage}, trace line {line}, device +{:#x}: native {expected:08x}, Rust {actual:08x}",
            0xa0 + i * 4
        );
    }
}

fn replay_camera_pair(table: &Table<'_>, line: &str, signal: [u32; 3]) {
    let field = |name: &str| table.field(line, name);
    let set_line: usize = field("set_line").parse().unwrap();
    let clock = hex(field("e4"));
    let before = words::<14>(field("before"));
    let after = words::<14>(field("after"));
    let control = hex(field("cw"));
    let set_status = hex(field("set_sw"));
    let set_tags = hex(field("set_tw"));
    let pre_status = hex(field("pre_sw"));
    let pre_tags = hex(field("pre_tw"));
    assert_eq!(control, 0x007f, "setter line {set_line}: CW");
    assert!(set_status <= 0xffff && pre_status <= 0xffff);
    assert_eq!(set_tags, 0xffff, "setter line {set_line}: initial tags");
    assert_eq!(pre_tags, 0xffff, "setter line {set_line}: final tags");

    let mut device = [0_u8; 0xd8];
    for (i, value) in before.into_iter().enumerate() {
        device[0xa0 + 4 * i..0xa4 + 4 * i].copy_from_slice(&value.to_le_bytes());
    }
    let mut motion = motion_from_device(&device);
    let mut stack = empty_stack(set_status as u16, set_tags as u16);
    camera_motion_update_23ab0(&mut motion, &mut stack, clock, signal);
    assert_eq!(
        stack.status & 0x3800,
        set_status as u16 & 0x3800,
        "setter line {set_line}: x87 TOP"
    );
    assert_eq!(
        stack.tags, set_tags as u16,
        "setter line {set_line}: x87 tags"
    );
    write_motion(&mut device, motion);
    // The offset is sampled after the setter and before the second capture.
    check_device("setter", set_line, &device, after, true);

    camera_motion_offset_234c0(&mut motion, &mut stack, clock, true)
        .unwrap_or_else(|error| panic!("offset, setter line {set_line}: {error}"));
    write_motion(&mut device, motion);
    check_device("offset", set_line, &device, after, false);
    // Other x87 work occurs between the two capture sites. The recorded
    // boundary establishes the net stack shape, with no complete prefix.
    assert_eq!(
        stack.status & 0x3800,
        pre_status as u16 & 0x3800,
        "offset, setter line {set_line}: x87 TOP"
    );
    assert_eq!(
        stack.tags, pre_tags as u16,
        "offset, setter line {set_line}: x87 tags"
    );
}

#[test]
#[ignore = "requires FPARKAN_CAMERA_MOTION_REPLAY from a local game capture"]
fn paired_game_camera_motion_replays_native() {
    let data = trace("FPARKAN_CAMERA_MOTION_REPLAY");
    let table = Table::new(&data);
    let mut last_line = 0;
    let mut count = 0;
    for line in table.rows.clone() {
        let field = |name: &str| table.field(line, name);
        let set_line: usize = field("set_line").parse().unwrap();
        let pre_line: usize = field("pre_line").parse().unwrap();
        assert!(
            last_line < set_line && set_line < pre_line,
            "unordered lines {set_line}, {pre_line}"
        );
        last_line = set_line;
        count += 1;

        replay_camera_pair(&table, line, words::<3>(field("signal")));
    }
    assert!(count > 0, "empty paired camera capture");
}

#[test]
#[ignore = "requires matching FPARKAN_CAMERA_MOTION_REPLAY and FPARKAN_CAMERA_PHYSICS_TRACE"]
fn linked_physics_camera_motion_replays_native() {
    use crate::control::camera_motion::physics::{
        camera_motion_signal_c68d, camera_motion_velocity_c591,
    };

    let paired_data = trace("FPARKAN_CAMERA_MOTION_REPLAY");
    let physics_data = trace("FPARKAN_CAMERA_PHYSICS_TRACE");
    let paired = Table::new(&paired_data);
    let physics = Table::new(&physics_data);
    let mut by_line = HashMap::new();
    for row in physics.rows.clone() {
        let line: usize = physics.field(row, "line").parse().unwrap();
        assert!(
            by_line.insert(line, row).is_none(),
            "duplicate physics line {line}"
        );
    }

    let mut used = BTreeSet::new();
    let mut owners = BTreeSet::new();
    let mut devices = BTreeSet::new();
    let mut bindings = BTreeSet::new();
    let mut previous = 0;
    let mut cache_transitions = 0;
    for row in paired.rows.clone() {
        let field = |name: &str| paired.field(row, name);
        let line: usize = field("set_line").parse().unwrap();
        let pre_line: usize = field("pre_line").parse().unwrap();
        assert!(
            previous < line && line < pre_line,
            "unordered pair {line}/{pre_line}"
        );
        previous = line;
        assert!(used.insert(line), "duplicate paired line {line}");
        let source = *by_line
            .get(&line)
            .unwrap_or_else(|| panic!("no physics line {line}"));
        let source_field = |name: &str| physics.field(source, name);
        for name in ["device", "owner", "e4", "f0"] {
            assert_eq!(
                hex(field(name)),
                hex(source_field(name)),
                "line {line}: {name}"
            );
        }
        let device = hex(field("device"));
        let owner = hex(field("owner"));
        owners.insert(owner);
        devices.insert(device);
        bindings.insert((owner, device));
        let current = words::<16>(source_field("current"));
        let prior = words::<16>(source_field("prior"));
        let cached = words::<3>(source_field("cached"));
        assert_eq!(
            current,
            words::<16>(field("physical")),
            "line {line}: current"
        );
        assert_eq!(prior, words::<16>(field("prior")), "line {line}: prior");
        assert_eq!(cached, words::<3>(field("velocity")), "line {line}: cache");

        // The physics entry has no captured x87 state. The setter boundary
        // has its own SW/tags, restored by replay_camera_pair. Intervening
        // operations before the CPT capture are also outside this trace.
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let velocity = camera_motion_velocity_c591(
            &mut stack,
            &mut mxcsr,
            &current,
            &prior,
            hex(source_field("f0")),
        );
        let signal = camera_motion_signal_c68d(&mut stack, velocity, cached);
        assert_eq!(
            signal,
            words::<3>(source_field("signal")),
            "line {line}: physics signal"
        );
        assert_eq!(
            signal,
            words::<3>(field("signal")),
            "line {line}: setter signal"
        );
        if !source_field("next_cached").is_empty() {
            assert_eq!(
                velocity.velocity,
                words::<3>(source_field("next_cached")),
                "line {line}: next cache"
            );
            cache_transitions += 1;
        }
        replay_camera_pair(&paired, row, signal);
    }
    assert_eq!(used.len(), 32, "paired observations");
    assert_eq!(owners.len(), 6, "owners");
    assert_eq!(devices.len(), 6, "devices");
    assert_eq!(bindings.len(), 6, "unique owner/device bindings");
    assert_eq!(cache_transitions, 26, "observed next-cache boundaries");
}

#[test]
#[ignore = "requires FPARKAN_CAMERA_OFFSET_REPLAY from a local game capture"]
fn camera_offset_replays_native() {
    let data = trace("FPARKAN_CAMERA_OFFSET_REPLAY");
    let table = Table::new(&data);
    let mut previous_line = 0;
    let mut count = 0;
    let mut nonzero = false;
    let mut delayed = false;
    for line in table.rows.clone() {
        let field = |name: &str| table.field(line, name);
        let entry_line: usize = field("entry_line").parse().unwrap();
        let active_line: usize = field("active_line").parse().unwrap();
        assert!(
            previous_line < entry_line && entry_line < active_line,
            "unordered offset lines {entry_line}, {active_line}"
        );
        previous_line = entry_line;
        let device_id = hex(field("device"));
        let owner = hex(field("owner"));
        let clock = hex(field("e4"));
        let control = hex(field("cw"));
        let entry_status = hex(field("entry_sw"));
        let entry_tags = hex(field("entry_tw"));
        let active_status = hex(field("active_sw"));
        let active_tags = hex(field("active_tw"));
        assert_eq!(control, 0x007f, "offset line {entry_line}: CW");
        assert!(entry_status <= 0xffff && active_status <= 0xffff);
        assert_eq!(entry_tags, 0xffff, "offset line {entry_line}: entry tags");
        assert_eq!(active_tags, 0xffff, "offset line {entry_line}: active tags");
        let input = words::<14>(field("input"));
        let offset = words::<3>(field("offset"));
        assert_eq!(
            input[0],
            hex(field("a0")),
            "offset line {entry_line}: origin"
        );
        let set_line: usize = field("set_line").parse().unwrap();
        if set_line != 0 {
            assert!(set_line <= entry_line, "unordered setter line {set_line}");
            assert_eq!(
                input[0],
                hex(field("set_a0")),
                "offset line {entry_line}: setter origin"
            );
            assert_eq!(
                owner,
                hex(field("set_owner")),
                "offset line {entry_line}: setter owner"
            );
        }
        if offset.iter().any(|word| word & 0x7fff_ffff != 0) {
            nonzero = true;
            let seconds = f32::from_bits(clock) * f32::from_bits(0x3a83_126f);
            delayed |= set_line != 0 && seconds > f32::from_bits(input[0]);
        }
        let mut device = [0_u8; 0xd8];
        for (i, value) in input.into_iter().enumerate() {
            device[0xa0 + 4 * i..0xa4 + 4 * i].copy_from_slice(&value.to_le_bytes());
        }
        let mut motion = motion_from_device(&device);
        let mut stack = empty_stack(entry_status as u16, entry_tags as u16);
        camera_motion_offset_234c0(&mut motion, &mut stack, clock, true).unwrap_or_else(|error| {
            panic!("offset line {entry_line}, device {device_id:08x}, owner {owner:08x}: {error}")
        });
        write_motion(&mut device, motion);
        let mut expected = input;
        expected[7..10].copy_from_slice(&offset);
        check_device("offset", entry_line, &device, expected, false);
        assert!(stack.status == active_status as u16,
            "offset line {entry_line}, device {device_id:08x}: native SW {active_status:04x}, Rust SW {:04x}", stack.status);
        assert_eq!(
            stack.tags, active_tags as u16,
            "offset line {entry_line}, device {device_id:08x}: x87 tags"
        );
        count += 1;
    }
    assert!(count > 0, "empty active offset capture");
    assert!(nonzero, "offset capture has no nonzero BC");
    assert!(delayed, "offset capture has no delayed nonzero BC");
}

#[test]
#[ignore = "requires FPARKAN_CAMERA_PHYSICS_TRACE from the local original-game capture"]
fn physical_game_trace_matches_native() {
    use crate::control::camera_motion::physics::{
        camera_motion_signal_c68d, camera_motion_velocity_c591,
    };
    let data = trace("FPARKAN_CAMERA_PHYSICS_TRACE");
    let table = Table::new(&data);
    let mut count = 0;
    let mut caches = 0;
    let mut previous_line = 0;
    for row in table.rows.clone() {
        let field = |name: &str| table.field(row, name);
        let line: usize = field("line").parse().unwrap();
        assert!(line > previous_line, "unordered trace line {line}");
        previous_line = line;
        let cached = words::<3>(field("cached"));
        let current = words::<16>(field("current"));
        let prior = words::<16>(field("prior"));
        let expected_signal = words::<3>(field("signal"));
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let velocity =
            camera_motion_velocity_c591(&mut stack, &mut mxcsr, &current, &prior, hex(field("f0")));
        let signal = camera_motion_signal_c68d(&mut stack, velocity, cached);
        for i in 0..3 {
            assert!(
                signal[i] == expected_signal[i],
                "line {line}, signal[{i}]: native {:08x}, Rust {:08x}",
                expected_signal[i],
                signal[i]
            );
        }
        if !field("next_cached").is_empty() {
            let expected = words::<3>(field("next_cached"));
            for i in 0..3 {
                assert!(
                    velocity.velocity[i] == expected[i],
                    "line {line}, velocity[{i}]: native {:08x}, Rust {:08x}",
                    expected[i],
                    velocity.velocity[i]
                );
            }
            caches += 1;
        }
        count += 1;
    }
    assert!(count > 0, "empty physical trace");
    assert!(caches > 0, "physical trace has no cache transitions");
}
