use super::{native, packet, run_packet, X87Stack};
use crate::control::timeline::{
    limited_target::limit_target_289f0, planar_angle::planar_angle_26e20, TimelineBinding,
    TimelineTrack,
};

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let mut matches = line
        .split_ascii_whitespace()
        .filter_map(|word| word.split_once('='))
        .filter_map(|(key, value)| (key == name).then_some(value));
    let result = matches.next();
    assert!(matches.next().is_none(), "duplicate {name} in {line}");
    result
}

fn decimal(line: &str, name: &str) -> u32 {
    field(line, name).expect(name).parse().expect(line)
}

fn word(line: &str, name: &str) -> u32 {
    u32::from_str_radix(field(line, name).expect(name), 16).expect(line)
}

fn words<const N: usize>(line: &str, name: &str) -> [u32; N] {
    let mut fields = field(line, name).expect(name).split('/');
    let values =
        std::array::from_fn(|_| u32::from_str_radix(fields.next().expect(name), 16).expect(line));
    assert!(fields.next().is_none(), "extra {name} words in {line}");
    values
}

fn unique<'a>(lines: &'a [&str], tag: &str, filter: impl Fn(&str) -> bool) -> (usize, &'a str) {
    let mut matches = lines
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, line)| line.split_ascii_whitespace().next() == Some(tag) && filter(line));
    let result = matches.next().expect(tag);
    assert!(matches.next().is_none(), "duplicate {tag} record");
    result
}

fn owner_and_slot(line: &str) -> (u32, u32) {
    (word(line, "owner"), decimal(line, "slot"))
}

fn row(line: &str) -> (TimelineBinding, u32, TimelineTrack) {
    let [initial, rate, span, authored_flags] = words(line, "authored");
    (
        TimelineBinding {
            node: word(line, "node"),
            binding_flags: word(line, "flags"),
            authored_flags,
            rate,
            initial,
        },
        span,
        TimelineTrack {
            binding: word(line, "binding"),
            current: word(line, "curr"),
            previous: word(line, "prev"),
            target: word(line, "target"),
            wrap: word(line, "wrap").try_into().expect(line),
        },
    )
}

fn angle_input(line: &str) -> [u32; 17] {
    let mut input = [0; 17];
    for (row, name) in input[..12]
        .chunks_exact_mut(3)
        .zip(["normal", "origin", "from", "to"])
    {
        row.copy_from_slice(&words::<3>(line, name));
    }
    input[14..].copy_from_slice(&[0x1f80, 0x1234_5678, 0x55ab_1244]);
    input
}

