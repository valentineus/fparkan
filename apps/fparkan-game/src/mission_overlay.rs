use super::{
    append_environment_range,
    cockpit_dial::CockpitDial,
    cockpit_radar_hud::CockpitRadarHud,
    cockpit_reticle::CockpitReticle,
    cockpit_status_hud::CockpitStatusHud,
    factory_menu::FactoryProjectPanel,
    horizontal_fov, quad_indices,
    satellite_map::SatelliteMap,
    screen_tl_quad_vertices_pixels,
    strategic_toolbar_hud::{StrategicToolbarHud, ToolbarFrame},
    strategy_cursor_hud::StrategyCursorHud,
    world_pipeline_state, EnvironmentGpuRange, LegacyBlendMode, LegacyDepthMode,
    StaticPreviewScene, StaticVulkanApp, VulkanStaticTexture,
};
#[cfg(windows)]
use super::{
    cockpit_instrument::{CockpitInstrument, LiveModels},
    mission_help::MissionHelp,
    mission_hints::MissionHints,
    strategic_balance_hud::StrategicBalanceHud,
    strategic_buildings_hud::StrategicBuildingsHud,
    strategic_factory_hud::StrategicFactoryHud,
    strategic_roster_hud::StrategicRosterHud,
    strategic_tooltip_hud::StrategicTooltipHud,
    weapon_hud::WeaponHud,
};
use fparkan_assets::RgbaImage;
use fparkan_runtime::{
    cockpit_altimeter::cockpit_altimeter,
    cockpit_indicators::cockpit_indicators,
    cockpit_speedometer::cockpit_speedometer,
    radar::{cockpit_radar_period, cockpit_range_readout},
    AutoDemoCamera, Engine, StartingCockpit,
};
use std::path::Path;

pub(super) use fparkan_assets::ui_sprite::source_over;

