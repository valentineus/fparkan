//! The GOG Terrain EMBM reflection and its world-space animation clock.

/// Native default wave tiling across the bounding rectangle of reflective faces.
pub const EMBM_BUMP_TILE: f32 = 100.0;
/// Terrain draws ordinary textured water into its reflection with this alpha.
pub const REFLECTED_WATER_ALPHA: f32 = 0.1;

/// Native packet category 4 enables source-alpha blending without changing depth.
#[must_use]
pub fn legacy_reflected_water_pipeline(
    state: crate::LegacyPipelineState,
) -> crate::LegacyPipelineState {
    crate::LegacyPipelineState {
        blend: crate::LegacyBlendMode::SourceAlpha,
        alpha_test: true,
        ..state
    }
}

/// Square reflection size chosen by Terrain.dll RVA 0x278e0 @0x27fc7..0x27ff7.
#[must_use]
pub fn legacy_embm_reflection_size(extent: [u32; 2]) -> u32 {
    let [width, height] = extent;
    let mut side = 2;
    if width >= 4 {
        let mut eax = 4;
        while eax <= height {
            side = eax;
            eax = side.wrapping_add(side);
            assert_ne!(
                eax, 0,
                "Terrain.dll RVA 0x27fe4: reflection extent loop wrapped"
            );
            if eax > width {
                break;
            }
        }
    }
    side.min(1024)
}

/// Queue clock modulo the native ten-second wave scroll period.
#[must_use]
pub fn legacy_embm_phase(clock_ms: u32) -> f32 {
    (clock_ms % 10_000) as f32 / 10_000.0
}

/// Native reflection coordinates: U reverses world Y and V reverses world X.
#[must_use]
pub fn legacy_embm_uv(world_xy: [f32; 2], bounds: [f32; 4]) -> Option<[f32; 2]> {
    let span = [bounds[2] - bounds[0], bounds[3] - bounds[1]];
    if !world_xy
        .into_iter()
        .chain(bounds)
        .chain(span)
        .all(f32::is_finite)
        || span.iter().any(|&value| value <= 0.0)
    {
        return None;
    }
    Some([
        1.0 - (world_xy[1] - bounds[1]) / span[1],
        1.0 - (world_xy[0] - bounds[0]) / span[0],
    ])
}

