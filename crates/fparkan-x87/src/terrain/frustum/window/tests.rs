use super::*;

// Terrain.dll af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead,
// RVA 0x578d0, s7l3-run.cpp::columnR and s7l3-column.txt.
#[test]
fn column_578d0_matches_original() {
    let matrix = [
        0x3f800000, 0x7f812345, 0x80000000, 0x00000001, 0xbf000000, 0xff800000, 0x7fc12345,
        0x80000000, 0x41a00000, 0x80000001, 0x7f7fffff, 0x40000000, 0, 0, 0, 0,
    ];
    let cases = [
        (
            [0x3f800000, 0xbf000000, 0x41a00000],
            0x0000,
            0x0000_4003_a000_0000_0000_0000_u128,
        ),
        (
            [0x7fc12345, 0xff800000, 0x80000001],
            0x0003,
            0x0000_bf6a_8000_0000_0000_0000,
        ),
        (
            [0x80000000, 0x7fc12345, 0x7f7fffff],
            0x0000,
            0x0000_407e_ffff_ff00_0000_0000,
        ),
        (
            [0x00000001, 0x80000000, 0x40000000],
            0x0002,
            0x0000_4000_8000_0000_0000_0000,
        ),
    ];
    let out = 0x1234_5678;
    for (column, (expected, status, last)) in cases.into_iter().enumerate() {
        let mut stack = X87Stack::EMPTY;
        let mut dst = [0; 3];
        let eax = column_578d0(&mut stack, &mut dst, out, &matrix, column as u32);
        assert_eq!(eax, out, "column {column}");
        assert_eq!(dst, expected, "column {column}");
        assert_eq!(stack.status, status, "column {column}");
        assert_eq!(stack.tags, 0xffff, "column {column}");
        let mut expected_st = [[0; 10]; 8];
        expected_st[7].copy_from_slice(&last.to_le_bytes()[..10]);
        assert_eq!(stack.st, expected_st, "column {column}");
    }
}
