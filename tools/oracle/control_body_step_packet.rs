// The Control body step comparison overlays the typed Rust fields on the
// original owner image so that its links and untouched bytes are preserved.
// This codec is shared by the standalone native and captured mesh tests.

include!("control_body_step_owner.rs");

pub(super) const BODY_START: usize = 0x1b4;

pub(super) fn short(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}

pub(super) fn clocks(state: &BodyStepState) -> [u32; 5] {
    [
        state.phase.start,
        state.clock,
        state.phase.duration,
        state.phase.old_weight,
        state.phase.new_weight,
    ]
}

pub(super) fn body_words(original: &[u8], state: &BodyStepState) -> [u32; 109] {
    let mut out = words(original, BODY_START);
    for (offset, data) in [
        (0x08, state.motion.requested.as_slice()),
        (0x14, state.motion.velocity.as_slice()),
        (0x20, state.motion.angular_input.as_slice()),
        (0x2c, state.motion.phase.as_slice()),
        (0x40, state.motion.target_angles.as_slice()),
        (0x4c, state.displacement_velocity.as_slice()),
        (0x58, state.phase.pose.relative.as_slice()),
        (0x68, state.motion.terrain_angles.as_slice()),
        (0x80, state.phase.pose.previous.as_slice()),
        (0x90, state.phase.pose.current.as_slice()),
        (0xa0, state.motion.auxiliary_angles.as_slice()),
        (0xb0, state.phase.pose.prior.as_slice()),
        (0xf0, state.phase.pose.base.as_slice()),
        (0x130, state.phase.pose.published.as_slice()),
        (0x170, state.motion.velocity_delta.as_slice()),
        (0x17c, state.phase.last_offset.as_slice()),
        (0x188, state.phase.cached_delta.as_slice()),
        (0x194, state.motion.slope.as_slice()),
    ] {
        out[offset / 4..offset / 4 + data.len()].copy_from_slice(data);
    }
    out[0x38 / 4] = state.phase.phase_base;
    out[0x3c / 4] = state.phase.phase_scale;
    out[0x1a0 / 4] = state.motion.device_group_20_ratio;
    out[0x1a4 / 4] = state.motion.device_group_40_ratio;
    out[0x1a8 / 4] = (out[0x1a8 / 4] & 0xff00_0000)
        | u32::from(state.motion.use_velocity_scale)
        | (u32::from(state.phase.phase_blocked) << 8)
        | (u32::from(state.motion.slope_enabled) << 16);
    out
}

pub(super) fn write_owner(raw: &mut [u8], state: &BodyStepState) {
    let body = body_words(raw, state);
    for (offset, value) in [0xd8, 0xdc, 0xf0, 0xf4, 0xf8]
        .into_iter()
        .zip(clocks(state))
    {
        raw[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (destination, value) in raw[BODY_START..BODY_START + 4 * body.len()]
        .chunks_exact_mut(4)
        .zip(body)
    {
        destination.copy_from_slice(&value.to_le_bytes());
    }
}
