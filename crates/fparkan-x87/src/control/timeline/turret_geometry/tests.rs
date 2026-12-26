use super::*;

mod oracle;

#[test]
fn pose_matrix_matches_native_quaternion_and_body_product() {
    let quaternion = [0x3e80_0000, 0xbe00_0000, 0x3f00_0000, 0x3f40_0000];
    let body = [
        0x3fa0_0000,
        0x3e00_0000,
        0xbf00_0000,
        0x4000_0000,
        0x3ec0_0000,
        0x3f60_0000,
        0x3f00_0000,
        0xc040_0000,
        0x3e80_0000,
        0xbe80_0000,
        0x3f80_0000,
        0x3fbb_1234,
        0,
        0,
        0,
        0x3f80_0000,
    ];
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let matrix = pose_matrix_15f20(quaternion, &body, &mut mxcsr, &mut stack);
    assert_eq!(
        matrix,
        [
            0xbf78_0000,
            0xbe9a_0000,
            0xbed4_0000,
            0x4000_0000,
            0x3e50_0000,
            0xbf2b_0000,
            0xbf00_0000,
            0xc040_0000,
            0x3e60_0000,
            0xbf46_0000,
            0x3f28_0000,
            0x3fbb_1234,
            0,
            0,
            0,
            0x3f80_0000,
        ],
    );
    assert_eq!(stack.status, 0);
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    assert_eq!(mxcsr, 0x1f80);

    let mut point = [0x3f80_0000, 0xbf80_0000, 0x3f00_0000];
    point_in_pose_space(&matrix, &mut point, &mut mxcsr);
    assert_eq!(point, [0x3f95_1405, 0xbe95_3fb0, 0xbf9b_c3f2]);
    assert_eq!(mxcsr, 0x1fa0);
}
