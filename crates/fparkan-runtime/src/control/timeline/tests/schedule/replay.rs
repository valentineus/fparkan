//! Replays the captured physical slots on the loaded AutoDemo owner.

use super::*;
use crate::control::pose_support::activation_devices::tests::live::{check_names, Trace};
use crate::{
    control::timeline::owner_mesh::{
        startup::{ComponentPrefix, SceneAssembly, Tag9Receiver},
        OwnerMesh,
    },
    create, load_gameplay_mission, load_gameplay_mission_with_scene, EngineServices, MissionAssets,
    MissionMode, MissionObjectDraft, MissionRequest, MissionStartupInput, ObjectHandle,
    OriginalObjectId,
};
use fparkan_vfs::DirectoryVfs;
use fparkan_x87::control::timeline::{
    sample_all_2dc50, schedule_2d260, TimelineBinding, TimelineClock, TimelineTrack,
};
use std::{collections::HashMap, sync::Arc};

#[derive(Debug)]
struct Row {
    track: TimelineTrack,
    binding: TimelineBinding,
    points: [u32; 2],
}

#[derive(Debug)]
struct Device {
    slot: usize,
    address: u32,
    vtable: u32,
    vtable_rva: u32,
    tag: u32,
    mode: u32,
    flags: u32,
    mesh: u32,
    state: TimelineScheduleState,
    turret: Option<([u32; 3], u32, usize)>,
    weapon: Option<(u32, u32)>,
    rows: Vec<Row>,
}

#[derive(Debug)]
struct Stage {
    owner: u32,
    table: u32,
    thread: u32,
    now: u32,
    start: u32,
    end: u32,
    number: u32,
    count: usize,
    publish: u32,
    outstanding: u32,
    devices: Vec<Device>,
}

