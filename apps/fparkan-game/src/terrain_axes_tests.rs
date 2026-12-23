use super::{LegacyD3d7Projection, PreviewCameraFrame, RawCameraTransform, VulkanStaticCamera};

// GOG Ngi32.dll bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5,
// RVA 0x9450, reached from 0x7170 with EDX=b.
const VECTORS: &str = "\
00002628 3f851eb8 00000000 00000000 00000320 00000258 b33bbd2e bf800000 00000000 43fa2492 3f800000 b33bbd2e 00000000 443bf497 00000000 00000000 3f800000 423d0506 00000000 00000000 00000000 3f800000 43fa2492 443bf497 423d0506 3f800000 333bbd2e 80000000 00000000 00000000 3f800000 b33bbd2e 3f800000 00000000\n\
00005bd9 3fa66666 00000000 00000000 00000320 00000258 3ef2827f bf617577 bc042848 43df2bbe 3f6160a6 3ef298b8 bc7812c0 443e3db9 3c8c8776 389370b4 3f7ff182 402387e8 00000000 00000000 00000000 3f800000 43df2bbe 443e3db9 402387e8 3f617577 bef298b8 b89370b4 bc042848 bc7812c0 3f7ff182 3ef2827f 3f6160a6 3c8c8776\n\
00006b38 3fa78d36 0000000b 0000018a 000000ab 0000022a 3f6b588e 3ec3effb bdbb793b 43f44711 bec2fc40 3f6c7ebd 3d1b52a6 4439d899 3dcaef79 80000000 3f7eb961 40c16a88 00000000 00000000 00000000 3f800000 43f44711 4439d899 40c16a88 bec3effb bf6c7ebd 00000000 bdbb793b 3d1b52a6 3f7eb961 3f6b588e bec2fc40 3dcaef79\n\
00000000 3fa66666 00000000 00000000 00000500 00000400 00000001 80000001 00000000 80000000 80000000 00000000 80000000 00000002 00000000 3f800000 80000002 41f00000 00000000 00000000 00000000 3f800000 80000000 00000002 41f00000 00000001 80000000 bf800000 00000000 80000000 80000002 00000001 80000000 00000000";

