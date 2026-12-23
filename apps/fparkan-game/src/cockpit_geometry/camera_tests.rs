use super::*;

fn binding(camera: u32, draws: Range<usize>) -> Binding {
    Binding {
        camera,
        cameras: ModelCameras::default(),
        registered: false,
        building_root: false,
        vertices: draws.clone(),
        layers: vec![9; draws.len()],
        draws,
    }
}

#[test]
fn effect_layer_uses_active_component_except_for_the_building_root() {
    let mut root = binding(1, 0..1);
    root.building_root = true;
    let mut geometry = CockpitGeometry {
        bindings: BTreeMap::from([
            ((3, 0), root),
            ((3, 1), binding(2, 1..2)),
            ((4, 1), binding(3, 2..3)),
            ((5, 0), binding(4, 3..4)),
        ]),
        ..Default::default()
    };
    geometry.sync_cameras(&HashSet::new()).unwrap();
    let normal = EffectLayer {
        table: 1,
        row: 6,
        test_off: 0,
    };
    let near = EffectLayer {
        table: 1,
        row: 7,
        test_off: 1,
    };
    geometry.select(cockpit(3, 0)).unwrap();
    assert_eq!(geometry.active, Some((3, 0)));
    assert_eq!(geometry.effect_layer(3, 0), normal);
    assert_eq!(geometry.effect_layer(3, 1), normal);
    geometry.select(cockpit(3, 1)).unwrap();
    assert_eq!(geometry.effect_layer(3, 1), near);
    assert_eq!(geometry.effect_layer(3, 0), normal);
    assert_eq!(geometry.effect_layer(4, 1), normal);
    geometry.select(cockpit(4, 1)).unwrap();
    assert_eq!(geometry.effect_layer(3, 1), normal);
    assert_eq!(geometry.effect_layer(4, 1), near);
    geometry.clear();
    assert_eq!(geometry.effect_layer(4, 1), normal);
    geometry.select(cockpit(5, 0)).unwrap();
    assert_eq!(geometry.effect_layer(5, 0), near);
    assert_eq!(geometry.effect_layer(3, 0), normal);
    geometry.select(cockpit(3, 1)).unwrap();
    assert_eq!(geometry.effect_layer(3, 1), near);
    assert_eq!(geometry.effect_layer(99, 1), normal);
}

fn cockpit(object_index: usize, component_index: usize) -> StartingCockpit {
    StartingCockpit {
        handle: ObjectHandle {
            slot: object_index as u32,
            generation: 0,
        },
        object_index,
        component_index,
        node_index: 0,
        node_point: [0.0; 3],
    }
}

#[test]
fn camera_selection_checks_the_lists_of_distinct_instances_and_components() {
    // s7j-origin-20261223-180612/native.log, AutoDemo frames 14 and 104.
    let first = (3, 1);
    let second = (7, 1);
    let other_component = (7, 2);
    let mut geometry = CockpitGeometry {
        bindings: BTreeMap::from([
            (first, binding(0x0af5f018, 10..12)),
            (second, binding(0x0af5ea58, 12..15)),
            (other_component, binding(3, 15..16)),
        ]),
        near_draw_before: 17,
        ..Default::default()
    };
    geometry.sync_cameras(&HashSet::new()).unwrap();
    for binding in geometry.bindings.values() {
        assert!(binding.registered);
        assert_eq!(
            (binding.cameras.count(), binding.cameras.capacity()),
            (1, 2)
        );
    }
    assert_eq!(
        geometry.bindings[&first]
            .cameras
            .has_camera_5f60(0x0af66d48),
        0xffffff00
    );
    assert_eq!(
        geometry.bindings[&first]
            .cameras
            .has_camera_5f60(0x0af5f018),
        1
    );
    assert_eq!(
        geometry.bindings[&second]
            .cameras
            .has_camera_5f60(0x0af5ea58),
        1
    );
    let lists: Vec<_> = geometry
        .bindings
        .values()
        .map(|binding| binding.cameras.clone())
        .collect();
    for (key, draws) in [(first, 10..12), (second, 12..15), (other_component, 15..16)] {
        geometry.select(cockpit(key.0, key.1)).unwrap();
        assert_eq!(geometry.active, Some(key));
        assert_eq!(geometry.active_layers().unwrap().0, draws);
    }
    // An exterior or strategic view clears the selection, but all lists
    // are still intact. A camera without a prepared binding selects none.
    geometry.clear();
    assert!(geometry.active_layers().is_none());
    geometry.select(cockpit(first.0, first.1)).unwrap();
    geometry.select(cockpit(99, 1)).unwrap();
    assert!(geometry.active.is_none());
    assert!(geometry.active_layers().is_none());
    for (binding, expected) in geometry.bindings.values().zip(lists) {
        assert_eq!(binding.cameras, expected);
    }
}

#[test]
fn camera_selection_uses_the_list_match_not_the_requested_key() {
    let mut geometry = CockpitGeometry {
        bindings: BTreeMap::from([((0, 0), binding(1, 0..1)), ((1, 0), binding(2, 1..2))]),
        ..Default::default()
    };
    geometry.sync_cameras(&HashSet::new()).unwrap();
    // Deliberately move the requested address into the other model's list
    // to exercise the decision based on TEST AL,AL, independently of key.
    geometry
        .bindings
        .get_mut(&(0, 0))
        .unwrap()
        .cameras
        .remove_camera_5fa0(1)
        .unwrap();
    geometry
        .bindings
        .get_mut(&(1, 0))
        .unwrap()
        .cameras
        .add_camera_5ec0(1)
        .unwrap();
    geometry.select(cockpit(0, 0)).unwrap();
    assert_eq!(geometry.active, Some((1, 0)));
    geometry
        .bindings
        .get_mut(&(1, 0))
        .unwrap()
        .cameras
        .remove_camera_5fa0(1)
        .unwrap();
    geometry
        .bindings
        .get_mut(&(0, 0))
        .unwrap()
        .cameras
        .add_camera_5ec0(1)
        .unwrap();
}