fn parse(text: &str) -> Vec<[Stage; 2]> {
    let mut stages: Vec<Stage> = Vec::new();
    let mut current = None;
    let mut first_owner = None;
    let mut times = Vec::new();
    let mut control_base = None;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(kind) = words.next().filter(|s| s.starts_with("SCHEDULE_")) else {
            continue;
        };
        let number =
            (kind == "SCHEDULE_OWNER").then(|| words.next().unwrap().parse::<u32>().unwrap());
        let fields: HashMap<_, _> = words.filter_map(|s| s.split_once('=')).collect();
        let field = |name| {
            *fields
                .get(name)
                .unwrap_or_else(|| panic!("missing {name} in {line:?}"))
        };
        let hex = |name| u32::from_str_radix(field(name), 16).unwrap();
        let dec = |name| field(name).parse::<usize>().unwrap();
        if kind == "SCHEDULE_IMAGE" {
            control_base = Some(hex("control"));
            continue;
        }
        if let Some(number) = number {
            current = None;
            let owner = hex("owner");
            let now = hex("now");
            if number == 1 && first_owner.is_none() {
                first_owner = Some(owner);
            }
            if Some(owner) != first_owner || number > 2 {
                continue;
            }
            if !times.contains(&now) {
                if times.len() == 2 {
                    break;
                }
                times.push(now);
            }
            current = Some(stages.len());
            stages.push(Stage {
                owner,
                table: hex("table"),
                thread: hex("tid"),
                now,
                start: hex("d8"),
                end: hex("dc"),
                number,
                count: dec("count"),
                publish: hex("d4"),
                outstanding: hex("d0"),
                devices: Vec::new(),
            });
            continue;
        }
        let Some(at) = current else {
            continue;
        };
        let stage = &mut stages[at];
        match kind {
            "SCHEDULE_DEVICE" => stage.devices.push(Device {
                slot: dec("i"),
                address: hex("ptr"),
                vtable: hex("vtbl"),
                vtable_rva: hex("vtbl").checked_sub(control_base.unwrap()).unwrap(),
                tag: dec("tag") as u32,
                mode: hex("mode"),
                flags: hex("flags"),
                mesh: hex("mesh"),
                state: TimelineScheduleState {
                    clock: TimelineClock {
                        start_ms: hex("start"),
                        end_ms: hex("end"),
                        inverse_ms: hex("inverse"),
                    },
                    ready: hex("ready").try_into().unwrap(),
                },
                turret: None,
                weapon: None,
                rows: Vec::new(),
            }),
            "SCHEDULE_TURRET" => {
                let raw: Vec<_> = field("input")
                    .split('/')
                    .map(|word| u32::from_str_radix(word, 16).unwrap())
                    .collect();
                stage.devices.last_mut().unwrap().turret =
                    Some((raw.try_into().unwrap(), hex("correction"), dec("aux")));
            }
            "SCHEDULE_WEAPON" => {
                stage.devices.last_mut().unwrap().weapon =
                    Some((dec("state") as u32, hex("progress")));
            }
            "SCHEDULE_ROW" => {
                let rows = &mut stage.devices.last_mut().unwrap().rows;
                assert_eq!(dec("i"), rows.len());
                rows.push(Row {
                    track: TimelineTrack {
                        binding: dec("binding") as u32,
                        current: hex("current"),
                        previous: hex("prev"),
                        target: hex("target"),
                        wrap: hex("wrap") as u8,
                    },
                    binding: TimelineBinding {
                        node: 0,
                        binding_flags: 0,
                        authored_flags: 0,
                        initial: 0,
                        rate: 0,
                    },
                    points: [0; 2],
                });
            }
            "SCHEDULE_BINDING" => {
                let row = stage.devices.last_mut().unwrap().rows.last_mut().unwrap();
                row.binding = TimelineBinding {
                    node: dec("node") as u32,
                    binding_flags: hex("flags"),
                    authored_flags: hex("authored"),
                    initial: hex("init"),
                    rate: hex("rate"),
                };
                let (a, b) = fields["cpt"].split_once('/').unwrap();
                row.points = [a, b].map(|s| u32::from_str_radix(s, 16).unwrap());
            }
            _ => {}
        }
    }
    assert_eq!(times.len(), 2);
    assert_eq!(stages.len(), 4);
    let mut iter = stages.into_iter();
    let pairs: [[Stage; 2]; 2] = std::array::from_fn(|_| {
        let pair = [iter.next().unwrap(), iter.next().unwrap()];
        assert_eq!((pair[0].number, pair[1].number), (1, 2));
        assert_eq!((pair[0].owner, pair[0].now), (pair[1].owner, pair[1].now));
        assert_eq!(
            (pair[0].table, pair[0].thread),
            (pair[1].table, pair[1].thread)
        );
        assert_eq!(pair[0].count, pair[1].count);
        assert_eq!(
            pair[0].devices.iter().map(|d| d.slot).collect::<Vec<_>>(),
            pair[1].devices.iter().map(|d| d.slot).collect::<Vec<_>>()
        );
        pair
    });
    pairs.into_iter().collect()
}

fn matches_owner(table: &crate::MissionControlDeviceTableState, stage: &Stage) -> bool {
    let crate::MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        return false;
    };
    matches_owner_parts(&table.timeline, devices, stage)
}

struct MeshAssembly<'a> {
    id: OriginalObjectId,
    trace: Trace<'a>,
    tag9_flags: Option<u32>,
}

impl Tag9Receiver for MeshAssembly<'_> {
    fn refresh_tag9(
        &mut self,
        effects: &mut fparkan_x87::control::pose::activation_devices::tag9::Tag9EffectAttachment<
            u32,
        >,
    ) -> Result<(), u32> {
        let second = self.trace.take("second");
        check_names(&effects.names, &second);
        self.trace.refresh_tag9(effects)?;
        let after = self.trace.take("after");
        assert_eq!(effects.manager, Some(after[0]));
        assert_eq!(effects.instance_ids, after[2..5]);
        check_names(&effects.names, &after[6..]);
        assert!(self.tag9_flags.replace(after[1]).is_none());
        Ok(())
    }
}

