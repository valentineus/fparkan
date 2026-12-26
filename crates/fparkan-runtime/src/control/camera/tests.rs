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
