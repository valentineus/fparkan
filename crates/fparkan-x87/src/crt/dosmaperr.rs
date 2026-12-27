// Shared CRT _dosmaperr, Terrain.dll RVA 0x6004f and Ngi32.dll RVA 0x2cbc2.
// The two routines and their 45 mapping pairs match after relocation.
const MAPPING: [(u32, u32); 45] = [
    (1, 22),
    (2, 2),
    (3, 2),
    (4, 24),
    (5, 13),
    (6, 9),
    (7, 12),
    (8, 12),
    (9, 12),
    (10, 7),
    (11, 8),
    (12, 22),
    (13, 22),
    (15, 2),
    (16, 13),
    (17, 18),
    (18, 2),
    (33, 13),
    (53, 2),
    (65, 13),
    (67, 2),
    (80, 17),
    (82, 13),
    (83, 13),
    (87, 22),
    (89, 11),
    (108, 13),
    (109, 32),
    (112, 28),
    (114, 9),
    (6, 22),
    (128, 10),
    (129, 10),
    (130, 9),
    (131, 22),
    (132, 13),
    (145, 41),
    (158, 13),
    (161, 2),
    (164, 11),
    (167, 13),
    (183, 17),
    (206, 2),
    (215, 11),
    (1816, 12),
];

/// Writes the module's _doserrno and errno cells. Returns the observed EAX.
/// `table_end` is the address immediately after that module's mapping table.
/// On a miss the original leaves this address in EAX, including on range hits.
pub fn dosmaperr(error: u32, table_end: u32, errno: &mut u32, doserrno: &mut u32) -> u32 {
    *doserrno = error;
    for (win32, mapped) in MAPPING {
        if error == win32 {
            *errno = mapped;
            return mapped;
        }
    }
    *errno = if (0x13..=0x24).contains(&error) {
        13
    } else if (0xbc..=0xca).contains(&error) {
        8
    } else {
        22
    };
    table_end
}

#[cfg(test)]
mod tests;