impl SceneAssembly for MeshAssembly<'_> {
    fn begin_owner(
        &mut self,
        _: usize,
        _: ObjectHandle,
        draft: &MissionObjectDraft,
        _: &crate::TerrainWorld,
        _: &MissionAssets,
    ) -> bool {
        draft.original_id == Some(self.id)
    }

    fn exto_added(
        &mut self,
        _: &mut OwnerMesh,
        _: &MissionAssets,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<(), MshError> {
        // Only the node allocation is needed for this sample projection.
        Ok(())
    }

    fn devices_ready(
        &mut self,
        mesh: &mut OwnerMesh,
        component: u32,
        prefix: ComponentPrefix<'_>,
    ) -> Result<(), MshError> {
        if component == 0 {
            // Only the recorded tag-9 projection of four earlier +0x2dc20
            // calls is replayed here. Other devices are outside this capture.
            let device = prefix
                .devices
                .iter_mut()
                .find(|d| d.factory_tag == 9)
                .unwrap();
            let initial = self.trace.take("initial");
            let constructed =
                crate::control::pose_support::activation_devices::new_tag9_attachment_25460();
            assert_eq!(constructed.effects.instance_ids, initial[..3]);
            check_names(&constructed.effects.names, &initial[4..]);
            let first = self.trace.take("first");
            assert_eq!(device.descriptor.fixed_words[27..43], first);
            let attachment = device.class9_effect_attachment.as_deref_mut().unwrap();
            assert_eq!(attachment.effects.instance_ids, initial[..3]);
            assert_eq!(attachment.effects.manager, None);
            check_names(&attachment.effects.names, &first);
            for _ in 0..4 {
                self.trace
                    .refresh_tag9(&mut attachment.effects)
                    .map_err(|rva| {
                        MshError::InvalidGeometry(format!("Control.dll +{rva:#x}: tag-9 replay"))
                    })?;
            }
            let before = self.trace.take("before");
            assert_eq!(attachment.effects.instance_ids, before[..3]);
            check_names(&attachment.effects.names, &before[4..]);
            prefix
                .timeline
                .setup_mesh_9950(
                    prefix.devices,
                    prefix.controls,
                    mesh.pose.view(),
                    prefix.stack,
                )
                .map_err(|e| MshError::InvalidGeometry(format!("Control.dll +0x9950: {e:?}")))?;
        }
        Ok(())
    }
}

