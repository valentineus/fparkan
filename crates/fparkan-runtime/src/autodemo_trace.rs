//! Compares the state at the entrance to the AutoDemo object walk.

mod kind_tests;
mod kinds;
mod read;
mod registry;
mod startup;
mod streams;

use super::{
    create, load_mission_with_init_stubs, loaded_mission_object_drafts, step_headless,
    EngineServices, MissionMode, MissionRequest, MissionStartupInput,
};
use fparkan_vfs::DirectoryVfs;
use fparkan_world::{identity_metadata, registration_sequence, world_snapshot, InputSnapshot};
use read::Tick;
use std::borrow::Cow;
use std::sync::Arc;

// GOG World3D.dll, SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
// Queue reads at RVA 0x6c17, state at RVA 0x6c49, first object selection at RVA 0x6c4e..0x6c6f.
const WALK_ENTRY: &str = "World3D.dll RVA 0x6c49";

// GOG Terrain.dll, SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// LoadLandscape (RVA 0xe860) calls RVA 0xe8a0, which installs this vtable at RVA 0xeadb.
const LANDSCAPE_VTABLE_RVA: u32 = 0x64474;

#[derive(Debug)]
struct RegisteredObject<'a> {
    slot: u32,
    original_id: Option<u32>,
    path: Option<Cow<'a, str>>,
}

