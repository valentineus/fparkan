use crate::{
    build_control_device_projection_with_class, Factory2PairOutcome, MissionObjectDraft,
    OriginalObjectId, PROTOTYPE_TYPE_INTO,
};
use fparkan_assets::prepare_mission_assets_with_repository;
use fparkan_prototype::{build_prototype_graph, PROTOTYPE_TYPE_EXTO};
use fparkan_resource::{resource_name, CachedResourceRepository};
use fparkan_vfs::{DirectoryVfs, Vfs};
use std::path::PathBuf;
use std::sync::Arc;

#[test]
#[ignore = "requires licensed corpus"]
fn prepared_hero_and_into_records_use_the_accumulated_map_count() {
    let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT")
        .map(PathBuf::from)
        .expect("FPARKAN_CORPUS_PART1_ROOT is required");
    let vfs: Arc<dyn Vfs> = Arc::new(DirectoryVfs::new(root));
    let repo = CachedResourceRepository::new(Arc::clone(&vfs));

    let prepare = |unit: &[u8]| {
        let (graph, prototypes) =
            build_prototype_graph(&repo, vfs.as_ref(), &[resource_name(unit)])
                .expect("licensed Unit DAT graph");
        let assets = prepare_mission_assets_with_repository(
            &repo,
            &graph.root_prototype_request_spans,
            &prototypes,
        )
        .expect("licensed prepared controls");
        let draft = MissionObjectDraft {
            original_id: Some(OriginalObjectId(0)),
            resource_name_raw: unit.to_vec(),
            raw_after_resource: 0,
            identity_or_clan_raw: 0,
            raw_after_name: 0,
            unit_dat_header_flags: graph.root_unit_dat_header_flags[0],
            position: [0.0; 3],
            orientation_raw: [0.0; 3],
            scale: [1.0; 3],
            visual_ids: assets.visuals_for_object(0).to_vec(),
            properties: Vec::new(),
            unit_components: graph.root_unit_components[0].clone(),
        };
        let projection = build_control_device_projection_with_class(
            0,
            &draft,
            &assets,
            Some(&graph.root_prototype_request_spans[0]),
            &prototypes,
            None,
            &mut |_| Factory2PairOutcome::Unrepresentable,
        )
        .expect("licensed Control projection");
        (prototypes, assets, projection)
    };

    let (prototypes, assets, projection) = prepare(b"UNITS/UNITS/HERO/hero_a.dat");
    assert_eq!(prototypes[6].source_type, Some(PROTOTYPE_TYPE_EXTO));
    let control = assets.object_component_controls[0][6].as_ref().unwrap();
    for (index, map, ammo, charge) in [(4, 3, 500, 0x41a0_0000), (5, 8, 150, 0x4218_0000)] {
        let record = &control.typed_records[index];
        assert_eq!(record.tag, 2);
        assert_eq!(record.values, [map]);
        let device = projection
            .devices
            .iter()
            .find(|device| {
                device.factory_provenance.unit_component_index == 6
                    && device.factory_provenance.typed_record_index == index
            })
            .expect("hero weapon row");
        assert_eq!(device.weapon_charge_bits, Some(charge));
        assert_eq!(device.weapon_rounds(), Some(ammo));
        assert_eq!(device.factory2_weapon.as_ref().unwrap().row_states, [0]);
    }

    let (prototypes, assets, projection) = prepare(b"UNITS/UNITS/BATTLE/11tin1.dat");
    for (origin_component, into_component) in [(10, 11), (12, 13)] {
        assert_eq!(
            prototypes[into_component].source_type,
            Some(PROTOTYPE_TYPE_INTO)
        );
        let origin = &assets.object_component_controls[0][origin_component]
            .as_ref()
            .unwrap()
            .typed_records[0];
        let into = &assets.object_component_controls[0][into_component]
            .as_ref()
            .unwrap()
            .typed_records[0];
        assert_eq!((origin.tag, into.tag), (2, 2));
        assert_eq!(origin.values, [0]);
        assert!(into.values.is_empty());
        let device = projection
            .devices
            .iter()
            .find(|device| {
                device.factory_provenance.unit_component_index == origin_component
                    && device.factory_provenance.typed_record_index == 0
            })
            .expect("warbot weapon row");
        assert_eq!(
            device.descriptor_provenance.unit_component_index,
            into_component
        );
        assert_eq!(device.weapon_rounds(), Some(300));
        assert_eq!(device.weapon_charge_bits, Some(0x41a0_0000));
        assert_eq!(device.factory2_weapon.as_ref().unwrap().row_states, [0]);
    }
}
