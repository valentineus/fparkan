use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct LiveDevice {
    slot: u32,
    addresses: [u32; 3],
    state: TimelineScheduleState,
    rows: Vec<TimelineTrack>,
    tag: u32,
    turret_offset: Option<u32>,
}

struct LiveOwner {
    devices: Vec<LiveDevice>,
    bindings: Vec<TimelineBinding>,
}

impl TimelineScheduleOwner for LiveOwner {
    type Device = usize;
    type Error = TimelineError;

    fn device_count(&self) -> u32 {
        self.devices.len() as u32
    }

    fn device_at(&self, position: u32) -> Option<usize> {
        let index = position as usize;
        self.devices.get(index).map(|_| index)
    }

    fn publish_after_update(&self) -> bool {
        false
    }

    fn device_state(&mut self, index: usize) -> Option<&mut TimelineScheduleState> {
        self.devices.get_mut(index).map(|device| &mut device.state)
    }

    fn sample(
        &mut self,
        index: usize,
        now: u32,
        stack: &mut X87Stack,
    ) -> Result<(), TimelineError> {
        let device = &mut self.devices[index];
        timeline_sample_21a30(
            device.state.clock,
            &self.bindings,
            &mut device.rows,
            now,
            stack,
            |call| match call {
                // For the other tags only the unobserved pose consumes the offset.
                TimelineCall::Offset => device.turret_offset.unwrap_or(ZERO),
                TimelineCall::Pose { weight, .. } => {
                    assert_eq!(weight, ONE);
                    0
                }
                _ => panic!("unexpected callback in captured projection: {call:?}"),
            },
        )
    }

    // The capture records clock and track effects. Only the captured slots
    // participate in the replay, and Update/Finish leave this projection alone.
    fn update(&mut self, _: usize, _: u32, _: &mut X87Stack) -> Result<(), TimelineError> {
        Ok(())
    }

    fn finish(&mut self, _: usize, _: u32, _: &mut X87Stack) -> Result<(), TimelineError> {
        Ok(())
    }
}

#[derive(Debug)]
struct Stage {
    table: u32,
    count: u32,
    d0: u32,
    d4: u32,
    devices: Vec<LiveDevice>,
    row_counts: Vec<usize>,
    bindings: BTreeMap<u32, (TimelineBinding, [u32; 2])>,
}

struct Tick {
    owner: u32,
    now: u32,
    stages: Vec<Stage>,
}

