//! World3D.dll's case-insensitive ASCII profile token lookups.

fn c_string(bytes: &[u8]) -> &[u8] {
    &bytes[..bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len())]
}

fn lookup(bytes: &[u8], names: &[(&[u8], u32)]) -> Option<u32> {
    names
        .iter()
        .find_map(|&(name, value)| bytes.eq_ignore_ascii_case(name).then_some(value))
}

// D600's final branch calls the original 32-bit decimal conversion.
fn decimal_word(bytes: &[u8]) -> u32 {
    let mut bytes = bytes;
    while bytes
        .first()
        .is_some_and(|b| *b == b' ' || (b'\t'..=b'\r').contains(b))
    {
        bytes = &bytes[1..];
    }
    let negative = bytes.first() == Some(&b'-');
    if negative || bytes.first() == Some(&b'+') {
        bytes = &bytes[1..];
    }
    let mut value = 0u32;
    for &byte in bytes {
        if !byte.is_ascii_digit() {
            break;
        }
        value = value.wrapping_mul(10).wrapping_add(u32::from(byte - b'0'));
    }
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// World3D.dll RVA 0xc130. Unknown device classes return zero.
pub fn manual_device_class_c130(bytes: &[u8]) -> u32 {
    let bytes = c_string(bytes);
    let classes: &[(&[u8], u32)] = &[
        (b"CICLS_TURRET", 1),
        (b"CICLS_MULTIGUN", 2),
        (b"CICLS_SIMPLE", 3),
        (b"CICLS_CAMERA", 4),
        (b"CICLS_ENGINE", 5),
        (b"CICLS_RADAR", 8),
        (b"CICLS_FIGHTSHIELD", 9),
        (b"CICLS_DETECTSHIELD", 10),
        (b"CICLS_ELEVATOR", 11),
        (b"CICLS_DOOR", 12),
        (b"CICLS_COMPUTER", 13),
        (b"CICLS_POWERSTOR", 19),
    ];
    if let Some(class) = lookup(bytes, classes) {
        return class;
    }
    // The repair-system comparison is the final branch at 0xc248.
    if bytes.eq_ignore_ascii_case(b"CICLS_REPAIRSYS") {
        15
    } else {
        0
    }
}

/// World3D.dll RVA 0xd7b0. Unknown commands return zero.
pub fn manual_command_d7b0(bytes: &[u8]) -> u32 {
    const COMMANDS: &[(&[u8], u32)] = &[
        (b"MCMD_DUMMY", 0),
        (b"MCMD_STATE", 1),
        (b"MCMD_ROTATE_X", 2),
        (b"MCMD_ROTATE_Y", 3),
        (b"MCMD_ROTATE_Z", 4),
        (b"MCMD_ANGLE_X", 5),
        (b"MCMD_ANGLE_Y", 6),
        (b"MCMD_FORWARD", 7),
        (b"MCMD_BACK", 8),
        (b"MCMD_LEFT", 9),
        (b"MCMD_RIGHT", 10),
        (b"MCMD_UP", 11),
        (b"MCMD_DOWN", 12),
        (b"MCMD_SELECT", 13),
        (b"MCMD_SELECT_NEXT", 14),
        (b"MCMD_TABLE", 15),
        (b"MCMD_ANGLE_Z", 16),
        (b"MCMD_MISSILE", 17),
        (b"MCMD_FIRE_ALL", 18),
        (b"MCMD_WALK_F", 19),
        (b"MCMD_WALK_B", 20),
        (b"MCMD_LOCK", 21),
    ];
    lookup(c_string(bytes), COMMANDS).unwrap_or(0)
}

/// World3D.dll RVA 0xd600. Options share bit values across command families.
pub fn manual_option_d600(bytes: &[u8]) -> u32 {
    const OPTIONS: &[(&[u8], u32)] = &[
        (b"CIS_SWITCHOFF", 0),
        (b"CIS_SWITCHON", 0x20),
        (b"CIS_SWITCH_INV", 0x40),
        (b"CIS_CONTINUEFIGHT", 0x100),
        (b"CIS_SINGLEFIGHT", 0x200),
        (b"CIS_GROUPFIGHT", 0x400),
        (b"CIS_TURRETCONTROL", 0x100),
        (b"CIS_MANUALCONTROL", 0x200),
        (b"CIS_INFRARED_ON", 0x1000),
        (b"CIS_INFRARED_OFF", 0x2000),
        (b"CIS_INFRARED_INV", 0x4000),
        (b"CIS_ANGLETRACE", 0x100),
        (b"CIS_MANUALTRACE", 0x200),
        (b"CIS_POINTTRACE", 0x400),
        (b"MAN_WRAP", 0),
        (b"MAN_NOTWRAP", 1),
        (b"CIS_CHAMELEON_INV", 0x4000),
    ];
    let bytes = c_string(bytes);
    lookup(bytes, OPTIONS).unwrap_or_else(|| decimal_word(bytes))
}

/// World3D.dll RVA 0xc280. Unknown keyboard names return 0xffffffff.
pub fn keyboard_scan_c280(bytes: &[u8]) -> u32 {
    let bytes = c_string(bytes);
    let Some(prefix) = bytes.get(..5) else {
        return u32::MAX;
    };
    if !prefix.eq_ignore_ascii_case(b"SCAN_") {
        return u32::MAX;
    }
    let name = &bytes[5..];

    if let [letter] = name {
        let letter = letter.to_ascii_uppercase();
        for (row, first) in [
            (b"QWERTYUIOP".as_slice(), 0x10),
            (b"ASDFGHJKL".as_slice(), 0x1e),
            (b"ZXCVBNM".as_slice(), 0x2c),
        ] {
            if let Some(index) = row.iter().position(|&key| key == letter) {
                return first + index as u32;
            }
        }
    }
    if let [group, b'_', digit @ b'0'..=b'9'] = name {
        let digit = usize::from(*digit - b'0');
        match group.to_ascii_uppercase() {
            b'W' => return if digit == 0 { 0x0b } else { digit as u32 + 1 },
            b'G' => return [0x52, 0x4f, 0x50, 0x51, 0x4b, 0x4c, 0x4d, 0x47, 0x48, 0x49][digit],
            _ => {}
        }
    }
    if name.len() == 2 && name[0].eq_ignore_ascii_case(&b'F') && (b'1'..=b'9').contains(&name[1]) {
        return 0x3b + u32::from(name[1] - b'1');
    }
    // Names whose native scan codes do not follow the letter and digit rows.
    const KEYS: &[(&[u8], u32)] = &[
        (b"NULL", 0),
        (b"ESC", 0x01),
        (b"W_SUB", 0x0c),
        (b"W_PLUS", 0x0d),
        (b"BS", 0x0e),
        (b"TAB", 0x0f),
        (b"LBRACKET", 0x1a),
        (b"RBRACKET", 0x1b),
        (b"W_ENTER", 0x1c),
        (b"LCTRL", 0x1d),
        (b"SEMIDOT", 0x27),
        (b"QUOTE", 0x28),
        (b"TILDA", 0x29),
        (b"LSHIFT", 0x2a),
        (b"BSLASH", 0x2b),
        (b"COMMA", 0x33),
        (b"DOT", 0x34),
        (b"SLASH", 0x35),
        (b"RSHIFT", 0x36),
        (b"G_ASTERISK", 0x37),
        (b"BLANK", 0x39),
        (b"CAPS", 0x3a),
        (b"F10", 0x44),
        (b"PAUSE", 0x45),
        (b"SLOCK", 0x46),
        (b"G_SUB", 0x4a),
        (b"G_PLUS", 0x4e),
        (b"W_DEL", 0x53),
        (b"F11", 0x57),
        (b"F12", 0x58),
        (b"G_SLASH", 0x135),
        (b"G_ENTER", 0x11c),
        (b"RCTRL", 0x11d),
        (b"NUMLOCK", 0x145),
        (b"G_HOME", 0x147),
        (b"G_UP", 0x148),
        (b"G_PGUP", 0x149),
        (b"G_LEFT", 0x14b),
        (b"G_RIGHT", 0x14d),
        (b"G_END", 0x14f),
        (b"G_DOWN", 0x150),
        (b"G_PGDN", 0x151),
        (b"G_INS", 0x152),
        (b"G_DEL", 0x153),
    ];
    lookup(name, KEYS).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