#[test]
#[ignore = "requires the licensed GOG corpus and a native AutoDemo trace"]
fn compare_gog_autodemo_trace() {
    let path = std::env::var_os("FPARKAN_AUTODEMO_TRACE").expect("set FPARKAN_AUTODEMO_TRACE");
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("set FPARKAN_GOG_ROOT");
    let trace = std::fs::read_to_string(path).expect("read FPARKAN_AUTODEMO_TRACE");
    let (terrain_base, trace) = header_word(&trace, "TERRAIN_BASE").unwrap();
    assert_ne!(terrain_base, 0, "TERRAIN_BASE must be nonzero");
    let (bases, trace) = kind_bases(trace, terrain_base).unwrap();
    let (prologue, start_clock, trace) = startup_header(trace).unwrap();
    let ticks = read::parse(trace).expect("parse trace body");
    if let Some(calls) = &ticks.last().unwrap().spawns {
        assert!(calls.is_empty(), "unclosed SPAWN interval after last tick");
    }
    let initial = &ticks[0];

    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_mission_with_init_stubs(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: start_clock,
            research_creation_gate: false,
        },
    )
    .unwrap();

    let startup_difference = startup::compare(prologue, start_clock, initial, &engine)
        .expect("verify recorded Behavior timers before the first walk");
    let mut first_clock_difference = None;
    let mut first_count_difference = None;
    let mut first_rng_difference = None;
    let mut first_ai_difference = None;
    let mut first_spawn_difference = None;
    let mut previous_rust_rng = super::INITIAL_BEHAVIOR_RNG_STATE;
    let mut first_object_difference = None;
    let mut first_registry_change = None;
    let mut previous: Option<(&Tick, Vec<fparkan_world::ObjectHandle>)> = None;
    let mut first_unsupported_pair = None;
    let mut first_kind_difference = None;
    let mut first_unsupported_kind = bases.is_none().then(|| {
        "Missing AniMesh and MisLoad bases for kind comparison. Re-export native.log.".to_owned()
    });
    for tick in &ticks {
        let index = tick.index;
        let time = queue_time(tick, initial).unwrap_or_else(|error| panic!("{error}"));
        let low = time as u32;
        if let Some(difference) = clock_difference(tick, time) {
            first_clock_difference.get_or_insert(difference);
        }

        let snapshot = world_snapshot(&engine.world, Vec::new());
        if let Some((before, handles)) = &previous {
            if let Some(change) =
                registry::compare_changes(before, tick, handles, &snapshot.objects)
            {
                first_registry_change.get_or_insert(change);
            }
        }
        let drafts = loaded_mission_object_drafts(&engine).expect("loaded AutoDemo drafts");
        let mut handles = snapshot.objects.clone();
        handles.sort_by_key(|&handle| {
            registration_sequence(&engine.world, handle)
                .expect("live handle")
                .expect("registered object")
        });
        if let Some([animesh, misload]) = bases {
            let tables = super::loaded_mission_control_device_tables(&engine)
                .expect("loaded AutoDemo control tables");
            let classes: Vec<_> = handles
                .iter()
                .map(|&handle| {
                    tables
                        .iter()
                        .find(|table| table.handle == handle)
                        .and_then(|table| table.native_control_class)
                        .map(|class| class.class_id)
                })
                .collect();
            match kinds::compare(tick, terrain_base, animesh, misload, &classes) {
                Ok(None) => {}
                Ok(Some(difference)) => {
                    first_kind_difference.get_or_insert(difference);
                }
                Err(unsupported) => {
                    first_unsupported_kind.get_or_insert(unsupported);
                }
            }
        }
        let registry: Vec<_> = handles
            .iter()
            .map(|&handle| {
                let original_id = identity_metadata(&engine.world, handle)
                    .unwrap()
                    .original_id;
                let path = original_id
                    .and_then(|id| drafts.iter().find(|draft| draft.original_id == Some(id)))
                    .map(|draft| String::from_utf8_lossy(&draft.resource_name_raw));
                RegisteredObject {
                    slot: handle.slot,
                    original_id: original_id.map(|id| id.0),
                    path,
                }
            })
            .collect();
        let first_registered = registry.first();
        let native_count = tick
            .groups
            .iter()
            .flatten()
            .filter(|slot| slot.pointer != 0)
            .count();
        let rust_count = registry.len();
        // GOG Behavior.dll RVA 0x63c1c, SHA-256
        // ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99.
        let rust_rng = engine.behavior_rng_state;
        let [native_rng, terrain_rng] = tick.rng;
        if let Some(native) = tick.ai_rng {
            let rust = engine.ai_rng_state;
            eprintln!("tick {index} ai.dll RVA 0x519d8: RNG GOG={native:08x} FParkan={rust:08x}");
            if native != rust {
                first_ai_difference.get_or_insert_with(|| format!(
                    "tick {index} ai.dll RVA 0x519d8: RNG difference GOG={native:08x} FParkan={rust:08x}"
                ));
            }
        }
        streams::report(
            previous.as_ref().map(|p| p.0),
            tick,
            previous_rust_rng,
            rust_rng,
        );
        previous_rust_rng = rust_rng;
        eprintln!(
            "tick {index} frame {} time {time:016x} queue {low:08x} \
             Behavior RNG GOG={native_rng:08x} FParkan={rust_rng:08x} \
             Terrain RNG GOG={terrain_rng:08x} \
             objects GOG={native_count} FParkan={rust_count} hash={:02x?} registry={registry:?}",
            tick.frame, snapshot.hash.0
        );
        if native_count != rust_count && first_count_difference.is_none() {
            first_count_difference = Some(format!(
                "tick {index} {WALK_ENTRY}: object count GOG={native_count} FParkan={rust_count}"
            ));
        }
        if native_rng != rust_rng && first_rng_difference.is_none() {
            first_rng_difference = Some(format!(
                "tick {index} Behavior.dll RVA 0x63c1c: RNG GOG={native_rng:08x} FParkan={rust_rng:08x}"
            ));
        }
        match compare_first_object(tick, terrain_base, first_registered) {
            Ok(None) => {}
            Ok(Some(difference)) => {
                first_object_difference.get_or_insert(difference);
            }
            Err(unsupported) => {
                first_unsupported_pair.get_or_insert(unsupported);
            }
        }

        previous = Some((tick, snapshot.objects));
        step_headless(&mut engine, tick.input.clone(), low)
            .unwrap_or_else(|error| panic!("tick {index} {WALK_ENTRY}: step failed: {error}"));
        assert_eq!(
            engine.world.input(),
            &tick.input,
            "tick {index} {WALK_ENTRY}: input"
        );
        // CDB detaches at the entrance to the last walk.
        if index < ticks.len() as u32 {
            if let Some(difference) = streams::compare_calls(tick, low, &engine) {
                first_spawn_difference.get_or_insert(difference);
            }
        }
    }

    let findings: Vec<_> = [
        startup_difference,
        first_clock_difference,
        first_count_difference,
        first_rng_difference,
        first_ai_difference,
        first_object_difference,
        first_kind_difference,
        first_unsupported_kind,
        first_registry_change,
        first_spawn_difference,
        first_unsupported_pair,
    ]
    .into_iter()
    .flatten()
    .collect();
    for finding in &findings {
        eprintln!("{finding}");
    }
    assert!(
        findings.is_empty(),
        "AutoDemo comparison failed after {} ticks",
        ticks.len()
    );
}

