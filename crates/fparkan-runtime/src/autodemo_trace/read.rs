use fparkan_world::InputSnapshot;

#[derive(Debug)]
pub(super) struct Tick {
    pub(super) index: u32,
    pub(super) sample: u32,
    pub(super) frame: u32,
    pub(super) clock: [u32; 10],
    pub(super) input: InputSnapshot,
    pub(super) rng: [u32; 2],
    pub(super) ai_rng: Option<u32>,
    pub(super) groups: [Vec<Slot>; 8],
    pub(super) spawns: Option<Vec<Spawn>>,
}

#[derive(Debug)]
pub(super) struct Slot {
    pub(super) id: u32,
    pub(super) flags: u32,
    pub(super) pointer: u32,
    pub(super) vtable: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Spawn {
    pub(super) queue: u32,
    pub(super) clan: u32,
    pub(super) rng: u32,
    pub(super) path: String,
}

// World3D.dll (GOG), RVA 0x6bf0. Capture points at RVA 0x6c17 and RVA 0x6c49.
// SHA-256: 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e
pub(super) fn parse(text: &str) -> Result<Vec<Tick>, String> {
    let mut lines = text.lines();
    let mut line = 0;
    let header = match lines.clone().next().and_then(|s| s.split(' ').next()) {
        Some("FPARKAN-AUTODEMO-4") => "FPARKAN-AUTODEMO-4",
        Some("FPARKAN-AUTODEMO-3") => "FPARKAN-AUTODEMO-3",
        Some("FPARKAN-AUTODEMO-2") => "FPARKAN-AUTODEMO-2",
        _ => "FPARKAN-AUTODEMO-1",
    };
    let has_spawns = header != "FPARKAN-AUTODEMO-1";
    let [tick_count] = record(&mut lines, &mut line, header)?;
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
        let input = read_input(&mut lines, &mut line, header == "FPARKAN-AUTODEMO-4")?;
        let rng = record(&mut lines, &mut line, "RNG")?;
        let ai_rng = if matches!(header, "FPARKAN-AUTODEMO-3" | "FPARKAN-AUTODEMO-4") {
            let [state] = record(&mut lines, &mut line, "AI_RNG")?;
            Some(state)
        } else {
            None
        };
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
        let spawns = if has_spawns {
            Some(read_spawns(&mut lines, &mut line, clock[9])?)
        } else {
            None
        };
        ticks.push(Tick {
            index,
            sample,
            frame,
            clock,
            input,
            rng,
            ai_rng,
            groups,
            spawns,
        });
    }
    if lines.next().is_some() {
        let last = if has_spawns { "SPAWNS block" } else { "END" };
        return Err(format!(
            "line {}: unexpected record after the last {last}",
            line + 1
        ));
    }
    Ok(ticks)
}

// World3D.dll RVA 0x6c49. The event array starts at 0x13d5a8 and the
// next global at 0x13eaa8 limits what the debugger can safely record.
fn read_input(
    lines: &mut std::str::Lines<'_>,
    line: &mut usize,
    full: bool,
) -> Result<InputSnapshot, String> {
    let words = record(lines, line, "INPUT")?;
    if !full {
        if words != [1, 0, 0, 0, 0, 0, 0] {
            return Err(format!(
                "line {line}: unsupported input in legacy trace {words:?}"
            ));
        }
        return Ok(InputSnapshot::default());
    }
    let [active, x, y, z, count, mouse_state, joystick] = words;
    if count > 0x1c0 {
        return Err(format!(
            "line {line}: manual event count {count} exceeds capture range"
        ));
    }
    let [keyboard_enabled] = record(lines, line, "KEYBOARD")?;
    let mut keys = [0; 700];
    for (row, bytes) in keys.chunks_exact_mut(28).enumerate() {
        let [offset, data @ ..] = record::<8>(lines, line, "KEYS")?;
        if offset as usize != row * 28 {
            return Err(format!("line {line}: unexpected KEYS offset {offset}"));
        }
        for (dst, word) in bytes.chunks_exact_mut(4).zip(data) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
    }
    let mut manual_events = Vec::new();
    for expected in 0..count {
        let [index, state, code, device] = record(lines, line, "MANUAL")?;
        if index != expected {
            return Err(format!(
                "line {line}: MANUAL index {index}, expected {expected}"
            ));
        }
        manual_events.push([state, code, device]);
    }
    Ok(InputSnapshot {
        keyboard_enabled,
        active,
        keys,
        mouse_shift: [x as i32, y as i32, z as i32],
        manual_events,
        mouse_state,
        joystick,
    })
}

