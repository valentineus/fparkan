use super::*;
use crate::tests::{synthetic_component_control, synthetic_effective_control_device};
use fparkan_assets::{PreparedControlEffectSection, PreparedControlPointList};
use proptest::prelude::*;

fn point(node: u32) -> PreparedControlPoint {
    PreparedControlPoint {
        raw_flags: 0xaaaa_aaaa,
        raw_signed_field_04: node as i32,
        raw_signed_field_08: 123,
        position: [0.; 3],
        direction: [0.; 3],
        name: [0; 32],
    }
}

fn component(id: usize, flags: u32) -> PreparedComponentControl {
    let mut control =
        synthetic_component_control(id, Vec::new(), PreparedControlEffectSection::Absent);
    control.point_list = Some(PreparedControlPointList {
        source: control.source.clone(),
        points: vec![point(0), point(2)],
    });
    control.timeline_rows = vec![PreparedControlTimelineRow {
        row_index: 0,
        node_index: 2,
        frame_a: 1.,
        frame_b: 4.,
        initial_blend: f32::from_bits(0x3de3_8e39),
        raw_parameters: [1, u32::MAX, 0x3fc0_0000, 0],
        flags,
    }];
    control
}

#[test]
#[ignore = "requires the licensed GOG AutoDemo corpus"]
fn autodemo_loads_the_native_drive_weight_matrix_on_its_owner() {
    use crate::{
        create, load_gameplay_mission, loaded_mission_assets, loaded_mission_control_device_tables,
        EngineServices, MissionMode, MissionRequest, MissionStartupInput, OriginalObjectId,
    };
    use fparkan_binary::{sha256, sha256_hex};
    use fparkan_vfs::DirectoryVfs;

    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("licensed GOG root");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .unwrap();
    let assets = loaded_mission_assets(&engine).unwrap();
    let root_control = assets.object_component_controls[0][0].as_ref().unwrap();
    assert_eq!(root_control.source.archive.as_str(), "bases.rlb");
    assert!(root_control
        .source
        .name
        .0
        .eq_ignore_ascii_case(b"r_m_01.ctl"));
    let table = loaded_mission_control_device_tables(&engine)
        .unwrap()
        .iter()
        .find(|table| table.original_id == Some(OriginalObjectId(0)))
        .unwrap();
    let authored = root_control.support.authored_transition_weights();
    let working = table.timeline.prepared_drive_weights();
    assert_eq!(authored.len(), 53 * 53);
    assert_eq!(working.len(), authored.len());
    let digest = |words: &[u32]| {
        let bytes = words
            .iter()
            .copied()
            .flat_map(u32::to_le_bytes)
            .collect::<Vec<_>>();
        sha256_hex(&sha256(&bytes))
    };
    assert_eq!(
        digest(authored),
        "1dc6e438e106e7f5da85fb4710c65bafa115016ba11f4246fa4a1f3449d91598"
    );
    // Original Control+0x8f5c on this chassis during the captured AutoDemo load.
    assert_eq!(
        digest(working),
        "d9da4ee1f771445a123bbe9a3858056d41bb477c614cb2d3aca63c3ef3fe6ccf"
    );
}

#[test]
fn cpt_constructor_preserves_the_source_word_and_all_component_bits() {
    let link = ControlPointLink::new_b210(None, 0x8000_0007);
    assert_eq!(
        (link.source, link.component_id, link.node),
        (None, 0x8000_0007, u32::MAX)
    );
    let link = ControlPointLink::new_b210(Some((2, 0, &point(0xffff_fffe))), 7);
    assert_eq!(
        (link.source, link.component_id, link.node),
        (Some((2, 0)), 7, 0xffff_fffe)
    );
}

#[test]
fn component_mount_point_base_and_track_base_are_independent() {
    let mut timeline = OwnerTimeline::default();
    let root = component(0, 4);
    let external = component(1, 8);
    let replacement = component(2, 1);
    assert_eq!(timeline.append_component_8b10(0, 0, 0, None, &root), 0);
    assert_eq!(
        timeline.append_component_8b10(1, 7, 2, Some(16), &external),
        1
    );
    assert_eq!(
        timeline.append_component_8b10(2, 8, u32::MAX, Some(24), &replacement),
        2
    );
    let nodes: Vec<_> = timeline
        .points()
        .iter()
        .map(|p| (p.component_id, p.node))
        .collect();
    assert_eq!(nodes, [(0, 0), (0, 2), (7, 2), (7, 17)]);
    assert_eq!(
        timeline
            .sources
            .iter()
            .map(|s| s.points)
            .collect::<Vec<_>>(),
        [[1, u32::MAX], [3, u32::MAX], [5, u32::MAX]]
    );
    let rows = timeline.bindings().unwrap();
    assert_eq!(rows.iter().map(|r| r.node).collect::<Vec<_>>(), [2, 17, 2]);
    assert_eq!(
        (rows[0].binding_flags, rows[1].initial, rows[1].rate),
        (4, 0x3de3_8e39, 0x3fc0_0000)
    );
    let controls = [Some(root), Some(external), Some(replacement)];
    assert_eq!(
        timeline
            .source(1)
            .unwrap()
            .resolve(&controls)
            .unwrap()
            .frame_b
            .to_bits(),
        0x4080_0000
    );
    assert_eq!(
        timeline.points[2]
            .resolve(&controls)
            .unwrap()
            .raw_signed_field_04,
        0
    );
    assert_eq!(
        timeline.points[3]
            .resolve(&controls)
            .unwrap()
            .raw_signed_field_04,
        2
    );
}

