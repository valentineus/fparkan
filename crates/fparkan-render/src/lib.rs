#![forbid(unsafe_code)]
//! Camera mathematics and graphics pipeline state.

pub mod cockpit_course;
pub mod cockpit_lighting;
pub mod cockpit_radar;
pub mod designer_lighting;
pub mod model_lod;
pub mod water;

/// A 64-byte transform block returned by the original Terrain camera ABI.
///
/// The original uses two selector-dependent transform pointers.  Their exact
/// matrix convention is still under recovery, so words are deliberately kept
/// losslessly rather than treated as a renderer-ready matrix.  The three
/// translation words have been confirmed at indices 3, 7, and 11.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RawCameraTransform {
    /// The exact 16 little-endian dwords returned by the legacy camera.
    pub words: [u32; 16],
}

impl RawCameraTransform {
    /// Indices of the confirmed X, Y, and Z translation floats.
    pub const TRANSLATION_WORD_INDICES: [usize; 3] = [3, 7, 11];

    /// Returns the confirmed legacy world position (X, Y, Z).
    #[must_use]
    pub fn translation(self) -> [f32; 3] {
        Self::TRANSLATION_WORD_INDICES.map(|index| f32::from_bits(self.words[index]))
    }

    /// Rotates the cockpit view about its up axis, preserving the camera point.
    #[must_use]
    pub fn with_cockpit_yaw(mut self, radians: f32) -> Option<Self> {
        if !radians.is_finite() {
            return None;
        }
        if radians != 0.0 {
            let (sin, cos) = radians.sin_cos();
            for row in self.words[..12].chunks_exact_mut(4) {
                let forward = f32::from_bits(row[0]);
                let lateral = f32::from_bits(row[1]);
                row[0] = (forward * cos + lateral * sin).to_bits();
                row[1] = (lateral * cos - forward * sin).to_bits();
            }
        }
        Some(self)
    }

    /// Rotates a cockpit's forward and up axes about its lateral axis,
    /// preserving the camera point.
    #[must_use]
    pub fn with_cockpit_pitch(mut self, radians: f32) -> Option<Self> {
        if !radians.is_finite() {
            return None;
        }
        if radians != 0.0 {
            let (sin, cos) = radians.sin_cos();
            for row in self.words[..12].chunks_exact_mut(4) {
                let forward = f32::from_bits(row[0]);
                let up = f32::from_bits(row[2]);
                row[0] = (forward * cos + up * sin).to_bits();
                row[2] = (up * cos - forward * sin).to_bits();
            }
        }
        Some(self)
    }

    /// Inverts a finite row-major affine transform without assigning it a
    /// camera-space meaning.
    ///
    /// The legacy SIMD dispatch multiplies these blocks as ordinary row-major
    /// matrices and the confirmed camera samples have translation in the last
    /// column. `Some` therefore means only that this block has a non-singular
    /// affine inverse. Callers must still establish whether it is a
    /// camera-to-world transform before using the result as a view matrix.
    #[must_use]
    pub fn try_inverse_affine_row_major(self) -> Option<[f32; 16]> {
        let matrix = self.words.map(f32::from_bits);
        if !matrix.iter().all(|value| value.is_finite())
            || matrix[12].abs() > f32::EPSILON
            || matrix[13].abs() > f32::EPSILON
            || matrix[14].abs() > f32::EPSILON
            || (matrix[15] - 1.0).abs() > f32::EPSILON
        {
            return None;
        }

        let [m00, m01, m02, _, m10, m11, m12, _, m20, m21, m22, _, _, _, _, _] = matrix;
        let cofactor00 = m11.mul_add(m22, -(m12 * m21));
        let cofactor01 = m02.mul_add(m21, -(m01 * m22));
        let cofactor02 = m01.mul_add(m12, -(m02 * m11));
        let determinant = m00.mul_add(cofactor00, m10.mul_add(cofactor01, m20 * cofactor02));
        if !determinant.is_finite() || determinant == 0.0 {
            return None;
        }

        let inverse_determinant = determinant.recip();
        let inverse = [
            cofactor00 * inverse_determinant,
            m02.mul_add(m21, -(m01 * m22)) * inverse_determinant,
            cofactor02 * inverse_determinant,
            0.0,
            m12.mul_add(m20, -(m10 * m22)) * inverse_determinant,
            m00.mul_add(m22, -(m02 * m20)) * inverse_determinant,
            m02.mul_add(m10, -(m00 * m12)) * inverse_determinant,
            0.0,
            m10.mul_add(m21, -(m11 * m20)) * inverse_determinant,
            m01.mul_add(m20, -(m00 * m21)) * inverse_determinant,
            m00.mul_add(m11, -(m01 * m10)) * inverse_determinant,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
        ];
        let [translation_x, translation_y, translation_z] = self.translation();
        let translation = [
            -(inverse[0].mul_add(
                translation_x,
                inverse[1].mul_add(translation_y, inverse[2] * translation_z),
            )),
            -(inverse[4].mul_add(
                translation_x,
                inverse[5].mul_add(translation_y, inverse[6] * translation_z),
            )),
            -(inverse[8].mul_add(
                translation_x,
                inverse[9].mul_add(translation_y, inverse[10] * translation_z),
            )),
        ];

        Some([
            inverse[0],
            inverse[1],
            inverse[2],
            translation[0],
            inverse[4],
            inverse[5],
            inverse[6],
            translation[1],
            inverse[8],
            inverse[9],
            inverse[10],
            translation[2],
            0.0,
            0.0,
            0.0,
            1.0,
        ])
    }