#[test]
#[ignore = "requires GOG AutoDemo and the saved native control schedule capture"]
fn autodemo_two_ticks_stop_at_the_real_update_receiver() {
    let path = std::env::var_os("FPARKAN_CONTROL_SCHEDULE_CAPTURE").expect("native capture");
    let captures = parse(&std::fs::read_to_string(path).unwrap());
    let first = &captures[0][0];
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("licensed GOG root");
    let create_engine = || create(EngineServices::new(Arc::new(DirectoryVfs::new(&root)))).unwrap();
    let request = || MissionRequest {
        key: "MISSIONS/Autodemo.00/data.tma".into(),
        mode: MissionMode::AutoDemo,
    };
    let input = || MissionStartupInput {
        queue_time_ms: 0,
        research_creation_gate: false,
    };
    let mut engine = create_engine();
    load_gameplay_mission(&mut engine, request(), input(), None).unwrap();
    let tables = &engine.loaded.as_ref().unwrap().control_device_tables;
    let matches: Vec<_> = tables
        .iter()
        .filter(|table| matches_owner(table, first))
        .collect();
    assert_eq!(
        matches.len(),
        1,
        "native owner must map to one physical table"
    );
    let id = matches[0].original_id.unwrap();
    drop(engine);
    let mut engine = create_engine();
    let tag9_input = std::fs::read_to_string(
        std::env::var_os("FPARKAN_CONTROL_TAG9_REPLAY").expect("native tag-9 capture"),
    )
    .unwrap();
    let mut assembly = MeshAssembly {
        id,
        trace: Trace::new(&tag9_input),
        tag9_flags: None,
    };
    load_gameplay_mission_with_scene(
        &mut engine,
        request(),
        input(),
        None,
        &[],
        Some(&mut assembly),
    )
    .unwrap();
    let mission = engine.loaded.as_mut().unwrap();
    let object = mission
        .control_device_tables
        .iter()
        .position(|t| t.original_id == Some(id))
        .unwrap();
    let controls = &mission.mission_assets.object_component_controls[object];
    let table = mission
        .control_device_tables
        .iter_mut()
        .find(|t| t.original_id == Some(id))
        .unwrap();
    assert!(
        matches_owner(table, first),
        "owner {id:?}, status {:?}, mismatch {}",
        std::mem::discriminant(&table.status),
        match &table.status {
            crate::MissionControlDeviceTableStatus::Available(devices) => {
                owner_mismatch(&table.timeline, devices, first).unwrap_or_else(|| "none".into())
            }
            crate::MissionControlDeviceTableStatus::Unavailable(reason) => {
                format!("device table unavailable {reason:?}")
            }
        }
    );
    let turret_slot = first.devices[0].slot;
    // Control.dll's CRT initializer writes the three axis globals.
    let mut axes = [0; 3];
    crate::control::device_mode::turret::children::initialize_turret_axes_293f0(&mut axes);
    let mut binding_stack = X87Stack::EMPTY;
    crate::control::device_mode::target::bind_table_turret_27170(
        table,
        turret_slot as u32,
        axes,
        &mut binding_stack,
    )
    .unwrap();
    let mesh = &mut mission
        .control_meshes
        .get_mut(&table.handle)
        .unwrap()
        .as_mut()
        .unwrap()
        .mesh
        .pose;
    let crate::MissionControlDeviceTableStatus::Available(devices) = &mut table.status else {
        panic!("physical device table unavailable");
    };
    let tag9 = devices.iter().find(|d| d.factory_tag == 9).unwrap();
    assert_eq!(
        tag9.class9_effect_attachment.as_ref().unwrap().flags,
        assembly
            .tag9_flags
            .expect("recorded tag-9 INTO was not called")
    );
    assembly.trace.check_complete();
    for [before, after] in &captures {
        assert_eq!(before.outstanding, 100);
        assert_eq!(before.publish, 0);
        assert!(matches_owner_parts(&table.timeline, devices, before));
        let slots: Vec<_> = before.devices.iter().map(|d| d.slot).collect();
        for (source, expected) in before.devices.iter().zip(&after.devices) {
            assert_eq!(
                (
                    source.slot,
                    source.address,
                    source.vtable,
                    source.vtable_rva
                ),
                (
                    expected.slot,
                    expected.address,
                    expected.vtable,
                    expected.vtable_rva
                )
            );
            let device = &mut devices[source.slot];
            device.timeline_schedule = source.state;
            device.native_word_50_bits = Some(source.mode);
            if let Some((raw, offset, _)) = source.turret {
                let Some(crate::control::device_mode::DeviceModeFields::Turret(fields)) =
                    device.device_mode_fields.as_mut()
                else {
                    panic!("missing physical turret at slot {}", source.slot);
                };
                fields.raw = raw;
                fields.sample_offset = offset;
                fields.flags = source.flags;
            }
            if let Some((mode, indicator)) = source.weapon {
                let Some(crate::control::device_mode::DeviceModeFields::Weapon(fields)) =
                    device.device_mode_fields.as_mut()
                else {
                    panic!("missing physical weapon fields at slot {}", source.slot);
                };
                fields.activation_state = mode;
                fields.step_word = indicator;
            }
            for (track, row) in device.timeline_tracks.iter_mut().zip(&source.rows) {
                assert_eq!(track.binding, row.track.binding);
                *track = row.track;
            }
        }
        if before.now == first.now {
            phase::check(
                &table.timeline,
                devices,
                controls,
                before.devices[0].slot,
                before.now,
            );
        }
        let mut owner = TimelineScheduleOwner {
            timeline: &table.timeline,
            devices,
            slots: Some(&slots),
            publish: before.publish,
            mesh: Some(mesh),
            steps: Vec::new(),
            calls: Vec::new(),
        };
        // Each tick starts at its own recorded checkpoint. The capture does
        // not include x87 state or the unrecorded physical slots.
        let mut stack = X87Stack::EMPTY;
        let result = sample_all_2dc50(&mut owner, before.now, &mut stack);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            owner.steps,
            [
                Step::Sample(6),
                Step::Finish(6),
                Step::Sample(8),
                Step::Finish(8),
                Step::Sample(10),
                Step::Finish(10),
                Step::Sample(11),
                Step::Finish(11)
            ]
        );
        for expected in &after.devices {
            let device = &owner.devices[expected.slot];
            assert_eq!(device.timeline_schedule, expected.state);
            assert_eq!(
                device.timeline_tracks,
                expected.rows.iter().map(|r| r.track).collect::<Vec<_>>()
            );
            if let Some((mode, indicator)) = expected.weapon {
                let Some(crate::control::device_mode::DeviceModeFields::Weapon(fields)) =
                    device.device_mode_fields.as_ref()
                else {
                    panic!("missing physical weapon fields at slot {}", expected.slot);
                };
                assert_eq!(
                    (fields.activation_state, fields.step_word),
                    (mode, indicator)
                );
            }
        }
        // The native +2d260 entry is a separate recorded checkpoint.
        for source in &after.devices {
            let device = &mut owner.devices[source.slot];
            device.timeline_schedule = source.state;
            device.native_word_50_bits = Some(source.mode);
            if let Some((raw, offset, _)) = source.turret {
                let Some(crate::control::device_mode::DeviceModeFields::Turret(fields)) =
                    device.device_mode_fields.as_mut()
                else {
                    panic!("missing physical turret at slot {}", source.slot);
                };
                fields.raw = raw;
                fields.sample_offset = offset;
                fields.flags = source.flags;
            }
            for (track, row) in device.timeline_tracks.iter_mut().zip(&source.rows) {
                *track = row.track;
            }
        }
        owner.steps.clear();
        let mut stack = X87Stack::EMPTY;
        let result = schedule_2d260(&mut owner, after.now, &mut stack);
        assert!(
            matches!(
                result,
                Err(
                    fparkan_x87::control::timeline::TimelineScheduleError::Callback(
                        Error::Receiver(ReceiverError::Missing { rva: 0x27470, .. })
                    )
                )
            ),
            "{result:?}"
        );
        let mut delta_stack = X87Stack::EMPTY;
        delta_stack.fld_m32(after.now);
        delta_stack.fsub_m32(after.devices[0].state.clock.start_ms);
        let delta = delta_stack.fstp_m32();
        assert_eq!(
            owner.steps,
            [Step::Sample(slots[0]), Step::Update(slots[0], delta)]
        );
        let turret = &after.devices[0];
        assert_eq!(
            (turret.slot, turret.mode, turret.flags),
            (6, 0x400, 0x90000)
        );
        assert_ne!(turret.mesh, 0);
        assert!(after
            .devices
            .iter()
            .all(|device| device.mesh == turret.mesh));
        assert_eq!(turret.turret.unwrap().2, 2);
        let device = &owner.devices[turret.slot];
        assert_eq!(device.native_word_50_bits, Some(turret.mode));
        let Some(crate::control::device_mode::DeviceModeFields::Turret(fields)) =
            device.device_mode_fields.as_ref()
        else {
            panic!("missing physical turret at update");
        };
        let (raw, offset, _) = turret.turret.unwrap();
        assert_eq!(
            (fields.raw, fields.flags, fields.sample_offset),
            (raw, turret.flags, offset)
        );
        assert_eq!(
            device.timeline_schedule.clock,
            TimelineClock {
                start_ms: after.now,
                end_ms: after.now,
                inverse_ms: turret.state.clock.inverse_ms,
            }
        );
        assert_eq!(device.timeline_schedule.ready, turret.state.ready);
        assert_eq!(
            device.timeline_tracks,
            turret.rows.iter().map(|row| row.track).collect::<Vec<_>>()
        );
        // The remaining +0x94/+0x98, +0xa8, +0xb0/+0xb4, +0xb8..+0xc0,
        // +0xe4/+0xec/+0xf0 and the live receivers were not captured.
        assert_ne!((after.start, after.end), (0, 0));
        if after.now == 0x4de5_cf0c {
            assert_eq!(delta, 0x4340_0000);
            assert_eq!((after.start, after.end), (0x4de5_cf0b, 0x4de5_cf0e));
        }
        if before.now == captures.last().unwrap()[0].now {
            // The captured schedule has no incoming x87 stack. This last
            // partial update uses the synthetic stack of the replay above.
            gravity::check(
                &table.timeline,
                &mut owner.devices[turret.slot],
                controls,
                after.start,
                after.end,
                delta,
                &mut stack,
            );
        }
    }
}