fn startup_header(trace: &str) -> Result<(&str, u32, &str), String> {
    let at = if trace.starts_with("START_CLOCK ") {
        0
    } else {
        trace.find("\nSTART_CLOCK ").ok_or("missing START_CLOCK")? + 1
    };
    let (prologue, rest) = trace.split_at(at);
    let (clock, body) = header_word(rest, "START_CLOCK")?;
    let has_startup =
        body.starts_with("FPARKAN-AUTODEMO-3 ") || body.starts_with("FPARKAN-AUTODEMO-4 ");
    if has_startup == prologue.is_empty() {
        return Err("startup RNG records required only in versions 3 and 4".to_owned());
    }
    Ok((prologue, clock, body))
}

#[test]
fn startup_records_required_since_v3() {
    let pre = "INITIAL_RNG 00000001 00000001\r\n";
    let old = "START_CLOCK 00000000\nFPARKAN-AUTODEMO-2 00000001\n";
    let new = old.replace("DEMO-2", "DEMO-3");
    assert_eq!(startup_header(old).unwrap().0, "");
    assert!(startup_header(&format!("{pre}{old}")).is_err());
    assert!(startup_header(&new).is_err());
    assert_eq!(startup_header(&format!("{pre}{new}")).unwrap().0, pre);
    let v4 = new.replace("DEMO-3", "DEMO-4");
    assert!(startup_header(&v4).is_err());
    assert_eq!(startup_header(&format!("{pre}{v4}")).unwrap().0, pre);
}

fn kind_bases(trace: &str, terrain: u32) -> Result<(Option<[u32; 2]>, &str), String> {
    if trace.starts_with("START_CLOCK ") {
        return Ok((None, trace));
    }
    let (ani, trace) = header_word(trace, "ANIMESH_BASE")?;
    let (mis, trace) = header_word(trace, "MISLOAD_BASE")?;
    if ani == 0 || mis == 0 || ani == mis || ani == terrain || mis == terrain {
        return Err("expected three distinct nonzero module bases".into());
    }
    Ok((Some([ani, mis]), trace))
}

#[test]
fn kind_header_accepts_only_complete_extensions() {
    let old = "START_CLOCK 05a72bf0\n";
    assert_eq!(kind_bases(old, 1), Ok((None, old)));
    let extended = format!("ANIMESH_BASE 027d0000\r\nMISLOAD_BASE 00f80000\n{old}");
    assert_eq!(
        kind_bases(&extended, 1),
        Ok((Some([0x027d0000, 0x00f80000]), old))
    );
    assert!(kind_bases(&extended, 0x027d0000).is_err());
    for prefix in [
        "ANIMESH_BASE 027d0000\n",
        "MISLOAD_BASE 00f80000\n",
        "ANIMESH_BASE 00000000\nMISLOAD_BASE 00f80000\n",
        "ANIMESH_BASE 027d0000\nMISLOAD_BASE 027d0000\n",
    ] {
        assert!(kind_bases(&format!("{prefix}{old}"), 1).is_err());
    }
}

