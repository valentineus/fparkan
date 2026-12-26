//! World3D's joystick scan names.

/// World3D.dll RVA 0xcdb0. Unknown joystick scan names return 0xffffffff.
pub fn joystick_scan_cdb0(bytes: &[u8]) -> u32 {
    let bytes = &bytes[..bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len())];
    let Some(prefix) = bytes.get(..5) else {
        return u32::MAX;
    };
    if !prefix.eq_ignore_ascii_case(b"SCAN_") {
        return u32::MAX;
    }
    let name = &bytes[5..];
    if name.eq_ignore_ascii_case(b"NULL") {
        return 0;
    }
    if let Some(prefix) = name.get(..3) {
        if prefix.eq_ignore_ascii_case(b"JOY") {
            let suffix = &name[3..];
            if let Some(&first @ b'1'..=b'9') = suffix.first() {
                let ordinal = match suffix {
                    [_] => u32::from(first - b'0'),
                    [_, second @ b'0'..=b'9'] => {
                        u32::from(first - b'0') * 10 + u32::from(*second - b'0')
                    }
                    _ => 0,
                };
                if (1..=32).contains(&ordinal) {
                    return 0x204 + ordinal - 1;
                }
            }
            for (index, axis) in [b"_X".as_slice(), b"_Y", b"_Z", b"_R_X", b"_R_Y", b"_R_Z"]
                .into_iter()
                .enumerate()
            {
                if suffix.eq_ignore_ascii_case(axis) {
                    return 0x24e + index as u32;
                }
            }
        }
    }
    if let Some(prefix) = name.get(..4) {
        if prefix.eq_ignore_ascii_case(b"JPOV") {
            if let [hat @ b'1'..=b'4', b'_', angle @ ..] = &name[4..] {
                if (1..=3).contains(&angle.len())
                    && angle.iter().all(u8::is_ascii_digit)
                    && (angle.len() == 1 || angle[0] != b'0')
                {
                    let degrees = angle
                        .iter()
                        .fold(0u32, |value, &digit| value * 10 + u32::from(digit - b'0'));
                    if degrees <= 315 && degrees % 45 == 0 {
                        return 0x226 + 10 * u32::from(*hat - b'1') + degrees / 45;
                    }
                }
            }
        }
    }
    u32::MAX
}

#[cfg(test)]
mod tests;