    /// Validates the input to the Ngi32.dll RVA 0x9450 view conversion while
    /// preserving all sixteen source words.
    ///
    /// Terrain.dll RVA 0x4d3d0 obtains the matrix with selector 2.
    #[must_use]
    pub fn try_view_input(self) -> Option<[f32; 16]> {
        let matrix = self.words.map(f32::from_bits);
        if !matrix.iter().all(|value| value.is_finite())
            || matrix[12].abs() > f32::EPSILON
            || matrix[13].abs() > f32::EPSILON
            || matrix[14].abs() > f32::EPSILON
            || (matrix[15] - 1.0).abs() > f32::EPSILON
        {
            return None;
        }
        Some(matrix)
    }

    /// Computes row-major D3D7 view data using the original renderer's axis
    /// and translation conversion, Ngi32.dll RVA 0x9450.
    #[must_use]
    pub fn try_direct3d7_view_row_major(self) -> Option<[f32; 16]> {
        let matrix = self.try_view_input()?;
        let mut view = [0.0; 16];
        // Independent preview and diagnostic calculation. The live adapter
        // calls 0x9450 from 0x7170 with the renderer's x87 state.
        let mut x87 = fparkan_x87::X87Stack::EMPTY;
        fparkan_x87::ngi32::view_matrix(&mut x87, &matrix, &mut view);
        Some(view)
    }
}

/// Parameters consumed by Ngi32's `Direct3D7` projection-matrix builder.
///
/// These are a separate legacy-renderer boundary from
/// [`RawCameraProjection`]. The latter preserves Terrain's source ABI, while
/// this type records the already-resolved Ngi32 values submitted to `Direct3D7`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LegacyD3d7Projection {
    /// Viewport rectangle as `(left, top, right, bottom)`.
    pub viewport: [i32; 4],
    /// Positive camera near-plane distance.
    pub near_plane: f32,
    /// Camera far-plane distance, greater than [`Self::near_plane`].
    pub far_plane: f32,
    /// Full field-of-view angle in radians.
    pub field_of_view_radians: f32,
}

impl LegacyD3d7Projection {
    /// Validates the inputs to Ngi32.dll RVA 0x7030, perspective mode.
    #[must_use]
    pub fn try_view_extent(self) -> Option<[i32; 2]> {
        let width = self.viewport[2].checked_sub(self.viewport[0])?;
        let height = self.viewport[3].checked_sub(self.viewport[1])?;
        if width <= 0
            || height <= 0
            || !self.near_plane.is_finite()
            || !self.far_plane.is_finite()
            || !self.field_of_view_radians.is_finite()
            || self.near_plane <= 0.0
            || self.far_plane <= self.near_plane
            || self.field_of_view_radians <= 0.0
            || self.field_of_view_radians >= std::f32::consts::PI
        {
            return None;
        }
        Some([width, height])
    }

    /// Computes the Ngi32.dll RVA 0x7030 row-major perspective projection.
    ///
    /// The vertical scale is computed as `(width * cos(fov / 2)) / height`.
    /// The sine supplies the homogeneous W term and scales the depth row.
    #[must_use]
    pub fn try_direct3d7_projection_row_major(self) -> Option<[f32; 16]> {
        self.try_view_extent()?;
        let mut params = [0.0; 8];
        params[0] = self.near_plane;
        params[1] = self.far_plane;
        params[7] = self.field_of_view_radians;
        let mut projection = [0.0; 16];
        let mut inverse_far = 0.0;
        let mut x87 = fparkan_x87::X87Stack::EMPTY;
        fparkan_x87::ngi32::projection_matrix(
            &mut x87,
            self.viewport,
            &params,
            1,
            &mut inverse_far,
            &mut projection,
        );
        projection[10].is_finite().then_some(projection)
    }
}

/// Affine placement inputs consumed by `Iron3D`'s recovered Euler-matrix builder.
///
/// This records the exact matrix construction at `iron3d.dll` RVA `0x36610`.
/// It is intentionally distinct from a mission placement contract: the static
/// trace has not yet proved that TMA's three raw orientation floats reach this
/// builder unchanged for every object category.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LegacyIron3dEulerTransform {
    /// World-space translation passed to the builder.
    pub translation: [f32; 3],
    /// Three angles in the builder's `(x, y, z)` input order, in radians.
    pub orientation_radians: [f32; 3],
}

