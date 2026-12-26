use super::{WeaponFireArithmetic, WeaponFireError, WeaponFireHost};

/// Control.dll RVA 0x221e0. The component key's first physical match contributes
/// its ordinal. A miss contributes the count, and signed offsets wrap as words.
pub fn prepare_effect_221e0<H: WeaponFireHost>(
    host: &mut H,
    device: H::Device,
    group: i32,
    arithmetic: &mut WeaponFireArithmetic<'_>,
) -> Result<(), WeaponFireError<H::Error>> {
    if group == -1 {
        return Ok(());
    }
    let owner = host.owner(device).map_err(WeaponFireError::Host)?;
    let keys = host.effect_keys(owner).map_err(WeaponFireError::Host)?;
    let position = if keys.is_empty() {
        0
    } else {
        let key = host
            .effect_group_key(device)
            .map_err(WeaponFireError::Host)?;
        keys.iter()
            .position(|candidate| *candidate == key)
            .unwrap_or(keys.len()) as u32
    };
    host.effect_2800(owner, position.wrapping_add(group as u32), arithmetic)
        .map_err(WeaponFireError::Host)
}
