use super::read::{record, Tick};
use super::streams::distance;
use crate::Engine;
use fparkan_x87::behavior::Timer;

// GOG World3D.dll SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
const REGISTER: &str = "World3D.dll RVA 0x55f0";
// GOG Behavior.dll SHA-256 ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99.
// The call at RVA 0x1add7 reaches Timer::start (RVA 0x4c500).
const ARMED: &str = "Behavior.dll RVA 0x1addc";
// GOG ai.dll SHA-256 c19cd6cd31cd2896f8c4ba0f0e700dd3408aec8182daaf4863d98a7d233a2abc.
// The recorded AI RNG state resides at RVA 0x519d8.

#[derive(Debug)]
enum Record {
    Register {
        pointer: u32,
        vtable: u32,
        behavior: u32,
        ai: u32,
    },
    FirstRand {
        return_rva: u32,
        behavior: u32,
    },
    Armed {
        clan: usize,
        now: u32,
        before: u32,
        deadline: u32,
        after: u32,
    },
}

fn read(trace: &str) -> Result<([u32; 2], Vec<Record>), String> {
    let mut lines = trace.lines();
    let mut line = 0;
    let initial = record(&mut lines, &mut line, "INITIAL_RNG")?;
    let mut records = Vec::new();
    let mut has_registration = false;
    let mut has_first_rand = false;
    let mut has_timer = false;
    while let Some(row) = lines.clone().next() {
        let entry = match row.split(' ').next().unwrap() {
            "REGISTER" => {
                let [tick, pointer, vtable, behavior, ai] =
                    record(&mut lines, &mut line, "REGISTER")?;
                if tick != 0 {
                    return Err(format!("line {line}: REGISTER tick {tick}, expected 0"));
                }
                has_registration = true;
                Record::Register {
                    pointer,
                    vtable,
                    behavior,
                    ai,
                }
            }
            "FIRST_RAND" => {
                let [return_rva, behavior] = record(&mut lines, &mut line, "FIRST_RAND")?;
                if has_first_rand {
                    return Err(format!("line {line}: duplicate FIRST_RAND"));
                }
                has_first_rand = true;
                Record::FirstRand {
                    return_rva,
                    behavior,
                }
            }
            "ARMED" => {
                let [tick, clan, now, pair, before, eax, deadline, after] =
                    record(&mut lines, &mut line, "ARMED")?;
                if tick != 0 {
                    return Err(format!("line {line}: ARMED tick {tick}, expected 0"));
                }
                let mut timer = Timer {
                    deadline_ms: 0,
                    base: pair as u16,
                    jitter: (pair >> 16) as u16,
                };
                let mut rng = before;
                let actual_eax = timer.start(now, &mut rng);
                let actual_deadline = timer.deadline_ms;
                if [actual_eax, actual_deadline, rng] != [eax, deadline, after] {
                    return Err(format!(
                        "line {line}: ARMED {ARMED} clan={clan} now={now:08x} pair={pair:08x} \
                         before={before:08x} GOG eax={eax:08x} deadline={deadline:08x} rng={after:08x}, \
                         Timer::start eax={actual_eax:08x} deadline={actual_deadline:08x} rng={rng:08x}"
                    ));
                }
                has_timer = true;
                Record::Armed {
                    clan: clan as usize,
                    now,
                    before,
                    deadline,
                    after,
                }
            }
            _ => return Err(format!("line {}: unexpected startup record", line + 1)),
        };
        records.push(entry);
    }
    for (present, name) in [
        (has_registration, "REGISTER"),
        (has_first_rand, "FIRST_RAND"),
        (has_timer, "ARMED"),
    ] {
        if !present {
            return Err(format!("startup trace is missing {name}"));
        }
    }
    Ok((initial, records))
}