fn row(line: &str) -> [u32; 34] {
    line.split_whitespace()
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

fn inputs(row: &[u32; 34]) -> (RawCameraTransform, LegacyD3d7Projection) {
    let viewport: [u32; 4] = row[2..6].try_into().unwrap();
    (
        RawCameraTransform {
            words: row[6..22].try_into().unwrap(),
        },
        LegacyD3d7Projection {
            viewport: viewport.map(|value| value as i32),
            near_plane: 0.5,
            far_plane: 700.0,
            field_of_view_radians: f32::from_bits(row[1]),
        },
    )
}

fn check_axes(frame: PreviewCameraFrame, row: &[u32; 34]) {
    let label = row[0];
    assert_eq!(
        frame.position.map(f32::to_bits),
        row[22..25],
        "line {label:#x}: eye"
    );
    assert_eq!(
        frame.right.map(f32::to_bits),
        row[25..28],
        "line {label:#x}: right"
    );
    assert_eq!(
        frame.up.map(f32::to_bits),
        row[28..31],
        "line {label:#x}: up"
    );
    assert_eq!(
        frame.forward.map(f32::to_bits),
        row[31..34],
        "line {label:#x}: forward"
    );
    let (q, fov) = frame.raw_sample.unwrap();
    assert_eq!(q.words, row[6..22], "line {label:#x}: Q");
    assert_eq!(fov.to_bits(), row[1], "line {label:#x}: FOV");
    assert_eq!(
        frame.near_plane.to_bits(),
        0.5f32.to_bits(),
        "line {label:#x}: near"
    );
    assert_eq!(
        frame.far_plane.to_bits(),
        700.0f32.to_bits(),
        "line {label:#x}: far"
    );
}

fn verify_live(row: &[u32; 34]) -> PreviewCameraFrame {
    let (transform, projection) = inputs(row);
    let [left, top, right, bottom] = projection.viewport;
    let aspect = (right - left) as f32 / (bottom - top) as f32;
    let live = PreviewCameraFrame::from_terrain_sample(transform, projection)
        .unwrap_or_else(|| panic!("line {:#x}: rejected live camera", row[0]));
    check_axes(live, row);
    assert!(live.preview_clip.is_none());
    let vertical_fov = 2.0 * ((projection.field_of_view_radians * 0.5).tan() / aspect).atan();
    assert_eq!(live.vertical_fov.to_bits(), vertical_fov.to_bits());
    let resized_aspect = 16.0 / 9.0;
    let resized = live.with_aspect(aspect, resized_aspect);
    check_axes(resized, row);
    assert!(resized.preview_clip.is_none());
    let resized_fov = 2.0 * ((vertical_fov * 0.5).tan() * aspect / resized_aspect).atan();
    assert_eq!(resized.vertical_fov.to_bits(), resized_fov.to_bits());
    live
}

#[test]
fn terrain_camera_axes_match_original() {
    for vector in VECTORS.lines().map(row) {
        let live = verify_live(&vector);
        let (transform, projection) = inputs(&vector);
        let expected = VulkanStaticCamera::from_legacy_d3d7(transform, projection).unwrap();
        let captured = PreviewCameraFrame::from_legacy_d3d7(transform, projection).unwrap();
        check_axes(captured, &vector);
        assert_eq!(
            captured.preview_clip.unwrap().map(f32::to_bits),
            expected.clip_from_world.map(f32::to_bits)
        );
        assert!(live.preview_clip.is_none());
        let [left, top, right, bottom] = projection.viewport;
        let viewport = [(right - left) as f32, (bottom - top) as f32];
        let resized = captured.with_aspect(viewport[0] / viewport[1], 16.0 / 9.0);
        check_axes(resized, &vector);
        assert!(resized.preview_clip.is_some());

        let expected_diagnostic = VulkanStaticCamera::from_legacy_d3d7(
            transform,
            LegacyD3d7Projection {
                viewport: [0, 0, right - left, bottom - top],
                ..projection
            },
        )
        .unwrap();
        assert_eq!(
            live.diagnostic_clip(viewport).unwrap().map(f32::to_bits),
            expected_diagnostic.clip_from_world.map(f32::to_bits)
        );
        // A different requested viewport still uses the existing captured clip.
        assert_eq!(
            captured
                .diagnostic_clip([1920.0, 1080.0])
                .unwrap()
                .map(f32::to_bits),
            expected.clip_from_world.map(f32::to_bits)
        );
        assert!(live.preview_clip.is_none());
    }
}

#[test]
fn terrain_camera_axes_keep_input_validation() {
    let (transform, projection) = inputs(&row(VECTORS.lines().next().unwrap()));
    for i in 12..15 {
        for sign in [0, 0x8000_0000] {
            let mut q = transform;
            q.words[i] = f32::EPSILON.to_bits() | sign;
            assert!(PreviewCameraFrame::from_terrain_sample(q, projection).is_some());
            q.words[i] = (f32::EPSILON.to_bits() + 1) | sign;
            assert!(PreviewCameraFrame::from_terrain_sample(q, projection).is_none());
        }
    }
    for sign in [-1.0, 1.0] {
        let mut q = transform;
        q.words[15] = (1.0 + sign * f32::EPSILON).to_bits();
        assert!(PreviewCameraFrame::from_terrain_sample(q, projection).is_some());
        q.words[15] = (1.0 + sign * 2.0 * f32::EPSILON).to_bits();
        assert!(PreviewCameraFrame::from_terrain_sample(q, projection).is_none());
    }
    for i in 0..16 {
        for bad in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            let mut q = transform;
            q.words[i] = bad.to_bits();
            assert!(PreviewCameraFrame::from_terrain_sample(q, projection).is_none());
        }
    }
    for viewport in [
        [0, 0, 0, 480],
        [0, 0, 640, 0],
        [100, 0, 99, 480],
        [0, 10, 640, 9],
        [i32::MIN, 0, i32::MAX, 480],
        [0, i32::MIN, 640, i32::MAX],
    ] {
        assert!(PreviewCameraFrame::from_terrain_sample(
            transform,
            LegacyD3d7Projection {
                viewport,
                ..projection
            }
        )
        .is_none());
    }
    for fov in [
        0.0,
        -1.0,
        std::f32::consts::PI,
        f32::INFINITY,
        f32::NAN,
        f32::from_bits(1),
    ] {
        assert!(PreviewCameraFrame::from_terrain_sample(
            transform,
            LegacyD3d7Projection {
                field_of_view_radians: fov,
                ..projection
            }
        )
        .is_none());
    }
    for near in [0.0, -1.0, projection.far_plane, f32::INFINITY, f32::NAN] {
        assert!(PreviewCameraFrame::from_terrain_sample(
            transform,
            LegacyD3d7Projection {
                near_plane: near,
                ..projection
            }
        )
        .is_none());
    }
    for far in [0.0, projection.near_plane, f32::INFINITY, f32::NAN] {
        assert!(PreviewCameraFrame::from_terrain_sample(
            transform,
            LegacyD3d7Projection {
                far_plane: far,
                ..projection
            }
        )
        .is_none());
    }
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x7170")]
fn terrain_camera_axes_have_no_static_clip() {
    let (transform, projection) = inputs(&row(VECTORS.lines().next().unwrap()));
    PreviewCameraFrame::from_terrain_sample(transform, projection)
        .unwrap()
        .vulkan_camera();
}

#[test]
#[ignore = "requires the original GOG camera capture s7l5-axes.hex"]
fn terrain_axes_live_matches_original() {
    let path = std::env::var_os("FPARKAN_TERRAIN_AXES_LIVE").expect("FPARKAN_TERRAIN_AXES_LIVE");
    let data = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for vector in data.lines().map(row) {
        verify_live(&vector);
        count += 1;
    }
    assert_eq!(count, 102);
    println!("{count} GOG Ngi32.dll RVA 0x9450 axes sets, including resize");
}