fn parse_capture(trace: &str) -> Vec<Tick> {
    let mut ticks: Vec<Tick> = Vec::new();
    let mut index = BTreeMap::new();
    let mut current = None;
    for line in trace.lines() {
        let mut fields = line.split_whitespace();
        let Some(kind) = fields.next().filter(|word| word.starts_with("SCHEDULE_")) else {
            continue;
        };
        let stage = (kind == "SCHEDULE_OWNER").then(|| fields.next().unwrap());
        let mut values = BTreeMap::new();
        for (field, value) in fields.filter_map(|field| field.split_once('=')) {
            assert!(
                values.insert(field, value).is_none(),
                "duplicate {field} in {line}"
            );
        }
        let hex = |field| u32::from_str_radix(values[field], 16).unwrap();
        let dec = |field| values[field].parse::<u32>().unwrap();
        match kind {
            "SCHEDULE_OWNER" => {
                let (owner, now) = (hex("owner"), hex("now"));
                let at = *index.entry((owner, now)).or_insert_with(|| {
                    let at = ticks.len();
                    ticks.push(Tick {
                        owner,
                        now,
                        stages: Vec::new(),
                    });
                    at
                });
                let stages = &mut ticks[at].stages;
                let stage = stage.unwrap().parse::<usize>().unwrap();
                assert!(
                    stage <= 3 && stage == stages.len() + 1,
                    "stage order in {line}"
                );
                stages.push(Stage {
                    table: hex("table"),
                    count: dec("count"),
                    d0: hex("d0"),
                    d4: hex("d4"),
                    devices: Vec::new(),
                    row_counts: Vec::new(),
                    bindings: BTreeMap::new(),
                });
                current = Some(at);
            }
            "SCHEDULE_DEVICE" => {
                let stage = ticks[current.unwrap()].stages.last_mut().unwrap();
                let slot = dec("i");
                assert!(slot < stage.count);
                assert!(stage
                    .devices
                    .last()
                    .is_none_or(|previous| previous.slot < slot));
                stage.devices.push(LiveDevice {
                    slot,
                    addresses: [hex("ptr"), hex("vtbl"), hex("mesh")],
                    state: TimelineScheduleState {
                        clock: TimelineClock {
                            start_ms: hex("start"),
                            end_ms: hex("end"),
                            inverse_ms: hex("inverse"),
                        },
                        ready: hex("ready").try_into().unwrap(),
                    },
                    rows: Vec::new(),
                    tag: dec("tag"),
                    turret_offset: None,
                });
                stage.row_counts.push(dec("rows") as usize);
            }
            "SCHEDULE_TURRET" | "SCHEDULE_ROW" | "SCHEDULE_BINDING" => {
                let stage = ticks[current.unwrap()].stages.last_mut().unwrap();
                let device = stage.devices.last_mut().unwrap();
                match kind {
                    "SCHEDULE_TURRET" => {
                        assert_eq!(device.tag, 1);
                        assert!(device.turret_offset.replace(hex("correction")).is_none());
                    }
                    "SCHEDULE_ROW" => {
                        assert_eq!(dec("i") as usize, device.rows.len());
                        device.rows.push(TimelineTrack {
                            binding: dec("binding"),
                            current: hex("current"),
                            previous: hex("prev"),
                            target: hex("target"),
                            wrap: hex("wrap").try_into().unwrap(),
                        });
                    }
                    _ => {
                        let row = device.rows.last().unwrap();
                        let (a, b) = values["cpt"].split_once('/').unwrap();
                        let binding = (
                            TimelineBinding {
                                node: dec("node"),
                                binding_flags: hex("flags"),
                                authored_flags: hex("authored"),
                                initial: hex("init"),
                                rate: hex("rate"),
                            },
                            [a, b].map(|word| u32::from_str_radix(word, 16).unwrap()),
                        );
                        assert!(
                            stage.bindings.insert(row.binding, binding).is_none(),
                            "duplicate binding in {line}"
                        );
                    }
                }
            }
            _ => {}
        }
    }
    ticks
}

fn bindings_for(stage: &Stage) -> Vec<TimelineBinding> {
    let empty = TimelineBinding {
        node: 0,
        binding_flags: 0,
        authored_flags: 0,
        initial: 0,
        rate: 0,
    };
    let count = stage
        .bindings
        .last_key_value()
        .map_or(0, |(&key, _)| key as usize + 1);
    let mut bindings = vec![empty; count];
    for (&key, &(binding, _)) in &stage.bindings {
        bindings[key as usize] = binding;
    }
    bindings
}

