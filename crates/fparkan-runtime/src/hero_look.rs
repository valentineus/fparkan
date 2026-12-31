use fparkan_assets::game_settings::GameSettings;
use fparkan_path::{normalize_relative, PathPolicy};
use fparkan_resource::CachedResourceRepository;
use fparkan_vfs::{Vfs, VfsError};
use fparkan_world::{
    manual_keyboard::owner::ManualOwnerDevice, manual_profile::ManualProfileTable,
};
use std::f32::consts::{PI, TAU};

use crate::{unit_chassis, Engine, EngineError, StartingCockpit};

#[derive(Clone, Copy, Debug)]
pub(super) struct HeroLook {
    yaw_turns: f32,
    yaw_gains: [f32; 2],
    pitch_blend: f32,
    camera_gain: [f32; 2],
    reverse_y: bool,
    sensitivity: f32,
    filtered: [f32; 2],
    phase: f32,
    camera_phase: [f32; 2],
    turret_phase: Option<f32>,
}

impl HeroLook {
    pub(super) fn for_cockpit(
        engine: &Engine,
        cockpit: StartingCockpit,
        hero: StartingCockpit,
    ) -> Result<Option<Self>, EngineError> {
        let Some(vfs) = engine.services.vfs.as_ref() else {
            return Ok(None);
        };
        let Some(mission) = engine.loaded.as_ref() else {
            return Ok(None);
        };
        let Some(draft) = mission.object_drafts.get(cockpit.object_index) else {
            return Ok(None);
        };
        let class = mission
            .control_device_tables
            .iter()
            .find(|table| table.handle == cockpit.handle)
            .and_then(|table| table.native_control_class);
        let resources = CachedResourceRepository::new(vfs.clone());
        let source = unit_chassis::manual_profile_source(&resources, draft, class)?;
        Self::load(
            vfs.as_ref(),
            source
                .as_ref()
                .map(unit_chassis::ManualProfileSource::table_name),
            cockpit.handle == hero.handle,
        )
    }

    pub(super) fn load(
        vfs: &dyn Vfs,
        table_name: Option<&[u8]>,
        body: bool,
    ) -> Result<Option<Self>, EngineError> {
        let Some(name) = table_name else {
            return Ok(None);
        };
        let Some(table) = load_mouse_profile(vfs, name)? else {
            return Ok(None);
        };
        let binding = |modifier, axis, class, command, option| {
            mouse_binding(&table, modifier, axis, class, command, option).unwrap_or(0.0)
        };
        let yaw_gains = [binding(0, 0x1fe, 0, 16, 0), binding(0, 0x1fe, 1, 5, 0)];
        let settings = GameSettings::load(vfs).unwrap_or_default();
        Ok(Some(Self {
            yaw_turns: yaw_gains[if body { 0 } else { 1 }],
            yaw_gains,
            pitch_blend: binding(0, 0x1ff, 1, 6, 1),
            camera_gain: [binding(0x2a, 0x1fe, 4, 5, 0), binding(0x2a, 0x1ff, 4, 6, 1)],
            reverse_y: settings.integer("MOUSE_REV_Y").unwrap_or(0) != 0,
            sensitivity: settings
                .integer("MOUSE_SENS")
                .map_or(1.0, |value| value as f32 * 0.01),
            filtered: [0.0; 2],
            phase: 0.5,
            camera_phase: [0.5; 2],
            turret_phase: None,
        }))
    }