mod gravity;
mod phase;

fn matches_owner_parts(
    timeline: &OwnerTimeline,
    devices: &[EffectiveControlDevice],
    stage: &Stage,
) -> bool {
    let Ok(bindings) = timeline.bindings() else {
        return false;
    };
    devices.len() == stage.count
        && stage.devices.iter().all(|source| {
            let Some(device) = devices.get(source.slot) else {
                return false;
            };
            let factory = match source.vtable_rva {
                0x3caf8 => 1,
                0x3c720 => 4,
                0x3cbd8 => 2,
                _ => return false,
            };
            device.factory_tag == factory
                && device.descriptor.tag == source.tag
                && device.timeline_tracks.len() == source.rows.len()
                && device
                    .timeline_tracks
                    .iter()
                    .zip(&source.rows)
                    .all(|(track, row)| {
                        track.binding == row.track.binding
                            && bindings.get(track.binding as usize) == Some(&row.binding)
                            && timeline
                                .source(track.binding)
                                .is_some_and(|s| s.points == row.points)
                    })
        })
}

fn owner_mismatch(
    timeline: &OwnerTimeline,
    devices: &[EffectiveControlDevice],
    stage: &Stage,
) -> Option<String> {
    let bindings = match timeline.bindings() {
        Ok(bindings) => bindings,
        Err(error) => return Some(format!("bindings {error:?}")),
    };
    if devices.len() != stage.count {
        return Some(format!("count {} expected {}", devices.len(), stage.count));
    }
    for source in &stage.devices {
        let Some(device) = devices.get(source.slot) else {
            return Some(format!("slot {} missing", source.slot));
        };
        let factory = match source.vtable_rva {
            0x3caf8 => 1,
            0x3c720 => 4,
            0x3cbd8 => 2,
            rva => return Some(format!("slot {} vtable {rva:#x}", source.slot)),
        };
        if (device.factory_tag, device.descriptor.tag) != (factory, source.tag) {
            return Some(format!(
                "slot {} factory/tag {}/{} expected {factory}/{}",
                source.slot, device.factory_tag, device.descriptor.tag, source.tag
            ));
        }
        if device.timeline_tracks.len() != source.rows.len() {
            return Some(format!(
                "slot {} rows {} expected {}",
                source.slot,
                device.timeline_tracks.len(),
                source.rows.len()
            ));
        }
        for (index, (track, row)) in device.timeline_tracks.iter().zip(&source.rows).enumerate() {
            let binding = bindings.get(track.binding as usize);
            let points = timeline.source(track.binding).map(|s| s.points);
            if track.binding != row.track.binding
                || binding != Some(&row.binding)
                || points != Some(row.points)
            {
                return Some(format!("slot {} row {index}: binding index {} expected {}, fields {binding:?} expected {:?}, points {points:?} expected {:?}", source.slot, track.binding, row.track.binding, row.binding, row.points));
            }
        }
    }
    None
}
