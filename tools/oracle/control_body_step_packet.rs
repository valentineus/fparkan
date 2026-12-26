// The Control body step comparison overlays the typed Rust fields on the
// original owner image so that its links and untouched bytes are preserved.
// This codec is shared by the standalone native and captured mesh tests.

use super::{BodyStepMotion, BodyStepState, OwnerPhaseState, PoseInterpolationState};

pub(super) const OWNER_BYTES: usize = 0x670;
pub(super) const BODY_START: usize = 0x1b4;

pub(super) fn short(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap())
}

pub(super) fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

pub(super) fn words<const N: usize>(bytes: &[u8], offset: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, offset + 4 * i))
}

pub(super) fn read_owner(owner: &[u8], mesh_attached: bool, matrix_aligned: bool) -> BodyStepState {
    assert!(owner.len() >= OWNER_BYTES);
    let phase = OwnerPhaseState {
        mesh_attached,
        start: word(owner, 0xd8),
        duration: word(owner, 0xf0),
        old_weight: word(owner, 0xf4),
        new_weight: word(owner, 0xf8),
        phase_base: word(owner, 0x1ec),
        phase_scale: word(owner, 0x1f0),
        last_offset: words(owner, 0x330),
        cached_delta: words(owner, 0x33c),
        phase_enabled: owner[0x65c],
        phase_blocked: owner[0x35d],
        pose: PoseInterpolationState {
            flags: word(owner, 0x104),
            old_pivot: words(owner, 0x168),
            new_pivot: words(owner, 0x184),
            relative: words(owner, 0x20c),
            previous: words(owner, 0x234),
            current: words(owner, 0x244),
            prior: words(owner, 0x264),
            base: words(owner, 0x2a4),
            published: words(owner, 0x2e4),
        },
    };
    BodyStepState {
        phase,
        clock: word(owner, 0xdc),
        blend: word(owner, 0x11c),
        elapsed: word(owner, 0x120),
        lower: words(owner, 0x124),
        upper: words(owner, 0x130),
        first_direction: words(owner, 0x158),
        first_duration: word(owner, 0x164),
        second_direction: words(owner, 0x174),
        second_duration: word(owner, 0x180),
        selectors: word(owner, 0x108),
        mesh_rotation_first: words(owner, 0x10c),
        mesh_rotation_second: words(owner, 0x114),
        displacement_velocity: words(owner, 0x200),
        owner_mode: word(owner, 0x50),
        scene_enabled: owner[0x618],
        matrix_aligned,
        motion: BodyStepMotion {
            requested: words(owner, 0x1bc),
            velocity: words(owner, 0x1c8),
            angular_input: words(owner, 0x1d4),
            phase: words(owner, 0x1e0),
            target_angles: words(owner, 0x1f4),
            terrain_angles: words(owner, 0x21c),
            auxiliary_angles: words(owner, 0x254),
            velocity_delta: words(owner, 0x324),
            slope: words(owner, 0x348),
            device_group_20_ratio: word(owner, 0x354),
            device_group_40_ratio: word(owner, 0x358),
            use_velocity_scale: owner[0x35c],
            slope_enabled: owner[0x35e],
        },
    }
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
