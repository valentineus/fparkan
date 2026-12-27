use super::*;
use crate::tests::{synthetic_component_control, synthetic_control_record};
use fparkan_assets::{
    PreparedControlEffectSection, PreparedControlPointList, PreparedControlTimelineRow,
};

fn component() -> PreparedComponentControl {
    let mut camera = synthetic_control_record(4, 37, 0, Some(0x200));
    camera.values = vec![1];
    let mut control = synthetic_component_control(
        7,
        vec![synthetic_control_record(1, 0, 0, None), camera],
        PreparedControlEffectSection::Absent,
    );
    control.model_node_count = 12;
    let row = |row_index, a, b| PreparedControlTimelineRow {
        row_index,
        node_index: 0,
        frame_a: 0.0,
        frame_b: 0.0,
        initial_blend: 0.0,
        raw_parameters: [a, b, u32::MAX, u32::MAX],
        flags: 0,
    };
    control.timeline_rows = vec![row(0, 0, 1), row(1, 2, 3)];
    control.point_list = Some(PreparedControlPointList {
        source: control.source.clone(),
        points: [1, 3, 11, 8]
            .map(|node| PreparedControlPoint {
                raw_flags: 0,
                raw_signed_field_04: node,
                raw_signed_field_08: node,
                position: [-0.0, node as f32, 0.0],
                direction: [0.0, 1.0, 0.0],
                name: [0; 32],
            })
            .to_vec(),
    });
    control
}

#[test]
fn pair_uses_the_record_row_and_two_separate_points() {
    let control = component();
    let (device, [origin, axis]) = authored_camera_binding(&control).unwrap();
    assert_eq!(device.fixed_words[1], 37);
    assert_eq!(origin.raw_signed_field_04, 11);
    assert_eq!(origin.position[0].to_bits(), 0x8000_0000);
    assert_eq!(axis.raw_signed_field_04, 8);
    let mut replacement = device.clone();
    replacement.values[0] = 0;
    let selected = points(&control, &replacement).unwrap();
    assert_eq!(selected.map(|p| p.raw_signed_field_04), [1, 3]);
}

#[test]
fn missing_bindings_and_invalid_axis_do_not_reuse_the_origin() {
    let mut control = component();
    control.typed_records[1].values.clear();
    assert!(authored_camera_binding(&control).is_none());
    control.typed_records[1].values = vec![2];
    assert!(authored_camera_binding(&control).is_none());
    control.typed_records[1].values = vec![1];
    control.timeline_rows[1].raw_parameters[1] = u32::MAX;
    assert!(authored_camera_binding(&control).is_none());
    control.timeline_rows[1].raw_parameters[1] = 3;
    for node in [-1, 12] {
        control.point_list.as_mut().unwrap().points[3].raw_signed_field_04 = node;
        assert!(authored_camera_binding(&control).is_none());
    }
}