#[test]
fn camera_registration_tracks_reserved_removed_and_returning_roots() {
    let key = (4, 0);
    let mut geometry = CockpitGeometry {
        bindings: BTreeMap::from([(key, binding(1, 0..1)), ((5, 0), binding(2, 1..2))]),
        ..Default::default()
    };
    let mut removed = HashSet::from([4]);
    geometry.sync_cameras(&removed).unwrap();
    geometry.select(cockpit(key.0, key.1)).unwrap();
    assert!(geometry.active.is_none());
    assert!(!geometry.bindings[&key].registered);
    assert_eq!(
        (
            geometry.bindings[&key].cameras.count(),
            geometry.bindings[&key].cameras.capacity()
        ),
        (0, 0)
    );
    assert_eq!(geometry.bindings[&(5, 0)].cameras.count(), 1);

    removed.remove(&4);
    geometry.sync_cameras(&removed).unwrap();
    let first_registration = geometry.bindings[&key].cameras.clone();
    geometry.sync_cameras(&removed).unwrap();
    assert_eq!(geometry.bindings[&key].cameras, first_registration);
    geometry.select(cockpit(key.0, key.1)).unwrap();
    assert_eq!(geometry.active, Some(key));

    removed.insert(4);
    geometry.sync_cameras(&removed).unwrap();
    assert!(geometry.active.is_none());
    assert!(!geometry.bindings[&key].registered);
    let removed_state = geometry.bindings[&key].cameras.clone();
    assert_eq!((removed_state.count(), removed_state.capacity()), (0, 2));
    geometry.sync_cameras(&removed).unwrap();
    assert_eq!(geometry.bindings[&key].cameras, removed_state);
    geometry.select(cockpit(key.0, key.1)).unwrap();
    assert!(geometry.active.is_none());

    removed.remove(&4);
    geometry.sync_cameras(&removed).unwrap();
    assert_eq!(geometry.bindings[&key].cameras, first_registration);
    geometry.select(cockpit(key.0, key.1)).unwrap();
    assert_eq!(geometry.active, Some(key));
}

#[test]
fn empty_cockpit_geometry_still_has_a_camera() {
    let mut geometry = CockpitGeometry {
        bindings: BTreeMap::from([((0, 0), binding(1, 3..4)), ((1, 0), binding(2, 4..4))]),
        ..Default::default()
    };
    geometry.sync_cameras(&HashSet::new()).unwrap();
    geometry.select(cockpit(1, 0)).unwrap();
    assert_eq!(geometry.active, Some((1, 0)));
    assert!(geometry.active_layers().is_none());
    // No model or pose buffers are needed to update the empty binding.
    geometry
        .update(&[], &[], &[], &mut [], &HashMap::new())
        .unwrap();
    assert_eq!(geometry.bindings[&(1, 0)].cameras.has_camera_5f60(2), 1);
    geometry.select(cockpit(0, 0)).unwrap();
    assert_eq!(geometry.active_layers().unwrap().0, 3..4);
}

#[test]
fn camera_extension_offsets_local_ids_without_changing_live_selection() {
    let mut geometry = CockpitGeometry {
        bindings: BTreeMap::from([((2, 0), binding(1, 3..4)), ((8, 1), binding(2, 4..5))]),
        ..Default::default()
    };
    geometry.sync_cameras(&HashSet::new()).unwrap();
    geometry.select(cockpit(8, 1)).unwrap();
    let selected = geometry.bindings[&(8, 1)].cameras.clone();
    let extension = CockpitGeometry {
        bindings: BTreeMap::from([((9, 0), binding(1, 6..7)), ((10, 0), binding(2, 7..8))]),
        ..Default::default()
    };
    geometry.extend(extension).unwrap();
    assert_eq!(geometry.active, Some((8, 1)));
    assert_eq!(geometry.bindings[&(8, 1)].cameras, selected);
    assert_eq!(
        geometry
            .bindings
            .values()
            .map(|binding| binding.camera)
            .collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    assert_eq!(geometry.bindings[&(9, 0)].draws, 6..7);
    assert_eq!(geometry.bindings[&(9, 0)].cameras.count(), 0);
    geometry.sync_cameras(&HashSet::from([10])).unwrap();
    geometry.select(cockpit(9, 0)).unwrap();
    assert_eq!(geometry.active, Some((9, 0)));
    assert_eq!(geometry.bindings[&(9, 0)].cameras.has_camera_5f60(3), 1);
    assert_eq!(geometry.bindings[&(10, 0)].cameras.count(), 0);

    for extension in [
        CockpitGeometry {
            bindings: BTreeMap::from([((8, 1), binding(1, 0..0))]),
            ..Default::default()
        },
        CockpitGeometry {
            bindings: BTreeMap::from([((11, 0), binding(u32::MAX, 0..0))]),
            ..Default::default()
        },
    ] {
        let error = geometry.extend(extension).unwrap_err();
        assert!(error.contains("Control.dll RVA 0x2399a"));
        assert_eq!(geometry.bindings.len(), 4);
    }
}