impl LegacyIron3dEulerTransform {
    /// Reconstructs the builder's finite row-major affine matrix.
    ///
    /// The recovered x87 code evaluates `Rz(z) * Ry(y) * Rx(x)` and writes
    /// translation into the last column. This uses portable `f32` trigonometry;
    /// any future x87-compatibility path must be separately capture-validated.
    #[must_use]
    pub fn try_row_major(self) -> Option<[f32; 16]> {
        if !self
            .translation
            .iter()
            .chain(self.orientation_radians.iter())
            .all(|value| value.is_finite())
        {
            return None;
        }
        let [x, y, z] = self.orientation_radians;
        let (sin_x, cos_x) = x.sin_cos();
        let (sin_y, cos_y) = y.sin_cos();
        let (sin_z, cos_z) = z.sin_cos();
        let [translation_x, translation_y, translation_z] = self.translation;
        let matrix = [
            cos_z * cos_y,
            cos_z * sin_y * sin_x - sin_z * cos_x,
            cos_z * sin_y * cos_x + sin_z * sin_x,
            translation_x,
            sin_z * cos_y,
            sin_z * sin_y * sin_x + cos_z * cos_x,
            sin_z * sin_y * cos_x - cos_z * sin_x,
            translation_y,
            -sin_y,
            cos_y * sin_x,
            cos_y * cos_x,
            translation_z,
            0.0,
            0.0,
            0.0,
            1.0,
        ];
        matrix
            .iter()
            .all(|value| value.is_finite())
            .then_some(matrix)
    }

    /// Applies the recovered rotation after a component-wise local scale.
    ///
    /// This is the affine `R * (scale * point) + translation` convention used
    /// by the static source-world bridge. The original dynamic transform path
    /// needs its own capture evidence before it may replace this static path.
    #[must_use]
    pub fn try_transform_scaled_point(self, point: [f32; 3], scale: [f32; 3]) -> Option<[f32; 3]> {
        if !point
            .iter()
            .chain(scale.iter())
            .all(|value| value.is_finite())
        {
            return None;
        }
        let matrix = self.try_row_major()?;
        let scaled = [
            point[0] * scale[0],
            point[1] * scale[1],
            point[2] * scale[2],
        ];
        let transformed = [
            matrix[0] * scaled[0] + matrix[1] * scaled[1] + matrix[2] * scaled[2] + matrix[3],
            matrix[4] * scaled[0] + matrix[5] * scaled[1] + matrix[6] * scaled[2] + matrix[7],
            matrix[8] * scaled[0] + matrix[9] * scaled[1] + matrix[10] * scaled[2] + matrix[11],
        ];
        transformed
            .iter()
            .all(|value| value.is_finite())
            .then_some(transformed)
    }
}

/// Places a forward-facing cockpit camera at a unit-local point.
#[must_use]
pub fn forward_cockpit_camera(
    unit: LegacyIron3dEulerTransform,
    scale: [f32; 3],
    point: [f32; 3],
) -> Option<RawCameraTransform> {
    let [x, y, z] = unit.try_transform_scaled_point(point, scale)?;
    let m = unit.try_row_major()?;
    // shortcut: neutral view along unit +Y until the turret's look controller is wired.
    Some(RawCameraTransform {
        words: [
            m[1], -m[0], m[2], x, m[5], -m[4], m[6], y, m[9], -m[8], m[10], z, 0.0, 0.0, 0.0, 1.0,
        ]
        .map(f32::to_bits),
    })
}

/// Fixed-function blend behaviour represented without a graphics API type.
///
/// This is the compatibility contract for the native MAT0 pipeline category.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LegacyBlendMode {
    /// Do not blend the fragment with the existing colour.
    #[default]
    Opaque,
    /// Blend using source alpha.
    SourceAlpha,
    /// Add the source-alpha-scaled fragment to the existing colour.
    Additive,
    /// Replace the source factor with zero and use source colour as the
    /// destination factor.
    ZeroSourceColor,
    /// Multiply the source by destination colour and destination by source
    /// colour, matching the native two-colour blend mode.
    DestColorSourceColor,
}

/// Depth-buffer behaviour represented without a graphics API type.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LegacyDepthMode {
    /// No depth attachment is used.
    #[default]
    Disabled,
    /// Test depth and write passing fragments.
    TestWrite,
    /// Test depth without modifying it.
    TestReadOnly,
}

/// Reflects world Z before a row-vector clip transform, preserving points on the plane.
#[must_use]
pub fn reflect_clip_from_world_about_z(matrix: [f32; 16], height: f32) -> Option<[f32; 16]> {
    if !height.is_finite() || !matrix.iter().all(|value| value.is_finite()) {
        return None;
    }
    let mut reflected = matrix;
    for column in 0..4 {
        reflected[8 + column] = -matrix[8 + column];
        reflected[12 + column] = matrix[12 + column] + 2.0 * height * matrix[8 + column];
    }
    reflected
        .iter()
        .all(|value| value.is_finite())
        .then_some(reflected)
}

/// Triangle culling behaviour represented without a graphics API type.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LegacyCullMode {
    /// Keep both front- and back-facing triangles.
    #[default]
    Disabled,
    /// Cull back-facing triangles.
    BackFace,
    /// Cull front-facing triangles.
    FrontFace,
}

