/// Mutable fields at owner +0x1bc, +0x1c8, +0x1d4 and +0x200.
/// Borrow the body's existing fields when dispatching the group.
pub struct EffectGroupMotion<'a> {
    pub requested: &'a mut [u32; 3],
    pub velocity: &'a mut [u32; 3],
    pub angular_input: &'a mut [u32; 3],
    pub displacement_velocity: &'a mut [u32; 3],
}

// Control.dll RVA 0x14400. The receiver is owner +0x1b4.
pub fn reset_body_motion_14400(motion: &mut EffectGroupMotion<'_>) {
    *motion.displacement_velocity = [0; 3];
    *motion.requested = [0; 3];
    *motion.velocity = [0; 3];
    *motion.angular_input = [0; 3];
}
