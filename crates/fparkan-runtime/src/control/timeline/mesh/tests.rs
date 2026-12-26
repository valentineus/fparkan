use super::*;
use crate::tests::{
    synthetic_component_control, synthetic_effective_control_device, synthetic_model_asset,
};
use fparkan_assets::{PreparedControlEffectSection, PreparedControlTimelineRow};
use fparkan_msh::animesh_pose::assembly::OwnedPoseMesh;
use fparkan_x87::control::timeline::TimelineError;

mod live;

fn component() -> PreparedComponentControl {
    let mut control =
        synthetic_component_control(0, Vec::new(), PreparedControlEffectSection::Absent);
    control.timeline_rows.push(PreparedControlTimelineRow {
        row_index: 0,
        node_index: 1,
        frame_a: 2.0,
        frame_b: 6.0,
        initial_blend: 1.25,
        raw_parameters: [u32::MAX, u32::MAX, 0x3f000000, 0],
        flags: 1,
    });
    control
}

fn setup() -> (OwnerTimeline, OwnedPoseMesh, EffectiveControlDevice) {
    let mut timeline = OwnerTimeline::default();
    timeline.append_component_8b10(0, 0, 0, Some(0), &component());
    let mut mesh = OwnedPoseMesh::new();
    let mut nodes = [[0; 38]; 2];
    nodes[0][2..4].copy_from_slice(&u16::MAX.to_le_bytes());
    mesh.append_pose_0a460(&synthetic_model_asset(&nodes), 0, 0, None)
        .unwrap();
    let mut device = synthetic_effective_control_device(1, 1, 0, None, None);
    device.timeline_tracks.push(super::super::new_track(0));
    (timeline, mesh, device)
}

#[test]
fn setup_uses_the_bound_row_and_updates_the_same_physical_tracks() {
    let (mut timeline, mut mesh, device) = setup();
    let mut devices = [device];
    let mut stack = X87Stack::EMPTY;
    let mut control = component();
    control.timeline_rows[0].frame_b = -0.0;
    let controls = [Some(control)];
    {
        let view = mesh.view();
        view.caches[1].valid = 1;
        view.interpolation.dirty = 0;
        view.properties[1].flags_upper[0] = 0x10;
    }
    assert_eq!(
        timeline
            .setup_mesh_9950(&mut devices, &controls, mesh.view(), &mut stack)
            .unwrap(),
        1
    );
    let view = mesh.view();
    assert_eq!(view.properties[1].node_flags_54e0(&view.caches[1]), 0x1008);
    assert_eq!(view.properties[1].own_phases, 1);
    assert_eq!((view.interpolation.dirty, view.caches[1].valid), (1, 0));
    assert_eq!(
        view.phases[1].phase_words,
        [[0xbf800000; 2], [0x40000000, 0x80000000]]
    );
    assert_eq!(
        (view.phases[1].alpha, view.phases[1].weight),
        (0x3e800000, 0x3f800000)
    );
    assert_eq!(
        (
            timeline.bindings[0].binding_flags,
            timeline.bindings[0].authored_flags
        ),
        (0x101, 1)
    );
    assert_eq!(view.visible.active(), [0, 1]);
    let track = &mut devices[0].timeline_tracks[0];
    assert_eq!(
        (track.wrap, track.current, track.previous, track.target),
        (1, 0x3fa00000, 0x3fa00000, 0x3fa00000)
    );
    track.previous = 0x80000000;
    timeline
        .setup_mesh_9950(&mut devices, &controls, mesh.view(), &mut stack)
        .unwrap();
    assert_eq!(devices[0].timeline_tracks[0].previous, 0x80000000);
    assert_eq!(stack.tags, 0xffff);
}

#[test]
fn absent_source_stops_after_the_flag_write_before_initializing_tracks() {
    let (mut timeline, mut mesh, device) = setup();
    let mut devices = [device];
    let mut stack = X87Stack::EMPTY;
    assert!(matches!(
        timeline.setup_mesh_9950(&mut devices, &[None], mesh.view(), &mut stack),
        Err(MeshSetupError::MissingEndpoints {
            rva: 0x99a3,
            position: 0
        })
    ));
    let view = mesh.view();
    assert_eq!(view.properties[1].own_phases, 1);
    assert_eq!(view.phases[1].phase_words, [[0; 2]; 2]);
    assert_eq!(devices[0].timeline_tracks[0], super::super::new_track(0));
}

#[test]
fn disabled_binding_still_reads_flags_and_validates_the_ordinal() {
    let (mut timeline, mut mesh, _) = setup();
    let mut stack = X87Stack::EMPTY;
    timeline.bindings[0].binding_flags = 4;
    mesh.view().properties[1].flags_upper[0] = 0x10;
    assert_eq!(
        timeline
            .setup_mesh_9950(&mut [], &[], mesh.view(), &mut stack)
            .unwrap(),
        0
    );
    assert_eq!(timeline.bindings[0].binding_flags, 0x104);
    assert_eq!(mesh.view().properties[1].own_phases, 0);
    timeline.bindings[0].node = 2;
    for (flags, caller, provider) in [(4, 0x9a85, 0x54e0), (0, 0x9990, 0x5500)] {
        timeline.bindings[0].binding_flags = flags;
        assert!(
            matches!(timeline.setup_mesh_9950(&mut [],&[],mesh.view(),&mut stack),
            Err(MeshSetupError::Callback{rva, source: SetupFailure::MissingNode{rva:leaf,node:2}})
                if (rva,leaf)==(caller,provider))
        );
    }
}

#[test]
fn bad_track_stops_in_the_second_device_after_the_first_was_initialized() {
    let (mut timeline, mut mesh, device) = setup();
    let mut devices = [device.clone(), device];
    devices[1].timeline_tracks[0].binding = 10;
    let mut stack = X87Stack::EMPTY;
    let error = timeline
        .setup_mesh_9950(&mut devices, &[Some(component())], mesh.view(), &mut stack)
        .unwrap_err();
    assert!(matches!(
        error,
        MeshSetupError::Callback {
            rva: 0x219b0,
            source: SetupFailure::Tracks(DeviceTimelineError {
                device_index: 1,
                source: TimelineError::MissingBinding {
                    row: 0,
                    binding: 10
                }
            })
        }
    ));
    assert_eq!(devices[0].timeline_tracks[0].current, 0x3fa00000);
    assert_eq!(devices[1].timeline_tracks[0].current, 0xbf800000);
}
