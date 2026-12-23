use super::*;
use fparkan_terrain::camera_layer::layer_params_28250;
use fparkan_x87::iron3d::instrument::{InstrumentPose, PoseInput, PoseSource};
use fparkan_x87::terrain::buffering_camera;
use fparkan_x87::X87Stack;

const SAME_MATRIX: [u32; 16] = [
    0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000,
];
const OTHER: PoseSource = PoseSource::Other {
    origin: [0, 0xbf800000, 0],
    kind: 4,
};

fn input(source: PoseSource, radius: u32) -> PoseInput {
    PoseInput {
        source,
        center: [0; 3],
        radius,
        inverse: 0x40000000,
        axis_x: [0x3f800000, 0, 0],
        axis_y: [0, 0x3f800000, 0],
    }
}

fn set_second_buffer_planes(ngi: &mut Ngi) {
    let layer = layer_1e940(&ngi.heap, ngi.terrain_buffers.primitive_buffers[1], 0, 0);
    ngi.heap.set_word(layer + 8, 0x41200000, 0);
    ngi.heap.set_word(layer + 0xc, 0x41600000, 0);
}

#[test]
fn terrain_instrument_poses_read_the_last_opened_buffer() {
    // s7j6e-change.txt, the 18 p vectors and the three preceding routes.
    let (mut dx7, mut ngi) = started_layers();
    let shade = ngi.terrain_buffers.shade_71f78;
    let buffers = ngi.terrain_buffers.primitive_buffers;
    let refs = renderer(&ngi)[1];
    set_second_buffer_planes(&mut ngi);
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    assert_eq!(ngi.length_3722c, 0);
    let mut logged = [false; 2];
    let expected = [
        [
            Some((0x40800000, 0x3fa78d36, 0xc0800000)),
            Some((0x40800001, 0x3fa78d36, 0xc0800001)),
            Some((0x40000000, 0x3fa78d36, 0xc0000000)),
        ],
        [
            Some((0x41400000, 0x3ed65566, 0xc1400000)),
            None,
            Some((0x41300000, 0x3e690c83, 0xc1300000)),
        ],
    ];
    for (route, j) in [0, 1, 0].into_iter().enumerate() {
        if j == 0 {
            ngi.prepare_terrain_camera(Some(&MATRIX), FOV, [0, 0, 800, 600], None);
        } else {
            let pair = &mut ngi.terrain_view.instruments[0];
            let mut matrix = MATRIX;
            matrix[3] -= 0x40000;
            pair.owner[0x60 / 4..0xa0 / 4].copy_from_slice(&matrix);
            buffering_camera::camera_set_rect_4efa0(
                &mut pair.component,
                &[0, 0, 256, 273],
                &mut (),
                &mut |_, _, _| panic!("uninitialized instrument camera"),
            );
            buffering_camera::set_fov_4d7b0(
                &mut pair.component,
                0x3fa78d36,
                &mut (),
                &mut |_, _, _| panic!("uninitialized instrument camera"),
            );
        }
        let mut pair = if j == 0 {
            ngi.terrain_view.main
        } else {
            ngi.terrain_view.instruments[0]
        };
        pair.component[0x220 / 4] = buffers[j];
        assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut pair), None);
        pair.component[0x220 / 4] = buffers[1 - j];
        if j == 0 {
            ngi.terrain_view.main = pair;
        } else {
            ngi.terrain_view.instruments[0] = pair;
            let mut main = ngi.terrain_view.main;
            assert_eq!(ngi.submit_camera_pair(&mut dx7, &mut main), refs);
            ngi.terrain_view.main = main;
        }
        assert_eq!(basis(&ngi), MATRIX);
        assert_eq!(ngi.terrain_view.owner_7355c, pair.owner_address);
        assert_eq!(
            [0xc, 0x10, 0xbb8, 0xbcc].map(|offset| ngi.heap.word(shade + offset, 0)),
            [pair.owner_address, buffers[j], pair.component_address, 0]
        );
        // s7j5-active.txt S: querying the selected layers after changing +220
        // reads the saved manager even when the camera now points elsewhere.
        let preserved = ngi.heap.clone();
        for selector in [0, 1, 0x100, 0x80000000] {
            let layer = layer_1e940(&ngi.heap, buffers[j], u32::from(selector != 0), 0);
            assert_eq!(layer_params_28250(&ngi.heap, shade, selector, 0), layer + 4);
        }
        assert_eq!(ngi.heap, preserved);
        let view_log = dx7.view_log.clone();
        for (side, source) in [PoseSource::Same(SAME_MATRIX), OTHER]
            .into_iter()
            .enumerate()
        {
            for (r, radius) in [0x40000000, 0x40000001, 0x3f800000].into_iter().enumerate() {
                let vector = route * 6 + side * 3 + r;
                ngi.mxcsr = 0x1f80;
                let actual = ngi
                    .instrument_pose(
                        &mut dx7,
                        input(source, radius),
                        &mut stack,
                        &mut errno,
                        ["right", "left"][side],
                        Some(4),
                        &mut logged[side],
                    )
                    .unwrap();
                let expected_pose = expected[j][r].map(|(distance, fov, eye)| InstrumentPose {
                    forward: [0, 0x3f800000, 0],
                    distance,
                    fov,
                    matrix: [
                        0, 0xbf7ff800, 0, 0, 0x3f800000, 0, 0x80000000, eye, 0, 0, 0x3f7ff800, 0,
                        0, 0, 0, 0x3f800000,
                    ],
                });
                assert_eq!(actual, expected_pose, "vector {vector:04x}");
                assert_eq!(stack.status, 0x0020, "vector {vector:04x} status");
                assert_eq!(
                    ngi.mxcsr,
                    [0x1f80, 0x1fa0][side],
                    "vector {vector:04x} mxcsr"
                );
                assert_eq!(ngi.length_3722c, 0x3f7ff800, "vector {vector:04x} length");
                assert_eq!(errno, 0, "vector {vector:04x} errno");
                assert_eq!(ngi.heap, preserved, "vector {vector:04x} heap");
                assert_eq!(ngi.terrain_view.owner_7355c, pair.owner_address);
                assert_eq!(renderer(&ngi)[1], refs);
                assert_eq!(dx7.view_log, view_log);
            }
        }
    }
}

