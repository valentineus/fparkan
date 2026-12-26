// Read the Control owner fields used by pose activation and body step replays.

use super::{BodyStepMotion, BodyStepState, OwnerPhaseState, PoseInterpolationState};

pub(super) const OWNER_BYTES: usize = 0x670;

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