// iron3d.dll (GOG), RVA 0x77970. SHA-256:
// d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa
// Queue clock at World3D.dll RVA 0x32a38, RNG at Behavior.dll RVA 0x63c1c.
// Behavior.dll SHA-256: ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99
fn read_spawns(
    lines: &mut std::str::Lines<'_>,
    line: &mut usize,
    expected_queue: u32,
) -> Result<Vec<Spawn>, String> {
    let [count] = record(lines, line, "SPAWNS")?;
    let mut spawns = Vec::new();
    for _ in 0..count {
        let ([queue, clan, rng], mut fields) = record_words(lines, line, "SPAWN")?;
        let path = fields
            .next()
            .filter(|path| is_spawn_path(path))
            .ok_or_else(|| {
                format!("line {line}: SPAWN requires a units/units/autodemo/*.dat path")
            })?;
        if fields.next().is_some() {
            return Err(format!("line {line}: unexpected field after SPAWN path"));
        }
        if queue != expected_queue {
            return Err(format!(
                "line {line}: SPAWN queue {queue:08x}, expected {expected_queue:08x}"
            ));
        }
        spawns.push(Spawn {
            queue,
            clan,
            rng,
            path: path.to_owned(),
        });
    }
    Ok(spawns)
}

fn is_spawn_path(path: &str) -> bool {
    const DIRECTORY: &str = "units/units/autodemo/";
    const EXTENSION: &str = ".dat";

    let Some((directory, file)) = path.split_at_checked(DIRECTORY.len()) else {
        return false;
    };
    let Some((name, extension)) = file.split_at_checked(file.len().saturating_sub(EXTENSION.len()))
    else {
        return false;
    };
    directory.eq_ignore_ascii_case(DIRECTORY)
        && extension.eq_ignore_ascii_case(EXTENSION)
        && !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
}

pub(super) fn record<const N: usize>(
    lines: &mut std::str::Lines<'_>,
    line: &mut usize,
    name: &str,
) -> Result<[u32; N], String> {
    let (values, mut fields) = record_words(lines, line, name)?;
    if fields.next().is_some() {
        return Err(format!(
            "line {line}: unexpected field after {name} and its {N} words"
        ));
    }
    Ok(values)
}

fn record_words<'a, const N: usize>(
    lines: &mut std::str::Lines<'a>,
    line: &mut usize,
    name: &str,
) -> Result<([u32; N], std::str::Split<'a, char>), String> {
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
    Ok((values, fields))
}

#[cfg(test)]
mod tests {
    use super::parse;

    const CLOCK: &str =
        "CLOCK 00000001 00000002 00000003 00000004 00000005 00000006 00000007 00000008 00000009 0000000A";
    const INPUT: &str = "INPUT 00000001 00000000 00000000 00000000 00000000 00000000 00000000";
    const FIRST_TICK: &str = "TICK 00000001 00000002 00004c28 00004c28 ffffffff 00000004";
    const SECOND_TICK: &str = "TICK 00000002 00000003 00004c28 00004c28 00000005 00000003";
    const FIRST_SPAWN: &str = "SPAWN 05a72d84 00000000 ccadffba units/units/autodemo/t_b_wlk1.dat";
    const SECOND_SPAWN: &str = "SPAWN 05a72d84 00000001 d450dd59 units/units/autodemo/w_b_fly1.dat";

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

