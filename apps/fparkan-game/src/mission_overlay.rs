use super::{
    altimeter_hud::AltimeterHud, cockpit_radar_hud::CockpitRadarHud, course_hud::CourseHud,
    horizontal_fov, satellite_map::SatelliteMap, StaticPreviewScene, StaticVulkanApp,
};
#[cfg(windows)]
use super::{mission_hints::MissionHints, weapon_hud::WeaponHud};
use fparkan_runtime::{cockpit_altimeter::cockpit_altimeter, Engine, StartingCockpit};
use std::path::Path;

/// Source-over composition for original sprite texels and their alpha masks.
pub(super) fn source_over(pixel: &mut [u8], source: &[u8]) {
    let alpha = u32::from(source[3]);
    if alpha == 0 {
        return;
    }
    let under = (u32::from(pixel[3]) * (255 - alpha) + 127) / 255;
    let combined = alpha + under;
    for index in 0..3 {
        pixel[index] =
            ((u32::from(source[index]) * alpha + u32::from(pixel[index]) * under + combined / 2)
                / combined) as u8;
    }
    pixel[3] = combined as u8;
}

#[derive(Default)]
pub(super) struct MissionOverlay {
    pub(super) satellite_map: Option<SatelliteMap>,
    course: Option<CourseHud>,
    altimeter: Option<AltimeterHud>,
    pub(super) radar: Option<CockpitRadarHud>,
    #[cfg(windows)]
    pub(super) hints: Option<MissionHints>,
    #[cfg(windows)]
    weapons: Option<WeaponHud>,
}

impl MissionOverlay {
    pub(super) fn load(
        root: &Path,
        mission: &str,
        engine: Option<&Engine>,
        cockpit: Option<StartingCockpit>,
        preview: &mut StaticPreviewScene,
    ) -> Self {
        let Some(engine) = engine else {
            return Self::default();
        };
        // The original draws the cockpit instruments before the satellite map.
        let course = cockpit.and_then(|_| {
            CourseHud::load(root, preview)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("course_hud_unavailable reason={error}");
                    None
                })
        });
        let altimeter = cockpit.and_then(|_| {
            AltimeterHud::load(root, preview)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("altimeter_unavailable reason={error}");
                    None
                })
        });
        let radar = cockpit.and_then(|_| {
            CockpitRadarHud::load(preview)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("cockpit_radar_unavailable reason={error}");
                    None
                })
        });
        #[cfg(windows)]
        let hints = MissionHints::load(root, mission, preview)
            .map(Some)
            .unwrap_or_else(|error| {
                eprintln!("sim_coverage mission_text_unavailable=1 reason={error}");
                None
            });
        let satellite_map =
            SatelliteMap::load(root, mission, engine, preview).unwrap_or_else(|error| {
                eprintln!("satellite_map_unavailable mission={mission} reason={error}");
                None
            });
        #[cfg(windows)]
        let weapons = cockpit.and_then(|cockpit| {
            WeaponHud::load(root, cockpit.handle, preview)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("weapon_hud_unavailable reason={error}");
                    None
                })
        });
        Self {
            satellite_map,
            course,
            altimeter,
            radar,
            #[cfg(windows)]
            hints,
            #[cfg(windows)]
            weapons,
        }
    }

    pub(super) fn remove_world_ranges(
        &self,
        ranges: &mut Vec<usize>,
        counts: &mut std::collections::HashMap<usize, u32>,
    ) {
        let remove = |range: usize,
                      ranges: &mut Vec<usize>,
                      counts: &mut std::collections::HashMap<usize, u32>| {
            ranges.retain(|&index| index != range);
            counts.remove(&range);
        };
        if let Some(map) = &self.satellite_map {
            for range in map.ranges() {
                remove(range, ranges, counts);
            }
        }
        if let Some(altimeter) = &self.altimeter {
            remove(altimeter.range_index(), ranges, counts);
        }
        if let Some(radar) = &self.radar {
            remove(radar.range_index, ranges, counts);
        }
        if let Some(course) = &self.course {
            for range in course.ranges() {
                remove(range, ranges, counts);
            }
        }
        #[cfg(windows)]
        if let Some(hints) = &self.hints {
            remove(hints.range_index(), ranges, counts);
        }
        #[cfg(windows)]
        if let Some(weapons) = &self.weapons {
            remove(weapons.range_index(), ranges, counts);
        }
    }
}

impl StaticVulkanApp {
    pub(super) fn draw_mission_overlay(&mut self) -> Result<(), String> {
        let (Some(renderer), Some(frame)) = (&mut self.renderer, &self.pending_scene_update) else {
            return Ok(());
        };
        if let Some(map) = &mut self.overlay.satellite_map {
            let player = self
                .mission_engine
                .as_ref()
                .zip(self.cockpit)
                .map(|(engine, cockpit)| (engine, cockpit, self.boarding_target));
            map.draw(renderer, &mut self.mesh, frame.viewport, player)?;
        }
        if let Some(altimeter) = &mut self.overlay.altimeter {
            let state = self
                .mission_engine
                .as_ref()
                .zip(self.cockpit)
                .and_then(|(engine, cockpit)| cockpit_altimeter(engine, cockpit));
            altimeter.draw(renderer, &mut self.mesh, frame.viewport, state)?;
        }
        if let Some(course) = &self.overlay.course {
            let view = self.cockpit.map(|_| {
                let [x, y, _] = frame.camera.forward();
                ([x, y], horizontal_fov(&frame.camera, frame.aspect))
            });
            course.draw(renderer, &mut self.mesh, view)?;
        }
        #[cfg(windows)]
        if let Some(hints) = &mut self.overlay.hints {
            let outcome = self
                .mission_engine
                .as_ref()
                .and_then(fparkan_runtime::loaded_mission_script_outcome)
                .unwrap_or_default();
            hints.draw(
                renderer,
                &mut self.mesh,
                frame.clock.time_ms,
                frame.viewport,
                outcome,
            )?;
        }
        #[cfg(windows)]
        if let Some(weapons) = &mut self.overlay.weapons {
            let current = self.cockpit.and_then(|cockpit| {
                self.player_weapon_banks
                    .get(&cockpit.handle)
                    .map(|bank| (cockpit.handle, bank))
            });
            weapons.draw(renderer, &mut self.mesh, frame.viewport, current)?;
        }
        Ok(())
    }
}