#[test]
#[ignore = "requires FPARKAN_CONTROL_TURRET_CAPTURE and the standalone GOG turret oracle"]
fn tracking_angles_and_rate_limits_match_live_capture() {
    let path = std::env::var_os("FPARKAN_CONTROL_TURRET_CAPTURE").expect("native capture path");
    let text = std::fs::read_to_string(path).expect("native capture");
    let lines: Vec<_> = text.lines().collect();
    let (_, done) = unique(&lines, "TURRET_CAPTURE_DONE", |_| true);
    let completed = decimal(done, "tracked");
    let owner = word(done, "owner");
    let identity = word(done, "identity");
    assert!(completed >= 4 && owner != 0 && identity != 0);
    let mut packets = Vec::new();
    let mut last_number = 0;

    for (count, sample) in lines
        .iter()
        .copied()
        .filter(|line| line.starts_with("TURRET_CAPTURE_SAMPLE "))
        .enumerate()
    {
        assert_eq!(decimal(sample, "tracked") as usize, count + 1);
        let number = decimal(sample, "n");
        assert!(number > last_number);
        last_number = number;
        assert_eq!(word(sample, "owner"), owner);
        let records: Vec<_> = lines
            .iter()
            .copied()
            .filter(|line| {
                line.starts_with("TURRET_")
                    && field(line, "n").is_some_and(|n| n.parse() == Ok(number))
            })
            .collect();
        let (begin_order, before) =
            unique(&records, "TURRET_STATE", |line| decimal(line, "stage") == 0);
        let (end_order, after) =
            unique(&records, "TURRET_STATE", |line| decimal(line, "stage") == 1);
        let (lookup_order, lookup) = unique(&records, "TURRET_LOOKUP", |_| true);
        assert!(begin_order < lookup_order && lookup_order < end_order);
        assert_eq!(word(lookup, "al"), 1);
        for line in [before, lookup, after] {
            assert_eq!(owner_and_slot(line), owner_and_slot(sample));
        }
        for line in [before, after] {
            assert_eq!(word(line, "identity"), identity);
            assert_eq!(word(line, "mode"), 0x400);
        }
        for key in ["device", "mesh", "tid", "d8", "dc", "delta"] {
            assert_eq!(
                word(before, key),
                word(after, key),
                "sample {number}, {key}"
            );
        }

        let (before_fields_order, before_fields) = unique(&records, "TURRET_FIELDS", |line| {
            decimal(line, "stage") == 0
        });
        let (after_fields_order, after_fields) = unique(&records, "TURRET_FIELDS", |line| {
            decimal(line, "stage") == 1
        });
        assert!(begin_order < before_fields_order && before_fields_order < lookup_order);
        assert!(end_order < after_fields_order);
        let start = word(before_fields, "start");
        let end = word(before, "dc");
        assert_eq!(word(after_fields, "start"), start);
        assert_eq!(word(after_fields, "end"), end);
        assert_ne!(start, end, "this replay covers the rate-limited path");
        assert_eq!(word(before_fields, "inv"), word(after_fields, "inv"));
        assert_eq!(words::<3>(lookup, "raw"), words::<3>(after_fields, "raw"));

        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(end);
        stack.fsub_m32(start);
        stack.fmul_m32(0x3a83_126f);
        let seconds = stack.fstp_m32();
        let mut previous_angle_order = lookup_order;
        let (mut mxcsr, mut errno) = (0x1f80, 0x1234_5678);
        for (axis, caller) in [0x275df, 0x2792a].into_iter().enumerate() {
            let (order, angle) = unique(&records, "TURRET_ANGLE", |line| {
                decimal(line, "i") as usize == axis + 1
            });
            assert!(previous_angle_order < order && order < end_order);
            previous_angle_order = order;
            assert_eq!(owner_and_slot(angle), owner_and_slot(sample));
            assert_eq!(word(angle, "return"), caller);
            packets.push(packet(angle_input(angle)));

            let (before_order, before_row) = unique(&records, "TURRET_ROW", |line| {
                decimal(line, "stage") == 0 && decimal(line, "i") as usize == axis
            });
            let (after_order, after_row) = unique(&records, "TURRET_ROW", |line| {
                decimal(line, "stage") == 1 && decimal(line, "i") as usize == axis
            });
            assert!(before_fields_order < before_order && before_order < lookup_order);
            assert!(after_fields_order < after_order);
            let (binding, span, mut track) = row(before_row);
            let (expected_binding, expected_span, mut expected) = row(after_row);
            assert_eq!(
                (binding, span, track.binding),
                (expected_binding, expected_span, expected.binding)
            );

            planar_angle_26e20(
                words(angle, "normal"),
                words(angle, "origin"),
                words(angle, "from"),
                words(angle, "to"),
                &mut stack,
                &mut mxcsr,
                &mut errno,
            );
            stack.fdiv_m32(span);
            stack.fadd_m32(binding.initial);
            let phase = stack.fstp_m32();
            // Both snapshots use the same authored binding. Normalize the
            // slot only when passing this individual track to the limiter.
            track.binding = 0;
            expected.binding = 0;
            limit_target_289f0(
                &[binding],
                std::slice::from_mut(&mut track),
                0,
                phase,
                seconds,
                &mut stack,
            )
            .expect("captured track binding");
            assert_eq!(
                track, expected,
                "sample {number}, axis {axis}, phase {phase:08x}"
            );
        }
    }

    assert_eq!(packets.len(), completed as usize * 2);
    for (index, (input, (code, expected))) in packets.iter().zip(native(&packets)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code);
        assert_eq!(actual, expected, "captured angle {}", index + 1);
    }
}