    fn trace_with_spawns() -> String {
        let mut text = trace()
            .replacen("FPARKAN-AUTODEMO-1", "FPARKAN-AUTODEMO-2", 1)
            .replacen("END\n", "END\nSPAWNS 00000000\n", 1);
        let last_clock = text.rfind("0000000A").unwrap();
        text.replace_range(last_clock..last_clock + 8, "05a72d84");
        text.push_str(&format!("SPAWNS 00000002\n{FIRST_SPAWN}\n{SECOND_SPAWN}\n"));
        text
    }

    #[test]
    fn v4_preserves_key_bytes_signed_shifts_and_event_order() {
        use std::fmt::Write;

        let mut block = String::from(
            "INPUT 00000001 ffffffff 80000000 00000003 00000002 00000004 00000005\nKEYBOARD 00000000\n",
        );
        for offset in (0..700).step_by(28) {
            writeln!(block, "KEYS {offset:08x}{}", " 010280ff".repeat(7)).unwrap();
        }
        block.push_str("MANUAL 00000000 00000001 000001fe 00000001\nMANUAL 00000001 00000000 000001fe 00000001");
        let old = trace_with_spawns();
        assert!(parse(&old.replacen(INPUT, &INPUT.replace("00000001", "00000000"), 1)).is_err());
        let v4 = old
            .replace("AUTODEMO-2", "AUTODEMO-4")
            .replace("00000013\n", "00000013\nAI_RNG ffffffff\n")
            .replace(INPUT, &block);
        let ticks = parse(&v4).unwrap();
        for tick in ticks {
            let input = tick.input;
            assert_eq!((input.active, input.keyboard_enabled), (1, 0));
            assert_eq!(input.keys, [0xff, 0x80, 2, 1].repeat(175).as_slice());
            assert_eq!(input.mouse_shift, [-1, i32::MIN, 3]);
            assert_eq!((input.mouse_state, input.joystick), (4, 5));
            assert_eq!(input.manual_events, [[1, 510, 1], [0, 510, 1]]);
        }
        for (before, after) in [
            ("KEYBOARD 00000000\n", ""),
            ("KEYS 0000001c", "KEYS 00000000"),
            ("MANUAL 00000001", "MANUAL 00000000"),
            ("00000002 00000004", "000001c1 00000004"),
            ("00000002 00000004", "00000001 00000004"),
            ("AI_RNG ffffffff\n", ""),
        ] {
            assert!(parse(&v4.replacen(before, after, 1)).is_err(), "{before}");
        }
    }

