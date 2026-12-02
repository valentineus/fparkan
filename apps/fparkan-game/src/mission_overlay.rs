use super::{
    cockpit_dial::CockpitDial, cockpit_radar_hud::CockpitRadarHud,
    factory_menu::FactoryProjectPanel, horizontal_fov, satellite_map::SatelliteMap,
    StaticPreviewScene, StaticVulkanApp,
};
#[cfg(windows)]
use super::{mission_help::MissionHelp, mission_hints::MissionHints, weapon_hud::WeaponHud};
use fparkan_runtime::{
    cockpit_altimeter::cockpit_altimeter,
    radar::{cockpit_radar_period, cockpit_range_readout},
    Engine, StartingCockpit,
};
use std::path::Path;

pub(super) use fparkan_assets::ui_sprite::source_over;

#[derive(Default)]
pub(super) struct MissionOverlay {
    pub(super) satellite_map: Option<SatelliteMap>,
    dial: Option<CockpitDial>,
    pub(super) factory_projects: Option<FactoryProjectPanel>,
    pub(super) radar: Option<CockpitRadarHud>,
    #[cfg(windows)]
    pub(super) hints: Option<MissionHints>,
    #[cfg(windows)]
    pub(super) help: Option<MissionHelp>,
    #[cfg(windows)]
    weapons: Option<WeaponHud>,
}

impl MissionOverlay {
    pub(super) fn load(
        root: &Path,
        mission: &str,
        engine: Option<&Engine>,
        cockpit: Option<StartingCockpit>,
        autodemo: bool,
        preview: &mut StaticPreviewScene,
    ) -> Self {
        let Some(engine) = engine else {
            return Self::default();
        };
        let cockpit = cockpit.filter(|_| !autodemo);
        // The original draws the cockpit instruments before the satellite map.
        let dial = cockpit.and_then(|_| {
            CockpitDial::load(root, preview)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("cockpit_dial_unavailable reason={error}");
                    None
                })
        });
        let radar = cockpit.and_then(|_| {
            CockpitRadarHud::load(root, preview)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("cockpit_radar_unavailable reason={error}");
                    None
                })
        });
        let satellite_map =
            SatelliteMap::load(root, mission, engine, preview).unwrap_or_else(|error| {
                eprintln!("satellite_map_unavailable mission={mission} reason={error}");
                None
            });
        if autodemo {
            return Self {
                satellite_map,
                ..Self::default()
            };
        }
        #[cfg(windows)]
        let weapons = cockpit.and_then(|cockpit| {
            WeaponHud::load(root, cockpit.handle, preview)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("weapon_hud_unavailable reason={error}");
                    None
                })
        });
        let factory_projects = cockpit.and_then(|_| {
            FactoryProjectPanel::load(root, preview, engine)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("factory_project_panel_unavailable reason={error}");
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
        #[cfg(windows)]
        let help = cockpit.and_then(|_| {
            MissionHelp::load(root, mission, preview)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("mission_help_unavailable reason={error}");
                    None
                })
        });
        Self {
            satellite_map,
            dial,
            factory_projects,
            radar,
            #[cfg(windows)]
            hints,
            #[cfg(windows)]
            help,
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
        if let Some(radar) = &self.radar {
            for range in radar.ranges() {
                remove(range, ranges, counts);
            }
        }
        if let Some(dial) = &self.dial {
            for range in dial.ranges() {
                remove(range, ranges, counts);
            }
        }
        if let Some(panel) = &self.factory_projects {
            for range in panel.ranges() {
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
        #[cfg(windows)]
        if let Some(help) = &self.help {
            remove(help.range_index(), ranges, counts);
        }
    }
}

impl StaticVulkanApp {
    pub(super) fn draw_mission_overlay(&mut self) -> Result<(), String> {
        let (Some(renderer), Some(frame)) = (&mut self.renderer, &self.pending_scene_update) else {
            return Ok(());
        };
        if let Some(map) = &mut self.overlay.satellite_map {
            let demo_target = self
                .demo_camera
                .as_ref()
                .zip(self.mission_frame.as_ref())
                .and_then(|(demo, frame)| demo.strategy_map_target(&frame.snapshot));
            let player = self
                .mission_engine
                .as_ref()
                .zip(demo_target.or(self.cockpit))
                .map(|(engine, cockpit)| {
                    (
                        engine,
                        cockpit,
                        demo_target
                            .map(|target| target.handle)
                            .or(self.boarding_target),
                    )
                });
            map.draw(renderer, player, demo_target.is_some())?;
        }
        let occupant = self.mission_engine.as_ref().zip(self.cockpit);
        if let Some(dial) = &mut self.overlay.dial {
            let view = self.cockpit.map(|_| {
                let [x, y, _] = frame.camera.forward();
                ([x, y], horizontal_fov(&frame.camera, frame.aspect))
            });
            let altitude =
                occupant.and_then(|(engine, cockpit)| cockpit_altimeter(engine, cockpit));
            dial.draw(renderer, &mut self.mesh, frame.viewport, view, altitude)?;
        }
        if let Some(radar) = &mut self.overlay.radar {
            let period =
                occupant.and_then(|(engine, cockpit)| cockpit_radar_period(engine, cockpit));
            if radar.draw_sweep(
                renderer,
                &mut self.mesh,
                frame.viewport,
                frame.clock.time_ms,
                period,
            )? {
                if let Some(audio) = &mut self.audio {
                    if let Err(error) = audio.play_radar_pulse() {
                        eprintln!("radar_audio_unavailable reason={error}");
                    }
                }
            }
            radar.draw_readout(
                renderer,
                occupant.map(|(engine, cockpit)| cockpit_range_readout(engine, cockpit)),
            )?;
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
            let current = occupant.and_then(|(engine, cockpit)| {
                let bank = self.player_weapon_banks.get(&cockpit.handle)?;
                let components = fparkan_runtime::loaded_mission_object_drafts(engine)
                    .and_then(|drafts| drafts.get(cockpit.object_index))
                    .map_or(&[][..], |draft| draft.unit_components.as_slice());
                Some((cockpit.handle, bank, components))
            });
            weapons.draw(renderer, &mut self.mesh, frame.viewport, current)?;
        }
        #[cfg(windows)]
        if let Some(help) = &mut self.overlay.help {
            help.draw(renderer, &mut self.mesh, frame.viewport)?;
        }
        if let Some(panel) = &mut self.overlay.factory_projects {
            panel.draw(
                renderer,
                self.factory_menu.as_mut(),
                self.mission_engine.as_ref(),
                frame.viewport,
                frame.clock.time_ms,
            )?;
        }
        Ok(())
    }
}
