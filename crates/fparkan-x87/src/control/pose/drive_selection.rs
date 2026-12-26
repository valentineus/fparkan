//! Control.dll's velocity and support predicates for a physical drive state.

use super::supports::{SupportMember, SupportReference};
use crate::X87Stack;

pub mod queue;
pub mod routes;
pub mod selector;
pub mod weights;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveSelectionError {
    MissingContact { index: u32 },
    MissingReference { index: u32 },
}

/// Control.dll RVA 0x1000. The state contains the 39 DWORDs before its
/// contact-table pointer. References are read only for a contact with a
/// 0x100 or 0x200 flag. A zero count reads neither table.
///
/// # Errors
/// Returns the first missing contact or reference at the point the original
/// would read it. Earlier x87 comparisons remain visible in `stack`.
pub fn drive_state_matches_1000(
    words: &[u32; 39],
    linear: [u32; 3],
    angular: [u32; 3],
    contacts: &[SupportMember],
    references: &[SupportReference],
    count: u32,
    action: u32,
    stack: &mut X87Stack,
) -> Result<bool, DriveSelectionError> {
    const C0: u16 = 0x0100;
    const C0_OR_C3: u16 = 0x4100;
    const AXES: [(u32, usize, usize); 6] = [
        (1, 0x24 / 4, 0x30 / 4),
        (2, 0x28 / 4, 0x34 / 4),
        (4, 0x2c / 4, 0x38 / 4),
        (0x10, 0x3c / 4, 0x48 / 4),
        (0x20, 0x40 / 4, 0x4c / 4),
        (0x40, 0x44 / 4, 0x50 / 4),
    ];
    for (axis, (flag, lower, upper)) in AXES.into_iter().enumerate() {
        if words[0] & flag == 0 {
            continue;
        }
        let velocity = if axis < 3 {
            linear[axis]
        } else {
            angular[axis - 3]
        };
        stack.fld_m32(velocity);
        if stack.fcomp_m32(words[lower]) & C0 != 0 {
            return Ok(false);
        }
        stack.fld_m32(velocity);
        if stack.fcomp_m32(words[upper]) & C0_OR_C3 == 0 {
            return Ok(false);
        }
    }
    for index in 0..count {
        let contact = contacts
            .get(index as usize)
            .ok_or(DriveSelectionError::MissingContact { index })?;
        let flags = contact.words[1];
        if flags & 0x300 != 0 {
            let reference = references
                .get(index as usize)
                .ok_or(DriveSelectionError::MissingReference { index })?;
            let present = (reference.words[0x59 / 4] >> 8) as u8 != 0;
            if (flags & 0x100 != 0 && !present) || (flags & 0x200 != 0 && present) {
                return Ok(false);
            }
        }
    }
    Ok(words[0x94 / 4] != 0 && (words[0x98 / 4] == action || words[0x98 / 4] == u32::MAX))
}

#[cfg(test)]
mod tests;
