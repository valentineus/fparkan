use super::*;
use crate::node_amount::{NodeAmountContext, NodeAmountOwnerField as Field};
use fparkan_x87::control::damage_selector::{
    read_damage_selector_87f0, DEPLETION_SELECTOR, INITIAL_SELECTOR,
};

#[test]
fn selector_is_the_same_full_word_as_the_live_damage_owner() {
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::new()),
        MissionControlNodeProviderTableStatus::Available(Vec::new()),
    );
    // The legacy projection cannot reconstruct the raw owner word.
    table.node_provider_depletion_marked = true;
    let mut mesh = OwnerMesh::default();
    let assets = MissionAssets::default();
    let mut scratch = NodePropertyScratch::default();
    let mut damage = OwnerDamageState::new();
    let mut services = Services::default();
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
    let owner = OwnerStageData {
        table: &mut table,
        mesh: &mut mesh,
        scale_product: None,
        body_clock: None,
        assets: &assets,
        scratch: &mut scratch,
    };
    let mut stage = OwnerStage::new(
        owner,
        &mut damage,
        None,
        &mut services,
        OwnerStageArithmetic {
            cell: &mut cell,
            mxcsr: &mut mxcsr,
            sample_scale: 0x3f80_0000,
        },
    );
    assert_eq!(stage.read_owner(Field::Selector).unwrap(), INITIAL_SELECTOR);
    for (value, marked, target_returns_early) in [
        (DEPLETION_SELECTOR, true, true),
        (0x0001_fffe, false, true),
        (INITIAL_SELECTOR, false, false),
        (DEPLETION_SELECTOR, true, true),
        (0xffff_fffe, false, true),
        (0, false, false),
    ] {
        stage.write_owner(Field::Selector, value).unwrap();
        assert_eq!(stage.read_owner(Field::Selector).unwrap(), value);
        let secondary = read_damage_selector_87f0(&*stage.damage);
        assert_eq!(secondary, value);
        // Control.dll +0x286ba masks EAX after the +0x286b7 interface call.
        assert_eq!(secondary & 0xffff == 0xfffe, target_returns_early);
        assert_eq!(stage.damage.selector, value);
        assert_eq!(stage.owner.table.node_provider_depletion_marked, marked);
        assert!(stage.damage.node_amount.is_none());
    }
    assert!(matches!(
        stage.read_owner(Field::Clock),
        Err(OwnerStageError::Missing {
            field: "owner depletion schedule",
            ..
        })
    ));
}
