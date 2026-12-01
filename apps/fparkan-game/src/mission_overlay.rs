#[cfg(windows)]
use super::{mission_hints::MissionHints, weapon_hud::WeaponHud};
use super::{satellite_map::SatelliteMap, StaticPreviewScene, StaticVulkanApp};
use fparkan_runtime::{Engine, StartingCockpit};
use std::path::Path;

#[derive(Default)]
pub(super) struct MissionOverlay {
    pub(super) satellite_map: Option<SatelliteMap>,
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
        #[cfg(not(windows))]
        let _ = cockpit;
        Self {
            satellite_map,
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