fn replay(ticks: &[Tick]) -> (usize, usize, usize) {
    let mut owners = BTreeMap::new();
    let mut snapshots = 0;
    let mut rows = 0;
    for tick in ticks {
        let [prepass, entry, exit] = tick.stages.as_slice() else {
            panic!("missing stage")
        };
        let focus = (tick.owner, tick.now);
        assert!(prepass.d0 > 0 && prepass.d4 == 0, "prepass at {focus:08x?}");
        for stage in [entry, exit] {
            assert_eq!(stage.d4, 0, "unexpected extra publication at {focus:08x?}");
            assert_eq!(stage.table, prepass.table, "owner table at {focus:08x?}");
            assert_eq!(
                stage.count, prepass.count,
                "owner device count at {focus:08x?}"
            );
            assert_eq!(stage.bindings, prepass.bindings, "bindings at {focus:08x?}");
        }
        for stage in &tick.stages {
            assert!(!stage.devices.is_empty());
            let mut row_count = 0;
            for (device, count) in stage.devices.iter().zip(&stage.row_counts) {
                assert_eq!(device.turret_offset.is_some(), device.tag == 1);
                assert_eq!(device.rows.len(), *count, "rows at {focus:08x?}");
                for row in &device.rows {
                    assert!(
                        stage.bindings.contains_key(&row.binding),
                        "binding at {focus:08x?}"
                    );
                    row_count += 1;
                }
            }
            assert_eq!(row_count, stage.bindings.len());
        }
        let (owner, stack) = owners.entry(tick.owner).or_insert_with(|| {
            (
                LiveOwner {
                    devices: prepass.devices.clone(),
                    bindings: bindings_for(prepass),
                },
                X87Stack::EMPTY,
            )
        });
        assert_eq!(
            owner.bindings,
            bindings_for(prepass),
            "bindings before prepass at {focus:08x?}"
        );
        assert_eq!(
            owner.devices, prepass.devices,
            "prepass entry at {focus:08x?}"
        );
        sample_all_2dc50(owner, tick.now, stack).unwrap();
        assert_eq!(
            owner.devices, entry.devices,
            "schedule entry at {focus:08x?}"
        );
        schedule_2d260(owner, tick.now, stack).unwrap();
        assert_eq!(owner.devices, exit.devices, "schedule exit at {focus:08x?}");
        assert_eq!(stack.tags, X87Stack::EMPTY.tags);
        assert_eq!(stack.status & 0x3800, 0);
        snapshots += prepass.devices.len();
        rows += prepass.bindings.len();
    }
    (owners.len(), snapshots, rows)
}

#[test]
fn live_schedule_accepts_two_synthetic_ticks() {
    use std::fmt::Write;
    let mut trace = String::new();
    for (prior, now) in [(0x447a_0000, 0x447a_4000), (0x447a_4000, 0x447b_0000)] {
        for (stage, clock) in [(1, prior), (2, prior), (3, now)] {
            writeln!(
                trace,
                "SCHEDULE_OWNER {stage} owner=111 now={now:08x} d0=01 d4=00 count=3 table=220"
            )
            .unwrap();
            writeln!(trace, "SCHEDULE_DEVICE i=1 ptr=330 vtbl=430 mesh=550 tag=1 start={clock:08x} end={clock:08x} inverse=3f800000 ready=01 rows=1").unwrap();
            trace.push_str("SCHEDULE_TURRET correction=00000000\n");
            trace.push_str("SCHEDULE_ROW i=0 binding=2 current=3f000000 prev=3f000000 target=3f000000 wrap=00\n");
            trace.push_str("SCHEDULE_BINDING node=8 cpt=ffffffff/ffffffff flags=00000000 authored=00000000 init=3f000000 rate=3f800000\n");
        }
    }
    let ticks = parse_capture(&trace);
    assert_eq!(ticks.len(), 2);
    assert_eq!(replay(&ticks), (1, 2, 2));
}

#[test]
#[ignore = "requires FPARKAN_CONTROL_SCHEDULE_CAPTURE pointing to the native CDB trace"]
fn live_schedule_matches_capture() {
    let path = std::env::var_os("FPARKAN_CONTROL_SCHEDULE_CAPTURE").expect("native capture path");
    let trace = std::fs::read_to_string(path).expect("UTF-8 CDB capture");
    let ticks = parse_capture(&trace);
    assert_eq!(ticks.len(), 16, "recorded AutoDemo ticks");
    let (owners, snapshots, rows) = replay(&ticks);
    assert_eq!(
        (owners, snapshots, rows),
        (2, 78, 182),
        "recorded AutoDemo coverage"
    );
    eprintln!(
        "Compared {} ticks for {owners} owners, {snapshots} device snapshots and {rows} timeline rows",
        ticks.len()
    );
}