#[derive(Default)]
pub(super) struct MissionOverlay {
    pub(super) satellite_map: Option<SatelliteMap>,
    strategy_toolbar: Option<StrategicToolbarHud>,
    pub(super) strategy_cursor: Option<StrategyCursorHud>,
    #[cfg(windows)]
    strategy_balance: Option<StrategicBalanceHud>,
    #[cfg(windows)]
    strategic_roster: Option<StrategicRosterHud>,
    #[cfg(windows)]
    pub(super) strategic_factory: Option<StrategicFactoryHud>,
    #[cfg(windows)]
    pub(super) strategic_buildings: Option<StrategicBuildingsHud>,
    #[cfg(windows)]
    strategic_tooltip: Option<StrategicTooltipHud>,
    dial: Option<CockpitDial>,
    cockpit_status: Option<CockpitStatusHud>,
    reticle: Option<CockpitReticle>,
    #[cfg(windows)]
    pub(super) instrument: Option<CockpitInstrument>,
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
        let cockpit_status = cockpit.and_then(|_| {
            CockpitStatusHud::load(preview)
                .inspect_err(|error| eprintln!("cockpit_status_unavailable reason={error}"))
                .ok()
        });
        let reticle = cockpit.and_then(|_| {
            CockpitReticle::load(root, preview)
                .inspect_err(|error| eprintln!("cockpit_reticle_unavailable reason={error}"))
                .ok()
        });
        #[cfg(windows)]
        let instrument = cockpit.and_then(|_| {
            CockpitInstrument::load(root, engine, preview)
                .inspect_err(|error| eprintln!("cockpit_instrument_unavailable reason={error}"))
                .ok()
        });
        // iron3d+0x2cbb0 draws the AutoDemo balance rows under its top-aligned map.
        #[cfg(windows)]
        let strategy_balance = (autodemo || cockpit.is_some())
            .then(|| StrategicBalanceHud::load(root, preview))
            .and_then(|result| {
                result
                    .inspect_err(|error| eprintln!("strategy_balance_unavailable reason={error}"))
                    .ok()
            });
        let satellite_map = SatelliteMap::load(root, mission, engine, cockpit.is_some(), preview)
            .unwrap_or_else(|error| {
                eprintln!("satellite_map_unavailable mission={mission} reason={error}");
                None
            });
        let strategy_toolbar = if autodemo || cockpit.is_some() {
            StrategicToolbarHud::load(root, preview)
                .map(Some)
                .unwrap_or_else(|error| {
                    eprintln!("strategy_toolbar_unavailable reason={error}");
                    None
                })
        } else {
            None
        };
        if autodemo {
            return Self {
                satellite_map,
                strategy_toolbar,
                #[cfg(windows)]
                strategy_balance,
                ..Self::default()
            };
        }
        #[cfg(windows)]
        let strategic_roster = cockpit.and_then(|_| {
            StrategicRosterHud::load(root, preview)
                .inspect_err(|error| eprintln!("strategic_roster_unavailable reason={error}"))
                .ok()
        });
        #[cfg(windows)]
        let strategic_factory = cockpit.and_then(|_| {
            StrategicFactoryHud::load(root, preview)
                .inspect_err(|error| {
                    eprintln!("strategic_factory_panel_unavailable reason={error}")
                })
                .ok()
        });
        #[cfg(windows)]
        let strategic_buildings = cockpit.and_then(|_| {
            StrategicBuildingsHud::load(root, preview)
                .inspect_err(|error| eprintln!("strategic_buildings_unavailable reason={error}"))
                .ok()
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
        let strategy_cursor = cockpit.and_then(|_| {
            StrategyCursorHud::load(root, preview)
                .inspect_err(|error| eprintln!("strategy_cursor_unavailable reason={error}"))
                .ok()
        });
        #[cfg(windows)]
        let strategic_tooltip = (strategy_toolbar.is_some() || strategic_roster.is_some())
            .then(|| StrategicTooltipHud::load(root, preview))
            .and_then(|result| {
                result
                    .inspect_err(|error| eprintln!("strategic_tooltip_unavailable reason={error}"))
                    .ok()
            });
        Self {
            satellite_map,
            strategy_toolbar,
            strategy_cursor,
            #[cfg(windows)]
            strategy_balance,
            #[cfg(windows)]
            strategic_roster,
            #[cfg(windows)]
            strategic_factory,
            #[cfg(windows)]
            strategic_buildings,
            #[cfg(windows)]
            strategic_tooltip,
            dial,
            cockpit_status,
            reticle,
            #[cfg(windows)]
            instrument,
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

    pub(super) fn services_bindings(&self) -> Vec<(usize, &'static [u8])> {
        self.dial
            .iter()
            .flat_map(CockpitDial::services_bindings)
            .chain(
                self.cockpit_status
                    .iter()
                    .flat_map(CockpitStatusHud::services_bindings),
            )
            .chain(
                self.satellite_map
                    .iter()
                    .map(SatelliteMap::services_binding),
            )
            .collect()
    }

    pub(super) fn note_exit_result(&mut self, clock_ms: u32, rejected: bool) {
        if let Some(status) = &mut self.cockpit_status {
            status.note_exit_result(clock_ms, rejected);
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
        #[cfg(windows)]
        if let Some(instrument) = &self.instrument {
            let instrument_ranges: std::collections::HashSet<_> = instrument.ranges().collect();
            ranges.retain(|index| !instrument_ranges.contains(index));
            counts.retain(|index, _| !instrument_ranges.contains(index));
        }
        if let Some(map) = &self.satellite_map {
            for range in map.ranges() {
                remove(range, ranges, counts);
            }
        }
        if let Some(toolbar) = &self.strategy_toolbar {
            remove(toolbar.range_index(), ranges, counts);
        }
        if let Some(cursor) = &self.strategy_cursor {
            for range in cursor.ranges() {
                remove(range, ranges, counts);
            }
        }
        if let Some(reticle) = &self.reticle {
            for range in reticle.ranges() {
                remove(range, ranges, counts);
            }
        }
        if let Some(status) = &self.cockpit_status {
            for range in status.ranges() {
                remove(range, ranges, counts);
            }
        }
        #[cfg(windows)]
        if let Some(balance) = &self.strategy_balance {
            remove(balance.range_index(), ranges, counts);
        }
        #[cfg(windows)]
        if let Some(roster) = &self.strategic_roster {
            remove(roster.range_index(), ranges, counts);
        }
        #[cfg(windows)]
        if let Some(factory) = &self.strategic_factory {
            remove(factory.range_index(), ranges, counts);
        }
        #[cfg(windows)]
        if let Some(buildings) = &self.strategic_buildings {
            remove(buildings.range_index(), ranges, counts);
        }
        #[cfg(windows)]
        if let Some(tooltip) = &self.strategic_tooltip {
            remove(tooltip.range_index(), ranges, counts);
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
        if let Some(frame) = &self.pending_scene_update {
            self.advance_strategy_toolbar(frame.clock.time_ms);
        }
        #[cfg(windows)]
        let factory_frame = self
            .pending_scene_update
            .as_ref()
            .map(|frame| frame.clock.time_ms)
            .and_then(|now_ms| self.strategic_factory_frame(now_ms));
        #[cfg(windows)]
        let factory_tip = factory_frame.as_ref().and_then(|frame| {
            frame
                .controls()
                .tooltip(self.command_view.as_ref()?.pointer()?)
        });
        #[cfg(windows)]
        let warbot_rows = self.strategic_warbot_rows();
        #[cfg(windows)]
        let buildings_frame = self.strategic_buildings_frame();
        #[cfg(windows)]
        let panel_tip = factory_tip.or_else(|| {
            buildings_frame
                .as_ref()?
                .tooltip(self.command_view.as_ref()?.pointer()?)
        });
        #[cfg(windows)]
        let row_count = warbot_rows.len();
        #[cfg(windows)]
        let cursor = self.strategy_cursor(row_count);
        #[cfg(not(windows))]
        let cursor = self.strategy_cursor(0);
        let (Some(renderer), Some(frame)) = (&mut self.renderer, &self.pending_scene_update) else {
            return Ok(());
        };
        let strategic = self.command_view.is_some()
            || self
                .demo_camera
                .as_ref()
                .is_some_and(AutoDemoCamera::shows_strategy_toolbar);
        if let Some(toolbar) = &mut self.overlay.strategy_toolbar {
            let command = self
                .command_view
                .as_ref()
                .zip(self.mission_engine.as_ref().zip(self.cockpit));
            let state = command.map(|(view, (engine, cockpit))| ToolbarFrame {
                layout: view.toolbar_layout(),
                sections: fparkan_runtime::strategic_toolbar::available_sections(engine, cockpit),
                warbots_open: view.warbots_open,
                factories_open: view.factories_open(),
                building_section: view.building_section(),
                map_open: self
                    .overlay
                    .satellite_map
                    .as_ref()
                    .is_some_and(SatelliteMap::is_visible),
                pointer: view.pointer().filter(|_| {
                    self.window_focused && !self.mission_paused && self.factory_menu.is_none()
                }),
                now_ms: frame.clock.time_ms,
            });
            toolbar.draw(renderer, strategic, state)?;
        }
        #[cfg(windows)]
        if let Some(balance) = &mut self.overlay.strategy_balance {
            let target = self
                .mission_engine
                .as_ref()
                .filter(|_| strategic)
                .and_then(fparkan_runtime::strategic_balance::clan_balance);
            balance.draw(renderer, target, frame.clock.time_ms)?;
        }
        let selected_warbot = self
            .command_view
            .as_ref()
            .and_then(|view| view.selected_warbot);
        #[cfg(windows)]
        if let Some(buildings) = &mut self.overlay.strategic_buildings {
            buildings.draw(renderer, buildings_frame)?;
        }
        #[cfg(windows)]
        if let Some(roster) = &mut self.overlay.strategic_roster {
            let card = selected_warbot
                .zip(self.mission_engine.as_ref())
                .filter(|_| !warbot_rows.is_empty())
                .and_then(|(handle, engine)| {
                    fparkan_runtime::warbot_stats::warbot_stats(engine, handle)
                });
            let orders = self
                .command_view
                .as_ref()
                .and_then(|view| view.order_panel(&warbot_rows));
            let controls = selected_warbot
                .zip(self.mission_engine.as_ref().zip(self.cockpit))
                .map_or_else(Default::default, |(target, (engine, hero))| {
                    fparkan_assets::strategic_roster::CardControls {
                        cockpit_enabled: fparkan_runtime::can_control_warbot_remotely(
                            engine, hero, target,
                        ),
                        self_destruct_armed: fparkan_runtime::warbot_self_destruct_armed(
                            engine, target,
                        ),
                    }
                });
            roster.draw(
                renderer,
                warbot_rows,
                selected_warbot,
                card,
                controls,
                orders,
            )?;
        }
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
                            .or(selected_warbot)
                            .or_else(|| self.command_view.as_ref()?.selected_building())
                            .or_else(|| {
                                fparkan_runtime::player_vehicle(engine)
                                    .map(|vehicle| vehicle.handle)
                            })
                            .or(self.selected_contact),
                    )
                });
            map.draw(
                renderer,
                &mut self.mesh,
                player,
                demo_target.is_some(),
                self.command_view.as_ref(),
            )?;
        }
        #[cfg(windows)]
        let factory_model = if let Some(hud) = &mut self.overlay.strategic_factory {
            hud.draw(
                renderer,
                factory_frame,
                self.mission_engine.as_ref(),
                frame.clock.time_ms,
            )?
        } else {
            None
        };
        let cockpit = self.cockpit.filter(|_| self.command_view.is_none());
        let occupant = self.mission_engine.as_ref().zip(cockpit);
        #[cfg(windows)]
        let instrument_views = if let Some(instrument) = &mut self.overlay.instrument {
            renderer
                .set_model_preview(None)
                .map_err(|error| error.to_string())?;
            let live = occupant
                .filter(|_| self.factory_menu.is_none())
                .zip(self.mission_frame.as_ref())
                .map(|((engine, cockpit), mission)| (engine, cockpit, &mission.snapshot));
            instrument.draw(
                renderer,
                live,
                self.selected_contact,
                [frame.camera.near_plane, frame.camera.far_plane],
                LiveModels {
                    mesh: &mut self.mesh,
                    poses: &self.component_pose_buffers,
                    mounts: &self.component_mount_poses,
                },
            )?
        } else {
            [None, None]
        };
        if let Some(reticle) = &self.overlay.reticle {
            let orientation =
                cockpit
                    .zip(self.mission_frame.as_ref())
                    .and_then(|(cockpit, frame)| {
                        frame
                            .snapshot
                            .transforms
                            .iter()
                            .find(|(handle, _)| *handle == cockpit.handle)
                            .map(|(_, pose)| pose.orientation)
                    });
            reticle.draw(
                renderer,
                &mut self.mesh,
                orientation,
                frame.camera.forward(),
            )?;
        }
        if let Some(dial) = &mut self.overlay.dial {
            let view = cockpit.map(|_| {
                let [x, y, _] = frame.camera.forward();
                ([x, y], horizontal_fov(&frame.camera, frame.aspect))
            });
            let altitude =
                occupant.and_then(|(engine, cockpit)| cockpit_altimeter(engine, cockpit));
            let speed = occupant.and_then(|(engine, cockpit)| cockpit_speedometer(engine, cockpit));
            dial.draw(
                renderer,
                &mut self.mesh,
                frame.viewport,
                view,
                altitude,
                speed,
            )?;
        }
        if let Some(status) = &self.overlay.cockpit_status {
            let state = occupant.and_then(|(engine, cockpit)| cockpit_indicators(engine, cockpit));
            let infrared = cockpit.is_some_and(|cockpit| self.night_vision.enabled(cockpit.handle));
            status.draw(
                renderer,
                &mut self.mesh,
                frame.viewport,
                state,
                infrared,
                frame.clock.time_ms,
            )?;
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
            let map_open = self
                .overlay
                .satellite_map
                .as_ref()
                .is_some_and(SatelliteMap::is_visible);
            let current = occupant
                .filter(|_| !map_open)
                .and_then(|(engine, cockpit)| {
                    let bank = fparkan_runtime::remote_automatic_weapons(engine)
                        .or_else(|| self.player_weapon_banks.get(&cockpit.handle))?;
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
            #[cfg(windows)]
            if let Some(active) = factory_model {
                panel.draw_strategic_model(renderer, active, frame.viewport)?;
            }
        }
        #[cfg(windows)]
        if instrument_views.iter().any(Option::is_some) {
            renderer
                .set_model_previews(instrument_views.into_iter().flatten())
                .map_err(|error| error.to_string())?;
        }
        if let Some(hud) = &mut self.overlay.strategy_cursor {
            if let Some(window) = &self.window {
                hud.sync_visibility(window, cursor.is_some(), self.mouse_look);
            }
            hud.draw(renderer, &mut self.mesh, frame.clock.time_ms, cursor)?;
        }
        #[cfg(windows)]
        if let Some(hud) = &mut self.overlay.strategic_tooltip {
            let pointer = self.command_view.as_ref().and_then(|view| {
                view.pointer().filter(|_| {
                    self.window_focused && !self.mission_paused && self.factory_menu.is_none()
                })
            });
            let card_rows = if selected_warbot.is_some() {
                row_count
            } else {
                0
            };
            hud.draw(
                renderer,
                &mut self.mesh,
                frame.viewport,
                pointer,
                self.command_view
                    .as_ref()
                    .filter(|_| self.overlay.strategy_toolbar.is_some())
                    .map(|view| view.toolbar_layout()),
                card_rows,
                panel_tip,
            )?;
        }
        Ok(())
    }
}

pub(super) fn overlay_texture(image: RgbaImage) -> VulkanStaticTexture {
    VulkanStaticTexture {
        width: image.width,
        height: image.height,
        rgba8: image.rgba8,
        mip_levels: Vec::new(),
    }
}

pub(super) fn add_overlay_sprite(
    preview: &mut StaticPreviewScene,
    image: RgbaImage,
    bounds: [f32; 4],
    color: [f32; 3],
    alpha: f32,
) -> Result<EnvironmentGpuRange, String> {
    let range = reserve_overlay_sprite(preview, bounds, color, alpha)?;
    preview.materials[range.material_index].texture = overlay_texture(image);
    Ok(range)
}

pub(super) fn reserve_overlay_sprite(
    preview: &mut StaticPreviewScene,
    [left, top, right, bottom]: [f32; 4],
    color: [f32; 3],
    alpha: f32,
) -> Result<EnvironmentGpuRange, String> {
    let material = super::cockpit_dial::atlas_material(preview)?;
    append_environment_range(
        &mut preview.mesh,
        material,
        screen_tl_quad_vertices_pixels(
            [(left + right) * 0.5, (top + bottom) * 0.5],
            (right - left) * 0.5,
            (bottom - top) * 0.5,
            [640.0, 480.0],
            color,
            alpha,
            [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        )
        .to_vec(),
        quad_indices(1)?,
        world_pipeline_state(LegacyBlendMode::SourceAlpha, LegacyDepthMode::Disabled),
    )
}
