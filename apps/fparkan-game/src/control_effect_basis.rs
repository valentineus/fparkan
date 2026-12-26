//! Ordered Control effect placement at scene publication.

use super::{
    control_world_from_effect_with_shift, AmbientEffectGpuSlot, ControlEffectInstanceKey,
    ControlEffectSlot, ControlSoundSlot, LegacyIron3dEulerTransform, PreparedControlPoint,
    VulkanNodePose,
};
use fparkan_x87::{control::camera::points::CameraPoint, X87Stack};
use std::ops::Range;

pub(super) type ControlMatrix = [[f32; 4]; 4];

pub(super) struct ControlEffectArithmetic<'a> {
    stack: &'a mut X87Stack,
    mxcsr: &'a mut u32,
    normalize_cell: &'a mut u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ControlEffectArithmeticSnapshot {
    stack: X87Stack,
    mxcsr: u32,
    normalize_cell: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_arithmetic_restores_on_error_and_keeps_success() {
        let x = CameraPoint {
            node: 0,
            position: [0; 3],
            direction: [0x3f80_0000, 0, 0],
        };
        let z = CameraPoint {
            direction: [0, 0, 0x3f80_0000],
            ..x
        };
        let mut stack = X87Stack::EMPTY;
        stack.st[7] = [0x5a; 10];
        let mut mxcsr = 0x1f80;
        let mut cell = 0x1234_5678;
        let mut arithmetic = ControlEffectArithmetic::from((&mut stack, &mut mxcsr, &mut cell));
        let original = arithmetic.snapshot();
        control_type4_effect_local_matrix([x, z, x], [1.0; 3], [1.0; 3], &mut arithmetic);
        assert_eq!(*arithmetic.normalize_cell, 0x3f7f_f800);
        *arithmetic.mxcsr |= 0x20;
        assert_ne!(arithmetic.snapshot(), original);
        let result: Result<(), String> = finish_factory_effect_arithmetic(
            &mut arithmetic,
            original,
            Err("factory append failed".into()),
        );
        assert!(result.is_err());
        assert_eq!(arithmetic.snapshot(), original);

        control_type4_effect_local_matrix([x, z, x], [1.0; 3], [1.0; 3], &mut arithmetic);
        let written = arithmetic.snapshot();
        assert_ne!(written, original);
        finish_factory_effect_arithmetic(&mut arithmetic, original, Ok(())).unwrap();
        assert_eq!(arithmetic.snapshot(), written);
    }
}

impl ControlEffectArithmetic<'_> {
    pub(super) fn snapshot(&self) -> ControlEffectArithmeticSnapshot {
        ControlEffectArithmeticSnapshot {
            stack: *self.stack,
            mxcsr: *self.mxcsr,
            normalize_cell: *self.normalize_cell,
        }
    }
}

pub(super) fn finish_factory_effect_arithmetic<T>(
    arithmetic: &mut ControlEffectArithmetic<'_>,
    snapshot: ControlEffectArithmeticSnapshot,
    result: Result<T, String>,
) -> Result<T, String> {
    if result.is_err() {
        *arithmetic.stack = snapshot.stack;
        *arithmetic.mxcsr = snapshot.mxcsr;
        *arithmetic.normalize_cell = snapshot.normalize_cell;
    }
    result
}

impl<'a> From<(&'a mut X87Stack, &'a mut u32, &'a mut u32)> for ControlEffectArithmetic<'a> {
    fn from((stack, mxcsr, normalize_cell): (&'a mut X87Stack, &'a mut u32, &'a mut u32)) -> Self {
        Self {
            stack,
            mxcsr,
            normalize_cell,
        }
    }
}

pub(super) fn control_point_words(point: &PreparedControlPoint) -> CameraPoint {
    CameraPoint {
        node: point.raw_signed_field_04 as u32,
        position: point.position.map(f32::to_bits),
        direction: point.direction.map(f32::to_bits),
    }
}

// Control.dll RVA 0x2800, type 4. The three 0x1b4f0 queries share the
// renderer's x87 and Ngi32 state with the remainder of the engine.
pub(super) fn control_type4_local_matrix(
    points: [CameraPoint; 3],
    owner_scale: [f32; 3],
    arithmetic: &mut ControlEffectArithmetic<'_>,
) -> ControlMatrix {
    let words = fparkan_x87::control::effect_basis::placement::type4_matrix_2800(
        arithmetic.stack,
        points,
        owner_scale.map(f32::to_bits),
        arithmetic.mxcsr,
        arithmetic.normalize_cell,
    );
    std::array::from_fn(|row| std::array::from_fn(|column| f32::from_bits(words[row * 4 + column])))
}

