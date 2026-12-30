//! Translational velocity and slope braking for the walking mode of Control.

use crate::manual_flight::ramp_axis;
use fparkan_x87::{
    control::pose::velocity::{
        update_body_velocity_with_slope_153c0, BodyVelocityHost, BodyVelocityState,
    },
    X87Stack,
};
use std::convert::Infallible;

fn walking_matrix(yaw: f32) -> [u32; 16] {
    let (sin, cos) = yaw.sin_cos();
    [
        cos, -sin, 0.0, 0.0, sin, cos, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
    .map(f32::to_bits)
}

struct WalkingVelocityHost;

impl BodyVelocityHost for WalkingVelocityHost {
    type Error = Infallible;

    fn scalar(
        &mut self,
        _: &BodyVelocityState,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<u32, Self::Error> {
        unreachable!("walking uses Control mode 2")
    }
}

#[derive(Clone, Copy)]
pub(super) struct WalkingDrive {
    pub(super) velocity: [f32; 2],
    pub(super) limits: [f32; 2],
    acceleration: [f32; 2],
    profile: [u32; 27],
}

impl WalkingDrive {
    pub(super) fn from_profile(words: &[u32; 27], velocity: [f32; 2]) -> Option<Self> {
        let angle = f32::from_bits(words[23]);
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(words[23]);
        stack.fcos();
        let minimum_up = f32::from_bits(stack.fstp_m32());
        if words[21] != 2
            || !(angle > 0.0 && angle <= std::f32::consts::FRAC_PI_2 && minimum_up < 1.0)
        {
            return None;
        }
        let acceleration = [0, 1].map(|word| f32::from_bits(words[word]));
        let limits = [6, 7].map(|word| f32::from_bits(words[word]));
        acceleration
            .into_iter()
            .chain(limits)
            .all(|rate| rate.is_finite() && rate >= 0.0)
            .then(|| Self {
                // Control clamps after the ramp and slope, even when a damaged
                // profile has just reduced the limit below the old velocity.
                velocity,
                limits,
                acceleration,
                profile: *words,
            })
    }

    pub(super) fn advance(self, axes: [f32; 2], seconds: f32) -> ([f32; 2], [f32; 2]) {
        let [(_, across), (_, along)] = std::array::from_fn(|axis| {
            ramp_axis(
                self.velocity[axis],
                axes[axis].clamp(-1.0, 1.0) * self.limits[axis],
                self.acceleration[axis],
                seconds,
            )
        });
        (
            self.control_velocity(axes, seconds, None).0,
            [across, along],
        )
    }

    // Control.dll RVA 0x153c0 ramps, applies the slope, then clamps each axis.
    fn control_velocity(
        self,
        axes: [f32; 2],
        seconds: f32,
        surface: Option<([f32; 3], f32)>,
    ) -> ([f32; 2], Option<u32>) {
        let (normal, yaw) = surface.unwrap_or(([0.0, 0.0, 1.0], 0.0));
        let matrix = walking_matrix(yaw);
        let [x, y] = axes.map(|axis| axis.clamp(-1.0, 1.0));
        let mut state = BodyVelocityState {
            requested: [x.to_bits(), y.to_bits(), 0],
            velocity: [self.velocity[0].to_bits(), self.velocity[1].to_bits(), 0],
            velocity_delta: [0; 3],
            current: matrix,
            prior: matrix,
            slope: normal.map(f32::to_bits),
            skip_velocity_ramp: 0,
            slope_enabled: u8::from(surface.is_some()),
            scene_enabled: 1,
        };
        let mut stack = X87Stack::EMPTY;
        let slope = update_body_velocity_with_slope_153c0(
            &mut state,
            &self.profile,
            seconds.to_bits(),
            0,
            &mut stack,
            &mut 0x1f80,
            &mut WalkingVelocityHost,
        )
        .unwrap();
        (
            [state.velocity[0], state.velocity[1]].map(f32::from_bits),
            slope,
        )
    }

    pub(super) fn brake(
        self,
        axes: [f32; 2],
        normal: [f32; 3],
        yaw: f32,
        seconds: f32,
    ) -> Option<([f32; 2], [f32; 2])> {
        let (velocity, slope) = self.control_velocity(axes, seconds, Some((normal, yaw)));
        let factor = match slope.map(f32::from_bits) {
            None | Some(1.0) => return None,
            Some(factor) => factor,
        };
        // The scene uses short geometric sweeps. Bridge the surviving speeds
        // at the ends of that sweep while the native contact solver is open.
        let distance = if factor == 0.0 {
            // The surface cannot carry the hero uphill at this inclination.
            // Keep braking the stored velocity while the ground blocks travel.
            [0.0; 2]
        } else {
            std::array::from_fn(|axis| (self.velocity[axis] + velocity[axis]) * (0.5 * seconds))
        };
        Some((velocity, distance))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hero_profile_limits_steep_ascent_and_contour() {
        // Saved Control.dll vectors in target/oracle/g9-slope/native-walk.log.
        let mut words = [0; 27];
        words[0] = 180.0_f32.to_bits();
        words[1] = 140.0_f32.to_bits();
        words[6] = 1.0_f32.to_bits();
        words[7] = 14.0_f32.to_bits();
        words[21] = 2;
        words[23] = 0.6_f32.to_bits();
        for (angle, old, axes, dt, expected) in [
            (0.3_f32, [0.0, 14.0], [0.0, 1.0], 0.1, [0.0, 14.0]),
            (0.5, [0.0, 14.0], [0.0, 1.0], 0.1, [0.0, 8.375571]),
            (0.7, [0.0, 14.0], [0.0, 1.0], 0.1, [0.0, 0.0]),
            (0.6, [0.0, 14.0], [0.0, 1.0], 0.01, [0.0, 11.9]),
            (0.7, [0.0, -14.0], [0.0, -1.0], 0.1, [0.0, -14.0]),
            (0.7, [1.0, 0.0], [1.0, 0.0], 0.1, [0.0, 0.0]),
        ] {
            let drive = WalkingDrive::from_profile(&words, old).unwrap();
            let (sin, cos) = angle.sin_cos();
            let (velocity, _) = drive.control_velocity(axes, dt, Some(([0.0, -sin, cos], 0.0)));
            assert!(
                velocity
                    .into_iter()
                    .zip(expected)
                    .all(|(a, b)| (a - b).abs() < 0.000_01),
                "{velocity:?} != {expected:?}"
            );
        }
    }

    #[test]
    fn profile_limit_change_is_applied_after_ramp_and_slope() {
        // Control.dll 0x153c0 applies 0x16810 after the velocity and slope ramps.
        let mut words = [0; 27];
        words[0] = 180.0_f32.to_bits();
        words[1] = 140.0_f32.to_bits();
        words[6] = 1.0_f32.to_bits();
        words[7] = 10.0_f32.to_bits();
        words[21] = 2;
        words[23] = 0.6_f32.to_bits();
        let drive = WalkingDrive::from_profile(&words, [0.0, 14.0]).unwrap();
        let (velocity, _) = drive.advance([0.0; 2], 0.02);
        assert_eq!(velocity, [0.0, 10.0]);
        let (sin, cos) = 0.7_f32.sin_cos();
        let (velocity, _) = drive.brake([0.0; 2], [0.0, -sin, cos], 0.0, 0.02).unwrap();
        assert!((velocity[1] - 7.0).abs() < 0.000_01, "{velocity:?}");
        assert!(drive
            .brake([0.0; 2], [0.0, -sin, cos], std::f32::consts::PI, 0.02)
            .is_none());
    }

    #[test]
    fn slope_direction_uses_ramped_velocity_before_profile_clamp() {
        let mut words = [0; 27];
        words[0] = 180.0_f32.to_bits();
        words[1] = 140.0_f32.to_bits();
        words[6] = 1.0_f32.to_bits();
        words[7] = 10.0_f32.to_bits();
        words[21] = 2;
        words[23] = 0.6_f32.to_bits();
        let normal = [-0.6, 0.03, (1.0_f32 - 0.36 - 0.0009).sqrt()];
        for sign in [1.0, -1.0] {
            let drive = WalkingDrive::from_profile(&words, [sign, sign * 14.0]).unwrap();
            let braked = drive.brake([0.0; 2], normal, 0.0, 0.0025);
            if sign > 0.0 {
                assert!(braked.is_none(), "downhill must retain its velocity");
            } else {
                let (velocity, distance) = braked.expect("uphill must brake");
                assert_eq!(velocity, [0.0, -10.0]);
                assert_eq!(distance, [0.0; 2]);
            }
        }
    }

    #[test]
    fn native_contour_and_zero_factor_survive_the_final_clamp() {
        let mut words = [0; 27];
        words[0] = 180.0_f32.to_bits();
        words[1] = 140.0_f32.to_bits();
        words[6] = 1.0_f32.to_bits();
        words[7] = 14.0_f32.to_bits();
        words[21] = 2;
        words[23] = 0.6_f32.to_bits();
        let normal = [0xbf333333, 0x3d4ccccd, 0x3f365f37].map(f32::from_bits);
        let drive = WalkingDrive::from_profile(&words, [1.0, 14.0]).unwrap();
        let (velocity, distance) = drive.brake([1.0, 1.0], normal, 0.0, 0.0025).unwrap();
        assert!((velocity[0] - 0.325).abs() < 0.000_01);
        assert!((velocity[1] - 13.475).abs() < 0.000_01);
        assert_eq!(distance, [0.0; 2]);

        words[7] = 5.0_f32.to_bits();
        let drive = WalkingDrive::from_profile(&words, [0.0, 14.0]).unwrap();
        let (sin, cos) = 0.7_f32.sin_cos();
        let (flat, _) = drive.advance([0.0; 2], 0.01);
        let (braked, distance) = drive.brake([0.0; 2], [0.0, -sin, cos], 0.0, 0.01).unwrap();
        assert_eq!(flat, [0.0, 5.0]);
        assert_eq!(braked, flat);
        assert_eq!(distance, [0.0; 2]);
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn licensed_hero_damage_reduces_limit_while_walk_velocity_is_live() {
        use crate::{
            apply_projectile_hit, create, frame, frame_with_player_motion, load_gameplay_mission,
            plan_player_motion, plan_player_motion_with_collision, starting_cockpit,
            EngineServices, MissionMode, MissionRequest, MissionStartupInput, PlayerMotion,
        };
        use fparkan_vfs::DirectoryVfs;
        use std::sync::Arc;

        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed corpus");
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.01/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        let hero = starting_cockpit(&engine).unwrap();
        frame(&mut engine, 0).unwrap();
        let step = plan_player_motion(
            &engine,
            hero,
            PlayerMotion {
                movement: [0.0, 1.0],
                delta_seconds: 0.1,
                ..Default::default()
            },
        )
        .unwrap()
        .unwrap();
        frame_with_player_motion(&mut engine, 100, hero, step, false).unwrap();
        let mission = engine.loaded.as_ref().unwrap();
        let table = mission
            .control_device_tables
            .iter()
            .find(|t| t.handle == hero.handle)
            .unwrap();
        assert_ne!(
            mission.object_drafts[hero.object_index]
                .unit_dat_header_flags
                .unwrap()
                & crate::autodemo::MOBILE_UNIT,
            0
        );
        let before = f32::from_bits(table.owner_profile.as_ref().unwrap().current_words[7]);
        let velocity = mission.hero_walk_velocity[1];
        assert!(velocity > 0.0);
        let crate::MissionControlNodeProviderTableStatus::Available(rows) =
            &table.node_provider_status
        else {
            panic!("stock hero provider rows");
        };
        let damage = f32::from_bits(rows[0].current_amount_bits) * 0.25;
        assert!(apply_projectile_hit(&mut engine, hero.handle, damage)
            .unwrap()
            .is_some());
        let mut after = before;
        for now in (200..=2000).step_by(100) {
            frame(&mut engine, now).unwrap();
            let mission = engine.loaded.as_ref().unwrap();
            let table = mission
                .control_device_tables
                .iter()
                .find(|t| t.handle == hero.handle)
                .unwrap();
            after = f32::from_bits(table.owner_profile.as_ref().unwrap().current_words[7]);
            if after < before {
                break;
            }
        }
        assert!(
            after < before,
            "profile did not change: {before} -> {after}"
        );
        assert!(
            velocity > after,
            "need a live overspeed: {velocity} > {after}"
        );
        assert_eq!(
            engine.loaded.as_ref().unwrap().hero_walk_velocity[1],
            velocity
        );
        let profile = engine
            .loaded
            .as_ref()
            .unwrap()
            .control_device_tables
            .iter()
            .find(|t| t.handle == hero.handle)
            .unwrap()
            .owner_profile
            .as_ref()
            .unwrap()
            .current_words;
        let pose = fparkan_world::transform_state(&engine.world, hero.handle).unwrap();
        let yaw = f32::from_bits(pose.orientation[2]);
        let mut ground_normal = None;
        let step = plan_player_motion_with_collision(
            &engine,
            hero,
            PlayerMotion {
                movement: [0.0, 0.0],
                delta_seconds: 0.001,
                ..Default::default()
            },
            |step| {
                if let Some([_, end]) = step.sweep {
                    let terrain = &engine.loaded.as_ref().unwrap().terrain;
                    let plane = terrain.support_plane_at([end[0], end[1]]).unwrap().unwrap();
                    assert!(plane.normal.into_iter().all(f32::is_finite));
                    assert_eq!(plane.mask.0 & 0x20000, 0);
                    ground_normal.get_or_insert(plane.normal);
                }
                Ok((step, false))
            },
        )
        .unwrap()
        .unwrap();
        let normal = ground_normal.expect("collision planner must probe ground");
        let drive = WalkingDrive::from_profile(&profile, [0.0, velocity]).unwrap();
        let expected = drive
            .control_velocity([0.0; 2], 0.001, Some((normal, yaw)))
            .0;
        let legacy = WalkingDrive::from_profile(&profile, [0.0, after])
            .unwrap()
            .control_velocity([0.0; 2], 0.001, Some((normal, yaw)))
            .0;
        assert!(
            (expected[1] - legacy[1]).abs() > 0.000_1,
            "fixture must distinguish preclamp: {expected:?} vs {legacy:?}"
        );
        frame_with_player_motion(&mut engine, 2100, hero, step, false).unwrap();
        let actual = engine.loaded.as_ref().unwrap().hero_walk_velocity;
        assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
        eprintln!("hero overspeed {velocity} limit {after}, expected {expected:?}, preclamp {legacy:?}, actual {actual:?}, normal {normal:?}");
    }

    #[test]
    fn profile_walk_keeps_speed_across_contact_and_input_release() {
        let mut words = [0; 27];
        words[0] = 180.0_f32.to_bits();
        words[1] = 140.0_f32.to_bits();
        words[6] = 1.0_f32.to_bits();
        words[7] = 14.0_f32.to_bits();
        words[21] = 2;
        words[23] = 0.6_f32.to_bits();
        let mut drive = WalkingDrive::from_profile(&words, [0.0; 2]).unwrap();
        let (sin, cos) = 0.7_f32.sin_cos();
        let normal = [0.0, -sin, cos];
        for (axes, seconds, steep, expected) in [
            ([1.0, 1.0], 0.02, false, [1.0, 2.8]),
            ([1.0, 1.0], 0.02, false, [1.0, 5.6]),
            ([0.0, 0.0], 0.02, false, [0.0, 2.8]),
            ([0.0, 0.0], 0.02, false, [0.0, 0.0]),
            ([0.0, 1.0], 0.10, false, [0.0, 14.0]),
            ([0.0, 1.0], 0.02, true, [0.0, 9.8]),
            ([0.0, 1.0], 0.02, true, [0.0, 8.4]),
            ([0.0, 0.0], 0.02, true, [0.0, 1.4]),
            ([0.0, 0.0], 0.02, true, [0.0, 0.0]),
            ([0.0, 1.0], 0.02, true, [0.0, 0.0]),
            ([0.0, -1.0], 0.02, true, [0.0, -2.8]),
        ] {
            let (mut velocity, _) = drive.advance(axes, seconds);
            if steep {
                if let Some((braked, _)) = drive.brake(axes, normal, 0.0, seconds) {
                    velocity = braked;
                }
            }
            assert!(
                velocity
                    .into_iter()
                    .zip(expected)
                    .all(|(v, expected)| (v - expected).abs() < 0.000_01),
                "{velocity:?} expected {expected:?}"
            );
            drive.velocity = velocity;
        }
    }
}
