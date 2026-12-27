//! Control.dll physical device links.

/// Control.dll RVA 0x21990. The three arguments are opaque native identities.
/// The receiver must cover the first 0x48 bytes. The return pair is EAX, EDX.
pub fn bind_device_21990(
    device: &mut [u32; 18],
    owner: u32,
    secondary: u32,
    value: u32,
) -> (u32, u32) {
    device[0x3c / 4] = owner;
    device[0x44 / 4] = secondary;
    device[0x40 / 4] = value;
    (value, secondary)
}

#[cfg(test)]
mod tests;
