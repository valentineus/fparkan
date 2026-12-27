//! The primary list and target publication borrow the same physical weapon.

use super::super::{bind_table_turret_27170, host::send_table_target, TargetDeviceState};
use crate::control::device_mode::turret::children::initialize_turret_axes_293f0;
use crate::{
    create, factory2_pair_from_record, load_gameplay_mission, resolve_prototype_all, resource_name,
    AssetManager, CachedResourceRepository, EngineServices, MissionControlDeviceTableStatus,
    MissionMode, MissionRequest, MissionStartupInput, OriginalObjectId, PrototypeSource, Vfs,
    CONTROL_CLASS_SOURCE_BULL,
};
use fparkan_vfs::DirectoryVfs;
use fparkan_x87::X87Stack;
use std::sync::Arc;

#[test]
#[ignore = "requires licensed AutoDemo mission resources"]
fn loaded_primary_weapon_motion_uses_the_physical_owner() {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("GOG root");
    let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
    let manager = AssetManager::new(CachedResourceRepository::new(vfs.clone()));
    let mut engine = create(EngineServices::new(vfs.clone())).unwrap();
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
    let owner = crate::mission_object_handle(&engine, OriginalObjectId(3)).unwrap();
    let table =
        crate::control::device_mode::loaded::loaded_device_table_mut(&mut engine, owner).unwrap();
    assert_eq!(table.timeline.physical_turret_5c8(), Some(6));
    let mut stack = X87Stack::EMPTY;
    let mut axes = [0; 3];
    initialize_turret_axes_293f0(&mut axes);
    bind_table_turret_27170(table, 6, axes, &mut stack).unwrap();

    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("missing physical Control table");
    };
    let Some(TargetDeviceState::Turret(turret)) = &devices[6].target else {
        panic!("missing physical turret");
    };
    let primary = turret.children().expect("bound turret").primary();
    assert_eq!(primary, [Some(10), Some(11), Some(12)]);
    let first = primary[0].expect("first primary") as usize;
    let neighbor = primary[1].expect("second primary") as usize;
    let first_address = std::ptr::from_ref(&devices[first]);
    let neighbor_motion = devices[neighbor].weapon_motion_94_98;

    // Resolve the current descriptor independently to the authored BULL CTL.
    // A missing resource is a failure here and never supplies zero defaults.
    let pair = factory2_pair_from_record(&devices[first].descriptor).expect("BULL pair");
    assert!(pair.archive.eq_ignore_ascii_case("objects.rlb"));
    let prototypes = resolve_prototype_all(
        manager.repository(),
        vfs.as_ref(),
        &resource_name(pair.name.as_bytes()),
    )
    .unwrap();
    let [prototype] = prototypes.as_slice() else {
        panic!("expected one BULL for {pair:?}");
    };
    assert_eq!(prototype.source, PrototypeSource::ObjectsRegistry);
    assert_eq!(prototype.source_type, Some(CONTROL_CLASS_SOURCE_BULL));
    let assets = manager
        .prepare_mission_assets(&[0..1], &prototypes)
        .unwrap();
    let [Some(profile)] = assets.object_component_controls[0].as_slice() else {
        panic!("expected one BULL Control profile for {pair:?}");
    };
    let words = &profile.native_profile_words;
    let motion = [words[7], if words[21] == 0 { 0 } else { 0x3f80_0000 }];
    assert_eq!(devices[first].weapon_motion_94_98, Some(motion));

    let target = [0x1400_0008, 0x12];
    send_table_target(table, 6, target, &mut stack).unwrap();
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        panic!("physical Control table disappeared");
    };
    assert_eq!(std::ptr::from_ref(&devices[first]), first_address);
    assert!(matches!(
        &devices[first].target,
        Some(TargetDeviceState::Auxiliary(fields)) if fields.pair == target
    ));
    assert_eq!(devices[first].weapon_motion_94_98, Some(motion));
    assert_eq!(devices[neighbor].weapon_motion_94_98, neighbor_motion);
}