pub(super) fn compare(
    trace: &str,
    start_clock: u32,
    first: &Tick,
    engine: &Engine,
) -> Result<Option<String>, String> {
    if trace.is_empty() {
        return Ok(None);
    }
    let ([initial_behavior, initial_ai], records) = read(trace)?;
    let (mut previous_behavior, mut previous_ai) = (initial_behavior, initial_ai);
    let bundles = crate::loaded_mission_script_bundles(engine).unwrap();
    let mut native_count = 0;
    let mut difference = None;
    eprintln!(
        "tick 0 INITIAL_RNG GOG Behavior={initial_behavior:08x} AI={initial_ai:08x} \
         START_CLOCK={start_clock:08x}"
    );
    for entry in records {
        match entry {
            Record::Register {
                pointer,
                vtable,
                behavior,
                ai,
            } => {
                let occupied = first.groups.iter().enumerate().find_map(|(group, slots)| {
                    slots.iter().enumerate().find_map(|(slot, object)| {
                        (object.pointer != 0
                            && (pointer, vtable) == (object.pointer, object.vtable))
                            .then_some((group, slot, object.id))
                    })
                });
                let location = occupied.map_or_else(
                    || format!("no matching occupied slot in tick {}", first.index),
                    |(group, slot, id)| format!("group={group} slot={slot} id={id:08x}"),
                );
                eprintln!(
                    "tick 0 REGISTER {REGISTER} pointer={pointer:08x} vtable={vtable:08x} {location} \
                     Behavior={behavior:08x} (+{}) AI={ai:08x} (+{})",
                    distance(previous_behavior, behavior),
                    distance(previous_ai, ai),
                );
                previous_behavior = behavior;
                previous_ai = ai;
            }
            Record::FirstRand {
                return_rva,
                behavior,
            } => {
                eprintln!("tick 0 FIRST_RAND GOG Behavior.dll return RVA {return_rva:#x} RNG={behavior:08x}");
                previous_behavior = behavior;
            }
            Record::Armed {
                clan,
                now,
                before,
                deadline,
                after,
            } => {
                let rust_timer = bundles.get(native_count).and_then(|bundle| {
                    let state = bundle.behavior_warm_start?;
                    Some((
                        bundle.clan_index,
                        state.first_time_ms,
                        state.next_deadline_ms,
                        bundle.trace_timer_rng?,
                    ))
                });
                let rust = match rust_timer {
                    Some((id, time, end, [a, b])) => format!(
                        "clan={id} now={time:08x} deadline={end:08x} Behavior={a:08x}->{b:08x}"
                    ),
                    None => "timer absent".to_owned(),
                };
                let report = format!(
                    "tick 0 ARMED {ARMED} GOG clan={clan} now={now:08x} deadline={deadline:08x} \
                     Behavior={before:08x}->{after:08x} distance from INITIAL_RNG={}..{}, FParkan {rust}",
                    distance(initial_behavior, before),
                    distance(initial_behavior, after),
                );
                eprintln!("{report}");
                if rust_timer != Some((clan, now, deadline, [before, after])) {
                    difference.get_or_insert(report);
                }
                native_count += 1;
                previous_behavior = after;
            }
        }
    }
    for bundle in bundles.iter().skip(native_count) {
        let report = format!(
            "tick 0 ARMED {ARMED} GOG timer absent, FParkan clan={} timer={:08x?}",
            bundle.clan_index, bundle.behavior_warm_start,
        );
        eprintln!("{report}");
        difference.get_or_insert(report);
    }
    if native_count != bundles.len() {
        eprintln!(
            "tick 0 ARMED {ARMED} count GOG={native_count} FParkan={}",
            bundles.len()
        );
    }
    Ok(difference)
}

#[cfg(test)]
mod tests {
    use super::{read, Record};

    const REGISTER: &str = "REGISTER 00000000 0b209ca0 0277551c 00000001 00000001\n";
    const FIRST_RAND: &str = "FIRST_RAND 0004c508 00000001\n";
    const FIRST_ARMED: &str =
        "ARMED 00000000 00000000 0666659b 00010003 4678a270 0000000c 06666667 1f327773\n";
    const SECOND_ARMED: &str =
        "ARMED 00000000 00000001 0666659b 00010003 1f327773 00000028 06666683 70a2c46a\n";

    fn trace() -> String {
        format!("INITIAL_RNG 00000001 00000001\n{REGISTER}{FIRST_RAND}{FIRST_ARMED}{SECOND_ARMED}")
    }

    #[test]
    fn reads_both_gog_timers_in_recorded_order() {
        let lf = format!("{}{REGISTER}", trace());
        for text in [&lf, &lf.replace('\n', "\r\n")] {
            let (initial, records) = read(text).unwrap();
            assert_eq!(initial, [1, 1]);
            assert!(matches!(
                records.as_slice(),
                [
                    Record::Register { .. },
                    Record::FirstRand {
                        return_rva: 0x4c508,
                        behavior: 1,
                    },
                    Record::Armed {
                        clan: 0,
                        deadline: 0x06666667,
                        ..
                    },
                    Record::Armed {
                        clan: 1,
                        deadline: 0x06666683,
                        ..
                    },
                    Record::Register { .. },
                ]
            ));
        }
    }

    #[test]
    fn rejects_one_bit_changes_to_each_timer_output() {
        let text = trace();
        for armed in [FIRST_ARMED, SECOND_ARMED] {
            let mut fields: Vec<_> = armed.trim_end().split(' ').map(str::to_owned).collect();
            for index in 6..=8 {
                let recorded = u32::from_str_radix(&fields[index], 16).unwrap();
                fields[index] = format!("{:08x}", recorded ^ 1);
                let corrupt = text.replace(armed.trim_end(), &fields.join(" "));
                let error = read(&corrupt).unwrap_err();
                assert!(error.contains("Timer::start"), "{error}");
                fields[index] = format!("{recorded:08x}");
            }
        }
    }

    #[test]
    fn rejects_incomplete_or_malformed_prologues() {
        let text = trace();
        for malformed in [
            text.replace(REGISTER, ""),
            text.replace(FIRST_RAND, ""),
            text.replace(FIRST_RAND, &FIRST_RAND.repeat(2)),
            text.replace(FIRST_ARMED, "").replace(SECOND_ARMED, ""),
            text.replace("ARMED 00000000", "ARMED 00000001"),
            text.replace("REGISTER 00000000", "REGISTER 00000001"),
            text.replace("REGISTER ", "REGISTER  "),
            text.replace("0b209ca0", "0b209cag"),
            text.replace("INITIAL_RNG", "SEED"),
            format!("{text}\n"),
            format!("{text}TICK 00000001\n"),
        ] {
            assert!(read(&malformed).is_err(), "{malformed}");
        }
    }
}
