use super::super::*;
use fparkan_assets::{prepare_mission_assets_with_repository, PreparedControlTypedRecord};
use fparkan_prototype::{build_prototype_graph, PROTOTYPE_TYPE_EXTO};
use fparkan_resource::{resource_name, CachedResourceRepository};
use fparkan_vfs::{DirectoryVfs, Vfs};
use std::path::PathBuf;
use std::sync::Arc;

fn apply_common(device: &mut EffectiveControlDevice, record: &PreparedControlTypedRecord) {
    device.descriptor = record.clone();
    device.coefficient_bits = Some(record.fixed_words[11..27].try_into().unwrap());
    if record.fixed_words[6] != u32::MAX {
        device.native_word_50_bits = Some(record.fixed_words[6]);
    }
}

fn device_from_record(record: &PreparedControlTypedRecord) -> EffectiveControlDevice {
    let mut device = crate::tests::synthetic_effective_control_device(2, record.tag, 0, None, None);
    device.native_word_50_bits = Some(0x100);
    apply_common(&mut device, record);
    device
}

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
        (prototypes, assets)
    };

    let (prototypes, assets) = prepare(b"UNITS/UNITS/HERO/hero_a.dat");
    assert_eq!(prototypes[6].source_type, Some(PROTOTYPE_TYPE_EXTO));
    let control = assets.object_component_controls[0][6].as_ref().unwrap();
    for (index, map, ammo, charge) in [(4, 3, 500, 0x41a0_0000), (5, 8, 150, 0x4218_0000)] {
        let record = &control.typed_records[index];
        assert_eq!(record.tag, 2);
        assert_eq!(record.values, [map]);
        let mut device = device_from_record(record);
        let mut rows = vec![0xdead_beef];
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            finish_weapon_record_read(&mut device, record.values.len(), &mut rows, &mut stack),
            Ok(ammo)
        );
        assert_eq!(device.weapon_charge_bits, Some(charge));
        assert_eq!(device.weapon_rounds, Some(ammo as u32));
        assert_eq!(device.native_word_50_bits, Some(0x100));
        assert_eq!(rows, [0]);
    }

    let (prototypes, assets) = prepare(b"UNITS/UNITS/BATTLE/11tin1.dat");
    for (origin_component, into_component) in [(10, 11), (12, 13)] {
        assert_eq!(
            prototypes[into_component].source_type,
            Some(u32::from_le_bytes(*b"INTO"))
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
        let mut device = device_from_record(origin);
        let mut rows = Vec::new();
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            finish_weapon_record_read(&mut device, origin.values.len(), &mut rows, &mut stack),
            Ok(50)
        );
        apply_common(&mut device, into);
        rows[0] = 0xdead_beef;
        let accumulated = origin.values.len() + into.values.len();
        assert_eq!(
            finish_weapon_record_read(&mut device, accumulated, &mut rows, &mut stack),
            Ok(300)
        );
        assert_eq!(rows, [0]);
        assert_eq!(device.weapon_rounds, Some(300));
        assert_eq!(device.weapon_charge_bits, Some(0x41a0_0000));
        assert_eq!(device.native_word_50_bits, Some(0x100));
    }
}
