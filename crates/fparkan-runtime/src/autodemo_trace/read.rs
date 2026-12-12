#[derive(Debug)]
pub(super) struct Tick {
    pub(super) index: u32,
    pub(super) sample: u32,
    pub(super) frame: u32,
    pub(super) clock: [u32; 10],
    pub(super) input: [u32; 7],
    pub(super) rng: [u32; 2],
    pub(super) groups: [Vec<Slot>; 8],
}

#[derive(Debug)]
pub(super) struct Slot {
    pub(super) id: u32,
    pub(super) flags: u32,
    pub(super) pointer: u32,
    pub(super) vtable: u32,
}

// World3D.dll (GOG), RVA 0x6bf0. Capture points at RVA 0x6c17 and RVA 0x6c49.
// SHA-256: 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e
pub(super) fn parse(text: &str) -> Result<Vec<Tick>, String> {
    let mut lines = text.lines();
    let mut line = 0;
    let [tick_count] = record(&mut lines, &mut line, "FPARKAN-AUTODEMO-1")?;
    if !(1..=1_000_000).contains(&tick_count) {
        return Err(format!(
            "line {line}: tick count {tick_count} outside 1..=1000000"
        ));
    }

    let mut ticks = Vec::new();
    let mut previous_serial: Option<u32> = None;
    let mut thread_id = None;
    for expected_index in 1..=tick_count {
        let [index, serial, tid_sample, tid_snapshot, sample, frame] =
            record(&mut lines, &mut line, "TICK")?;
        if index != expected_index {
            return Err(format!(
                "line {line}: TICK index {index}, expected {expected_index}"
            ));
        }
        if serial == 0
            || previous_serial.is_some_and(|previous| previous.checked_add(1) != Some(serial))
        {
            return Err(format!(
                "line {line}: TICK {index} has invalid serial {serial}"
            ));
        }
        if tid_sample == 0
            || tid_sample != tid_snapshot
            || thread_id.is_some_and(|expected| expected != tid_sample)
        {
            return Err(format!(
                "line {line}: TICK {index} has invalid thread IDs {tid_sample:08x} and {tid_snapshot:08x}"
            ));
        }
        previous_serial = Some(serial);
        thread_id = Some(tid_sample);

        let clock = record(&mut lines, &mut line, "CLOCK")?;
        let input = record(&mut lines, &mut line, "INPUT")?;
        let rng = record(&mut lines, &mut line, "RNG")?;
        let mut groups = std::array::from_fn(|_| Vec::new());
        for (expected_group, slots) in groups.iter_mut().enumerate() {
            let [group, count] = record(&mut lines, &mut line, "GROUP")?;
            if group as usize != expected_group {
                return Err(format!(
                    "line {line}: TICK {index} GROUP {group}, expected {expected_group}"
                ));
            }
            if count > 3000 {
                return Err(format!(
                    "line {line}: TICK {index} GROUP {group} count {count} exceeds 3000"
                ));
            }
            for expected_slot in 0..count {
                let [slot, id, flags, pointer, vtable] = record(&mut lines, &mut line, "SLOT")?;
                if slot != expected_slot {
                    return Err(format!(
                        "line {line}: TICK {index} GROUP {group} SLOT {slot}, expected {expected_slot}"
                    ));
                }
                if (pointer == 0) != (vtable == 0) {
                    return Err(format!(
                        "line {line}: TICK {index} GROUP {group} SLOT {slot} has inconsistent pointer and vtable"
                    ));
                }
                // World3D.dll RVA 0x55f0 both registration paths use class 1.
                // The kind comes from the object. Holes can retain stale IDs.
                let packed = fparkan_world::registry::pack_object_id(1, id >> 24, group, slot);
                if pointer != 0 && id != packed {
                    return Err(format!(
                        "line {line}: TICK {index} GROUP {group} SLOT {slot} has ID {id:08x}, expected {packed:08x}"
                    ));
                }
                slots.push(Slot {
                    id,
                    flags,
                    pointer,
                    vtable,
                });
            }
        }
        record::<0>(&mut lines, &mut line, "END")?;
        ticks.push(Tick {
            index,
            sample,
            frame,
            clock,
            input,
            rng,
            groups,
        });
    }
    if lines.next().is_some() {
        return Err(format!(
            "line {}: unexpected record after the last END",
            line + 1
        ));
    }
    Ok(ticks)
}