    #[test]
    fn ai_rng_is_required_on_every_v3_tick_and_absent_on_older_traces() {
        let old = trace_with_spawns();
        assert!(parse(&old)
            .unwrap()
            .iter()
            .all(|tick| tick.ai_rng.is_none()));
        let v3 = old
            .replacen("AUTODEMO-2", "AUTODEMO-3", 1)
            .replace("00000013\n", "00000013\nAI_RNG ffffffff\n");
        let ticks = parse(&v3).unwrap();
        assert!(ticks.iter().all(|tick| tick.ai_rng == Some(u32::MAX)));
        for bad in ["", "AI_RNG 123\n", "AI_RNG 00000000 00000000\n"] {
            assert!(parse(&v3.replacen("AI_RNG ffffffff\n", bad, 1)).is_err());
        }
        assert!(parse(&v3.replacen("AUTODEMO-3", "AUTODEMO-2", 1)).is_err());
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
            assert_eq!(first.input, super::InputSnapshot::default());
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
            assert!(ticks.iter().all(|tick| tick.spawns.is_none()));
        }
    }

    #[test]
    fn reads_spawns_after_each_snapshot_in_order() {
        let lf = trace_with_spawns();
        let crlf = lf.replace('\n', "\r\n");
        for text in [lf.as_str(), lf.trim_end_matches('\n'), crlf.as_str()] {
            let ticks = parse(text).unwrap();
            assert!(ticks[0].spawns.as_ref().unwrap().is_empty());
            let spawns = ticks[1].spawns.as_ref().unwrap();
            let [first, second] = spawns.as_slice() else {
                panic!("expected two spawns, found {spawns:?}");
            };
            assert_eq!(
                (first.queue, first.clan, first.rng, first.path.as_str()),
                (
                    0x05a7_2d84,
                    0,
                    0xccad_ffba,
                    "units/units/autodemo/t_b_wlk1.dat"
                )
            );
            assert_eq!(
                (second.queue, second.clan, second.rng, second.path.as_str()),
                (
                    0x05a7_2d84,
                    1,
                    0xd450_dd59,
                    "units/units/autodemo/w_b_fly1.dat"
                )
            );
        }
    }

    #[test]
    fn preserves_spawn_path_case_and_accepts_any_clan_word() {
        let path = "UNITS/Units/AutoDemo/A.b_1-0.DaT";
        let text = trace_with_spawns().replace(
            FIRST_SPAWN,
            &format!("SPAWN 05A72D84 FFFFFFFF CCADFFBA {path}"),
        );
        let ticks = parse(&text).unwrap();
        let spawn = &ticks[1].spawns.as_ref().unwrap()[0];
        assert_eq!(spawn.clan, u32::MAX);
        assert_eq!(spawn.path, path);
    }

    #[test]
    fn rejects_invalid_spawn_blocks_and_records() {
        let text = trace_with_spawns();
        for (needle, replacement, diagnostic) in [
            ("SPAWNS 00000000\n", "", "line 17: expected SPAWNS"),
            ("SPAWNS 00000000", "SPAWNS 0", "line 17: SPAWNS field 1"),
            (
                "SPAWNS 00000000",
                "SPAWNS  00000000",
                "line 17: SPAWNS field 1",
            ),
            (
                "SPAWNS 00000000",
                "SPAWNS 00000000 ",
                "line 17: unexpected field",
            ),
            (
                "SPAWNS 00000002",
                "SPAWNS 00000001",
                "line 33: unexpected record",
            ),
            (
                "SPAWNS 00000002",
                "SPAWNS ffffffff",
                "line 34: expected SPAWN, reached end",
            ),
            (
                "05a72d84 00000000",
                "05a72d85 00000000",
                "line 32: SPAWN queue",
            ),
            (
                "00000000 ccadffba",
                "00000000 ccadffbg",
                "line 32: SPAWN field 3",
            ),
            (
                "00000000 ccadffba",
                "00000000  ccadffba",
                "line 32: SPAWN field 3",
            ),
            (
                " ccadffba units",
                " ccadffba\tunits",
                "line 32: SPAWN field 3",
            ),
            (
                " units/units/autodemo/t_b_wlk1.dat",
                "",
                "line 32: SPAWN requires",
            ),
            (
                "t_b_wlk1.dat",
                "t_b_wlk1.dat extra",
                "line 32: unexpected field",
            ),
            ("t_b_wlk1.dat", "t_b_wlk1.dat ", "line 32: unexpected field"),
            ("t_b_wlk1.dat", ".dat", "line 32: SPAWN requires"),
            ("t_b_wlk1.dat", "ч.dat", "line 32: SPAWN requires"),
            ("t_b_wlk1.dat", "t_b_wlk1.da", "line 32: SPAWN requires"),
            (
                "t_b_wlk1.dat",
                "subdir/t_b_wlk1.dat",
                "line 32: SPAWN requires",
            ),
            (
                "units/units/autodemo/t_b_wlk1.dat",
                "units/autodemo/t_b_wlk1.dat",
                "line 32: SPAWN requires",
            ),
        ] {
            let error = parse(&text.replacen(needle, replacement, 1)).unwrap_err();
            assert!(error.starts_with(diagnostic), "{error}");
        }
        let (before_last_block, _) = text.rsplit_once("SPAWNS 00000002\n").unwrap();
        for (tail, diagnostic) in [
            (String::new(), "line 31: expected SPAWNS, reached end"),
            (
                "SPAWNS 00000001\n".to_owned(),
                "line 32: expected SPAWN, reached end",
            ),
            (
                format!("SPAWNS 00000002\n{FIRST_SPAWN}\n"),
                "line 33: expected SPAWN, reached end",
            ),
        ] {
            let error = parse(&format!("{before_last_block}{tail}")).unwrap_err();
            assert!(error.starts_with(diagnostic), "{error}");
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
