use crate::StaticVulkanApp;
use fparkan_runtime::MissionNotice;

impl StaticVulkanApp {
    #[cfg(windows)]
    pub(super) fn present_computer_notice(&mut self, id: u32, clock_ms: u32) {
        let posted = self
            .overlay
            .hints
            .as_mut()
            .ok_or_else(|| "pager unavailable".to_string())
            .and_then(|hints| hints.post_computer(id, clock_ms));
        let result = posted.and_then(|(sender, body)| {
            if let Some(help) = &mut self.overlay.help {
                help.post(sender, body)?;
            }
            Ok(())
        });
        if let Err(error) = result {
            eprintln!("computer_notice_unavailable id={id:#06x} reason={error}");
        }
    }

    pub(super) fn present_mission_notice(&mut self, notice: MissionNotice, clock_ms: u32) {
        match notice {
            MissionNotice::BuildingCaptured { .. } | MissionNotice::VehicleCaptured => {}
            MissionNotice::ObjectiveComplete(index) => {
                eprintln!(
                    "mission_objective index={index} status=complete queue_time_ms={clock_ms}"
                );
            }
            MissionNotice::Completed | MissionNotice::Failed => {
                let status = if notice == MissionNotice::Completed {
                    "completed"
                } else {
                    "failed"
                };
                eprintln!("mission_outcome status={status} queue_time_ms={clock_ms}");
            }
            MissionNotice::Information(index) => {
                #[cfg(windows)]
                {
                    let posted = self
                        .overlay
                        .hints
                        .as_mut()
                        .ok_or_else(|| "mission text resources unavailable".to_string())
                        .and_then(|hints| hints.post(index, clock_ms));
                    match posted {
                        Ok((sender, body)) => {
                            if let Some(help) = &mut self.overlay.help {
                                if let Err(error) = help.post(sender, body) {
                                    eprintln!("mission_help_message_unavailable index={index} reason={error}");
                                }
                            }
                        }
                        Err(error) => eprintln!(
                            "sim_coverage mission_text_unavailable=1 index={index} reason={error}"
                        ),
                    }
                }
                #[cfg(not(windows))]
                eprintln!("sim_coverage mission_text_unavailable=1 index={index} reason=platform");
            }
        }
        if let Some(audio) = &mut self.audio {
            let voice = match notice {
                MissionNotice::Information(index) => audio.queue_mission_voice(index),
                MissionNotice::ObjectiveComplete(_) => audio.queue_game_voice("VOICE_OBJ_COMPLETE"),
                MissionNotice::BuildingCaptured { neutral } => audio.queue_game_voice(if neutral {
                    "VOICE_NBUILD_CAPTURE"
                } else {
                    "VOICE_EBUILD_CAPTURE"
                }),
                MissionNotice::VehicleCaptured => audio.queue_vehicle_capture_voice(),
                MissionNotice::Completed => audio.queue_game_voice("VOICE_MISSION_COMPLETE"),
                MissionNotice::Failed => audio.queue_game_voice("VOICE_MISSION_FAIL"),
            };
            match voice {
                Ok(resource) => eprintln!(
                    "mission_voice notice={notice:?} resource={resource} queue_time_ms={clock_ms}"
                ),
                Err(error) => eprintln!(
                    "sim_coverage mission_voice_unavailable=1 notice={notice:?} reason={error}"
                ),
            }
        }
    }
}
