use super::*;

mod fixture;

fn device(current_tag: u32, ammo: u32, charge: u32) -> EffectiveControlDevice {
    let mut device =
        crate::tests::synthetic_effective_control_device(2, current_tag, ammo, None, None);
    device.coefficient_bits.as_mut().unwrap()[1] = charge;
    device.weapon_charge_bits = Some(0x4120_0000);
    assert!(device.set_weapon_rounds(73));
    device.native_word_50_bits = Some(0x100);
    device
}

#[test]
fn numeric_results_keep_raw_fistp_and_project_only_nonnegative_rounds() {
    for (ammo, raw, exceptions) in [
        (0x43fa_0000, 500, 0),
        (0x3fc0_0000, 2, 0x20),
        (0x4020_0000, 2, 0x20),
        (0xbf80_0000, -1, 0),
        (0x8000_0000, 0, 0),
        (0x4eff_ffff, 2_147_483_520, 0),
        (0xcf00_0000, i32::MIN, 0),
        (0xcf00_0001, 0x7fff_ff00, 0),
        (0x4f00_0000, i32::MIN, 0),
        (0x5f00_0000, 0, 1),
        (0x7f80_0000, 0, 1),
        (0x7fc0_1234, 0, 1),
        (0x7f80_1234, 0, 1),
    ] {
        let mut device = device(19, ammo, 0x8000_0000);
        device.factory2_weapon.as_mut().unwrap().row_states = vec![1, 2, 3];
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            finish_weapon_record_read(&mut device, 2, &mut stack),
            Ok(raw),
            "ammo {ammo:08x}"
        );
        assert_eq!(device.weapon_rounds(), u32::try_from(raw).ok());
        assert_eq!(device.factory2_weapon.as_ref().unwrap().rounds, raw);
        assert_eq!(device.weapon_charge_bits, Some(0x8000_0000));
        assert_eq!(device.factory2_weapon.as_ref().unwrap().row_states, [0, 0]);
        assert_eq!(stack.tags, X87Stack::EMPTY.tags);
        assert_eq!(stack.status & 0x3f, exceptions, "ammo {ammo:08x}");
    }
}

#[test]
fn charge_preserves_zero_nan_and_the_callers_x87_state() {
    for (charge, stored, exceptions) in [
        (0x3f80_0000, 0x3f80_0000, 0),
        (0x8000_0000, 0x8000_0000, 0),
        (0x7fc0_1234, 0x7fc0_1234, 0),
        (0x7f80_1234, 0x7fc0_1234, 1),
    ] {
        let mut device = device(2, 0x3f80_0000, charge);
        device.factory2_weapon.as_mut().unwrap().row_states = vec![0xdead_beef];
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x4000_0000);
        let before = stack;
        let mut expected = stack;
        expected.fld_m32(charge);
        let _ = expected.fst_m32();
        let _ = expected.fstp_m32();
        expected.fld_m32(0x3f80_0000);
        let _ = expected.fst_m32();
        let _ = expected.fistp_m64();
        assert_eq!(finish_weapon_record_read(&mut device, 1, &mut stack), Ok(1));
        assert_eq!(device.weapon_charge_bits, Some(stored));
        assert_eq!(device.factory2_weapon.as_ref().unwrap().row_states, [0]);
        assert_eq!(stack, expected);
        assert_eq!(stack.tags, before.tags);
        assert_eq!(stack.st[0], before.st[0]);
        assert_eq!(stack.status & 0x3f, exceptions);
    }
}

#[test]
fn clears_the_accumulated_map_and_keeps_mode_and_other_fields() {
    let mut device = device(19, 0x4396_0000, 0x41a0_0000);
    device.factory2_weapon.as_mut().unwrap().row_states = vec![11, 22, 33, 44];
    let mut expected = device.clone();
    expected.weapon_charge_bits = Some(0x41a0_0000);
    assert!(expected.set_weapon_rounds(300));
    expected.factory2_weapon.as_mut().unwrap().row_states = vec![0; 3];
    let mut stack = X87Stack::EMPTY;
    // The current INTO can have no values while the common reader retains rows.
    assert!(device.descriptor.values.is_empty());
    assert_eq!(
        finish_weapon_record_read(&mut device, 3, &mut stack),
        Ok(300)
    );
    assert_eq!(device, expected);
    assert_eq!(
        finish_weapon_record_read(&mut device, 0, &mut stack),
        Ok(300)
    );
    expected
        .factory2_weapon
        .as_mut()
        .unwrap()
        .row_states
        .clear();
    assert_eq!(device, expected);
}

#[test]
fn invalid_factory_missing_coefficients_and_storage_overflow_leave_state_untouched() {
    let mut device = device(2, 0x3f80_0000, 0x4000_0000);
    device.factory2_weapon.as_mut().unwrap().row_states = vec![0x1234, 0x5678];
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0xbf80_0000);
    let initial_stack = stack;
    device.factory_tag = 19;
    let initial = device.clone();
    assert_eq!(
        finish_weapon_record_read(&mut device, 3, &mut stack),
        Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 19 })
    );
    assert_eq!(device, initial);
    assert_eq!(stack, initial_stack);

    device.factory_tag = 2;
    device.coefficient_bits = None;
    let initial = device.clone();
    assert_eq!(
        finish_weapon_record_read(&mut device, 3, &mut stack),
        Err(ControlResourceAccessError::UnsupportedField {
            factory_tag: 2,
            field: "coefficient table"
        })
    );
    assert_eq!(device, initial);
    assert_eq!(stack, initial_stack);

    device.coefficient_bits = Some([0; 16]);
    let initial = device.clone();
    assert_eq!(
        finish_weapon_record_read(&mut device, usize::MAX, &mut stack),
        Err(ControlResourceAccessError::UnsupportedField {
            factory_tag: 2,
            field: "weapon map state +0x12c"
        })
    );
    assert_eq!(device, initial);
    assert_eq!(stack, initial_stack);
}
