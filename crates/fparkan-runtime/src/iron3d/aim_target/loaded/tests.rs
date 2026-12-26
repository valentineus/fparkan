use super::*;

#[test]
fn rows_keep_both_current_weapon_and_preceding_turret_indices() {
    use crate::tests::synthetic_effective_control_device;
    let devices: Vec<_> = [
        (2, 2),
        (1, 1),
        (24, 24),
        (30, 2),
        (1, 4),
        (2, 2),
        (4, 1),
        (2, 2),
    ]
    .map(|(factory, current)| synthetic_effective_control_device(factory, current, 0, None, None))
    .into();
    assert_eq!(
        vehicle_rows_75ad0(&devices),
        [
            VehicleAimRow {
                weapon_row: 0,
                turret_row: 0
            },
            VehicleAimRow {
                weapon_row: 3,
                turret_row: 1
            },
            VehicleAimRow {
                weapon_row: 5,
                turret_row: 1
            },
            VehicleAimRow {
                weapon_row: 7,
                turret_row: 6
            },
        ]
    );
}
