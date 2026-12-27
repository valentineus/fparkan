//! Control's local query on the owner +0x14 interface.

/// Control.dll RVA 0x76f0. The return word and output slot are independent.
/// `interface` is the 32-bit address of owner +0x14, and `field_38` is
/// the word at interface +0x38. Unhandled selectors leave `output` intact.
pub fn query_owner_76f0(interface: u32, selector: u32, field_38: u32, output: &mut u32) -> u32 {
    match selector {
        0 | 0xa => {
            *output = interface.wrapping_sub(0x14);
            1
        }
        7 => {
            *output = field_38;
            u32::from(field_38 != 0)
        }
        0x16 | 0x26 | 0x202 | 0x204 => {
            let adjustment = match selector {
                0x16 => 0x10,
                0x26 => 4,
                0x202 => 0xc,
                0x204 => 8,
                _ => unreachable!(),
            };
            *output = if interface == 0x14 {
                0
            } else {
                interface.wrapping_sub(adjustment)
            };
            1
        }
        _ => u32::from(field_38 != 0),
    }
}

#[cfg(test)]
mod tests;
