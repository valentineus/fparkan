/// Joystick.dll RVA 0x1ad0, SetJoyRange. The device table and the last
/// HRESULT reside at RVAs 0x6374 and 0x6360. The five following arguments
/// come from the original stack. SetProperty is vtable slot +0x18.
#[allow(clippy::too_many_arguments)]
pub fn set_joy_range(
    devices: &[u32],
    last_result: &mut u32,
    index: u32,
    object: u32,
    how: u32,
    minimum: i32,
    maximum: i32,
    mut set_property: impl FnMut(u32, u32, &[u32]) -> u32,
) -> u32 {
    let range = [24, 16, object, how, minimum as u32, maximum as u32];
    let device = *devices
        .get(index as usize)
        .filter(|&&device| device != 0)
        .expect("Joystick.dll RVA 0x1ad0: invalid device");
    *last_result = set_property(device, 4, &range);
    if *last_result != 0 {
        return 0;
    }
    let dead_zone = [20, 16, object, how, 500];
    *last_result = set_property(devices[index as usize], 5, &dead_zone);
    u32::from(*last_result == 0)
}

/// Joystick.dll RVA 0x1b80, GetJoyCaps. Read the 32-bit pointer at RVA
/// 0x6384 without dereferencing the capability table it designates.
pub fn get_joy_caps(caps_address: &u32) -> u32 {
    *caps_address
}

#[cfg(test)]
mod tests;