fn header_word<'a>(trace: &'a str, tag: &str) -> Result<(u32, &'a str), String> {
    let (line, body) = trace
        .split_once('\n')
        .ok_or_else(|| format!("missing {tag} line"))?;
    let line = line.strip_suffix('\r').unwrap_or(line);
    let (_, word) = line
        .split_once(' ')
        .filter(|&(name, word)| {
            name == tag && word.len() == 8 && word.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
        .ok_or_else(|| format!("expected {tag} followed by 8 hex digits"))?;
    let value = u32::from_str_radix(word, 16).map_err(|_| format!("invalid {tag} word"))?;
    Ok((value, body))
}

fn queue_time(tick: &Tick, initial: &Tick) -> Result<u64, String> {
    let index = tick.index;
    let [mode, offset_low, offset_high, paused_low, paused_high, pause_low, pause_high, ..] =
        tick.clock;
    if tick.frame != index {
        return Err(format!(
            "tick {index} {WALK_ENTRY}: unexpected frame {}",
            tick.frame
        ));
    }
    if mode != u32::MAX || [pause_low, pause_high] != [0, 0] {
        return Err(format!(
            "tick {index} {WALK_ENTRY}: unsupported clock mode {mode:08x} or pause start {pause_high:08x}{pause_low:08x}"
        ));
    }
    if tick.clock[1..5] != initial.clock[1..5] {
        return Err(format!(
            "tick {index} {WALK_ENTRY}: clock offset or paused time changed"
        ));
    }

    let offset = (u64::from(offset_high) << 32) | u64::from(offset_low);
    let paused = (u64::from(paused_high) << 32) | u64::from(paused_low);
    Ok(u64::from(tick.sample).wrapping_add(offset.wrapping_sub(paused)))
}

fn clock_difference(tick: &Tick, time: u64) -> Option<String> {
    let [.., low, high, queue] = tick.clock;
    let computed_low = time as u32;
    if low == computed_low && high == (time >> 32) as u32 && queue == computed_low {
        return None;
    }
    Some(format!(
        "tick {} {WALK_ENTRY}: clock GOG={high:08x}{low:08x} queue={queue:08x} \
         computed={time:016x} queue={computed_low:08x}",
        tick.index
    ))
}

fn compare_first_object(
    tick: &Tick,
    terrain_base: u32,
    first_registered: Option<&RegisteredObject<'_>>,
) -> Result<Option<String>, String> {
    let native = tick
        .groups
        .iter()
        .enumerate()
        .flat_map(|(group, slots)| {
            slots
                .iter()
                .enumerate()
                .map(move |(index, slot)| (group, index, slot))
        })
        .find(|(_, _, slot)| slot.pointer != 0);
    let index = tick.index;
    let rust = first_registered.map_or_else(
        || "no registered object".to_owned(),
        |object| {
            format!(
                "slot={} original_id={:08x?} path={:?}",
                object.slot, object.original_id, object.path
            )
        },
    );
    let Some((group, slot_index, slot)) = native else {
        return Ok(first_registered.map(|_| {
            format!("tick {index} {WALK_ENTRY}: GOG has no visited object, FParkan {rust}")
        }));
    };
    let landscape = slot.vtable.checked_sub(terrain_base) == Some(LANDSCAPE_VTABLE_RVA);
    let kind = if landscape {
        "Terrain+0x64474"
    } else {
        "unidentified vtable"
    };
    let pair = format!(
        "GOG group={group} slot={slot_index} packed_id={:08x} flags={:08x} {kind}, FParkan {rust}",
        slot.id, slot.flags
    );
    let unit_root = first_registered
        .and_then(|object| object.path.as_deref())
        .is_some_and(|path| {
            let path = path.as_bytes();
            path.get(..6).is_some_and(|prefix| {
                prefix.eq_ignore_ascii_case(b"UNITS\\") || prefix.eq_ignore_ascii_case(b"UNITS/")
            }) && path
                .get(path.len().saturating_sub(4)..)
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(b".dat"))
        });
    if first_registered.is_none() || (landscape && unit_root) {
        Ok(Some(format!(
            "tick {index} {WALK_ENTRY}: first-object difference, {pair}"
        )))
    } else {
        Err(format!(
            "tick {index} {WALK_ENTRY}: unsupported first-object comparison, {pair}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use read::Slot;

    fn first_tick() -> Tick {
        let mut groups = std::array::from_fn(|_| Vec::new());
        groups[0].push(Slot {
            id: 0x1100_0000,
            flags: 1,
            pointer: 0x1985_0a5c,
            vtable: 0x0278_4474,
        });
        Tick {
            index: 1,
            sample: 0x05a3_6cca,
            frame: 1,
            clock: [u32::MAX, 0, 0, 0, 0, 0, 0, 0x05a3_6cca, 0, 0x05a3_6cca],
            input: InputSnapshot::default(),
            rng: [0x157d_ae77, 0x05a3_6bde],
            ai_rng: None,
            spawns: None,
            groups,
        }
    }

    #[test]
    fn header_accepts_crlf_and_zero_start_clock() {
        let trace = "TERRAIN_BASE 02720000\r\nSTART_CLOCK 00000000\nbody";
        let (base, trace) = header_word(trace, "TERRAIN_BASE").unwrap();
        assert_eq!(base, 0x0272_0000);
        assert_eq!(header_word(trace, "START_CLOCK").unwrap(), (0, "body"));
        assert!(header_word("TERRAIN_BASE  02720000\nbody", "TERRAIN_BASE").is_err());
    }

    #[test]
    fn queue_clock_checks_both_words_and_wraps() {
        let initial = first_tick();
        let time = queue_time(&initial, &initial).unwrap();
        assert_eq!(time, 0x05a3_6cca);
        assert!(clock_difference(&initial, time).is_none());
        let mut tick = first_tick();
        for word in [7, 8, 9] {
            tick.clock[word] ^= 1;
            assert!(clock_difference(&tick, time).is_some());
            tick.clock[word] ^= 1;
        }
        tick.sample = 1;
        tick.clock[1..5].copy_from_slice(&[u32::MAX, 1, 0, 2]);
        assert_eq!(queue_time(&tick, &tick).unwrap(), 0);
        assert!(queue_time(&tick, &initial).unwrap_err().contains("changed"));
        tick.sample = 2;
        tick.clock[1..5].copy_from_slice(&[u32::MAX, u32::MAX - 1, 0, 0]);
        assert_eq!(queue_time(&tick, &tick).unwrap(), 0xffff_ffff_0000_0001);
    }

    #[test]
    fn rejects_unsupported_clock_mode_pause_and_frame() {
        let initial = first_tick();
        let mut tick = first_tick();
        for word in [0, 5, 6] {
            tick.clock[word] ^= 1;
            let error = queue_time(&tick, &initial).unwrap_err();
            assert!(error.contains("tick 1 World3D.dll RVA 0x6c49"), "{error}");
            tick.clock[word] ^= 1;
        }
        tick.frame = 0;
        assert!(queue_time(&tick, &initial)
            .unwrap_err()
            .contains("unexpected frame"));
    }

    #[test]
    fn first_visit_distinguishes_landscape_from_unit_root() {
        let mut tick = first_tick();
        let unit = RegisteredObject {
            slot: 0,
            original_id: Some(0x1100_0000),
            path: Some("Units\\example.DAT".into()),
        };
        let base = 0x0272_0000;
        let difference = compare_first_object(&tick, base, Some(&unit))
            .unwrap()
            .unwrap();
        assert!(
            difference.contains("group=0 slot=0 packed_id=11000000 flags=00000001 Terrain+0x64474")
        );
        assert!(difference.contains("FParkan slot=0 original_id=Some(11000000)"));
        assert!(compare_first_object(&tick, base, None).unwrap().is_some());
        assert!(compare_first_object(&tick, base + 1, Some(&unit))
            .unwrap_err()
            .contains("unsupported first-object comparison"));

        tick.groups[0][0].flags = 0;
        tick.groups[0].insert(
            0,
            Slot {
                id: 0,
                flags: 1,
                pointer: 0,
                vtable: 0,
            },
        );
        let difference = compare_first_object(&tick, base, Some(&unit))
            .unwrap()
            .unwrap();
        assert!(difference.contains("group=0 slot=1 packed_id=11000000 flags=00000000"));
        tick.groups[0].clear();
        assert_eq!(compare_first_object(&tick, base, None).unwrap(), None);
        assert!(compare_first_object(&tick, base, Some(&unit))
            .unwrap()
            .is_some());
    }
}
