use super::*;
use std::convert::Infallible;

mod native;

#[test]
fn initializes_turret_axis_globals() {
    let mut axes = [u32::MAX, 0, 0x8000_0000];
    initialize_turret_axes_293f0(&mut axes);
    assert_eq!(axes, [0x3f80_0000; 3]);
}

fn tracks(count: usize) -> Vec<TimelineTrack> {
    (0..count)
        .map(|i| TimelineTrack {
            binding: i as u32,
            current: 0,
            previous: 0,
            target: 0,
            wrap: 0,
        })
        .collect()
}

fn bindings(flags: &[u32]) -> Vec<TimelineBinding> {
    flags
        .iter()
        .enumerate()
        .map(|(i, &binding_flags)| TimelineBinding {
            node: i as u32,
            binding_flags,
            authored_flags: binding_flags,
            initial: [0x3e80_0000, 0x3f40_0000][i % 2],
            rate: 0,
        })
        .collect()
}

struct Probe {
    tags: Vec<u32>,
    calls: Vec<(u32, u32)>,
    fail_at: Option<usize>,
}

impl TurretChildrenHost for Probe {
    type Error = usize;
    fn find(&mut self, tag: u32, cursor: u32) -> Result<u32, Self::Error> {
        let i = self.calls.len();
        self.calls.push((tag, cursor));
        if self.fail_at == Some(i) {
            return Err(i);
        }
        Ok(self
            .tags
            .iter()
            .enumerate()
            .skip(cursor as usize)
            .find_map(|(i, &current)| (current == tag).then_some(i as u32))
            .unwrap_or(u32::MAX))
    }
    fn device_at(&mut self, physical: u32) -> Result<Option<u32>, Self::Error> {
        assert!((physical as usize) < self.tags.len());
        Ok(Some(physical))
    }
}

#[test]
fn rebuild_inverts_once_and_preserves_holes_and_wrapping_cursors() {
    let mut fields = TurretModeFields::new();
    fields.raw[2] = 0x3e00_0000;
    let mut children = TurretChildren::default();
    let mut stack = X87Stack::EMPTY;
    let mut host = Probe {
        tags: vec![2, 30, 24, 2, 24],
        calls: Vec::new(),
        fail_at: None,
    };
    let tracks = tracks(8);
    let bindings = bindings(&[0, 0, 0, 0x40, 0, 0x2000, 0, 0]);
    children
        .rebuild_bindings_27170(
            &mut fields,
            &bindings,
            &tracks,
            0x0400_0000,
            [0x3f80_0000; 3],
            &mut host,
            &mut stack,
        )
        .unwrap();
    assert_eq!(fields.raw, [0x3f40_0000, 0x3e80_0000, 0x3f60_0000]);
    assert_eq!(fields.cache, fields.raw);
    assert_eq!(children.initialized, 1);
    assert_eq!(children.primary(), [Some(0), Some(1), Some(3), None]);
    assert_eq!(children.secondary(), [Some(2), Some(4), None, Some(2)]);
    assert_eq!(
        host.calls,
        [
            (30, 0),
            (2, 0),
            (24, 0),
            (30, 1),
            (2, 1),
            (24, 3),
            (30, 2),
            (2, 2),
            (24, 5),
            (30, 4),
            (2, 4),
            (24, 0)
        ]
    );

    let old_raw = fields.raw;
    fields.cache = [42; 3];
    children.initialized = 0x7f;
    host.calls.clear();
    children
        .rebuild_bindings_27170(
            &mut fields,
            &bindings,
            &tracks,
            0x0400_0000,
            [0; 3],
            &mut host,
            &mut stack,
        )
        .unwrap();
    assert_eq!(children.initialized, 0x7f);
    assert_eq!(fields.raw, old_raw);
    assert_eq!(fields.cache, [42; 3]);
    assert_eq!(children.primary(), [Some(0), Some(1), Some(3), None]);
    assert_eq!(children.secondary(), [Some(2), Some(4), None, Some(2)]);
}