/// The EMBM camera looks up from the mirrored eye, with its window on the water rectangle.
/// Terrain.dll+4EFF0 supplies `[min_y-eye_y, min_x-eye_x, span_y, span_x, eye_z-height]`.
/// The ordinary perspective's depth mapping is retained; orthographic inputs use the caller's fallback.
#[must_use]
pub fn legacy_embm_reflection_clip(
    main_clip: [f32; 16],
    eye: [f32; 3],
    height: f32,
    bounds: [f32; 4],
) -> Option<[f32; 16]> {
    let span = [bounds[2] - bounds[0], bounds[3] - bounds[1]];
    let distance = eye[2] - height;
    if !main_clip
        .into_iter()
        .chain(eye)
        .chain([height])
        .chain(bounds)
        .chain(span)
        .all(f32::is_finite)
        || distance <= 0.0
        || span.into_iter().any(|v| v <= 0.0)
    {
        return None;
    }
    let w = [main_clip[3], main_clip[7], main_clip[11]];
    let squared = w.into_iter().map(|v| v * v).sum::<f32>();
    if !squared.is_finite() || squared <= f32::EPSILON {
        return None;
    }
    let depth_a = (main_clip[2] * w[0] + main_clip[6] * w[1] + main_clip[10] * w[2]) / squared;
    // Ngi32+7030 mode 0 uses the same near/far, without mode 1's common sin(FOV/2) scale.
    let depth_b = (main_clip[14] - depth_a * main_clip[15]) / squared.sqrt();
    if !depth_a.is_finite() || !depth_b.is_finite() || depth_a < 1.0 || depth_b >= 0.0 {
        return None;
    }
    let z = 2.0 * height - eye[2];
    let x_scale = -2.0 * distance / span[1];
    let y_scale = -2.0 * distance / span[0];
    let x_shift = 1.0 + 2.0 * (bounds[1] - eye[1]) / span[1];
    let y_shift = 1.0 + 2.0 * (bounds[0] - eye[0]) / span[0];
    let matrix = [
        0.0,
        y_scale,
        0.0,
        0.0,
        x_scale,
        0.0,
        0.0,
        0.0,
        x_shift,
        y_shift,
        depth_a,
        1.0,
        -x_scale * eye[1] - x_shift * z,
        -y_scale * eye[0] - y_shift * z,
        depth_b - depth_a * z,
        -z,
    ];
    matrix.into_iter().all(f32::is_finite).then_some(matrix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflected_water_blends_material_alpha_and_preserves_depth_and_cull() {
        use crate::{LegacyBlendMode, LegacyCullMode, LegacyDepthMode, LegacyPipelineState};
        for depth in [
            LegacyDepthMode::Disabled,
            LegacyDepthMode::TestWrite,
            LegacyDepthMode::TestReadOnly,
        ] {
            let original = LegacyPipelineState {
                depth,
                cull: LegacyCullMode::FrontFace,
                ..LegacyPipelineState::default()
            };
            let fallback = legacy_reflected_water_pipeline(original);
            assert_eq!(fallback.blend, LegacyBlendMode::SourceAlpha);
            assert!(fallback.alpha_test);
            assert_eq!(fallback.depth, original.depth);
            assert_eq!(fallback.cull, original.cull);
        }
        assert_eq!(REFLECTED_WATER_ALPHA.to_bits(), 0x3dcc_cccd);
    }

    #[test]
    fn reflection_size_matches_native_renderer_dimension_vectors() {
        for (extent, expected) in [
            ([1280, 1024], 1024),
            ([1280, 720], 512),
            ([800, 600], 512),
            ([640, 480], 256),
            ([1920, 1080], 1024),
            ([2048, 2048], 1024),
            ([4, 7], 4),
            ([3, 300], 2),
            ([1, 1], 2),
            ([700, 700], 512),
        ] {
            assert_eq!(legacy_embm_reflection_size(extent), expected, "{extent:?}");
        }
        // s7m12-owners.log, each boundary with 8192 in both dimensions.
        for (extent, expected) in [
            (0, 2),
            (1, 2),
            (2, 2),
            (3, 2),
            (4, 4),
            (8, 8),
            (15, 8),
            (16, 16),
            (17, 16),
            (31, 16),
            (32, 32),
            (63, 32),
            (64, 64),
            (127, 64),
            (128, 128),
            (255, 128),
            (256, 256),
            (511, 256),
            (512, 512),
            (1023, 512),
            (1024, 1024),
            (2047, 1024),
            (2048, 1024),
            (4095, 1024),
            (4096, 1024),
            (0x80000000, 1024),
        ] {
            assert_eq!(legacy_embm_reflection_size([8192, extent]), expected);
            assert_eq!(legacy_embm_reflection_size([extent, 8192]), expected);
        }
    }

    #[test]
    #[should_panic(expected = "Terrain.dll RVA 0x27fe4")]
    fn reflection_size_reports_native_wrapping_loop() {
        let _ = legacy_embm_reflection_size([0x80000000; 2]);
    }

    #[test]
    fn shifted_camera_maps_native_water_corners_and_retains_perspective_depth() {
        let projection = crate::LegacyD3d7Projection {
            viewport: [0, 0, 1280, 1024],
            near_plane: 0.5,
            far_plane: 700.0,
            field_of_view_radians: 1.3,
        }
        .try_direct3d7_projection_row_major()
        .unwrap();
        let eye = [1200.0, 800.0, 185.0];
        let mut main = [0.0; 16];
        main[2] = projection[10];
        main[3] = projection[11];
        main[14] = -eye[0] * projection[10] + projection[14];
        main[15] = -eye[0] * projection[11];
        let bounds = [1000.0, 500.0, 1500.0, 1200.0];
        let matrix = legacy_embm_reflection_clip(main, eye, 150.0, bounds).unwrap();
        let project = |point: [f32; 3]| -> [f32; 4] {
            std::array::from_fn(|column| {
                point[0] * matrix[column]
                    + point[1] * matrix[4 + column]
                    + point[2] * matrix[8 + column]
                    + matrix[12 + column]
            })
        };
        for point in [
            [1000.0, 500.0, 150.0],
            [1500.0, 1200.0, 150.0],
            [1125.0, 1025.0, 150.0],
        ] {
            let clip = project(point);
            let expected = legacy_embm_uv([point[0], point[1]], bounds).unwrap();
            for axis in 0..2 {
                assert!((clip[axis] / clip[3] * 0.5 + 0.5 - expected[axis]).abs() < 0.00001);
            }
            assert_eq!(clip[3], 35.0);
        }
        let near = project([1200.0, 800.0, 115.5]);
        assert!((near[2] / near[3]).abs() < 0.001);
        let far = project([1200.0, 800.0, 815.0]);
        assert!((far[2] / far[3] - 1.0).abs() < 0.00001);
        assert!(legacy_embm_reflection_clip([0.0; 16], eye, 150.0, bounds).is_none());
        assert!(legacy_embm_reflection_clip(main, eye, 185.0, bounds).is_none());
        assert!(legacy_embm_reflection_clip(main, eye, 150.0, [1.0; 4]).is_none());
    }

    #[test]
    fn shifted_depth_matches_executed_native_projection_builder() {
        use crate::LegacyD3d7Projection;
        // Ngi32+7030, x87 CW=007F: mode 0 output, including the separate sky range.
        for (near, far, native_a, native_b) in [
            (0.5, 700.0, 1.000_714_8, -0.500_357_4),
            (700.0, 50_000.0, 1.014_198_8, -709.939_15),
            (5.0, 1000.0, 1.005_025_1, -5.025_125_5),
        ] {
            let projection = LegacyD3d7Projection {
                viewport: [0, 0, 800, 600],
                near_plane: near,
                far_plane: far,
                field_of_view_radians: 1.3,
            }
            .try_direct3d7_projection_row_major()
            .unwrap();
            let mut main = [0.0; 16];
            main[2] = projection[10];
            main[3] = projection[11];
            main[14] = projection[14];
            let shifted = legacy_embm_reflection_clip(
                main,
                [0.0, 0.0, 185.0],
                150.0,
                [-200.0, -300.0, 300.0, 400.0],
            )
            .unwrap();
            assert!((shifted[10] - native_a).abs() < 2e-6);
            assert!((shifted[14] + shifted[10] * 115.0 - native_b).abs() < 0.0002);
            assert_eq!(shifted[11], 1.0);
            assert_eq!(shifted[15], -115.0);
        }
    }

    #[test]
    fn wave_clock_wraps_without_float_time_loss() {
        assert_eq!(legacy_embm_phase(0), 0.0);
        assert_eq!(legacy_embm_phase(5_000), 0.5);
        assert_eq!(legacy_embm_phase(10_000), 0.0);
        assert_eq!(legacy_embm_phase(u32::MAX), 0.7295);
    }

    #[test]
    fn mapping_uses_the_reflective_rectangle_and_keeps_axis_order() {
        let bounds = [100.0, 200.0, 300.0, 600.0];
        assert_eq!(legacy_embm_uv([100.0, 200.0], bounds), Some([1.0, 1.0]));
        assert_eq!(legacy_embm_uv([300.0, 600.0], bounds), Some([0.0, 0.0]));
        assert_eq!(legacy_embm_uv([150.0, 500.0], bounds), Some([0.25, 0.75]));
        assert_eq!(legacy_embm_uv([0.0; 2], [1.0; 4]), None);
        assert_eq!(legacy_embm_uv([f32::NAN, 0.0], bounds), None);
    }
}