/// CPU diffuse alpha for a colourless MSH batch carrying flag `0x0008`.
///
/// `packet_distance` is the native distance to the input packet's first indexed
/// vertex after its object transform, even when that vertex is outside the
/// viewport. Flag `0x0010` takes precedence over `0x0040`.
/// Returns `None` for invalid distance or projection inputs. Callers must keep
/// the material alpha for batches with a type-16 colour stream or without `0x0008`.
#[must_use]
pub fn legacy_msh_portal_alpha(
    batch_flags: u16,
    packet_distance: f32,
    horizontal_fov: f32,
) -> Option<f32> {
    if !packet_distance.is_finite()
        || packet_distance < 0.0
        || !horizontal_fov.is_finite()
        || horizontal_fov <= 0.0
    {
        return None;
    }
    let (distance, near, far, slope) = if batch_flags & 0x0010 != 0 {
        (
            packet_distance.sqrt(),
            2.6 / horizontal_fov,
            7.799_999_7 / horizontal_fov,
            (1.0 / (7.799_999_7 - 2.6)) * horizontal_fov,
        )
    } else if batch_flags & 0x0040 != 0 {
        return Some(0.0);
    } else {
        let near = 75.0 * 1.3;
        let far = 95.0 * 1.3;
        (
            packet_distance,
            horizontal_fov.recip() * near,
            horizontal_fov.recip() * far,
            (1.0 / (far - near)) * horizontal_fov,
        )
    };
    Some(if distance < near {
        0.0
    } else if distance > far {
        1.0
    } else {
        ((distance - near) * slope).clamp(0.0, 1.0)
    })
}

/// Raster depth adjustment applied to one pipeline variant.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LegacyDepthBias {
    /// Preserve the interpolated depth exactly.
    #[default]
    Disabled,
    /// Move projected decals toward the camera so they pass against their
    /// coplanar receiver under a less-or-equal depth test.
    ProjectedDecal,
}

/// Legacy fixed-function state that changes graphics-pipeline structure.
///
/// Alpha reference is deliberately not present: it is dynamic material data,
/// whereas this state records only whether an alpha-test shader variant is used.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LegacyPipelineState {
    /// Colour blend mode.
    pub blend: LegacyBlendMode,
    /// Depth test/write mode.
    pub depth: LegacyDepthMode,
    /// Face culling mode.
    pub cull: LegacyCullMode,
    /// Whether alpha-test shader logic is enabled.
    pub alpha_test: bool,
    /// Raster depth bias for projected decals.
    pub depth_bias: LegacyDepthBias,
}

impl LegacyPipelineState {
    /// Device states 7, 14, 15, 19, 20, 25 and 27 for one immutable pipeline.
    #[must_use]
    pub fn depth_and_blend_states(self) -> [u32; 28] {
        use fparkan_x87::ngi32::state::{get_render_state, set_blend_mode, set_render_state};

        // Seed the device from Ngi32.dll +0x6be0. A cache hit emits no command.
        let mut renderer = [0; 267];
        let mut device = [0; 28];
        for (key, initial) in [(7, 1), (14, 1), (15, 1), (19, 2), (20, 1), (25, 7), (27, 0)] {
            renderer[0x11c / 4 + key] = initial;
            get_render_state(&renderer, key as u32, &mut device[key], key as u32 * 4);
        }
        let mut emit = |key: u32, value, _: &[u32; 267]| {
            device[key as usize] = value;
            0
        };
        // Terrain.dll +0x1d53b and +0x25e4a: packet +0xcc, +0x12c, +0x12d.
        let mode = match self.blend {
            LegacyBlendMode::Opaque => 0,
            LegacyBlendMode::SourceAlpha => 4,
            LegacyBlendMode::Additive => 2,
            LegacyBlendMode::ZeroSourceColor => 3,
            LegacyBlendMode::DestColorSourceColor => 5,
        };
        set_blend_mode(&mut renderer, mode, &mut emit);
        let mut hresult = 0;
        let test = u32::from(self.depth != LegacyDepthMode::Disabled);
        let write = u32::from(self.depth == LegacyDepthMode::TestWrite);
        set_render_state(&mut renderer, true, 0, &mut hresult, 7, test, &mut emit);
        set_render_state(&mut renderer, true, 0, &mut hresult, 14, write, emit);
        device
    }

    /// Applies the native MAT0 pipeline category while retaining the caller's
    /// depth and cull state.
    ///
    /// Categories 0..4 are the complete table recovered from the native
    /// material path. The native table enables `GREATER_EQUAL` alpha testing
    /// for categories 1..4; the alpha reference remains per draw range.
    #[must_use]
    pub const fn with_material_category(self, category: u8) -> Option<Self> {
        let (blend, alpha_test) = match category {
            0 => (LegacyBlendMode::Opaque, false),
            1 => (LegacyBlendMode::SourceAlpha, true),
            2 => (LegacyBlendMode::Additive, true),
            3 => (LegacyBlendMode::ZeroSourceColor, true),
            4 => (LegacyBlendMode::DestColorSourceColor, true),
            _ => return None,
        };
        Some(Self {
            blend,
            alpha_test,
            ..self
        })
    }
}

/// Canonical, backend-neutral key for a graphics-pipeline variant.
///
/// The value is explicitly packed rather than hashed, so captures and caches
/// remain stable across processes and Rust toolchain updates. Bits 0..7 encode
/// blend, depth, cull and alpha-test state; bit 8 distinguishes projected
/// decal depth bias.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PipelineKey(u16);

impl PipelineKey {
    /// Returns the canonical packed representation.
    #[must_use]
    pub const fn packed(self) -> u16 {
        self.0
    }
}