#[test]
fn empty_and_failed_rebuilds_preserve_the_completed_writes() {
    let mut fields = TurretModeFields::new();
    let mut children = TurretChildren {
        initialized: 1,
        primary: vec![Some(9)],
        secondary: vec![Some(8)],
    };
    let mut stack = X87Stack::EMPTY;
    let mut host = Probe {
        tags: vec![2, 24],
        calls: Vec::new(),
        fail_at: Some(2),
    };
    let bindings = bindings(&[0; 4]);
    let tracks = tracks(4);
    assert_eq!(
        children.rebuild_bindings_27170(
            &mut fields,
            &bindings,
            &tracks,
            0,
            [0; 3],
            &mut host,
            &mut stack
        ),
        Err(TurretChildrenError::Host(2))
    );
    assert_eq!(children.primary(), [Some(0)]);
    assert!(children.secondary().is_empty());
    host.fail_at = None;
    host.calls.clear();
    children
        .rebuild_bindings_27170(
            &mut fields,
            &bindings,
            &tracks[..2],
            0,
            [0; 3],
            &mut host,
            &mut stack,
        )
        .unwrap();
    assert!(children.primary().is_empty() && children.secondary().is_empty());
    assert!(host.calls.is_empty());
}

#[test]
fn child_points_preserve_raw_sentinels_and_report_missing_sources() {
    let tracks = tracks(2);
    assert_eq!(
        resolve_child_points_28130(&tracks, |i| match i {
            0 => Some([u32::MAX, 9]),
            1 => Some([7, 15]),
            _ => None,
        }),
        Ok(TurretChildPoints {
            child_110: 15,
            child_114: u32::MAX
        })
    );
    assert_eq!(
        resolve_child_points_28130(&tracks, |_| None),
        Err(TurretChildrenError::<Infallible>::MissingSource { binding: 0 })
    );
    assert_eq!(
        resolve_child_points_28130(&tracks[..1], |_| Some([0; 2])),
        Err(TurretChildrenError::<Infallible>::MissingTrack { index: 1 })
    );
}

#[test]
#[ignore = "requires licensed AutoDemo mission resources"]
fn autodemo_turret_children_use_the_loaded_owner_bindings() {
    use crate::{
        create, load_gameplay_mission, loaded_mission_control_device_tables, EngineServices,
        MissionControlDeviceTableStatus, MissionMode, MissionRequest, MissionStartupInput,
        OriginalObjectId,
    };
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;
    struct Loaded<'a>(&'a [crate::EffectiveControlDevice]);
    impl TurretChildrenHost for Loaded<'_> {
        type Error = Infallible;
        fn find(&mut self, tag: u32, cursor: u32) -> Result<u32, Self::Error> {
            Ok(crate::control::find_device_tag(self.0, tag, cursor))
        }
        fn device_at(&mut self, physical: u32) -> Result<Option<u32>, Self::Error> {
            Ok(self.0.get(physical as usize).map(|_| physical))
        }
    }
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("GOG root");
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
    let table = loaded_mission_control_device_tables(&engine)
        .unwrap()
        .iter()
        .find(|table| table.original_id == Some(OriginalObjectId(3)))
        .unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("AutoDemo owner Control table unavailable");
    };
    let turret = &devices[6];
    assert_eq!(turret.factory_tag, 1);
    assert_eq!(
        turret
            .timeline_tracks
            .iter()
            .map(|t| t.binding)
            .collect::<Vec<_>>(),
        [2, 3, 5, 6, 16]
    );
    let Some(crate::control::device_mode::DeviceModeFields::Turret(mut fields)) =
        turret.device_mode_fields
    else {
        panic!("missing the physical turret fields");
    };
    let mut children = TurretChildren::default();
    let mut stack = X87Stack::EMPTY;
    children
        .rebuild_27170(
            &mut fields,
            &table.timeline,
            &turret.timeline_tracks,
            turret.descriptor.fixed_words[2],
            [0x3f80_0000; 3],
            &mut Loaded(devices),
            &mut stack,
        )
        .unwrap();
    assert_eq!(children.primary(), [Some(10), Some(11), Some(12)]);
    assert_eq!(children.secondary(), [None, None, None]);
    assert_eq!(
        child_points_28130(&table.timeline, &turret.timeline_tracks),
        Ok(TurretChildPoints {
            child_110: 15,
            child_114: 12
        })
    );
}
