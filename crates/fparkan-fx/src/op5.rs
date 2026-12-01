//! Geometry for the swept, two-position layers of an FXID Op5 trail.

use crate::{FxCommand, FxOpcode};

/// One constant-width trail layer, as used by the training lasers.
#[derive(Clone, Copy, Debug)]
pub struct TrailLayer {
    width: f32,
    texture_length: f32,
    segment_spacing: f32,
    pub max_segments: u32,
}

impl TrailLayer {
    /// Decodes the constant-width, full-phase form of the command.
    pub fn from_command(command: &FxCommand, uniform_scale: f32) -> Option<Self> {
        let word = |offset| {
            command
                .raw_body
                .get(offset..offset + 4)
                .and_then(|bytes| bytes.try_into().ok())
                .map(u32::from_le_bytes)
        };
        let read = |offset| word(offset).map(f32::from_bits);
        if command.opcode != FxOpcode::Op5
            || command.native_flag
            || read(0)? != 1.0
            || read(4)? != 0.0
            || read(8)? != 0.0
            || read(12)? != 1.0
            || read(20)? != read(24)?
            || read(36)? != -1.0
        {
            return None;
        }
        let width = read(20)? * uniform_scale;
        let texture_length = read(28)?;
        let segment_spacing = read(32)?;
        let max_segments = word(16)?;
        ([width, texture_length, segment_spacing]
            .into_iter()
            .all(|value| value.is_finite() && value > 0.0)
            && (1..=u32::MAX / 6).contains(&max_segments))
        .then_some(Self {
            width,
            texture_length,
            segment_spacing,
            max_segments,
        })
    }

    /// Builds equal-length trail quads with wrapped longitudinal texture starts.
    pub fn segments(
        self,
        [start, end]: [[f32; 3]; 2],
        camera_forward: [f32; 3],
    ) -> Option<impl ExactSizeIterator<Item = ([[f32; 3]; 4], [f32; 2])>> {
        let [x, y, z]: [f32; 3] = std::array::from_fn(|i| end[i] - start[i]);
        let [cx, cy, cz] = camera_forward;
        let side = [cy * z - cz * y, cz * x - cx * z, cx * y - cy * x];
        let side_length = side[0].hypot(side[1]).hypot(side[2]);
        let length = x.hypot(y).hypot(z);
        if !side_length.is_finite() || side_length <= f32::EPSILON || !length.is_finite() {
            return None;
        }
        let offset = side.map(|value| (value / side_length) * (0.5 * self.width));
        let count = ((length / self.segment_spacing) as u32).clamp(1, self.max_segments);
        let repeat = (length / count as f32) / self.texture_length;
        if !repeat.is_finite() {
            return None;
        }
        let position = move |index: u32| {
            if index == count {
                return end;
            }
            let fraction = index as f32 / count as f32;
            std::array::from_fn(|axis| start[axis] + [x, y, z][axis] * fraction)
        };
        let mut phase = 0.0_f32;
        Some((0..count).map(move |index| {
            let a = position(index);
            let b = position(index + 1);
            let u = phase.fract();
            phase += repeat;
            (
                [
                    std::array::from_fn(|i| a[i] - offset[i]),
                    std::array::from_fn(|i| a[i] + offset[i]),
                    std::array::from_fn(|i| b[i] - offset[i]),
                    std::array::from_fn(|i| b[i] + offset[i]),
                ],
                [u, u + repeat],
            )
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::TrailLayer;

    #[test]
    fn trail_preserves_width_endpoints_and_uv_across_authored_segments() {
        let layer = TrailLayer {
            width: 0.5,
            texture_length: 5.0,
            segment_spacing: 50.0,
            max_segments: 20,
        };
        let along_x = |length| {
            layer
                .segments([[0.0; 3], [length, 0.0, 0.0]], [0.0, 1.0, 0.0])
                .unwrap()
        };
        let (points, uv) = along_x(20.0).next().unwrap();
        assert_eq!(
            points,
            [
                [0.0, 0.0, 0.25],
                [0.0, 0.0, -0.25],
                [20.0, 0.0, 0.25],
                [20.0, 0.0, -0.25]
            ]
        );
        assert_eq!(uv, [0.0, 4.0]);
        assert_eq!(along_x(99.0).len(), 1);
        assert_eq!(along_x(100.0).len(), 2);
        let quads = along_x(166.0).collect::<Vec<_>>();
        assert_eq!(quads.len(), 3);
        assert_eq!(quads[0].0[2..], quads[1].0[..2]);
        assert_eq!(quads[1].1[0], quads[0].1[1].fract());
        assert_eq!(quads[2].0[3], [166.0, 0.0, -0.25]);
        assert_eq!(along_x(1231.0).len(), 20);
        assert!(layer.segments([[0.0; 3]; 2], [1.0, 0.0, 0.0]).is_none());
    }
}