#[test]
fn terrain_instrument_left_open_changes_the_right_pose_after_main_restore() {
    let (mut dx7, mut ngi) = started_layers();
    let shade = ngi.terrain_buffers.shade_71f78;
    let buffers = ngi.terrain_buffers.primitive_buffers;
    let refs = renderer(&ngi)[1];
    set_second_buffer_planes(&mut ngi);
    ngi.prepare_terrain_camera(Some(&MATRIX), FOV, [0, 0, 800, 600], None);
    let mut main = ngi.terrain_view.main;
    assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut main), None);
    ngi.terrain_view.main = main;
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0;
    let mut logged = [false; 2];
    let right = input(PoseSource::Same(SAME_MATRIX), 0x40000000);
    let before = ngi.heap.clone();
    dx7.view_log.clear();
    // With no left panel, the right-hand query still sees the main buffer.
    let pose = ngi
        .instrument_pose(
            &mut dx7,
            right,
            &mut stack,
            &mut errno,
            "right",
            Some(4),
            &mut logged[1],
        )
        .unwrap()
        .unwrap();
    assert_eq!((pose.distance, pose.fov), (0x40800000, 0x3fa78d36));
    assert_eq!(ngi.terrain_view.owner_7355c, main.owner_address);
    assert_eq!(ngi.heap, before);
    assert_log(&mut dx7, &[]);

    let left = ngi
        .instrument_pose(
            &mut dx7,
            input(OTHER, 0x40000000),
            &mut stack,
            &mut errno,
            "left",
            Some(4),
            &mut logged[0],
        )
        .unwrap()
        .unwrap();
    assert_eq!((left.distance, left.fov), (0x40800000, 0x3fa78d36));
    ngi.terrain_view.instruments[0].component[0x220 / 4] = buffers[1];
    let mut clears = Vec::new();
    assert!(ngi
        .instrument_view(
            &mut dx7,
            |dx7| dx7,
            |_, _, rect| clears.push(rect),
            0,
            &left.matrix,
            left.fov,
            [0, 0, 256, 273],
            false,
            0,
        )
        .is_none());
    assert_eq!(clears, [Some([0, 0, 256, 273])]);
    assert_eq!(dx7.view_log.iter().filter(|(tag, _)| *tag == 2).count(), 2);
    assert_eq!(basis(&ngi), MATRIX);
    let left = ngi.terrain_view.instruments[0];
    assert_eq!(ngi.terrain_view.owner_7355c, left.owner_address);
    assert_eq!(ngi.heap.word(shade + 0x10, 0), buffers[1]);
    let selected = ngi.heap.clone();
    dx7.view_log.clear();

    let pose = ngi
        .instrument_pose(
            &mut dx7,
            right,
            &mut stack,
            &mut errno,
            "right",
            Some(4),
            &mut logged[1],
        )
        .unwrap()
        .unwrap();
    assert_eq!((pose.distance, pose.fov), (0x41400000, 0x3ed65566));
    let rejected = PoseInput {
        radius: 0x40000001,
        ..right
    };
    assert_eq!(
        ngi.instrument_pose(
            &mut dx7,
            rejected,
            &mut stack,
            &mut errno,
            "right",
            Some(4),
            &mut logged[1],
        )
        .unwrap(),
        None
    );
    assert_log(&mut dx7, &[]);
    assert_eq!(ngi.heap, selected);
    assert_eq!(ngi.terrain_view.owner_7355c, left.owner_address);
    assert_eq!(renderer(&ngi)[1], refs);
}