impl From<LegacyPipelineState> for PipelineKey {
    fn from(state: LegacyPipelineState) -> Self {
        let blend = match state.blend {
            LegacyBlendMode::Opaque => 0,
            LegacyBlendMode::SourceAlpha => 1,
            LegacyBlendMode::Additive => 2,
            LegacyBlendMode::ZeroSourceColor => 3,
            LegacyBlendMode::DestColorSourceColor => 4,
        };
        let depth = match state.depth {
            LegacyDepthMode::Disabled => 0,
            LegacyDepthMode::TestWrite => 1,
            LegacyDepthMode::TestReadOnly => 2,
        };
        let cull = match state.cull {
            LegacyCullMode::Disabled => 0,
            LegacyCullMode::BackFace => 1,
            LegacyCullMode::FrontFace => 2,
        };
        let depth_bias = match state.depth_bias {
            LegacyDepthBias::Disabled => 0,
            LegacyDepthBias::ProjectedDecal => 1 << 8,
        };
        Self(blend | (depth << 3) | (cull << 5) | (u16::from(state.alpha_test) << 7) | depth_bias)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_alpha_matches_native_packet_distance_vectors() {
        // GOG Terrain+1B0F0 with its real +246A0/+247B0 packet methods,
        // Ngi32 RSQRTSS dispatch, x87 CW=007F, FOV=1.04.
        for (distance, flags, expected) in [
            (0.499_938_96, 0x18, 0.0),
            (4.999_542, 0x18, 0.0),
            (9.999_084, 0x18, 0.132_426_6),
            (25.000_572, 0x18, 0.500_011_44),
            (59.999_084, 0x18, 1.0),
            (85.012_48, 0x08, 0.0),
            (109.994_125, 0x08, 0.649_765_2),
            (25.000_572, 0x58, 0.500_011_44),
            (110.0, 0x48, 0.0),
        ] {
            let actual = legacy_msh_portal_alpha(flags, distance, 1.04).unwrap();
            assert!(
                (actual - expected).abs() < 0.000_002,
                "{distance}: {actual}"
            );
        }
        assert_eq!(legacy_msh_portal_alpha(8, 60.0, 1.3), Some(0.0));
        assert!((legacy_msh_portal_alpha(8, 85.0, 1.3).unwrap() - 0.5).abs() < 0.000_001);
        assert_eq!(legacy_msh_portal_alpha(8, 110.0, 1.3), Some(1.0));
        for (distance, fov) in [
            (f32::NAN, 1.3),
            (-1.0, 1.3),
            (1.0, 0.0),
            (1.0, f32::INFINITY),
        ] {
            assert_eq!(legacy_msh_portal_alpha(8, distance, fov), None);
        }
    }

    fn multiply_row_major(left: [f32; 16], right: [f32; 16]) -> [f32; 16] {
        let mut result = [0.0; 16];
        for row in 0..4 {
            for column in 0..4 {
                result[row * 4 + column] = (0..4)
                    .map(|index| left[row * 4 + index] * right[index * 4 + column])
                    .sum();
            }
        }
        result
    }

    #[test]
    fn cockpit_point_follows_unit_translation_and_yaw() {
        let unit = LegacyIron3dEulerTransform {
            translation: [10.0, 20.0, 30.0],
            orientation_radians: [0.0, 0.0, std::f32::consts::FRAC_PI_2],
        };
        let camera = forward_cockpit_camera(unit, [1.0, 2.0, 3.0], [0.0, 2.0, 1.0]).unwrap();
        assert_eq!(camera.translation(), [6.0, 20.0, 33.0]);
        let view = camera.try_direct3d7_view_row_major().unwrap();
        assert_eq!(view[2], -1.0);
        assert!(view[6].abs() < 1e-6);
        assert_eq!(view[10], 0.0);
    }

    #[test]
    fn pitching_the_cockpit_preserves_its_origin_and_lateral_axis() {
        let unit = LegacyIron3dEulerTransform {
            translation: [12.0, 3.0, 4.0],
            orientation_radians: [0.0, 0.0, 0.0],
        };
        let camera = forward_cockpit_camera(unit, [1.0; 3], [0.0; 3]).unwrap();
        assert_eq!(camera.with_cockpit_pitch(0.0), Some(camera));
        let tilted = camera
            .with_cockpit_pitch(std::f32::consts::FRAC_PI_2)
            .unwrap();
        assert_eq!(camera.translation(), tilted.translation());
        for axis in [1, 5, 9] {
            assert_eq!(camera.words[axis], tilted.words[axis]);
        }
        let tilted = tilted.words.map(f32::from_bits);
        assert_eq!(tilted[8], 1.0);
        assert!((tilted[6] + 1.0).abs() < 1e-6);
    }

    #[test]
    fn cockpit_offsets_follow_control_camera_axes_in_yaw_then_pitch_order() {
        use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4};

        let unit = LegacyIron3dEulerTransform {
            translation: [20.0, 30.0, 40.0],
            orientation_radians: [0.0; 3],
        };
        let neutral = forward_cockpit_camera(unit, [1.0; 3], [0.0; 3]).unwrap();
        let looked = neutral
            .with_cockpit_yaw(-FRAC_PI_2)
            .unwrap()
            .with_cockpit_pitch(-FRAC_PI_4)
            .unwrap();
        assert_eq!(looked.translation(), neutral.translation());
        let forward = [0, 4, 8].map(|word| f32::from_bits(looked.words[word]));
        for (actual, expected) in forward
            .into_iter()
            .zip([FRAC_1_SQRT_2, 0.0, -FRAC_1_SQRT_2])
        {
            assert!((actual - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn water_reflection_preserves_the_plane_and_reverses_height_before_projection() {
        let matrix = [
            1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0,
        ];
        let reflected = reflect_clip_from_world_about_z(matrix, 150.0).unwrap();
        let project = |m: [f32; 16], p: [f32; 4]| -> [f32; 4] {
            std::array::from_fn(|column| (0..4).map(|row| p[row] * m[row * 4 + column]).sum())
        };
        for z in [125.0, 150.0, 185.0] {
            assert_eq!(
                project(reflected, [7.0, 11.0, z, 1.0]),
                project(matrix, [7.0, 11.0, 300.0 - z, 1.0])
            );
        }
        assert_eq!(
            reflect_clip_from_world_about_z(reflected, 150.0),
            Some(matrix)
        );
        assert!(reflect_clip_from_world_about_z(matrix, f32::NAN).is_none());
        assert!(reflect_clip_from_world_about_z([f32::MAX; 16], f32::MAX).is_none());
    }

    fn assert_matrix_approximately_identity(matrix: [f32; 16]) {
        for (index, value) in matrix.into_iter().enumerate() {
            let expected = if index / 4 == index % 4 { 1.0 } else { 0.0 };
            assert!(
                (value - expected).abs() < 0.000_02,
                "matrix element {index}: expected {expected}, got {value}"
            );
        }
    }

    #[test]
    fn raw_camera_transform_inverts_only_non_singular_affine_blocks() {
        let source = [
            0.0, -1.0, 0.0, 433.544_7, 0.948_985, 0.0, 0.315_322, 652.292_5, -0.315_322, 0.0,
            0.948_985, 10.673_42, 0.0, 0.0, 0.0, 1.0,
        ];
        let transform = RawCameraTransform {
            words: source.map(f32::to_bits),
        };
        let inverse = transform
            .try_inverse_affine_row_major()
            .expect("observed affine transform is invertible");

        assert_matrix_approximately_identity(multiply_row_major(source, inverse));
        assert_matrix_approximately_identity(multiply_row_major(inverse, source));

        let singular = RawCameraTransform { words: [0_u32; 16] };
        assert_eq!(singular.try_inverse_affine_row_major(), None);
    }

    #[test]
    fn raw_camera_transform_reproduces_direct3d7_view_axis_conversion() {
        let transform = RawCameraTransform {
            words: [
                0.0_f32.to_bits(),
                (-1.0_f32).to_bits(),
                0.0_f32.to_bits(),
                10.0_f32.to_bits(),
                1.0_f32.to_bits(),
                0.0_f32.to_bits(),
                0.0_f32.to_bits(),
                20.0_f32.to_bits(),
                0.0_f32.to_bits(),
                0.0_f32.to_bits(),
                1.0_f32.to_bits(),
                30.0_f32.to_bits(),
                0.0_f32.to_bits(),
                0.0_f32.to_bits(),
                0.0_f32.to_bits(),
                1.0_f32.to_bits(),
            ],
        };

        assert_eq!(
            transform.try_direct3d7_view_row_major(),
            Some([
                1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, -10.0, -30.0, -20.0,
                1.0,
            ])
        );
        assert_eq!(
            RawCameraTransform { words: [0_u32; 16] }.try_direct3d7_view_row_major(),
            None
        );
    }

    #[test]
    fn view_translation_matches_ngi32_in_the_factory_scene() {
        // World camera and Ngi32.dll RVA 0x9450, all three sums depend on rounding.
        let camera = RawCameraTransform {
            words: [
                0x3eec70d9, 0xbf62f140, 0xbcf1cab4, 0x43a00000, 0x3f627af3, 0x3eecec55, 0xbd679b18,
                0x44228000, 0x3d82a15a, 0, 0x3f7f7a8d, 0x432f0000, 0, 0, 0, 0x3f800000,
            ],
        };
        let view = camera.try_direct3d7_view_row_major().unwrap();
        assert_eq!(
            view.map(f32::to_bits),
            [
                0x3f62f140, 0xbcf1cab4, 0x3eec70d9, 0, 0xbeecec55, 0xbd679b18, 0x3f627af3, 0,
                0x80000000, 0x3f7f7a8d, 0x3d82a15a, 0, 0x4188d3c0, 0xc30071de, 0xc4377f10,
                0x3f800000,
            ]
        );
    }

    #[test]
    fn raw_camera_view_input_preserves_every_word() {
        // The fourth s7l5-axes vector includes both zeros and denormals.
        let transform = RawCameraTransform {
            words: [
                0x00000001, 0x80000001, 0x00000000, 0x80000000, 0x80000000, 0x00000000, 0x80000000,
                0x00000002, 0x00000000, 0x3f800000, 0x80000002, 0x41f00000, 0x00000000, 0x00000000,
                0x00000000, 0x3f800000,
            ],
        };
        assert_eq!(
            transform.try_view_input().unwrap().map(f32::to_bits),
            transform.words
        );
        for i in 0..16 {
            for word in [0x7f800000, 0xff800000, 0x7fc12345, 0x7f800001] {
                let mut invalid = transform;
                invalid.words[i] = word;
                assert_eq!(invalid.try_view_input(), None, "word {i}: {word:08x}");
                assert_eq!(
                    invalid.try_direct3d7_view_row_major(),
                    None,
                    "word {i}: {word:08x}"
                );
            }
        }
    }

    #[test]
    fn raw_camera_view_input_checks_last_row_at_epsilon_boundaries() {
        let identity = RawCameraTransform {
            words: [
                0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000,
            ],
        };
        let epsilon = f32::EPSILON.to_bits();
        for i in 12..15 {
            for sign in [0, 0x80000000] {
                let mut transform = identity;
                transform.words[i] = epsilon | sign;
                assert_eq!(
                    transform.try_view_input().unwrap().map(f32::to_bits),
                    transform.words
                );
                assert!(transform.try_direct3d7_view_row_major().is_some());
                transform.words[i] = (epsilon + 1) | sign;
                assert_eq!(transform.try_view_input(), None);
                assert_eq!(transform.try_direct3d7_view_row_major(), None);
            }
        }
        for (edge, outside) in [
            (
                (1.0 - f32::EPSILON).to_bits(),
                (1.0 - f32::EPSILON).to_bits() - 1,
            ),
            (
                (1.0 + f32::EPSILON).to_bits(),
                (1.0 + f32::EPSILON).to_bits() + 1,
            ),
        ] {
            let mut transform = identity;
            transform.words[15] = edge;
            assert_eq!(
                transform.try_view_input().unwrap().map(f32::to_bits),
                transform.words
            );
            assert!(transform.try_direct3d7_view_row_major().is_some());
            transform.words[15] = outside;
            assert_eq!(transform.try_view_input(), None);
            assert_eq!(transform.try_direct3d7_view_row_major(), None);
        }
    }

    #[test]
    fn legacy_d3d7_view_extent_checks_rect_and_projection_inputs() {
        let projection = LegacyD3d7Projection {
            viewport: [11, 394, 171, 554],
            near_plane: 0.5,
            far_plane: 700.0,
            field_of_view_radians: 1.3,
        };
        assert_eq!(projection.try_view_extent(), Some([160, 160]));
        assert_eq!(
            LegacyD3d7Projection {
                viewport: [i32::MIN, i32::MIN, -1, -1],
                ..projection
            }
            .try_view_extent(),
            Some([i32::MAX; 2])
        );
        let invalid = |projection: LegacyD3d7Projection| {
            assert_eq!(projection.try_view_extent(), None, "{projection:?}");
            assert_eq!(
                projection.try_direct3d7_projection_row_major(),
                None,
                "{projection:?}"
            );
        };
        for viewport in [
            [0, 0, 0, 1],
            [0, 0, 1, 0],
            [1, 0, 0, 1],
            [0, 1, 1, 0],
            [i32::MIN, 0, 0, 1],
            [0, i32::MIN, 1, 0],
            [i32::MAX, 0, i32::MIN, 1],
            [0, i32::MAX, 1, i32::MIN],
        ] {
            invalid(LegacyD3d7Projection {
                viewport,
                ..projection
            });
        }
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, -0.0, 0.0] {
            invalid(LegacyD3d7Projection {
                near_plane: value,
                ..projection
            });
            invalid(LegacyD3d7Projection {
                far_plane: value,
                ..projection
            });
            invalid(LegacyD3d7Projection {
                field_of_view_radians: value,
                ..projection
            });
        }
        for far_plane in [0.25, 0.5] {
            invalid(LegacyD3d7Projection {
                far_plane,
                ..projection
            });
        }
        for field_of_view_radians in [
            std::f32::consts::PI,
            f32::from_bits(std::f32::consts::PI.to_bits() + 1),
        ] {
            invalid(LegacyD3d7Projection {
                field_of_view_radians,
                ..projection
            });
        }
        for field_of_view_radians in [
            f32::from_bits(1),
            f32::from_bits(std::f32::consts::PI.to_bits() - 1),
        ] {
            assert_eq!(
                LegacyD3d7Projection {
                    near_plane: f32::from_bits(1),
                    far_plane: f32::from_bits(2),
                    field_of_view_radians,
                    ..projection
                }
                .try_view_extent(),
                Some([160, 160])
            );
        }
    }

    #[test]
    fn legacy_d3d7_projection_matches_ngi32() {
        let projection = LegacyD3d7Projection {
            viewport: [0, 0, 1024, 768],
            near_plane: 0.5,
            far_plane: 700.0,
            field_of_view_radians: 1.3,
        };
        let matrix = projection
            .try_direct3d7_projection_row_major()
            .expect("live Ngi32 projection parameters are valid");
        assert_eq!(
            matrix.map(f32::to_bits),
            [
                0x3f4bcc26, 0, 0, 0, 0, 0x3f87dd6f, 0, 0, 0, 0, 0x3f1b09d9, 0x3f1aed7f, 0, 0,
                0xbe9b09d9, 0,
            ]
        );
        let wide = LegacyD3d7Projection {
            viewport: [0, 0, 1366, 768],
            near_plane: 2.75,
            far_plane: 499.75,
            field_of_view_radians: 1.12,
        };
        // Computing the aspect ratio first gives 0x3fc0e44a.
        assert_eq!(
            wide.try_direct3d7_projection_row_major().unwrap()[5].to_bits(),
            0x3fc0e449
        );
        assert_eq!(
            LegacyD3d7Projection {
                viewport: [0, 0, 0, 768],
                ..projection
            }
            .try_direct3d7_projection_row_major(),
            None
        );
    }

    #[test]
    fn iron3d_euler_builder_uses_rz_ry_rx_and_last_column_translation() {
        let matrix = LegacyIron3dEulerTransform {
            translation: [418.103_18, 717.433, 3.040_938_9],
            orientation_radians: [0.0, 0.0, std::f32::consts::FRAC_PI_2],
        }
        .try_row_major()
        .expect("finite recovered builder inputs");

        assert!((matrix[0]).abs() < 0.000_001);
        assert!((matrix[1] + 1.0).abs() < 0.000_001);
        assert!((matrix[4] - 1.0).abs() < 0.000_001);
        assert!((matrix[5]).abs() < 0.000_001);
        assert_eq!(matrix[3], 418.103_18);
        assert_eq!(matrix[7], 717.433);
        assert_eq!(matrix[11], 3.040_938_9);
        assert_eq!(matrix[15], 1.0);
        assert_eq!(
            LegacyIron3dEulerTransform {
                translation: [10.0, 20.0, 30.0],
                orientation_radians: [0.0, 0.0, std::f32::consts::FRAC_PI_2],
            }
            .try_transform_scaled_point([2.0, 3.0, 4.0], [2.0, 1.0, 0.5]),
            Some([7.0, 24.0, 32.0])
        );
        assert_eq!(
            LegacyIron3dEulerTransform {
                translation: [0.0, 0.0, 0.0],
                orientation_radians: [f32::NAN, 0.0, 0.0],
            }
            .try_row_major(),
            None
        );
    }

    #[test]
    fn pipeline_uses_cached_and_emitted_device_states() {
        // Ngi32.dll +0x8680, in MAT0 order. Packet mode 4 is MAT0 category 1.
        let blend = [
            [2, 1, 8, 0, 0],
            [5, 6, 7, 1, 1],
            [5, 2, 7, 1, 1],
            [1, 3, 7, 1, 1],
            [9, 3, 7, 1, 1],
        ];
        for (category, expected) in blend.into_iter().enumerate() {
            for (depth, z) in [
                (LegacyDepthMode::Disabled, [0, 0]),
                (LegacyDepthMode::TestWrite, [1, 1]),
                (LegacyDepthMode::TestReadOnly, [1, 0]),
            ] {
                let state = LegacyPipelineState {
                    depth,
                    ..Default::default()
                }
                .with_material_category(category as u8)
                .unwrap();
                let device = state.depth_and_blend_states();
                assert_eq!([19, 20, 25, 15, 27].map(|key| device[key]), expected);
                assert_eq!([device[7], device[14]], z);
                assert_eq!(device[15] != 0, state.alpha_test);
            }
        }
    }

    #[test]
    fn native_material_categories_preserve_depth_and_cull_state() {
        let base = LegacyPipelineState {
            depth: LegacyDepthMode::TestWrite,
            cull: LegacyCullMode::BackFace,
            ..LegacyPipelineState::default()
        };
        let expected = [
            (LegacyBlendMode::Opaque, false),
            (LegacyBlendMode::SourceAlpha, true),
            (LegacyBlendMode::Additive, true),
            (LegacyBlendMode::ZeroSourceColor, true),
            (LegacyBlendMode::DestColorSourceColor, true),
        ];
        for (category, (blend, alpha_test)) in expected.into_iter().enumerate() {
            let state = base
                .with_material_category(category as u8)
                .expect("native category is represented");
            assert_eq!(state.blend, blend);
            assert_eq!(state.alpha_test, alpha_test);
            assert_eq!(state.depth, base.depth);
            assert_eq!(state.cull, base.cull);
        }
        assert_eq!(base.with_material_category(5), None);
    }

    #[test]
    fn projected_decal_bias_is_a_distinct_preserved_pipeline_state() {
        let ordinary = LegacyPipelineState::default();
        let decal = LegacyPipelineState {
            depth_bias: LegacyDepthBias::ProjectedDecal,
            ..ordinary
        };
        assert_eq!(ordinary.depth_bias, LegacyDepthBias::Disabled);
        assert_ne!(PipelineKey::from(ordinary), PipelineKey::from(decal));
        assert_eq!(
            decal
                .with_material_category(1)
                .expect("native category is represented")
                .depth_bias,
            LegacyDepthBias::ProjectedDecal
        );
    }

    #[test]
    fn native_material_categories_have_distinct_pipeline_keys() {
        let base = LegacyPipelineState {
            depth: LegacyDepthMode::TestWrite,
            ..LegacyPipelineState::default()
        };
        let keys: Vec<_> = (0..=4)
            .map(|category| {
                PipelineKey::from(
                    base.with_material_category(category)
                        .expect("native category is represented"),
                )
            })
            .collect();
        for (index, key) in keys.iter().enumerate() {
            assert!(keys[index + 1..].iter().all(|other| other != key));
        }
    }
}