fn record<const N: usize>(
    lines: &mut std::str::Lines<'_>,
    line: &mut usize,
    name: &str,
) -> Result<[u32; N], String> {
    *line += 1;
    let Some(record) = lines.next() else {
        return Err(format!(
            "line {line}: expected {name}, reached end of trace"
        ));
    };
    let mut fields = record.split(' ');
    if fields.next() != Some(name) {
        return Err(format!("line {line}: expected {name}"));
    }
    let mut values = [0; N];
    for (index, value) in values.iter_mut().enumerate() {
        let field = fields
            .next()
            .filter(|field| field.len() == 8 && field.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(|| {
                format!(
                    "line {line}: {name} field {} requires 8 hex digits",
                    index + 1
                )
            })?;
        *value = u32::from_str_radix(field, 16)
            .map_err(|_| format!("line {line}: invalid hex in {name} field {}", index + 1))?;
    }
    if fields.next().is_some() {
        return Err(format!(
            "line {line}: unexpected field after {name} and its {N} words"
        ));
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::parse;

    const CLOCK: &str =
        "CLOCK 00000001 00000002 00000003 00000004 00000005 00000006 00000007 00000008 00000009 0000000A";
    const INPUT: &str = "INPUT 0000000b 0000000c 0000000d 0000000e 0000000f 00000010 00000011";
    const FIRST_TICK: &str = "TICK 00000001 00000002 00004c28 00004c28 ffffffff 00000004";
    const SECOND_TICK: &str = "TICK 00000002 00000003 00004c28 00004c28 00000005 00000003";

    fn trace() -> String {
        use std::fmt::Write;

        let mut text = String::from("FPARKAN-AUTODEMO-1 00000002\n");
        for (tick, first) in [(FIRST_TICK, true), (SECOND_TICK, false)] {
            writeln!(text, "{tick}\n{CLOCK}\n{INPUT}\nRNG 00000012 00000013").unwrap();
            for group in 0..8 {
                if first && group == 0 {
                    text.push_str(concat!(
                        "GROUP 00000000 00000002\n",
                        "SLOT 00000000 00000000 00000000 00000000 00000000\n",
                        "SLOT 00000001 10000001 00000000 002255a0 10101234\n",
                    ));
                } else {
                    writeln!(text, "GROUP {group:08x} 00000000").unwrap();
                }
            }
            text.push_str("END\n");
        }
        text
    }

    #[test]
    fn reads_ticks_in_original_order() {
        let lf = trace();
        let crlf = lf.replace('\n', "\r\n");
        for text in [lf.as_str(), lf.trim_end_matches('\n'), crlf.as_str()] {
            let ticks = parse(text).unwrap();
            assert_eq!(ticks.len(), 2);
            let first = &ticks[0];
            assert_eq!((first.index, first.sample, first.frame), (1, u32::MAX, 4));
            assert_eq!(first.clock, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
            assert_eq!(first.input, [11, 12, 13, 14, 15, 16, 17]);
            assert_eq!(first.rng, [18, 19]);
            assert_eq!(first.groups[0].len(), 2);
            let hole = &first.groups[0][0];
            assert_eq!(
                (hole.id, hole.flags, hole.pointer, hole.vtable),
                (0, 0, 0, 0)
            );
            let slot = &first.groups[0][1];
            assert_eq!(
                (slot.id, slot.flags, slot.pointer, slot.vtable),
                (0x1000_0001, 0, 0x0022_55a0, 0x1010_1234)
            );
            assert!(first.groups[1..].iter().all(Vec::is_empty));
            let second = &ticks[1];
            assert_eq!((second.index, second.sample, second.frame), (2, 5, 3));
            assert!(second.groups.iter().all(Vec::is_empty));
        }
    }

    #[test]
    fn checks_the_location_of_each_live_id_and_keeps_holes() {
        let text = trace();
        for invalid in ["00000001", "10010001", "10000000"] {
            let error = parse(&text.replace("10000001", invalid)).unwrap_err();
            assert!(error.contains("TICK 1 GROUP 0 SLOT 1 has ID"), "{error}");
        }
        let hole = text.replace("SLOT 00000000 00000000", "SLOT 00000000 1f070004");
        assert_eq!(parse(&hole).unwrap()[0].groups[0][0].id, 0x1f07_0004);
    }

    #[test]
    fn rejects_gaps_in_tick_group_and_slot_numbers() {
        let text = trace();
        for (needle, replacement, diagnostic) in [
            ("TICK 00000002", "TICK 00000003", "line 17: TICK index"),
            ("GROUP 00000001", "GROUP 00000002", "line 9: TICK 1 GROUP"),
            (
                "SLOT 00000001",
                "SLOT 00000002",
                "line 8: TICK 1 GROUP 0 SLOT",
            ),
        ] {
            let error = parse(&text.replacen(needle, replacement, 1)).unwrap_err();
            assert!(error.starts_with(diagnostic), "{error}");
        }
    }

    #[test]
    fn rejects_invalid_serials_and_thread_ids() {
        let text = trace();
        for (needle, replacement, diagnostic) in [
            (
                FIRST_TICK,
                "TICK 00000001 00000000 00004c28 00004c28 ffffffff 00000004",
                "line 2: TICK 1 has invalid serial",
            ),
            (
                SECOND_TICK,
                "TICK 00000002 00000004 00004c28 00004c28 00000005 00000003",
                "line 17: TICK 2 has invalid serial",
            ),
            (
                FIRST_TICK,
                "TICK 00000001 00000002 00000000 00000000 ffffffff 00000004",
                "line 2: TICK 1 has invalid thread IDs",
            ),
            (
                FIRST_TICK,
                "TICK 00000001 00000002 00004c28 00004c29 ffffffff 00000004",
                "line 2: TICK 1 has invalid thread IDs",
            ),
            (
                SECOND_TICK,
                "TICK 00000002 00000003 00004c29 00004c29 00000005 00000003",
                "line 17: TICK 2 has invalid thread IDs",
            ),
        ] {
            let error = parse(&text.replacen(needle, replacement, 1)).unwrap_err();
            assert!(error.starts_with(diagnostic), "{error}");
        }
    }

    #[test]
    fn rejects_corrupt_records_and_counts() {
        let text = trace();
        for (needle, replacement, diagnostic) in [
            (
                "FPARKAN-AUTODEMO-1 00000002",
                "FPARKAN-AUTODEMO-1 000f4241",
                "line 1: tick count",
            ),
            (
                "RNG 00000012 00000013",
                "RNG 00000012",
                "line 5: RNG field 2",
            ),
            (
                "RNG 00000012 00000013",
                "RNG 00000012 0000001g",
                "line 5: RNG field 2",
            ),
            (
                "RNG 00000012 00000013",
                "RNG  00000012 00000013",
                "line 5: RNG field 1",
            ),
            (
                "RNG 00000012 00000013",
                "RNG 00000012 00000013 ",
                "line 5: unexpected field",
            ),
            (
                "GROUP 00000000 00000002",
                "GROUP 00000000 00000bb9",
                "line 6: TICK 1 GROUP 0 count",
            ),
            (
                "002255a0 10101234",
                "00000000 10101234",
                "line 8: TICK 1 GROUP 0 SLOT 1 has inconsistent",
            ),
        ] {
            let error = parse(&text.replacen(needle, replacement, 1)).unwrap_err();
            assert!(error.starts_with(diagnostic), "{error}");
        }
        for extra in ["\n", "END\n"] {
            let error = parse(&format!("{text}{extra}")).unwrap_err();
            assert!(error.starts_with("line 30: unexpected record"), "{error}");
        }
        for tail in ["", "EN", "END\r"] {
            let truncated = text.strip_suffix("END\n").unwrap();
            let error = parse(&format!("{truncated}{tail}")).unwrap_err();
            assert!(error.starts_with("line 29: expected END"), "{error}");
        }
    }
}