    /// No profile has been bound yet.
    pub(super) fn unbound() -> Self {
        Self {
            yaw_turns: 0.0,
            yaw_gains: [0.0; 2],
            pitch_blend: 0.0,
            camera_gain: [0.0; 2],
            reverse_y: false,
            sensitivity: 1.0,
            filtered: [0.0; 2],
            phase: 0.5,
            camera_phase: [0.5; 2],
            turret_phase: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.filtered = [0.0; 2];
        self.phase = 0.5;
        self.camera_phase = [0.5; 2];
        self.turret_phase = None;
    }

    /// A successful owner change resets transient state even if its TBL is missing.
    pub(super) fn select_owner(&mut self, body: bool) {
        self.yaw_turns = self.yaw_gains[if body { 0 } else { 1 }];
        self.reset();
    }

    pub(super) fn has_state(self) -> bool {
        self.filtered != [0.0; 2] || self.phase != 0.5 || self.camera_phase != [0.5; 2]
    }

    /// Local yaw and pitch relative to the direction of the sights.
    pub(super) fn camera_offset(self) -> [f32; 2] {
        let [x, y] = self.camera_phase;
        [(0.5 - x) * TAU, (0.5 - y) * PI]
    }

    /// Raw phases of the two independent free-look channels.
    #[cfg(test)]
    pub(super) fn camera_phase_bits(&self) -> [u32; 2] {
        self.camera_phase.map(f32::to_bits)
    }

    #[cfg(test)]
    pub(super) fn yaw_gain_bits(&self) -> u32 {
        self.yaw_turns.to_bits()
    }

    /// World3D.dll RVA 0xfb40, MCMD_ANGLE_Y at 0x1003c, MAN_NOTWRAP at 0x10081.
    /// Retain the channel phase between steps and expose the displacement in radians.
    pub(super) fn advance_hero_turret_pitch(
        &mut self,
        row: &fparkan_assets::PreparedControlTimelineRow,
        blend_delta: f32,
    ) -> Option<f32> {
        let (neutral, span) = turret_pitch_profile(row)?;
        let phase = (self.turret_phase.unwrap_or(neutral) + blend_delta).clamp(0.0, 1.0);
        self.turret_phase = Some(phase);
        Some((phase - neutral) * span)
    }

    /// Returns delivered yaw in radians and the requested change in turret blend.
    pub(super) fn advance(
        &mut self,
        raw: [f32; 2],
        max_angle: f32,
        look_around: bool,
        center_view: bool,
    ) -> [f32; 2] {
        self.filtered = if raw == [0.0; 2] {
            [0.0; 2]
        } else {
            std::array::from_fn(|axis| {
                raw[axis].clamp(i32::MIN as f32, i32::MAX as f32)
                    * self.sensitivity
                    * [1.0, 1.2][axis]
                    * 0.95
                    + self.filtered[axis] * 0.05
            })
        };
        let [x, y] = self.filtered.map(|filtered| {
            let scaled = filtered * 0.006;
            if scaled.abs() > 0.999 {
                scaled.signum()
            } else {
                scaled
            }
        });
        let y = if self.reverse_y { -y } else { y };
        if !look_around || center_view {
            self.camera_phase = [0.5; 2];
        } else {
            let [horizontal, vertical] = self.camera_gain;
            self.camera_phase[0] = wrap_angle(self.camera_phase[0] + x * horizontal);
            self.camera_phase[1] = (self.camera_phase[1] + y * vertical).clamp(0.0, 1.0);
        }
        if x != 0.0 && !look_around {
            self.phase = wrap_angle(self.phase + x * self.yaw_turns);
        }

        let requested = -(self.phase - 0.5) * TAU;
        let delivered = requested.clamp(-max_angle, max_angle);
        self.phase = if requested == delivered {
            0.5
        } else {
            (self.phase + delivered * (1.0 / TAU)).rem_euclid(1.0)
        };
        [
            delivered,
            if look_around {
                0.0
            } else {
                y * self.pitch_blend
            },
        ]
    }
}

fn wrap_angle(phase: f32) -> f32 {
    if phase >= 1.0 {
        phase - 1.0
    } else if phase <= 0.0 {
        phase + 1.0
    } else {
        phase
    }
}

fn turret_pitch_profile(row: &fparkan_assets::PreparedControlTimelineRow) -> Option<(f32, f32)> {
    let neutral = row.initial_blend;
    let span = f32::from_bits(row.raw_parameters[3]);
    if row.flags & 4 != 0 || !span.is_finite() || span <= 0.0 || !(0.0..=1.0).contains(&neutral) {
        return None;
    }
    Some((neutral, span))
}

pub(super) fn turret_pitch(
    row: &fparkan_assets::PreparedControlTimelineRow,
    previous: f32,
    blend_delta: f32,
) -> Option<f32> {
    let (neutral, span) = turret_pitch_profile(row)?;
    let target = (neutral + previous / span + blend_delta).clamp(0.0, 1.0);
    Some((target - neutral) * span)
}

fn load_mouse_profile(
    vfs: &dyn Vfs,
    name: &[u8],
) -> Result<Option<ManualProfileTable>, EngineError> {
    let display_name = String::from_utf8_lossy(name).into_owned();
    let path = normalize_relative(name, PathPolicy::StrictLegacy).map_err(|source| {
        EngineError::ManualProfile {
            path: display_name.clone(),
            message: source.to_string(),
        }
    })?;
    let bytes = match vfs.read(&path) {
        Ok(bytes) => bytes,
        Err(VfsError::NotFound(_)) => return Ok(None),
        Err(source) => {
            return Err(EngineError::ManualProfile {
                path: display_name,
                message: source.to_string(),
            })
        }
    };
    let mut profile = ManualProfileTable::default();
    profile
        .load_b4d0(name, &bytes, 0)
        .map_err(|source| EngineError::ManualProfile {
            path: display_name,
            message: source.to_string(),
        })?;
    Ok(Some(profile))
}

fn mouse_binding(
    table: &ManualProfileTable,
    modifier: u32,
    axis: u32,
    class: u32,
    command: u32,
    option: u32,
) -> Option<f32> {
    table.rows(ManualOwnerDevice::Mouse).find_map(|row| {
        if row[1] != modifier || row[23..27] != [axis, 1, class, command] || row[29] != option {
            return None;
        }
        let turns = f32::from_bits(row[27]);
        (turns.abs() <= 1.0).then_some(turns)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    mod cadence;

    fn stock_look() -> HeroLook {
        HeroLook {
            yaw_turns: 0.15,
            yaw_gains: [0.15; 2],
            pitch_blend: 0.25,
            camera_gain: [0.1, 0.15],
            reverse_y: true,
            sensitivity: 1.0,
            filtered: [0.0; 2],
            phase: 0.5,
            camera_phase: [0.5; 2],
            turret_phase: None,
        }
    }

    fn stock_turret_row() -> fparkan_assets::PreparedControlTimelineRow {
        fparkan_assets::PreparedControlTimelineRow {
            row_index: 2,
            node_index: 34,
            frame_a: 55.0,
            frame_b: 57.0,
            initial_blend: f32::from_bits(0x3e8ba2e9),
            raw_parameters: [0, 0, 0, 1.9198622_f32.to_bits()],
            flags: 0,
        }
    }

    #[test]
    fn hero_load_uses_the_original_single_precision_assignment() {
        use fparkan_vfs::MemoryVfs;
        use std::sync::Arc;

        let mut vfs = MemoryVfs::default();
        let filename = normalize_relative(b"hero.tbl", PathPolicy::StrictLegacy).unwrap();
        vfs.insert(
            filename,
            Arc::from(
                b"MOUSE SCAN_NULL SCAN_MOUSE_X 1 CICLS_UNKNOWN MCMD_ANGLE_Z \
                  0.500000029802322387695313 0 MAN_WRAP 0.0 0\r\n"
                    .as_slice(),
            ),
        );
        assert_eq!(
            HeroLook::load(&vfs, Some(b"hero.tbl"), true)
                .unwrap()
                .unwrap()
                .yaw_turns
                .to_bits(),
            0x3f00_0000
        );
    }

    #[test]
    fn missing_invalid_and_unbound_profiles_are_distinct() {
        use fparkan_vfs::MemoryVfs;
        use std::sync::Arc;

        let mut vfs = MemoryVfs::default();
        assert!(HeroLook::load(&vfs, None, true).unwrap().is_none());
        assert!(HeroLook::load(&vfs, Some(b"missing.tbl"), true)
            .unwrap()
            .is_none());
        for (name, bytes) in [
            (b"invalid.tbl".as_slice(), b"MOUSE\n".as_slice()),
            (b"empty.tbl", b"// no bindings\n"),
        ] {
            vfs.insert(
                normalize_relative(name, PathPolicy::StrictLegacy).unwrap(),
                Arc::from(bytes),
            );
        }
        assert!(matches!(
            HeroLook::load(&vfs, Some(b"invalid.tbl"), true),
            Err(EngineError::ManualProfile { .. })
        ));
        let empty = HeroLook::load(&vfs, Some(b"empty.tbl"), true)
            .unwrap()
            .unwrap();
        assert_eq!(empty.yaw_turns.to_bits(), 0);
        assert_eq!(empty.pitch_blend.to_bits(), 0);
        assert_eq!(empty.camera_gain.map(f32::to_bits), [0; 2]);
    }

    #[test]
    fn missing_profile_keeps_both_role_gains_when_owner_changes() {
        use fparkan_vfs::MemoryVfs;
        use std::sync::Arc;

        let mut vfs = MemoryVfs::default();
        vfs.insert(
            normalize_relative(b"both.tbl", PathPolicy::StrictLegacy).unwrap(),
            Arc::from(
                b"MOUSE SCAN_NULL SCAN_MOUSE_X 1 CICLS_UNKNOWN MCMD_ANGLE_Z 0.25 0 MAN_WRAP 0.0 0\n\
                  MOUSE SCAN_NULL SCAN_MOUSE_X 1 CICLS_TURRET MCMD_ANGLE_X 0.625 1 MAN_WRAP 0.0 0\n"
                    .as_slice(),
            ),
        );
        let mut look = HeroLook::load(&vfs, Some(b"both.tbl"), true)
            .unwrap()
            .unwrap();
        assert_eq!(look.yaw_gain_bits(), 0x3e80_0000);
        look.advance([100.0, -100.0], TAU, true, false);
        assert!(look.has_state());
        assert!(HeroLook::load(&vfs, Some(b"missing.tbl"), false)
            .unwrap()
            .is_none());
        look.select_owner(false);
        assert_eq!(look.yaw_gain_bits(), 0x3f20_0000);
        assert!(!look.has_state());
        look.select_owner(true);
        assert_eq!(look.yaw_gain_bits(), 0x3e80_0000);
    }

    #[test]
    fn hero_profile_reads_body_yaw_and_turret_pitch_without_shift() {
        let bindings = "\
MOUSE SCAN_LSHIFT SCAN_MOUSE_X 1 CICLS_CAMERA MCMD_ANGLE_X 0.10 1 MAN_WRAP 0.0 0
MOUSE SCAN_LSHIFT SCAN_MOUSE_Y 1 CICLS_CAMERA MCMD_ANGLE_Y 0.15 1 MAN_NOTWRAP 0.0 0
MOUSE SCAN_NULL SCAN_MOUSE_Y 1 CICLS_UNKNOWN MCMD_ANGLE_Z 0.25 0 MAN_WRAP 0.0 0
MOUSE SCAN_NULL SCAN_MOUSE_X 1 CICLS_UNKNOWN MCMD_ANGLE_Z 0.20 0 MAN_WRAP 0.0 0 // body
MOUSE SCAN_NULL SCAN_MOUSE_Y 1 CICLS_TURRET MCMD_ANGLE_Y 0.30 1 MAN_NOTWRAP 0.0 0 // turret";
        let mut profile = ManualProfileTable::default();
        profile
            .load_b4d0(b"hero.tbl", bindings.as_bytes(), 0)
            .unwrap();
        assert_eq!(mouse_binding(&profile, 0, 0x1fe, 0, 16, 0), Some(0.20));
        assert_eq!(mouse_binding(&profile, 0, 0x1ff, 1, 6, 1), Some(0.30));
    }

    #[test]
    #[ignore = "requires the licensed GOG manual control profiles"]
    fn loaded_hero_and_turret_bindings_match_original_profile_words() {
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
        let vfs = fparkan_vfs::DirectoryVfs::new(&root);
        for (filename, class, command) in [(b"hero.tbl".as_slice(), 0, 16), (b"m1.tbl", 1, 5)] {
            let profile = load_mouse_profile(&vfs, filename)
                .unwrap()
                .expect("licensed profile");
            let actual = [
                mouse_binding(&profile, 0, 0x1fe, class, command, 0),
                mouse_binding(&profile, 0, 0x1ff, 1, 6, 1),
                mouse_binding(&profile, 0x2a, 0x1fe, 4, 5, 0),
                mouse_binding(&profile, 0x2a, 0x1ff, 4, 6, 1),
            ];
            assert_eq!(
                actual.map(|binding| binding.unwrap().to_bits()),
                [0x3e19_999a, 0x3e80_0000, 0x3dcc_cccd, 0x3e19_999a]
            );
        }
    }

    #[test]
    fn hero_mouse_matches_world3d_dispatch() {
        let mut look = stock_look();
        for (dx, expected) in [(100.0, 0.0855), (-100.0, -0.0855), (250.0, 0.15)] {
            look.reset();
            assert!((look.advance([dx, 0.0], TAU, false, false)[0] / -TAU - expected).abs() < 1e-6);
        }
        look.reset();
        look.advance([100.0, 0.0], TAU, false, false);
        assert!((look.advance([0.0, 1.0], TAU, false, false)[0] / -TAU - 0.004275).abs() < 1e-6);
        assert_eq!(look.filtered[0], 4.75);
        assert_eq!(look.advance([0.0; 2], TAU, false, false), [0.0; 2]);
        assert!(!look.has_state());
    }

    #[test]
    fn hero_finishes_a_capped_turn_on_the_next_tick_without_mouse_input() {
        let mut look = stock_look();
        let max_angle = 50.22849 * 0.01;
        assert!((look.advance([250.0, 0.0], max_angle, false, false)[0] + 0.5022847).abs() < 1e-6);
        assert!((look.phase - 0.5700589).abs() < 1e-6);
        assert!((look.advance([0.0; 2], max_angle, false, false)[0] + 0.44019294).abs() < 1e-6);
        assert!(!look.has_state());
    }

    #[test]
    fn hero_turret_uses_world3d_axis_and_control_elevation_endpoints() {
        let mut look = stock_look();
        let row = stock_turret_row();
        let pitch = |previous, blend| turret_pitch(&row, previous, blend).unwrap().to_degrees();
        let upward = look.advance([0.0, -100.0], TAU, false, false)[1];
        assert!((upward - 0.171).abs() < 1e-6);
        assert!((pitch(0.0, upward) - 18.81).abs() < 1e-5);
        let tail = look.advance([1.0, 0.0], TAU, false, false)[1];
        assert!((tail - 0.00855).abs() < 1e-6);

        look.reset();
        let downward = look.advance([0.0, 300.0], TAU, false, false)[1];
        assert_eq!(downward, -0.25);
        assert!((pitch(-25.0_f32.to_radians(), downward) + 30.0).abs() < 1e-5);
        assert!((pitch(70.0_f32.to_radians(), upward) - 80.0).abs() < 1e-5);

        look.reset();
        look.reverse_y = false;
        assert!((look.advance([0.0, 100.0], TAU, false, false)[1] - upward).abs() < 1e-6);
    }

    #[test]
    fn hero_turret_retains_native_phase_across_idle_and_free_look() {
        let mut look = stock_look();
        let row = stock_turret_row();
        let mut pitch = 0.0_f32;
        let mut phases = Vec::new();
        for y in [93.0, 0.0, -93.0] {
            let delta = look.advance([0.0, y], TAU, false, false)[1];
            if delta != 0.0 {
                pitch = look.advance_hero_turret_pitch(&row, delta).unwrap();
            }
            phases.push(look.turret_phase.unwrap().to_bits());
        }
        // World3D 0xfb40, synthetic filtered Y 42d40a3e, idle, c2d40a3e.
        assert_eq!(phases, [0x3de8da1e, 0x3de8da1e, 0x3e8ba2e9]);
        assert_eq!(pitch.to_bits(), 0);

        let delta = look.advance([0.0, 93.0], TAU, false, false)[1];
        look.advance_hero_turret_pitch(&row, delta).unwrap();
        let held = look.turret_phase.map(f32::to_bits);
        assert_eq!(look.advance([100.0, -100.0], TAU, true, false), [0.0; 2]);
        assert_eq!(look.turret_phase.map(f32::to_bits), held);
        assert_eq!(look.advance([0.0; 2], TAU, true, false), [0.0; 2]);
        assert_eq!(look.advance([0.0; 2], TAU, false, false), [0.0; 2]);
        assert_eq!(look.turret_phase.map(f32::to_bits), held);
        look.reset();
        assert_eq!(look.turret_phase, None);
    }

    #[test]
    fn hero_turret_clamps_at_both_native_stops() {
        let mut look = stock_look();
        let row = stock_turret_row();
        look.turret_phase = Some(0.99);
        let delta = look.advance([0.0, -300.0], TAU, false, false)[1];
        look.advance_hero_turret_pitch(&row, delta).unwrap();
        assert_eq!(look.turret_phase.map(f32::to_bits), Some(0x3f800000));
        look.turret_phase = Some(0.01);
        let delta = look.advance([0.0, 300.0], TAU, false, false)[1];
        look.advance_hero_turret_pitch(&row, delta).unwrap();
        assert_eq!(look.turret_phase.map(f32::to_bits), Some(0));
    }

    #[test]
    fn free_look_phase_matches_world3d_dispatch_bits() {
        let mut look = stock_look();
        assert_eq!(look.camera_phase_bits(), [0x3f000000; 2]);
        look.advance([100.0, -100.0], TAU, true, false);
        // World3D 0xfb40, filtered X/Y 42be0000/c2e40001.
        assert_eq!(look.camera_phase_bits(), [0x3f0e978d, 0x3f1a43ff]);
        look.advance([0.0; 2], TAU, true, false);
        assert_eq!(look.camera_phase_bits(), [0x3f0e978d, 0x3f1a43ff]);
        look.advance([0.0; 2], TAU, true, true);
        assert_eq!(look.camera_phase_bits(), [0x3f000000; 2]);
        look.advance([100.0, -100.0], TAU, true, false);
        assert_eq!(look.camera_phase_bits(), [0x3f0e978d, 0x3f1a43ff]);
        look.advance([0.0; 2], TAU, false, false);
        assert_eq!(look.camera_phase_bits(), [0x3f000000; 2]);
    }

    #[test]
    fn shift_routes_motion_to_camera_and_release_or_center_restores_sights() {
        let mut look = stock_look();
        assert_eq!(look.advance([100.0, -100.0], TAU, true, false), [0.0; 2]);
        let [yaw, pitch] = look.camera_offset();
        assert!((yaw + 0.057 * TAU).abs() < 1e-6);
        assert!((pitch + 0.1026 * PI).abs() < 1e-6);
        look.advance([0.0; 2], TAU, true, false);
        assert_eq!(look.camera_offset(), [yaw, pitch]);
        look.advance([0.0; 2], TAU, false, false);
        assert_eq!(look.camera_offset(), [0.0; 2]);
        assert!(!look.has_state());

        look.camera_phase = [0.99; 2];
        look.advance([100.0, -100.0], TAU, true, false);
        assert!((look.camera_phase[0] - 0.047).abs() < 1e-6);
        assert_eq!(look.camera_phase[1], 1.0);
        look.advance([100.0, -100.0], TAU, true, true);
        assert_eq!(look.camera_offset(), [0.0; 2]);
    }
}