#[test]
fn into_does_not_retarget_the_existing_camera_track() {
    use crate::control::timeline::{isolated_reader, OwnerTimeline};
    use crate::tests::synthetic_control_device_table_with_providers;
    use crate::{
        append_effective_control_device, apply_effective_control_override,
        MissionControlNodeProviderTableStatus,
    };
    let mut source = component();
    let mut next = source.clone();
    next.typed_records[1].values[0] = 0;
    let mut timeline = OwnerTimeline::default();
    let mut stack = fparkan_x87::X87Stack::EMPTY;
    let mut reader = isolated_reader(&mut stack);
    let mut devices = Vec::new();
    reader.base = timeline.append_component_8b10(0, 0, 0, Some(0), &source);
    append_effective_control_device(
        &mut devices,
        0,
        37,
        0,
        1,
        &source,
        &source.typed_records[1],
        &mut reader,
    )
    .unwrap();
    timeline.finish_component_8b10(reader.base, 0, &mut devices, reader.stack);
    reader.base = timeline.append_component_8b10(1, 3, u32::MAX, None, &next);
    apply_effective_control_override(
        &mut devices[0],
        None,
        &next.typed_records[1],
        1,
        1,
        &next,
        &mut reader,
    )
    .unwrap();
    timeline.finish_component_8b10(reader.base, 1, &mut devices, reader.stack);
    // The obsolete path looked at the replacement's values in the first component.
    assert_eq!(
        points(&source, &devices[0].descriptor)
            .unwrap()
            .map(|p| p.raw_signed_field_04),
        [1, 3]
    );
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(devices),
        MissionControlNodeProviderTableStatus::Available(Vec::new()),
    );
    table.timeline = timeline;
    let components = [Some(source.clone()), Some(next)];
    let binding = resolve_camera(&table, &components).unwrap();
    assert_eq!(binding.binding_index, 1);
    assert_eq!(binding.point_indices, [2, 3]);
    assert_eq!(binding.nodes, [11, 8]);
    assert_eq!(binding.component_indices, [0, 0]);
    assert_eq!(binding.mesh_points()[0].position[0], 0x8000_0000);
    assert_eq!(binding.device.timeline_tracks[1].binding, 0);
    source.point_list.as_mut().unwrap().points[3].raw_signed_field_04 = -1;
    assert!(resolve_camera(&table, &[Some(source), None]).is_none());
}

#[test]
#[ignore = "requires GOG AutoDemo, control_device_tracks and control_camera_live.py --bindings"]
fn assembled_cameras_match_autodemo_publication_inputs() {
    use crate::{
        create, load_mission_with_init_stubs, EngineServices, MissionMode, MissionRequest,
        MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use std::{collections::BTreeMap, sync::Arc};
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    let input = std::fs::read_to_string(
        std::env::var_os("FPARKAN_CAMERA_BINDINGS").expect("camera binding replay"),
    )
    .unwrap();
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_mission_with_init_stubs(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
    )
    .unwrap();
    let mission = engine.loaded.as_ref().unwrap();
    let mut native = BTreeMap::new();
    for (seq, line) in input.lines().enumerate() {
        let words: Vec<_> = line
            .split_ascii_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        assert_eq!(words.len(), 22);
        assert_eq!(words[0] as usize, seq);
        let identity = (words[1], words[2], words[3]);
        if let Some(prior) = native.insert(identity, words[4..].to_vec()) {
            assert_eq!(prior, words[4..], "changed binding in publication {seq}");
        }
    }
    assert_eq!(input.lines().count(), 36);
    assert_eq!(native.len(), 6);
    // The capture has no object IDs. Two owners have indistinguishable
    // authored data. Keep their multiplicity without guessing their order.
    let mut expected: Vec<_> = native.into_values().collect();
    let mut actual = Vec::new();
    for table in &mission.control_device_tables {
        let Some(id) = table.original_id else {
            continue;
        };
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            continue;
        };
        let object = id.0 as usize;
        table
            .timeline
            .bindings()
            .unwrap_or_else(|e| panic!("0x219b0 object {object} {e:?}"));
        if !devices.iter().any(|d| d.descriptor.tag == 4) {
            continue;
        }
        let camera = first_camera(mission, object, table.handle).expect("installed camera");
        table
            .timeline
            .check_loaded_links(&mission.mission_assets.object_component_controls[object]);
        let mut signature = Vec::new();
        for (i, point) in camera.mesh_points().iter().enumerate() {
            let index = camera.point_indices[i];
            let link = table.timeline.points()[index as usize];
            signature.extend([index, link.component_id, point.node]);
            signature.extend(point.position);
            signature.extend(point.direction);
        }
        actual.push(signature);
        if object == 0 {
            let bindings = table.timeline.bindings().unwrap();
            assert_eq!(bindings.len(), 18);
            assert_eq!(camera.binding_index, 1);
            assert_eq!(bindings[1].binding_flags, 4);
            assert_eq!(bindings[3].node, 24);
            assert_eq!(bindings[3].initial, 0x3de3_8e39);
        }
    }
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

mod physical_points;
mod physics_devices;