#[test]
fn controller_revisits_old_tracks_and_extends_only_the_latest_installed_turret() {
    let mut timeline = OwnerTimeline::default();
    let mut stack = X87Stack::EMPTY;
    let turret = || synthetic_effective_control_device(1, 1, 0, Some(0x3f80_0000), None);
    let mut devices = vec![turret(), turret()];
    let base = timeline.append_component_8b10(0, 0, 0, None, &component(0, 9));
    timeline.finish_component_8b10(base, 0, &mut devices, &mut stack);
    assert!(devices[0].timeline_tracks.is_empty());
    let row = &mut devices[1].timeline_tracks[0];
    assert_eq!(
        (row.binding, row.current, row.previous, row.target, row.wrap),
        (0, 0x3de3_8e39, 0x3de3_8e39, 0x3de3_8e39, 1)
    );
    row.current = 0x4000_0000;
    row.previous = 0x8000_0000;
    row.target = 0xbf80_0000;
    row.wrap = 0;
    devices[1].descriptor.tag = 0;
    let base = timeline.append_component_8b10(1, 2, 4, Some(5), &component(1, 8));
    timeline.finish_component_8b10(base, 2, &mut devices, &mut stack);
    let rows = &devices[1].timeline_tracks;
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (
            rows[0].current,
            rows[0].previous,
            rows[0].target,
            rows[0].wrap
        ),
        (0x4000_0000, 0x8000_0000, 0x3de3_8e39, 1)
    );
    assert_eq!((rows[1].binding, rows[1].wrap), (1, 0));
    let base = timeline.append_component_8b10(2, 3, 8, Some(10), &component(2, 8));
    devices.push(turret());
    timeline.finish_component_8b10(base, 2, &mut devices, &mut stack);
    assert_eq!(devices[1].timeline_tracks.len(), 2);
    assert_eq!(devices[2].timeline_tracks[0].binding, 2);
    assert_eq!(stack.tags, 0xffff);
}

#[test]
fn bad_binding_identifies_its_physical_device_and_first_invalid_track() {
    let mut timeline = OwnerTimeline::default();
    let mut devices = vec![synthetic_effective_control_device(4, 4, 0, None, None)];
    devices[0].timeline_tracks.push(new_track(7));
    let base = timeline.append_component_8b10(0, 0, 0, None, &component(0, 0));
    let mut stack = X87Stack::EMPTY;
    timeline.finish_component_8b10(base, 0, &mut devices, &mut stack);
    assert_eq!(
        timeline.bindings().unwrap_err(),
        DeviceTimelineError {
            device_index: 0,
            source: TimelineError::MissingBinding { row: 0, binding: 7 },
        }
    );
}

fn point_link_results(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut runner = std::process::Command::new(
        std::env::var_os("FPARKAN_CONTROL_DEVICE_TRACKS_ORACLE").expect("x86 device track oracle"),
    );
    runner
        .arg(std::env::var_os("FPARKAN_CONTROL_DLL").expect("Control.dll"))
        .arg("--point-links");
    crate::oracle::standalone_results(runner, 12, 12, inputs)
}

impl OwnerTimeline {
    /// Compare the constructor before 0x8b10 rebases the returned node.
    pub(in crate::control) fn check_loaded_links(
        &self,
        components: &[Option<PreparedComponentControl>],
    ) {
        let mut inputs = Vec::new();
        let mut expected = Vec::new();
        let packet = |words: [u32; 3]| {
            words
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect::<Vec<_>>()
        };
        for link in self.points() {
            let (owner, ordinal) = link.source.unwrap();
            let source = link.resolve(components).unwrap();
            let result =
                ControlPointLink::new_b210(Some((owner, ordinal, source)), link.component_id);
            assert_eq!(result.source, link.source);
            inputs.push(packet([
                1,
                link.component_id,
                source.raw_signed_field_04 as u32,
            ]));
            expected.push((0, packet([1, result.component_id, result.node])));
        }
        assert!(!inputs.is_empty());
        assert_eq!(point_link_results(&inputs), expected);
    }
}

#[test]
#[ignore = "requires the GOG Control.dll and the x86 control_device_tracks oracle"]
fn point_links_match_b210() {
    let words = prop_oneof![
        any::<u32>(),
        proptest::sample::select(vec![
            0,
            1,
            7,
            0x7fff_ffff,
            0x8000_0000,
            0xffff_fffe,
            u32::MAX
        ])
    ];
    crate::property::compare(
        "Control.dll RVA 0xb210",
        crate::property::seed(0xb210),
        1024,
        (any::<bool>(), words.clone(), words),
        |(present, component, node)| {
            [u32::from(present), component, node, 0, 0, 0]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect()
        },
        point_link_results,
        |packet| {
            let [present, component, node] = std::array::from_fn(|i| {
                u32::from_le_bytes(packet[4 * i..4 * i + 4].try_into().unwrap())
            });
            let record = point(node);
            let link =
                ControlPointLink::new_b210((present != 0).then_some((0, 0, &record)), component);
            for (dest, value) in packet[12..].chunks_exact_mut(4).zip([
                u32::from(link.source.is_some()),
                link.component_id,
                link.node,
            ]) {
                dest.copy_from_slice(&value.to_le_bytes());
            }
            0
        },
    );
}
