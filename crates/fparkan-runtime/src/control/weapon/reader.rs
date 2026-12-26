//! The numeric part of Control.dll's weapon record reader after its common reader.

use crate::{ControlResourceAccessError, EffectiveControlDevice};
use fparkan_x87::X87Stack;

/// Control.dll RVA 0x29650, after 0x21d50 has applied the common descriptor.
///
/// `accumulated_map_count` includes earlier common-reader rows, even if the
/// current descriptor has no map values. `row_states` represents the DWORDs
/// allocated at device +0x12c, one per accumulated row. The return value is
/// the low DWORD of the FISTP m64int result stored at +0x124.
/// The caller retains the complete x87 state across the two getter calls.
///
/// # Errors
/// Returns an error before changing the device, rows, or x87 state when the
/// factory, coefficient table, or requested row storage is unavailable.
pub fn finish_weapon_record_read(
    device: &mut EffectiveControlDevice,
    accumulated_map_count: usize,
    row_states: &mut Vec<u32>,
    stack: &mut X87Stack,
) -> Result<i32, ControlResourceAccessError> {
    if device.factory_tag != 2 {
        return Err(ControlResourceAccessError::UnsupportedFactoryTag {
            factory_tag: device.factory_tag,
        });
    }
    let coefficients =
        device
            .coefficient_bits
            .as_ref()
            .ok_or(ControlResourceAccessError::UnsupportedField {
                factory_tag: device.factory_tag,
                field: "coefficient table",
            })?;
    if accumulated_map_count > row_states.len() {
        row_states
            .try_reserve_exact(accumulated_map_count - row_states.len())
            .map_err(|_| ControlResourceAccessError::UnsupportedField {
                factory_tag: device.factory_tag,
                field: "weapon map state +0x12c",
            })?;
    }

    // The first getter runs before the charge and map-state writes.
    fparkan_x87::control::resource_value_on_stack(
        stack,
        device.key,
        1,
        coefficients,
        0,
        |_, _, _, _| unreachable!("selector 1 has no nested query"),
    );
    device.weapon_charge_bits = Some(stack.fstp_m32());
    row_states.clear();
    row_states.resize(accumulated_map_count, 0);

    // The second getter sees the new charge and cleared rows, with old ammo.
    fparkan_x87::control::resource_value_on_stack(
        stack,
        device.key,
        0,
        coefficients,
        0,
        |_, _, _, _| unreachable!("selector 0 has no nested query"),
    );
    let rounds = stack.fistp_m64() as i32;
    device.weapon_rounds = u32::try_from(rounds).ok();
    Ok(rounds)
}

#[cfg(test)]
mod tests;