pub(super) fn control_type4_effect_local_matrix(
    points: [CameraPoint; 3],
    owner_scale: [f32; 3],
    effect_scale: [f32; 3],
    arithmetic: &mut ControlEffectArithmetic<'_>,
) -> ControlMatrix {
    let mut local = control_type4_local_matrix(points, owner_scale, arithmetic);
    // The Effect header's scale is applied once, after Control's placement.
    for (column, scale) in effect_scale.into_iter().enumerate() {
        for row in &mut local[..3] {
            row[column] *= scale;
        }
    }
    local
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ControlEffectLocal {
    Pending,
    Cpt(ControlMatrix),
    RootScaled(ControlMatrix),
}

impl ControlEffectLocal {
    pub(super) fn world(
        self,
        shift: [f32; 3],
        owner_scale: [f32; 3],
        root: LegacyIron3dEulerTransform,
        mount: Option<VulkanNodePose>,
        node: VulkanNodePose,
    ) -> Option<ControlMatrix> {
        let (local, cpt) = match self {
            Self::Pending => panic!("Control.dll RVA 0x2800: effect basis not published"),
            Self::Cpt(local) => (local, true),
            Self::RootScaled(local) => (local, false),
        };
        control_world_from_effect_with_shift(local, owner_scale, root, mount, node, cpt, shift)
    }
}

/// One row in the original object/component/row build order. No arithmetic
/// state is touched while the CPU scene is prepared on a worker.
pub(super) struct PendingControlEffectBasis {
    pub(super) key: ControlEffectInstanceKey,
    pub(super) points: [CameraPoint; 3],
    pub(super) owner_scale: [f32; 3],
    pub(super) effect_scale: [f32; 3],
    pub(super) root: LegacyIron3dEulerTransform,
    pub(super) mount: Option<VulkanNodePose>,
    pub(super) owner_node_pose: VulkanNodePose,
    pub(super) ambient: Range<usize>,
    pub(super) lights: Range<usize>,
    pub(super) sounds: Range<usize>,
}

pub(super) fn resolve_control_effect_bases(
    pending: &mut Vec<PendingControlEffectBasis>,
    ambient: &mut [AmbientEffectGpuSlot],
    lights: &mut [ControlEffectSlot],
    sounds: &mut [ControlSoundSlot],
    arithmetic: &mut ControlEffectArithmetic<'_>,
) -> Result<(), String> {
    for row in pending.drain(..) {
        let local = ControlEffectLocal::Cpt(control_type4_effect_local_matrix(
            row.points,
            row.owner_scale,
            row.effect_scale,
            arithmetic,
        ));
        let world = if row.ambient.is_empty() && row.lights.is_empty() && row.sounds.is_empty() {
            None
        } else {
            Some(
                local
                    .world(
                        [0.0; 3],
                        row.owner_scale,
                        row.root,
                        row.mount,
                        row.owner_node_pose,
                    )
                    .ok_or_else(|| {
                        format!(
                            "Control.dll RVA 0x2800: invalid transform for {:?}",
                            row.key
                        )
                    })?,
            )
        };
        let apply = |key,
                     target: &mut ControlEffectLocal,
                     target_world: &mut ControlMatrix|
         -> Result<(), String> {
            if key != row.key || !matches!(target, ControlEffectLocal::Pending) {
                return Err(format!(
                    "Control.dll RVA 0x2800: invalid slot range for {:?}",
                    row.key
                ));
            }
            *target_world = world.expect("nonempty Control effect range");
            *target = local;
            Ok(())
        };
        for slot in ambient
            .get_mut(row.ambient)
            .ok_or_else(|| format!("Control.dll RVA 0x2800: ambient range for {:?}", row.key))?
        {
            apply(
                slot.random_instance_key,
                &mut slot.local_from_effect,
                &mut slot.world_from_effect,
            )?;
        }
        let lights = lights
            .get_mut(row.lights)
            .ok_or_else(|| format!("Control.dll RVA 0x2800: light range for {:?}", row.key))?;
        let sounds = sounds
            .get_mut(row.sounds)
            .ok_or_else(|| format!("Control.dll RVA 0x2800: sound range for {:?}", row.key))?;
        for slot in lights
            .iter_mut()
            .chain(sounds.iter_mut().map(|sound| &mut sound.effect))
        {
            apply(
                slot.random_instance_key,
                &mut slot.local_from_effect,
                &mut slot.world_from_effect,
            )?;
        }
    }
    Ok(())
}
